use super::*;
use eda_engine::board_shape::{move_edge, valid_outline};

#[derive(Clone, Copy)]
pub(super) enum Handle {
    Corner(usize),
    Edge(usize),
}

impl Handle {
    fn preview(self, outline: &[Point], at: Point) -> Option<Vec<Point>> {
        match self {
            Self::Edge(i) => move_edge(outline, i, at),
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
            let preview = handle.preview(outline, view.native(cursor, self.grid));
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
