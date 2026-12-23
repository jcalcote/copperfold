//! Sheet-local keyboard menus, numeric input and pickup-point motion.
use super::*;
use egui::{Key, Modifiers};

type Point = [f64; 2];
pub(super) fn effective(ui: &Ui, mut grid: pubdoc::DrawingGrid) -> pubdoc::DrawingGrid {
    if ui.input(|i| i.modifiers.ctrl && i.modifiers.shift) {
        grid.visible = false;
    }
    grid
}
#[derive(Default)]
pub(super) struct State {
    popup: Option<(Key, Pos2)>,
    pub offsets: Option<[String; 2]>,
    pub zoom: Option<f32>,
    pub focus: Option<usize>,
    reference: bool,
    moving: Option<Move>,
    pub overlaps: Vec<usize>,
}
impl State {
    pub fn hint(&self) -> Option<&'static str> {
        if self.reference {
            Some("Move · Pick reference · Esc cancels")
        } else if let Some(m) = &self.moving {
            Some(if m.unsupported {
                "Cannot transform · Select only unlinked graphics"
            } else if m.drag {
                "Move · Release to place · Esc cancels"
            } else {
                "Move · Pick destination · Esc cancels"
            })
        } else {
            None
        }
    }
    pub fn active(&self) -> bool {
        self.reference || self.moving.is_some()
    }
    pub fn cancel(&mut self) {
        self.moving = None;
        self.reference = false;
        self.popup = None;
        self.focus = None;
        self.offsets = None;
        self.overlaps.clear();
    }
    pub fn start(&mut self, point: Point, drag: bool) {
        self.reference = false;
        self.moving = Some(Move {
            point,
            drag,
            ..Default::default()
        });
    }
}
#[derive(Default)]
struct Move {
    point: Point,
    drag: bool,
    delta: Point,
    unsupported: bool,
    flip: bool,
    turns: u8,
}
impl Move {
    fn transform(&mut self, key: Key, shift: bool) {
        // Canonical representation is a vertical reflection followed by CCW turns.
        self.turns = match key {
            Key::X | Key::Y => {
                self.flip = !self.flip;
                (if key == Key::X { 6 } else { 4 }) - self.turns
            }
            _ => self.turns + if shift { 3 } else { 1 },
        } % 4;
    }
    fn apply(&self, o: &mut Object) {
        let [x, y] = self.point;
        let [cx, cy] = o.center();
        let (mut u, mut v) = (cx - x, cy - y);
        if self.flip {
            o.transform_graphic(true);
            u = -u;
        }
        for _ in 0..self.turns {
            o.transform_graphic(false);
            (u, v) = (v, -u);
        }
        o.at = [
            x + u - o.size[0] / 2. + self.delta[0],
            y + v - o.size[1] / 2. + self.delta[1],
        ];
    }
}
fn parse(text: &str) -> Option<f64> {
    let s = text.trim();
    s.strip_suffix("mm")
        .unwrap_or(s)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
}
impl Editor {
    fn movable(&self) -> bool {
        self.selected.is_some()
            && self.title_selection.is_none()
            && self.captions.view.is_none()
            && !self.gesture()
    }
    pub(super) fn popup_keys(&mut self, ui: &Ui) -> bool {
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if let Some((menu, _)) = self.motion.popup {
            if menu == Key::M && key(Key::S) && self.movable() {
                self.motion.reference = true;
            } else if menu == Key::V && (key(Key::D) || key(Key::F)) {
                self.zoom = 1.;
            } else if !key(Key::Escape) {
                return true;
            }
            self.motion.popup = None;
            return true;
        }
        for k in [Key::Z, Key::M, Key::S, Key::V] {
            if (!self.gesture() || matches!(k, Key::V | Key::Z)) && key(k) {
                let pos = ui
                    .input(|i| i.pointer.hover_pos())
                    .unwrap_or_else(|| ui.clip_rect().center());
                self.motion.popup = Some((k, pos));
                return true;
            }
        }
        false
    }
    pub(super) fn move_commands(&mut self, ui: &mut Ui) -> bool {
        let active = self.movable();
        if ui
            .add_enabled(
                active,
                egui::Button::new("Move Selection")
                    .shortcut_text("M, S")
                    .min_size(egui::vec2(200., 19.))
                    .frame_when_inactive(false),
            )
            .clicked()
        {
            self.motion.reference = true;
            return true;
        }
        if ui
            .add_enabled(
                active,
                egui::Button::new("Move Selection by X, Y…")
                    .min_size(egui::vec2(200., 19.))
                    .frame_when_inactive(false),
            )
            .clicked()
        {
            self.motion.offsets = Some(["0 mm".into(), "0 mm".into()]);
            return true;
        }
        false
    }
    pub(super) fn popup(&mut self, ui: &Ui) {
        let Some((key, pos)) = self.motion.popup else {
            return;
        };
        let area = egui::Area::new(egui::Id::unique(("drawing commands", key)))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        ui.set_min_width(200.);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        match key {
                            Key::M => self.move_commands(ui),
                            Key::S => {
                                if ui.button("Select All on Sheet     Ctrl+A").clicked() {
                                    self.select_all(ui);
                                    true
                                } else if ui.button("Deselect All                 Esc").clicked() {
                                    self.clear_selection();
                                    true
                                } else {
                                    false
                                }
                            }
                            _ => {
                                for (name, m) in [
                                    ("Fit Document (active sheet)", 0.),
                                    ("Fit Selected Sheet", 0.),
                                    ("Zoom In", 1.25),
                                    ("Zoom Out", 0.8),
                                ] {
                                    if ui.button(name).clicked() {
                                        self.zoom = (self.zoom * m).clamp(1., 4.);
                                        return true;
                                    }
                                }
                                false
                            }
                        }
                    })
                    .inner
            });
        if area.inner || area.response.clicked_elsewhere() {
            self.motion.popup = None;
        }
    }
    pub(super) fn motion_dialog(&mut self, ui: &Ui) {
        let grid = self.grid_dialog.is_some();
        if !grid && self.motion.offsets.is_none() {
            return;
        }
        let mut close = false;
        let response = surface::dialog(
            ui.ctx(),
            if grid { "drawing_grid" } else { "drawing_move" },
        )
        .show(ui.ctx(), |ui| {
            ui.set_width(if grid { 235. } else { 280. });
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                ui.strong(if grid {
                    "Snap Grid (mm)"
                } else {
                    "Get X / Y Offsets"
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = ui
                        .add(
                            egui::Button::new("×")
                                .fill(Color32::from_rgb(169, 27, 19))
                                .min_size(egui::vec2(30., 20.)),
                        )
                        .clicked();
                });
            });
            let mut offset = None;
            let mut spacing = None;
            let valid = if let Some(text) = &mut self.grid_dialog {
                ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
                spacing = parse(text).filter(|x| (0.01..=1000.).contains(x));
                if spacing.is_none() {
                    ui.colored_label(Color32::LIGHT_RED, "Enter 0.01–1000 mm");
                }
                spacing.is_some()
            } else {
                let fields = self.motion.offsets.as_mut().unwrap();
                for (axis, text) in ["X Offset", "Y Offset"].into_iter().zip(fields.iter_mut()) {
                    ui.horizontal(|ui| {
                        ui.label(axis);
                        ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
                    });
                }
                if let [Some(x), Some(y)] = fields.each_ref().map(|s| parse(s)) {
                    let sh = &self.book.documents[self.doc].sheets[self.index];
                    let ids = self.group.collect(sh, self.selected);
                    if edit::can_shift(sh, &ids, [x, y]) {
                        offset = Some([x, y]);
                    } else {
                        ui.colored_label(
                            Color32::LIGHT_RED,
                            "Move exceeds ±10000 mm coordinate limit",
                        );
                    }
                } else {
                    ui.colored_label(Color32::LIGHT_RED, "Enter two signed distances in mm");
                }
                offset.is_some()
            };
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 170.).max(0.));
                if (ui
                    .add_enabled(
                        valid,
                        egui::Button::new("OK").min_size(egui::vec2(80., 24.)),
                    )
                    .clicked()
                    || enter)
                    && valid
                {
                    if let Some(v) = spacing {
                        self.book.documents[self.doc].grid.mm = v;
                        close = true;
                    }
                    if let Some(delta) = offset {
                        let sh = &mut self.book.documents[self.doc].sheets[self.index];
                        let ids = self.group.collect(sh, self.selected);
                        close = edit::shift(sh, ids, delta);
                    }
                }
                close |= ui
                    .add_sized([80., 24.], egui::Button::new("Cancel"))
                    .clicked();
            });
        });
        if close || response.should_close() || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.grid_dialog = None;
            self.motion.offsets = None;
        }
    }
    // Leave all saved coordinates untouched until release or explicit confirmation.
    pub(super) fn move_preview(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        z: f32,
        c: &Preview,
    ) -> Option<(std::collections::HashSet<Id>, Point)> {
        let pos = |p: Pos2| {
            let v = (p - r.rect.min) / z;
            [v.x as f64, v.y as f64]
        };
        let screen = |p: Point| r.rect.min + egui::vec2(p[0] as f32, p[1] as f32) * z;
        if !self.motion.active() {
            return None;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        if r.secondary_clicked() {
            self.motion.cancel();
            return Some(Default::default());
        }
        let Some(i) = self.selected else {
            self.motion.cancel();
            return None;
        };
        let d = &mut self.book.documents[self.doc];
        let grid = effective(ui, d.grid);
        let sh = &mut d.sheets[self.index];
        let Some(p) = ui.input(|i| i.pointer.latest_pos()) else {
            return Some(Default::default());
        };
        let target = pos(p);
        if self.motion.reference {
            if r.clicked() {
                self.motion.start(grid.position(target), false);
            }
            return Some(Default::default());
        }
        let movement = self.motion.moving.as_mut().unwrap();
        let ids = self.group.collect(sh, Some(i));
        for key in [Key::Space, Key::X, Key::Y] {
            if !ui.ctx().text_edit_focused()
                && ui.input_mut(|i| {
                    !i.modifiers.command && !i.modifiers.alt && i.consume_key(i.modifiers, key)
                })
            {
                movement.unsupported = sh
                    .items
                    .iter()
                    .any(|o| ids.contains(&o.id) && (!o.kind.graphical() || o.view.is_some()));
                if !movement.unsupported {
                    movement.transform(key, ui.input(|i| i.modifiers.shift));
                }
            }
        }
        let base = if movement.drag {
            sh.items[i].at
        } else {
            movement.point
        };
        let mut dest = grid.position([0, 1].map(|a| base[a] + target[a] - movement.point[a]));
        if grid.snap && self.group.snapping && movement.turns == 0 && !movement.flip {
            let at = [0, 1].map(|a| sh.items[i].at[a] + dest[a] - base[a]);
            let snapped = edit::snap(sh, i, &self.group, at, z);
            dest = [0, 1].map(|a| dest[a] + snapped[a] - at[a]);
        }
        movement.delta = [0, 1].map(|a| dest[a] - base[a]);
        let paint = ui.painter_at(r.rect);
        let stroke = egui::Stroke::new(1.5, Color32::from_rgb(16, 133, 210));
        let transformed = movement.flip || movement.turns != 0;
        let done = if movement.drag {
            r.drag_stopped()
        } else {
            r.clicked()
        };
        let mut changes = vec![];
        for o in sh.items.iter().filter(|o| ids.contains(&o.id)) {
            let mut next = o.clone();
            movement.apply(&mut next);
            if next.kind.graphical() && next.kind != Kind::Picture {
                let mut points = next.graphic_points();
                if next.kind == Kind::Region {
                    points.push(points[0]);
                }
                paint.add(egui::Shape::line(
                    points.into_iter().map(screen).collect(),
                    stroke,
                ));
            } else {
                let [a, b] = c
                    .board_extents
                    .get(&o.id)
                    .copied()
                    .unwrap_or([[0.; 2], next.size]);
                let pt = |v: Point| screen([v[0] + next.at[0], v[1] + next.at[1]]);
                let bounds = if let Some(a) = c.annotations.get(&o.id) {
                    let [lo, hi] = a.bounds.map(screen);
                    Rect::from_min_max(lo, hi).translate(screen(next.at) - screen(o.at))
                } else {
                    Rect::from_two_pos(pt(a), pt(b))
                };
                paint.rect_stroke(bounds, 0., stroke, egui::StrokeKind::Outside);
            }
            if done && transformed {
                changes.push(next);
            }
        }
        let delta = movement.delta;
        if done {
            self.motion.cancel();
            if transformed {
                if changes
                    .iter()
                    .all(|o| o.at.iter().all(|v| v.abs() <= 10000.))
                {
                    for item in changes {
                        let i = sh.items.iter().position(|o| o.id == item.id).unwrap();
                        sh.items[i] = item;
                    }
                } else {
                    self.error = "Transform exceeds sheet coordinate limits".into();
                }
            } else if !edit::shift(sh, ids.clone(), delta) {
                self.error = "Move exceeds sheet coordinate limits".into();
            }
            ui.ctx().request_repaint();
            return Some(Default::default());
        }
        Some((ids, delta))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transform_uses_pickup_axes_and_composes_picture_orientation() {
        let line = Object::graphic_from(Kind::Line, &[[11., 8.], [15., 12.]]).unwrap();
        for (key, shift, start, end) in [
            (Key::Space, false, [8., 9.], [12., 5.]),
            (Key::Space, true, [12., 11.], [8., 15.]),
            (Key::X, false, [11., 12.], [15., 8.]),
            (Key::Y, false, [9., 8.], [5., 12.]),
        ] {
            let mut m = Move {
                point: [10., 10.],
                ..Default::default()
            };
            m.transform(key, shift);
            let mut changed = line.clone();
            m.apply(&mut changed);
            assert_eq!(changed.graphic_points(), vec![start, end]);
        }
        let mut m = Move {
            point: [10., 10.],
            delta: [1., 2.],
            ..Default::default()
        };
        m.transform(Key::Space, false);
        m.transform(Key::X, false);
        let mut picture = Object::graphic_from(Kind::Picture, &[[11., 8.], [15., 10.]]).unwrap();
        m.apply(&mut picture);
        assert_eq!(picture.at, [9., 13.]);
        assert_eq!(picture.size, [2., 4.]);
        assert_eq!((picture.graphic.quarter, picture.graphic.flip), (1, true));
    }
    #[test]
    fn reject_nonfinite_distance_and_atomic_overflow() {
        for text in ["nan", "inf", "-inf", "1e400", "1mm mm", "x", ""] {
            assert_eq!(parse(text), None);
        }
        assert_eq!(parse(" -4.01 mm "), Some(-4.01));
        let mut sh = DrawingSheet::blank("Paper");
        sh.items.push(Object::new(Kind::Assembly, [10., 10.]));
        let mut dim = Object::new(Kind::Horizontal, [3., 9999.]);
        dim.view = Some(sh.items[0].id);
        sh.items.push(dim);
        let before = sh.clone();
        assert!(!edit::shift(&mut sh, [before.items[0].id].into(), [1., 2.]));
        assert_eq!(sh, before);
    }
}
