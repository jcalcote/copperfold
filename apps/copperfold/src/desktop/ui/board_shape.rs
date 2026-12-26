use super::*;
use eda_engine::board_shape::{move_edge, valid_outline};

#[derive(Default)]
pub(super) struct Options {
    pub planning: bool,
    pub modify: bool,
    alternate: bool,
    arc: bool,
    style: usize,
    reverse: bool,
    single: bool,
    start: usize,
    rotation: u16,
    mirror: [bool; 2],
}

pub(super) fn edge_at(
    outline: &[Point],
    v: &View,
    cursor: Pos2,
    grid: f32,
) -> Option<(usize, Point)> {
    let at = v.native(cursor, grid);
    outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .enumerate()
        .filter_map(|(i, (a, b))| {
            let delta = v.screen(*b) - v.screen(*a);
            let t = ((v.screen(at) - v.screen(*a)).dot(delta) / delta.length_sq()).clamp(0., 1.);
            let coord = |x: i64, y: i64| x + ((y - x) as f64 * f64::from(t)).round() as i64;
            let q = Point::new(coord(a.x, b.x), coord(a.y, b.y));
            let distance = cursor.distance(v.screen(q));
            (distance <= 9. + grid * v.camera.scale * 0.71).then_some((distance, i, q))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i, q)| (i, q))
}

#[derive(Clone, Copy)]
pub(super) enum Handle {
    Corner(usize),
    Edge(usize),
    Midpoint(usize),
    Insert(usize),
    Miter(usize),
    Arc(usize),
}

impl Handle {
    fn action(self, opt: &Options, outline: &[Point]) -> Self {
        match self {
            Self::Corner(i) if opt.arc => Self::Arc(i),
            Self::Midpoint(i) | Self::Edge(i) if opt.arc => {
                // Every chord in a sampled quarter-circle has its own
                // handles. They belong to the whole radius in Arc mode.
                let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
                if a.x != b.x && a.y != b.y {
                    Self::Arc(i)
                } else {
                    self
                }
            }
            _ => self.mode(opt.alternate),
        }
    }
    fn mode(self, alternate: bool) -> Self {
        match self {
            Self::Corner(i) if alternate => Self::Miter(i),
            Self::Midpoint(i) if alternate => Self::Insert(i),
            other => other,
        }
    }
    fn preview(self, outline: &[Point], at: Point) -> Option<Vec<Point>> {
        match self {
            Self::Edge(i) | Self::Midpoint(i) => {
                if outline.len() == 4 && move_edge(outline, i, outline[i]).is_some() {
                    return move_edge(outline, i, at);
                }
                let j = (i + 1) % outline.len();
                let (a, b) = (outline[i], outline[j]);
                let (x, y) = ((b.y - a.y) as f64, (a.x - b.x) as f64);
                let t = ((at.x - a.x) as f64 * x + (at.y - a.y) as f64 * y) / (x * x + y * y);
                let mut points = outline.to_vec();
                for k in [i, j] {
                    points[k].x += (x * t).round() as i64;
                    points[k].y += (y * t).round() as i64;
                }
                valid_outline(&points).then_some(points)
            }
            Self::Arc(i) => eda_engine::board_shape::revise_corner(outline, i, at),
            Self::Miter(i) => {
                let b = outline[i];
                let n = outline.len();
                let r = b.x.abs_diff(at.x).max(b.y.abs_diff(at.y)) as f64;
                let trim = |p: Point| {
                    let (x, y) = ((p.x - b.x) as f64, (p.y - b.y) as f64);
                    let t = r / x.hypot(y);
                    (t < 1.).then_some(Point::new(
                        b.x + (x * t).round() as i64,
                        b.y + (y * t).round() as i64,
                    ))
                };
                let mut points = outline.to_vec();
                points.splice(
                    i..=i,
                    [trim(outline[(i + n - 1) % n])?, trim(outline[(i + 1) % n])?],
                );
                valid_outline(&points).then_some(points)
            }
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
        p.add(egui::Shape::closed_line(
            outline.iter().map(|q| view.screen(*q)).collect(),
            Stroke::new(2., Color32::GREEN),
        ));
        if !self.pcb_ui.filter.other {
            self.board_edge = None;
            self.status = "Enable Other in Selection Filter to edit the board".into();
            return;
        }
        if ui.input(|i| i.modifiers.shift && i.key_pressed(egui::Key::Space)) {
            let opt = &mut self.pcb_ui.outline;
            (opt.alternate, opt.arc) = (!opt.alternate && !opt.arc, opt.alternate);
            self.status = if opt.arc {
                "Arc · drag a right-angle corner or an existing radius"
            } else if opt.alternate {
                "Miter Corner · Break Edge"
            } else {
                "Move Corner · Move Edge"
            }
            .into();
        }
        let origin = ui.input(|i| i.pointer.press_origin()).or(r.hover_pos());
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
                    Handle::Midpoint(i),
                    a.lerp(view.screen(*b), 0.5),
                    Color32::WHITE,
                ),
            ] {
                let rect = Rect::from_center_size(center, Vec2::splat(10.));
                if matches!(handle, Handle::Midpoint(_)) {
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
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        if let Some((_, Handle::Corner(i))) = closest
            && (ctrl || ui.input(|i| i.key_pressed(egui::Key::Delete)))
        {
            p.circle_stroke(view.screen(outline[i]), 9., Stroke::new(2., Color32::RED));
            if r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Delete)) {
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
        } else if let Some((i, on)) = origin.and_then(|pos| edge_at(outline, view, pos, self.grid))
        {
            if ctrl {
                p.circle_filled(view.screen(on), 5., Color32::LIGHT_GREEN);
                closest = Some((0., Handle::Insert(i)));
                if r.clicked()
                    && let Some(points) = Handle::Insert(i).preview(outline, on)
                {
                    self.execute(Command::SetBoardOutline {
                        vertices: points.into_iter().map(coordinate).collect(),
                    });
                    return;
                }
            } else if closest.is_none() {
                closest = Some((0., Handle::Edge(i)));
            }
        } else if r.clicked() && closest.is_none() {
            self.reset_editor_interaction();
            return;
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
            let mut at = view.native(cursor, self.grid);
            if !ui.input(|i| i.modifiers.shift) {
                for &q in outline {
                    let d = view.screen(q) - cursor;
                    if d.x.abs() < 4. {
                        at.x = q.x;
                        p.vline(
                            view.screen(q).x,
                            p.clip_rect().y_range(),
                            Stroke::new(1., Color32::LIGHT_BLUE),
                        );
                    }
                    if d.y.abs() < 4. {
                        at.y = q.y;
                        p.hline(
                            p.clip_rect().x_range(),
                            view.screen(q).y,
                            Stroke::new(1., Color32::LIGHT_BLUE),
                        );
                    }
                }
            }
            let action = handle.action(&self.pcb_ui.outline, outline);
            let preview = action.preview(outline, at);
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
                    "{} · {:.3} × {:.3} mm",
                    match action {
                        Handle::Insert(_) => "Break Edge",
                        Handle::Miter(_) => "Miter Corner",
                        Handle::Arc(_) => "Arc",
                        Handle::Corner(_) => "Move Corner",
                        _ => "Move Edge",
                    },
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
            self.pcb_ui.outline = Options {
                planning: self.pcb_ui.outline.planning,
                ..Default::default()
            };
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
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        view: &View,
    ) {
        if !self.outline_current() {
            return;
        }
        let opt = &mut self.pcb_ui.outline;
        if r.secondary_clicked() {
            if opt.modify {
                self.reset_editor_interaction();
            } else {
                self.finish_outline();
            }
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Space)) {
            if ui.input(|i| i.modifiers.shift) {
                opt.style = (opt.style + 1) % 3;
            } else {
                opt.reverse ^= true;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Num1)) {
            opt.single ^= true;
        }
        let style = CornerStyle::ALL[opt.style];
        self.status = format!(
            "{} · {} · Space reverses · Shift+Space mode · 1 toggle · arcs unavailable",
            style.label(),
            if opt.single { "Single" } else { "Paired" }
        );
        let mut points = self.path.clone();
        if let Some(pos) = self.navigation.hover(r) {
            let border = opt
                .modify
                .then(|| edge_at(&self.original_outline, view, pos, self.grid))
                .flatten();
            let at = border.map_or_else(|| view.native(pos, self.grid), |(_, p)| p);
            let mut leg = points
                .last()
                .map_or_else(|| vec![at], |&a| corner_path(a, at, style, !opt.reverse));
            if opt.single && border.is_none() {
                leg.truncate(1);
            }
            points.extend(leg);
            if r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if opt.modify {
                    if self.path.is_empty() {
                        let Some((i, _)) = border else {
                            self.status = "Start on the perimeter".into();
                            return;
                        };
                        opt.start = i;
                    } else if let Some((end, _)) = border {
                        if let Some(joined) =
                            rejoin(&self.original_outline, opt.start, end, &points)
                        {
                            self.path = joined;
                            self.finish_outline();
                        } else {
                            self.status = "Cannot rejoin here · Backspace or Esc".into();
                        }
                        return;
                    }
                } else if self.path.len() >= 3 && self.path.first() == Some(&at) {
                    self.finish_outline();
                    return;
                }
                self.path.clone_from(&points);
            }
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
        let Some(cursor) = self.navigation.hover(r) else {
            return;
        };
        let at = view.native(cursor, self.grid);
        let mut transformed = self.original_outline.clone();
        if self.tool == Tool::MoveOutline {
            let opt = &mut self.pcb_ui.outline;
            if ui.input(|i| i.key_pressed(egui::Key::Space)) {
                opt.rotation = (opt.rotation
                    + if ui.input(|i| i.modifiers.shift) {
                        270
                    } else {
                        90
                    })
                    % 360;
            }
            for (axis, key) in [egui::Key::X, egui::Key::Y].into_iter().enumerate() {
                if ui.input(|i| i.key_pressed(key)) {
                    opt.mirror[axis] ^= true;
                }
            }
            for q in &mut transformed {
                *q = eda_engine::geometry::rotate(*q, opt.rotation, false);
                if opt.mirror[0] {
                    q.x = -q.x;
                }
                if opt.mirror[1] {
                    q.y = -q.y;
                }
            }
        }
        let outline = &transformed;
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

// Retain the larger simple region when the replacement splits the perimeter.
pub(super) fn rejoin(
    original: &[Point],
    start: usize,
    end: usize,
    path: &[Point],
) -> Option<Vec<Point>> {
    let n = original.len();
    [false, true]
        .into_iter()
        .filter_map(|reverse| {
            let mut out = path.to_vec();
            let (a, b) = if reverse {
                out.reverse();
                (start, end)
            } else {
                (end, start)
            };
            let count = if a == b {
                let q = original[a];
                let d = |p: Point| p.x.abs_diff(q.x).saturating_add(p.y.abs_diff(q.y));
                if d(out[0]) > d(*out.last()?) { 0 } else { n }
            } else {
                (b + n - a) % n
            };
            out.extend((1..=count).map(|k| original[(a + k) % n]));
            out.dedup();
            if out.first() == out.last() {
                out.pop();
            }
            valid_outline(&out).then_some(out)
        })
        .max_by_key(|v| {
            v.iter()
                .zip(v.iter().cycle().skip(1))
                .map(|(a, b)| i128::from(a.x) * i128::from(b.y) - i128::from(a.y) * i128::from(b.x))
                .sum::<i128>()
                .abs()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arc_mode_edits_the_whole_sampled_corner_at_chord_midpoints() {
        let at = |x: i64, y: i64| Point::new(x * 393701, y * 393701);
        let base = [at(0, 0), at(50, 0), at(50, 30), at(0, 30)];
        let opt = Options {
            arc: true,
            ..Default::default()
        };
        let rounded = Handle::Corner(3)
            .action(&opt, &base)
            .preview(&base, at(2, 28))
            .unwrap();
        let expected = Handle::Arc(3).preview(&base, at(4, 26)).unwrap();
        let i = rounded.len() / 2;
        for h in [Handle::Midpoint(i), Handle::Edge(i), Handle::Corner(i)] {
            assert_eq!(
                h.action(&opt, &rounded)
                    .preview(&rounded, at(4, 26))
                    .unwrap(),
                expected
            )
        }
    }
    #[test]
    fn edits_and_rejoins_straight_border() {
        let board = [(0, 0), (50, 0), (50, 30), (0, 30)].map(|(x, y)| Point::new(x, y));
        let held = Handle::Midpoint(1);
        for (mode, n) in [(false, 4), (true, 5), (false, 4)] {
            assert_eq!(
                held.mode(mode)
                    .preview(&board, Point::new(55, 15))
                    .unwrap()
                    .len(),
                n
            );
        }
        let slid = Handle::Edge(1).preview(&board, Point::new(55, 20)).unwrap();
        assert_eq!(slid[1..3], [Point::new(55, 0), Point::new(55, 30)]);
        assert!(Handle::Edge(1).preview(&board, Point::new(-1, 2)).is_none());
        assert_eq!(
            Handle::Miter(2)
                .preview(&board, Point::new(48, 28))
                .unwrap()
                .len(),
            5
        );
        let path = [(50, 10), (45, 10), (45, 15), (50, 15)].map(|(x, y)| Point::new(x, y));
        let next = rejoin(&board, 1, 1, &path).unwrap();
        assert_eq!(next.len(), 8);
        assert!(board.iter().all(|q| next.contains(q)));
        let mut reversed = path;
        reversed.reverse();
        assert_eq!(next, rejoin(&board, 1, 1, &reversed).unwrap());
    }
}
