//! Keep incomplete picks out of the drawing, undo history and output jobs.
use super::*;
use egui::{Pos2, Stroke};

#[derive(Default)]
pub(super) struct Picks {
    view: Option<eda_model::Id>,
    keys: Vec<String>,
    fraction: Option<f64>,
    label: Option<[f64; 2]>,
    message: String,
}

pub(super) fn closest(pos: Pos2, [a, b]: [Pos2; 2]) -> Pos2 {
    let d = b - a;
    a + d * ((pos - a).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.)
}

pub(super) fn nearest<'a, 'v>(
    features: &'a [Feature],
    views: &'v [Object],
    picks: &Picks,
    k: Kind,
    pos: Pos2,
    screen: impl Fn([f64; 2]) -> Pos2,
    painter: &egui::Painter,
) -> Result<Option<(&'v Object, &'a Feature)>, ()> {
    let mut hits = Vec::new();
    for v in views
        .iter()
        .rev()
        .filter(|v| v.kind.planar() && picks.view.is_none_or(|id| id == v.id))
    {
        for f in features.iter().filter(|f| f.reference_choice(k)) {
            let Some(at) = f.target(v, k) else {
                continue;
            };
            let mut best = None;
            let mut distance = 11.;
            let center = screen(at);
            if matches!(k, Kind::Diameter | Kind::Radius | Kind::Center)
                && let Some(radius) = f.rim(v)
            {
                let r = screen([at[0] + radius, at[1]]).distance(center);
                let diff = (pos.distance(center) - r).abs();
                if diff < distance {
                    distance = diff;
                    best = Some((v, f, None, center));
                }
            }
            let mut point_distance = pos.distance(center);
            if k.measurement() && f.key.starts_with("vertex:") && point_distance <= 4. {
                point_distance -= 4.1;
            }
            if k != Kind::Center
                && !f.copper_rim()
                && f.edge(v).is_none()
                && point_distance < distance
            {
                distance = point_distance;
                best = Some((v, f, None, center));
            }
            let mut inside = false;
            let mut first = None;
            let mut last = None;
            for edge in f.edge(v).into_iter().chain(f.projection_edges(v)) {
                let [a, b] = edge.map(&screen);
                if k == Kind::Balloon {
                    if last != Some(a) {
                        first = Some(a);
                        inside = false;
                    }
                    if (a.y > pos.y) != (b.y > pos.y)
                        && pos.x < (b.x - a.x) * (pos.y - a.y) / (b.y - a.y) + a.x
                    {
                        inside = !inside;
                    }
                    last = Some(b);
                    if inside && first == last && distance > 1. {
                        best = Some((v, f, None, center));
                        distance = 1.;
                    }
                }
                let pt = closest(pos, [a, b]);
                if pos.distance(pt) < distance {
                    distance = pos.distance(pt);
                    best = Some((v, f, Some([a, b]), pt));
                }
            }
            if let Some(hit) = best {
                hits.push((distance, hit));
            }
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(&(distance, (v, f, edge, pt))) = hits.first() else {
        return Ok(None);
    };
    if hits.get(1).is_some_and(|(d, _)| *d - distance < 0.01) {
        painter.text(
            pos + egui::vec2(6., -10.),
            egui::Align2::LEFT_BOTTOM,
            "Ambiguous · Zoom or use Properties",
            egui::FontId::proportional(13.),
            Color32::DARK_RED,
        );
        return Err(());
    }

    let stroke = Stroke::new(2., Color32::from_rgb(232, 110, 10));
    if matches!(k, Kind::Diameter | Kind::Radius | Kind::Center)
        && let Some(radius) = f.rim(v)
    {
        painter.circle_stroke(pt, screen([radius, 0.]).distance(screen([0., 0.])), stroke);
    }
    if k == Kind::Center {
        for delta in [egui::vec2(6., 0.), egui::vec2(0., 6.)] {
            painter.line_segment([pt - delta, pt + delta], stroke);
        }
    }
    if k == Kind::Balloon {
        for line in f.projection_edges(v) {
            painter.line_segment(line.map(&screen), stroke);
        }
    }
    if let Some(e) = edge {
        painter.line_segment(e, stroke);
    }
    let pt = if k == Kind::FeatureControl && f.edge(v).is_none() {
        f.target(v, k).map(&screen).unwrap_or(pt)
    } else {
        pt
    };
    if edge.is_none() && !matches!(k, Kind::Radius | Kind::Diameter) {
        painter.circle_stroke(pt, 5., stroke);
    }
    if !k.measurement() || f.edge(v).is_none() {
        painter.text(
            pt + egui::vec2(8., -8.),
            egui::Align2::LEFT_BOTTOM,
            format!("{} · {}", f.name, &f.key[..f.key.len().min(12)]),
            egui::FontId::proportional(14.),
            Color32::DARK_RED,
        );
    }
    Ok(Some((v, f)))
}

pub(super) fn paint_grid(ui: &Ui, paper: egui::Rect, z: f32, grid: pubdoc::DrawingGrid) {
    if !grid.visible {
        return;
    }
    let painter = ui.painter_at(paper);
    let clip = painter.clip_rect();
    let mut step = grid.spacing() as f32 * z;
    if !clip.is_positive() || !step.is_finite() || step <= 0. {
        return;
    }
    while step < 5. {
        step *= 10.;
    }
    for axis in 0..2 {
        let start = ((clip.min[axis] - paper.min[axis]) / step).ceil() as i32;
        let end = ((clip.max[axis] - paper.min[axis]) / step).floor() as i32;
        for i in start..=end {
            let mut line = [clip.min, clip.max];
            for p in &mut line {
                p[axis] = paper.min[axis] + i as f32 * step;
            }
            if i % 10 == 0 {
                painter.line_segment(line, Stroke::new(0.7, Color32::from_black_alpha(26)));
            } else {
                painter.extend(egui::Shape::dotted_line(
                    &line,
                    Color32::from_black_alpha(26),
                    5.,
                    0.7,
                ));
            }
        }
    }
}

pub(super) fn paint_measurement(
    painter: &egui::Painter,
    origin: Pos2,
    z: f32,
    o: &Object,
    m: &pubdoc::Annotation,
) {
    let screen = |[x, y]: [f64; 2]| origin + egui::vec2(x as f32, y as f32) * z;
    let color = Color32::from_rgb(28, 85, 113);
    let stroke = Stroke::new((o.dimension.width as f32 * z).max(1.), color);
    for line in &m.lines {
        painter.line_segment(line.map(screen), stroke);
    }
    let height = (o.dimension.height as f32 * z).clamp(11., 512.);
    let galley = painter.layout_no_wrap(m.value.clone(), egui::FontId::proportional(height), color);
    let anchor = if m.clearance < 0. {
        if m.right_align {
            egui::Align2::RIGHT_TOP
        } else {
            egui::Align2::LEFT_TOP
        }
    } else if m.linear.is_some() {
        egui::Align2::CENTER_BOTTOM
    } else if m.right_align {
        egui::Align2::RIGHT_BOTTOM
    } else {
        egui::Align2::LEFT_BOTTOM
    };
    let angle = m.rotation as f32;
    let gap = if m.clearance < 0. {
        (m.clearance + o.dimension.height) as f32 * z
    } else {
        m.clearance as f32 * z
    };
    let base =
        screen(o.at) + egui::vec2(angle.sin(), -angle.cos()) * gap.abs().max(2.).copysign(gap);
    let rect = anchor.anchor_size(base, galley.size());
    painter.add(
        egui::epaint::TextShape::new(rect.min, galley, color).with_angle_and_anchor(angle, anchor),
    );
}

// Show the pending span outside the picked faces while the pointer is
// still on the second target. The next pointer move positions the label.
fn hover_span(
    a: [f64; 2],
    b: [f64; 2],
    edges: [Option<[[f64; 2]; 2]>; 2],
    kind: Kind,
    at: [f64; 2],
) -> [f64; 2] {
    let mut middle = [0, 1].map(|i| (a[i] + b[i]) / 2.);
    let mut along = match kind {
        Kind::Horizontal => [0., 1.],
        Kind::Vertical => [1., 0.],
        _ => {
            if let [Some([a, b]), Some(_)] = edges {
                [b[0] - a[0], b[1] - a[1]]
            } else {
                [a[1] - b[1], b[0] - a[0]]
            }
        }
    };
    let length = along[0].hypot(along[1]).max(1e-9);
    along = along.map(|u| u / length);
    let dot = |p: [f64; 2]| (p[0] - middle[0]) * along[0] + (p[1] - middle[1]) * along[1];
    let sign = if dot(at) < 0. { -1. } else { 1. };
    let offset = [a, b]
        .into_iter()
        .chain(edges.into_iter().flatten().flatten())
        .map(|p| sign * dot(p))
        .fold(0., f64::max)
        + 9.;
    for i in 0..2 {
        middle[i] += along[i] * offset * sign;
    }
    middle
}

impl Editor {
    pub(super) fn adjust_reference(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        z: f32,
        annotations: &std::collections::HashMap<Id, pubdoc::Annotation>,
    ) -> bool {
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let idle = !self.gesture();
        let variant = self.book.documents[self.doc].variant;
        let sh = &mut self.book.documents[self.doc].sheets[self.index];
        if idle
            && self.group.ids.len() <= 1
            && let Some(o) = self.selected.and_then(|i| sh.items.get(i))
            && let Some(a) = annotations.get(&o.id)
        {
            let handles: Vec<_> = a
                .handles
                .iter()
                .enumerate()
                .filter_map(|(i, p)| Some((i, screen((*p)?))))
                .collect();
            for &(n, pt) in &handles {
                let chosen = self.branch == Some((o.id, n));
                let ink = if chosen {
                    Color32::from_rgb(224, 101, 12)
                } else {
                    Color32::from_rgb(16, 133, 210)
                };
                let painter = ui.painter_at(r.rect);
                painter.rect_filled(
                    Rect::from_center_size(pt, Vec2::splat(if chosen { 10. } else { 7. })),
                    1.,
                    ink,
                );
            }
            if r.drag_started_by(egui::PointerButton::Primary)
                && let Some(pos) = ui.input(|i| i.pointer.press_origin())
                && (o.kind == Kind::Center
                    || !Rect::from_two_pos(screen(a.bounds[0]), screen(a.bounds[1])).contains(pos))
            {
                let mut hits: Vec<_> = handles
                    .iter()
                    .filter_map(|&(n, pt)| {
                        let distance = pt.distance(pos);
                        (distance <= 6.).then_some((n, distance))
                    })
                    .collect();
                hits.sort_by(|a, b| a.1.total_cmp(&b.1));
                if let Some(&(n, distance)) = hits.first() {
                    if hits.get(1).is_some_and(|(_, d)| *d - distance < 0.01) {
                        self.error =
                            "Overlapping handles. Choose Pick feature in Properties.".into();
                        return true;
                    }
                    self.pick = Some((o.id, n));
                    self.dragging_reference = true;
                }
            }
        }
        if let Some((id, n)) = self.pick {
            let held = self.dragging_reference;
            if let Some(i) = self.selected.filter(|i| {
                sh.items.get(*i).is_some_and(|o| {
                    o.id == id
                        && (o.anchors.len() > n || o.kind == Kind::Balloon && o.anchors.len() == n)
                })
            }) && let Some(view) = sh.items.iter().find(|v| Some(v.id) == sh.items[i].view)
            {
                // Response button helpers read the egui context too. Never
                // query them from inside Ui::input, including on release.
                let done = if held {
                    r.drag_stopped_by(egui::PointerButton::Primary)
                } else {
                    r.clicked()
                };
                let cancel = r.secondary_clicked()
                    || held
                        && ui.input(|i| {
                            !i.focused
                                || i.pointer.secondary_down()
                                || !i.pointer.primary_down() && !done
                        });
                let features = self.features.as_deref().unwrap_or_default();
                let mut next = sh.items[i].clone();
                let pos = if held {
                    r.interact_pointer_pos()
                        .filter(|p| r.rect.contains(*p) && ui.clip_rect().contains(*p))
                } else {
                    r.hover_pos()
                };
                let mut valid = false;
                if !cancel
                    && let Some(pos) = pos
                    && let Ok(Some((_, f))) = nearest(
                        features,
                        std::slice::from_ref(view),
                        &Default::default(),
                        next.kind,
                        pos,
                        screen,
                        ui.painter(),
                    )
                {
                    next.references.remove(&f.key);
                    if n == next.anchors.len() {
                        next.anchors.push(f.key.clone());
                    } else {
                        next.anchors[n].clone_from(&f.key);
                    }
                    if matches!(
                        next.kind,
                        Kind::FeatureControl | Kind::Datum | Kind::SurfaceFinish
                    ) {
                        let q = (pos - r.rect.min) / z;
                        next.control.edge_fraction = f.fraction(view, [q.x as f64, q.y as f64]);
                    }
                    match next.validate_pick(&self.source, variant, sh, features, n) {
                        Err(error) => {
                            if done {
                                self.error = error.to_string();
                            }
                        }
                        Ok(()) => {
                            valid = true;
                            if next.kind == Kind::Center
                                && let Some(center) = f.target(view, Kind::Center)
                            {
                                next.at = center;
                                let [red, g, b] = next.center_style.color;
                                let stroke = Stroke::new(
                                    (next.dimension.width as f32 * z).max(1.),
                                    Color32::from_rgb(red, g, b),
                                );
                                for line in next.center_style.strokes(center) {
                                    ui.painter_at(r.rect).line_segment(line.map(screen), stroke);
                                }
                            } else if next.kind == Kind::Balloon {
                                if let Ok(tag) = next.callout(&self.source, variant, view, features)
                                {
                                    callout::paint(ui.painter(), &tag, screen(next.at), z, screen);
                                }
                            } else if next.kind.measurement()
                                && let Ok(m) = pubdoc::measure(sh, &next, features)
                            {
                                paint_measurement(&ui.painter_at(r.rect), r.rect.min, z, &next, &m);
                            }
                        }
                    }
                }
                if held
                    && !valid
                    && next.kind.measurement()
                    && let Some(a) = annotations.get(&id)
                    && !a.unresolved
                {
                    paint_measurement(&ui.painter_at(r.rect), r.rect.min, z, &sh.items[i], a);
                }
                if !cancel && let Some(pos) = pos {
                    let color = if valid {
                        Color32::from_rgb(0, 120, 76)
                    } else {
                        Color32::DARK_RED
                    };
                    let painter = ui.painter_at(r.rect);
                    painter.line_segment([screen(next.at), pos], (1., color));
                    painter.circle_stroke(pos, 6., (1.8, color));
                    if held {
                        painter.text(
                            pos + egui::vec2(7., 12.),
                            egui::Align2::LEFT_TOP,
                            if valid {
                                "Release to attach"
                            } else {
                                "Invalid target"
                            },
                            egui::FontId::proportional(13.),
                            color,
                        );
                    }
                }
                if done && valid {
                    self.error.clear();
                    if next.kind == Kind::Balloon {
                        self.branch = Some((next.id, n));
                    }
                    sh.items[i] = next;
                }
                if !(cancel || done && (valid || held)) {
                    return true;
                }
            }
            self.pick = None;
            self.dragging_reference = false;
            return true;
        }

        false
    }

    pub(super) fn prompt(&self) -> String {
        let Some(k) = self.placing else {
            return String::new();
        };
        if matches!(k, Kind::Section | Kind::Detail) {
            return self.derived.prompt(k);
        }
        if k.graphical() {
            return self.sketch.prompt(k);
        }
        let p = &self.pending;
        let step = if !p.message.is_empty() {
            p.message.clone()
        } else if p.label.is_some() {
            "Pick another component of the same BOM item or right-click to finish callout".into()
        } else if p.keys.len() == 1
            && p.keys[0].starts_with("edge:")
            && matches!(k, Kind::Horizontal | Kind::Aligned)
        {
            "Click to measure this edge or pick a second feature".into()
        } else if k == Kind::Angular
            && p.keys.len() == 2
            && p.keys.iter().all(|k| k.starts_with("edge:"))
        {
            "Position angle text".into()
        } else if p.keys.len() < k.targets() {
            format!(
                "Pick visible feature {} of {}",
                p.keys.len() + 1,
                k.targets()
            )
        } else if k.targets() > 0 {
            "Position text".into()
        } else {
            "Click or Enter to place".into()
        };
        let tool = match k {
            Kind::Horizontal => "Linear Dimension".into(),
            Kind::Balloon => "Callout".into(),
            _ => format!("{k:?}"),
        };
        format!("{tool} · {step} · Esc to cancel")
    }
    fn finish_annotation(&mut self, k: Kind, at: [f64; 2]) {
        let p = std::mem::take(&mut self.pending);
        let items = &mut self.book.documents[self.doc].sheets[self.index].items;
        let mut o = Object::new(k, at);
        if k == Kind::Datum {
            o.text = ('A'..='Z')
                .find(|c| {
                    !items
                        .iter()
                        .any(|i| i.kind == Kind::Datum && i.text == c.to_string())
                })
                .map(|c| c.to_string())
                .unwrap_or_default();
        }

        o.control.edge_fraction = p.fraction;
        o.anchors = p.keys;
        o.view = p.view;
        self.selected = Some(items.len());
        items.push(o);
    }
    pub(super) fn annotation(&mut self, ui: &mut Ui, r: &egui::Response, z: f32, k: Kind) {
        if r.secondary_clicked() {
            if let Some(at) = self.pending.label {
                self.finish_annotation(k, at);
            } else {
                self.clear_selection();
            }
            return;
        }
        let Some(pos) = r.hover_pos() else {
            return;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let point = (pos - r.rect.min) / z;
        let at = [point.x as f64, point.y as f64];
        let clicked =
            r.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let p = &mut self.pending;
        let d = &self.book.documents[self.doc];
        let items = &d.sheets[self.index].items;
        let features = self.features.as_deref().unwrap_or_default();
        let find = |key: &String| features.iter().find(|f| &f.key == key);
        let two_edges = k == Kind::Angular
            && p.keys.len() == 2
            && p.keys.iter().all(|key| key.starts_with("edge:"));
        let positioning = (two_edges || p.keys.len() == k.targets()) && p.label.is_none();
        let hit = if positioning {
            None
        } else {
            let Ok(hit) = nearest(features, items, p, k, pos, screen, ui.painter()) else {
                if clicked {
                    p.message = "Ambiguous targets. Zoom or use Properties.".into();
                }
                return;
            };
            hit
        };
        if k.measurement()
            && let Some(view) = items.iter().find(|v| Some(v.id) == p.view)
        {
            let mut o = Object::new(k, motion::effective(ui, d.grid).position(at));
            o.view = p.view;
            o.dimension = if k == Kind::Angular {
                d.angle_defaults.clone()
            } else {
                d.dimension_defaults.clone()
            };
            o.anchors = p.keys.clone();
            let linear = matches!(k, Kind::Horizontal | Kind::Vertical | Kind::Aligned);
            let mut complete = positioning;
            if linear
                && p.keys.len() == 1
                && let Some(first) = find(&p.keys[0])
            {
                if let Some((_, f)) = hit {
                    o.anchors.push(f.key.clone());
                } else if matches!(k, Kind::Horizontal | Kind::Aligned)
                    && let Some([a, b]) = first.edge(view)
                    && let Some(keys) = first.ends(features)
                {
                    // The view lock must not turn a target on another
                    // view into empty paper for single-edge completion.
                    if !matches!(
                        nearest(
                            features,
                            items,
                            &Picks::default(),
                            k,
                            pos,
                            screen,
                            ui.painter(),
                        ),
                        Ok(None)
                    ) {
                        if clicked {
                            p.message = "Choose geometry in the same view or empty paper".into();
                        }
                        return;
                    }
                    complete = true;
                    o.anchors = keys.into();
                    if (a[0] - b[0]).abs() > 1e-6 && (a[1] - b[1]).abs() > 1e-6 {
                        o.kind = Kind::Aligned;
                    }
                }
            }
            if linear
                && let [a, b] = o.anchors.as_slice()
                && let (Some(f), Some(g)) = (find(a), find(b))
            {
                if o.kind == Kind::Horizontal {
                    o.kind = pubdoc::linear_kind(view, f, g);
                }
                if !complete && let (Some(a), Some(b)) = (f.target(view, k), g.target(view, k)) {
                    o.at = hover_span(a, b, [f.edge(view), g.edge(view)], o.kind, at);
                }
            }
            if complete || linear && o.anchors.len() == 2 {
                match pubdoc::measure(&d.sheets[self.index], &o, features) {
                    Ok(m) => {
                        paint_measurement(&ui.painter_at(r.rect), r.rect.min, z, &o, &m);
                        p.message.clear();
                        if complete && clicked {
                            self.selected = Some(items.len());
                            self.book.documents[self.doc].sheets[self.index]
                                .items
                                .push(o);
                            self.pending = Default::default();
                            return;
                        }
                        if complete {
                            return;
                        }
                    }
                    Err(e) => {
                        if clicked {
                            p.message = e.to_string();
                        }
                        return;
                    }
                }
            }
        }
        let at = if positioning {
            motion::effective(ui, d.grid).position(at)
        } else {
            at
        };
        if let Some(view) = items.iter().find(|v| Some(v.id) == p.view) {
            let points: Vec<_> = p
                .keys
                .iter()
                .filter_map(|key| {
                    find(key)?
                        .attachment(view, p.fraction)
                        .or_else(|| find(key)?.target(view, k))
                })
                .collect();
            let stroke = Stroke::new(1., Color32::DARK_BLUE);
            if k == Kind::Balloon {
                let mut o = Object::new(k, p.label.unwrap_or(at));
                o.anchors = p.keys.clone();
                if let Some((_, f)) = hit {
                    o.anchors.push(f.key.clone());
                }
                match o.callout(&self.source, d.variant, view, features) {
                    Ok(tag) => callout::paint(ui.painter(), &tag, screen(o.at), z, screen),
                    Err(err) => {
                        if hit.is_some() {
                            o.anchors.pop();
                            if let Ok(tag) = o.callout(&self.source, d.variant, view, features) {
                                callout::paint(ui.painter(), &tag, screen(o.at), z, screen);
                            }
                        }
                        if clicked {
                            p.message = err.to_string();
                        }
                        return;
                    }
                }
            } else if !k.measurement() {
                for q in points {
                    ui.painter()
                        .line_segment([screen(q), screen(p.label.unwrap_or(at))], stroke);
                }
            }
            if positioning && k != Kind::Balloon {
                ui.painter().circle_stroke(screen(at), 4., stroke);
            }
        }
        if positioning {
            if clicked {
                if k == Kind::Balloon {
                    p.label = Some(at);
                } else {
                    self.finish_annotation(k, at);
                }
            }
            return;
        }

        if !clicked {
            return;
        }
        let Some((v, f)) = hit else {
            p.message = "Choose highlighted geometry in the same view".into();
            return;
        };
        if k == Kind::Angular
            && let Some(a) = p.keys.first().and_then(find).and_then(|f| f.edge(v))
            && let Some(b) = f.edge(v)
            && pubdoc::angle_sector(a, b, at).is_none()
        {
            p.message = "Select a nonparallel second edge".into();
            return;
        }
        if p.keys.contains(&f.key) {
            p.message = "Choose a different feature".into();
            return;
        }
        if k == Kind::Balloon && p.keys.is_empty() {
            let mut o = Object::new(k, [at[0] + 20., at[1] + 10.]);
            o.anchors.push(f.key.clone());
            if let Err(err) = o.callout(&self.source, d.variant, v, features) {
                p.message = err.to_string();
                return;
            }
        }
        p.message.clear();
        if matches!(k, Kind::Datum | Kind::SurfaceFinish | Kind::FeatureControl) {
            p.fraction = f.fraction(v, at);
        }
        p.view = Some(v.id);
        p.keys.push(f.key.clone());
        if k == Kind::Center {
            self.finish_annotation(k, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_hits_stop_at_the_end_marks() {
        let line = [egui::pos2(25., 40.), egui::pos2(25., 95.)];
        assert_eq!(closest(egui::pos2(26., 60.), line), egui::pos2(25., 60.));
        assert_eq!(closest(egui::pos2(25., 39.), line), line[0]);
        assert_eq!(closest(egui::pos2(25., 110.), line), line[1]);
        assert_eq!(closest(line[0], [line[1]; 2]), line[1]);
    }
    #[test]
    fn tutorial_picks_edges_on_second_view_and_locks_to_that_view() {
        let s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        let features = pubdoc::features(&s);
        let views = [
            Object::new(Kind::Fabrication, [10., 20.]),
            Object::new(Kind::Assembly, [155., 20.]),
        ];
        let screen = |[x, y]: [f64; 2]| egui::pos2(x as f32 * 3., y as f32 * 3.);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.ctx().debug_painter();
            let mut picks = Picks::default();
            for v in [&views[1], &views[0]] {
                let edge = features.iter().find_map(|f| f.edge(v)).unwrap();
                let point = screen(edge[0]).lerp(screen(edge[1]), 0.28);
                let hit = nearest(
                    &features,
                    &views,
                    &picks,
                    Kind::Horizontal,
                    point,
                    screen,
                    &painter,
                )
                .unwrap();
                if picks.view.is_none() {
                    let (view, f) = hit.unwrap();
                    assert_eq!(view.id, views[1].id);
                    assert_eq!(f.edge(v), Some(edge));
                    picks.view = Some(view.id);
                } else {
                    assert!(hit.is_none());
                }
            }
        });
        output.textures_delta.clear();
    }
    #[test]
    fn revision_coincident_targets_and_parents_refuse_both_orders() {
        let mut s = eda_engine::fixture::power_io();
        let origin = s.pcb.board.outline[0];
        let hole = eda_model::pcb::MountingHole {
            id: Id::new_v4(),
            position: eda_model::Point::new(origin.x + 1000000, origin.y + 1000000),
            diameter: 1000000,
            mask_open: [false; 2],
        };
        let mut another = hole.clone();
        another.id = Id::new_v4();
        s.pcb.board.mounting_holes = vec![hole.clone(), another];
        let mut features = pubdoc::features(&s);
        let mut views = [
            Object::new(Kind::Drill, [10., 20.]),
            Object::new(Kind::Drill, [10., 20.]),
        ];
        let screen = |[x, y]: [f64; 2]| egui::pos2(x as f32 * 6., y as f32 * 6.);
        let f = features
            .iter()
            .find(|f| f.key == hole.id.to_string())
            .unwrap()
            .clone();
        let p = screen(f.target(&views[0], Kind::Diameter).unwrap());
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let hits = |fs: &[Feature], vs: &[Object]| {
                nearest(
                    fs,
                    vs,
                    &Picks::default(),
                    Kind::Diameter,
                    p,
                    screen,
                    ui.painter(),
                )
                .map(|v| v.map(|(_, f)| f.key.clone()))
            };
            for _ in 0..2 {
                assert!(hits(&features, &views[..1]).is_err());
                assert!(hits(std::slice::from_ref(&f), &views).is_err());
                assert_eq!(
                    hits(std::slice::from_ref(&f), &views[..1]).unwrap(),
                    Some(f.key.clone())
                );
                features.reverse();
                views.reverse();
            }
        });
        output.textures_delta.clear();
    }
}
