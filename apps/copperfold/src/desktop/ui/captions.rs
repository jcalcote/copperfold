use super::*;
pub(super) use eda_engine::commands::CaptionField;
pub(super) struct SheetHits {
    pub labels: Vec<(Id, Rect)>,
    pub captions: Vec<Hit>,
}
pub(super) struct Hit {
    pub id: Id,
    pub field: CaptionField,
    pub rect: Rect,
}
pub(super) struct Drag {
    pub id: Id,
    pub field: CaptionField,
    pub grab: Vec2,
    revision: Option<ProjectRevision>,
}

impl DesktopApp {
    pub(super) fn auto_text_button(
        &mut self,
        ui: &mut egui::Ui,
        object_id: Id,
        field: CaptionField,
        offset: Option<Point>,
    ) {
        let label = match field {
            CaptionField::Designator => "Auto-position designator",
            CaptionField::Value => "Auto-position value",
            CaptionField::Power => "Auto-position caption",
        };
        if offset.is_some() && ui.button(label).clicked() {
            self.execute(Command::SetSchematicTextPosition {
                object_id,
                field,
                position: None,
            });
        }
    }
    pub(super) fn caption_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        hits: &[Hit],
    ) -> bool {
        if !self.tab.is_schematic()
            || self.tool != Tool::Select
            || self.dragging
            || self.simulation.is_placing()
            || self.label_drag.is_some()
        {
            self.caption_drag = None;
            return false;
        }
        let primary = egui::PointerButton::Primary;
        let hit = |p| {
            hits.iter().rev().find(|h| {
                h.rect.contains(p)
                    && match h.field {
                        CaptionField::Power => self.sch_filter.labels,
                        _ => self.sch_filter.components,
                    }
            })
        };
        if self.caption_drag.is_none() {
            if response.drag_started_by(primary)
                && let Some(here) = ui.input(|i| i.pointer.press_origin())
                && let Some(h) = hit(here)
            {
                self.selection.replace(Some(h.id));
                self.caption_drag = Some(Drag {
                    id: h.id,
                    field: h.field,
                    grab: h.rect.center() - here,
                    revision: self.revision,
                });
            } else if let Some(h) = response.hover_pos().and_then(hit) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                if response.clicked_by(primary) {
                    self.selection.replace(Some(h.id));
                    if response.double_clicked() {
                        self.reveal(PanelTab::Properties);
                    }
                    return true;
                }
            }
        }
        let Some(drag) = &self.caption_drag else {
            return false;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if drag.revision != self.revision || ui.input(|i| i.pointer.secondary_pressed()) {
            self.caption_drag = None;
        } else if response.drag_stopped_by(primary) {
            if let Some(pos) = response
                .interact_pointer_pos()
                .filter(|p| response.rect.contains(*p))
            {
                self.execute(Command::SetSchematicTextPosition {
                    object_id: drag.id,
                    field: drag.field,
                    position: Some(coordinate(view.native(pos + drag.grab, self.grid))),
                });
            }
            self.caption_drag = None;
        } else if !ui.input(|i| i.pointer.primary_down()) {
            self.caption_drag = None;
        }
        true
    }
}
