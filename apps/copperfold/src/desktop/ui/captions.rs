use super::*;
pub(super) use eda_engine::commands::CaptionField;
#[derive(Default)]
pub(super) struct SheetHits {
    pub labels: Vec<(Id, Rect)>,
    pub captions: Vec<Hit>,
}
pub(super) struct Hit {
    pub id: Id,
    pub field: CaptionField,
    pub rect: Rect,
}
pub(super) type Key = (Id, CaptionField);
impl Hit {
    fn key(&self) -> Key {
        (self.id, self.field)
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Filter {
    #[default]
    Normal,
    All,
    Only(CaptionField),
}
impl Filter {
    pub(super) fn active(self) -> bool {
        self != Self::Normal
    }
}
impl SchematicFilter {
    fn admits(self, field: CaptionField) -> bool {
        match self.text {
            Filter::Normal => {
                if field == CaptionField::Power {
                    self.labels
                } else {
                    self.components
                }
            }
            Filter::All => true,
            Filter::Only(wanted) => field == wanted,
        }
    }
}
impl Selection {
    pub(super) fn add_captions(
        &mut self,
        hits: &[Hit],
        rect: Rect,
        crossing: bool,
        filter: SchematicFilter,
    ) {
        for h in hits {
            if filter.admits(h.field)
                && (if crossing {
                    rect.intersects(h.rect)
                } else {
                    rect.contains_rect(h.rect)
                })
            {
                self.captions.insert(h.key());
            }
        }
    }
}
pub(super) struct Drag {
    members: Vec<(Key, Point)>,
    anchor: Point,
    grab: Vec2,
    revision: Option<ProjectRevision>,
}

impl Drag {
    pub(super) fn positions(
        &self,
        ui: &egui::Ui,
        view: &View,
        pointer: Pos2,
        grid: f32,
    ) -> impl Iterator<Item = (Id, CaptionField, Point)> + '_ {
        let step = ui.input(|input| caption_step(&input.events, input.modifiers, grid));
        self.translated(view.native_at_step(pointer + self.grab, step))
    }
    fn translated(&self, target: Point) -> impl Iterator<Item = (Id, CaptionField, Point)> + '_ {
        let dx = target.x - self.anchor.x;
        let dy = target.y - self.anchor.y;
        self.members
            .iter()
            .map(move |&((id, field), p)| (id, field, Point::new(p.x + dx, p.y + dy)))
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
    pub(super) fn caption_filter(&mut self, ui: &mut egui::Ui) {
        use CaptionField::*;
        let old = self.sch_filter.text;
        ui.horizontal_wrapped(|ui| {
            for (mode, text) in [
                (Filter::Normal, "Objects"),
                (Filter::All, "Text only"),
                (Filter::Only(Designator), "Designators"),
                (Filter::Only(Value), "Values"),
                (Filter::Only(Power), "Power captions"),
            ] {
                ui.selectable_value(&mut self.sch_filter.text, mode, text);
            }
        });
        if old != self.sch_filter.text {
            self.selection.replace(None);
        }
        if self.sch_filter.text.active() {
            ui.label("Box-select captions or Shift-click to toggle. Drag any selected caption. Choose Objects to resume circuit editing.");
        }
        if !self.selection.captions.is_empty() {
            ui.label(format!(
                "{} captions selected",
                self.selection.captions.len()
            ));
        }
    }
    pub(super) fn paint_caption_selection(&mut self, painter: &egui::Painter, hits: &[Hit]) {
        if std::mem::take(&mut self.selection.all_captions) {
            self.selection
                .add_captions(hits, Rect::EVERYTHING, false, self.sch_filter);
        }
        if self.sch_filter.text.active() && self.tool == Tool::Select {
            painter.text(
                painter.clip_rect().left_bottom() + Vec2::new(8., -8.),
                egui::Align2::LEFT_BOTTOM,
                format!(
                    "Text filter · {} selected · Esc to exit",
                    self.selection.captions.len()
                ),
                egui::FontId::proportional(13.),
                Color32::from_rgb(105, 50, 0),
            );
        }
        if self.selection.captions.is_empty() {
            return;
        }
        for h in hits {
            if self.selection.captions.contains(&h.key()) {
                painter.rect_stroke(
                    h.rect.expand(2.),
                    1.,
                    Stroke::new(1.5, Color32::from_rgb(190, 78, 0)),
                    egui::StrokeKind::Outside,
                );
            }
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
        let filter = self.sch_filter;
        let hit = |p| {
            hits.iter().rev().find(|h| {
                self.documents
                    .filters
                    .get(&self.tab)
                    .is_none_or(|f| f.allows(h.id))
                    && h.rect.contains(p)
                    && filter.admits(h.field)
            })
        };
        if self.caption_drag.is_none() {
            if response.drag_started_by(primary)
                && let Some(here) = ui.input(|i| i.pointer.press_origin())
                && let Some(h) = hit(here)
            {
                if !self.selection.captions.contains(&h.key()) {
                    if filter.text.active() {
                        self.selection.replace(None);
                        self.selection.captions.insert(h.key());
                    } else {
                        self.selection.replace(Some(h.id));
                    }
                }
                let members = hits
                    .iter()
                    .filter(|item| {
                        item.key() == h.key() || self.selection.captions.contains(&item.key())
                    })
                    .map(|item| (item.key(), view.native_at_step(item.rect.center(), 1)))
                    .collect();
                self.caption_drag = Some(Drag {
                    members,
                    anchor: view.native_at_step(h.rect.center(), 1),
                    grab: h.rect.center() - here,
                    revision: self.revision,
                });
            } else if let Some(h) = response.hover_pos().and_then(hit) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                if response.clicked_by(primary) {
                    let shift = ui.input(|i| i.modifiers.shift);
                    if filter.text.active() || !self.selection.captions.is_empty() {
                        if !shift {
                            self.selection.replace(None);
                        }
                        if !self.selection.captions.remove(&h.key()) {
                            self.selection.captions.insert(h.key());
                        }
                    } else {
                        if response.double_clicked() {
                            self.selection.replace(Some(h.id));
                        } else {
                            self.selection.canvas_pick(Some(h.id), shift);
                        }
                    }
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
                let positions = drag
                    .positions(ui, view, pos, self.grid)
                    .map(|(id, field, p)| (id, field, coordinate(p)))
                    .collect();
                self.execute(Command::SetSchematicTextPositions { positions });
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
    fn caption_box_selects_fields_independently_and_preserves_spacing() {
        use CaptionField::*;
        let id = eda_engine::fixture::power_io().schematic.components[0].id;
        let hit = |field, x| Hit {
            id,
            field,
            rect: Rect::from_min_size(Pos2::new(x, 0.), Vec2::splat(10.)),
        };
        let hits = [hit(Designator, 0.), hit(Value, 20.)];
        let mut selected = Selection::default();
        let area = Rect::from_min_max(Pos2::ZERO, Pos2::new(22., 14.));
        let mut filter = SchematicFilter {
            text: Filter::All,
            ..Default::default()
        };
        selected.add_captions(&hits, area, false, filter);
        assert_eq!(selected.captions, HashSet::from([(id, Designator)]));
        selected.add_captions(&hits, area, true, filter);
        assert_eq!(selected.captions.len(), 2);
        assert!(selected.ids.is_empty());
        selected.replace(None);
        filter.text = Filter::Only(Value);
        selected.add_captions(&hits, Rect::EVERYTHING, false, filter);
        assert_eq!(selected.captions, HashSet::from([(id, Value)]));
        let anchor = Point::new(125, 89);
        let drag = Drag {
            members: vec![
                ((id, Designator), anchor),
                ((id, Value), Point::new(130, 75)),
            ],
            anchor,
            grab: Vec2::ZERO,
            revision: None,
        };
        let result = drag.translated(Point::new(200, 100)).collect::<Vec<_>>();
        assert_eq!(
            result,
            vec![
                (id, Designator, Point::new(200, 100)),
                (id, Value, Point::new(205, 86))
            ]
        );
    }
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
            mirrored: false,
            hide_name: false,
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
                        Some(Color32::BLACK),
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
