//! Transactional room and component edits. A room is not a net scope.
use crate::{
    EngineError,
    geometry::{self, P, Shape, board_distance, separation},
    route_nodes,
};
use eda_model::{
    BoardComponent, Id, Point, ProjectState,
    placement::{Plan, Room},
    stack::native_um,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
type Result<T> = std::result::Result<T, EngineError>;
fn blocked(msg: &'static str) -> EngineError {
    EngineError::SlideBlocked(msg)
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Destination {
    pub id: Id,
    pub position: Point,
    pub rotation: eda_model::Angle,
    pub bottom: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Reposition {
        destinations: Vec<Destination>,
    },
    Place {
        id: Id,
        position: Point,
        rotation: eda_model::Angle,
        bottom: bool,
        push: bool,
    },
    Fanout {
        pads: Vec<Id>,
        dx_um: i32,
        dy_um: i32,
        layer: eda_model::Layer,
        run_um: u32,
        horizontal: bool,
        #[serde(default)]
        exact_span: bool,
    },
    Thermal {
        pad: Id,
        rows: u8,
        columns: u8,
        pitch_um: u32,
    },
    Shield {
        track_id: Id,
        segment: usize,
        net: Id,
        offset_um: u32,
        pitch_um: u32,
        both: bool,
    },
    Configure {
        plan: Plan,
    },
    Transform {
        members: Vec<Id>,
        origin: Point,
        delta: Point,
        rotation: eda_model::Angle,
        flip: bool,
        #[serde(default)]
        room: Option<String>,
    },
    Replicate {
        source: String,
        target: String,
        routing: bool,
    },
}
fn valid(p: Point) -> bool {
    p.x.unsigned_abs() < 1 << 45 && p.y.unsigned_abs() < 1 << 45
}
fn unique(ids: &[Id], all: &HashSet<Id>) -> bool {
    ids.iter().all(|i| all.contains(i)) && ids.iter().collect::<HashSet<_>>().len() == ids.len()
}
fn verify(plan: &Plan, all: &HashSet<Id>) -> Result<()> {
    let mut names = HashSet::new();
    if !unique(&plan.locked, all)
        || !plan.required_bottom.keys().all(|i| all.contains(i))
        || !plan.heights_um.keys().all(|i| all.contains(i))
        || plan.rooms.iter().any(|r| {
            r.name.trim().is_empty()
                || !names.insert(&r.name)
                || !unique(&r.members, all)
                || r.outline.len() > 512
                || !r.outline.iter().copied().all(valid)
                || !crate::board_shape::valid_outline(&r.outline)
        })
    {
        return Err(blocked(
            "Check room names, simple boundaries and unique component IDs",
        ));
    }
    Ok(())
}
pub(crate) fn guard(old: &ProjectState, new: &mut ProjectState) -> Result<()> {
    if old.pcb.board.placement.empty() && new.pcb.board.placement.empty() {
        return Ok(());
    }
    let all: HashMap<_, _> = new.pcb.components.iter().map(|c| (c.id, c)).collect();
    for c in old
        .pcb
        .components
        .iter()
        .filter(|c| old.pcb.board.placement.locked.contains(&c.id))
    {
        if all.get(&c.id).is_none_or(|d| {
            (c.position, c.rotation, c.bottom) != (d.position, d.rotation, d.bottom)
        }) {
            return Err(blocked("Unlock the component before moving or removing it"));
        }
    }
    for r in &old.pcb.board.placement.rooms {
        let new_room = new
            .pcb
            .board
            .placement
            .rooms
            .iter()
            .find(|other| other.name == r.name);
        if r.locked && new_room.is_none_or(|other| other.outline != r.outline) {
            return Err(blocked(
                "Unlock room geometry before moving, renaming or removing it",
            ));
        }
        if r.members_locked
            && new_room.is_none_or(|other| other.outline == r.outline)
            && old
                .pcb
                .components
                .iter()
                .filter(|c| r.members.contains(&c.id))
                .any(|c| {
                    all.get(&c.id).is_some_and(|d| {
                        (c.position, c.rotation, c.bottom) != (d.position, d.rotation, d.bottom)
                    })
                })
        {
            return Err(blocked("Move the whole room or unlock its members first"));
        }
    }
    let ids = all.keys().copied().collect();
    new.pcb.board.placement.retain(&ids);
    let pads: HashSet<_> = new.pcb.pads.iter().map(|p| p.id).collect();
    new.pcb
        .board
        .placement
        .inner
        .retain(|i, _| pads.contains(i));
    verify_inner(new, &new.pcb.board.placement)?;
    verify(&new.pcb.board.placement, &ids)
}
fn verify_inner(s: &ProjectState, plan: &Plan) -> Result<()> {
    for (id, entries) in &plan.inner {
        let p = s
            .pcb
            .pads
            .iter()
            .find(|p| p.id == *id)
            .ok_or(EngineError::InvalidGeometry)?;
        let f = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.pads.iter().any(|d| d.id == p.footprint_pad_id))
            .ok_or(EngineError::InvalidGeometry)?;
        let d = f.pads.iter().find(|d| d.id == p.footprint_pad_id).unwrap();
        let mut mask = 0;
        if d.frame.offset != Point::default()
            || d.drill == 0
            || d.layer_mask != 3
            || d.shape != eda_model::PadShape::Circle
            || f.details.slots.iter().any(|slot| slot.pad == d.id)
        {
            return Err(blocked(
                "Inner land overrides require round plated pads without slots",
            ));
        }
        for &(l, v) in entries {
            if !matches!(l, eda_model::Layer::Inner(_))
                || s.pcb.board.mask() & l.bit() == 0
                || mask & l.bit() != 0
                || v > 100000
                || (v != 0 && native_um(v) <= d.drill)
            {
                return Err(blocked("Check inner foil and land diameter against drill"));
            }
            mask |= l.bit();
        }
    }
    Ok(())
}
pub(crate) fn bounds(s: &ProjectState, c: &BoardComponent) -> Option<[Point; 2]> {
    let (a, b) = body(s, c)?.bounds();
    Some([
        Point::new(a.x.floor() as i64, a.y.floor() as i64),
        Point::new(b.x.ceil() as i64, b.y.ceil() as i64),
    ])
}
pub(crate) fn body(s: &ProjectState, c: &BoardComponent) -> Option<Shape> {
    let f = s
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == c.footprint_id)?;
    let local = s.pcb.board.drawings.overrides.get(&c.id).map(|paths| {
        paths
            .iter()
            .filter(|d| d.layer == "F.CrtYd" && d.text.is_none())
            .flat_map(|d| d.points.iter().copied())
            .collect::<Vec<_>>()
    });
    let q = local.as_ref().unwrap_or(&f.details.courtyard);
    Some(geometry::placed_body(
        c,
        if q.len() >= 3 {
            q.iter().fold((q[0], q[0]), |(a, b), p| {
                (
                    Point::new(p.x.min(a.x), p.y.min(a.y)),
                    Point::new(p.x.max(b.x), p.y.max(b.y)),
                )
            })
        } else {
            geometry::footprint_bounds(f)
        },
    ))
}
pub fn enclose(s: &ProjectState, members: &[Id], margin: u32) -> Vec<Point> {
    let d = native_um(margin);
    let mut lo = Point::new(i64::MAX, i64::MAX);
    let mut hi = Point::new(i64::MIN, i64::MIN);
    for [a, b] in s
        .pcb
        .components
        .iter()
        .filter(|c| members.contains(&c.id))
        .filter_map(|c| bounds(s, c))
    {
        lo.x = lo.x.min(a.x - d);
        lo.y = lo.y.min(a.y - d);
        hi.x = hi.x.max(b.x + d);
        hi.y = hi.y.max(b.y + d);
    }
    if lo.x > hi.x {
        return vec![];
    }
    vec![lo, Point::new(hi.x, lo.y), hi, Point::new(lo.x, hi.y)]
}
fn polygon(r: &Room) -> Vec<P> {
    r.outline.iter().copied().map(Into::into).collect()
}
pub fn issues(s: &ProjectState) -> Vec<(Vec<Id>, String)> {
    let plan = &s.pcb.board.placement;
    let mut list = vec![];
    for c in &s.pcb.components {
        if let Some(&bottom) = plan.required_bottom.get(&c.id)
            && bottom != c.bottom
        {
            list.push((
                vec![c.id],
                format!(
                    "{} must be placed on the {} layer",
                    c.designator,
                    if bottom { "bottom" } else { "top" }
                ),
            ));
        }
    }
    if plan.rooms.is_empty() && plan.clearance_um == 0 {
        return list;
    }
    let shapes: Vec<_> = s
        .pcb
        .components
        .iter()
        .filter_map(|c| Some((c, body(s, c)?)))
        .collect();
    if plan.clearance_um > 0 {
        for (i, &(a, x)) in shapes.iter().enumerate() {
            for &(b, y) in &shapes[..i] {
                if a.bottom == b.bottom && separation(x, y) < native_um(plan.clearance_um) as f64 {
                    list.push((
                        vec![a.id, b.id],
                        format!(
                            "{} and {} require {} µm component clearance",
                            a.designator, b.designator, plan.clearance_um
                        ),
                    ));
                }
            }
        }
    }
    for r in &plan.rooms {
        let poly = polygon(r);
        for &(c, x) in &shapes {
            let member = r.members.contains(&c.id);
            let (inside, gap) = board_distance(x, &poly);
            let issue = if member && !r.placement_only && (!inside || gap <= 0.) {
                "outside or touching boundary"
            } else if !member && r.exclude_others && (inside || gap <= 0.) {
                "excluded component"
            } else if member && r.max_height_um > 0 {
                match plan.heights_um.get(&c.id) {
                    Some(h) if *h > r.max_height_um => "over height limit",
                    None | Some(0) => "height unknown",
                    _ => continue,
                }
            } else {
                continue;
            };
            list.push((
                vec![c.id],
                format!("{} · {} · {issue}", r.name, c.designator),
            ));
        }
    }
    list
}
// Derive ownership from actual copper contacts. Crossing branches and isolated
// same-net islands cannot safely be included or silently left behind.
fn owned_routes(s: &ProjectState, r: &Room) -> Result<HashSet<Id>> {
    let region = polygon(r);
    let pads: HashMap<_, _> = s
        .pcb
        .pads
        .iter()
        .filter(|p| r.members.contains(&p.component_id))
        .map(|p| (p.id, p.net_id))
        .collect();
    let routes: HashSet<_> = s
        .pcb
        .tracks
        .iter()
        .map(|t| t.id)
        .chain(s.pcb.vias.iter().map(|v| v.id))
        .collect();
    let mut owned = HashSet::new();
    let copper = geometry::copper(s);
    for c in copper.iter().filter(|c| {
        routes.contains(&c.object_id)
            || s.pcb
                .board
                .primitives
                .iter()
                .any(|p| p.id == c.object_id && p.stroke())
    }) {
        let (inside, gap) = board_distance(c.shape, &region);
        if (inside || gap <= 0.)
            && (!routes.contains(&c.object_id)
                || !pads.values().any(|n| n.is_some() && *n == c.net_id))
        {
            return Err(blocked("Unmapped or unsupported routing in source room"));
        }
    }
    for net in pads.values().filter_map(|n| *n).collect::<HashSet<_>>() {
        let shapes: Vec<_> = copper.iter().filter(|c| c.net_id == Some(net)).collect();
        let groups = geometry::copper_groups(&shapes);
        let roots: HashSet<_> = shapes
            .iter()
            .zip(&groups)
            .filter_map(|(c, i)| pads.contains_key(&c.object_id).then_some(*i))
            .collect();
        for (c, i) in shapes.into_iter().zip(groups) {
            if pads.contains_key(&c.object_id) {
                continue;
            }
            let (inside, gap) = board_distance(c.shape, &region);
            if roots.contains(&i) {
                if !inside || !routes.contains(&c.object_id) {
                    return Err(blocked(
                        "Member connects outside room or to unsupported copper",
                    ));
                }
                owned.insert(c.object_id);
            } else if (inside || gap <= 0.) && !s.pcb.pads.iter().any(|p| p.id == c.object_id) {
                return Err(blocked("Unrelated or crossing same-net routing in room"));
            }
        }
    }
    Ok(owned)
}
fn channel(s: &ProjectState, members: &[Id]) -> Result<HashMap<Id, Id>> {
    let mut map = HashMap::new();
    let mut instance = None;
    for c in s.pcb.components.iter().filter(|c| members.contains(&c.id)) {
        let Some((part, id, _)) = crate::channels::locate(&s.schematic, c.source_component_id)
        else {
            return Err(blocked("Select members of a repeated channel"));
        };
        if instance.replace(id).is_some_and(|old| old != id) || map.insert(part.id, c.id).is_some()
        {
            return Err(blocked("Room spans different channels"));
        }
    }
    Ok(map)
}
fn room(s: &ProjectState, name: &str) -> Result<Room> {
    s.pcb
        .board
        .placement
        .rooms
        .iter()
        .find(|r| r.name == name && !r.members.is_empty())
        .cloned()
        .ok_or(blocked("Choose a populated room"))
}
fn replicate(s: &mut ProjectState, a: &Room, b: &Room, routing: bool) -> Result<Vec<Id>> {
    // Unique foils make stack equality independent of checkbox order.
    verify_inner(s, &s.pcb.board.placement)?;
    let src = channel(s, &a.members)?;
    let dst = channel(s, &b.members)?;
    if src.len() != dst.len() || a.members.iter().any(|id| b.members.contains(id)) {
        return Err(blocked("Choose two matching independent channels"));
    }
    if b.locked
        || b.members_locked
        || b.members
            .iter()
            .any(|i| s.pcb.board.placement.locked.contains(i))
    {
        return Err(blocked("Unlock target room and members first"));
    }
    let owned = if routing {
        owned_routes(s, a)?
    } else {
        HashSet::new()
    };
    let from = a.outline[0];
    let to = b.outline[0];
    let offset = |p: Point| Point::new(p.x - from.x + to.x, p.y - from.y + to.y);
    let outline: Vec<_> = a.outline.iter().copied().map(offset).collect();
    let target: Vec<P> = outline.iter().copied().map(Into::into).collect();
    let prior = polygon(b);
    let source = polygon(a);
    if s.pcb.board.fixed_copper.iter().any(|f| {
        let ring = crate::fixed_copper::outline(f);
        [&source, &prior, &target]
            .into_iter()
            .any(|room| crate::fixed_copper::meets(&ring, std::slice::from_ref(room)))
    }) {
        return Err(blocked(
            "Fixed copper intersects a copy boundary or its interior",
        ));
    }
    let target_pads: HashSet<_> = s
        .pcb
        .pads
        .iter()
        .filter(|p| b.members.contains(&p.component_id))
        .map(|p| p.id)
        .collect();
    let copper = geometry::copper(s);
    for c in &copper {
        if target_pads.contains(&c.object_id) {
            continue;
        }
        if [&target, &prior].iter().any(|region| {
            let (inside, gap) = board_distance(c.shape, region);
            inside || gap <= 0.
        }) || copper.iter().any(|d| {
            target_pads.contains(&d.object_id)
                && d.layers & c.layers != 0
                && separation(c.shape, d.shape) <= 0.
        }) {
            return Err(blocked(
                "Destination already contains copper or attached routing",
            ));
        }
    }
    s.pcb
        .board
        .placement
        .rooms
        .iter_mut()
        .find(|r| r.name == b.name)
        .unwrap()
        .outline = outline;
    let mut nets = HashMap::new();
    let mut copies = HashMap::new();
    let mut ids = b.members.clone();
    for (key, i) in src {
        let j = *dst.get(&key).ok_or(blocked("Different channel members"))?;
        let c = s.pcb.components.iter().find(|c| c.id == i).unwrap().clone();
        let d = s.pcb.components.iter_mut().find(|c| c.id == j).unwrap();
        if c.source_component_id == d.source_component_id {
            return Err(blocked("Choose distinct occurrences of the channel"));
        }
        if c.footprint_id != d.footprint_id {
            return Err(blocked("Different channel footprints"));
        }
        d.position = offset(c.position);
        d.rotation = c.rotation;
        d.bottom = c.bottom;
        let f = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .ok_or(blocked("Missing footprint"))?;
        for id in [i, j] {
            let mut seen = HashSet::new();
            for p in s.pcb.pads.iter().filter(|p| p.component_id == id) {
                if !seen.insert(p.footprint_pad_id)
                    || !f
                        .pads
                        .iter()
                        .any(|d| d.id == p.footprint_pad_id && d.number == p.number)
                {
                    return Err(blocked("Mismatched footprint pad map"));
                }
            }
            if seen.len() != f.pads.len() {
                return Err(blocked("Incomplete footprint pad map"));
            }
        }
        for pad in s.pcb.pads.iter().filter(|p| p.component_id == i) {
            let other = s
                .pcb
                .pads
                .iter()
                .find(|p| p.component_id == j && p.footprint_pad_id == pad.footprint_pad_id)
                .ok_or(blocked("Different pad maps"))?;
            let inner = &s.pcb.board.placement.inner;
            let source = inner.get(&pad.id).map(Vec::as_slice).unwrap_or_default();
            let target = inner.get(&other.id).map(Vec::as_slice).unwrap_or_default();
            if source.len() != target.len() || !source.iter().all(|entry| target.contains(entry)) {
                return Err(blocked("Different inner pad stacks"));
            }
            copies.insert(pad.id, other.id);
            match (pad.net_id, other.net_id) {
                (None, None) => (),
                (Some(n), Some(m)) => {
                    if nets.insert(n, m).is_some_and(|x| x != m) {
                        return Err(blocked("Ambiguous channel net split"));
                    }
                }
                _ => return Err(blocked("Different net assignments")),
            }
        }
    }
    if nets.values().collect::<HashSet<_>>().len() != nets.len() {
        return Err(blocked("Ambiguous channel net merge"));
    }
    let tracks: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| owned.contains(&t.id))
        .map(|t| {
            let mut copy = t.clone();
            copy.id = Id::new_v4();
            copies.insert(t.id, copy.id);
            copy.net_id = nets[&t.net_id];
            copy.vertices = t.vertices.iter().copied().map(offset).collect();
            ids.push(copy.id);
            copy
        })
        .collect();
    let vias: Vec<_> = s
        .pcb
        .vias
        .iter()
        .filter(|v| owned.contains(&v.id))
        .map(|v| {
            let mut copy = v.clone();
            copy.id = Id::new_v4();
            copies.insert(v.id, copy.id);
            copy.net_id = nets[&v.net_id];
            copy.position = offset(v.position);
            ids.push(copy.id);
            copy
        })
        .collect();
    s.pcb.tracks.extend(tracks);
    s.pcb.vias.extend(vias);
    if routing {
        // Compare actual pad, track and via contacts after translation and remapping.
        let before = route_nodes::contacts(&copper, &copies.keys().copied().collect());
        let after =
            route_nodes::contacts(&geometry::copper(s), &copies.values().copied().collect());
        if before.len() != after.len()
            || before.into_iter().any(|(a, b)| {
                let (Some(&x), Some(&y)) = (copies.get(&a), copies.get(&b)) else {
                    return true;
                };
                !after.contains(&(x.min(y), x.max(y)))
            })
        {
            return Err(blocked("Copy would lose or add a channel contact"));
        }
    }
    Ok(ids)
}
pub fn preview(s: &ProjectState, action: &Action) -> Result<ProjectState> {
    let mut next = s.clone();
    apply(&mut next, action)?;
    Ok(next)
}
pub(crate) fn apply(s: &mut ProjectState, action: &Action) -> Result<Vec<Id>> {
    let all = s.pcb.components.iter().map(|c| c.id).collect();
    verify(&s.pcb.board.placement, &all)?;
    let before = s.clone();
    let mut ids = match action {
        Action::Fanout { .. } | Action::Thermal { .. } | Action::Shield { .. } => {
            crate::package_routes::generate(s, action)?
        }
        Action::Configure { plan } => {
            verify(plan, &all)?;
            verify_inner(s, plan)?;
            s.pcb.board.placement = plan.clone();
            let mut changes = vec![s.pcb.board.id];
            if before.pcb.board.placement.inner != plan.inner {
                changes.extend(
                    plan.inner
                        .keys()
                        .chain(before.pcb.board.placement.inner.keys())
                        .copied(),
                );
                route_nodes::validate(&before, s, &changes)?;
            }
            guard(&before, s)?;
            return Ok(changes);
        }
        Action::Reposition { destinations } => {
            let members: Vec<_> = destinations.iter().map(|d| d.id).collect();
            if members.is_empty() || !unique(&members, &all) {
                return Err(EngineError::InvalidGeometry);
            }
            // Replay the exact, guarded steps in order on an isolated snapshot.
            // No pushing neighbours, even when normal Move has Push enabled.
            let mut staged = before.clone();
            let mut changed = Vec::new();
            for d in destinations {
                changed.extend(apply(
                    &mut staged,
                    &Action::Place {
                        id: d.id,
                        position: d.position,
                        rotation: d.rotation,
                        bottom: d.bottom,
                        push: false,
                    },
                )?);
            }
            *s = staged;
            return Ok(changed);
        }
        Action::Place {
            id,
            position,
            rotation,
            bottom,
            push,
        } => {
            if !valid(*position) {
                return Err(EngineError::InvalidGeometry);
            }
            let c = s
                .pcb
                .components
                .iter_mut()
                .find(|c| c.id == *id)
                .ok_or(EngineError::UnknownId)?;
            c.position = *position;
            c.rotation = *rotation;
            c.bottom = *bottom;
            let mut moved = vec![*id];
            // Resolve the nearest separating translation along either axis.
            // Do not push a previously resolved package through another one.
            let gap = native_um(s.pcb.board.placement.clearance_um);
            let mut i = 0;
            while i < moved.len() {
                let c = s.pcb.components.iter().find(|c| c.id == moved[i]).unwrap();
                let [a, b] = bounds(s, c).ok_or(EngineError::UnknownId)?;
                let tilted = !c.rotation.cardinal();
                let moving = body(s, c).ok_or(EngineError::UnknownId)?;
                for j in 0..s.pcb.components.len() {
                    let other = &s.pcb.components[j];
                    if other.id == moved[i] || other.bottom != *bottom {
                        continue;
                    }
                    let [lo, hi] = bounds(s, other).ok_or(EngineError::UnknownId)?;
                    let x = [a.x - hi.x - gap, b.x - lo.x + gap];
                    let y = [a.y - hi.y - gap, b.y - lo.y + gap];
                    if x[0] >= 0
                        || x[1] <= 0
                        || y[0] >= 0
                        || y[1] <= 0
                        || ((tilted || !other.rotation.cardinal())
                            && separation(moving, body(s, other).unwrap()) > gap as f64)
                    {
                        continue;
                    }
                    if !push || moved.contains(&other.id) {
                        return Err(blocked("Component boundary collision"));
                    }
                    let dx = if x[0].abs() < x[1] { x[0] } else { x[1] };
                    let dy = if y[0].abs() < y[1] { y[0] } else { y[1] };
                    moved.push(other.id);
                    let pos = &mut s.pcb.components[j].position;
                    if dx.abs() < dy.abs() {
                        pos.x += dx
                    } else {
                        pos.y += dy
                    }
                }
                i += 1;
            }
            moved
        }
        Action::Transform {
            members,
            origin,
            delta,
            rotation,
            flip,
            room: name,
        } => {
            if members.is_empty()
                || !unique(members, &all)
                || !valid(*origin)
                || !valid(*delta)
                || (name.is_some() && !rotation.cardinal())
            {
                return Err(EngineError::InvalidGeometry);
            }
            let mut moved = members.clone();
            let move_point = |p: Point| {
                let q =
                    geometry::rotate(Point::new(p.x - origin.x, p.y - origin.y), *rotation, *flip);
                Point::new(q.x + origin.x + delta.x, q.y + origin.y + delta.y)
            };
            if let Some(name) = name {
                let r = room(s, name)?;
                if &r.members != members {
                    return Err(blocked("Select all room members"));
                }
                if r.locked {
                    return Err(blocked("Unlock room geometry first"));
                }
                let owned = owned_routes(s, &r)?;
                for t in &mut s.pcb.tracks {
                    if owned.contains(&t.id) {
                        if *flip || t.locked {
                            return Err(blocked(
                                "Unlock or unroute internal tracks before flipping a routed room",
                            ));
                        }
                        for p in &mut t.vertices {
                            *p = move_point(*p)
                        }
                        moved.push(t.id);
                    }
                }
                for v in &mut s.pcb.vias {
                    if owned.contains(&v.id) {
                        if *flip || v.locked {
                            return Err(blocked(
                                "Unlock or unroute internal vias before flipping a routed room",
                            ));
                        }
                        v.position = move_point(v.position);
                        moved.push(v.id);
                    }
                }
                s.pcb
                    .board
                    .placement
                    .rooms
                    .iter_mut()
                    .find(|r| &r.name == name)
                    .unwrap()
                    .outline = r.outline.into_iter().map(move_point).collect();
            }
            for c in s
                .pcb
                .components
                .iter_mut()
                .filter(|c| members.contains(&c.id))
            {
                c.position = move_point(c.position);
                c.bottom ^= *flip;
                c.rotation = *rotation + c.rotation.reflected(*flip);
            }
            moved
        }
        Action::Replicate {
            source,
            target,
            routing,
        } => replicate(s, &room(s, source)?, &room(s, target)?, *routing)?,
    };
    if matches!(action, Action::Replicate { .. }) && s.pcb == before.pcb {
        return Err(blocked("Destination already matches source"));
    }
    guard(&before, s)?;
    let previous = issues(&before);
    if issues(s).iter().any(|i| !previous.contains(i)) {
        return Err(blocked(
            "Check room boundary, component height or clearance",
        ));
    }
    ids.extend(
        s.pcb
            .pads
            .iter()
            .filter(|p| ids.contains(&p.component_id))
            .map(|p| p.id)
            .collect::<Vec<_>>(),
    );
    route_nodes::validate(&before, s, &ids)?;
    if matches!(
        action,
        Action::Fanout { .. }
            | Action::Shield { .. }
            | Action::Thermal { .. }
            | Action::Replicate { routing: true, .. }
    ) {
        let new_ids: HashSet<_> = ids.iter().copied().collect();
        if crate::checks::drc(s).iter().any(|f| {
            matches!(
                f.rule_id.as_str(),
                "DRC_TRACK_WIDTH"
                    | "DRC_TRACK_WIDTH_MAX"
                    | "DRC_HOLE_CLEARANCE"
                    | "DRC_ROUTING_VIA_STYLE"
                    | "DRC_ANNULAR_RING"
                    | "DRC_MIN_HOLE_SIZE"
                    | "DRC_MAX_HOLE_SIZE"
                    | "DRC_VIA_LAMINATION"
                    | "DRC_FABRICATION_SPAN"
                    | "DRC_DRILL_COPPER"
                    | "DRC_CLEARANCE"
                    | "DRC_POLYGON_CLEARANCE"
                    | "DRC_FOOTPRINT_KEEPOUT"
                    | "DRC_BOARD_KEEPOUT"
            ) && f.object_ids.iter().any(|i| new_ids.contains(i))
        }) {
            return Err(blocked(
                "Generated routing violates width, hole, clearance or keepout rules",
            ));
        }
    }
    ids.push(s.pcb.board.id);
    Ok(ids)
}
