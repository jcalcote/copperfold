use super::*;
use eda_model::NetLabel;

pub(super) struct LabelDraft {
    source: NetLabel,
    name: String,
    x: String,
    y: String,
}

impl From<&NetLabel> for LabelDraft {
    fn from(label: &NetLabel) -> Self {
        Self {
            source: label.clone(),
            name: label.name.clone(),
            x: selection::width_mm(label.position.x),
            y: selection::width_mm(label.position.y),
        }
    }
}

impl DesktopApp {
    pub(super) fn start_label(&mut self) {
        self.reset_editor_interaction();
        self.tool = Tool::Label;
        self.status = "Net Label · Tab to set name · click to place · Esc to finish".into();
    }

    pub(super) fn label_properties(&mut self, ui: &mut egui::Ui, label: &NetLabel) {
        ui.strong("Net Label");
        if self
            .label_draft
            .as_ref()
            .is_none_or(|d| d.source.id != label.id)
        {
            self.label_draft = Some(label.into());
        }
        let draft = self.label_draft.as_mut().expect("selected label");
        if draft.source != *label {
            ui.label("The label changed. Reload its current properties to edit.");
            if ui.button("Reload").clicked() {
                *draft = label.into();
            }
            return;
        }
        ui.label("Net Name");
        ui.text_edit_singleline(&mut draft.name);
        ui.label("Anchor X (mm)");
        ui.text_edit_singleline(&mut draft.x);
        ui.label("Anchor Y (mm)");
        ui.text_edit_singleline(&mut draft.y);
        let position = Coordinate {
            x: draft.x.clone(),
            y: draft.y.clone(),
            unit: Unit::Millimeter,
        };
        let valid = !draft.name.trim().is_empty() && position.to_native().is_ok();
        if ui
            .add_enabled(valid, egui::Button::new("Apply Properties"))
            .clicked()
        {
            let command = Command::SetNetLabel {
                label_id: label.id,
                name: Some(draft.name.clone()),
                position: Some(position),
            };
            self.execute(command);
            self.label_draft = None;
        }
        if ui.button("Delete Net Label").clicked()
            && self.execute_result(Command::DeleteNetLabel { label_id: label.id })
        {
            self.selection.replace(None);
            self.label_draft = None;
        }
    }

    pub(super) fn label_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        bounds: &[(Id, Rect)],
    ) -> bool {
        let planting = self.tool == Tool::Label;
        if self.tab != Tab::Schematic
            || !(planting || self.tool == Tool::Select && self.sch_filter.labels)
        {
            self.label_drag = None;
            return false;
        }
        if !planting
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some((id, _)) = bounds.iter().rev().find(|(_, rect)| rect.contains(origin))
            && let Some(label) = state.schematic.labels.iter().find(|label| label.id == *id)
        {
            self.selection.replace(Some(*id));
            self.label_drag = Some((label.clone(), view.screen(label.position) - origin));
        }
        let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos())
        else {
            if !ui.input(|i| i.pointer.primary_down()) {
                self.label_drag = None;
            }
            return false;
        };
        let (name, anchor) = if let Some((label, offset)) = &self.label_drag {
            if !state.schematic.labels.contains(label) || response.secondary_clicked() {
                self.label_drag = None;
                return true;
            }
            (label.name.as_str(), pointer + *offset)
        } else if planting && !self.placement_paused && response.hovered() {
            (self.label.as_str(), pointer)
        } else {
            return false;
        };
        let attached = schematic_hotspot_at(state, view, anchor, self.grid);
        let point = attached.unwrap_or_else(|| view.native(anchor, self.grid));
        let at = view.screen(point);
        let color = if attached.is_some() {
            Color32::from_rgb(15, 103, 55)
        } else {
            Color32::from_rgb(156, 56, 37)
        };
        painter.circle_stroke(at, 5., Stroke::new(1.5, color));
        painter.text(
            at - Vec2::new(0., 4.),
            egui::Align2::LEFT_BOTTOM,
            name,
            egui::FontId::proportional(14.),
            color,
        );
        if let Some((label, _)) = &self.label_drag {
            if response.drag_stopped_by(egui::PointerButton::Primary) {
                if label.position != point && response.rect.contains(pointer) {
                    self.execute(Command::SetNetLabel {
                        label_id: label.id,
                        name: None,
                        position: Some(coordinate(point)),
                    });
                    self.label_draft = None;
                }
                self.label_drag = None;
            }
            return true;
        }
        false
    }
}
