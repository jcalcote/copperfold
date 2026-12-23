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
            Self::Figure(i) => Item::Figure(s.graphics[i]),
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
impl Item {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Text(_) => "Text String",
            Self::Figure(g) => match g.kind {
                Line => "Line",
                Rectangle => "Rectangle",
                Ellipse => "Ellipse",
            },
        }
    }
    pub(super) fn valid(&self) -> bool {
        match self {
            Self::Text(t) => {
                t.valid()
                    && !t.value.trim().is_empty()
                    && t.value
                        .chars()
                        .all(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
            }
            Self::Figure(g) => g.valid(),
        }
    }
    pub(super) fn anchor(&self) -> Point {
        match self {
            Self::Text(t) => t.position,
            Self::Figure(g) => Point::new(g.start.x.min(g.end.x), g.start.y.min(g.end.y)),
        }
    }
    pub(super) fn put(&self, s: &mut Sheet, key: Option<Key>) -> Key {
        match (key, self) {
            (Some(Key::Text(i)), Self::Text(t)) => {
                s.notes[i] = t.clone();
                Key::Text(i)
            }
            (Some(Key::Figure(i)), Self::Figure(g)) => {
                s.graphics[i] = *g;
                Key::Figure(i)
            }
            (None, Self::Text(t)) => {
                s.notes.push(t.clone());
                Key::Text(s.notes.len() - 1)
            }
            (None, Self::Figure(g)) => {
                s.graphics.push(*g);
                Key::Figure(s.graphics.len() - 1)
            }
            _ => unreachable!("drawing type is immutable"),
        }
    }
    pub(super) fn transform(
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
pub(super) fn text_rect(p: &egui::Painter, v: &View, t: &SymbolText) -> Rect {
    crate::desktop::symbol_art::draw_sheet_text(
        &p.with_clip_rect(Rect::NOTHING),
        t,
        v.screen(t.position),
        t.height as f32 / NATIVE_PER_MM * v.camera.scale,
        Color32::WHITE,
    )
}
fn overlaps(g: SheetGraphic, v: &View, r: Rect, cross: bool) -> bool {
    let (a, b) = (v.screen(g.start), v.screen(g.end));
    let bounds = Rect::from_two_pos(a, b);
    let half = (g.width_um as f32 * v.camera.scale / 2000.).max(0.25);
    if !cross {
        return r.contains_rect(bounds.expand(half));
    }
    let outer = r.expand(half);
    if !outer.intersects(bounds) {
        return false;
    }
    match g.kind {
        Rectangle => !bounds.shrink(0.001).contains_rect(outer),
        Line => {
            let pt = |p: Pos2| P {
                x: p.x.into(),
                y: p.y.into(),
            };
            separation(
                Shape::Capsule(pt(a), pt(b), half.into()),
                Shape::Rect(pt(r.min), pt(r.max)),
            ) <= 0.
        }
        Ellipse => {
            let center = bounds.center();
            let radius = bounds.size() * 0.5;
            if radius.min_elem() <= 0. {
                return true;
            }
            let distance = |q: Pos2| ((q - center) / radius).length_sq();
            distance(outer.clamp(center)) <= 1.
                && [outer.min, outer.max, outer.right_top(), outer.left_bottom()]
                    .into_iter()
                    .any(|p| distance(p) >= 1.)
        }
    }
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
                let bounds = text_rect(p, v, &s.notes[i]);
                bounds.is_positive()
                    && if cross {
                        r.intersects(bounds)
                    } else {
                        r.contains_rect(bounds)
                    }
            }
            Key::Figure(i) => overlaps(s.graphics[i], v, r, cross),
        })
        .collect()
}
// Bit 0/1 controls start X/Y and bit 2/3 end X/Y.
pub(super) fn resize(g: &mut SheetGraphic, mask: u8, q: Point) {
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
}
pub(super) fn handles(v: &View, g: &SheetGraphic) -> Vec<(Pos2, u8)> {
    let (a, b) = (v.screen(g.start), v.screen(g.end));
    let m = a.lerp(b, 0.5);
    let mut h = vec![];
    if g.kind != Ellipse {
        h.extend([(a, 3), (b, 12)]);
    }
    if g.kind == Rectangle {
        h.extend([(Pos2::new(a.x, b.y), 9), (Pos2::new(b.x, a.y), 6)]);
    }
    if g.kind != Line {
        h.extend([
            (Pos2::new(a.x, m.y), 1),
            (Pos2::new(m.x, a.y), 2),
            (Pos2::new(b.x, m.y), 4),
            (Pos2::new(m.x, b.y), 8),
        ]);
    }
    h
}
pub(super) fn highlight(p: &egui::Painter, v: &View, s: &Sheet, k: Key) {
    let green = Color32::from_rgb(12, 155, 77);
    match k {
        Key::Text(i) => {
            let r = text_rect(p, v, &s.notes[i]).expand(2.);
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
            for (at, _) in handles(v, &s.graphics[i]) {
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
