//! Edit contacts on existing tracks without splitting their persistent identities.
use crate::geometry::{Copper, Gap, P, Shape, copper, separation};
use crate::{EngineError, checks};
use eda_model::{Id, Layer, Point, ProjectState, Track};
use std::collections::HashSet;

type Result<T> = std::result::Result<T, EngineError>;
fn blocked(message: &'static str) -> EngineError {
    EngineError::SlideBlocked(message)
}

fn on_edge(p: Point, a: Point, b: Point) -> bool {
    if p.x < a.x.min(b.x) || p.x > a.x.max(b.x) || p.y < a.y.min(b.y) || p.y > a.y.max(b.y) {
        return false;
    }
    let dx = i128::from(b.x) - i128::from(a.x);
    let dy = i128::from(b.y) - i128::from(a.y);
    dx.checked_mul(i128::from(p.y) - i128::from(a.y))
        .is_some_and(|v| Some(v) == dy.checked_mul(i128::from(p.x) - i128::from(a.x)))
}

fn contains(t: &Track, p: Point) -> bool {
    t.vertices.windows(2).any(|s| on_edge(p, s[0], s[1]))
}

/// A branch has at least three arms on one layer and a real vertex at the contact.
pub fn is_route_junction(state: &ProjectState, net: Id, layer: Layer, point: Point) -> bool {
    let mut arms = HashSet::new();
    let mut vertex = false;
    for track in state
        .pcb
        .tracks
        .iter()
        .filter(|t| t.layer == layer && t.net_id == net)
    {
        for edge in track
            .vertices
            .windows(2)
            .filter(|s| on_edge(point, s[0], s[1]))
        {
            for &end in edge {
                if end == point {
                    vertex = true;
                } else {
                    arms.insert((end.x.cmp(&point.x), end.y.cmp(&point.y)));
                }
            }
        }
    }
    vertex && arms.len() >= 3
}

/// Return unit directions along the two perpendicular octilinear legs.
fn square_legs(track: &Track, index: usize) -> Option<[(i128, i128, i128); 2]> {
    let [left, origin, right] = *track
        .vertices
        .get(index.checked_sub(1)?..)?
        .first_chunk::<3>()?;
    let leg = |p: Point| {
        let x = i128::from(p.x) - i128::from(origin.x);
        let y = i128::from(p.y) - i128::from(origin.y);
        let length = x.abs().max(y.abs());
        (length > 0 && (x == 0 || y == 0 || x.abs() == y.abs())).then_some((
            x.signum(),
            y.signum(),
            length,
        ))
    };
    let [a, b] = [leg(left)?, leg(right)?];
    (a.0 * b.0 + a.1 * b.1 == 0).then_some([a, b])
}

pub fn is_square_corner(track: &Track, index: usize) -> bool {
    square_legs(track, index).is_some()
}

pub fn deform_corner(
    state: &mut ProjectState,
    id: Id,
    index: usize,
    offset: Point,
) -> Result<Vec<Id>> {
    let i = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.id == id)
        .ok_or(EngineError::UnknownId)?;
    let track = &state.pcb.tracks[i];
    let [a, b] = square_legs(track, index).ok_or(EngineError::InvalidGeometry)?;
    let p = track.vertices[index];
    if is_route_junction(state, track.net_id, track.layer, p) {
        return Err(blocked("Drag the junction to move attached branches"));
    }
    // Project the pointer onto the bisector so the new segment's midpoint
    // follows the drag. Keep its endpoints on the two original legs.
    let inset = ((i128::from(offset.x) * (a.0 + b.0) + i128::from(offset.y) * (a.1 + b.1))
        / (a.0 * a.0 + a.1 * a.1))
        .clamp(0, a.2.min(b.2));
    if inset == 0 {
        return Ok(vec![]);
    }
    let endpoint = |(x, y, _)| {
        Point::new(
            (i128::from(p.x) + x * inset) as i64,
            (i128::from(p.y) + y * inset) as i64,
        )
    };
    let mut trial = state.clone();
    let changed = &mut trial.pcb.tracks[i];
    changed
        .vertices
        .splice(index..=index, [endpoint(a), endpoint(b)]);
    changed.vertices.dedup();
    for other in state
        .pcb
        .tracks
        .iter()
        .filter(|t| t.id != id && t.net_id == track.net_id && t.layer == track.layer)
    {
        if other
            .vertices
            .iter()
            .any(|&pt| contains(track, pt) && !contains(changed, pt))
        {
            return Err(blocked("Corner would detach a track junction"));
        }
    }
    validate(state, &trial, &[id])?;
    *state = trial;
    Ok(vec![id])
}

pub(crate) fn contacts(shapes: &[Copper], changed: &HashSet<Id>) -> HashSet<(Id, Id)> {
    let mut result = HashSet::new();
    for a in shapes.iter().filter(|s| changed.contains(&s.object_id)) {
        for b in shapes.iter().filter(|b| {
            a.object_id != b.object_id && a.layers & b.layers != 0 && a.net_id == b.net_id
        }) {
            if separation(a.shape, b.shape) == 0. {
                result.insert((a.object_id.min(b.object_id), a.object_id.max(b.object_id)));
            }
        }
    }
    result
}

pub fn validate(original: &ProjectState, trial: &ProjectState, ids: &[Id]) -> Result<()> {
    validate_with(original, trial, ids, Gap::Native)
}
pub(crate) fn validate_with(
    original: &ProjectState,
    trial: &ProjectState,
    ids: &[Id],
    precision: Gap,
) -> Result<()> {
    crate::copper_lock::check(&original.pcb, &trial.pcb)?;
    let changed: HashSet<_> = ids.iter().copied().collect();
    let shapes = copper(trial);
    let rules = checks::constraints(trial);
    let outline: Vec<P> = trial
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(Into::into)
        .collect();
    if crate::keepout::violations(trial, &shapes)
        .iter()
        .any(|(_, id, _)| changed.contains(id))
    {
        return Err(blocked("PCB keepout"));
    }
    let holes = crate::geometry::bore_obstacles(trial, rules.drill_copper_clearance);
    let mut bores = shapes
        .iter()
        .filter(|s| changed.contains(&s.object_id))
        .filter_map(|s| s.drill.map(|(p, r)| (s.object_id, p, r)))
        .peekable();
    if bores.peek().is_some() {
        let art = crate::artwork::placed(trial);
        let gap = rules.hole_clearance.unwrap_or(0).max(1) as f64;
        for (id, p, r) in bores {
            let bore = art.bore(id, p, r);
            if shapes.iter().any(|s| {
                s.object_id != id
                    && s.drill
                        .is_some_and(|(p, r)| separation(bore, art.bore(s.object_id, p, r)) < gap)
            }) || holes.iter().any(|h| separation(bore, h.shape) < gap)
            {
                return Err(blocked("Drill-to-drill clearance"));
            }
        }
    }
    let joints = checks::line_joints(trial);
    for a in shapes.iter().filter(|s| changed.contains(&s.object_id)) {
        if !crate::board_shape::edge(trial, &outline, a.shape)
            .clears_with(rules.board_edge_clearance, precision)
        {
            return Err(blocked("Board edge clearance"));
        }
        if holes
            .iter()
            .any(|h| separation(a.shape, h.shape) < h.required as f64)
        {
            return Err(blocked("Mounting hole clearance"));
        }
        if crate::fixed_copper::obstructs_with(trial, *a, &rules, precision) {
            return Err(blocked("Fixed copper clearance"));
        }
        if shapes.iter().any(|&b| {
            !joints.contains(&(a.object_id, b.object_id))
                && precision.touches_other_net(
                    trial,
                    *a,
                    b,
                    rules.copper_clearance,
                    rules.drill_copper_clearance,
                )
        }) {
            return Err(blocked("Copper or drill clearance"));
        }
    }
    let before = copper(original);
    if !contacts(&before, &changed).is_subset(&contacts(&shapes, &changed))
        || !crate::fixed_copper::attached(original, &before)
            .is_subset(&crate::fixed_copper::attached(trial, &shapes))
    {
        return Err(blocked("Move would detach connected copper"));
    }
    Ok(())
}

// Replace just the local arms of this polyline. If the site moves along
// an unbroken trunk, its centerline already supplies the requested contact.
fn paths(track: &Track, old: Point, new: Point) -> Result<Vec<Vec<Point>>> {
    let v = &track.vertices;
    let index = v
        .windows(2)
        .position(|s| on_edge(old, s[0], s[1]))
        .ok_or(EngineError::InvalidGeometry)?;
    if old != v[index] && old != v[index + 1] && on_edge(new, v[index], v[index + 1]) {
        return Ok(vec![v.clone()]);
    }
    let left = if v[index] == old {
        index.checked_sub(1)
    } else {
        Some(index)
    };
    let right = if v[index + 1] == old {
        (index + 2 < v.len()).then_some(index + 2)
    } else {
        Some(index + 1)
    };
    let a = left.map_or(new, |i| v[i]);
    let b = right.map_or(new, |i| v[i]);
    let mut options = Vec::new();
    // Prefer the bend lying on the old arm, so the far end of a long
    // trace stays put when a via or junction moves by one grid step.
    let preferred = |start, end, anchor| -> Result<[Point; 2]> {
        let mut bends = crate::gloss::corners(start, end).ok_or(EngineError::InvalidGeometry)?;
        if on_edge(bends[1], anchor, old) && !on_edge(bends[0], anchor, old) {
            bends.swap(0, 1);
        }
        Ok(bends)
    };
    for l in preferred(a, new, a)? {
        for r in preferred(new, b, b)? {
            let mut path = Vec::new();
            if let Some(i) = left {
                path.extend_from_slice(&v[..=i]);
            }
            path.extend([l, new, r]);
            if let Some(i) = right {
                path.extend_from_slice(&v[i..]);
            }
            path.dedup();
            // Reject a fold back over the preceding segment. A straight
            // same-direction vertex stays available as a junction handle.
            if path.len() >= 2
                && !path
                    .windows(3)
                    .any(|s| on_edge(s[0], s[1], s[2]) || on_edge(s[2], s[0], s[1]))
                && !options.contains(&path)
            {
                options.push(path);
            }
        }
    }
    if options.is_empty() {
        return Err(blocked("No legal entry at this position"));
    }
    Ok(options)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Neighbors {
    pub push_obstacles: bool,
    pub push_vias: bool,
}

fn fit_arms(
    original: &ProjectState,
    trial: &mut ProjectState,
    moves: &[(usize, Point, Point)],
    mut changed: Vec<Id>,
    neighbors: Neighbors,
) -> Result<Vec<Id>> {
    let mut options = Vec::new();
    for &(i, old, new) in moves {
        let track = &trial.pcb.tracks[i];
        let paths = paths(track, old, new)?;
        if paths.len() == 1
            && paths[0] == original.pcb.tracks[i].vertices
            && track.vertices == paths[0]
        {
            continue;
        }
        changed.push(track.id);
        options.push((i, paths));
    }
    let mut last_error = blocked("No clear route at this position");
    // Fit the attached arms first. Only try moving a neighbor if both elbow
    // orders fail. Limit the second pass because each shove has its own search.
    for push in [false, true] {
        if push && !neighbors.push_obstacles {
            break;
        }
        let mut choice = vec![0; options.len()];
        for _ in 0..if push { 16 } else { 256 } {
            for ((i, paths), &k) in options.iter().zip(&choice) {
                trial.pcb.tracks[*i].vertices.clone_from(&paths[k]);
            }
            if push {
                let mut attempt = trial.clone();
                match crate::shove::settle_route(&mut attempt, &changed, neighbors.push_vias) {
                    Ok(moved) => {
                        let mut ids = changed.clone();
                        ids.extend(moved);
                        match validate(original, &attempt, &ids) {
                            Ok(()) => {
                                *trial = attempt;
                                return Ok(ids);
                            }
                            Err(e) => last_error = e,
                        }
                    }
                    Err(e) => last_error = e,
                }
            } else {
                match validate(original, trial, &changed) {
                    Ok(()) => return Ok(changed),
                    Err(e) => last_error = e,
                }
            }
            let Some(k) = (0..choice.len())
                .rev()
                .find(|&k| choice[k] + 1 < options[k].1.len())
            else {
                break;
            };
            choice[k] += 1;
            choice[k + 1..].fill(0);
        }
    }
    Err(last_error)
}

/// Move a free terminal with its routed arms. Validate all existing contacts
/// against the trial board before accepting even a single changed endpoint.
pub(crate) fn drag_pad(state: &mut ProjectState, id: Id, position: Point) -> Result<Vec<Id>> {
    let i = state
        .pcb
        .board
        .primitives
        .iter()
        .position(|p| p.id == id && p.kind == eda_model::primitive::Kind::Pad)
        .ok_or(EngineError::UnknownId)?;
    let pad = &state.pcb.board.primitives[i];
    if pad.locked {
        return Err(crate::copper_lock::LOCKED);
    }
    let start = pad.points[0];
    if position == start {
        return Ok(vec![]);
    }
    let mask = state.pcb.board.expand(pad.layers());
    let moves = state
        .pcb
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            Some(t.net_id) == pad.net_id && mask & t.layer.bit() != 0 && contains(t, start)
        })
        .map(|(i, _)| (i, start, position))
        .collect::<Vec<_>>();
    let mut trial = state.clone();
    trial.pcb.board.primitives[i].points[0] = position;
    if !trial.pcb.board.primitives[i].valid() {
        return Err(EngineError::InvalidGeometry);
    }
    let changed = fit_arms(state, &mut trial, &moves, vec![id], Neighbors::default())?;
    *state = trial;
    Ok(changed)
}

pub fn drag_via(state: &mut ProjectState, id: Id, position: Point) -> Result<Vec<Id>> {
    move_via(state, None, id, position, Neighbors::default())
}

pub(crate) fn push_via(
    state: &mut ProjectState,
    original: &ProjectState,
    id: Id,
    position: Point,
) -> Result<Vec<Id>> {
    move_via(state, Some(original), id, position, Neighbors::default())
}

pub(crate) fn move_via(
    state: &mut ProjectState,
    original: Option<&ProjectState>,
    id: Id,
    position: Point,
    neighbors: Neighbors,
) -> Result<Vec<Id>> {
    let i = state
        .pcb
        .vias
        .iter()
        .position(|v| v.id == id)
        .ok_or(EngineError::UnknownId)?;
    let via = &state.pcb.vias[i];
    if via.position == position {
        return Ok(vec![]);
    }
    if state.pcb.vias.iter().any(|v| {
        v.id != id
            && v.position == via.position
            && state.pcb.board.expand(v.layer_mask) & state.pcb.board.expand(via.layer_mask) != 0
    }) {
        return Err(blocked("Coincident vias must stay connected"));
    }
    // Sampling a slide must not turn each temporary bend into a fixed
    // waypoint. Refit from the pre-slide arms, validating against the
    // current board so other contacts and already pushed copper stay safe.
    let base = original
        .filter(|s| s.pcb.vias[i].position != via.position)
        .unwrap_or(state);
    let start = base.pcb.vias[i].position;
    if original.is_some()
        && crate::geometry::lands(state).iter().any(|s| {
            s.object_id != id
                && s.layers & state.pcb.board.expand(via.layer_mask) != 0
                && separation(Shape::Circle(via.position.into(), 0.), s.shape) == 0.
                && state.pcb.terminal_pad_ids().any(|id| id == s.object_id)
        })
    {
        return Err(blocked("Via in pad must stay connected"));
    }
    let moves = base
        .pcb
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.net_id == via.net_id
                && state.pcb.board.expand(via.layer_mask) & t.layer.bit() != 0
                && contains(t, start)
        })
        .map(|(i, _)| (i, start, position))
        .collect::<Vec<_>>();
    let mut trial = state.clone();
    if start != via.position {
        for &(idx, _, _) in &moves {
            trial.pcb.tracks[idx]
                .vertices
                .clone_from(&base.pcb.tracks[idx].vertices);
        }
    }
    trial.pcb.vias[i].position = position;
    let changed = fit_arms(state, &mut trial, &moves, vec![id], neighbors)?;
    *state = trial;
    Ok(changed)
}

pub fn drag_junction(
    state: &mut ProjectState,
    track_id: Id,
    old: Point,
    position: Point,
) -> Result<Vec<Id>> {
    move_junction(state, track_id, old, position, Neighbors::default())
}

pub(crate) fn move_junction(
    state: &mut ProjectState,
    track_id: Id,
    old: Point,
    position: Point,
    neighbors: Neighbors,
) -> Result<Vec<Id>> {
    let track = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.id == track_id)
        .ok_or(EngineError::UnknownId)?;
    if !contains(track, old) || !is_route_junction(state, track.net_id, track.layer, old) {
        return Err(blocked("No track junction here"));
    }
    if position == old {
        return Ok(vec![]);
    }
    let moves = state
        .pcb
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.net_id == track.net_id && t.layer == track.layer && contains(t, old))
        .map(|(i, _)| (i, old, position))
        .collect::<Vec<_>>();
    let mut trial = state.clone();
    let changed = fit_arms(state, &mut trial, &moves, vec![], neighbors)?;
    if !is_route_junction(&trial, track.net_id, track.layer, position) {
        return Err(blocked("Move would collapse the junction"));
    }
    *state = trial;
    Ok(changed)
}

/// Slide the trunk with the existing solver, then land each attached branch
/// on the displaced centerline. All coordinates come from the pre-drag state.
pub fn slide_tracks(
    state: &mut ProjectState,
    id: Id,
    index: usize,
    offset: Point,
    push: bool,
) -> Result<Vec<Id>> {
    slide_tracks_with_miter(state, id, index, offset, push, false, false)
}

pub(crate) fn slide_tracks_with_miter(
    state: &mut ProjectState,
    id: Id,
    index: usize,
    offset: Point,
    push: bool,
    zero_miter: bool,
    push_vias: bool,
) -> Result<Vec<Id>> {
    let trunk = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or(EngineError::UnknownId)?;
    let edge = trunk
        .vertices
        .windows(2)
        .nth(index)
        .ok_or(EngineError::InvalidGeometry)?;
    let dx = (i128::from(edge[1].x) - i128::from(edge[0].x)).signum();
    let dy = (i128::from(edge[1].y) - i128::from(edge[0].y)).signum();
    if dx == 0 && dy == 0 {
        return Err(EngineError::InvalidGeometry);
    }
    let normal = (i128::from(offset.y) * dx - i128::from(offset.x) * dy) / (dx * dx + dy * dy);
    let normal = crate::gloss::limited_distance(trunk, index, normal, zero_miter);
    if normal == 0 {
        return Ok(vec![]);
    }
    let mut moves = Vec::new();
    for (i, t) in state
        .pcb
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.id != id && t.layer == trunk.layer && t.net_id == trunk.net_id)
    {
        for p in [t.vertices.first(), t.vertices.last()]
            .into_iter()
            .flatten()
        {
            if Some(p) != trunk.vertices.first()
                && Some(p) != trunk.vertices.last()
                && on_edge(*p, edge[0], edge[1])
            {
                if moves.iter().any(|(idx, _, _)| *idx == i) {
                    return Err(blocked("Both branch ends are anchored to this segment"));
                }
                let shifted = Point::new(
                    (i128::from(p.x) - dy * normal)
                        .try_into()
                        .map_err(|_| EngineError::InvalidGeometry)?,
                    (i128::from(p.y) + dx * normal)
                        .try_into()
                        .map_err(|_| EngineError::InvalidGeometry)?,
                );
                moves.push((i, *p, shifted));
            }
        }
    }
    let slide = |state: &ProjectState| -> Result<crate::shove::Displaced> {
        if push {
            return crate::shove::push_slide_with_miter(
                state, id, index, offset, zero_miter, push_vias,
            );
        }
        let mut t = trunk.clone();
        t.vertices = crate::gloss::slide_with_movable(
            state,
            id,
            index,
            offset,
            &HashSet::new(),
            zero_miter,
        )?;
        Ok(crate::shove::Displaced {
            tracks: if t == *trunk { vec![] } else { vec![t] },
            ..Default::default()
        })
    };
    if moves.is_empty() {
        if trunk.locked {
            return Err(crate::copper_lock::LOCKED);
        }
        let edits = slide(state)?;
        let ids = edits.ids();
        edits.install(state);
        return Ok(ids);
    }
    let mut trial = state.clone();
    let branch_ids: HashSet<_> = moves
        .iter()
        .map(|(i, _, _)| state.pcb.tracks[*i].id)
        .collect();
    trial.pcb.tracks.retain(|t| !branch_ids.contains(&t.id));
    let edits = slide(&trial)?;
    let changed = edits.ids();
    if !edits
        .tracks
        .iter()
        .any(|t| t.id == id && moves.iter().all(|(_, _, new)| contains(t, *new)))
    {
        return Err(blocked("Junction would run past the end of the trunk"));
    }
    trial.pcb.tracks.clone_from(&state.pcb.tracks);
    edits.install(&mut trial);
    let changed = fit_arms(state, &mut trial, &moves, changed, Neighbors::default())?;
    *state = trial;
    Ok(changed)
}

/// Preserve all locked vias, otherwise the first persisted instance of each definition.
pub fn duplicate_vias(pcb: &eda_model::Pcb) -> Vec<&eda_model::Via> {
    let mut seen = HashSet::new();
    pcb.vias
        .iter()
        .filter(|v| v.locked)
        .chain(pcb.vias.iter().filter(|v| !v.locked))
        .filter(|v| {
            !seen.insert((
                v.net_id,
                v.position,
                v.diameter,
                v.drill,
                v.layer_mask,
                v.micro,
                v.tented,
                v.protection,
                v.testpoints,
            )) && !v.locked
        })
        .collect()
}
