//! Project members browse the session snapshot. Only component commands write it.
use super::*;
use crate::desktop::surface;
use eda_engine::library::authoring as lib;
use eda_model::{Footprint, Symbol};
use egui::{Key, Modifiers, vec2};
mod geometry;
mod locate;
use geometry::Primitive;
const TITLES: [&str; 2] = ["SCH Library", "PCB Library"];

#[derive(Default)]
pub(super) struct Browser {
    locate: locate::Locate,
    levels: query_panel::Levels,
    toolbar: graphical::Toolbar,
    readonly: bool,
    loose: bool,
    pub(super) tools: Option<footprint_library::Request>,
    hidden: bool,
    entries: List<Id>,
    details: List<usize>,
    collapsed: HashSet<Id>,
    owner: Option<(Id, u64)>,
    filter: Filter,
    camera: Option<Camera>,
    zoom_to: bool,
    magnify: Option<f32>,
    detail_focus: bool,
    context_hit: Option<usize>,
    confirm: Option<(ProjectRevision, Vec<Id>, Vec<String>)>,
    inspection: Option<String>,
}
#[derive(Default)]
pub(super) struct List<K> {
    mask: String,
    prefix: String,
    pub(super) active: Option<K>,
    anchor: Option<K>,
    pub(super) selected: Vec<K>,
    pub(super) reveal: bool,
    pub(super) compact: bool,
    columns: Vec<usize>,
    sort: Option<(usize, bool)>,
}
pub(super) struct Row<K> {
    pub(super) key: K,
    pub(super) cells: Vec<String>,
    pub(super) family: Option<Id>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Add,
    SetDefault,
    Edit,
    Delete,
    Properties,
    Place,
}
use Action::*;

fn mask(name: &str, mask: &str) -> bool {
    let name = name.to_lowercase();
    let pattern = mask.trim().to_lowercase();
    if !pattern.contains('*') {
        return name.contains(&pattern);
    }
    let mut rest = name.as_str();
    for (i, p) in pattern.split('*').enumerate() {
        let Some(j) = rest.find(p) else { return false };
        if i == 0 && j != 0 {
            return false;
        }
        rest = &rest[j + p.len()..];
    }
    true
}
impl<K: Copy + Eq + std::hash::Hash + Default> List<K> {
    pub(super) fn click(&mut self, key: K, keys: &[K], mods: Modifiers, context: bool) {
        if context && self.selected.contains(&key) {
            self.active = Some(key);
            return;
        }
        if !context
            && mods.shift
            && let Some(i) = keys.iter().position(|x| Some(*x) == self.anchor)
            && let Some(j) = keys.iter().position(|x| *x == key)
        {
            self.selected = keys[i.min(j)..=i.max(j)].to_vec();
        } else {
            self.anchor = Some(key);
            if context || !mods.command && !mods.ctrl {
                self.selected.clear();
            }
            if self.selected.contains(&key) {
                self.selected.retain(|k| *k != key);
                if self.active == Some(key) {
                    self.active = self.selected.last().copied();
                }
                return;
            }
            self.selected.push(key);
        }
        self.active = Some(key);
    }
    pub(super) fn retain(&mut self, keys: &[K]) {
        let visible: HashSet<_> = keys.iter().copied().collect();
        self.selected.retain(|x| visible.contains(x));
        if !self.active.is_some_and(|x| self.selected.contains(&x)) {
            self.active = self.selected.last().copied();
        }
        if self.anchor.is_some_and(|x| !visible.contains(&x)) {
            self.anchor = None;
        }
    }
    pub(super) fn all(&mut self, keys: &[K]) {
        self.selected = keys.to_vec();
        self.active = self.active.or_else(|| keys.first().copied());
        self.anchor = self.active;
    }
    pub(super) fn navigate(&mut self, keys: &[K], key: Key, mods: Modifiers) {
        let current = keys.iter().position(|k| Some(*k) == self.active);
        let i = match key {
            Key::Home => 0,
            Key::End => keys.len().saturating_sub(1),
            Key::ArrowUp | Key::ArrowLeft => current.unwrap_or_default().saturating_sub(1),
            _ => current.map_or(0, |i| i + 1),
        };
        if let Some(k) = keys.get(i) {
            self.click(*k, keys, mods, false);
            self.reveal = true;
        }
    }
    fn keyboard(&mut self, ui: &egui::Ui, rows: &[Row<K>], keys: &[K]) {
        for event in ui.input(|i| i.events.clone()) {
            match event {
                egui::Event::Key {
                    key: Key::A,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command || modifiers.ctrl => {
                    self.all(keys);
                    continue;
                }
                egui::Event::Key {
                    key: key @ (Key::Home | Key::End | Key::ArrowUp | Key::ArrowDown),
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    self.prefix.clear();
                    self.navigate(keys, key, modifiers);
                    continue;
                }
                egui::Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    self.prefix.pop();
                }
                egui::Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    self.prefix.clear();
                }
                egui::Event::Text(t) => self.prefix.push_str(&t),
                _ => continue,
            }
            if !self.prefix.is_empty()
                && let Some(r) = rows.iter().find(|r| {
                    r.cells[0]
                        .to_lowercase()
                        .starts_with(&self.prefix.to_lowercase())
                })
            {
                self.click(r.key, keys, Modifiers::NONE, false);
                self.reveal = true;
            }
        }
    }
    fn search(&mut self, ui: &mut egui::Ui, label: &str) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.add(
                egui::TextEdit::singleline(&mut self.mask)
                    .hint_text("Filter (*)")
                    .desired_width((ui.available_width() - 56.).max(35.)),
            );
            if ui.small_button("×").on_hover_text("Clear mask").clicked() {
                self.mask.clear();
            }
        });
    }
    pub(super) fn prepare(&mut self, rows: &mut Vec<Row<K>>) -> Vec<K> {
        rows.retain(|r| mask(&r.cells[0], &self.mask));
        if let Some((column, descending)) = self.sort {
            rows.sort_by(|a, b| {
                let (a, b) = (&a.cells[column], &b.cells[column]);
                let cmp = match (a.parse::<i64>(), b.parse::<i64>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    _ => a.to_lowercase().cmp(&b.to_lowercase()),
                };
                if descending { cmp.reverse() } else { cmp }
            });
        }
        let keys: Vec<_> = rows.iter().map(|r| r.key).collect();
        self.retain(&keys);
        keys
    }
    pub(super) fn table(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[Row<K>],
        headers: &[&str],
        height: f32,
        mut response: impl FnMut(&egui::Response, &Row<K>),
    ) {
        if self.columns.is_empty() {
            self.columns = (0..headers.len()).collect();
        }
        let keys: Vec<_> = rows.iter().map(|r| r.key).collect();
        let widths: Vec<_> = headers
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let n = rows
                    .iter()
                    .map(|r| r.cells[i].chars().count())
                    .max()
                    .unwrap_or(0)
                    .max(h.len() + 2);
                if self.compact {
                    let minimum = h.len() as f32 * 6.5 + 17.;
                    (n as f32 * 6.5 + 9.).clamp(minimum, minimum.max(145.))
                } else {
                    (n as f32 * 8. + 20.).clamp(74., 235.)
                }
            })
            .collect();
        egui::ScrollArea::both()
            .id_salt(headers[0])
            .auto_shrink([false, false])
            .max_height(height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                if self.compact {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.spacing_mut().button_padding.x = 2.;
                    ui.style_mut().override_font_id = Some(egui::FontId::proportional(12.));
                }
                ui.horizontal(|ui| {
                    for (pos, i) in self.columns.clone().into_iter().enumerate() {
                        let down = self.sort == Some((i, true));
                        let suffix = if down {
                            " ▼"
                        } else if self.sort == Some((i, false)) {
                            " ▲"
                        } else {
                            ""
                        };
                        let h = ui.add_sized(
                            [widths[i], 21.],
                            egui::Button::new(format!("{}{suffix}", headers[i]))
                                .sense(Sense::click_and_drag()),
                        );
                        if h.clicked() {
                            self.sort = Some((i, self.sort == Some((i, false))));
                        }
                        h.dnd_set_drag_payload((headers[0].to_owned(), pos));
                        if let Some(p) = h.dnd_release_payload::<(String, usize)>()
                            && p.0 == headers[0]
                        {
                            self.columns.swap(p.1, pos);
                        }
                        h.context_menu(|ui| {
                            if ui
                                .add_enabled(pos > 0, egui::Button::new("Move left"))
                                .clicked()
                            {
                                self.columns.swap(pos, pos - 1);
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    pos + 1 < headers.len(),
                                    egui::Button::new("Move right"),
                                )
                                .clicked()
                            {
                                self.columns.swap(pos, pos + 1);
                                ui.close();
                            }
                        });
                    }
                });
                for row in rows {
                    let (rect, r) = ui.allocate_exact_size(
                        vec2(
                            widths.iter().sum::<f32>()
                                + (headers.len() - 1) as f32 * ui.spacing().item_spacing.x,
                            21.,
                        ),
                        Sense::click(),
                    );
                    if r.clicked() || r.secondary_clicked() {
                        self.prefix.clear();
                        self.click(
                            row.key,
                            &keys,
                            ui.input(|i| i.modifiers),
                            r.secondary_clicked(),
                        );
                    }
                    if self.selected.contains(&row.key) || r.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            2.,
                            if self.selected.contains(&row.key) {
                                ui.visuals().selection.bg_fill
                            } else {
                                ui.visuals().faint_bg_color
                            },
                        );
                    }
                    if self.active == Some(row.key) {
                        ui.painter().rect_stroke(
                            rect,
                            2.,
                            (1., ui.visuals().strong_text_color()),
                            egui::StrokeKind::Inside,
                        );
                        if self.reveal {
                            r.scroll_to_me(None);
                            self.reveal = false;
                        }
                    }
                    let mut x = rect.left();
                    for &i in &self.columns {
                        let cell =
                            Rect::from_min_size(egui::pos2(x, rect.top()), vec2(widths[i], 21.));
                        ui.painter().with_clip_rect(cell).text(
                            cell.left_center() + vec2(4., 0.),
                            egui::Align2::LEFT_CENTER,
                            &row.cells[i],
                            egui::FontId::proportional(13.),
                            ui.visuals().text_color(),
                        );
                        x += widths[i] + ui.spacing().item_spacing.x;
                    }
                    response(&r, row);
                    r.on_hover_text(row.cells.join(" · "));
                }
                if rows.is_empty() {
                    ui.label("No matching entries");
                }
            });
    }
}
#[derive(Default)]
struct Filter {
    query: bool,
    excluded: HashSet<String>,
    mode: usize,
    cleared: bool,
    select_off: bool,
    zoom_off: bool,
    keep: bool,
    // None is unrestricted. An active filter can match zero occurrences.
    applied: Option<HashSet<usize>>,
}
impl Filter {
    fn allowed(&self, i: usize) -> bool {
        self.cleared || self.mode == 0 || self.applied.as_ref().is_none_or(|set| set.contains(&i))
    }
    fn apply_selection(&mut self, selected: &[usize], visible: &[usize], total: usize) {
        if self.query {
            return;
        }
        self.applied = if !selected.is_empty() {
            Some(selected.iter().copied().collect())
        } else if visible.len() != total {
            Some(visible.iter().copied().collect())
        } else {
            None
        };
        self.cleared = false;
    }
}
fn description(s: &Symbol) -> String {
    s.import
        .as_ref()
        .and_then(|o| {
            o.parameters
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("description"))
        })
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}
fn component(s: &ProjectState, id: Id, pcb: bool) -> anyhow::Result<Id> {
    let symbol = if pcb {
        s.symbols
            .symbols
            .iter()
            .find(|v| v.import.as_ref().is_some_and(|o| o.footprint_id == id))
            .map(|v| v.id)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "No paired component. Add a custom component or edit the source library"
                )
            })?
    } else {
        id
    };
    lib::owned(s, symbol)?;
    Ok(symbol)
}
fn properties(s: &ProjectState, id: Id, pcb: bool) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    let mut models = HashSet::new();
    for (key, label) in [
        ("extension.kicad_libraries", "KiCad source"),
        ("extension.kicad_footprint_hints", "Source footprint hint"),
    ] {
        if let Some(value) = s
            .manifest
            .extensions
            .get(key)
            .and_then(|m| m.get(&id.to_string()))
            .and_then(|v| serde_json::from_str::<String>(v).ok())
            .filter(|v| !v.is_empty())
        {
            let _ = writeln!(text, "{label} · {value}");
        }
    }
    if pcb {
        models.insert(id);
    }
    for sym in &s.symbols.symbols {
        let related = sym
            .import
            .as_ref()
            .is_some_and(|o| o.footprint_id == id || o.alternate_footprint_ids.contains(&id));
        if (pcb && related) || (!pcb && sym.id == id) {
            let _ = writeln!(
                text,
                "Symbol {} · {}\n{} pins · {} graphics · {} annotations",
                sym.name,
                sym.id,
                sym.pins.len(),
                sym.artwork.len(),
                sym.annotations.len()
            );
            if let Some(source) = s
                .manifest
                .extensions
                .get("extension.free_source")
                .and_then(|m| m.get(&sym.id.to_string()))
                .and_then(|v| serde_json::from_str::<String>(v).ok())
            {
                let _ = writeln!(text, "Independent symbol copy · {source}");
            }
            if let Some(o) = &sym.import {
                let _ = writeln!(
                    text,
                    "{} · {} · revision {}\nPrefix {} · Footprint {}",
                    o.provider,
                    o.device_key,
                    o.revision,
                    o.prefix,
                    if o.footprint_id.is_nil() {
                        "unassigned".to_owned()
                    } else {
                        o.footprint_id.to_string()
                    }
                );
                for alt in &o.alternate_footprint_ids {
                    let _ = writeln!(text, "Alternate footprint {alt}");
                }
                for (k, v) in &o.parameters {
                    let _ = writeln!(text, "{k} · {v}");
                }
                for body in &o.bodies {
                    let _ = writeln!(
                        text,
                        "3D body · {:.4} × {:.4} × {:.4} mm · Standoff {:.4} mm",
                        lib::length(body.width),
                        lib::length(body.depth),
                        lib::length(body.height),
                        lib::length(body.standoff)
                    );
                }
                if let Some(step) = &o.step_model {
                    let _ = writeln!(text, "3D model {} · {}", step.name, step.placement);
                }
                for m in &o.spice_models {
                    let _ = writeln!(text, "Simulation · {} · {}", m.definition, m.source);
                }
                models.insert(o.footprint_id);
                models.extend(&o.alternate_footprint_ids);
            } else {
                text.push_str("No library model link stored\n");
            }
        }
    }
    for c in &s.symbols.catalog_parts {
        if if pcb {
            c.footprint_id == id
        } else {
            c.symbol_id == id
        } {
            let _ = writeln!(
                text,
                "Catalog {} · {} · {} → {}",
                c.supplier, c.order_code, c.symbol_id, c.footprint_id
            );
            models.insert(c.footprint_id);
        }
    }
    for f in s
        .footprints
        .footprints
        .iter()
        .filter(|f| models.contains(&f.id))
    {
        if let Some(id) = &f.details.kicad_id {
            let _ = writeln!(
                text,
                "KiCad footprint · {id} · Original library not validated"
            );
        }
        if let Some(units) = &f.details.units {
            let _ = writeln!(text, "Footprint units · {}", units.len());
            for u in units {
                let _ = writeln!(text, "{} · {}", u.name, u.pins.join(", "));
            }
            for issue in f.unit_issues() {
                let _ = writeln!(text, "Review · {issue}");
            }
        }
        let _ = writeln!(
            text,
            "Footprint {} · {}\n{} pads · {} primitives · 3D model {}\nFootprint description, type, height, area and parameters unavailable",
            f.name,
            f.id,
            geometry::count(f).0,
            geometry::count(f).1,
            f.details
                .step
                .as_ref()
                .map_or("unavailable", |m| m.name.as_str())
        );
    }
    if let Err(e) = component(s, id, pcb) {
        let _ = writeln!(text, "Read only · {e}");
    }
    text
}
impl DesktopApp {
    pub(super) fn library_summary(&mut self, ui: &mut egui::Ui) {
        if let Some(i) = self.tab.library()
            && let Some(s) = &self.state
            && let Some(id) = self.libraries[i].entries.active
        {
            ui.label(properties(s, id, i == 1));
            if let Some(s) = self.state.clone() {
                self.connection_button(
                    ui,
                    &s,
                    id,
                    if i == 1 {
                        jumpers::Kind::Footprint
                    } else {
                        jumpers::Kind::Symbol
                    },
                );
            }
        }
    }
    pub(super) fn project_library(&mut self, ui: &mut egui::Ui, i: usize) {
        self.library_part(ui, i, false)
    }
    pub(super) fn library_list(&mut self, ui: &mut egui::Ui, i: usize) {
        self.library_part(ui, i, true)
    }
    fn library_part(&mut self, ui: &mut egui::Ui, i: usize, list: bool) {
        let Some(s) = &self.state else { return };
        let pcb = i == 1;
        let browser = &mut self.libraries[i];
        let action = ui
            .push_id((TITLES[i], list), |ui| browser.show(ui, s, pcb, Some(list)))
            .inner;
        if let Some(request) = browser.tools.take() {
            self.footprint_request(request);
            return;
        }
        if action == Some(Add) {
            let mut editor = component_editor::Editor::new();
            editor.project(pcb, self.revision);
            self.component_editor = Some(editor);
            return;
        }
        let Some(id) = browser.entries.active else {
            return;
        };
        match action {
            Some(SetDefault) => {
                self.execute(Command::SetPlacementMode { symbol_id: id });
            }
            Some(Delete) => {
                let mut names = Vec::new();
                let mut symbols = Vec::new();
                for &item in &browser.entries.selected {
                    match component(s, item, pcb) {
                        Err(e) => {
                            browser.inspection = Some(format!("Cannot delete selection · {e}"));
                            return;
                        }
                        Ok(symbol) => {
                            symbols.push(symbol);
                            let part = lib::owned(s, symbol).unwrap();
                            names.push(format!(
                                "{} + {} · {}",
                                part.symbol.name, part.footprint.name, symbol
                            ));
                        }
                    }
                }
                if let Some(rev) = self.revision {
                    browser.confirm = Some((rev, symbols, names));
                }
            }
            Some(Edit) => match component(s, id, pcb).and_then(|id| lib::owned(s, id)) {
                Ok(part) => {
                    let mut editor = component_editor::Editor::edit(part);
                    editor.project(pcb, self.revision);
                    self.component_editor = Some(editor);
                }
                Err(_) => browser.inspection = Some(properties(s, id, pcb)),
            },
            Some(Properties) => browser.inspection = Some(properties(s, id, pcb)),
            Some(Place) if !pcb => self.place_library(id),
            _ => {}
        }
    }
    pub(super) fn project_library_dialog(&mut self, ctx: &egui::Context) {
        let Some(i) = self.tab.library() else { return };
        let b = &mut self.libraries[i];
        if b.inspection.is_some() {
            b.inspection_dialog(ctx);
        } else if let Some((revision, symbols, names)) = b.confirm.take() {
            let mut yes = false;
            let mut cancel = false;
            let r = surface::dialog(ctx, "delete_paired").show(ctx, |ui| {
                ui.heading("Delete paired components?");
                egui::ScrollArea::vertical()
                    .max_height(260.)
                    .show(ui, |ui| {
                        for n in &names {
                            ui.label(n);
                        }
                    });
                ui.horizontal(|ui| {
                    yes = ui.button("Delete").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
            if yes {
                if self.revision != Some(revision) {
                    self.status = "Project changed. Select components again.".into();
                } else if !self.execute_result(Command::DeleteCustomParts { symbols }) {
                    self.libraries[i].inspection = Some(self.status.clone());
                }
            } else if !cancel && !r.should_close() {
                b.confirm = Some((revision, symbols, names));
            }
        }
    }
    pub(super) fn place_library(&mut self, id: Id) {
        if self.document_status() != self.revision {
            self.refresh();
            self.status = "Project changed. Select the symbol again.".into();
            return;
        }
        let Some(s) = self.state.as_ref() else { return };
        let Some(sym) = s.symbols.symbols.iter().find(|x| x.id == id) else {
            self.status = "Symbol removed".into();
            return;
        };
        let id = graphical::preferred(&s.symbols.symbols, sym).id;
        let exclude = sym.simulation_excluded_by_default();
        if eda_engine::generic::family_of(sym).is_some() {
            self.status = "Configure generic parts in Components before placement".into();
            return;
        }
        let name = eda_engine::library::datasheets::placement_value(sym).to_owned();
        if let Some(EditorView::Other(owner, navigation::ProjectView::Tab(tab))) =
            self.free.target(&self.documents.nav)
        {
            if let Err(e) = self.place_foreign(owner, tab, id) {
                self.open_feedback(format!("{e:#}"));
            }
            return;
        }
        let Some(navigation::EditorView::Document(target)) = self.free.target(&self.documents.nav)
        else {
            self.project_to_free(id);
            return;
        };
        if self.document_id(target).is_none() {
            self.open_feedback("Unresolved target · activate another sheet".into());
            return;
        }
        self.select_tab(target);
        if self.tab != target {
            return;
        }
        let Some(s) = self.state.as_ref() else { return };
        self.designator = next_designator(
            s,
            self.documents
                .full_schematic
                .as_ref()
                .unwrap_or(&s.schematic),
            id,
        );
        self.placement_catalog = None;
        self.placement_package = None;
        self.placement_footprint = None;
        self.offline.pending = None;
        self.symbol = Some(id);
        self.placement_options = Default::default();
        self.placement_options.exclude_from_sim = exclude;
        self.preview_pin = None;
        self.value = name;
        self.preview_rotation = 0;
        self.preview_mirrored = false;
        self.tool = Tool::Component;
        self.selection.replace(None);
        self.placement_paused = false;
        self.status = format!(
            "Place component · {} · {} · Esc to cancel",
            self.document_name(target),
            self.client.record.manifest_path.display()
        );
    }
}
fn entries(s: &ProjectState, pcb: bool, collapsed: &HashSet<Id>) -> Vec<Row<Id>> {
    if pcb {
        return s
            .footprints
            .footprints
            .iter()
            .map(|f| {
                let (pads, total) = geometry::count(f);
                Row {
                    key: f.id,
                    cells: vec![f.name.clone(), pads.to_string(), total.to_string()],
                    family: None,
                }
            })
            .collect();
    }
    s.symbols
        .symbols
        .iter()
        .filter_map(|x| {
            if x.unit
                .is_some_and(|u| u.family != x.id && collapsed.contains(&u.family))
            {
                return None;
            }
            let name = x.unit.map_or_else(
                || x.name.clone(),
                |u| {
                    format!(
                        "{} · {} · {}",
                        component_identity(s, x).0,
                        u.suffix(),
                        x.mode_label()
                    )
                },
            );
            Some(Row {
                key: x.id,
                cells: vec![name, description(x)],
                family: x.unit.map(|u| u.family),
            })
        })
        .collect()
}
fn actions(readonly: bool, ui: &mut egui::Ui, pcb: bool, selected: bool) -> Option<Action> {
    for (label, a) in [
        ("Add", Add),
        ("Edit", Edit),
        ("Delete", Delete),
        ("Properties", Properties),
        ("Place", Place),
    ] {
        if readonly && a != Properties {
            continue;
        }
        if pcb && a == Place {
            continue;
        }
        if ui
            .add_enabled(a == Add || selected, egui::Button::new(label).small())
            .clicked()
        {
            return Some(a);
        }
    }
    None
}
fn footprint_tools(
    ui: &mut egui::Ui,
    request: &mut Option<footprint_library::Request>,
    loose: bool,
    readonly: bool,
) {
    if readonly {
        return;
    }
    if loose {
        footprint_library::tools(ui, request);
    } else if ui.button("Footprint Wizard…").clicked() {
        *request = Some(footprint_library::Request::Wizard);
        ui.close();
    }
}
impl Browser {
    pub(super) fn set_levels(&mut self, mask: u8, dim: u8) {
        self.levels.mask = mask;
        self.levels.dim = dim;
    }
    pub(super) fn current_id(&self) -> Option<Id> {
        self.entries.active
    }
    pub(super) fn select(&mut self, id: Id) {
        self.entries.click(id, &[id], Modifiers::NONE, false);
        self.owner = None;
        self.camera = None;
    }
    pub(super) fn snapshot(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        pcb: bool,
    ) -> Option<(Action, Vec<Id>)> {
        self.loose = true;
        if self.hidden && ui.button("Show library panel").clicked() {
            self.hidden = false;
        }
        let action = self.show(ui, s, pcb, None);
        if action == Some(Properties)
            && let Some(id) = self.entries.active
        {
            self.inspection = Some(properties(s, id, pcb));
        }
        self.inspection_dialog(ui.ctx());
        let a = action?;
        let ids = match a {
            Delete if self.entries.active.is_some() => self.entries.selected.clone(),
            Add => vec![],
            _ => vec![self.entries.active?],
        };
        Some((a, ids))
    }
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        pcb: bool,
        list: Option<bool>,
    ) -> Option<Action> {
        let mut action = None;
        let mut rows = entries(s, pcb, &self.collapsed);
        let mut nav = None;
        let keyboard = !ui.ctx().text_edit_focused()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && ui.is_enabled();
        if pcb && keyboard {
            for k in [Key::ArrowLeft, Key::ArrowRight] {
                if ui.input_mut(|i| i.consume_key(Modifiers::ALT, k)) {
                    nav = Some(k);
                }
            }
        }
        if list.unwrap_or(!self.hidden) {
            let mut draw = |ui: &mut egui::Ui| {
                ui.horizontal(|ui| {
                    ui.strong(TITLES[usize::from(pcb)]);
                    if self.loose && ui.small_button("Hide").clicked() {
                        self.hidden = true;
                    }
                    if ui.small_button("Select All").clicked() {
                        self.detail_focus = false;
                        let keys = self.entries.prepare(&mut rows);
                        self.entries.all(&keys);
                    }
                });
                self.entries.search(ui, "Filter");
                let keys = self.entries.prepare(&mut rows);
                if keyboard && !self.detail_focus {
                    self.entries.keyboard(ui, &rows, &keys);
                    if ui.input(|i| i.key_pressed(Key::Delete)) {
                        action = Some(Delete);
                    }
                }
                if !self.entries.prefix.is_empty() {
                    ui.label(format!("Jump · {}", self.entries.prefix));
                }
                let mut toggle = None;
                let mut all = false;
                self.entries.table(
                    ui,
                    &rows,
                    if pcb {
                        &["Name", "Pads", "Primitives"]
                    } else {
                        &["Design Item ID", "Description"]
                    },
                    (ui.available_height() * 0.31).max(60.),
                    |r, row| {
                        if r.clicked() || r.secondary_clicked() {
                            self.detail_focus = false;
                        }
                        if r.double_clicked() {
                            action = Some(if pcb && !self.loose { Properties } else { Edit });
                        }
                        r.context_menu(|ui| {
                            if pcb {
                                footprint_tools(ui, &mut self.tools, self.loose, self.readonly);
                            }
                            if let Some(a) = actions(self.readonly, ui, pcb, true) {
                                action = Some(a);
                                ui.close();
                            }
                            if ui.button("Select All").clicked() {
                                all = true;
                                ui.close();
                            }
                            if let Some(family) = row.family
                                && ui
                                    .button(if self.collapsed.contains(&family) {
                                        "Expand parts"
                                    } else {
                                        "Collapse parts"
                                    })
                                    .clicked()
                            {
                                toggle = Some(family);
                                ui.close();
                            }
                        });
                    },
                );
                if all {
                    self.entries.all(&keys);
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(a) = actions(self.readonly, ui, pcb, self.entries.active.is_some())
                    {
                        action = Some(a);
                    }
                    if let Some(family) = rows
                        .iter()
                        .find(|x| Some(x.key) == self.entries.active)
                        .and_then(|x| x.family)
                        && ui
                            .small_button(if self.collapsed.contains(&family) {
                                "Expand parts"
                            } else {
                                "Collapse parts"
                            })
                            .clicked()
                    {
                        toggle = Some(family);
                    }
                });
                if let Some(f) = toggle {
                    if !self.collapsed.remove(&f) {
                        self.collapsed.insert(f);
                    }
                    self.entries.click(f, &keys, Modifiers::NONE, false);
                }
                self.move_item(nav.take(), &keys);
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("primitive_panel")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(id) = self.entries.active {
                            let items = self.sync(s, id, pcb);
                            self.primitive_panel(ui, &items, pcb, keyboard);
                        }
                    });
            };
            if list.is_some() {
                draw(ui);
                return action;
            }

            egui::Panel::left(("library_list", pcb))
                .resizable(true)
                .default_size(306.)
                .size_range(195. ..=(ui.available_width() - 100.).clamp(195., 700.))
                .show(ui, draw);
        }
        let keys = self.entries.prepare(&mut rows);
        self.move_item(nav, &keys);
        if !pcb
            && let Some(current) = s
                .symbols
                .symbols
                .iter()
                .find(|x| Some(x.id) == self.entries.active)
        {
            let (id, save) = self
                .toolbar
                .show(ui, &s.symbols.symbols, current, !self.readonly);
            if save {
                action = Some(SetDefault);
            }
            if id != current.id {
                if !keys.contains(&id) {
                    self.entries.mask.clear();
                }
                if let Some(u) = current.unit {
                    self.collapsed.remove(&u.family);
                }
                self.select(id);
                self.entries.reveal = true;
            }
        }
        if let Some(id) = self.entries.active {
            let items = self.sync(s, id, pcb);
            let symbol = s.symbols.symbols.iter().find(|x| x.id == id);
            let name = rows
                .iter()
                .find(|r| r.key == id)
                .map(|r| r.cells[0].as_str())
                .unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                if self.loose {
                    ui.menu_button("Edit", |ui| self.locate_menu(ui));
                }
                ui.strong(name);
                if ui.small_button("Fit").clicked() {
                    self.camera = None;
                }
                if pcb
                    && ui
                        .selectable_label(self.magnify.is_some(), "Magnify")
                        .clicked()
                {
                    self.magnify = if self.magnify.is_some() {
                        None
                    } else {
                        Some(2.)
                    };
                }
            });
            if pcb && let Some(f) = s.footprints.footprints.iter().find(|x| x.id == id) {
                let d = &f.details;
                if d.physical.is_some()
                    || d.step.is_some()
                    || !d.legend_text.is_empty()
                    || d.drawings.iter().any(|l| l.text.is_some())
                {
                    ui.small("2D preview only · 3D and physical models, text sources and drawing text are not rendered separately.");
                }
            }
            self.locate_controls(ui, s, id, &items, pcb, keyboard);
            if self.entries.active != Some(id) {
                return None;
            }
            let editor = symbol.map(graphical::library_view);
            let (next, a) = self.canvas(ui, editor.as_deref(), &items, keyboard);
            self.move_item(next, &keys);
            if a.is_some() {
                action = a;
            }
        } else {
            ui.label("Select a library entry to inspect its geometry.");
        }
        action
    }
    fn move_item(&mut self, key: Option<Key>, keys: &[Id]) {
        if let Some(k) = key {
            self.entries.navigate(keys, k, Modifiers::NONE);
            self.detail_focus = false;
        }
    }
    fn sync<'a>(&mut self, s: &'a ProjectState, id: Id, pcb: bool) -> Vec<Primitive<'a>> {
        let owner = (
            id,
            if pcb {
                s.footprints.revision
            } else {
                s.symbols.revision
            },
        );
        if self.owner != Some(owner) {
            self.owner = Some(owner);
            self.locate.reset_item();
            self.context_hit = None;
            self.filter = Default::default();
            self.camera = None;
            self.details = Default::default();
            self.zoom_to = false;
            self.magnify = None;
            self.restore_results(id, owner.1);
        }
        geometry::items(s, id, pcb)
    }
}

impl Browser {
    fn inspection_dialog(&mut self, ctx: &egui::Context) {
        let b = self;
        if let Some(text) = &b.inspection {
            let mut close = false;
            let r = surface::dialog(ctx, "library_properties").show(ctx, |ui| {
                ui.heading("Properties");
                ui.set_width((ctx.content_rect().width() - 70.).clamp(200., 540.));
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.66)
                    .show(ui, |ui| {
                        ui.label(text);
                    });
                close = ui.button("Close").clicked();
            });
            if close || r.should_close() {
                b.inspection = None;
            }
        }
    }
}
use anyhow::{Context, Result as PlacementResult, ensure};
use eda_engine::free_symbols::Definition;

pub(super) struct Foreign {
    source: ProjectRevision,
    target: ProjectRevision,
    sheet: Id,
    parts: Vec<Definition>,
    index: usize,
}
impl Foreign {
    pub(super) fn current(&self) -> &Definition {
        &self.parts[self.index]
    }
}
impl DesktopApp {
    pub(super) fn verify_owner(&mut self, expected: ProjectRevision) -> PlacementResult<()> {
        ensure!(
            self.revision == Some(expected)
                && self.document_status() == Some(expected)
                && self.desktop_files()?.current
                && !self.documents.project_closed,
            "Project or files changed · reopen and review {}",
            self.client.record.manifest_path.display()
        );
        Ok(())
    }
    fn place_foreign(&mut self, owner: Id, tab: Tab, id: Id) -> PlacementResult<()> {
        let source = self.revision.context("Source unavailable")?;
        self.verify_owner(source)?;
        let lib = &self.state.as_ref().context("Missing library")?.symbols;
        ensure!(
            !self.documents.dirty.contains(&lib.id) && !self.library_busy(),
            "Save library edits first"
        );
        let sym = lib
            .symbols
            .iter()
            .find(|s| s.id == id)
            .context("Missing symbol")?;
        let path = self.document_name(Tab::Symbols);
        let name = std::path::Path::new(&path)
            .file_name()
            .context("Missing library name")?
            .to_string_lossy();
        let mut parts = vec![Definition::new(lib.id, &name, sym)];
        if let Some(u) = sym.unit {
            parts.extend(
                lib.symbols
                    .iter()
                    .filter(|s| {
                        s.unit.is_some_and(|x| {
                            x.family == u.family && x.style == u.style && x.number > u.number
                        })
                    })
                    .map(|s| Definition::new(lib.id, &name, s)),
            );
            parts.sort_by_key(|p| p.symbol.unit.unwrap().number);
            for pair in parts.windows(2) {
                ensure!(
                    pair[0].symbol.unit.unwrap().number.checked_add(1)
                        == Some(pair[1].symbol.unit.unwrap().number),
                    "Missing or duplicate unit"
                );
            }
        }
        let b = self
            .group
            .parked
            .get_mut(&owner)
            .context("Target project closed")?;
        let target = b.revision.context("Target unavailable")?;
        ensure!(
            b.tab != tab || b.documents.hierarchy.compiled.is_none(),
            "Compiled target is read-only"
        );
        b.verify_owner(target)?;
        ensure!(
            b.documents.tabs.contains(&tab)
                && b.tool == Tool::Select
                && !b.dragging
                && !b.library_busy(),
            "Finish the current command on the target sheet first"
        );
        let mut trial = b.state.clone().context("Missing target")?;
        if let Some(full) = &b.documents.full_schematic {
            trial.schematic = full.clone();
        }
        for def in &parts {
            ensure!(
                b.foreign_history
                    .get(&def.symbol.id)
                    .is_none_or(|sym| sym == &def.symbol),
                "Divergent symbol from an earlier placement · {}",
                def.symbol.name
            );
            def.acquire(&mut trial)?;
        }
        eda_format::project_io::validate_project(&trial)?;
        ensure!(
            self.foreign_activate(owner, EditorView::Document(tab)),
            "Cannot activate target"
        );
        let b = self.group.parked.get_mut(&owner).unwrap();
        let sheet = b
            .state
            .as_ref()
            .and_then(|s| s.schematic.sheets.first())
            .context("Missing sheet")?
            .id;
        b.designator = next_designator(&trial, &trial.schematic, id);
        b.value = eda_engine::library::datasheets::placement_value(&parts[0].symbol).to_owned();
        b.placement_options = Default::default();
        b.placement_options.exclude_from_sim = parts[0].symbol.simulation_excluded_by_default();
        b.foreign = Some(Foreign {
            source,
            target,
            sheet,
            parts,
            index: 0,
        });
        b.symbol = Some(id);
        b.placement_catalog = None;
        b.placement_package = None;
        b.placement_footprint = None;
        b.offline.pending = None;
        b.preview_pin = None;
        b.preview_rotation = 0;
        b.preview_mirrored = false;
        b.tool = Tool::Component;
        b.selection.replace(None);
        b.placement_paused = false;
        b.status = format!(
            "Place unbound copy · {} · {} · Esc cancels",
            b.document_name(tab),
            b.client.record.manifest_path.display()
        );
        Ok(())
    }
    pub(super) fn cancel_foreign(&mut self) {
        if self.foreign.take().is_some() {
            self.tool = Tool::Select;
            self.placement_paused = false;
            self.symbol = None;
            self.placement_package = None;
        }
    }
    pub(super) fn foreign_command(&mut self, cmd: Command) -> PlacementResult<Command> {
        let Some(f) = &self.foreign else {
            return Ok(cmd);
        };
        let (source, target) = (f.source, f.target);
        ensure!(
            self.tool == Tool::Component
                && self.active_view() == Some(EditorView::Document(self.tab))
                && matches!(&cmd,Command::AddComponent{sheet_id,symbol_id,..} if *sheet_id==f.sheet && *symbol_id==f.current().symbol.id),
            "Placement target changed"
        );
        let definition = Box::new(f.current().clone());
        self.verify_owner(target)?;
        self.group
            .parked
            .get_mut(&source.session_id)
            .context("Library project closed")?
            .verify_owner(source)?;
        Ok(Command::PlaceLibrarySnapshot {
            definition,
            placement: Box::new(cmd),
        })
    }
    pub(super) fn advance_foreign(&mut self) {
        let Some(f) = self.foreign.as_mut() else {
            return;
        };
        let state = self.state.as_ref().unwrap();
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        f.target = self.revision.unwrap();
        self.foreign_history
            .insert(f.current().symbol.id, f.current().symbol.clone());
        f.index = (f.index + 1) % f.parts.len();
        self.symbol = Some(f.current().symbol.id);
        self.placement_options.exclude_from_sim =
            f.current().symbol.simulation_excluded_by_default();
        if f.index == 0 {
            self.placement_package = None;
            self.designator = next_designator(state, sch, f.current().symbol.id);
        } else {
            self.placement_package = sch
                .components
                .iter()
                .find(|c| c.designator == self.designator && c.sheet_id == f.sheet)
                .and_then(|c| c.package_id);
        }
        self.status = format!(
            "Place unbound copy · {} · {} · Esc cancels",
            self.document_name(self.tab),
            self.client.record.manifest_path.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_range_context_and_stable_identity() {
        for (name, pattern, want) in [
            ("Alpha", "a*", true),
            ("A16B", "*16", true),
            ("a11BC", "a*b", true),
            ("BAX", "A*", false),
        ] {
            assert_eq!(mask(name, pattern), want);
        }
        let mut list = List::<usize>::default();
        let keys = [8, 3, 7];
        list.click(8, &keys, Modifiers::NONE, false);
        list.click(3, &keys, Modifiers::SHIFT, false);
        assert_eq!(list.selected, [8, 3]);
        list.click(3, &keys, Modifiers::CTRL, false);
        assert_eq!(list.active, Some(8));
        list.retain(&keys[1..]);
        assert!(list.selected.is_empty());
        list.click(7, &keys, Modifiers::NONE, true);
        assert_eq!(list.selected, [7]);
        list.click(7, &keys, Modifiers::CTRL, false);
        assert_eq!(list.active, None);
        list.navigate(&keys, Key::End, Modifiers::NONE);
        list.navigate(&keys, Key::ArrowRight, Modifiers::NONE);
        assert_eq!(list.active, Some(7));
    }
    #[test]
    fn excluding_the_only_type_blocks_all_hits_until_clear() {
        let mut filter = Filter::default();
        let pads = [0, 1, 2, 3];
        for mode in [1, 2] {
            filter.mode = mode;
            filter.excluded.insert("Pad".into());
            filter.apply_selection(&[], &[], pads.len());
            assert!(pads.iter().all(|&i| !filter.allowed(i)));
            filter.cleared = true;
            assert!(pads.iter().all(|&i| filter.allowed(i)));
            filter.cleared = false;
            assert!(pads.iter().all(|&i| !filter.allowed(i)));
            filter.excluded.clear();
            filter.apply_selection(&[0], &pads, pads.len());
            assert!(!filter.allowed(1));
            filter.apply_selection(&[], &pads, pads.len());
            assert!(pads.iter().all(|&i| filter.allowed(i)));
        }
    }
    #[test]
    fn pad_occurrences_and_filter_stay_with_their_owner() {
        let mut state = eda_engine::fixture::empty_project("Library");
        let mut f = lib::blank().footprint;
        f.pads[1].number = f.pads[0].number.clone();
        let id = f.id;
        state.footprints.footprints.push(f);
        let mut browser = Browser::default();
        let items = browser.sync(&state, id, true);
        assert!(items.len() >= 2);
        browser.filter.apply_selection(&[1], &[0, 1], 2);
        for mode in [1, 2] {
            browser.filter.mode = mode;
            assert!(!browser.filter.allowed(0) && browser.filter.allowed(1));
            browser.filter.cleared = true;
            assert!(browser.filter.allowed(0));
            browser.filter.cleared = false;
        }
        browser.sync(&state, state.footprints.footprints[0].id, true);
        assert!(browser.filter.allowed(0) && browser.filter.applied.is_none());
    }
}
