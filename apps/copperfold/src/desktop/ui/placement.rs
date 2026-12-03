use super::*;

pub(super) struct PositionDraft {
    id: Id,
    origin: Point,
    x: String,
    y: String,
}
impl DesktopApp {
    pub(super) fn position_editor(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        origin: Point,
        rotation: u16,
        bottom: bool,
    ) {
        ui.collapsing("Location", |ui| {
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
            ui.label("X (mm)");
            ui.text_edit_singleline(&mut d.x);
            ui.label("Y (mm)");
            ui.text_edit_singleline(&mut d.y);
            let position = Coordinate {
                x: d.x.clone(),
                y: d.y.clone(),
                unit: Unit::Millimeter,
            };
            let changed = position.to_native().is_ok_and(|p| p != origin);
            if ui
                .add_enabled(changed, egui::Button::new("Apply Location"))
                .clicked()
            {
                let command = match self.tab {
                    Tab::Schematic => Command::MoveSchematicComponent {
                        snap_grid_native: Some(grid_native_step(self.grid)),
                        component_id: id,
                        position,
                        rotation,
                    },
                    Tab::Pcb if self.connected_tracks => Command::DragPcbComponent {
                        component_id: id,
                        position,
                    },
                    _ => Command::MovePcbComponent {
                        component_id: id,
                        position,
                        rotation,
                        bottom,
                    },
                };
                self.execute(command);
            }
        });
    }
}
