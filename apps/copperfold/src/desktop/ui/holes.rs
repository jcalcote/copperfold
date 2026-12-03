use super::*;
#[derive(Default)]
pub(super) struct HoleEditor {
    open: bool,
    selected: Option<eda_model::pcb::MountingHole>,
    x: String,
    y: String,
    size: String,
}
impl HoleEditor {
    pub(super) fn new() -> Self {
        Self {
            open: true,
            x: "0".into(),
            y: "0".into(),
            size: "3.2".into(),
            selected: None,
        }
    }
}
impl DesktopApp {
    pub(super) fn hole_dialog(&mut self, ctx: &egui::Context) {
        if !self.holes.open {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let mut command = None;
        let h = &mut self.holes;
        let modal = egui::Modal::new(egui::Id::unique("mounting_holes")).show(ctx, |ui| {
            ui.heading("Nonplated Mounting Holes");
            egui::ScrollArea::vertical()
                .max_height(120.)
                .show(ui, |ui| {
                    for hole in &state.pcb.board.mounting_holes {
                        let (x, y, size) = (
                            selection::width_mm(hole.position.x),
                            selection::width_mm(hole.position.y),
                            selection::width_mm(hole.diameter),
                        );
                        if ui
                            .selectable_label(
                                h.selected.as_ref() == Some(hole),
                                format!("({x}, {y}) mm · Ø {size} mm"),
                            )
                            .clicked()
                        {
                            h.selected = Some(hole.clone());
                            h.x = x;
                            h.y = y;
                            h.size = size;
                            self.focused = Some((Tab::Pcb, hole.position));
                        }
                    }
                });
            if ui.button("New Hole").clicked() {
                *h = HoleEditor::new();
            }
            for (label, value) in [
                ("Center X (mm)", &mut h.x),
                ("Center Y (mm)", &mut h.y),
                ("Diameter (mm)", &mut h.size),
            ] {
                ui.label(label);
                ui.text_edit_singleline(value);
            }
            let position = Coordinate {
                x: h.x.clone(),
                y: h.y.clone(),
                unit: Unit::Millimeter,
            };
            let current = h
                .selected
                .as_ref()
                .is_none_or(|old| state.pcb.board.mounting_holes.contains(old));
            if !current {
                ui.label("Hole changed. Select it again to edit.");
            }
            let valid = current
                && position.to_native().is_ok()
                && eda_model::units::parse_length(&h.size, Unit::Millimeter).is_ok_and(|v| v > 0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        valid,
                        egui::Button::new(if h.selected.is_some() {
                            "Apply Changes"
                        } else {
                            "Place Hole"
                        }),
                    )
                    .clicked()
                {
                    command = Some(Command::SetMountingHole {
                        hole_id: h.selected.as_ref().map(|v| v.id),
                        position,
                        diameter: h.size.clone(),
                        unit: Unit::Millimeter,
                    });
                }
                if let Some(old) = &h.selected
                    && ui
                        .add_enabled(current, egui::Button::new("Delete Hole"))
                        .clicked()
                {
                    command = Some(Command::RemoveMountingHole { hole_id: old.id });
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if let Some(cmd) = command
            && self.execute_result(cmd)
        {
            self.holes = HoleEditor::new();
        }
        if modal.should_close() {
            self.holes.open = false;
        }
    }
}
