use super::*;
use eda_engine::geometry::{P, Shape, separation};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub(super) enum Key {
    Text(usize),
    Figure(usize),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) enum Item {
    Text(SymbolText),
    Figure(SheetGraphic),
}
impl Key {
    pub(super) fn read(self, s: &Sheet) -> Item {
        match self {
            Self::Text(i) => Item::Text(s.notes[i].clone()),
            Self::Figure(i) => Item::Figure(s.graphics[i].clone()),
        }
    }
}
fn reverse(a: &mut TextAnchor) {
    *a = match *a {
        TextAnchor::Center => return,
        TextAnchor::Start => TextAnchor::End,
        TextAnchor::End => TextAnchor::Start,
    };
}
pub(super) fn kind_name(kind: DrawingKind) -> &'static str {
    match kind {
        Image => "Image",
        Line => "Line",
        Rectangle => "Rectangle",
        RoundRectangle => "Round Rectangle",
        Polygon => "Polygon",
        Ellipse => "Ellipse",
        Circle => "Full Circle",
        Arc => "Arc",
        Bezier => "Bezier",
    }
}
impl Item {
    pub(in super::super) fn name(&self) -> &'static str {
        match self {
            Self::Text(t) if t.table().is_some() => "Table",
            Self::Text(t) if t.frame().is_some() => "Text Frame",
            Self::Text(_) => "Text String",
            Self::Figure(g) => kind_name(g.kind),
        }
    }
    pub(super) fn locked(&self) -> bool {
        match self {
            Self::Text(t) => t.locked(),
            Self::Figure(g) => g.style.locked,
        }
    }
    pub(in super::super) fn valid(&self) -> bool {
        match self {
            Self::Text(t) => t.valid_note(),
            Self::Figure(g) => g.valid(),
        }
    }
    pub(in super::super) fn anchor(&self) -> Point {
        match self {
            Self::Text(t) => t.position,
            Self::Figure(g) => sheet_art::bounds(g)[0],
        }
    }
    pub(super) fn put(&self, s: &mut Sheet, key: Option<Key>) -> Key {
        match (key, self) {
            (Some(Key::Text(i)), Self::Text(t)) => {
                s.notes[i] = t.clone();
                Key::Text(i)
            }
            (Some(Key::Figure(i)), Self::Figure(g)) => {
                s.graphics[i] = g.clone();
                Key::Figure(i)
            }
            (None, Self::Text(t)) => {
                s.notes.push(t.clone());
                Key::Text(s.notes.len() - 1)
            }
            (None, Self::Figure(g)) => {
                let mut g = g.clone();
                if let Some(i) = &mut g.image {
                    i.id = Id::new_v4();
                }
                s.graphics.push(g);
                Key::Figure(s.graphics.len() - 1)
            }
            _ => unreachable!("drawing type is immutable"),
        }
    }
    pub(in super::super) fn transform(
        &mut self,
        from: Point,
        to: Point,
        turn: u16,
        flip: [bool; 2],
    ) -> Option<()> {
        let map = |p: &mut Point| -> Option<()> {
            let mut x = p.x.checked_sub(from.x)?;
            let mut y = p.y.checked_sub(from.y)?;
            for _ in 0..turn / 90 {
                (x, y) = (y.checked_neg()?, x)
            }
            if flip[0] {
                y = y.checked_neg()?;
            }
            if flip[1] {
                x = x.checked_neg()?;
            }
            *p = Point::new(to.x.checked_add(x)?, to.y.checked_add(y)?);
            Some(())
        };
        match self {
            Self::Text(t) => {
                if let Some(f) = t.sheet.as_mut().and_then(|d| d.frame.as_mut()) {
                    let size = f.size();
                    let mut end = Point::new(
                        t.position.x.checked_add(size.x)?,
                        t.position.y.checked_add(size.y)?,
                    );
                    map(&mut end)?;
                    map(&mut t.position)?;
                    t.position.x = t.position.x.min(end.x);
                    t.position.y = t.position.y.min(end.y);
                    f.turn = (f.turn + turn) % 360;
                    for (axis, enabled) in flip.into_iter().enumerate() {
                        if enabled {
                            f.turn = ((if axis == 0 { 540 } else { 360 }) - f.turn) % 360;
                            f.reflected = !f.reflected;
                        }
                    }
                    return Some(());
                }
                map(&mut t.position)?;
                t.rotation = (t.rotation + turn) % 360;
                if flip[usize::from(t.rotation.is_multiple_of(180))] {
                    reverse(&mut t.horizontal);
                }
                if flip[usize::from(!t.rotation.is_multiple_of(180))] {
                    reverse(&mut t.vertical);
                }
            }
            Self::Figure(g) => {
                map(&mut g.start)?;
                map(&mut g.end)?;
                if let Some(i) = &mut g.image {
                    i.turn = (i.turn + turn) % 360;
                    for (axis, enabled) in flip.into_iter().enumerate() {
                        if enabled {
                            i.turn = ((if axis == 0 { 540 } else { 360 }) - i.turn) % 360;
                            i.reflected = !i.reflected;
                        }
                    }
                    picture::normalize(g);
                }
                for p in &mut g.controls {
                    map(p)?;
                }
                if !turn.is_multiple_of(180) ^ flip[0] ^ flip[1]
                    && let Some(fill) = &mut g.style.fill
                {
                    fill.style = match fill.style {
                        FillStyle::Hatch => FillStyle::ReverseHatch,
                        FillStyle::ReverseHatch => FillStyle::Hatch,
                        x => x,
                    }
                }
            }
        }
        Some(())
    }
}
pub(super) fn keys(s: &Sheet, f: SchematicFilter) -> impl Iterator<Item = Key> {
    (0..s.notes.len())
        .rev()
        .filter(move |_| f.notes)
        .map(Key::Text)
        .chain(
            (0..s.graphics.len())
                .rev()
                .filter(move |_| f.graphics)
                .map(Key::Figure),
        )
}
pub(super) fn frame_rect(t: &SymbolText) -> Option<SheetGraphic> {
    let f = t.frame()?;
    let size = f.size();
    let mut g = f.outline.clone();
    g.start = t.position;
    g.end = Point::new(
        t.position.x.saturating_add(size.x),
        t.position.y.saturating_add(size.y),
    );
    Some(g)
}
pub(super) fn set_frame(t: &mut SymbolText, a: Point, b: Point) {
    t.position = Point::new(a.x.min(b.x), a.y.min(b.y));
    let f = t.sheet.as_mut().unwrap().frame.as_mut().unwrap();
    let size = Point::new(a.x.abs_diff(b.x) as i64, a.y.abs_diff(b.y) as i64);
    f.outline.end = if f.turn.is_multiple_of(180) {
        size
    } else {
        Point::new(size.y, size.x)
    };
}
pub(in crate::desktop::ui) fn text_rect(
    p: &egui::Painter,
    v: &View,
    s: &Sheet,
    t: &SymbolText,
) -> Rect {
    render::note(
        &p.with_clip_rect(Rect::NOTHING),
        v,
        s,
        t,
        Color32::WHITE,
        false,
    )
}
fn overlaps(g: &SheetGraphic, v: &View, r: Rect, cross: bool) -> bool {
    let mut points = render::outline(g, v);
    let half = if g.style.border {
        (g.width_mm() as f32 * v.camera.scale / 2.).max(0.25)
    } else {
        0.
    };
    let bounds = render::region_bounds(&points, g, v).expand(half);
    if !cross {
        return r.contains_rect(bounds);
    }
    if !r.intersects(bounds) {
        return false;
    }
    let pt = |p: Pos2| P {
        x: p.x.into(),
        y: p.y.into(),
    };
    let inside = |a, b, half: f32| {
        separation(
            Shape::Capsule(pt(a), pt(b), half.into()),
            Shape::Rect(pt(r.min), pt(r.max)),
        ) <= 0.
    };
    if points.array_windows().any(|&[a, b]| inside(a, b, half)) {
        return true;
    }
    if g.kind == Arc
        && g.style.fill.is_some()
        && g.start != g.end
        && let Some(s) = sweep(g)
    {
        let center = v.screen(s.center_point());
        if inside(*points.last().unwrap(), center, 0.) {
            return true;
        }
        points.push(center);
    }
    if g.kind == Image {
        return true;
    }
    if g.style.fill.is_none() || points.len() < 3 {
        return false;
    }
    let q = r.center();
    inside(points[0], *points.last().unwrap(), 0.)
        || points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .fold(false, |odd, (a, b)| {
                odd ^ ((a.y > q.y) != (b.y > q.y)
                    && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x)
            })
}
pub(super) fn matching(
    s: &Sheet,
    f: SchematicFilter,
    p: &egui::Painter,
    v: &View,
    r: Rect,
    cross: bool,
) -> Vec<Key> {
    keys(s, f)
        .filter(|k| match *k {
            Key::Text(i) => {
                let bounds = text_rect(p, v, s, &s.notes[i]);
                bounds.is_positive()
                    && if cross {
                        r.intersects(bounds)
                    } else {
                        r.contains_rect(bounds)
                    }
            }
            Key::Figure(i) => overlaps(&s.graphics[i], v, r, cross),
        })
        .collect()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Handle {
    Bounds(u8),
    Vertex(usize),
    Edge(usize),
    Center,
    Radius,
    Angle(bool),
    Insert(usize),
    Remove(usize),
}
pub(super) fn edge_at(v: &View, g: &SheetGraphic, q: Pos2) -> Option<usize> {
    if !matches!(g.kind, Line | Polygon) {
        return None;
    }
    let pts = g.points().map(|p| v.screen(p)).collect::<Vec<_>>();
    pts.iter()
        .zip(pts.iter().cycle().skip(1))
        .take(pts.len() - usize::from(g.kind == Line))
        .enumerate()
        .map(|(i, (&a, &b))| {
            let d = b - a;
            let t = ((q - a).dot(d) / d.length_sq().max(1e-10)).clamp(0., 1.);
            (i, q.distance(a + d * t))
        })
        .filter(|(_, d)| *d <= 5. + g.width_mm() as f32 * v.camera.scale / 2.)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|t| t.0)
}
pub(super) fn sweep(g: &SheetGraphic) -> Option<Sweep> {
    Sweep::through(g.start, *g.controls.first()?, g.end)
}
pub(super) fn edit_row(g: &mut SheetGraphic, i: usize, add: Option<Point>) -> bool {
    let mut pts = g.points().collect::<Vec<_>>();
    if i >= pts.len() {
        return false;
    }
    if let Some(point) = add {
        pts.insert(i + 1, point);
    } else if pts.len() > 2 {
        pts.remove(i);
    } else {
        return false;
    }
    let mut next = g.clone();
    next.set_points(&pts);
    if !next.valid() {
        return false;
    }
    *g = next;
    true
}
pub(super) fn resize(g: &mut SheetGraphic, h: Handle, origin: Point, q: Point, ctrl: bool) -> bool {
    let shift = |p: &mut Point| {
        p.x += q.x - origin.x;
        p.y += q.y - origin.y
    };
    match h {
        Handle::Vertex(i) => *g.point_mut(i) = q,
        Handle::Edge(i) => {
            let next = (i + 1) % (g.controls.len() + 2);
            shift(g.point_mut(i));
            shift(g.point_mut(next));
        }
        Handle::Center => {
            shift(&mut g.start);
            shift(&mut g.end);
            for p in &mut g.controls {
                shift(p)
            }
        }
        Handle::Insert(i) => return edit_row(g, i, Some(q)),
        Handle::Remove(i) => return edit_row(g, i, None),
        Handle::Radius if g.kind == Circle => g.end = q,
        Handle::Angle(_) | Handle::Radius => {
            let Some(mut s) = sweep(g) else { return false };
            let (r, a) = s.vector(q);
            if ctrl && h == Handle::Radius {
                if Sweep::through(g.start, q, g.end).is_none() {
                    return false;
                }
                g.controls[0] = q;
            } else {
                if let Handle::Angle(first) = h
                    && !ctrl
                {
                    let end = if first { s.start + s.angle } else { a };
                    if first {
                        s.start = a;
                    }
                    s.angle = Sweep::sweep(s.start, end, s.angle > 0.);
                } else {
                    s.radius = r;
                }
                s.apply(g)
            }
        }
        Handle::Bounds(mask) => {
            if mask & 1 != 0 {
                g.start.x = q.x;
            }
            if mask & 2 != 0 {
                g.start.y = q.y;
            }
            if mask & 4 != 0 {
                g.end.x = q.x;
            }
            if mask & 8 != 0 {
                g.end.y = q.y;
            }
            if g.kind == Image {
                picture::normalize(g);
            }
            g.corner_radius = g.corner_radius.map(|r| r.min(g.max_corner()));
        }
    }
    if g.collapsed {
        g.collapsed = match g.kind {
            Rectangle => g.start.x == g.end.x || g.start.y == g.end.y,
            _ => g.points().all(|p| p == g.start),
        };
    }
    true
}
pub(super) fn handles(v: &View, g: &SheetGraphic) -> Vec<(Pos2, Handle)> {
    use Handle::*;
    let a = v.screen(g.start);
    let b = v.screen(g.end);
    let m = a.lerp(b, 0.5);
    match g.kind {
        Circle => vec![(a, Center), (b, Radius)],
        Arc => sweep(g).map_or_else(Vec::new, |s| {
            vec![
                (v.screen(s.center_point()), Center),
                (a, Angle(true)),
                (b, Angle(false)),
                (v.screen(s.point(0.5)), Radius),
            ]
        }),
        Line | Polygon | Bezier => g
            .points()
            .enumerate()
            .map(|(i, p)| (v.screen(p), Vertex(i)))
            .collect(),
        _ => vec![
            (a, Bounds(3)),
            (b, Bounds(12)),
            (Pos2::new(a.x, b.y), Bounds(9)),
            (Pos2::new(b.x, a.y), Bounds(6)),
            (Pos2::new(a.x, m.y), Bounds(1)),
            (Pos2::new(m.x, a.y), Bounds(2)),
            (Pos2::new(b.x, m.y), Bounds(4)),
            (Pos2::new(m.x, b.y), Bounds(8)),
        ],
    }
}
pub(super) fn highlight(p: &egui::Painter, v: &View, s: &Sheet, k: Key, edge: Option<usize>) {
    let green = Color32::from_rgb(12, 155, 77);
    match k {
        Key::Text(i) => {
            let t = &s.notes[i];
            if t.table().is_none()
                && let Some(g) = frame_rect(t)
            {
                for (pos, _) in handles(v, &g) {
                    p.rect_filled(
                        Rect::from_center_size(pos, Vec2::splat(7.)),
                        0.,
                        if t.locked() { Color32::GRAY } else { green },
                    );
                }
            }
            let r = text_rect(p, v, s, t).expand(2.);
            if r.is_positive() {
                p.extend(egui::Shape::dashed_line(
                    &[r.min, r.right_top(), r.max, r.left_bottom(), r.min],
                    Stroke::new(1.3, green),
                    5.,
                    3.,
                ));
            }
        }
        Key::Figure(i) => {
            let g = &s.graphics[i];
            if g.kind == Bezier {
                for (a, b) in [(g.start, g.controls[0]), (g.end, g.controls[1])] {
                    p.line_segment([v.screen(a), v.screen(b)], Stroke::new(1., green));
                }
            }
            for (at, h) in handles(v, g) {
                if !v.rect.expand(4.).contains(at) {
                    continue;
                }
                let green = if g.style.locked {
                    Color32::GRAY
                } else if edge.is_some_and(|e| {
                    h == Handle::Vertex(e) || h == Handle::Vertex((e + 1) % (g.controls.len() + 2))
                }) {
                    Color32::RED
                } else {
                    green
                };
                let r = Rect::from_center_size(at, Vec2::splat(7.));
                p.rect_filled(r, 0., green);
                p.rect_stroke(
                    r,
                    0.,
                    Stroke::new(1., Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
}
