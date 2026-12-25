//! Bounded octilinear detours. Work in a segment's own tangent/normal frame:
//! the same clearance envelope produces horizontal, vertical and diagonal slides.
use crate::geometry::{Copper, P, Shape, board_distance, copper, gap_position, separation};
use crate::{EngineError, checks};
use eda_model::{Id, Point, ProjectState, Track};

type Result<T> = std::result::Result<T, EngineError>;
const LIMIT: EngineError =
    EngineError::SlideBlocked("No clear 45-degree path within the routing search limit");

#[derive(Clone, Copy)]
struct Frame {
    a: Point,
    dx: i64,
    dy: i64,
    len: i64,
}

impl Frame {
    fn new(a: Point, b: Point) -> Result<Self> {
        let dx = b.x.checked_sub(a.x).ok_or(EngineError::InvalidGeometry)?;
        let dy = b.y.checked_sub(a.y).ok_or(EngineError::InvalidGeometry)?;
        let len = dx.unsigned_abs().max(dy.unsigned_abs());
        if len == 0
            || len > (i64::MAX / 16) as u64
            || (dx != 0 && dy != 0 && dx.unsigned_abs() != dy.unsigned_abs())
        {
            return Err(EngineError::SlideBlocked(
                "Hugging requires a horizontal, vertical or 45-degree segment",
            ));
        }
        Ok(Self {
            a,
            dx: dx.signum(),
            dy: dy.signum(),
            len: len as i64,
        })
    }

    fn project(self, p: P) -> (f64, f64) {
        let x = p.x - self.a.x as f64;
        let y = p.y - self.a.y as f64;
        let (dx, dy) = (self.dx as f64, self.dy as f64);
        let n = dx * dx + dy * dy;
        ((x * dx + y * dy) / n, (y * dx - x * dy) / n)
    }

    fn point(self, u: i64, v: i64) -> Result<Point> {
        let x = i128::from(self.a.x) + i128::from(self.dx) * i128::from(u)
            - i128::from(self.dy) * i128::from(v);
        let y = i128::from(self.a.y)
            + i128::from(self.dy) * i128::from(u)
            + i128::from(self.dx) * i128::from(v);
        Ok(Point::new(
            x.try_into().map_err(|_| EngineError::InvalidGeometry)?,
            y.try_into().map_err(|_| EngineError::InvalidGeometry)?,
        ))
    }
}

// A horizontal clearance limit over [lo, hi], with 45-degree approaches.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Bound {
    lo: i64,
    hi: i64,
    height: i64,
    floor: bool,
}

impl Bound {
    fn value(self, u: i64) -> i64 {
        let distance = (self.lo - u).max(u - self.hi).max(0);
        if self.floor {
            self.height - distance
        } else {
            self.height + distance
        }
    }
}

struct Obstacle {
    id: Id,
    shape: Shape,
    gap: f64,
    movable: bool,
}

impl Obstacle {
    fn limits(&self, f: Frame) -> [Bound; 2] {
        let (points, r) = match self.shape {
            Shape::Circle(a, r) => (vec![a], r),
            Shape::Capsule(a, b, r) => (vec![a, b], r),
            Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
                (vec![a, b, P { x: a.x, y: b.y }, P { x: b.x, y: a.y }], 0.)
            }
            Shape::Oriented(a, b, r, t) => {
                let center = self.shape.midpoint();
                let corners = [a.x + r, b.x - r]
                    .into_iter()
                    .flat_map(|x| [a.y + r, b.y - r].map(|y| P { x, y }.around(center, t)))
                    .collect();
                (corners, r)
            }
        };
        let margin = (r + self.gap) / ((f.dx * f.dx + f.dy * f.dy) as f64).sqrt() + 2.;
        let (mut left, mut right, mut bottom, mut top) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for p in points {
            let (u, v) = f.project(p);
            left = left.min(u);
            right = right.max(u);
            bottom = bottom.min(v);
            top = top.max(v);
        }
        // Only nearby obstacles can constrain a segment; bound distant coordinates
        // before doing integer line intersections.
        let native = |n: f64| n.clamp(-(i64::MAX as f64) / 8., (i64::MAX as f64) / 8.) as i64;
        let lower = Bound {
            lo: native((left - margin).floor()),
            hi: native((right + margin).ceil()),
            height: native((bottom - margin).floor()),
            floor: false,
        };
        [
            lower,
            Bound {
                height: native((top + margin).ceil()),
                floor: true,
                ..lower
            },
        ]
    }
    fn error(&self, segment: Shape) -> EngineError {
        EngineError::SlideObstruction {
            reason: "No clearance for the requested path",
            object_id: self.id,
            position: gap_position(segment, self.shape),
        }
    }
}

struct Scene {
    obstacles: Vec<Obstacle>,
    outline: Vec<P>,
    edge_gap: f64,
}

impl Scene {
    fn new(state: &ProjectState, track: &Track, push_vias: bool, ratio: f64) -> Self {
        let rules = checks::constraints(state);
        let rad = track.width as f64 / 2.;
        let layer = track.layer.bit();
        let movable: std::collections::HashSet<_> = state
            .pcb
            .tracks
            .iter()
            .filter(|t| !t.locked)
            .map(|t| t.id)
            .chain(
                state
                    .pcb
                    .vias
                    .iter()
                    .filter(|v| push_vias && crate::shove::vias::eligible(v))
                    .map(|v| v.id),
            )
            .collect();
        let mut obstacles = Vec::new();
        let moving = Copper {
            object_id: track.id,
            net_id: Some(track.net_id),
            layers: layer,
            shape: Shape::Circle(track.vertices[0].into(), rad),
            drill: None,
            clearance: 0,
        };
        for obstacle in copper(state) {
            let Copper {
                object_id,
                net_id,
                layers,
                shape,
                drill,
                clearance,
            } = obstacle;
            if object_id == track.id || net_id == Some(track.net_id) || layers & layer == 0 {
                continue;
            }
            obstacles.push(Obstacle {
                id: object_id,
                shape,
                gap: rad
                    + (1. + ratio)
                        * checks::physical::between(
                            &state.pcb,
                            &moving,
                            &obstacle,
                            rules.copper_clearance.max(clearance),
                        ) as f64,
                movable: movable.contains(&object_id),
            });
            if let Some((p, r)) = drill {
                obstacles.push(Obstacle {
                    id: object_id,
                    shape: Shape::Circle(p, r),
                    gap: rad + rules.drill_copper_clearance as f64,
                    movable: movable.contains(&object_id),
                });
            }
        }
        for f in state
            .pcb
            .board
            .fixed_copper
            .iter()
            .filter(|f| f.bit() == layer && f.net_id != Some(track.net_id))
        {
            for (&a, &b) in f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)) {
                obstacles.push(Obstacle {
                    id: f.id,
                    shape: Shape::Capsule(a.into(), b.into(), 0.),
                    gap: rad
                        + (1. + ratio)
                            * crate::checks::physical::gap(
                                &state.pcb,
                                Some(track.net_id),
                                f.net_id,
                                layer,
                                rules.copper_clearance,
                            )
                            .0 as f64,
                    movable: false,
                });
            }
        }
        for h in crate::geometry::bore_obstacles(state, rules.drill_copper_clearance) {
            obstacles.push(Obstacle {
                id: h.id,
                shape: h.shape,
                gap: rad + h.required as f64,
                movable: false,
            });
        }
        Self {
            obstacles,
            outline: state
                .pcb
                .board
                .outline
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
            edge_gap: rad + rules.board_edge_clearance as f64,
        }
    }
}

fn height(bounds: &[Bound], target: i64, u: i64) -> Option<i64> {
    let mut low = i64::MIN;
    let mut high = i64::MAX;
    for &b in bounds {
        if b.floor {
            low = low.max(b.value(u));
        } else {
            high = high.min(b.value(u));
        }
    }
    (low <= high).then(|| target.clamp(low, high))
}

// All envelope pieces have slope -1, 0 or +1. Evaluate their breakpoints
// and intersections rather than rasterizing the board on the visible snap grid.
fn profile(f: Frame, target: i64, bounds: &[Bound]) -> Result<Vec<Point>> {
    let mut events = vec![0, f.len];
    let mut lines = vec![(0, target.clamp(-f.len, f.len))];
    for b in bounds {
        let sign = if b.floor { 1 } else { -1 };
        lines.extend([
            (sign, b.height - sign * b.lo),
            (0, b.height),
            (-sign, b.height + sign * b.hi),
        ]);
        events.extend([b.lo, b.hi]);
    }
    for (i, &(s, a)) in lines.iter().enumerate() {
        for &(t, b) in &lines[..i] {
            if s != t {
                let x = (b - a).div_euclid(s - t);
                events.extend([x - 1, x, x + 1]);
            }
        }
    }
    events.retain(|&u| (0..=f.len).contains(&u));
    events.sort_unstable();
    events.dedup();
    let mut points: Vec<Point> = Vec::new();
    for u in events {
        let v = height(bounds, target, u).ok_or(LIMIT)?;
        let p = f.point(u, v)?;
        if let [.., a, b] = points.as_slice() {
            let dir = |a: Point, b: Point| (b.x.cmp(&a.x), b.y.cmp(&a.y));
            if dir(*a, *b) == dir(*b, p) {
                points.pop();
            }
        }
        points.push(p);
    }
    Ok(points)
}

fn at(frame: Frame, path: &[Point], u: f64) -> Option<f64> {
    path.windows(2).find_map(|p| {
        let (a, x) = frame.project(p[0].into());
        let (b, y) = frame.project(p[1].into());
        (a <= u && u <= b && a < b).then(|| x + (y - x) * (u - a) / (b - a))
    })
}

struct Search<'a> {
    scene: &'a Scene,
    frame: Frame,
    target: i64,
    old: Option<&'a [Point]>,
    grab: Option<i64>,
    fixed_only: bool,
    budget: usize,
}
impl Search<'_> {
    fn solve(&mut self) -> Result<Vec<Point>> {
        let mut bounds = Vec::new();
        for u in [0, self.frame.len] {
            for floor in [true, false] {
                bounds.push(Bound {
                    lo: u,
                    hi: u,
                    height: 0,
                    floor,
                });
            }
        }
        self.visit(&mut bounds)
    }
    fn visit(&mut self, bounds: &mut Vec<Bound>) -> Result<Vec<Point>> {
        self.budget = self.budget.checked_sub(1).ok_or(LIMIT)?;
        let f = self.frame;
        let path = profile(f, self.target, bounds)?;
        if let Some(u) = self.grab {
            let limit = u.min(f.len - u);
            if height(bounds, self.target, u) != Some(self.target.clamp(-limit, limit)) {
                return Err(LIMIT);
            }
        }
        for pair in path.windows(2) {
            let seg = Shape::Capsule(pair[0].into(), pair[1].into(), 0.);
            let (inside, d) = board_distance(seg, &self.scene.outline);
            if !inside || d < self.scene.edge_gap {
                return Err(EngineError::SlideBlocked("Board edge clearance"));
            }
        }
        for obs in &self.scene.obstacles {
            if self.fixed_only && obs.movable {
                continue;
            }
            let center = obs.shape.center();
            let (u, v) = f.project(center.into());
            let old_v = self.old.and_then(|p| at(f, p, u));
            // Do not jump over an obstacle when a pointer event spans several grids.
            let swept = old_v
                .zip(at(f, &path, u))
                .is_some_and(|(a, b)| (a - v) * (b - v) < 0.);
            let collision = path
                .windows(2)
                .map(|p| Shape::Capsule(p[0].into(), p[1].into(), 0.))
                .find(|&s| separation(s, obs.shape) < obs.gap);
            if collision.is_none() && !swept {
                continue;
            }
            let limits = obs.limits(f);
            let mut choices = limits.to_vec();
            if let Some(old) = old_v {
                choices.retain(|b| b.floor == (old > v));
            }
            choices.sort_by_key(|b| b.height.abs_diff(self.target));
            for mut bound in choices {
                // Once copper meets a fixed obstacle, keep the far part on that
                // shoulder. Only the portion toward the pickup needs to keep sliding.
                if let Some(grip) = self.grab
                    && ((bound.floor && bound.height <= 0) || (!bound.floor && bound.height >= 0))
                {
                    if grip > bound.hi {
                        bound.lo = bound.lo.min(0);
                    } else if grip < bound.lo {
                        bound.hi = bound.hi.max(f.len);
                    }
                }
                if bounds.len() >= 24 || self.budget == 0 {
                    break;
                }
                if bounds.contains(&bound) {
                    continue;
                }
                bounds.push(bound);
                let result = self.visit(bounds);
                bounds.pop();
                if result.is_ok() {
                    return result;
                }
            }
            return Err(obs.error(collision.unwrap_or(Shape::Circle(center.into(), 0.))));
        }
        Ok(path)
    }
}

pub(super) fn route(
    state: &ProjectState,
    track: &Track,
    fixed_only: bool,
    push_vias: bool,
) -> Result<Vec<Point>> {
    route_with_margin(state, track, fixed_only, push_vias, 0.)
}

// Keep the ordinary clearance solver authoritative. Try a larger envelope
// only on this run and back off if either bank or endpoint limits the gap.
pub(crate) fn center(s: &mut ProjectState, ids: &[Id], ratio: u8) {
    if ratio == 0 {
        return;
    }
    for i in 0..s.pcb.tracks.len() {
        let track = &s.pcb.tracks[i];
        if !ids.contains(&track.id) {
            continue;
        }
        let limit = i64::from(ratio.min(10)) * 1024;
        let mut candidate = None;
        let mut attempt = |units: i64| {
            let Ok(path) = route_with_margin(s, track, false, false, units as f64 / 1024.) else {
                return false;
            };
            candidate = Some(path);
            true
        };
        if !attempt(limit) {
            crate::neck::widest(0, limit - 1, attempt);
        }
        if let Some(path) = candidate
            && path != track.vertices
        {
            let mut trial = s.clone();
            trial.pcb.tracks[i].vertices = path;
            if crate::route_nodes::validate(s, &trial, &[track.id]).is_ok()
                && checks::physical::guard(&trial, &[track.id]).is_ok()
            {
                *s = trial
            }
        }
    }
}

fn route_with_margin(
    state: &ProjectState,
    track: &Track,
    fixed_only: bool,
    push_vias: bool,
    ratio: f64,
) -> Result<Vec<Point>> {
    let scene = Scene::new(state, track, push_vias, ratio);
    let mut path = vec![track.vertices[0]];
    for edge in track.vertices.windows(2) {
        let (a, b) = (edge[0], edge[1]);
        if a.x != b.x && a.y != b.y && a.x.abs_diff(b.x) != a.y.abs_diff(b.y) {
            // The octilinear detour solver cannot change the requested
            // bearing. Keep a clear direct leg and flag a blocked one.
            let segment = Shape::Capsule(a.into(), b.into(), 0.);
            let (inside, gap) = board_distance(segment, &scene.outline);
            if !inside || gap < scene.edge_gap {
                return Err(EngineError::SlideBlocked("Board edge clearance"));
            }
            if let Some(obstacle) = scene
                .obstacles
                .iter()
                .find(|o| !(fixed_only && o.movable) && separation(segment, o.shape) < o.gap)
            {
                return Err(obstacle.error(segment));
            }
            path.push(b);
            continue;
        }
        let frame = Frame::new(edge[0], edge[1])?;
        let points = Search {
            scene: &scene,
            frame,
            target: 0,
            old: (ratio > 0.).then_some(edge),
            grab: None,
            fixed_only,
            budget: 64,
        }
        .solve()?;
        path.extend_from_slice(&points[1..]);
    }
    Ok(path)
}

pub(super) struct SlideOptions {
    pub zero: bool,
    pub push_vias: bool,
    pub push_first: bool,
    pub allow_jump: bool,
}
pub(super) fn slide(
    state: &mut ProjectState,
    id: Id,
    index: usize,
    offset: Point,
    grab: Point,
    SlideOptions {
        zero,
        push_vias,
        push_first,
        allow_jump,
    }: SlideOptions,
) -> Result<Vec<Id>> {
    let track = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or(EngineError::UnknownId)?;
    let p = &track.vertices;
    let edge = p
        .get(index..)
        .and_then(|p| p.first_chunk::<2>())
        .ok_or(EngineError::InvalidGeometry)?;
    let local = Frame::new(edge[0], edge[1])?;
    let delta = (i128::from(local.dx) * i128::from(offset.y)
        - i128::from(local.dy) * i128::from(offset.x))
        / i128::from(local.dx * local.dx + local.dy * local.dy);
    if delta == 0 {
        return Ok(Vec::new());
    }
    let scene = Scene::new(state, track, push_vias, 0.);
    let mut span = index..=index + 1;
    let mut frame = local;
    // Re-grab a previously hugged span only if rebuilding its envelope exactly
    // reproduces the stored vertices. Never discard an unrelated hand-placed bend.
    if p.len() > 2
        && let Ok(full) = Frame::new(p[0], *p.last().unwrap())
        && (full.dx, full.dy) == (local.dx, local.dy)
    {
        let h = full.project(edge[0].into()).1.round() as i64;
        if [false, true].into_iter().any(|fixed_only| {
            Search {
                scene: &scene,
                frame: full,
                target: h,
                old: Some(p),
                grab: Some(
                    full.project(grab.into())
                        .0
                        .round()
                        .clamp(0., full.len as f64) as i64,
                ),
                fixed_only,
                budget: 64,
            }
            .solve()
            .is_ok_and(|v| v == *p)
        }) {
            frame = full;
            span = 0..=p.len() - 1;
        }
    }
    // Retain the ordinary corner, junction and miter behavior when the
    // selected segment can slide freely. Push may displace neighbors,
    // but only after checking for a previously hugged span above.
    if frame.a == local.a && frame.len == local.len {
        let mut trial = state.clone();
        if let Ok(changed) = crate::route_nodes::slide_tracks_with_miter(
            &mut trial, id, index, offset, true, zero, push_vias,
        ) && (push_first || changed.iter().all(|&other| other == id))
        {
            *state = trial;
            return Ok(changed);
        }
    }
    let old = &p[span.clone()];
    let original = frame.project(edge[0].into()).1.round() as i64;
    let target = (delta + i128::from(original))
        .try_into()
        .map_err(|_| EngineError::InvalidGeometry)?;
    let grab = frame
        .project(grab.into())
        .0
        .round()
        .clamp(0., frame.len as f64) as i64;
    let mut last_error = LIMIT;
    for fixed_only in [false, true] {
        let mut search = Search {
            scene: &scene,
            frame,
            target,
            old: Some(old),
            grab: Some(grab),
            fixed_only,
            budget: 64,
        };
        let width_step = (track.width / 2).max(1) as u64;
        let steps = if fixed_only {
            target.abs_diff(original).div_ceil(width_step).max(1)
        } else {
            1
        };
        if steps > 1024 {
            return Err(LIMIT);
        }
        let result = (|| {
            let mut trial = state.clone();
            let track_index = state
                .pcb
                .tracks
                .iter()
                .position(|t| t.id == id)
                .ok_or(EngineError::UnknownId)?;
            for i in 1..=steps {
                search.target = (i128::from(original)
                    + (i128::from(target) - i128::from(original)) * i128::from(i)
                        / i128::from(steps)) as i64;
                search.budget = 64;
                let vertices = search.solve()?;
                let t = &mut trial.pcb.tracks[track_index];
                t.vertices.clone_from(p);
                t.vertices.splice(span.clone(), vertices);
                if fixed_only {
                    crate::shove::settle_route(&mut trial, &[id], push_vias)?;
                }
            }
            let changed = crate::shove::Displaced::between(state, &trial).ids();
            crate::route_nodes::validate(state, &trial, &changed)?;
            Ok((trial, changed))
        })();
        match result {
            Ok((trial, changed)) => {
                *state = trial;
                return Ok(changed);
            }
            Err(e)
                if matches!(e, EngineError::SlideObstruction { .. })
                    || !matches!(last_error, EngineError::SlideObstruction { .. }) =>
            {
                last_error = e
            }
            Err(_) => {}
        }
    }
    // A shove samples the sweep so it cannot tunnel through a neighbor.
    // After both shove and hug fail, try one *landing* past a pad or via.
    // Keep all obstacles in the scene, including normally pushable ones.
    if allow_jump
        && crate::geometry::lands(state).iter().any(|land| {
            let (u, v) = frame.project(land.anchor().into());
            land.layers & track.layer.bit() != 0
                && land.net_id != Some(track.net_id)
                && at(frame, old, u).is_some_and(|y| (y - v) * (target as f64 - v) < 0.)
        })
    {
        let mut trial = state.clone();
        if let Ok(ids) = crate::route_nodes::slide_tracks_with_miter(
            &mut trial, id, index, offset, false, zero, false,
        ) && trial
            .pcb
            .tracks
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| at(frame, &t.vertices, grab as f64))
            .is_some_and(|h| (h - target as f64).abs() < 1.)
        {
            crate::route_nodes::validate(state, &trial, &ids)?;
            checks::physical::guard_sizes(state, &trial, false)?;
            *state = trial;
            return Ok(ids);
        }
    }
    // Preserve existing branch and miter handling for a normal unobstructed slide.
    crate::route_nodes::slide_tracks_with_miter(state, id, index, offset, true, zero, push_vias)
        .map_err(|_| last_error)
}
