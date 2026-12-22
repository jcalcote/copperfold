use super::*;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum ArcMode {
    #[default]
    Center,
    Edge,
    Any,
    Circle,
}

impl ArcMode {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Center => "Arc (Center)",
            Self::Edge => "Arc (Edge · 90°)",
            Self::Any => "Arc (Any Angle)",
            Self::Circle => "Full Circle",
        }
    }
    fn anchors(self) -> usize {
        match self {
            Self::Center => 4,
            Self::Any => 3,
            _ => 2,
        }
    }
    fn project(self, item: &mut Primitive) {
        let q = &mut item.points;
        if q.len() < 2 {
            return;
        }
        let (a, b) = (q[0], q[1]);
        match self {
            Self::Center => (),
            Self::Circle => q.extend([b, b]),
            Self::Any => {
                q.swap(0, 1);
                q.insert(2, a);
            }
            Self::Edge => {
                let sign = if item.clockwise { -1 } else { 1 };
                let c = Point::new(
                    (a.x + b.x - sign * (b.y - a.y)) / 2,
                    (a.y + b.y + sign * (b.x - a.x)) / 2,
                );
                *q = vec![c, a, a, b];
            }
        }
    }
}

impl Editor {
    pub(super) fn style(&self) -> CornerStyle {
        CornerStyle::ROUTING[self.mode]
    }
    fn segments(&self, item: &Primitive, at: Point) -> Result<Vec<Primitive>, String> {
        let a = item.points[0];
        let mut path = corner_path(a, at, self.style(), self.forward);
        let line = |a, b| Primitive {
            points: vec![a, b],
            ..item.clone()
        };
        if path.is_empty() {
            return Err("Choose a different endpoint".into());
        }
        if path.len() == 2 && self.style().curved() {
            let arc = eda_engine::primitive::rounded_bend(item, [a, path[0], at], self.radius)
                .map_err(|e| e.to_string())?;
            let mut out = vec![line(a, arc.points[1]), arc];
            if !self.single {
                out.push(line(out[1].points[3], at))
            }
            return Ok(out);
        }
        if self.single {
            path.truncate(1)
        }
        let mut start = a;
        Ok(path
            .into_iter()
            .map(|b| {
                let part = line(start, b);
                start = b;
                part
            })
            .collect())
    }
}

impl DesktopApp {
    pub(super) fn finish_primitive(&mut self) {
        let Some(o) = self.primitive.draft.clone() else {
            self.reset_editor_interaction();
            return;
        };
        if self.primitive.placing
            && !(o.kind == Kind::Cutout && o.points.len() < 3)
            && !o.points.is_empty()
            && matches!(
                o.kind,
                Kind::Line | Kind::KeepoutTrack | Kind::KeepoutRegion | Kind::Cutout
            )
        {
            if o.polygon() && o.points.len() >= 3 && !self.commit_primitive(None, Some(o)) {
                return;
            }
            self.primitive.draft.as_mut().unwrap().points.clear();
            self.primitive.steps.clear();
            self.primitive.previous = None;
            self.status = "Choose a new start · Esc exits".into();
            return;
        }
        self.reset_editor_interaction();
        self.status = "Select".into();
    }
    pub(super) fn place_path(
        &mut self,
        p: &egui::Painter,
        v: &View,
        at: Point,
        click: bool,
    ) -> bool {
        let editor = &self.primitive;
        let mut item = editor.draft.clone().unwrap();
        if item.arc() {
            let count = item.points.len() + 1;
            item.points.push(at);
            let mut projected = item.clone();
            editor.arc_mode.project(&mut projected);
            preview(p, v, &projected);
            if click {
                if count == editor.arc_mode.anchors() {
                    if self.commit_primitive(None, Some(projected)) {
                        self.primitive.draft.as_mut().unwrap().points.clear()
                    }
                } else if matches!(count, 2 | 3) && item.points[0] == at {
                    self.status = "Choose a point away from the center".into();
                } else {
                    self.status = match (editor.arc_mode, count) {
                        (ArcMode::Any, 1) => "Choose center",
                        (ArcMode::Edge, 1) | (_, 3) | (ArcMode::Any, 2) => {
                            "Choose end · Space reverses"
                        }
                        (_, 2) => "Choose start angle",
                        _ => "Choose radius",
                    }
                    .into();
                    self.primitive.draft = Some(item)
                }
            }
            return true;
        }
        if !matches!(
            item.kind,
            Kind::Line | Kind::KeepoutTrack | Kind::KeepoutRegion | Kind::Cutout
        ) {
            return false;
        }
        let Some(&start) = item.points.last() else {
            if click {
                item.points.push(at);
                self.primitive.draft = Some(item);
                self.status = "Choose endpoint · Shift+Space cycles corners".into()
            }
            return true;
        };
        if item.polygon() {
            let close = item.points[0] == at;
            let mut path = corner_path(start, at, editor.style(), editor.forward);
            if editor.single && !close {
                if item.kind == Kind::Cutout && path.len() == 2 {
                    p.extend(egui::Shape::dashed_line(
                        &[v.screen(path[0]), v.screen(at)],
                        Stroke::new(1., Color32::YELLOW),
                        6.,
                        4.,
                    ));
                }
                path.truncate(1)
            }
            item.points.extend(path);
            if close && item.points.len() > 1 {
                item.points.pop();
            }
            preview(p, v, &item);
            if click {
                if close {
                    if self.commit_primitive(None, Some(item)) {
                        self.primitive.draft.as_mut().unwrap().points.clear();
                    }
                } else {
                    self.primitive.draft = Some(item)
                }
            }
            return true;
        }
        let parts = match editor.segments(&item, at) {
            Ok(v) => v,
            Err(error) => {
                if click {
                    self.status = error
                }
                return true;
            }
        };
        for part in &parts {
            preview(p, v, part)
        }
        let end = *parts.last().unwrap().points.last().unwrap();
        if end != at {
            let stroke = Stroke::new(1., Color32::YELLOW);
            let a = v.screen(end);
            let b = v.screen(at);
            let n = (b - a).normalized().rot90()
                * (item.width as f32 * v.camera.scale / NATIVE_PER_MM / 2.).max(1.);
            for d in [n, -n] {
                p.line_segment([a + d, b + d], stroke);
            }
        }
        if click {
            let prev = editor.previous;
            if self.execute_result(Command::DrawStroke {
                items: parts,
                previous: prev,
            }) {
                let editor = &mut self.primitive;
                editor.steps.push((start, prev, self.revision));
                editor.previous = self
                    .state
                    .as_ref()
                    .and_then(|s| s.pcb.board.primitives.last())
                    .map(|o| o.id);
                editor.draft.as_mut().unwrap().points = vec![end];
                self.status = "Continue · Backspace removes last step · Esc ends chain".into()
            }
        }
        true
    }
    pub(super) fn back_step(&mut self) {
        if let Some(&(at, prev, revision)) = self.primitive.steps.last() {
            if revision != self.revision {
                self.status = "Board changed · restart the line".into();
                return;
            }
            if let Some(a) = &self.history_actions[0]
                && self.execute_result(Command::Undo {
                    transaction_id: a.transaction_id,
                })
            {
                self.primitive.steps.pop();
                if let Some(step) = self.primitive.steps.last_mut() {
                    step.2 = self.revision;
                }
                self.primitive.previous = prev;
                self.primitive.draft.as_mut().unwrap().points = vec![at];
            }
        } else {
            let o = self.primitive.draft.as_mut().unwrap();
            o.points.pop();
            if o.kind == Kind::Dimension && o.points.len() < 2 {
                o.references[o.points.len()] = None
            }
            self.primitive.first = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arc_modes_and_direction() {
        let a = Point::new(100, 0);
        let b = Point::new(0, 100);
        for clockwise in [false, true] {
            for (mode, points, sweep) in [
                (ArcMode::Circle, vec![a, b], 360.),
                (ArcMode::Edge, vec![a, b], 90.),
                (
                    ArcMode::Any,
                    vec![a, Point::default(), b],
                    if clockwise { 270. } else { 90. },
                ),
            ] {
                let mut arc = Primitive {
                    points,
                    clockwise,
                    width: 10,
                    kind: Kind::Arc,
                    ..Default::default()
                };
                mode.project(&mut arc);
                assert!(arc.valid());
                assert!((arc.arc_geometry().unwrap().3.to_degrees().abs() - sweep).abs() < 1e-6);
            }
        }
    }
}
