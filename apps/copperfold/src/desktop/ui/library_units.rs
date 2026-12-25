use super::*;
use crate::desktop::surface;
use eda_model::{Symbol, schematic::SymbolStroke, schematic::SymbolUnit};

pub(super) struct UnitEditor {
    toolbar: graphical::Toolbar,
    family: Id,
    revision: ProjectRevision,
    units: Vec<Symbol>,
    index: usize,
    new_pin: String,
}
impl UnitEditor {
    pub(super) fn new(state: &ProjectState, symbol: &Symbol, revision: ProjectRevision) -> Self {
        let family = symbol.unit.map_or(symbol.id, |u| u.family);
        let mut units: Vec<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| s.id == family || s.unit.is_some_and(|u| u.family == family))
            .cloned()
            .collect();
        for s in &mut units {
            if s.unit.is_none() {
                s.unit = Some(SymbolUnit {
                    locked_by_default: false,
                    family,
                    style: 1,
                    number: 1,
                });
            }
        }
        let index = units.iter().position(|s| s.id == symbol.id).unwrap_or(0);
        Self {
            toolbar: Default::default(),
            family,
            revision,
            units,
            index,
            new_pin: String::new(),
        }
    }
    fn choose_part(&mut self, ui: &mut egui::Ui, next: Id) {
        self.index = self
            .units
            .iter()
            .position(|s| s.id == next)
            .unwrap_or(self.index);
        let active = self.units[self.index].unit.unwrap();
        egui::ComboBox::from_label("Part")
            .selected_text(active.suffix())
            .show_ui(ui, |ui| {
                let mut seen = HashSet::new();
                for s in &self.units {
                    let unit = s.unit.unwrap();
                    if !seen.insert(unit.number) {
                        continue;
                    }
                    let target = self.units.iter().position(|s| {
                        s.unit
                            .is_some_and(|u| u.number == unit.number && u.style == active.style)
                    });
                    if ui
                        .add_enabled(
                            target.is_some(),
                            egui::Button::selectable(active.number == unit.number, unit.suffix()),
                        )
                        .on_disabled_hover_text("No primitives in this mode")
                        .clicked()
                    {
                        self.index = target.unwrap();
                    }
                }
            });
    }
    fn add_part(&mut self, alternate: bool) {
        let mut s = self.units[self.index].clone();
        let mut u = s.unit.unwrap();
        if alternate {
            let Some(n) = self
                .units
                .iter()
                .filter_map(|s| s.unit.filter(|v| v.number == u.number))
                .map(|v| v.style)
                .max()
                .unwrap_or(0)
                .checked_add(1)
            else {
                return;
            };
            u.style = n;
        } else {
            let Some(n) = self
                .units
                .iter()
                .filter_map(|s| s.unit)
                .map(|v| v.number)
                .max()
                .unwrap_or(0)
                .checked_add(1)
            else {
                return;
            };
            u.number = n;
            u.style = 1;
            s.pins.clear();
            s.display.pin_functions.clear();
            s.artwork.clear();
            s.annotations.clear();
        }
        s.display.name = None;
        s.display.placement_style = None;
        for g in &mut s.display.private_artwork {
            g.id = Id::new_v4();
        }
        s.id = Id::new_v4();
        s.unit = Some(u);
        s.renew_geometry_ids();
        self.index = self.units.len();
        self.units.push(s);
    }
}
fn point_edit(ui: &mut egui::Ui, label: &str, p: &mut Point) {
    ui.horizontal(|ui| {
        ui.label(label);
        for v in [&mut p.x, &mut p.y] {
            let mut mm = *v as f64 / (10_000. / 0.0254);
            if ui
                .add(egui::DragValue::new(&mut mm).speed(0.0254).suffix(" mm"))
                .changed()
            {
                *v = (mm * (10_000. / 0.0254)).round() as i64;
            }
        }
    });
}
impl DesktopApp {
    pub(super) fn edit_library_units(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.unit_editor.take() else {
            return;
        };
        let Some(state) = self.state.clone() else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut open_after_save = true;
        surface::tool("Schematic Library · Parts")
            .open(&mut open)
            .vscroll(true)
            .default_width(480.)
            .show(ctx, |ui| {
                let current = &draft.units[draft.index];
                let dirty = !state.symbols.symbols.iter()
                    .filter(|s| s.id == draft.family || s.unit.is_some_and(|u| u.family == draft.family))
                    .eq(&draft.units);
                let (next,save) = draft.toolbar.show(ui,&draft.units,current,!dirty);
                if dirty && draft.units.len() > 1 {
                    ui.weak("Apply library changes before setting a placement default.");
                }
                if save {
                    if self.revision!=Some(draft.revision) {
                        self.status="Project changed. Reopen the library editor before setting the default.".into();
                    } else if self.execute_result(Command::SetPlacementMode{symbol_id:current.id}) {
                        open_after_save=false;
                    }
                    return;
                }
                draft.choose_part(ui,next);
                let current = &mut draft.units[draft.index];
                symbol_fields::library(ui,current,None);
                pin_functions::preview(ui,&state,current);
                if current.import.is_none(){
                    graphical::preview(ui,&graphical::library_view(current));
                    ui.weak("Unbound symbol · changes apply to inherited parameters, pin text and pin functions.");
                    apply=ui.button("Apply library changes").clicked();
                    return;
                }
                ui.horizontal(|ui| {
                    if ui.button("New Part").clicked() {
                        draft.add_part(false);
                    }
                    if ui.button("New Alternate").clicked() {
                        draft.add_part(true);
                    }
                    if ui
                        .add_enabled(
                            draft.units[draft.index].id != draft.family,
                            egui::Button::new("Remove Part"),
                        )
                        .clicked()
                    {
                        draft.units.remove(draft.index);
                        draft.index = 0;
                    }
                });
                let current = &mut draft.units[draft.index];
                ui.checkbox(
                    &mut current.unit.as_mut().unwrap().locked_by_default,
                    "Lock sub-part by default",
                );
                let Some(fp) = current.import.as_ref().and_then(|o| {
                    state
                        .footprints
                        .footprints
                        .iter()
                        .find(|f| f.id == o.footprint_id)
                }) else {
                    return;
                };
                super::super::library::preview_models(ui, &graphical::library_view(current), fp, &mut self.preview_pin);
                ui.collapsing("Pins", |ui| {
                    let mut remove = None;
                    for (i, p) in current.pins.iter_mut().enumerate() {
                        ui.push_id(p.id, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Pad");
                                ui.add(
                                    egui::TextEdit::singleline(&mut p.number).desired_width(35.),
                                );
                                ui.label("Name");
                                ui.text_edit_singleline(&mut p.name);
                                if ui.button("Remove").clicked() {
                                    remove = Some(i);
                                }
                            });
                            use eda_model::ElectricalType::*;
                            egui::ComboBox::from_label("Electrical type")
                                .selected_text(format!("{:?}", p.electrical_type))
                                .show_ui(ui, |ui| {
                                    for ty in [
                                        Input,
                                        Output,
                                        Bidirectional,
                                        Passive,
                                        PowerInput,
                                        PowerOutput,
                                        NoConnect,
                                    ] {
                                        ui.selectable_value(
                                            &mut p.electrical_type,
                                            ty,
                                            format!("{ty:?}"),
                                        );
                                    }
                                });
                            ui.checkbox(&mut p.shared, "Shared physical pin");
                            point_edit(ui, "Hotspot", &mut p.position);
                        });
                    }
                    if let Some(i) = remove {
                        current.display.pin_functions.remove(&current.pins[i].id);
                        current.display.pin_text.remove(&current.pins.remove(i).id);
                    }
                    ui.horizontal(|ui| {
                        ui.label("Footprint pad");
                        ui.text_edit_singleline(&mut draft.new_pin);
                        if ui
                            .add_enabled(
                                fp.pads.iter().any(|p| p.number == draft.new_pin)
                                    && !current
                                        .pins
                                        .iter()
                                        .any(|p| p.pad_numbers().any(|n| n == &draft.new_pin)),
                                egui::Button::new("Add pin"),
                            )
                            .clicked()
                        {
                            current.pins.push(eda_model::Pin {
                                lead: None,
                                additional_pad_numbers: Vec::new(),
                                id: Id::new_v4(),
                                name: String::new(),
                                number: draft.new_pin.clone(),
                                position: Point::default(),
                                electrical_type: eda_model::ElectricalType::Passive,
                                required: true,
                                hidden: false,
                                shared: false,
                                hidden_net: None,
                                inversion: None,
                            });
                        }
                    });
                });
                ui.collapsing("Symbol strokes", |ui| {
                    let mut remove = None;
                    colors::joined_controls(ui, current);
                    for (i, stroke) in current.artwork.iter_mut().enumerate() {
                        ui.push_id(stroke.id, |ui| {
                            ui.collapsing(format!("Stroke {}", i + 1), |ui| {
                                let before = (stroke.ink, stroke.filled);
                                colors::graphic(ui, stroke);
                                if stroke.ink.frame_fill {
                                    return;
                                }
                                if before != (stroke.ink, stroke.filled) {
                                    stroke.ink.local = true;
                                }
                                for p in &mut stroke.vertices {
                                    point_edit(ui, "Vertex", p);
                                }
                                if ui.button("Add vertex").clicked() {
                                    stroke
                                        .vertices
                                        .push(stroke.vertices.last().copied().unwrap_or_default());
                                }
                                if ui.button("Remove stroke").clicked() {
                                    remove = Some(i);
                                }
                            });
                        });
                    }
                    if let Some(i) = remove {
                        current.artwork.remove(i);
                    }
                    if ui.button("Add line").clicked() {
                        current.artwork.push(SymbolStroke {
                            ink: Default::default(),
                            id: Id::new_v4(),
                            vertices: vec![Point::default(), Point::new(1_000_000, 0)],
                            width: 59_055,
                            filled: false,
                        });
                    }
                });
                apply = ui.button("Apply library changes").clicked();
            });
        if apply {
            if self.revision != Some(draft.revision) {
                self.status =
                    "Project changed. Reopen the library editor to review the latest definitions."
                        .into();
                return;
            }
            if self.execute_result(Command::UpdateLibraryUnits {
                family_id: draft.family,
                units: {
                    let mut units = draft.units.clone();
                    if units.len() == 1
                        && state
                            .symbols
                            .symbols
                            .iter()
                            .any(|v| v.id == draft.family && v.unit.is_none())
                    {
                        units[0].unit = None;
                    }
                    units
                },
            }) {
                return;
            }
        }
        if open && open_after_save {
            self.unit_editor = Some(draft);
        }
    }
}
