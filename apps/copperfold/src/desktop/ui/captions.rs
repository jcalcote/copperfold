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
    grab: Vec2,
    revision: Option<ProjectRevision>,
}

impl Drag {
    pub(super) fn position(&self, ui: &egui::Ui, view: &View, pointer: Pos2, grid: f32) -> Point {
        let step = ui.input(|input| caption_step(&input.events, input.modifiers, grid));
        view.native_at_step(pointer + self.grab, step)
    }
}

fn caption_step(events: &[egui::Event], current: egui::Modifiers, grid: f32) -> i64 {
    // The modifier keys can come up in the same frame as the mouse button.
    let keys = events
        .iter()
        .rev()
        .find_map(|event| match event {
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
                ..
            } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or(current);
    if keys.ctrl && keys.shift {
        1
    } else {
        grid_native_step(grid)
    }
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
                    self.selection
                        .pick(Some(h.id), ui.input(|i| i.modifiers.shift));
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
                    position: Some(coordinate(drag.position(ui, view, pos, self.grid))),
                });
            }
            self.caption_drag = None;
        } else if !ui.input(|i| i.pointer.primary_down()) {
            self.caption_drag = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;
    #[test]
    fn caption_bounds_stay_in_sheet_units_from_overview_to_detail() {
        use eda_model::schematic::{PowerPort, PowerStyle};
        let state = eda_engine::fixture::power_io();
        let c = state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "U1")
            .unwrap();
        let symbol = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .unwrap();
        let options = eda_model::schematic::PartOptions {
            value_offset: Some(Point::new(8_000_000, 0)),
            ..Default::default()
        };
        let port = PowerPort {
            style: PowerStyle::Ground,
            rotation: 0,
            caption_offset: Some(Point::new(0, 3_000_000)),
        };
        egui::Context::default()
            .run_ui(Default::default(), |ui| {
                let measure = |scale| {
                    let view = View {
                        rect: Rect::from_center_size(Pos2::ZERO, Vec2::splat(800.)),
                        camera: Camera {
                            center: Vec2::ZERO,
                            vertical: 1.,
                            scale,
                        },
                    };
                    let (_, fields) = draw_symbol(
                        ui.painter(),
                        &view,
                        symbol,
                        Point::new(0, 0),
                        (0, false),
                        ("U1", "LM7805CT/NOPB", Some(&options)),
                        Color32::BLACK,
                    );
                    let (_, caption) = net_labels::power_glyph(
                        ui.painter(),
                        Pos2::ZERO,
                        scale,
                        port,
                        "AGND",
                        Color32::BLACK,
                    );
                    [fields[0].unwrap(), fields[1].unwrap(), caption]
                        .map(|r| [r.min.to_vec2() / scale, r.max.to_vec2() / scale])
                };
                let reference = measure(20.);
                for scale in [0.8, 3.9, 8.5, 42., 150.] {
                    for (a, b) in measure(scale)
                        .into_iter()
                        .flatten()
                        .zip(reference.into_iter().flatten())
                    {
                        assert!((a - b).length() < 0.001, "{a:?} vs {b:?} at {scale}");
                    }
                    let text =
                        sheet_text(ui.painter(), "LM7805CT/NOPB", scale * 2., Color32::BLACK);
                    assert!((text.shape.galley.size().x - text.size.x).abs() <= 0.51);
                }
            })
            .textures_delta
            .clear();
    }

    #[test]
    fn free_caption_drag_tracks_both_modifiers_until_mouse_release() {
        let grid = 0.5;
        let step = grid_native_step(grid);
        let held = Modifiers::CTRL | Modifiers::SHIFT;
        let free = Modifiers::NONE;
        for keys in [free, Modifiers::CTRL, Modifiers::SHIFT, held, free] {
            assert_eq!(
                caption_step(&[], keys, grid),
                if keys == held { 1 } else { step }
            );
        }
        let release = |modifiers| egui::Event::PointerButton {
            pos: Pos2::ZERO,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers,
        };
        assert_eq!(caption_step(&[release(held)], free, grid), 1);
        assert_eq!(caption_step(&[release(free)], held, grid), step);
    }
}
