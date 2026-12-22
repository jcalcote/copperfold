//! Translate a PCB footprint while reshaping the ends of physically attached tracks.
use crate::geometry::{
    Copper, P, Shape, board_distance, copper, copper_groups, separation, touches_other_net,
};
use crate::{EngineError, checks};
use eda_model::{Id, Point, ProjectState, Track};
use std::collections::{HashMap, HashSet};

fn translate(p: Point, delta: Point) -> Result<Point, EngineError> {
    Ok(Point::new(
        p.x.checked_add(delta.x)
            .ok_or(EngineError::InvalidGeometry)?,
        p.y.checked_add(delta.y)
            .ok_or(EngineError::InvalidGeometry)?,
    ))
}

fn layer(t: &Track) -> u64 {
    t.layer.bit()
}

fn stroke(t: &Track, pair: &[Point]) -> Copper {
    Copper {
        clearance: 0,
        object_id: t.id,
        net_id: Some(t.net_id),
        layers: layer(t),
        shape: Shape::Capsule(pair[0].into(), pair[1].into(), t.width as f64 / 2.),
        drill: None,
    }
}

fn paths_at_start(path: &[Point], moved: Point) -> Result<Vec<Vec<Point>>, EngineError> {
    let mut paths = Vec::new();
    // Retain the entry directions at both pads of a straight trace when there
    // is room for a 45-degree transition between the two parallel leads.
    if let &[old, far] = path {
        let [near_bend, far_bend] =
            crate::gloss::corners(moved, far).ok_or(EngineError::InvalidGeometry)?;
        let shift = Point::new((far_bend.x - moved.x) / 2, (far_bend.y - moved.y) / 2);
        if moved.x != far.x
            && moved.y != far.y
            && ((old.y == far.y && shift.x != 0) || (old.x == far.x && shift.y != 0))
        {
            paths.push(vec![
                moved,
                translate(moved, shift)?,
                translate(near_bend, shift)?,
                far,
            ]);
        }
    }
    // Prefer replacing the terminal segment. Keeping its old endpoint as a bend
    // also gives a stationary via or branch a chance to retain its contact.
    for anchor in [1, 0] {
        let end = path[anchor];
        let bends = crate::gloss::corners(moved, end).ok_or(EngineError::InvalidGeometry)?;
        for bend in bends {
            let mut next = vec![moved, bend];
            next.extend_from_slice(&path[anchor..]);
            next.dedup();
            // Editing back onto the original line can leave a redundant bend at
            // the join. Removing it must preserve the exact copper centerline.
            let mut i = 1;
            while i + 1 < next.len() {
                let (a, b, c) = (next[i - 1], next[i], next[i + 1]);
                let dx = i128::from(b.x) - i128::from(a.x);
                let dy = i128::from(b.y) - i128::from(a.y);
                let ex = i128::from(c.x) - i128::from(b.x);
                let ey = i128::from(c.y) - i128::from(b.y);
                if dx.signum() == ex.signum()
                    && dy.signum() == ey.signum()
                    && dx
                        .checked_mul(ey)
                        .is_some_and(|v| Some(v) == dy.checked_mul(ex))
                {
                    next.remove(i);
                } else {
                    i += 1;
                }
            }
            if next.len() >= 2 && !paths.contains(&next) {
                paths.push(next);
            }
        }
    }
    Ok(paths)
}

fn candidates(
    t: &Track,
    start: Option<Point>,
    end: Option<Point>,
    delta: Point,
) -> Result<Vec<Vec<Point>>, EngineError> {
    let mut result = Vec::new();
    let first = t.vertices[0];
    let last = *t.vertices.last().unwrap();
    if let (Some(a), Some(b)) = (start, end)
        && translate(first, delta)? == a
        && translate(last, delta)? == b
    {
        result.push(
            t.vertices
                .iter()
                .map(|&p| translate(p, delta))
                .collect::<Result<_, _>>()?,
        );
    }
    // Refit a previously bent run in one operation. The caller rejects
    // any candidate that would lose a contact, including a tee on the trunk.
    let a = start.unwrap_or(first);
    let b = end.unwrap_or(last);
    if t.vertices.len() > 2 && a != b {
        for corner in crate::gloss::corners(a, b).ok_or(EngineError::InvalidGeometry)? {
            let mut line = vec![a, corner, b];
            line.dedup();
            if !result.contains(&line) {
                result.push(line)
            }
        }
    }
    let starts = if let Some(moved) = start {
        paths_at_start(&t.vertices, moved)?
    } else {
        vec![t.vertices.clone()]
    };
    for mut path in starts {
        if let Some(moved) = end {
            path.reverse();
            for mut candidate in paths_at_start(&path, moved)? {
                candidate.reverse();
                if !result.contains(&candidate) {
                    result.push(candidate);
                }
            }
        } else {
            result.push(path);
        }
    }
    Ok(result)
}

// Check physical islands by stable object identity. A net can already have multiple
// islands, so comparing just the number of unrouted nets would miss broken branches.
fn islands(shapes: &[Copper], net: Id) -> Vec<Vec<Id>> {
    let members: Vec<_> = shapes.iter().filter(|c| c.net_id == Some(net)).collect();
    let mut groups = HashMap::<usize, Vec<Id>>::new();
    for (shape, group) in members.iter().zip(copper_groups(&members)) {
        groups.entry(group).or_default().push(shape.object_id);
    }
    let mut result: Vec<_> = groups.into_values().collect();
    for ids in &mut result {
        ids.sort_unstable();
        ids.dedup();
    }
    result.sort_unstable();
    result
}

pub fn drag_component(
    state: &mut ProjectState,
    component_id: Id,
    position: Point,
) -> Result<Vec<Id>, EngineError> {
    let idx = state
        .pcb
        .components
        .iter()
        .position(|c| c.id == component_id)
        .ok_or(EngineError::UnknownId)?;
    if state.pcb.board.placement.locked.contains(&component_id) {
        return Err(EngineError::ComponentDragBlocked("Component is locked"));
    }
    let old = state.pcb.components[idx].position;
    if position == old {
        return Ok(Vec::new());
    }
    let delta = Point::new(
        position
            .x
            .checked_sub(old.x)
            .ok_or(EngineError::InvalidGeometry)?,
        position
            .y
            .checked_sub(old.y)
            .ok_or(EngineError::InvalidGeometry)?,
    );
    let component = &state.pcb.components[idx];
    let mut centers = HashMap::new();
    if let Some(footprint) = state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == component.footprint_id)
    {
        for pad in &footprint.pads {
            let local = crate::geometry::rotate(pad.position, component.rotation, component.bottom);
            centers.insert(
                pad.id,
                (translate(old, local)?, translate(position, local)?),
            );
        }
    }
    let pad_ids: HashMap<_, _> = state
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == component_id)
        .map(|p| (p.id, p.footprint_pad_id))
        .collect();
    let before = copper(state);
    let pads: Vec<_> = before
        .iter()
        .filter(|p| pad_ids.contains_key(&p.object_id))
        .collect();
    let mut routes = Vec::new();
    for (i, t) in state.pcb.tracks.iter().enumerate() {
        let attached = |p: &Point, neighbor: &Point| -> Result<Option<Point>, EngineError> {
            let mut contacts = pads.iter().filter(|pad| {
                pad.net_id == Some(t.net_id)
                    && pad.layers & layer(t) != 0
                    && separation(pad.shape, Shape::Circle((*p).into(), t.width as f64 / 2.)) == 0.
            });
            let Some(pad) = contacts.next() else {
                return Ok(None);
            };
            // A terminal inside a single land, on its centerline, may still
            // stop at the previous footprint's pad center after an ECO.
            // Preserve deliberate off-axis and ambiguous contacts.
            if contacts.next().is_none()
                && let Some(&(from, to)) = centers.get(&pad_ids[&pad.object_id])
                && (*p == from
                    || (p.x == from.x && neighbor.x == p.x)
                    || (p.y == from.y && neighbor.y == p.y))
                && separation(pad.shape, Shape::Circle((*p).into(), 0.)) == 0.
            {
                return Ok(Some(to));
            }
            Ok(Some(translate(*p, delta)?))
        };
        if let [first, .., last] = t.vertices.as_slice() {
            let start = attached(first, &t.vertices[1])?;
            let end = attached(last, &t.vertices[t.vertices.len() - 2])?;
            if start.is_some() || end.is_some() {
                if t.locked {
                    return Err(EngineError::ComponentDragBlocked(
                        "Connected track is locked",
                    ));
                }
                routes.push((i, candidates(t, start, end, delta)?));
            }
        }
    }
    let edit_ids: HashSet<_> = routes
        .iter()
        .map(|(i, _)| state.pcb.tracks[*i].id)
        .collect();
    let mut trial = state.clone();
    trial.pcb.components[idx].position = position;
    let geometry = copper(&trial);
    let fixed: Vec<_> = geometry
        .iter()
        .copied()
        .filter(|c| !edit_ids.contains(&c.object_id))
        .collect();
    let rules = checks::constraints(state);
    let outline: Vec<P> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(Into::into)
        .collect();
    let holes = crate::geometry::bore_obstacles(&trial, rules.drill_copper_clearance);
    // A moving bore can approach stationary copper even when the pads stay clear.
    let moved: Vec<_> = holes
        .iter()
        .zip(crate::geometry::nonplated_holes(state))
        .filter_map(|(h, old)| (h.position != old.position).then_some(h))
        .collect();
    if moved.iter().any(|h| {
        fixed
            .iter()
            .any(|c| separation(c.shape, h.shape) < h.required as f64)
    }) {
        return Err(EngineError::ComponentDragBlocked("Mounting hole clearance"));
    }
    if !holes.is_empty() {
        for region in crate::artwork::placed(&trial)
            .regions
            .iter()
            .filter(|r| !r.legend && !r.points.is_empty())
        {
            let moving = region.id == component_id || pad_ids.contains_key(&region.id);
            if !moving && moved.is_empty() {
                continue;
            }
            let points: Vec<P> = region.points.iter().copied().map(Into::into).collect();
            let blocked =
                |h: &crate::geometry::Bore| region.distance(&points, h.shape) < h.required as f64;
            if (moving && holes.iter().any(blocked))
                || (!moving && moved.iter().copied().any(blocked))
            {
                return Err(EngineError::ComponentDragBlocked("Mounting hole clearance"));
            }
        }
    }
    let clear = |s: Copper| {
        let (inside, gap) = board_distance(s.shape, &outline);
        inside
            && gap >= rules.board_edge_clearance as f64
            && !crate::fixed_copper::obstructs(state, s, &rules)
            && holes
                .iter()
                .all(|h| separation(s.shape, h.shape) >= h.required as f64)
            && !fixed.iter().any(|&f| {
                touches_other_net(
                    s,
                    f,
                    crate::checks::physical::between(&state.pcb, &s, &f, rules.copper_clearance)
                        as f64,
                    rules.drill_copper_clearance as f64,
                )
            })
    };
    if !fixed
        .iter()
        .filter(|c| pad_ids.contains_key(&c.object_id))
        .all(|&p| clear(p))
    {
        return Err(EngineError::ComponentDragBlocked("pad clearance"));
    }
    let nets: HashSet<_> = pads.iter().filter_map(|p| p.net_id).collect();
    let reference: Vec<_> = nets
        .iter()
        .map(|&net| (net, islands(&before, net)))
        .collect();
    let attached = crate::fixed_copper::attached(state, &before);
    let mut options = Vec::new();
    for (i, paths) in &routes {
        let t = &trial.pcb.tracks[*i];
        let legal: Vec<_> = paths
            .iter()
            .filter_map(|path| {
                let strokes: Vec<_> = path.windows(2).map(|p| stroke(t, p)).collect();
                strokes.iter().all(|&s| clear(s)).then_some((path, strokes))
            })
            .collect();
        if legal.is_empty() {
            return Err(EngineError::ComponentDragBlocked(
                "attached track clearance",
            ));
        }
        options.push(legal);
    }
    // Several pads may move together. Try alternative 45-degree entries when
    // neighboring nets compete for the same space, without modifying the owner.
    let mut choice = vec![0; routes.len()];
    let mut depth = 0;
    let mut budget = routes.len() + 256;
    while budget > 0 {
        budget -= 1;
        if depth == routes.len() {
            for ((i, _), (&k, paths)) in routes.iter().zip(choice.iter().zip(&options)) {
                trial.pcb.tracks[*i].vertices.clone_from(paths[k].0);
            }
            let after = copper(&trial);
            if reference
                .iter()
                .all(|(net, groups)| islands(&after, *net) == *groups)
                && attached.is_subset(&crate::fixed_copper::attached(&trial, &after))
            {
                let mut changed = vec![component_id];
                changed.extend(routes.iter().map(|(i, _)| state.pcb.tracks[*i].id));
                crate::copper_lock::check(&state.pcb, &trial.pcb)?;
                if crate::route_nodes::validate(state, &trial, &changed[1..]).is_err() {
                    if depth == 0 {
                        return Err(EngineError::ComponentDragBlocked(
                            "attached track clearance",
                        ));
                    }
                    depth -= 1;
                    choice[depth] += 1;
                    continue;
                }
                *state = trial;
                return Ok(changed);
            }
        } else if choice[depth] < options[depth].len() {
            let current = &options[depth][choice[depth]].1;
            if (0..depth).all(|j| {
                options[j][choice[j]].1.iter().all(|&a| {
                    current.iter().all(|&b| {
                        !touches_other_net(
                            a,
                            b,
                            crate::checks::physical::between(
                                &state.pcb,
                                &a,
                                &b,
                                rules.copper_clearance,
                            ) as f64,
                            rules.drill_copper_clearance as f64,
                        )
                    })
                })
            }) {
                depth += 1;
            } else {
                choice[depth] += 1;
            }
            continue;
        } else {
            choice[depth] = 0;
        }
        if depth == 0 {
            break;
        }
        depth -= 1;
        choice[depth] += 1;
    }
    Err(EngineError::ComponentDragBlocked(
        "cannot preserve connected copper at this position",
    ))
}
