use super::*;
use crate::desktop::surface;
use eda_model::stack::{StackLayer, ViaType, estimate, preset};

#[derive(Default)]
pub(super) struct Editor {
    pub(super) hidden: u64,
    draft: Option<Vec<StackLayer>>,
    protected: DrawingFoils,
    revision: Option<ProjectRevision>,
    tab: usize,
    width: u32,
    length: u32,
}
impl Editor {
    #[cfg(test)]
    pub(super) fn change_thickness(&mut self) {
        self.draft.as_mut().unwrap()[0].copper_um += 10;
    }
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }
}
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
const BOUND: &str = "Change Layer on the referencing Draftsman views before removing an inner foil or replacing the stack.";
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
        let layers = self.board_layers();
        let i = layers.iter().position(|l| *l == self.layer).unwrap_or(0);
        layers
            .iter()
            .cycle()
            .skip(i + 1)
            .take(layers.len())
            .copied()
            .find(|&l| {
                self.layer_shown(l)
                    && (self.path.is_empty()
                        || self.state.as_ref().is_some_and(|s| s.pcb.board.signal(l)))
            })
            .unwrap_or(self.layer)
    }
    pub(super) fn open_stack(&mut self) {
        if let Some(s) = &self.state {
            match eda_engine::publishing::Book::read(s) {
                Ok(book) => self.stack_ui.protected = DrawingFoils::from_book(&book),
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            }
            self.stack_ui.draft = Some(s.pcb.board.stackup());
            self.stack_ui.revision = self.revision;
            self.stack_ui.tab = 0;
            self.stack_ui.width = 200;
            self.stack_ui.length = 100;
        }
    }
    pub(super) fn stack_window(&mut self, ctx: &egui::Context) {
        if self.layer.bit() > 2 && !self.board_layers().contains(&self.layer) {
            self.layer = Layer::TopCopper;
            self.view_top_copper = true;
        }
        let Some(mut rows) = self.stack_ui.draft.take() else {
            return;
        };
        let Some(s) = self.state.as_ref() else { return };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let stale = self.stack_ui.revision != self.revision;
        let protected = &self.stack_ui.protected;
        surface::tool("Layer Stack Manager")
            .default_width(860.)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!(
                        "{} copper layers    {:.3} mm",
                        rows.len(),
                        rows.iter()
                            .map(|r| (f64::from(r.copper_um) + f64::from(r.dielectric_um)) / 1000.)
                            .sum::<f64>()
                    ));
                    ui.separator();
                    ui.add_enabled_ui(protected.replaceable(), |ui| {
                        ui.menu_button("Presets", |ui| {
                            for n in [2, 4, 6, 8, 10, 12, 16] {
                                if ui.button(format!("{n} Layers")).clicked() {
                                    rows = preset(n);
                                    ui.close();
                                }
                            }
                        })
                    })
                    .response
                    .on_disabled_hover_text(BOUND)
                    .on_hover_text("Replace this draft, including plane assignments and via types");
                    let next = protected.next(&rows);
                    if ui
                        .add_enabled(next.is_some(), egui::Button::new("Add Layer"))
                        .clicked()
                        && let Some(r) = next
                    {
                        rows.insert(
                            rows.len() - 1,
                            StackLayer {
                                dielectric_um: 200,
                                ..r
                            },
                        );
                    }
                });
                ui.separator();
                egui::ScrollArea::both()
                    .max_height(420.)
                    .show(ui, |ui| match self.stack_ui.tab {
                        0 => stackup(ui, &mut rows, s, protected),
                        1 => {
                            lamination(ui, s, &rows);
                            types(ui, &mut rows)
                        }
                        _ => electrical(
                            ui,
                            &rows,
                            &mut self.stack_ui.width,
                            &mut self.stack_ui.length,
                        ),
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    for (i, t) in ["Stackup", "Via Types", "Impedance"].iter().enumerate() {
                        ui.selectable_value(&mut self.stack_ui.tab, i, *t);
                    }
                    ui.separator();
                    apply = ui.add_enabled(!stale, egui::Button::new("Apply")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
                if stale {
                    ui.colored_label(
                        Color32::YELLOW,
                        "Project changed. Reopen the manager before applying.",
                    );
                }
            });
        if apply
            && self.execute_result(Command::SetStack {
                stack: rows.clone(),
            })
        {
            self.stack_ui.hidden = 0;
            self.status =
                "Applied layer stack · Save All to keep PCB and output job together".into();
            return;
        }
        if open && !cancel && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.stack_ui.draft = Some(rows)
        }
    }
}
fn stackup(
    ui: &mut egui::Ui,
    rows: &mut Vec<StackLayer>,
    s: &ProjectState,
    protected: &DrawingFoils,
) {
    if !protected.replaceable() {
        ui.label(BOUND);
    }
    ui.label("Thickness in µm. Each dielectric sits below its copper foil.");
    let last = rows.len() - 1;
    let mut change = None;
    egui::Grid::new("stack-grid").striped(true).show(ui, |ui| {
        for t in [
            "ID",
            "Name",
            "Copper",
            "Dielectric",
            "Material",
            "Dk",
            "Signal / plane",
            "Order",
        ] {
            ui.strong(t);
        }
        ui.end_row();
        for (i, r) in rows.iter_mut().enumerate() {
            ui.colored_label(
                pcb_copper_color(r.layer),
                match r.layer {
                    Layer::Inner(n) => format!("Mid {n}"),
                    Layer::TopCopper => "Top".into(),
                    _ => "Bottom".into(),
                },
            );
            ui.add_sized([130., 20.], egui::TextEdit::singleline(&mut r.name));
            ui.add(egui::DragValue::new(&mut r.copper_um).range(1..=5000));
            if i < last {
                ui.add(egui::DragValue::new(&mut r.dielectric_um).range(1..=50000));
                ui.add_sized([84., 20.], egui::TextEdit::singleline(&mut r.material));
                let mut dk = r.dk_milli as f64 / 1000.;
                if ui
                    .add(egui::DragValue::new(&mut dk).range(1.0..=100.).speed(0.01))
                    .changed()
                {
                    r.dk_milli = (dk * 1000.).round() as u32;
                }
            } else {
                for _ in 0..3 {
                    ui.label("–");
                }
            }
            if i != 0 && i < last {
                egui::ComboBox::from_id_salt(("plane", i))
                    .selected_text(if r.plane.is_some() {
                        fixed::label(s, r.plane)
                    } else {
                        "Signal"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut r.plane, None, "Signal");
                        for n in &s.pcb.nets {
                            ui.selectable_value(
                                &mut r.plane,
                                Some(n.id),
                                format!("Plane · {}", n.name),
                            );
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 1, egui::Button::new("Up")).clicked() {
                        change = Some((i, i - 1))
                    }
                    if ui
                        .add_enabled(i + 1 < last, egui::Button::new("Down"))
                        .clicked()
                    {
                        change = Some((i, i + 1))
                    }
                    if ui
                        .add_enabled(protected.free(r.layer), egui::Button::new("Remove"))
                        .on_disabled_hover_text(BOUND)
                        .clicked()
                    {
                        change = Some((i, i))
                    }
                });
            } else {
                ui.label("Signal");
                ui.label("");
            }
            ui.end_row();
        }
    });
    if let Some((i, j)) = change {
        if i == j {
            rows.remove(i);
        } else {
            rows.swap(i, j)
        }
    }
}
fn types(ui: &mut egui::Ui, rows: &mut [StackLayer]) {
    ui.label(
        "Routing uses a matching span when switching layers. Other transitions use through vias.",
    );
    ui.label("Land diameters in µm override the routing diameter on each selected layer.");
    let names: Vec<_> = rows.iter().map(|r| (r.layer, r.name.clone())).collect();
    for (i, r) in rows.iter_mut().enumerate() {
        if i + 1 == names.len() && r.via_types.is_empty() {
            continue;
        }
        ui.push_id(i, |ui| {
            ui.menu_button(format!("Add via from {}", r.name), |ui| {
                for (end, name) in &names[i + 1..] {
                    if !r.via_types.iter().any(|v| v.end == *end) && ui.button(name).clicked() {
                        r.via_types.push(ViaType {
                            end: *end,
                            micro: false,
                            lands_um: vec![],
                        });
                        ui.close();
                    }
                }
            });
            r.via_types.retain_mut(|v| {
                let mut keep = true;
                ui.horizontal(|ui| {
                    let j = names.iter().position(|(l, _)| *l == v.end);
                    ui.strong(format!(
                        "{} to {}",
                        r.name,
                        j.map_or("Missing", |j| names[j].1.as_str())
                    ));
                    ui.add_enabled(
                        j == Some(i + 1) || v.micro,
                        egui::Checkbox::new(&mut v.micro, "Microvia"),
                    );
                    if ui.button("Remove").clicked() {
                        keep = false
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (l, name) in names
                        .iter()
                        .take_while(|(l, _)| *l != v.end)
                        .skip(i)
                        .chain(names.iter().filter(|(l, _)| *l == v.end))
                    {
                        let mut over = v.lands_um.iter().any(|(k, _)| k == l);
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
                keep
            });
        });
    }
}
fn electrical(ui: &mut egui::Ui, rows: &[StackLayer], width: &mut u32, length: &mut u32) {
    ui.label("Estimates assume continuous adjacent reference planes and uniform dielectric. Verify with your fabricator.");
    ui.horizontal(|ui| {
        ui.label("Trace width");
        ui.add(egui::DragValue::new(width).range(1..=50000).suffix(" µm"));
        ui.label("Length");
        ui.add(egui::DragValue::new(length).range(1..=10000).suffix(" mm"));
    });
    for (i, r) in rows.iter().enumerate().filter(|(_, r)| r.plane.is_none()) {
        let inner = i > 0 && i + 1 < rows.len();
        let d = if i == rows.len() - 1 { &rows[i - 1] } else { r };
        if inner
            && (rows[i - 1].dielectric_um.abs_diff(r.dielectric_um) > 1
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
            d.dielectric_um.into(),
            (*width).into(),
            r.copper_um.into(),
            inner,
        ) {
            ui.label(format!(
                "{} · {} · {z:.2} Ω · {delay:.2} ps/mm · {:.1} ps",
                r.name,
                if inner {
                    "Symmetric stripline"
                } else {
                    "Microstrip"
                },
                delay * f64::from(*length)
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
