use crate::EngineError;
use eda_model::{Id, Point, ProjectState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
const NATIVE_PER_MM: f32 = 50_000_000.0 / 127.0;
pub fn symbol_body_corners(symbol: &eda_model::Symbol) -> [Point; 4] {
    let mut points = symbol.artwork.iter().flat_map(|stroke| &stroke.vertices);
    if let Some(&first) = points.next() {
        let (mut min, mut max) = (first, first);
        for p in points {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        return [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
    }
    let directional = symbol.pins.iter().any(|pin| {
        pin.position.x != 0 || pin.position.y < 0 || (symbol.pins.len() == 1 && pin.position.y != 0)
    });
    if directional {
        let passive = symbol.pins.len() <= 2 && symbol.pins.iter().all(|pin| pin.position.x == 0);
        let half_width = if passive { 2.54 } else { 5.0 };
        let side_y: Vec<_> = symbol
            .pins
            .iter()
            .filter(|pin| pin.position.x != 0)
            .map(|pin| pin.position.y as f32 / NATIVE_PER_MM)
            .collect();
        let top = side_y.iter().copied().fold(-5.0_f32, |a, b| a.min(b - 4.0));
        let bottom = side_y.iter().copied().fold(5.0_f32, |a, b| a.max(b + 4.0));
        // Side-pin padding must leave the top and bottom leads outside the body.
        let vertical = symbol
            .pins
            .iter()
            .filter(|p| p.position.x == 0)
            .map(|p| p.position.y as f32 / NATIVE_PER_MM);
        let top = vertical
            .clone()
            .filter(|&y| y < 0.)
            .fold(top, |limit, y| limit.max((y + 2.54).min(0.)));
        let bottom = vertical
            .filter(|&y| y > 0.)
            .fold(bottom, |limit, y| limit.min((y - 2.54).max(0.)));
        return [
            Point::new(
                (-half_width * NATIVE_PER_MM) as i64,
                (top * NATIVE_PER_MM) as i64,
            ),
            Point::new(
                (half_width * NATIVE_PER_MM) as i64,
                (top * NATIVE_PER_MM) as i64,
            ),
            Point::new(
                (half_width * NATIVE_PER_MM) as i64,
                (bottom * NATIVE_PER_MM) as i64,
            ),
            Point::new(
                (-half_width * NATIVE_PER_MM) as i64,
                (bottom * NATIVE_PER_MM) as i64,
            ),
        ];
    }
    let lead = (-2.54 * NATIVE_PER_MM) as i64;
    let body_end = (-10.0 * NATIVE_PER_MM) as i64;
    let body_margin = (1.27 * NATIVE_PER_MM) as i64;
    let min_y = symbol
        .pins
        .iter()
        .map(|pin| pin.position.y)
        .min()
        .unwrap_or(0);
    let max_y = symbol
        .pins
        .iter()
        .map(|pin| pin.position.y)
        .max()
        .unwrap_or(0);
    [
        Point::new(body_end, min_y - body_margin),
        Point::new(lead, min_y - body_margin),
        Point::new(lead, max_y + body_margin),
        Point::new(body_end, max_y + body_margin),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    #[default]
    Unchanged,
    Minimum,
    Center,
    Maximum,
    Space,
    Grid,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrangement {
    pub document_id: Id,
    pub component_ids: Vec<Id>,
    pub reference: Option<Id>,
    pub horizontal: Axis,
    pub vertical: Axis,
    pub grid: i64,
    pub drag_copper: bool,
}
#[derive(Clone, Debug)]
pub struct Move {
    pub id: Id,
    pub before: Point,
    pub after: Point,
    pub name: String,
}
struct Body {
    item: Move,
    lo: [i128; 2],
    hi: [i128; 2],
}
fn body(id: Id, name: &str, origin: Point, points: impl IntoIterator<Item = Point>) -> Body {
    let mut iter = points.into_iter();
    let first = iter.next().unwrap_or_default();
    let mut lo = [first.x, first.y];
    let mut hi = lo;
    for p in iter {
        lo = [lo[0].min(p.x), lo[1].min(p.y)];
        hi = [hi[0].max(p.x), hi[1].max(p.y)];
    }
    let absolute = |p: [i64; 2]| {
        [
            i128::from(origin.x) + i128::from(p[0]),
            i128::from(origin.y) + i128::from(p[1]),
        ]
    };
    Body {
        item: Move {
            id,
            before: origin,
            after: origin,
            name: name.into(),
        },
        lo: absolute(lo),
        hi: absolute(hi),
    }
}
fn pcb_corners(f: &eda_model::Footprint, c: &eda_model::BoardComponent) -> Vec<Point> {
    let mut points = Vec::new();
    let mut include = |p: Point, w: i64, h: i64| {
        let a = Point::new(p.x.saturating_sub(w / 2), p.y.saturating_sub(h / 2));
        let b = Point::new(a.x.saturating_add(w), a.y.saturating_add(h));
        for q in [a, b, Point::new(a.x, b.y), Point::new(b.x, a.y)] {
            points.push(crate::geometry::rotate(q, c.rotation, c.bottom));
        }
    };
    for p in &f.pads {
        if c.rotation.cardinal() && p.frame.is_default() {
            include(p.position, p.width, p.height);
        }
    }
    for l in &f.legend {
        for p in &l.vertices {
            include(*p, l.width, l.width);
        }
    }
    for pad in &f.pads {
        if c.rotation.cardinal() && pad.frame.is_default() {
            continue;
        }
        let center = c.rotation.rotate(pad.position, c.bottom);
        let (lo, hi) =
            crate::geometry::placed_land(pad, center.into(), c.rotation, c.bottom).bounds();
        points.extend([
            Point::new(lo.x.floor() as i64, lo.y.floor() as i64),
            Point::new(hi.x.ceil() as i64, hi.y.ceil() as i64),
        ]);
    }
    points
}
fn nearest(n: i128, d: i128) -> i128 {
    (n + n.signum() * (d / 2)) / d
}
impl Arrangement {
    pub fn preview(&self, s: &ProjectState) -> Result<Vec<Move>, EngineError> {
        if self.grid <= 0
            || self.component_ids.is_empty()
            || (self.horizontal == Axis::Unchanged && self.vertical == Axis::Unchanged)
        {
            return Err(EngineError::InvalidGeometry);
        }
        let ids: HashSet<_> = self.component_ids.iter().copied().collect();
        if ids.len() != self.component_ids.len() {
            return Err(EngineError::InvalidGeometry);
        }
        let mut parts = Vec::new();
        if let Some(doc) = s.schematic.document(self.document_id) {
            let defs: HashMap<_, _> = s.symbols.symbols.iter().map(|f| (f.id, f)).collect();
            let mut sheet = None;
            for c in doc.components.iter().filter(|c| ids.contains(&c.id)) {
                if sheet
                    .replace(c.sheet_id)
                    .is_some_and(|old| old != c.sheet_id)
                {
                    return Err(EngineError::InvalidGeometry);
                }
                if c.part_options.locked {
                    return Err(EngineError::LibraryImport(
                        "Unlock selection before alignment".into(),
                    ));
                }
                let sym = defs
                    .get(&c.symbol_id)
                    .ok_or(EngineError::MissingLibraryObject)?;
                parts.push(body(
                    c.id,
                    &c.designator,
                    c.position,
                    symbol_body_corners(sym)
                        .map(|p| crate::geometry::rotate(p, c.rotation, c.mirrored)),
                ));
            }
        } else if self.document_id == s.pcb.id {
            let defs: HashMap<_, _> = s.footprints.footprints.iter().map(|f| (f.id, f)).collect();
            for c in s.pcb.components.iter().filter(|c| ids.contains(&c.id)) {
                let fp = defs
                    .get(&c.footprint_id)
                    .ok_or(EngineError::MissingLibraryObject)?;
                parts.push(body(c.id, &c.designator, c.position, pcb_corners(fp, c)));
            }
        } else {
            return Err(EngineError::UnknownId);
        }
        if parts.len() != ids.len() {
            return Err(EngineError::UnknownId);
        }
        for (k, mode) in [self.horizontal, self.vertical].into_iter().enumerate() {
            if mode == Axis::Unchanged {
                continue;
            }
            if mode != Axis::Grid && parts.len() < 2 || mode == Axis::Space && parts.len() < 3 {
                return Err(EngineError::InvalidGeometry);
            }
            // Position and width on the other axis remain independent of this pass.
            parts.sort_by_key(|p| (p.lo[k], p.hi[k], p.item.id));
            let min = parts[0].lo[k];
            let max = parts.iter().map(|p| p.hi[k]).max().unwrap();
            let ref_center = if mode == Axis::Center {
                let p = parts
                    .iter()
                    .find(|p| Some(p.item.id) == self.reference)
                    .ok_or(EngineError::UnknownId)?;
                p.lo[k] + p.hi[k]
            } else {
                0
            };
            if mode == Axis::Space {
                let index = parts.iter().rposition(|p| p.hi[k] == max).unwrap();
                if index == 0 {
                    return Err(EngineError::InvalidGeometry);
                }
                parts[index..].rotate_left(1);
            }
            let last = parts.last().unwrap().hi[k];
            let gaps = (parts.len() - 1).max(1) as i128;
            let free = last - min - parts.iter().map(|p| p.hi[k] - p.lo[k]).sum::<i128>();
            let mut start = min;
            for (i, p) in parts.iter_mut().enumerate() {
                let before = i128::from(if k == 0 {
                    p.item.before.x
                } else {
                    p.item.before.y
                });
                let offset = match mode {
                    Axis::Minimum => min - p.lo[k],
                    Axis::Maximum => max - p.hi[k],
                    Axis::Center => nearest(ref_center - p.lo[k] - p.hi[k], 2),
                    Axis::Space => start + nearest(free * i as i128, gaps) - p.lo[k],
                    Axis::Grid => {
                        nearest(before, self.grid.into()) * i128::from(self.grid) - before
                    }
                    Axis::Unchanged => 0,
                };
                let after =
                    i64::try_from(before + offset).map_err(|_| EngineError::InvalidGeometry)?;
                if k == 0 {
                    p.item.after.x = after;
                } else {
                    p.item.after.y = after;
                }
                start += p.hi[k] - p.lo[k];
            }
        }
        let mut moves: Vec<_> = parts.into_iter().map(|p| p.item).collect();
        moves.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(moves)
    }
    pub(crate) fn apply(&self, s: &mut ProjectState) -> Result<Vec<Id>, EngineError> {
        let mut changed = Vec::new();
        for m in self.preview(s)?.into_iter().filter(|m| m.before != m.after) {
            if self.document_id != s.pcb.id {
                let c = s
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.id == m.id)
                    .ok_or(EngineError::UnknownId)?;
                c.position = m.after;
                changed.push(c.id);
            } else if self.drag_copper {
                changed.extend(crate::drag_component(s, m.id, m.after)?);
            } else {
                s.pcb
                    .components
                    .iter_mut()
                    .find(|c| c.id == m.id)
                    .unwrap()
                    .position = m.after;
                changed.push(m.id);
            }
        }
        changed.sort_unstable();
        changed.dedup();
        Ok(changed)
    }
}

/// Index both ends of every segment, including the final approach of Auto Wire.
#[derive(Default)]
pub struct PinLeads(HashMap<(Id, Point), Vec<(Point, f64)>>);

impl PinLeads {
    pub fn new(s: &eda_model::Schematic) -> Self {
        let mut leads = Self::default();
        for w in &s.wires {
            for pair in w.vertices.windows(2) {
                for (a, b) in [(pair[0], pair[1]), (pair[1], pair[0])] {
                    leads
                        .0
                        .entry((w.sheet_id, a))
                        .or_default()
                        .push((b, f64::from(w.width_um.unwrap_or(250)) / 2000.));
                }
            }
        }
        leads
    }

    pub fn at(&self, sheet: Id, pin: Point) -> impl Iterator<Item = (Point, f64)> + '_ {
        self.0.get(&(sheet, pin)).into_iter().flatten().copied()
    }
}

/// Occupied rectangles in the renderer's coordinates (pixels or millimetres).
/// Keep automatic fields in their usual row and slide to the nearest free gap.
pub fn caption_left([x, y, right, bottom]: [f64; 4], obstacles: &[[f64; 4]], gap: f64) -> f64 {
    let width = right - x;
    let mut intervals = obstacles
        .iter()
        .filter(|r| r[1] < bottom + gap && r[3] > y - gap)
        .map(|r| (r[0] - width - gap, r[2] + gap))
        .collect::<Vec<_>>();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut left = x;
    let mut right = x;
    for &(a, b) in &intervals {
        if a < right && right < b {
            right = b;
        }
    }
    for &(a, b) in intervals.iter().rev() {
        if a < left && left < b {
            left = a;
        }
    }
    if right - x <= x - left { right } else { left }
}
