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
    if plan.check_thermals
        || p.board
            .pours
            .polygons
            .iter()
            .any(|z| !z.shelved && z.links_enabled())
    {
        for (polygon, id, pos, count, expected) in crate::pours::interrupted(s) {
            let hatch = p
                .board
                .pours
                .polygons
                .iter()
                .any(|z| z.id == polygon && z.links_enabled());
            let (rule, message) = if expected == 0 {
                (
                    "DRC_HATCH_CONNECTION",
                    "No local connection to the retained hatch pattern".into(),
                )
            } else if hatch {
                (
                    "DRC_HATCH_RELIEF",
                    format!("Only {count} of {expected} thermal spokes reach the hatch band"),
                )
            } else {
                (
                    "DRC_THERMAL_SPOKES",
                    format!("Only {count} of {expected} thermal spoke centerlines reach the pour"),
                )
            };
            out.push(located(
                finding(rule, p.id, vec![polygon, id], message),
                pos,
            ));
        }
    }
    if plan.check_apertures {
        super::surface::process(s, shapes, out);
    }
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
            positions.entry(pad.object_id).or_insert(pad.anchor());
            if index.query(pad, 0).iter().any(|&i| {
                let track = &index.copper[i];
                track.layers & pad.layers != 0 && separation(track.shape, pad.shape) == 0.
            }) {
                unassigned.remove(&pad.object_id);
            }
        }
        if !unassigned.is_empty() && crate::artwork::has_extensions(s) {
            let pins: Vec<_> = shapes
                .iter()
                .filter(|c| unassigned.contains_key(&c.object_id))
                .collect();
            for extension in crate::artwork::extensions(s, &pins) {
                if index.copper.iter().any(|track| {
                    track.layers & extension.bit != 0
                        && crate::pours::touches(track.shape, std::slice::from_ref(&extension.ring))
                }) {
                    unassigned.remove(&extension.pad);
                }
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

// Network splits at authored vertices and land centers. Add only proper
// intersections of those pieces here, without snapping or editing the tracks.
// Keep both fractional parameters so a plane path can turn at a sub-grid X.
fn crossings(
    graph: &Network,
    changed: Option<&HashSet<Id>>,
    mut visit: impl FnMut(usize, usize, f64, f64),
) {
    let index = crate::planning::Index::new(
        graph
            .pieces
            .iter()
            .enumerate()
            .map(|(i, e)| Copper {
                // The index skips self hits. Distinct pieces of the same polyline can cross.
                object_id: Id::from_u128(i as u128),
                net_id: None,
                layers: e.layer.bit(),
                shape: Shape::Capsule(e.ends[0].into(), e.ends[1].into(), 0.),
                clearance: 0,
                drill: None,
            })
            .collect(),
    );
    let dirty = |i: usize| changed.is_none_or(|set| set.contains(&graph.pieces[i].track));
    let delta = |a: Point, b: Point| (i128::from(b.x - a.x), i128::from(b.y - a.y));
    let cross = |(x, y): (i128, i128), (u, v): (i128, i128)| x * v - y * u;
    for (i, c) in index.copper.iter().enumerate() {
        if !dirty(i) {
            continue;
        }
        let [a, b] = graph.pieces[i].ends;
        let ab = delta(a, b);
        for j in index.query(c, 0) {
            if j < i && dirty(j) {
                continue;
            }
            let [p, q] = graph.pieces[j].ends;
            let pq = delta(p, q);
            let det = cross(ab, pq);
            if det == 0 {
                continue;
            }
            let ap = delta(a, p);
            let t = cross(ap, pq) * det.signum();
            let u = cross(ap, ab) * det.signum();
            let d = det.abs();
            if t > 0 && t < d && u > 0 && u < d {
                visit(i, j, t as f64 / d as f64, u as f64 / d as f64);
            }
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Site {
    Vertex(Point, u64),
    Crossing(usize),
}

fn plane_graph(graph: &Network) -> HashMap<Site, Vec<(Site, f64)>> {
    let mut cuts = vec![Vec::new(); graph.pieces.len()];
    let mut next = 0;
    crossings(graph, None, |i, j, t, u| {
        let site = Site::Crossing(next);
        next += 1;
        cuts[i].push((t, site));
        cuts[j].push((u, site));
    });
    let mut edges = HashMap::<_, Vec<_>>::new();
    for (e, mut cuts) in graph.pieces.iter().zip(cuts) {
        let [a, b] = e.ends;
        let length = (a.x.abs_diff(b.x) as f64).hypot(a.y.abs_diff(b.y) as f64);
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        cuts.push((1., Site::Vertex(b, e.layer.bit())));
        let mut last = (0., Site::Vertex(a, e.layer.bit()));
        for (t, site) in cuts {
            let d = length * (t - last.0);
            edges.entry(site).or_default().push((last.1, d));
            edges.entry(last.1).or_default().push((site, d));
            last = (t, site);
        }
    }
    edges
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
    let pads: HashSet<_> = p.terminal_pad_ids().collect();
    let holes: HashSet<_> = p.via_ids().collect();
    let lands: Vec<_> = shapes
        .iter()
        .filter(|a| {
            a.net_id == Some(net) && (pads.contains(&a.object_id) || holes.contains(&a.object_id))
        })
        .collect();
    let tracks: Vec<_> = p.tracks.iter().filter(|t| t.net_id == net).collect();
    let graph = Network::build(&tracks, lands.iter().copied(), HashMap::new(), None);
    let edges = plane_graph(&graph);
    // Supplemental annuli have no drill field. Their parent is still a drilled pad.
    let drilled: HashSet<_> = lands
        .iter()
        .filter(|a| a.drill.is_some())
        .map(|a| a.object_id)
        .collect();
    let mut reported = HashSet::new();
    for bit in [1, 2] {
        // Stop at the first drilled land in contact with a filled plane on this net.
        let mut distances = HashMap::<Site, f64>::new();
        let mut queue = std::collections::VecDeque::new();
        for a in &lands {
            if a.layers & bit != 0 && a.drill.is_some() && destinations.contains(&a.object_id) {
                let pos = Site::Vertex(a.anchor(), bit);
                distances.insert(pos, 0.);
                queue.push_back(pos);
            }
        }
        while let Some(pos) = queue.pop_front() {
            for &(next, length) in edges.get(&pos).into_iter().flatten() {
                let d = distances[&pos] + length;
                if distances.get(&next).is_none_or(|old| d < *old) {
                    distances.insert(next, d);
                    queue.push_back(next);
                }
            }
        }
        for a in &lands {
            if a.layers & bit == 0
                || drilled.contains(&a.object_id)
                || !pads.contains(&a.object_id)
                || !reported.insert(a.object_id)
            {
                continue;
            }
            let pos = a.anchor();
            let f = match distances.get(&Site::Vertex(pos,bit)) {
                Some(&d) if d.round() > limit as f64 => measured_finding(
                    "DRC_SMD_TO_PLANE", p.id, vec![a.object_id], d, limit,
                    "Surface pad exceeds the routed plane distance",
                ),
                None => finding(
                    "DRC_SMD_TO_PLANE", p.id, vec![a.object_id],
                    "No verified centerline path to a plane-connected via or drilled pad on this side".into(),
                ),
                _ => continue,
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
    let mut seen = HashSet::new();
    let mut check =
        |at: Point, (first, x, y): (Id, i128, i128), (second, u, v): (Id, i128, i128)| {
            if changed.is_some_and(|c| !c.contains(&first) && !c.contains(&second)) {
                return;
            }
            let dot = x * u + y * v;
            let cross = (x * v - y * u).abs();
            // Coincident copper on the same ray has no angular corner.
            if cross == 0 && dot > 0 {
                return;
            }
            let angle = (cross as f64).atan2(dot as f64).to_degrees();
            if angle + 1e-9 >= f64::from(limit) {
                return;
            }
            let mut ids = vec![first, second];
            ids.sort_unstable();
            ids.dedup();
            let message = if angle >= f64::from(limit) - 0.005 {
                format!("Track angle {angle:.10}° below {limit}°")
            } else {
                format!("Track angle {angle:.2}° below {limit}°")
            };
            // Opposite corners of an X describe the same object pair, site and angle.
            if seen.insert((at, ids.clone(), message.clone())) {
                out.push(located(finding("DRC_ACUTE_ANGLE", doc, ids, message), at));
            }
        };
    let arm = |i: usize, from: Point| {
        let e = &graph.pieces[i];
        let [a, b] = e.ends;
        let q = if from == a { b } else { a };
        (e.track, i128::from(q.x - from.x), i128::from(q.y - from.y))
    };
    for (&(at, _), edges) in &graph.neighbors {
        for (i, &a) in edges.iter().enumerate() {
            for &b in &edges[..i] {
                check(at, arm(a, at), arm(b, at));
            }
        }
    }
    crossings(&graph, changed, |i, j, t, _| {
        let a = graph.pieces[i].ends[0];
        let first = arm(i, a);
        let at = Point::new(
            (a.x as f64 + t * first.1 as f64).round() as i64,
            (a.y as f64 + t * first.2 as f64).round() as i64,
        );
        for b in graph.pieces[j].ends {
            check(at, first, arm(j, b));
        }
    });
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

// Trace from leaves towards the first branch. Exempt the source and the
// final load of each chain, using the same interleaving as the ratsnest.
pub(super) fn stubs(
    s: &ProjectState,
    changed: Option<&HashSet<Id>>,
    candidate: Option<&eda_model::Track>,
    out: &mut Vec<Finding>,
) {
    use eda_model::planning::Topology;
    let pcb = &s.pcb;
    let plan = &pcb.board.routing.planning;
    if !plan.nets.values().any(|i| i.max_stub_um.is_some()) {
        return;
    }
    let lands = crate::geometry::lands(s);
    for net in &pcb.nets {
        let Some(intent) = plan.nets.get(&net.id) else {
            continue;
        };
        let Some(limit) = intent.max_stub_um else {
            continue;
        };
        let branches = match intent.topology {
            Topology::Daisy => 1,
            Topology::MidDriven => 2,
            Topology::Balanced => intent.branches.max(2) as usize,
            _ => continue,
        };
        let tracks: Vec<_> = pcb
            .tracks
            .iter()
            .chain(candidate)
            .filter(|t| t.net_id == net.id)
            .collect();
        let changed_vias: Vec<_> = pcb
            .vias
            .iter()
            .filter(|v| v.net_id == net.id && changed.is_some_and(|set| set.contains(&v.id)))
            .collect();
        if tracks.is_empty()
            || changed_vias.is_empty()
                && changed.is_some_and(|set| !tracks.iter().any(|t| set.contains(&t.id)))
        {
            continue;
        }
        let mut order = intent.order.clone();
        order.extend(
            net.member_pad_ids
                .iter()
                .filter(|p| !intent.order.contains(p)),
        );
        let pads: HashSet<_> = order.iter().copied().collect();
        let ends: HashSet<_> = order
            .iter()
            .rev()
            .take(branches)
            .chain(order.first())
            .copied()
            .collect();
        let land = || lands.iter().filter(|a| a.net_id == Some(net.id));
        let vias = land()
            .filter(|a| !pads.contains(&a.object_id) && a.drill.is_some())
            .map(|a| (a.anchor(), a.layers))
            .collect();
        let graph = Network::build(&tracks, land(), vias, None);
        let on_pad = |site: (Point, u64)| {
            land().find(|a| {
                pads.contains(&a.object_id) && a.layers & site.1 != 0 && a.anchor() == site.0
            })
        };
        for (&start, neighbors) in &graph.neighbors {
            if neighbors.len() != 1 {
                continue;
            }
            let mut load = on_pad(start);
            if load.is_some_and(|a| ends.contains(&a.object_id)) {
                continue;
            }
            let mut origin = start.0;
            let mut at = start;
            let mut edge = neighbors[0];
            let mut ids = Vec::new();
            let mut length = 0.;
            let mut via_changed = false;
            // An unbranched path cannot legitimately revisit an edge.
            for _ in 0..graph.pieces.len() {
                let piece = graph.pieces[edge];
                let [a, b] = piece.ends;
                length += (a.x.abs_diff(b.x) as f64).hypot(a.y.abs_diff(b.y) as f64);
                ids.push(piece.track);
                at = graph.site(if a == at.0 { b } else { a }, piece.layer);
                via_changed |= changed_vias
                    .iter()
                    .any(|v| v.position == at.0 && pcb.board.expand(v.layer_mask) & at.1 != 0);
                let next = &graph.neighbors[&at];
                if next.len() > 2 {
                    if length.round() > native_um(limit) as f64
                        && changed.is_none_or(|set| {
                            via_changed
                                || ids.iter().any(|id| set.contains(id))
                                || next.iter().any(|&i| set.contains(&graph.pieces[i].track))
                        })
                    {
                        ids.sort_unstable();
                        ids.dedup();
                        out.push(located(
                            measured_finding(
                                "DRC_DAISY_STUB",
                                pcb.id,
                                ids,
                                length,
                                native_um(limit),
                                &format!(
                                    "{} daisy-chain branch exceeds maximum stub length",
                                    net.name
                                ),
                            ),
                            origin,
                        ));
                    }
                    break;
                }
                if next.len() != 2 {
                    break;
                }
                if let Some(pad) = on_pad(at) {
                    // Two pads form a through-chain. A free tail beyond a
                    // single load leaves the stub from that load to the tee.
                    if load.is_some() || ends.contains(&pad.object_id) {
                        break;
                    }
                    load = Some(pad);
                    origin = at.0;
                    ids.clear();
                    length = 0.;
                    via_changed = false;
                }
                edge = if next[0] == edge { next[1] } else { next[0] };
            }
        }
    }
}
