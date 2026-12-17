use super::*;
use eda_engine::board_shape::{move_edge, valid_outline};

#[derive(Clone, Copy)]
pub(super) enum Handle {
    Corner(usize),
    Edge(usize),
    Insert(usize),
}

impl Handle {
    fn preview(self, outline: &[Point], at: Point) -> Option<Vec<Point>> {
        match self {
            Self::Edge(i) => move_edge(outline, i, at),
            Self::Insert(i) => {
                let mut points = outline.to_vec();
                points.insert(i + 1, at);
                valid_outline(&points).then_some(points)
            }
            Self::Corner(i) => {
                let mut points = outline.to_vec();
                *points.get_mut(i)? = at;
                valid_outline(&points).then_some(points)
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn edit_board_shape(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        view: &View,
        state: &ProjectState,
    ) {
        let outline = &state.pcb.board.outline;
        if r.secondary_clicked() {
            self.reset_editor_interaction();
            return;
        }
        let origin = ui.input(|i| i.pointer.press_origin());
        let rectangular = outline
            .first()
            .is_some_and(|a| move_edge(outline, 0, *a).is_some());
        let mut closest = None;
        for (i, (a, b)) in outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .enumerate()
        {
            let a = view.screen(*a);
            for (handle, center, color) in [
                (Handle::Corner(i), a, Color32::WHITE),
                (
                    Handle::Edge(i),
                    a.lerp(view.screen(*b), 0.5),
                    Color32::WHITE,
                ),
            ] {
                if matches!(handle, Handle::Edge(_)) && !rectangular {
                    continue;
                }
                let rect = Rect::from_center_size(center, Vec2::splat(10.));
                if matches!(handle, Handle::Edge(_)) {
                    p.rect_stroke(rect, 1., Stroke::new(2., color), egui::StrokeKind::Inside);
                } else {
                    p.rect_filled(rect, 1., color);
                }
                if let Some(distance) = origin.map(|v| v.distance(center))
                    && distance < 12.
                    && closest.is_none_or(|(d, _)| distance < d)
                {
                    closest = Some((distance, handle));
                }
            }
        }
        let pressed = ui.input(|i| i.pointer.primary_down());
        if pressed
            && ui.input(|i| i.key_pressed(egui::Key::Delete))
            && let Some((_, Handle::Corner(i))) = closest
        {
            let mut changed = outline.clone();
            changed.remove(i);
            self.board_edge = None;
            if valid_outline(&changed) {
                self.execute(Command::SetBoardOutline {
                    vertices: changed.into_iter().map(coordinate).collect(),
                });
            } else {
                self.status = "Removing this corner would invalidate the board shape".into();
            }
            return;
        }
        if ui.input(|i| i.modifiers.ctrl)
            && let Some(cursor) = r.hover_pos()
        {
            let pick = if pressed {
                origin.unwrap_or(cursor)
            } else {
                cursor
            };
            let mut nearest = None;
            for (i, (a, b)) in outline
                .iter()
                .zip(outline.iter().cycle().skip(1))
                .enumerate()
            {
                let (a, b) = (view.screen(*a), view.screen(*b));
                let edge = b - a;
                let t = (pick - a).dot(edge) / edge.length_sq();
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let on = a + t * edge;
                let distance = on.distance(pick);
                if distance <= 9. && nearest.is_none_or(|(d, _, _)| distance < d) {
                    nearest = Some((distance, i, on));
                }
            }
            if let Some((_, i, on)) = nearest {
                p.circle_filled(on, 5., Color32::LIGHT_GREEN);
                closest = Some((0., Handle::Insert(i)));
            }
        }
        if r.drag_started_by(egui::PointerButton::Primary)
            && let Some((_, handle)) = closest
        {
            self.board_edge = Some((handle, outline.clone()));
        }
        if let Some((handle, original)) = &self.board_edge
            && let Some(cursor) = r.interact_pointer_pos()
        {
            if original != outline {
                self.board_edge = None;
                self.status = "Board shape changed during drag".into();
                return;
            }
            let at = view.native(cursor, self.grid);
            let preview = if let Handle::Corner(i) = *handle
                && ui.input(|i| i.modifiers.shift)
            {
                eda_engine::board_shape::round_corner(outline, i, at)
            } else {
                handle.preview(outline, at)
            };
            if let Some(points) = &preview {
                p.add(egui::Shape::closed_line(
                    points.iter().map(|p| view.screen(*p)).collect(),
                    Stroke::new(2., Color32::LIGHT_GREEN),
                ));
                let (min_x, max_x) = points
                    .iter()
                    .map(|p| p.x)
                    .fold((i64::MAX, i64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
                let (min_y, max_y) = points
                    .iter()
                    .map(|p| p.y)
                    .fold((i64::MAX, i64::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
                self.status = format!(
                    "Board shape · {:.3} × {:.3} mm",
                    max_x.abs_diff(min_x) as f64 * 0.00000254,
                    max_y.abs_diff(min_y) as f64 * 0.00000254
                );
            } else {
                self.status = "Board edges cannot cross or collapse".into();
            }
            if r.drag_stopped() {
                self.board_edge = None;
                if let Some(points) = preview
                    && &points != outline
                {
                    self.execute(Command::SetBoardOutline {
                        vertices: points.into_iter().map(coordinate).collect(),
                    });
                }
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn begin_outline_tool(&mut self, tool: Tool) {
        self.reset_editor_interaction();
        if let Some(state) = &self.state {
            self.original_outline = state.pcb.board.outline.clone();
            self.tool = tool;
        }
    }
    fn outline_current(&mut self) -> bool {
        if self
            .state
            .as_ref()
            .is_some_and(|s| s.pcb.board.outline == self.original_outline)
        {
            return true;
        }
        self.reset_editor_interaction();
        self.status = "Board shape changed. Restart the command.".into();
        false
    }
    pub(super) fn finish_outline(&mut self) {
        if !self.outline_current() {
            return;
        }
        if self.path.len() < 3 {
            self.reset_editor_interaction();
            self.status = "Board shape definition canceled".into();
        } else if valid_outline(&self.path) {
            if self.execute_result(Command::SetBoardOutline {
                vertices: self.path.iter().copied().map(coordinate).collect(),
            }) {
                self.reset_editor_interaction();
            }
        } else {
            self.status = "Edges cross or collapse. Backspace removes the last vertex.".into();
        }
    }
    pub(super) fn redefine_board_shape(
        &mut self,
        r: &egui::Response,
        p: &egui::Painter,
        view: &View,
    ) {
        if !self.outline_current() {
            return;
        }
        if r.secondary_clicked() {
            self.finish_outline();
            return;
        }
        let cursor = r.hover_pos().map(|p| view.native(p, self.grid));
        if r.clicked()
            && let Some(at) = cursor
        {
            if self.path.len() >= 3 && self.path.first() == Some(&at) {
                self.finish_outline();
                return;
            }
            if self.path.last() != Some(&at) {
                self.path.push(at);
            }
        }
        let mut points = self.path.clone();
        if let Some(at) = cursor
            && points.last() != Some(&at)
        {
            points.push(at);
        }
        let color = if points.len() < 3 || valid_outline(&points) {
            Color32::LIGHT_GREEN
        } else {
            Color32::LIGHT_RED
        };
        if points.len() > 1 {
            p.add(egui::Shape::closed_line(
                points.into_iter().map(|v| view.screen(v)).collect(),
                Stroke::new(2., color),
            ));
        }
        for &at in &self.path {
            p.circle_filled(view.screen(at), 3., color);
        }
    }
}

impl DesktopApp {
    pub(super) fn move_board_shape(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        view: &View,
    ) {
        if !self.outline_current() {
            return;
        }
        if r.secondary_clicked() {
            self.reset_editor_interaction();
            return;
        }
        let Some(cursor) = r.hover_pos() else {
            return;
        };
        let at = view.native(cursor, self.grid);
        let outline = &self.original_outline;
        let (Some(x), Some(y)) = (
            outline.iter().map(|p| p.x).min(),
            outline.iter().map(|p| p.y).min(),
        ) else {
            return;
        };
        let (Some(dx), Some(dy)) = (at.x.checked_sub(x), at.y.checked_sub(y)) else {
            return;
        };
        let Some(points) = outline
            .iter()
            .map(|p| Some(Point::new(p.x.checked_add(dx)?, p.y.checked_add(dy)?)))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        p.add(egui::Shape::closed_line(
            points.iter().map(|v| view.screen(*v)).collect(),
            Stroke::new(2., Color32::LIGHT_GREEN),
        ));
        if (r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)))
            && ((dx, dy) == (0, 0)
                || self.execute_result(if self.tool == Tool::MoveBoard {
                    Command::MoveBoard {
                        offset: coordinate(Point::new(dx, dy)),
                    }
                } else {
                    Command::SetBoardOutline {
                        vertices: points.into_iter().map(coordinate).collect(),
                    }
                }))
        {
            self.reset_editor_interaction();
        }
    }
}
