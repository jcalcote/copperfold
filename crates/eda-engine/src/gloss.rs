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
    pcb: &'a eda_model::Pcb,
    layer: Layer,
    outline: &'a [P],
    rules: &'a RuleSettings,
    holes: &'a [crate::geometry::Bore],
    others: Vec<&'a Copper>,
    net: Id,
    radius: f64,
}

impl Neighborhood<'_> {
    fn segment(&self, pair: &[Point]) -> Shape {
        Shape::Capsule(pair[0].into(), pair[1].into(), self.radius)
    }

    fn conflict(&self, old: &[Point], replacement: &[Point]) -> Option<crate::EngineError> {
        use crate::EngineError::{SlideBlocked, SlideObstruction};
        let new: Vec<_> = replacement.windows(2).map(|p| self.segment(p)).collect();
        if self.holes.iter().any(|h| {
            new.iter()
                .any(|&s| separation(s, h.shape) < h.required as f64)
        }) {
            return Some(SlideBlocked("Mounting hole clearance"));
        }
        for item in self
            .pcb
            .board
            .fixed_copper
            .iter()
            .filter(|f| f.layer == self.layer)
        {
            let ring = crate::fixed_copper::outline(item);
            if item.net_id == Some(self.net) {
                if old
                    .windows(2)
                    .any(|pair| crate::fixed_copper::gap(&ring, self.segment(pair)) == 0.)
                    && !new
                        .iter()
                        .any(|&s| crate::fixed_copper::gap(&ring, s) == 0.)
                {
                    return Some(SlideBlocked("Move would detach fixed copper"));
                }
            } else if let Some(hit) = new.iter().find(|&&s| {
                crate::fixed_copper::gap(&ring, s)
                    < crate::checks::physical::gap(
                        self.pcb,
                        Some(self.net),
                        item.net_id,
                        self.layer.bit(),
                        self.rules.copper_clearance,
                    )
                    .0
                    .max(1) as f64
            }) {
                return Some(SlideObstruction {
                    reason: "Fixed copper clearance",
                    object_id: item.id,
                    position: hit.center(),
                });
            }
        }
        if new.iter().any(|&s| {
            let (inside, gap) = board_distance(s, self.outline);
            !inside || gap < self.rules.board_edge_clearance as f64
        }) {
            return Some(SlideBlocked("Board edge clearance"));
        }
        for other in &self.others {
            if other.net_id == Some(self.net) {
                if old
                    .windows(2)
                    .any(|p| separation(self.segment(p), other.shape) == 0.0)
                    && !new.iter().any(|&s| separation(s, other.shape) == 0.0)
                {
                    return Some(SlideBlocked("Slide would disconnect same-net copper"));
                }
            } else {
                for &s in &new {
                    if separation(s, other.shape)
                        < crate::checks::physical::gap(
                            self.pcb,
                            Some(self.net),
                            other.net_id,
                            self.layer.bit(),
                            self.rules.copper_clearance,
                        )
                        .0
                        .max(other.clearance) as f64
                    {
                        return Some(SlideObstruction {
                            reason: "Copper clearance to another net",
                            object_id: other.object_id,
                            position: crate::geometry::gap_position(s, other.shape),
                        });
                    }
                    if let Some((p, r)) = other.drill
                        && separation(s, Shape::Circle(p, r))
                            < self.rules.drill_copper_clearance as f64
                    {
                        return Some(SlideObstruction {
                            reason: "Drill-to-copper clearance",
                            object_id: other.object_id,
                            position: crate::geometry::gap_position(s, Shape::Circle(p, r)),
                        });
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
    selected(state, None)
}
pub(crate) fn selected(
    state: &mut ProjectState,
    ids: Option<&std::collections::HashSet<Id>>,
) -> Vec<Id> {
    effort(state, ids, 2)
}
pub(crate) fn effort(
    state: &mut ProjectState,
    ids: Option<&std::collections::HashSet<Id>>,
    level: u8,
) -> Vec<Id> {
    let rules = crate::checks::constraints(state);
    let holes = crate::geometry::bore_obstacles(state, rules.drill_copper_clearance);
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
            if ids.is_some_and(|ids| !ids.contains(&state.pcb.tracks[index].id))
                || state.pcb.tracks[index].locked
                || state.pcb.tracks[index].vertices.len() < 3
            {
                continue;
            }
            let shapes = copper(state);
            let track = &state.pcb.tracks[index];
            let mask = track.layer.bit();
            let region = Neighborhood {
                holes: &holes,
                pcb: &state.pcb,
                layer: track.layer,
                outline: &outline,
                rules: &rules,
                net: track.net_id,
                radius: track.width as f64 / 2.0,
                others: shapes
                    .iter()
                    .filter(|s| s.object_id != track.id && s.layers & mask != 0)
                    .collect(),
            };
            let mut vertices = track.vertices.clone();
            while region.simplify(&mut vertices) {
                progress = true;
                if !changed.contains(&track.id) {
                    changed.push(track.id);
                }
                if level == 1 {
                    break;
                }
            }
            state.pcb.tracks[index].vertices = vertices;
        }
        if !progress || level == 1 {
            return changed;
        }
    }
}

fn direction(a: Point, b: Point) -> Option<(i128, i128)> {
    let x = i128::from(b.x) - i128::from(a.x);
    let y = i128::from(b.y) - i128::from(a.y);
    ((x != 0 || y != 0) && (x == 0 || y == 0 || x.abs() == y.abs()))
        .then_some((x.signum(), y.signum()))
}

// Along-track motion at one end of a sliding segment. An existing leg follows
// its supporting line, reflecting at its anchor if the slide passes that point.
// A fixed terminal acquires a 45° leg. Distances are doubled here so half-grid
// intersections can be handled without rounding either connected leg.
#[derive(Clone, Copy)]
struct SlideEnd {
    point: Point,
    rate: i128,
    reflection: Option<i128>,
    follows_leg: bool,
}

impl SlideEnd {
    fn terminal(point: Point, rate: i128) -> Self {
        Self {
            point,
            rate,
            reflection: None,
            follows_leg: false,
        }
    }

    fn follow(mut self, neighbor: Option<&Point>, tangent: (i128, i128), sign: i128) -> Self {
        if let Some(&p) = neighbor
            && let Some((ux, uy)) = direction(p, self.point)
        {
            let (tx, ty) = tangent;
            let cross = tx * uy - ty * ux;
            if cross != 0 {
                self.follows_leg = true;
                self.rate = sign * (tx * ux + ty * uy) / cross;
                let x = i128::from(self.point.x) - i128::from(p.x);
                let y = i128::from(self.point.y) - i128::from(p.y);
                let at = -2 * sign * (tx * y - ty * x) / (tx * tx + ty * ty);
                self.reflection = (at > 0).then_some(at);
            }
        }
        self
    }

    fn along(self, travel: i128) -> i128 {
        let run = self
            .reflection
            .map_or(travel, |at| travel.min(at) - (travel - at).max(0));
        self.rate * run
    }

    fn position(self, tangent: (i128, i128), sign: i128, travel: i128) -> Option<Point> {
        let (tx, ty) = tangent;
        let along = self.along(travel);
        let x = tx * along - ty * sign * travel;
        let y = ty * along + tx * sign * travel;
        if x % 2 != 0 || y % 2 != 0 {
            return None;
        }
        Some(Point::new(
            (i128::from(self.point.x) + x / 2).try_into().ok()?,
            (i128::from(self.point.y) + y / 2).try_into().ok()?,
        ))
    }
}

struct SlideLine {
    tangent: (i128, i128),
    sign: i128,
    span: i128,
    ends: [SlideEnd; 2],
}

impl SlideLine {
    fn new(track: &Track, index: usize, sign: i128) -> Option<Self> {
        let points = &track.vertices;
        let [a, b] = *points.get(index..)?.first_chunk::<2>()?;
        let tangent = direction(a, b)?;
        let ends = [
            SlideEnd::terminal(a, 1).follow(
                index.checked_sub(1).map(|i| &points[i]),
                tangent,
                sign,
            ),
            SlideEnd::terminal(b, -1).follow(points.get(index + 2), tangent, sign),
        ];
        Some(Self {
            tangent,
            sign,
            span: i128::from(a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))),
            ends,
        })
    }

    fn positions(&self, travel: i128) -> Option<[Point; 2]> {
        Some([
            self.ends[0].position(self.tangent, self.sign, travel)?,
            self.ends[1].position(self.tangent, self.sign, travel)?,
        ])
    }

    // Find the first point along the gesture where the directed span reaches
    // its minimum. Between anchor crossings both endpoints move linearly.
    fn limit(&self, travel: i128, width: i64, zero: bool) -> Option<i128> {
        let (tx, ty) = self.tangent;
        let width = i128::from(width);
        let minimum = if zero {
            0
        } else if tx == 0 || ty == 0 {
            (width * width / 2).isqrt().max(1)
        } else {
            (width / 2).max(1)
        };
        let floor = 2 * self.span.min(minimum);
        let [left, right] = self.ends;
        let mut stops = [
            left.reflection.unwrap_or(travel).min(travel),
            right.reflection.unwrap_or(travel).min(travel),
            travel,
        ];
        stops.sort_unstable();
        let mut start = 0;
        let mut first_span = 2 * self.span;
        for end in stops {
            let last_span = 2 * self.span + right.along(end) - left.along(end);
            if last_span < first_span && last_span <= floor {
                let closing_rate = (first_span - last_span) / (end - start);
                let at = start + (first_span - floor) / closing_rate;
                // Two diagonal legs can intersect at a half-native coordinate.
                // Retain the last representable sliver in that case.
                return Some(if at % 2 != 0 && self.positions(at).is_none() {
                    at - 1
                } else {
                    at
                });
            }
            start = end;
            first_span = last_span;
        }
        None
    }
}

pub(super) fn limited_distance(track: &Track, index: usize, distance: i128, zero: bool) -> i128 {
    SlideLine::new(track, index, distance.signum())
        .and_then(|line| line.limit(distance.abs() * 2, track.width, zero))
        .map_or(distance, |travel| distance.signum() * ((travel + 1) / 2))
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
    let (a, b) = (pair[0], pair[1]);
    let (tx, ty) = direction(a, b).ok_or(SlideBlocked(
        "Only horizontal, vertical and 45-degree segments can slide",
    ))?;
    let distance = (i128::from(offset.y) * tx - i128::from(offset.x) * ty) / (tx * tx + ty * ty);
    if distance == 0 {
        return Ok(points.clone());
    }
    let line = SlideLine::new(track, segment_index, distance.signum()).ok_or(InvalidGeometry)?;
    let requested = distance.abs() * 2;
    let limit = line.limit(requested, track.width, zero_miter);
    let travel = limit.unwrap_or(requested);
    if travel == 0 {
        return Ok(points.clone());
    }
    let outline: Vec<_> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    let rules = crate::checks::constraints(state);
    let holes = crate::geometry::bore_obstacles(state, rules.drill_copper_clearance);
    let shapes = copper(state);
    let region = Neighborhood {
        holes: &holes,
        pcb: &state.pcb,
        layer: track.layer,
        outline: &outline,
        rules: &rules,
        net: track.net_id,
        radius: track.width as f64 / 2.,
        others: shapes
            .iter()
            .filter(|s| {
                s.object_id != track_id
                    && (s.net_id == Some(track.net_id) || !movable.contains(&s.object_id))
                    && s.layers & (track.layer.bit()) != 0
            })
            .collect(),
    };
    // Try following the adjacent bends first; if a bend is anchored at a branch,
    // a local dogleg may still permit the move without disconnecting that branch.
    let mut reason = SlideBlocked("Slide would reverse the selected segment");
    let local = [SlideEnd::terminal(a, 1), SlideEnd::terminal(b, -1)];
    let fallback =
        (limit.is_none() && line.ends.iter().any(|end| end.follows_leg)).then_some(local);

    for ends in std::iter::once(line.ends).chain(fallback) {
        let candidate = SlideLine { ends, ..line };
        // A branch can require a dogleg instead of following its existing
        // neighbor. Its endpoints obey exactly the same minimum-span rule.
        let candidate_travel = candidate
            .limit(travel, track.width, zero_miter)
            .unwrap_or(travel);
        if candidate_travel != travel {
            continue;
        }
        let [first, last] = candidate.positions(travel).ok_or(InvalidGeometry)?;
        if first != last && direction(first, last) != Some((tx, ty)) {
            continue;
        }
        let start = segment_index - usize::from(ends[0].follows_leg);
        let end = segment_index + 1 + usize::from(ends[1].follows_leg);
        let mut new = vec![points[start], first, last, points[end]];
        new.dedup();
        if let Some(conflict) = region.conflict(&points[start..=end], &new) {
            reason = conflict;
        } else {
            let mut result = points.clone();
            result.splice(start..=end, new);
            return Ok(result);
        }
    }
    Err(reason)
}
