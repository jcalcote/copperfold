//! Optional board checks. Reuse the editor's split-at-junction centerline graph.
use super::*;
use crate::{geometry::Copper, unroute::Network};
use eda_model::{Point, stack::native_um};

pub(super) fn angles(s: &ProjectState, changed: Option<&HashSet<Id>>) -> Vec<Finding> {
    let p = &s.pcb;
    let Some(limit) = p.board.routing.planning.min_angle_deg else {
        return vec![];
    };
    let mut nets = HashMap::<_, Vec<_>>::new();
    for t in &p.tracks {
        nets.entry(t.net_id).or_default().push(t);
    }
    let mut out = vec![];
    for tracks in nets.values() {
        if changed.is_some_and(|c| !tracks.iter().any(|t| c.contains(&t.id))) {
            continue;
        }
        inspect_angles(tracks, limit, p.id, changed, &mut out);
    }
    out.sort_by_key(|f| f.position.map(|p| (p.x, p.y)));
    out
}

pub(super) fn batch(s: &ProjectState, shapes: &[Copper], out: &mut Vec<Finding>) {
    let p = &s.pcb;
    let plan = &p.board.routing.planning;
    if plan.check_unassigned {
        let tracks: HashSet<_> = p
            .tracks
            .iter()
            .map(|t| t.id)
            .chain(
                p.board
                    .primitives
                    .iter()
                    .filter(|o| o.stroke())
                    .map(|o| o.id),
            )
            .collect();
        let mut unassigned: HashMap<_, _> = p
            .pads
            .iter()
            .filter(|pad| pad.net_id.is_none())
            .map(|pad| (pad.id, pad))
            .collect();
        let index = crate::planning::Index::new(
            shapes
                .iter()
                .filter(|c| tracks.contains(&c.object_id))
                .copied()
                .collect(),
        );
        let mut positions = HashMap::new();
        for pad in shapes.iter().filter(|c| c.net_id.is_none()) {
            if !unassigned.contains_key(&pad.object_id) {
                continue;
            }
            positions.entry(pad.object_id).or_insert(pad.shape.center());
            if index.query(pad, 0).iter().any(|&i| {
                let track = &index.copper[i];
                track.layers & pad.layers != 0 && separation(track.shape, pad.shape) == 0.
            }) {
                unassigned.remove(&pad.object_id);
            }
        }
        for (id, pad) in unassigned {
            if let Some(&at) = positions.get(&id) {
                out.push(located(
                    finding(
                        "DRC_UNCONNECTED_PIN",
                        p.id,
                        vec![id, pad.component_id],
                        format!("Pad {} has no net or connecting track", pad.number),
                    ),
                    at,
                ));
            }
        }
    }
    if let Some(limit) = plan.max_plane_um {
        let nets: HashSet<_> = p.board.stack.iter().filter_map(|l| l.plane).collect();
        for net in nets {
            plane_paths(s, net, shapes, native_um(limit), out);
        }
    }
}

fn plane_paths(s: &ProjectState, net: Id, shapes: &[Copper], limit: i64, out: &mut Vec<Finding>) {
    let p = &s.pcb;
    let layers = p
        .board
        .stack
        .iter()
        .filter(|l| l.plane == Some(net))
        .fold(0, |m, l| m | l.layer.bit());
    let destinations: HashSet<_> = crate::pours::fill(s)
        .iter()
        .filter(|island| island.net == net && island.bit & layers != 0)
        .flat_map(|island| island.contacts.iter().copied())
        .collect();
    let pads: HashSet<_> = p
        .pads
        .iter()
        .filter(|c| c.net_id == Some(net))
        .map(|c| c.id)
        .collect();
    let holes: HashSet<_> = p
        .vias
        .iter()
        .filter(|v| v.net_id == net)
        .map(|v| v.id)
        .collect();
    let lands: Vec<_> = shapes
        .iter()
        .filter(|a| {
            a.net_id == Some(net) && (pads.contains(&a.object_id) || holes.contains(&a.object_id))
        })
        .collect();
    let tracks: Vec<_> = p.tracks.iter().filter(|t| t.net_id == net).collect();
    let graph = Network::build(&tracks, lands.iter().copied(), HashMap::new(), None);
    let mut reported = HashSet::new();
    for bit in [1, 2] {
        // Stop at the first drilled land in contact with a filled plane on this net.
        let mut distances = HashMap::<Point, f64>::new();
        let mut queue = std::collections::VecDeque::new();
        for a in &lands {
            if a.layers & bit != 0 && a.drill.is_some() && destinations.contains(&a.object_id) {
                let pos = a.shape.center();
                distances.insert(pos, 0.);
                queue.push_back(pos);
            }
        }
        while let Some(pos) = queue.pop_front() {
            for &i in graph.neighbors.get(&(pos, bit)).into_iter().flatten() {
                let [a, b] = graph.pieces[i].ends;
                let next = if a == pos { b } else { a };
                let d =
                    distances[&pos] + (a.x.abs_diff(b.x) as f64).hypot(a.y.abs_diff(b.y) as f64);
                if distances.get(&next).is_none_or(|old| d < *old) {
                    distances.insert(next, d);
                    queue.push_back(next);
                }
            }
        }
        for a in &lands {
            if a.layers & bit == 0
                || a.drill.is_some()
                || !pads.contains(&a.object_id)
                || !reported.insert(a.object_id)
            {
                continue;
            }
            let pos = a.shape.center();
            let f=match distances.get(&pos){
                Some(&d) if d>limit as f64=>measured_finding("DRC_SMD_TO_PLANE",p.id,vec![a.object_id],d,limit,"Surface pad exceeds the routed plane distance"),
                None=>finding("DRC_SMD_TO_PLANE",p.id,vec![a.object_id],"No verified centerline path to a plane-connected via or drilled pad on this side".into()),
                _=>continue
            };
            out.push(located(f, pos));
        }
    }
}

fn inspect_angles(
    tracks: &[&eda_model::Track],
    limit: u16,
    doc: Id,
    changed: Option<&HashSet<Id>>,
    out: &mut Vec<Finding>,
) {
    let graph = Network::build(tracks, std::iter::empty(), HashMap::new(), None);
    for (&(at, _), edges) in &graph.neighbors {
        let arm = |i: usize| {
            let e = &graph.pieces[i];
            let [a, b] = e.ends;
            let q = if a == at { b } else { a };
            (e.track, (q.x - at.x) as i128, (q.y - at.y) as i128)
        };
        for (i, &a) in edges.iter().enumerate() {
            let (first, x, y) = arm(a);
            for &b in &edges[..i] {
                let (second, u, v) = arm(b);
                // Coincident copper on the same ray has no angular corner.
                if x * v == y * u && x * u + y * v > 0 {
                    continue;
                }
                if changed.is_some_and(|c| !c.contains(&first) && !c.contains(&second)) {
                    continue;
                }
                let angle = ((x * v - y * u).abs() as f64)
                    .atan2((x * u + y * v) as f64)
                    .to_degrees();
                if angle + 1e-9 < f64::from(limit) {
                    let mut ids = vec![first, second];
                    ids.sort();
                    ids.dedup();
                    out.push(located(
                        finding(
                            "DRC_ACUTE_ANGLE",
                            doc,
                            ids,
                            format!("Track angle {angle:.2}° below {limit}°"),
                        ),
                        at,
                    ));
                }
            }
        }
    }
}
pub(super) fn preview(s: &ProjectState, t: eda_model::Track, limit: u16) -> bool {
    let mut tracks: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|r| r.layer == t.layer && r.net_id == t.net_id)
        .collect();
    tracks.push(&t);
    let mut out = vec![];
    inspect_angles(
        &tracks,
        limit,
        s.pcb.id,
        Some(&HashSet::from([t.id])),
        &mut out,
    );
    !out.is_empty()
}
