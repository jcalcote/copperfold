use super::*;
use crate::desktop::surface;

pub(super) struct PositionDraft {
    id: Id,
    origin: Point,
    x: String,
    y: String,
}
impl PositionDraft {
    pub(super) fn pending_edit(&self) -> bool {
        self.x != selection::width_mm(self.origin.x) || self.y != selection::width_mm(self.origin.y)
    }
}
impl DesktopApp {
    pub(super) fn position_editor(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        origin: Point,
        rotation: impl Into<eda_model::Angle>,
        bottom: bool,
    ) {
        if let Some(position) = self.location_fields(ui, id, origin) {
            let command = match self.tab {
                Tab::Schematic | Tab::Child(_) => Command::MoveSchematicComponent {
                    snap_grid_native: Some(grid_native_step(self.grid)),
                    component_id: id,
                    position,
                    rotation: rotation.into().degrees() as u16,
                },
                Tab::Pcb if self.connected_tracks => Command::DragPcbComponent {
                    component_id: id,
                    position,
                },
                _ => Command::MovePcbComponent {
                    component_id: id,
                    position,
                    rotation: rotation.into(),
                    bottom,
                },
            };
            self.execute(command);
        }
    }
    pub(super) fn location_fields(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        origin: Point,
    ) -> Option<Coordinate> {
        let reference = if self.tab == Tab::Pcb {
            self.pcb_ui.origin
        } else {
            Point::default()
        };
        let origin = Point::new(origin.x - reference.x, origin.y - reference.y);
        let mut apply = None;
        egui::CollapsingHeader::new("Location")
            .default_open(self.tab == Tab::Pcb)
            .show_unindented(ui, |ui| {
                if self
                    .position_draft
                    .as_ref()
                    .is_none_or(|d| d.id != id || d.origin != origin)
                {
                    self.position_draft = Some(PositionDraft {
                        id,
                        origin,
                        x: selection::width_mm(origin.x),
                        y: selection::width_mm(origin.y),
                    });
                }
                let d = self.position_draft.as_mut().expect("selected location");
                if self.tab == Tab::Pcb {
                    for (title, text, original) in [
                        ("X (mm)", &mut d.x, origin.x),
                        ("Y (mm)", &mut d.y, origin.y),
                    ] {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(title);
                            let r = ui.add(
                                egui::TextEdit::singleline(text)
                                    .desired_width((ui.available_width() - 10.).max(64.))
                                    .id_salt((id, title)),
                            );
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                *text = selection::width_mm(original);
                            }
                        });
                    }
                    if d.pending_edit() && ui.button("Cancel Location").clicked() {
                        d.x = selection::width_mm(origin.x);
                        d.y = selection::width_mm(origin.y);
                    }
                } else {
                    ui.label("X (mm)");
                    ui.text_edit_singleline(&mut d.x);
                    ui.label("Y (mm)");
                    ui.text_edit_singleline(&mut d.y);
                }
                let position = Coordinate {
                    x: d.x.clone(),
                    y: d.y.clone(),
                    unit: Unit::Millimeter,
                };
                let changed = position.to_native().is_ok_and(|p| p != origin);
                if self.tab == Tab::Pcb && position.to_native().is_err() {
                    ui.colored_label(ui.visuals().error_fg_color, "Check X and Y in mm.");
                }
                if ui
                    .add_enabled(changed, egui::Button::new("Apply Location"))
                    .clicked()
                {
                    if reference == Point::default() {
                        apply = Some(position);
                    } else if let Ok(p) = position.to_native()
                        && let (Some(x), Some(y)) =
                            (p.x.checked_add(reference.x), p.y.checked_add(reference.y))
                    {
                        apply = Some(coordinate(Point::new(x, y)));
                    }
                }
            });
        apply
    }
}

pub(super) struct ViaDraft {
    original: eda_model::Via,
    diameter: String,
    drill: String,
}
impl ViaDraft {
    pub(super) fn pending_edit(&self) -> bool {
        self.diameter != selection::scalar_mm(self.original.diameter, self.original.diameter_nm)
            || self.drill != selection::scalar_mm(self.original.drill, self.original.drill_nm)
    }
}
impl DesktopApp {
    pub(super) fn via_dimensions(&mut self, ui: &mut egui::Ui, via: &eda_model::Via) {
        if self.via_draft.as_ref().is_none_or(|d| d.original != *via) {
            self.via_draft = Some(ViaDraft {
                original: via.clone(),
                diameter: selection::scalar_mm(via.diameter, via.diameter_nm),
                drill: selection::scalar_mm(via.drill, via.drill_nm),
            });
        }
        let d = self.via_draft.as_mut().expect("selected via");
        ui.label("Diameter (mm)");
        ui.text_edit_singleline(&mut d.diameter);
        ui.label("Hole size (mm)");
        ui.text_edit_singleline(&mut d.drill);
        let length = |s: &str| eda_model::units::parse_length(s, Unit::Millimeter).ok();
        let valid = length(&d.diameter)
            .zip(length(&d.drill))
            .is_some_and(|(a, b)| a > b && b > 0 && (a, b) != (via.diameter, via.drill));
        if ui
            .add_enabled(valid, egui::Button::new("Apply Via Sizes"))
            .clicked()
        {
            let cmd = Command::SetViaDimensions {
                via_id: via.id,
                diameter: d.diameter.clone(),
                drill: d.drill.clone(),
                unit: Unit::Millimeter,
            };
            self.execute(cmd);
        }
    }
}

impl DesktopApp {
    pub(super) fn duplicate_via_dialog(&mut self, ctx: &egui::Context) {
        if !self.review_duplicate_vias {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let duplicates = eda_engine::route_nodes::duplicate_vias(&state.pcb);
        let mut remove = None;
        let dialog = surface::dialog(ctx, "duplicate_vias").show(ctx, |ui| {
            surface::title(ui, "Review Duplicate Vias", surface::Size::Review);
            ui.label(format!("{} exact duplicates", duplicates.len()));
            egui::ScrollArea::vertical()
                .max_height(240.)
                .show(ui, |ui| {
                    for v in &duplicates {
                        let net = state
                            .pcb
                            .nets
                            .iter()
                            .find(|n| n.id == v.net_id)
                            .map_or("?", |n| n.name.as_str());
                        ui.label(format!(
                            "{net} · ({}, {}) mm · Ø {} / {} mm",
                            selection::width_mm(v.position.x),
                            selection::width_mm(v.position.y),
                            selection::scalar_mm(v.diameter, v.diameter_nm),
                            selection::scalar_mm(v.drill, v.drill_nm)
                        ));
                    }
                });
            ui.horizontal(|ui| {
                if ui.button("Close").clicked() {
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !duplicates.is_empty(),
                        egui::Button::new("Remove Duplicates"),
                    )
                    .clicked()
                {
                    remove = Some(duplicates.iter().map(|v| v.id).collect());
                    ui.close();
                }
            });
        });
        if dialog.should_close() {
            self.review_duplicate_vias = false;
        }
        if let Some(object_ids) = remove {
            self.execute(Command::DeleteRoutedCopper { object_ids });
        }
    }
}
