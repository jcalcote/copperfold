use super::*;
use crate::desktop::surface;
use eda_model::stack::{StackLayer, ViaType, estimate, preset};

mod draft;
mod section;
use anyhow::{Context, ensure};
pub(super) use draft::Editor;
use draft::*;
use eda_model::stack::StackDetails;
// Removing and adding a row in one draft can recycle an inner slot without
// changing the final layer mask. Guard destructive controls at the point of edit.
#[derive(Default)]
struct DrawingFoils(u64);
impl DrawingFoils {
    fn from_book(book: &eda_engine::publishing::Book) -> Self {
        let mut bits = 0;
        for o in book
            .documents
            .iter()
            .flat_map(|d| &d.sheets)
            .flat_map(|sh| &sh.items)
        {
            if let eda_engine::publishing::Film::Copper(l @ Layer::Inner(_)) = o.film {
                bits |= l.bit();
            }
        }
        Self(bits)
    }
    fn replaceable(&self) -> bool {
        self.0 == 0
    }
    fn free(&self, layer: Layer) -> bool {
        self.0 & layer.bit() == 0
    }
    fn next(&self, rows: &[StackLayer]) -> Option<StackLayer> {
        preset(64)
            .into_iter()
            .find(|r| self.free(r.layer) && !rows.iter().any(|l| l.layer == r.layer))
    }
}
const BOUND: &str = "Move referencing drawings, copper and drill spans before removing or replacing protected layers.";
pub(super) fn paint_order(s: &ProjectState, o: PcbViewOptions) -> Vec<Layer> {
    let mut layers = s.pcb.board.layers();
    layers.retain(|l| l.bit() & o.visible() != 0);
    layers.sort_by_key(|&l| l == o.active);
    layers
}
impl DesktopApp {
    pub(super) fn board_layers(&self) -> Vec<Layer> {
        self.state
            .as_ref()
            .map_or_else(|| COPPER_LAYERS.to_vec(), |s| s.pcb.board.layers())
    }
    pub(super) fn layer_title(&self, l: Layer) -> String {
        self.state
            .as_ref()
            .map_or_else(|| l.key(), |s| s.pcb.board.title(l))
    }
    pub(super) fn next_layer(&self) -> Layer {
        self.layer_in_direction(false, false)
    }
    pub(super) fn step_layers(&mut self, steps: i32) {
        for _ in 0..steps.unsigned_abs() {
            self.activate_layer(self.layer_in_direction(steps < 0, false));
        }
    }
    pub(super) fn wheel_layers(&mut self, steps: i32) {
        for _ in 0..steps.unsigned_abs() {
            self.activate_layer(self.layer_in_direction(steps < 0, true));
        }
    }
    fn layer_in_direction(&self, reverse: bool, signals_only: bool) -> Layer {
        let mut layers = self.board_layers();
        if reverse {
            layers.reverse();
        }
        let current = self.gesture.transition.unwrap_or(self.layer);
        let i = layers.iter().position(|l| *l == current).unwrap_or(0);
        layers
            .iter()
            .cycle()
            .skip(i + 1)
            .take(layers.len())
            .copied()
            .find(|&l| {
                self.layer_shown(l)
                    && (self.pcb_ui.mode == LayerMode::Normal
                        || self.pcb_ui.excluded & l.bit() == 0)
                    && ((!signals_only
                        && self.tool != Tool::Route
                        && self.path.is_empty()
                        && !self.placing_fixed())
                        || self.state.as_ref().is_some_and(|s| s.pcb.board.signal(l)))
            })
            .unwrap_or(self.layer)
    }
    pub(super) fn open_stack(&mut self) {
        if self.document_id(Tab::Pcb).is_some() {
            self.select_tab(Tab::Stackup);
            self.sync_stack();
        }
    }
    pub(super) fn stack_writable(&self) -> bool {
        let path = &self.client.record.manifest_path;
        !self.group.template
            && !path.metadata().is_ok_and(|m| m.permissions().readonly())
            && self.state.as_ref().is_some_and(|s| {
                s.manifest
                    .documents
                    .iter()
                    .find(|d| d.id == s.pcb.id)
                    .is_some_and(|d| {
                        !path
                            .with_file_name(&d.path)
                            .metadata()
                            .is_ok_and(|m| m.permissions().readonly())
                    })
            })
    }
    pub(super) fn sync_stack(&mut self) {
        if self.layer.bit() > 2 && !self.board_layers().contains(&self.layer) {
            self.layer = Layer::TopCopper;
            self.view_top_copper = true;
        }
        if !self.documents.tabs.contains(&Tab::Stackup) {
            if self.stack_ui.owner.is_some() && !self.stack_ui.editing() {
                self.stack_ui.reset()
            }
            return;
        }
        let Some(s) = &self.state else { return };
        let e = &mut self.stack_ui;
        if e.revision == self.revision || e.editing() {
            return;
        }
        let Ok(book) = eda_engine::publishing::Book::read(s) else {
            e.error = "Cannot check drawing references".into();
            return;
        };
        let mut protected = DrawingFoils::from_book(&book);
        for v in &s.pcb.vias {
            protected.0 |= v.layer_mask & !3;
        }
        for t in &s.pcb.tracks {
            protected.0 |= t.layer.bit() & !3;
        }
        let b = &s.pcb.board;
        for p in &b.primitives {
            protected.0 |= p.layers() & !3;
            for (l, _) in &p.lands_um {
                protected.0 |= l.bit() & !3
            }
        }
        for p in &b.pours.polygons {
            protected.0 |= p.bit() & !3
        }
        for f in &b.fixed_copper {
            protected.0 |= f.layer.bit() & !3;
        }
        let next = Draft {
            rows: b.stackup(),
            details: b.stack_details.clone(),
            ..Default::default()
        };
        if e.draft != next {
            e.clear_selection();
            e.undo.clear();
            e.redo.clear();
        }
        e.nets = s.pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect();
        e.protected = protected;
        e.revision = self.revision;
        e.owner = Some(s.pcb.id);
        e.implicit = b.stack.is_empty();
        e.effective = eda_engine::mechanical::rules(s)[0];
        e.base = next.clone();
        e.draft = next;
        if e.width.is_empty() {
            e.width = "200".into()
        }
        if e.length.is_empty() {
            e.length = "100".into()
        }
    }
    pub(super) fn stack_changes_job(&self) -> bool {
        let Some(s) = &self.state else { return false };
        if !s.manifest.has(DocumentKind::OutputJob) {
            return false;
        }
        let mut b = s.pcb.board.clone();
        b.stack = self.stack_ui.draft.rows.clone();
        !matches!(
            eda_engine::commands::migrated_job(s, &s.pcb.board.layers(), &b),
            Ok(None)
        )
    }
    // egui tracks modal layers per viewport. A pending Stackup decision
    // must own input in every host, including the shell and floating panels.
    pub(super) fn stack_decision(
        &mut self,
        ui: &mut egui::Ui,
        destination: egui::ViewportId,
    ) -> bool {
        if !self.stack_ui.deciding() {
            return false;
        }
        if ui.ctx().viewport_id() == destination && self.stack_ui.modal(ui.ctx()) {
            self.stack_ui.reset_history();
            self.sync_stack();
        }
        ui.input_mut(|i| i.events.clear());
        ui.disable();
        true
    }
    pub(super) fn publish_stack(&mut self) -> anyhow::Result<ProjectRevision> {
        ensure!(
            !self.stack_ui.deciding(),
            "Finish the Stackup dialog before transferring."
        );
        let rev = self.revision.context("Owner unavailable")?;
        let e = &self.stack_ui;
        ensure!(
            self.stack_writable(),
            "Attach this board to a writable project first"
        );
        ensure!(
            self.state
                .as_ref()
                .is_some_and(|s| Some(s.pcb.id) == e.owner)
                && e.revision == Some(rev),
            "Project changed. Review and reload Stackup first."
        );
        if !e.editing() {
            return Ok(rev);
        }
        ensure!(
            e.draft.invalid.is_empty(),
            "Correct invalid thickness or Dk before transfer."
        );
        ensure!(
            !e.review_z() || e.reviewed,
            "Review and confirm the explicit board thickness in Stackup."
        );
        let response = self.client.execute_with_options(
            rev,
            Command::PublishStack {
                stack: e.draft.rows.clone(),
                details: e.draft.details.clone(),
            },
            self.preferences.optimize_wires,
        )?;
        ensure!(
            response.error_code.is_none(),
            "{}",
            response.error_message.unwrap_or_default()
        );
        self.stack_ui.reset_history();
        self.stack_ui.hidden &= self
            .stack_ui
            .draft
            .rows
            .iter()
            .fold(0, |mask, r| mask | r.layer.bit());
        self.refresh();
        self.status = "Transferred stack · Save All to persist PCB and affected output job".into();
        Ok(response.project_revision)
    }
    pub(super) fn stack_editor(&mut self, ui: &mut egui::Ui, properties: bool) {
        self.sync_stack();
        let writable = self.stack_writable();
        let Some(s) = &self.state else { return };
        let e = &mut self.stack_ui;
        if e.draft.rows.is_empty() {
            ui.label(&e.error);
            return;
        }
        let mut save = false;
        let before = e.draft.clone();
        let selected = e.via;
        let history = (e.undo.len(), e.redo.len());
        if !writable {
            ui.label("Read only · attach to a writable project to edit");
        }
        if !properties {
            if e.revision != self.revision {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::YELLOW, "Project changed · transfer blocked");
                    if Some(s.pcb.id) == e.owner && ui.button("Reload…").clicked() {
                        e.ask(Dialog::Reload)
                    }
                });
            }
            if !e.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &e.error);
            }
            if !e.draft.invalid.is_empty() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Invalid thickness or Dk · correct the red field before transfer",
                );
            }
            if e.review_z() {
                let total = e.total();
                ui.checkbox(
                    &mut e.reviewed,
                    format!(
                        "Replace mechanical {:.3} mm with explicit {:.3} mm",
                        e.effective, total
                    ),
                );
            }
            let mut bottom = ui.available_rect_before_wrap();
            bottom.min.y = (bottom.max.y
                - if ui.available_width() < 340. {
                    54.
                } else {
                    28.
                })
            .max(bottom.min.y);
            let mut tabs = ui.new_child(egui::UiBuilder::new().max_rect(bottom));
            tabs.horizontal_wrapped(|ui| {
                for (i, t) in ["Stackup", "Via Types", "Impedance"].iter().enumerate() {
                    ui.selectable_value(&mut e.tab, i, *t);
                }
                save = ui
                    .add_enabled(writable, egui::Button::new("Save to PCB"))
                    .clicked();
            });
            ui.horizontal_wrapped(|ui| {
                ui.strong(e.summary());
                if ui.button(UNITS[e.unit].0).clicked() {
                    e.cycle()
                }
                ui.add_enabled_ui(writable, |ui| {
                    e.controls(ui, false);
                    e.presets(ui);
                });
            });
            let height = (bottom.top() - ui.cursor().top() - 4.).max(20.);
            if e.tab == 1 {
                section::show(ui, e, s, height);
            }
            egui::ScrollArea::both()
                .id_salt(("stack-editor", e.tab))
                .max_height((bottom.top() - ui.cursor().top() - 4.).max(20.))
                .show(ui, |ui| {
                    ui.add_enabled_ui(writable, |ui| match e.tab {
                        0 => e.grid(ui, s),
                        1 => {
                            lamination(ui, s, &e.draft.rows);
                            types(ui, e)
                        }
                        _ if e.draft.invalid.is_empty() => {
                            electrical(ui, &e.draft.rows, &mut e.width, &mut e.length)
                        }
                        _ => {
                            ui.label(
                                "Correct the invalid stack values before estimating impedance.",
                            );
                        }
                    });
                });
        } else {
            ui.add_enabled_ui(writable, |ui| e.properties(ui, s));
        }
        if history == (e.undo.len(), e.redo.len()) {
            e.record(before);
        }
        if e.deciding() {
            ui.ctx().request_repaint();
        }

        if e.via.is_some() && e.via != selected && !properties {
            self.reveal(PanelTab::Properties);
        }
        if save {
            self.save_tab(Tab::Stackup);
        }
    }
    pub(super) fn stack_keys(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().text_edit_focused()
            || self.stack_ui.deciding()
            || egui::Popup::is_any_open(ui.ctx())
        {
            return;
        }
        let ctrl = |key| free::exact_key(ui, key, |m| m.ctrl && !m.shift && !m.alt);
        if ctrl(egui::Key::Q) {
            self.stack_ui.cycle()
        }
        for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
            if ctrl(key) {
                self.stack_ui.history(redo)
            }
        }
    }
}
fn types(ui: &mut egui::Ui, e: &mut Editor) {
    ui.label("Routing uses the shortest defined span covering both layers, otherwise through. Laser microvias require adjacent layers.");
    ui.label("Select a name for First / Last and Mirror in Properties. Land diameters override routing diameter in µm.");
    let rows = &mut e.draft.rows;
    let names: Vec<_> = rows.iter().map(|r| (r.layer, r.name.clone())).collect();
    for (i, row) in rows.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            if i + 1 < names.len() {
                ui.menu_button(format!("Add via from {}", row.name), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(260.)
                        .show(ui, |ui| {
                            for (end, name) in &names[i + 1..] {
                                if !row.via_types.iter().any(|v| v.end == *end)
                                    && ui.button(name).clicked()
                                {
                                    e.via = Some((i, row.via_types.len()));
                                    row.via_types.push(ViaType {
                                        end: *end,
                                        micro: false,
                                        lands_um: vec![],
                                    });
                                    ui.close()
                                }
                            }
                        });
                });
            }
            let mut remove = None;
            for (k, v) in row.via_types.iter_mut().enumerate() {
                let j = names.iter().position(|(l, _)| *l == v.end);
                ui.horizontal_wrapped(|ui| {
                    let name = if let Some(j) = j {
                        let kind = if v.micro {
                            "Micro"
                        } else if i == 0 && j + 1 == names.len() {
                            "Thru"
                        } else if i == 0 || j + 1 == names.len() {
                            "Blind"
                        } else {
                            "Buried"
                        };
                        format!(
                            "{kind} {}:{} · {} to {}",
                            i + 1,
                            j + 1,
                            row.name,
                            names[j].1
                        )
                    } else {
                        "Missing terminal".into()
                    };
                    ui.selectable_value(&mut e.via, Some((i, k)), name);
                    ui.add_enabled(
                        j == Some(i + 1) || v.micro,
                        egui::Checkbox::new(&mut v.micro, "Microvia"),
                    );
                    if ui
                        .button(if i == 0 && j == Some(names.len() - 1) {
                            "Reset overrides"
                        } else {
                            "Remove"
                        })
                        .clicked()
                    {
                        remove = Some(k);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (n, (l, name)) in names.iter().enumerate() {
                        let mut over = v.lands_um.iter().any(|(k, _)| k == l);
                        if !over && (n < i || j.is_none_or(|j| n > j)) {
                            continue;
                        }
                        if ui.checkbox(&mut over, name).changed() {
                            if over {
                                v.lands_um.push((*l, 650))
                            } else {
                                v.lands_um.retain(|(k, _)| k != l)
                            }
                        }
                        if let Some((_, d)) = v.lands_um.iter_mut().find(|(k, _)| k == l) {
                            ui.add(egui::DragValue::new(d).range(1..=50000));
                        }
                    }
                });
            }
            if let Some(k) = remove {
                row.via_types.remove(k);
                e.via = None
            }
        });
    }
}

fn mirrored(rows: &[StackLayer], i: usize, v: &ViaType) -> Option<(usize, ViaType)> {
    let reflect = |l| rows.iter().rev().position(|r| r.layer == l);
    let first = reflect(v.end)?;
    let mut other = v.clone();
    other.end = rows[rows.len() - 1 - i].layer;
    for (l, _) in &mut other.lands_um {
        *l = rows[reflect(*l)?].layer
    }
    if first == i || rows[first].via_types.iter().any(|t| t.end == other.end) {
        return None;
    }
    Some((first, other))
}
fn type_properties(ui: &mut egui::Ui, e: &mut Editor, i: usize, k: usize) {
    let rows = &mut e.draft.rows;
    let Some(v) = rows.get(i).and_then(|r| r.via_types.get(k)).cloned() else {
        return;
    };
    let Some(j) = rows.iter().position(|r| r.layer == v.end) else {
        return;
    };
    ui.heading(format!("Via Type {}:{}", i + 1, j + 1));
    let (mut first, mut last) = (i, j);
    for (label, index) in [("First", &mut first), ("Last", &mut last)] {
        egui::ComboBox::from_label(label)
            .selected_text(&rows[*index].name)
            .show_ui(ui, |ui| {
                for (n, row) in rows.iter().enumerate() {
                    ui.selectable_value(index, n, &row.name);
                }
            });
    }
    if (first, last) != (i, j) {
        if first >= last
            || v.micro && last != first + 1
            || rows[first]
                .via_types
                .iter()
                .any(|t| t.end == rows[last].layer)
            || v.lands_um
                .iter()
                .any(|(l, _)| !rows[first..=last].iter().any(|r| r.layer == *l))
        {
            e.error="Choose an unused ordered span containing all overrides. Microvias require adjacent layers.".into();
        } else {
            let mut item = rows[i].via_types.remove(k);
            item.end = rows[last].layer;
            e.via = Some((first, rows[first].via_types.len()));
            rows[first].via_types.push(item);
        }
        return;
    }
    let pair = mirrored(rows, i, &v);
    if ui
        .add_enabled(
            e.draft.details.symmetry && pair.is_some(),
            egui::Button::new("Mirror"),
        )
        .on_disabled_hover_text(
            "Enable Stack Symmetry and choose a distinct, unused opposite span.",
        )
        .clicked()
        && let Some((n, item)) = pair
    {
        rows[n].via_types.push(item)
    }
}
fn electrical(ui: &mut egui::Ui, rows: &[StackLayer], width: &mut String, length: &mut String) {
    ui.label("Estimates assume continuous adjacent reference planes and uniform dielectric. Verify with your fabricator.");
    ui.horizontal(|ui| {
        ui.label("Trace width (µm)");
        ui.add(egui::TextEdit::singleline(width).desired_width(72.));
        ui.label("Length (mm)");
        ui.add(egui::TextEdit::singleline(length).desired_width(72.));
    });
    let parse = |value: &str, max: f64| {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|&x| x > 0. && x <= max)
    };
    let (Some(width), Some(length)) = (parse(width, 50000.), parse(length, 10000.)) else {
        ui.colored_label(
            ui.visuals().error_fg_color,
            "Enter positive width up to 50000 µm and length up to 10000 mm.",
        );
        return;
    };
    for (i, r) in rows.iter().enumerate().filter(|(_, r)| r.plane.is_none()) {
        let inner = i > 0 && i + 1 < rows.len();
        let d = if i == rows.len() - 1 { &rows[i - 1] } else { r };
        if inner
            && (rows[i - 1]
                .dielectric_um
                .nm()
                .abs_diff(r.dielectric_um.nm())
                > 1000
                || rows[i - 1].dk_milli != r.dk_milli)
        {
            ui.label(format!(
                "{} · asymmetric stripline outside estimate",
                r.name
            ));
            continue;
        }
        if let Some((z, delay)) = estimate(
            f64::from(d.dk_milli) / 1000.,
            d.dielectric_um.um(),
            width,
            r.copper_um.um(),
            inner,
        ) {
            ui.label(format!(
                "{} · Dk {:.3} · {} · {z:.2} Ω · {delay:.2} ps/mm · {:.1} ps",
                r.name,
                f64::from(d.dk_milli) / 1000.,
                if inner {
                    "Symmetric stripline"
                } else {
                    "Microstrip"
                },
                delay * length
            ));
        } else {
            ui.label(format!("{} · outside estimate", r.name));
        }
    }
}

pub(super) fn visible_land(layers: u64, visible: u64, active: Layer) -> Option<Layer> {
    let shown = layers & visible;
    if shown & active.bit() != 0 {
        return Some(active);
    }
    match shown.trailing_zeros() {
        0 => Some(Layer::TopCopper),
        1 => Some(Layer::BottomCopper),
        64 => None,
        bit => Some(Layer::Inner((bit - 1) as u8)),
    }
}
fn lamination(ui: &mut egui::Ui, s: &ProjectState, rows: &[StackLayer]) {
    let check = eda_engine::checks::lamination::review(&s.pcb, rows, true);
    ui.strong("Lamination review · defined and placed vias");
    ui.label("Mechanical drilling before pressing · confirm the build with your fabricator.");
    if check.invalid {
        ui.colored_label(
            Color32::YELLOW,
            "Check removed or reordered layers and microvia adjacency.",
        );
    }
    if !check.micro.is_empty() {
        ui.label(format!(
            "Microvias require separate process review · {}",
            check.micro.join(", ")
        ));
    }
    if check.warnings.is_empty() && !check.invalid {
        if let Some(name) = check.alignment {
            ui.label(name);
        } else if check.stages.is_empty() {
            ui.label("No partial mechanical spans to check.");
        } else {
            ui.label("Odd layer count · core alignment requires manual review.");
        }
        for (i, pairs) in check.stages.iter().enumerate() {
            ui.label(format!(
                "Drill and plate stage {} · {}",
                i + 1,
                pairs.join(", ")
            ));
        }
    } else {
        for w in check.warnings.iter().take(4) {
            ui.colored_label(Color32::YELLOW, &w.explanation);
        }
        if check.warnings.len() > 4 {
            ui.label(format!(
                "{} more warnings. Resolve the first conflicts and recheck.",
                check.warnings.len() - 4
            ));
        }
    }
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawing_reference_survives_draft_removal_add_and_presets() {
        use eda_engine::publishing::{Book, Drawing, Film, Kind, Object};
        let s = eda_engine::fixture::power_io();
        let mut d = Drawing::new(&s, "Reference");
        let mut view = Object::new(Kind::Fabrication, [10., 20.]);
        view.film = Film::Copper(Layer::Inner(1));
        d.sheets[0].items.push(view);
        let book = Book {
            documents: vec![d],
            ..Default::default()
        };
        let protected = DrawingFoils::from_book(&book);
        let mut rows = preset(4);
        assert!(!protected.replaceable());
        assert!(!protected.free(rows[1].layer));
        assert!(protected.free(rows[2].layer));
        // Even a preexisting missing reference must not be reused by Add.
        rows.remove(1);
        assert_eq!(protected.next(&rows).unwrap().layer, Layer::Inner(3));
        assert_eq!(
            DrawingFoils::default().next(&rows).unwrap().layer,
            Layer::Inner(1)
        );
    }
    #[test]
    fn inactive_inner_pad_remains_visible_until_hidden() {
        assert_eq!(visible_land(8, 15, Layer::TopCopper), Some(Layer::Inner(2)));
        assert_eq!(visible_land(8, 7, Layer::TopCopper), None);
        assert_eq!(visible_land(15, 15, Layer::Inner(1)), Some(Layer::Inner(1)));
        assert_eq!(visible_land(5, 10, Layer::BottomCopper), None);
    }
}
