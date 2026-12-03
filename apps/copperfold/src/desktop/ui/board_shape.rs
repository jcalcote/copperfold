use super::*;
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
        for (i, edge) in outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .enumerate()
        {
            let middle = view.screen(*edge.0).lerp(view.screen(*edge.1), 0.5);
            p.rect_filled(
                Rect::from_center_size(middle, Vec2::splat(10.)),
                1.,
                Color32::WHITE,
            );
            if r.drag_started_by(egui::PointerButton::Primary)
                && ui
                    .input(|i| i.pointer.press_origin())
                    .is_some_and(|at| at.distance(middle) < 12.)
            {
                self.board_edge = Some((i, outline.clone()));
            }
        }
        if let Some((edge, original)) = &self.board_edge
            && let Some(cursor) = r.interact_pointer_pos()
        {
            if original != outline {
                self.board_edge = None;
                self.status = "Board shape changed during drag".into();
                return;
            }
            let edge = *edge;
            let at = view.native(cursor, self.grid);
            let preview = eda_engine::board_shape::move_edge(outline, edge, at);
            if let Some(points) = &preview {
                let screen = points.iter().map(|p| view.screen(*p)).collect();
                p.add(egui::Shape::closed_line(
                    screen,
                    Stroke::new(2., Color32::LIGHT_GREEN),
                ));
                self.status = format!(
                    "Board shape · {:.3} × {:.3} mm",
                    points[0].x.abs_diff(points[2].x) as f64 * 0.00000254,
                    points[0].y.abs_diff(points[2].y) as f64 * 0.00000254
                );
            } else {
                self.status = "Edge cannot cross the opposite edge".into();
            }
            if r.drag_stopped() {
                self.board_edge = None;
                if preview.as_ref().is_some_and(|points| points != outline) {
                    self.execute(Command::MoveBoardEdge {
                        edge_index: edge,
                        position: coordinate(at),
                    });
                }
            }
        }
    }
}
