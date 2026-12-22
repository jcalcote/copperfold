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
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Place {
        id: Id,
        position: Point,
        rotation: u16,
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
        rotation: u16,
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
        if d.drill == 0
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
    let f = s
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == c.footprint_id)?;
    let [a, b] = geometry::placed_footprint_corners(
        c,
        if f.details.courtyard.len() >= 3 {
            let q = &f.details.courtyard;
            q.iter().fold((q[0], q[0]), |(a, b), p| {
                (
                    Point::new(p.x.min(a.x), p.y.min(a.y)),
                    Point::new(p.x.max(b.x), p.y.max(b.y)),
                )
            })
        } else {
            geometry::footprint_bounds(f)
        },
    );
    Some([
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x), a.y.max(b.y)),
    ])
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
        .filter_map(|c| {
            let [a, b] = bounds(s, c)?;
            Some((c, Shape::Rect(a.into(), b.into())))
        })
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
    let src = channel(s, &a.members)?;
    let dst = channel(s, &b.members)?;
    if src.len() != dst.len() || a.members.iter().any(|id| b.members.contains(id)) {
        return Err(blocked("Choose two matching independent channels"));
    }
    let from = a.outline[0];
    let to = b.outline[0];
    let offset = |p: Point| Point::new(p.x - from.x + to.x, p.y - from.y + to.y);
    let mut nets = HashMap::new();
    let mut ids = b.members.clone();
    for (key, i) in src {
        let j = *dst.get(&key).ok_or(blocked("Different channel members"))?;
        let c = s.pcb.components.iter().find(|c| c.id == i).unwrap().clone();
        let d = s.pcb.components.iter_mut().find(|c| c.id == j).unwrap();
        if c.footprint_id != d.footprint_id {
            return Err(blocked("Different channel footprints"));
        }
        d.position = offset(c.position);
        d.rotation = c.rotation;
        d.bottom = c.bottom;
        if routing {
            for pad in s.pcb.pads.iter().filter(|p| p.component_id == i) {
                let other = s
                    .pcb
                    .pads
                    .iter()
                    .find(|p| p.component_id == j && p.footprint_pad_id == pad.footprint_pad_id)
                    .ok_or(blocked("Different pad maps"))?;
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
    }
    if !routing {
        return Ok(ids);
    }
    if nets.values().collect::<HashSet<_>>().len() != nets.len() {
        return Err(blocked("Ambiguous channel net merge"));
    }
    let poly = polygon(a);
    let target = polygon(b);
    let inside = |p: Point| geometry::inside_polygon(p.into(), &poly);
    let within = |p: Point| geometry::inside_polygon(p.into(), &target);
    let contained = |points: &[Point], w: i64, region: &[P]| {
        points.windows(2).all(|v| {
            let (ok, d) = board_distance(
                Shape::Capsule(v[0].into(), v[1].into(), w as f64 / 2.),
                region,
            );
            ok && d > 0.
        })
    };
    let mut tracks = vec![];
    let mut vias = vec![];
    for t in &s.pcb.tracks {
        if nets.values().any(|&n| t.net_id == n) && t.vertices.iter().any(|&p| within(p)) {
            return Err(blocked("Target already routed"));
        }
        if let Some(&n) = nets.get(&t.net_id)
            && t.vertices.iter().all(|&p| inside(p))
        {
            let mut copy = t.clone();
            copy.id = Id::new_v4();
            copy.net_id = n;
            copy.vertices = t.vertices.iter().copied().map(offset).collect();
            if !contained(&t.vertices, t.width, &poly)
                || !contained(&copy.vertices, t.width, &target)
            {
                return Err(blocked("Track crosses a room boundary"));
            }
            ids.push(copy.id);
            tracks.push(copy);
        }
    }
    for v in &s.pcb.vias {
        if nets.values().any(|&n| v.net_id == n) && within(v.position) {
            return Err(blocked("Target already routed"));
        }
        if let Some(&n) = nets.get(&v.net_id)
            && inside(v.position)
        {
            let mut copy = v.clone();
            copy.id = Id::new_v4();
            copy.net_id = n;
            copy.position = offset(v.position);
            if !board_distance(
                Shape::Circle(copy.position.into(), copy.diameter as f64 / 2.),
                &target,
            )
            .0 || !board_distance(
                Shape::Circle(v.position.into(), v.diameter as f64 / 2.),
                &poly,
            )
            .0
            {
                return Err(blocked("Via outside destination room"));
            }
            ids.push(copy.id);
            vias.push(copy);
        }
    }
    s.pcb.tracks.extend(tracks);
    s.pcb.vias.extend(vias);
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
            return Ok(changes);
        }
        Action::Place {
            id,
            position,
            rotation,
            bottom,
            push,
        } => {
            if !valid(*position) || !matches!(rotation, 0 | 90 | 180 | 270) {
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
                for j in 0..s.pcb.components.len() {
                    let other = &s.pcb.components[j];
                    if other.id == moved[i] || other.bottom != *bottom {
                        continue;
                    }
                    let [lo, hi] = bounds(s, other).ok_or(EngineError::UnknownId)?;
                    let x = [a.x - hi.x - gap, b.x - lo.x + gap];
                    let y = [a.y - hi.y - gap, b.y - lo.y + gap];
                    if x[0] >= 0 || x[1] <= 0 || y[0] >= 0 || y[1] <= 0 {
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
                || !matches!(rotation, 0 | 90 | 180 | 270)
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
                let region = polygon(&r);
                let nets: HashSet<_> = s
                    .pcb
                    .pads
                    .iter()
                    .filter(|p| members.contains(&p.component_id))
                    .filter_map(|p| p.net_id)
                    .collect();
                let inside = |p: Point| geometry::inside_polygon(p.into(), &region);
                for t in &mut s.pcb.tracks {
                    if nets.contains(&t.net_id) && t.vertices.iter().copied().all(inside) {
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
                    if nets.contains(&v.net_id) && inside(v.position) {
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
                c.rotation = (rotation + if *flip { 360 - c.rotation } else { c.rotation }) % 360;
            }
            moved
        }
        Action::Replicate {
            source,
            target,
            routing,
        } => replicate(s, &room(s, source)?, &room(s, target)?, *routing)?,
    };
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
