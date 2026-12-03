//! Remove redundant corners while retaining physical contacts on a routed board.
use crate::geometry::{Copper, P, Shape, board_distance, copper, separation};
use eda_model::{Id, Layer, Point, ProjectState, RuleSettings, Track};

pub(crate) fn corners(a: Point, b: Point) -> Option<[Point; 2]> {
    let dx = b.x.checked_sub(a.x)?;
    let dy = b.y.checked_sub(a.y)?;
    let d = dx.checked_abs()?.min(dy.checked_abs()?);
    Some([
        Point::new(a.x + dx.signum() * d, a.y + dy.signum() * d),
        Point::new(b.x - dx.signum() * d, b.y - dy.signum() * d),
    ])
}

fn length(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|p| (p[0].x as f64 - p[1].x as f64).hypot(p[0].y as f64 - p[1].y as f64))
        .sum()
}

struct Neighborhood<'a> {
    outline: &'a [P],
    rules: &'a RuleSettings,
    others: Vec<&'a Copper>,
    net: Id,
    radius: f64,
}

impl Neighborhood<'_> {
    fn segment(&self, pair: &[Point]) -> Shape {
        Shape::Capsule(pair[0].into(), pair[1].into(), self.radius)
    }

    fn conflict(&self, old: &[Point], replacement: &[Point]) -> Option<&'static str> {
        let new: Vec<_> = replacement.windows(2).map(|p| self.segment(p)).collect();
        if new.iter().any(|&s| {
            let (inside, gap) = board_distance(s, self.outline);
            !inside || gap < self.rules.board_edge_clearance as f64
        }) {
            return Some("Board edge clearance");
        }
        for other in &self.others {
            if other.net_id == Some(self.net) {
                if old
                    .windows(2)
                    .any(|p| separation(self.segment(p), other.shape) == 0.0)
                    && !new.iter().any(|&s| separation(s, other.shape) == 0.0)
                {
                    return Some("Slide would disconnect same-net copper");
                }
            } else {
                for &s in &new {
                    if separation(s, other.shape) < self.rules.copper_clearance as f64 {
                        return Some("Copper clearance to another net");
                    }
                    if other.drill.is_some_and(|(p, r)| {
                        separation(s, Shape::Circle(p, r))
                            < self.rules.drill_copper_clearance as f64
                    }) {
                        return Some("Drill-to-copper clearance");
                    }
                }
            }
        }
        None
    }

    fn simplify(&self, points: &mut Vec<Point>) -> bool {
        for i in 0..points.len().saturating_sub(2) {
            for j in (i + 2..points.len()).rev() {
                let a = points[i];
                let b = points[j];
                if a == b {
                    continue;
                }
                let Some(bends) = corners(a, b) else { continue };
                let old = &points[i..=j];
                let old_length = length(old);
                for bend in bends {
                    let mut new = vec![a, bend, b];
                    new.dedup();
                    let distance = length(&new);
                    if distance > old_length + 0.01
                        || (new.len() >= old.len() && distance >= old_length - 1.0)
                    {
                        continue;
                    }
                    if self.conflict(old, &new).is_none() {
                        points.splice(i..=j, new);
                        return true;
                    }
                }
            }
        }
        false
    }
}

pub(crate) fn board(state: &mut ProjectState) -> Vec<Id> {
    let rules = crate::checks::constraints(state);
    let outline: Vec<_> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    let mut changed = Vec::new();
    loop {
        let mut progress = false;
        for index in 0..state.pcb.tracks.len() {
            if state.pcb.tracks[index].vertices.len() < 3 {
                continue;
            }
            let shapes = copper(state);
            let track = &mut state.pcb.tracks[index];
            let mask = if track.layer == Layer::TopCopper {
                1
            } else {
                2
            };
            let region = Neighborhood {
                outline: &outline,
                rules: &rules,
                net: track.net_id,
                radius: track.width as f64 / 2.0,
                others: shapes
                    .iter()
                    .filter(|s| s.object_id != track.id && s.layers & mask != 0)
                    .collect(),
            };
            while region.simplify(&mut track.vertices) {
                progress = true;
                if !changed.contains(&track.id) {
                    changed.push(track.id);
                }
            }
        }
        if !progress {
            return changed;
        }
    }
}

/// Endpoint geometry at the tightest allowed chamfer between perpendicular legs.
pub(super) struct MiterLimit {
    pub distance: i128,
    ends: (Point, Point),
}

impl MiterLimit {
    pub fn reached(track: &Track, index: usize, distance: i128, zero: bool) -> Option<Self> {
        let start = index.checked_sub(1)?;
        let [prev, a, b, next] = *track.vertices.get(start..)?.first_chunk::<4>()?;
        let corner = if prev.x == a.x && b.y == next.y {
            Point::new(a.x, b.y)
        } else if prev.y == a.y && b.x == next.x {
            Point::new(b.x, a.y)
        } else {
            return None;
        };
        let delta = |a: i64, b: i64| i128::from(a) - i128::from(b);
        let (dx, dy) = (delta(b.x, a.x), delta(b.y, a.y));
        if dx == 0 || dx.abs() != dy.abs() {
            return None;
        }
        // Both legs must extend toward the shared corner. A zigzag has a
        // perpendicular pair too, but its fixed vertices lie on the other side.
        let heading = |a: Point, b: Point| (delta(b.x, a.x).signum(), delta(b.y, a.y).signum());
        if heading(prev, a) != heading(a, corner) || heading(corner, b) != heading(b, next) {
            return None;
        }
        let normal_to_corner =
            dx.signum() * delta(corner.y, a.y) - dy.signum() * delta(corner.x, a.x);
        let setback = if zero {
            0
        } else {
            i128::from((track.width / 2).max(1)).min(dx.abs())
        };
        let travel = (dx.abs() - setback + 1) / 2;
        if distance.signum() != normal_to_corner.signum() || distance.abs() < travel {
            return None;
        }
        // At most the original setback, so each coordinate is within the
        // original leg. Compute exact ends even for an odd native-unit span.
        let end = |p: Point| {
            let (x, y) = heading(corner, p);
            Point::new(
                (i128::from(corner.x) + x * setback) as i64,
                (i128::from(corner.y) + y * setback) as i64,
            )
        };
        Some(Self {
            distance: normal_to_corner.signum() * travel,
            ends: (end(a), end(b)),
        })
    }
}

/// Slide one centerline parallel to itself; fixed ends acquire 45-degree shoulders.
/// Adjacent shoulders shorten to zero and reverse when the moved line passes their anchor.
pub fn slide_vertices(
    state: &ProjectState,
    track_id: Id,
    segment_index: usize,
    offset: Point,
) -> Result<Vec<Point>, crate::EngineError> {
    slide_with_movable(
        state,
        track_id,
        segment_index,
        offset,
        &std::collections::HashSet::new(),
        false,
    )
}

pub(super) fn slide_with_movable(
    state: &ProjectState,
    track_id: Id,
    segment_index: usize,
    offset: Point,
    movable: &std::collections::HashSet<Id>,
    zero_miter: bool,
) -> Result<Vec<Point>, crate::EngineError> {
    use crate::EngineError::{InvalidGeometry, SlideBlocked, UnknownId};
    let track = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.id == track_id)
        .ok_or(UnknownId)?;
    let points = &track.vertices;
    let pair = points
        .windows(2)
        .nth(segment_index)
        .ok_or(InvalidGeometry)?;
    let direction = |a: Point, b: Point| {
        let x = i128::from(b.x) - i128::from(a.x);
        let y = i128::from(b.y) - i128::from(a.y);
        ((x != 0 || y != 0) && (x == 0 || y == 0 || x.abs() == y.abs()))
            .then_some((x.signum(), y.signum()))
    };
    let (a, b) = (pair[0], pair[1]);
    let (tx, ty) = direction(a, b).ok_or(SlideBlocked(
        "Only horizontal, vertical and 45-degree segments can slide",
    ))?;
    let distance = (i128::from(offset.y) * tx - i128::from(offset.x) * ty) / (tx * tx + ty * ty);
    let limit = MiterLimit::reached(track, segment_index, distance, zero_miter);
    let distance = limit.as_ref().map_or(distance, |limit| limit.distance);
    if distance == 0 {
        return Ok(points.clone());
    }
    let shifted = |p: Point, along: i128| -> Result<Point, crate::EngineError> {
        Ok(Point::new(
            (i128::from(p.x) - ty * distance + tx * along)
                .try_into()
                .map_err(|_| InvalidGeometry)?,
            (i128::from(p.y) + tx * distance + ty * along)
                .try_into()
                .map_err(|_| InvalidGeometry)?,
        ))
    };
    let intersection = |p: Point, neighbor: Point| -> Option<Point> {
        let (mut ux, mut uy) = direction(neighbor, p)?;
        let determinant = tx * uy - ty * ux;
        if determinant == 0 {
            return None;
        }
        // Intersect the moved line with the shoulder measured from its fixed end.
        let px = i128::from(p.x) - i128::from(neighbor.x);
        let py = i128::from(p.y) - i128::from(neighbor.y);
        let norm_squared = tx * tx + ty * ty;
        let gap = tx * py - ty * px + distance * norm_squared;
        if gap % determinant != 0 {
            return None;
        }
        let steps = gap / determinant;
        if steps < 0 {
            // Beyond the anchor, reflect the shoulder direction about the slid
            // line's tangent. Its forward run stays on the same side of the pad.
            let projection = 2 * (tx * ux + ty * uy) / norm_squared;
            (ux, uy) = (projection * tx - ux, projection * ty - uy);
        }
        Some(Point::new(
            (i128::from(neighbor.x) + steps.abs() * ux)
                .try_into()
                .ok()?,
            (i128::from(neighbor.y) + steps.abs() * uy)
                .try_into()
                .ok()?,
        ))
    };
    let left = segment_index
        .checked_sub(1)
        .and_then(|i| intersection(a, points[i]));
    let right = points
        .get(segment_index + 2)
        .and_then(|p| intersection(b, *p));
    let span = (i128::from(b.x) - i128::from(a.x))
        .abs()
        .max((i128::from(b.y) - i128::from(a.y)).abs());
    let outline: Vec<_> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    let rules = crate::checks::constraints(state);
    let shapes = copper(state);
    let region = Neighborhood {
        outline: &outline,
        rules: &rules,
        net: track.net_id,
        radius: track.width as f64 / 2.,
        others: shapes
            .iter()
            .filter(|s| {
                s.object_id != track_id
                    && (s.net_id == Some(track.net_id) || !movable.contains(&s.object_id))
                    && s.layers
                        & (if track.layer == Layer::TopCopper {
                            1
                        } else {
                            2
                        })
                        != 0
            })
            .collect(),
    };
    // Try following the adjacent bends first; if a bend is anchored at a branch,
    // a local dogleg may still permit the move without disconnecting that branch.
    let mut reason = "Slide would reverse the selected segment";
    let primary = limit.as_ref().map_or((left, right), |limit| {
        (Some(limit.ends.0), Some(limit.ends.1))
    });
    let fallback = limit.is_none().then_some((None, None));
    for (left, right) in std::iter::once(primary).chain(fallback) {
        let shoulders = i128::from(left.is_none()) + i128::from(right.is_none());
        let inset = if shoulders * distance.abs() < span {
            distance.abs()
        } else {
            0
        };
        let first = left.unwrap_or(shifted(a, inset)?);
        let last = right.unwrap_or(shifted(b, -inset)?);
        if !(limit.is_some() && first == last) && direction(first, last) != Some((tx, ty)) {
            continue;
        }
        let start = segment_index - usize::from(left.is_some());
        let end = segment_index + 1 + usize::from(right.is_some());
        let mut new = vec![points[start], first, last, points[end]];
        new.dedup();
        let clears_holes = state.pcb.board.mounting_holes.iter().all(|h| {
            new.windows(2).all(|p| {
                separation(
                    region.segment(p),
                    Shape::Circle(h.position.into(), h.diameter as f64 / 2.),
                ) >= rules.drill_copper_clearance as f64
            })
        });
        if !clears_holes {
            reason = "Mounting hole clearance";
        } else if let Some(conflict) = region.conflict(&points[start..=end], &new) {
            reason = conflict;
        } else {
            let mut result = points.clone();
            result.splice(start..=end, new);
            return Ok(result);
        }
    }
    Err(SlideBlocked(reason))
}
