//! Short, orthogonal paths for the cut edges of a dragged subcircuit.
//! Only the span between the moving endpoint and its next anchor is elastic.
use super::*;
use crate::commands::simplify_collinear_wire;
use eda_model::Schematic;

#[derive(Default)]
struct Occupied {
    points: HashSet<Point>,
    edges: Vec<(Point, Point)>,
    bodies: Vec<(Point, Point)>,
}

impl Occupied {
    fn reserve(&mut self, path: &[Point]) {
        self.points.extend(path);
        self.edges.extend(path.windows(2).map(|w| (w[0], w[1])));
    }
    fn clear(&self, path: &[Point]) -> bool {
        // Ordinary interior crossings are legal. A vertex on a segment
        // creates a junction, including both ends of a collinear overlap.
        let a = path[0];
        let b = path[path.len() - 1];
        for pair in path.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            if self
                .points
                .iter()
                .any(|&x| x != a && x != b && on_segment(x, p, q))
            {
                return false;
            }
            if self.edges.iter().any(|&(c, d)| {
                (p != a && on_segment(p, c, d))
                    || (p.x == q.x
                        && c.x == d.x
                        && p.x == c.x
                        && p.y.min(q.y) < c.y.max(d.y)
                        && c.y.min(d.y) < p.y.max(q.y))
                    || (p.y == q.y
                        && c.y == d.y
                        && p.y == c.y
                        && p.x.min(q.x) < c.x.max(d.x)
                        && c.x.min(d.x) < p.x.max(q.x))
            }) {
                return false;
            }
        }
        true
    }

    fn through_body(&self, path: &[Point]) -> bool {
        path.windows(2).any(|e| {
            self.bodies.iter().any(|(lo, hi)| {
                e[0].x.min(e[1].x) < hi.x
                    && e[0].x.max(e[1].x) > lo.x
                    && e[0].y.min(e[1].y) < hi.y
                    && e[0].y.max(e[1].y) > lo.y
            })
        })
    }

    fn route(&self, a: Point, b: Point, horizontal: Option<bool>, step: i64) -> Vec<Point> {
        self.find(a, b, horizontal, step, None)
    }
    fn find(
        &self,
        a: Point,
        b: Point,
        horizontal: Option<bool>,
        step: i64,
        auto: Option<bool>,
    ) -> Vec<Point> {
        if a == b {
            return vec![a];
        }
        let mut candidates = Vec::new();
        let mut add = |v: &[Point]| {
            let path = simplify_collinear_wire(v);
            if !valid_wire(&path)
                || path
                    .windows(2)
                    .any(|p| p[0].x != p[1].x && p[0].y != p[1].y)
            {
                return;
            }
            let length: u128 = path.windows(2).map(|e| distance(e[0], e[1])).sum();
            let wrong = horizontal.map_or(0, |h| {
                usize::from(h != (path[0].y == path[1].y))
                    + usize::from(h != (path[path.len() - 2].y == b.y))
            });
            // Prefer preserving both exit directions on parallel wires.
            let score = length + (wrong * 3 + path.len()) as u128 * step as u128;
            candidates.push((score, path));
        };
        add(&[a, Point::new(b.x, a.y), b]);
        add(&[a, Point::new(a.x, b.y), b]);
        let middle = |x: i64, y: i64| {
            let n = (i128::from(y) - i128::from(x)) / 2;
            let grid = i128::from(step);
            let offset = if n.abs() < grid { n } else { n / grid * grid };
            (i128::from(x) + offset) as i64
        };
        let mx = middle(a.x, b.x);
        let my = middle(a.y, b.y);
        for offset in [0, -1, 1, -2, 2, -3, 3, -4, 4, -6, 6, -8, 8] {
            let shift = step.saturating_mul(offset);
            for x in [mx, a.x, b.x] {
                let x = x.saturating_add(shift);
                if a.y != b.y {
                    add(&[a, Point::new(x, a.y), Point::new(x, b.y), b]);
                }
            }
            for y in [my, a.y, b.y] {
                let y = y.saturating_add(shift);
                if a.x != b.x {
                    add(&[a, Point::new(a.x, y), Point::new(b.x, y), b]);
                }
            }
        }
        if let Some(avoid) = auto {
            for &(lo, hi) in &self.bodies {
                if lo.x > a.x.max(b.x)
                    || hi.x < a.x.min(b.x)
                    || lo.y > a.y.max(b.y)
                    || hi.y < a.y.min(b.y)
                {
                    continue;
                }
                for x in [lo.x.saturating_sub(step), hi.x.saturating_add(step)] {
                    add(&[a, Point::new(x, a.y), Point::new(x, b.y), b]);
                }
                for y in [lo.y.saturating_sub(step), hi.y.saturating_add(step)] {
                    add(&[a, Point::new(a.x, y), Point::new(b.x, y), b]);
                }
            }
            candidates.sort_by_key(|(score, _)| *score);
            candidates.dedup();
            if avoid {
                for (cost, path) in &mut candidates {
                    for e in path.windows(2) {
                        *cost += self
                            .edges
                            .iter()
                            .filter(|&&(c, d)| {
                                let (u, v) = (e[0], e[1]);
                                if u.x == v.x {
                                    c.x.min(d.x) < u.x
                                        && u.x < c.x.max(d.x)
                                        && u.y.min(v.y) < c.y
                                        && c.y < u.y.max(v.y)
                                } else {
                                    c.y.min(d.y) < u.y
                                        && u.y < c.y.max(d.y)
                                        && u.x.min(v.x) < c.x
                                        && c.x < u.x.max(v.x)
                                }
                            })
                            .count() as u128
                            * step as u128
                            * 12;
                    }
                }
            }
        }
        candidates.sort_by_key(|(cost, _)| *cost);
        candidates.dedup();
        // On exhaustion retain a concrete failed proposal for the island
        // check and the desktop's conflict markers.
        let mut fallback = None;
        for (_, path) in &candidates {
            if !self.clear(path) {
                continue;
            }
            if !self.through_body(path) {
                return path.clone();
            }
            fallback.get_or_insert(path);
        }
        fallback.unwrap_or(&candidates[0].1).clone()
    }
}

fn distance(a: Point, b: Point) -> u128 {
    u128::from(a.x.abs_diff(b.x)) + u128::from(a.y.abs_diff(b.y))
}

struct Run {
    index: usize,
    points: Vec<Point>,
    start: Option<bool>,
    end: Option<bool>,
}

pub(super) fn reflow(
    original: &ProjectState,
    target: &mut Schematic,
    sheet: Id,
    contacts: &[Contact],
    t: Transform,
    changed: &mut Vec<Id>,
) -> Result<HashSet<Id>, EngineError> {
    let mut bridges = HashSet::new();
    if contacts.is_empty() {
        return Ok(bridges);
    }
    let mut tips = HashMap::new();
    let mut runs = Vec::new();
    for contact in contacts {
        let a = contact.site;
        let b = t.point(a)?;
        if a == b {
            continue;
        }
        if let Some((id, first)) = contact.free_tip {
            tips.insert((id, first), b);
        } else {
            // Sliding along an existing run needs no duplicate bridge.
            if target.wires.iter().any(|w| {
                w.sheet_id == sheet
                    && w.vertices
                        .windows(2)
                        .any(|e| on_segment(a, e[0], e[1]) && on_segment(b, e[0], e[1]))
            }) {
                continue;
            }
            let id = Id::new_v4();
            bridges.insert(id);
            runs.push(Run {
                index: target.wires.len(),
                points: vec![a, b],
                start: None,
                end: None,
            });
            target.wires.push(Wire {
                color: Default::default(),
                id,
                sheet_id: sheet,
                vertices: vec![],
            });
        }
    }
    let (mut occupied, step) = obstacles(original, target, sheet)?;
    // Preserve intermediate attachments, including labels halfway along an
    // otherwise straight run. They need not be explicit wire vertices.
    let stops: Vec<_> = anchors(original, &original.schematic, sheet)
        .into_iter()
        .chain(
            original
                .schematic
                .labels
                .iter()
                .filter(|l| l.sheet_id == sheet && l.is_power_flag())
                .map(|l| (l.position, l.id)),
        )
        .chain(
            original
                .schematic
                .wires
                .iter()
                .filter(|w| w.sheet_id == sheet)
                .flat_map(|w| w.vertices.iter().map(|p| (*p, w.id))),
        )
        .collect();
    for (index, w) in original
        .schematic
        .wires
        .iter()
        .enumerate()
        .filter(|(_, w)| w.sheet_id == sheet)
    {
        let mut points = target.wires[index].vertices.clone();
        let mut axes = [None, None];
        for (side, axis) in axes.iter_mut().enumerate() {
            let first = side == 0;
            let Some(&destination) = tips.get(&(w.id, first)) else {
                continue;
            };
            let n = w.vertices.len();
            let (a, b) = if first {
                (w.vertices[0], w.vertices[1])
            } else {
                (w.vertices[n - 1], w.vertices[n - 2])
            };
            if !first {
                points.reverse();
            }
            if let Some((p, _)) = stops
                .iter()
                .filter(|&&(p, id)| id != w.id && p != a && p != b && on_segment(p, a, b))
                .min_by_key(|(p, _)| distance(*p, a))
            {
                let fixed = *p;
                if points[1] != fixed {
                    points.insert(1, fixed);
                }
            }
            *axis = Some(points[0].y == points[1].y);
            points[0] = destination;
            if !first {
                points.reverse();
            }
        }
        if axes == [None, None] {
            occupied.reserve(&points);
            continue;
        }
        let lo = usize::from(axes[0].is_some());
        let hi = points.len() - usize::from(axes[1].is_some());
        occupied.reserve(&points[lo..hi]);
        changed.push(w.id);
        runs.push(Run {
            index,
            points,
            start: axes[0],
            end: axes[1],
        });
    }
    for run in &runs {
        occupied.points.insert(run.points[0]);
        occupied.points.insert(*run.points.last().unwrap());
    }
    // Short spans have fewer possible lanes. Reserve them first. Break ties
    // geometrically, independently of random UUIDs and selection order.
    runs.sort_by_key(|r| {
        let a = r.points[0];
        let b = *r.points.last().unwrap();
        (distance(a, b), a.x, a.y, b.x, b.y)
    });
    for run in runs {
        let p = run.points;
        let last = p.len() - 1;
        let mut result = if last == 1 {
            occupied.route(p[0], p[1], run.start.or(run.end), step)
        } else {
            let mut path = if let Some(h) = run.start {
                occupied.route(p[0], p[1], Some(h), step)
            } else {
                p[..2].to_vec()
            };
            path.extend_from_slice(&p[2..last]);
            if let Some(h) = run.end {
                path.extend(
                    occupied
                        .route(p[last - 1], p[last], Some(h), step)
                        .into_iter()
                        .skip(1),
                );
            } else {
                path.push(p[last]);
            }
            path
        };
        result = simplify_collinear_wire(&result);
        if !valid_wire(&result) {
            return Err(EngineError::ConnectivityChanged);
        }
        occupied.reserve(&result);
        target.wires[run.index].vertices = result;
    }
    Ok(bridges)
}

fn obstacles(
    original: &ProjectState,
    target: &Schematic,
    sheet: Id,
) -> Result<(Occupied, i64), EngineError> {
    let mut occupied = Occupied::default();
    for part in target.components.iter().filter(|c| c.sheet_id == sheet) {
        if let Some(sym) = original
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == part.symbol_id)
        {
            let [a, _, b, _] = crate::alignment::symbol_body_corners(sym)
                .map(|local| crate::connectivity::pin_position(part, local));
            occupied.bodies.push((
                Point::new(a.x.min(b.x), a.y.min(b.y)),
                Point::new(a.x.max(b.x), a.y.max(b.y)),
            ));
        }
    }
    for sym in &target
        .sheets
        .iter()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?
        .symbols
    {
        let at = sym.position;
        let size = sym.dimensions();
        occupied.bodies.push((
            at,
            Point::new(at.x.saturating_add(size.x), at.y.saturating_add(size.y)),
        ));
    }
    occupied.points.extend(
        target
            .labels
            .iter()
            .filter(|l| l.sheet_id == sheet && l.is_power_flag())
            .map(|l| l.position),
    );
    for (pos, _) in anchors(original, target, sheet) {
        occupied.points.insert(pos);
    }
    let step = target
        .sheets
        .iter()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?
        .snap_grid_native
        .max(1);
    Ok((occupied, step))
}

/// Return an orthogonal path excluding the start, or None when blocked.
/// Unlike connected drag, never fall back to a route through an obstacle.
pub fn auto_wire(
    state: &ProjectState,
    sheet: Id,
    path: &[Point],
    end: Point,
    avoid_crossings: bool,
) -> Option<Vec<Point>> {
    let start = *path.last()?;
    if start == end {
        return Some(vec![]);
    }
    let (mut occupied, step) = obstacles(state, &state.schematic, sheet).ok()?;
    for (lo, hi) in &mut occupied.bodies {
        let inside = |p: Point| lo.x <= p.x && p.x <= hi.x && lo.y <= p.y && p.y <= hi.y;
        if !inside(start) && !inside(end) {
            let pad = step / 2;
            lo.x = lo.x.saturating_sub(pad);
            lo.y = lo.y.saturating_sub(pad);
            hi.x = hi.x.saturating_add(pad);
            hi.y = hi.y.saturating_add(pad);
        }
    }
    for w in state.schematic.wires.iter().filter(|w| w.sheet_id == sheet) {
        occupied.reserve(&w.vertices);
    }
    occupied.reserve(path);
    let mut candidate = occupied.find(start, end, None, step, Some(avoid_crossings));
    if !occupied.clear(&candidate) || occupied.through_body(&candidate) {
        return None;
    }
    candidate.remove(0);
    Some(candidate)
}
