use super::*;
use crate::{
    geometry::{self, Copper},
    planning::Index,
};
use eda_model::{
    planning::{Kind, Matrix},
    stack::native_um as u,
};

fn matches(a: Kind, b: Kind) -> bool {
    a == Kind::Any || a == b
}
fn applies(s: &ProjectState, r: &Matrix, a: &Copper, b: &Copper, x: Kind, y: Kind) -> bool {
    let same = a.net_id.is_some() && a.net_id == b.net_id;
    r.same_net == same
        && r.layer.is_none_or(|l| l.bit() & a.layers & b.layers != 0)
        && r.net
            .is_none_or(|id| a.net_id == Some(id) || b.net_id == Some(id))
        && ((matches(r.first, x) && matches(r.second, y))
            || (matches(r.first, y) && matches(r.second, x)))
        && r.room.as_ref().is_none_or(|name| {
            s.pcb.board.placement.rooms.iter().any(|room| {
                if &room.name != name {
                    return false;
                }
                let p: Vec<_> = room.outline.iter().copied().map(P::from).collect();
                [a, b].iter().any(|c| {
                    let (inside, gap) = board_distance(c.shape, &p);
                    inside || gap == 0.
                })
            })
        })
}
pub(crate) fn via_gap(s: &ProjectState, a: &Copper, b: &Copper) -> i64 {
    let plan = &s.pcb.board.routing.planning;
    if plan.empty() {
        return 0;
    }
    let kind = match super::physical::kind(&s.pcb, b) {
        super::physical::PAD => Kind::Pad,
        super::physical::VIA => Kind::Via,
        _ => Kind::Track,
    };
    let gap = plan
        .matrix
        .iter()
        .find(|r| applies(s, r, a, b, Kind::Via, kind))
        .map_or(0, |r| u(r.gap_um));
    if kind == Kind::Pad && a.net_id == b.net_id && b.drill.is_none() {
        gap.max(u(plan.escape.via_distance_um))
    } else {
        gap
    }
}
pub fn inspect(s: &ProjectState, changed: Option<&HashSet<Id>>) -> Vec<Finding> {
    let p = &s.pcb;
    let plan = &p.board.routing.planning;
    if plan.empty() {
        return vec![];
    }
    let mut out = super::board_rules::angles(s, changed);
    super::board_rules::stubs(s, changed, None, &mut out);
    let dirty = |id| changed.is_none_or(|set| set.contains(&id));
    let mut flag = |ids: Vec<Id>, pos, msg: String| {
        if ids.iter().any(|&id| dirty(id)) {
            out.push(located(finding("DRC_ROUTING_PLAN", p.id, ids, msg), pos))
        }
    };
    let allowed = |net: &Id, l| {
        plan.nets
            .get(net)
            .is_none_or(|i| i.allowed.is_empty() || i.allowed.contains(&l))
    };
    for t in &p.tracks {
        if !allowed(&t.net_id, t.layer) {
            flag(
                vec![t.id],
                t.vertices[0],
                "Routing layer forbidden for this net".into(),
            )
        }
    }
    for o in &p.board.primitives {
        if o.routed
            && o.net_id.is_some_and(|id| {
                p.board
                    .layers()
                    .iter()
                    .any(|&l| o.layers() & l.bit() != 0 && !allowed(&id, l))
            })
        {
            flag(
                vec![o.id],
                o.points[0],
                "Routed primitive on forbidden layer".into(),
            )
        }
    }
    let esc = &plan.escape;
    if plan.matrix.is_empty() && esc == &Default::default() {
        return out;
    }
    let index = Index::new(copper(s));
    let mut kinds = HashMap::new();
    for v in &p.vias {
        kinds.insert(v.id, Kind::Via);
    }
    for pad in &p.pads {
        kinds.insert(pad.id, Kind::Pad);
    }
    for o in &p.board.primitives {
        use eda_model::primitive::Kind as K;
        kinds.insert(
            o.id,
            match o.kind {
                K::Pad => Kind::Pad,
                K::Via => Kind::Via,
                _ => Kind::Track,
            },
        );
    }
    let kind = |a: &Copper| kinds.get(&a.object_id).copied().unwrap_or(Kind::Track);
    let radius = u(plan
        .matrix
        .iter()
        .map(|r| r.gap_um)
        .max()
        .unwrap_or_default()
        .max(esc.via_distance_um));
    let mut seen = HashSet::new();
    for (j, a) in index
        .copper
        .iter()
        .enumerate()
        .filter(|(_, a)| dirty(a.object_id))
    {
        for k in index.query(a, radius) {
            if k < j && dirty(index.copper[k].object_id) {
                continue;
            }
            let b = &index.copper[k];
            let d = separation(a.shape, b.shape);
            let (x, y) = (kind(a), kind(b));
            let mut violation = None;
            if let Some((i, r)) = plan
                .matrix
                .iter()
                .enumerate()
                .find(|(_, r)| applies(s, r, a, b, x, y))
                && d < u(r.gap_um) as f64
                && !(r.same_net
                    && d == 0.
                    && !matches!((x,y),
                    (Kind::Via,Kind::Pad) if b.drill.is_none())
                    && !matches!((x,y),
                    (Kind::Pad,Kind::Via) if a.drill.is_none()))
            {
                violation = Some(format!("Clearance row {} requires {} µm", i + 1, r.gap_um))
            }
            if let Some(pad) = match (x, y) {
                (Kind::Via, Kind::Pad) => Some(b),
                (Kind::Pad, Kind::Via) => Some(a),
                _ => None,
            } && pad.drill.is_none()
                && ((esc.no_via_under_smd && d == 0.)
                    || (a.net_id == b.net_id && d < u(esc.via_distance_um) as f64))
            {
                violation = Some("Via too close to surface pad".into())
            }
            if let Some(msg) = violation
                && seen.insert((a.object_id.min(b.object_id), a.object_id.max(b.object_id)))
            {
                flag(
                    vec![a.object_id, b.object_id],
                    gap_position(a.shape, b.shape),
                    msg,
                )
            }
        }
    }
    // Splitting a change of width into separate track records must not reset the budget.
    let mut ends = HashMap::new();
    let key = |t: &eda_model::Track, p| (t.net_id, t.layer.bit(), p);
    if esc.neck_below_um > 0 || esc.first_bend_um > 0 {
        for t in &p.tracks {
            for q in [t.vertices[0], *t.vertices.last().unwrap()] {
                ends.entry(key(t, q)).or_insert_with(Vec::new).push(t);
            }
        }
    }
    if esc.neck_below_um > 0 {
        let mut visited = HashSet::new();
        for t in &p.tracks {
            if t.width >= u(esc.neck_below_um) || visited.contains(&t.id) {
                continue;
            }
            let mut queue = vec![t];
            let mut length = 0.;
            let mut ids = Vec::new();
            while let Some(t) = queue.pop() {
                if !visited.insert(t.id) {
                    continue;
                }
                ids.push(t.id);
                for v in t.vertices.windows(2) {
                    length += ((v[1].x - v[0].x) as f64).hypot((v[1].y - v[0].y) as f64);
                }
                for q in [t.vertices[0], *t.vertices.last().unwrap()] {
                    let adjacent = &ends[&key(t, q)];
                    if adjacent.len() == 2 {
                        queue.extend(
                            adjacent
                                .iter()
                                .copied()
                                .filter(|t| t.width < u(esc.neck_below_um)),
                        );
                    }
                }
            }
            if length > u(esc.max_neck_um) as f64 {
                flag(ids, t.vertices[0], "Narrow run exceeds length limit".into())
            }
        }
    }
    for t in &p.tracks {
        if !esc.axial && esc.first_bend_um == 0 {
            continue;
        }
        for rev in [false, true] {
            let pts = &t.vertices;
            let at = |i| pts[if rev { pts.len() - 1 - i } else { i }];
            let a = at(0);
            let b = at(1);
            let point = Shape::Circle(a.into(), 0.);
            for c in index.copper.iter().filter(|c| {
                kind(c) == Kind::Pad
                    && c.net_id == Some(t.net_id)
                    && c.drill.is_none()
                    && c.layers & t.layer.bit() != 0
                    && separation(c.shape, point) == 0.
            }) {
                if esc.axial && a.x != b.x && a.y != b.y {
                    flag(
                        vec![t.id, c.object_id],
                        a,
                        "Surface pad needs axial entry".into(),
                    )
                }
                if esc.first_bend_um == 0 {
                    continue;
                }
                // Follow the full exit through degree-two joins, including
                // records stored in reverse and changes of trace width.
                let mut ids = vec![c.object_id];
                let mut current = t;
                let mut reversed = rev;
                let mut v = a;
                'exit: loop {
                    ids.push(current.id);
                    let points = &current.vertices;
                    for j in 1..points.len() {
                        let w = points[if reversed { points.len() - 1 - j } else { j }];
                        if (b.x - a.x) as i128 * (w.y - v.y) as i128
                            != (b.y - a.y) as i128 * (w.x - v.x) as i128
                        {
                            if geometry::separation(c.shape, Shape::Circle(v.into(), 0.))
                                < u(esc.first_bend_um) as f64
                            {
                                flag(ids, v, "First bend too close to surface pad".into());
                            }
                            break 'exit;
                        }
                        v = w;
                    }
                    let adjacent = &ends[&key(t, v)];
                    if adjacent.len() != 2 {
                        break;
                    }
                    let Some(next) = adjacent.iter().find(|n| !ids.contains(&n.id)) else {
                        break;
                    };
                    current = next;
                    reversed = current.vertices[0] != v;
                }
            }
        }
    }
    out
}
