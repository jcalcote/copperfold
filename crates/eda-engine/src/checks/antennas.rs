//! Trace a free track end back to the first termination, even across records.
use super::{located, measured_finding};
use crate::{
    geometry::{Copper, Shape, separation},
    pours,
    unroute::Network,
};
use eda_model::{Finding, Id, Net, ProjectState};
use std::collections::{HashMap, HashSet};

pub(super) fn check(
    state: &ProjectState,
    net: &Net,
    members: &[&Copper],
    via_ids: &HashSet<Id>,
    tolerance: i64,
    findings: &mut Vec<Finding>,
) {
    let arcs: Vec<_> = crate::unroute::routed_arcs(&state.pcb)
        .filter(|a| a.net_id == net.id)
        .collect();
    let tracks: Vec<_> = state
        .pcb
        .tracks
        .iter()
        .chain(&arcs)
        .filter(|t| t.net_id == net.id)
        .collect();
    if tracks.is_empty() {
        return;
    }
    let widths: HashMap<_, _> = tracks.iter().map(|t| (t.id, t.width as f64 / 2.)).collect();
    let lands: Vec<_> = members
        .iter()
        .copied()
        .filter(|c| !widths.contains_key(&c.object_id))
        .collect();
    let graph = Network::build(
        &tracks,
        lands.iter().copied(),
        lands
            .iter()
            .filter(|c| via_ids.contains(&c.object_id) && c.drill.is_some())
            .map(|c| (c.shape.center(), c.layers))
            .collect(),
        None,
    );
    // Use the angle subtended by each interval. A branch may split a
    // tessellation chord into multiple intervals, even on a short arc.
    let circles: HashMap<_, _> = state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.routed && o.net_id == Some(net.id))
        .filter_map(|o| {
            let (center, radius, _, _) = o.arc_geometry()?;
            Some((o.id, (center, radius)))
        })
        .collect();
    let mut faces: Vec<_> = pours::fill(state)
        .iter()
        .filter(|f| f.net == net.id)
        .map(|f| (f.bit, f.outline()))
        .chain(
            state
                .pcb
                .board
                .fixed_copper
                .iter()
                .filter(|f| f.net_id == Some(net.id))
                .map(|f| (f.bit(), vec![crate::fixed_copper::outline(f)])),
        )
        .collect();
    faces.extend(
        crate::artwork::extensions(state, members)
            .into_iter()
            .map(|r| (r.bit, vec![r.ring])),
    );
    let poured = |shape: Shape, layers: u64| {
        faces
            .iter()
            .any(|(bit, rings)| bit & layers != 0 && pours::touches(shape, rings))
    };
    let mut seen = HashSet::new();
    for (first, edge) in graph.pieces.iter().enumerate() {
        for tip in edge.ends {
            let mut site = graph.site(tip, edge.layer);
            if graph.neighbors[&site].len() != 1 || seen.contains(&first) {
                continue;
            }
            let end = Shape::Circle(tip.into(), widths[&edge.track]);
            let mut ids = Vec::new();
            for c in &lands {
                if via_ids.contains(&c.object_id)
                    && c.layers & edge.layer.bit() != 0
                    && separation(end, c.shape) == 0.
                    && !ids.contains(&c.object_id)
                {
                    ids.push(c.object_id);
                }
            }
            let via_count = ids.len();
            let via = lands.iter().find(|v| ids.first() == Some(&v.object_id));
            let mut index = first;
            let mut length = 0.;
            let mut chain = HashSet::new();
            while chain.insert(index) {
                let e = &graph.pieces[index];
                if ids.last() != Some(&e.track) {
                    ids.push(e.track);
                }
                let [a, b] = e.ends;
                let next = if a == site.0 { b } else { a };
                // A centerline may pass through a pad without crossing
                // its center. Measure to the projection of the first
                // contacted land, without changing the actual geometry.
                if !circles.contains_key(&e.track) {
                    let from = site.0;
                    let (x, y) = ((next.x - from.x) as f64, (next.y - from.y) as f64);
                    let span = x.hypot(y);
                    let shape = Shape::Capsule(from.into(), next.into(), widths[&e.track]);
                    if let Some(distance) = lands
                        .iter()
                        .filter(|land| {
                            land.layers & e.layer.bit() != 0
                                && !ids[..via_count].contains(&land.object_id)
                                && separation(shape, land.shape) == 0.
                        })
                        .filter_map(|land| {
                            let p = land.shape.center();
                            if p == from || p == next {
                                return None;
                            }
                            let d = ((p.x - from.x) as f64 * x + (p.y - from.y) as f64 * y) / span;
                            (d > 0. && d < span).then_some(d)
                        })
                        .min_by(f64::total_cmp)
                    {
                        length += distance;
                        break;
                    }
                }
                length += if let Some(&(center, radius)) = circles.get(&e.track) {
                    let (x, y) = ((a.x - center.x) as f64, (a.y - center.y) as f64);
                    let (u, v) = ((b.x - center.x) as f64, (b.y - center.y) as f64);
                    radius * (x * v - y * u).atan2(x * u + y * v).abs()
                } else {
                    (a.x.abs_diff(b.x) as f64).hypot(a.y.abs_diff(b.y) as f64)
                };
                site = graph.site(next, e.layer);
                let [left, right] = graph.neighbors[&site].as_slice() else {
                    break;
                };
                let center = Shape::Circle(next.into(), 0.);
                if lands.iter().any(|land| {
                    !ids[..via_count].contains(&land.object_id)
                        && land.layers & site.1 != 0
                        && separation(center, land.shape) == 0.
                }) || poured(center, site.1)
                {
                    break;
                }
                index = if *left == index { *right } else { *left };
            }
            // Compare the end cap and via annuli against copper outside
            // this chain. A short final record can overlap earlier caps.
            let connected = |shape, mask| {
                poured(shape, mask)
                    || members.iter().any(|c| {
                        !ids.contains(&c.object_id)
                            && !via_ids.contains(&c.object_id)
                            && c.layers & mask != 0
                            && separation(shape, c.shape) == 0.
                    })
            };
            if connected(end, edge.layer.bit())
                || lands.iter().any(|v| {
                    ids[..via_count].contains(&v.object_id) && connected(v.shape, v.layers)
                })
            {
                continue;
            }
            seen.extend(chain);
            if length.round() as i64 > tolerance {
                let kind = if via.is_some() {
                    "via-ended"
                } else {
                    "open-ended"
                };
                findings.push(located(
                    measured_finding(
                        "DRC_NET_ANTENNAE",
                        state.pcb.id,
                        ids,
                        length,
                        tolerance,
                        &format!(
                            "{} {kind} stub exceeds the net antennae tolerance",
                            net.name
                        ),
                    ),
                    via.map_or(tip, |v| v.shape.center()),
                ));
            }
        }
    }
}

/// A Messages selection consists of whole objects. Check the resulting
/// connectivity of surviving copper before allowing a stub repair, even
/// when the connection occurs at an unsplit, off-center contact.
pub fn antenna_delete_preserves_connections(state: &ProjectState, ids: &[Id]) -> bool {
    let Some(net) = state
        .pcb
        .tracks
        .iter()
        .find(|t| ids.contains(&t.id))
        .map(|t| t.net_id)
    else {
        return false;
    };
    let mut trial = state.clone();
    trial
        .pcb
        .tracks
        .retain(|t| t.net_id != net || !ids.contains(&t.id));
    trial
        .pcb
        .vias
        .retain(|v| v.net_id != net || !ids.contains(&v.id));
    if state.pcb.tracks.len() - trial.pcb.tracks.len() + state.pcb.vias.len() - trial.pcb.vias.len()
        != ids.len()
    {
        return false;
    }
    let groups = |board: &ProjectState| {
        let shapes: Vec<_> = crate::geometry::copper(board)
            .into_iter()
            .chain(crate::geometry::fixed_terminals(board))
            .filter(|c| c.net_id == Some(net))
            .collect();
        let labels = pours::groups(board, &shapes.iter().collect::<Vec<_>>());
        shapes
            .iter()
            .zip(labels)
            .map(|(c, g)| (c.object_id, g))
            .collect::<HashMap<_, _>>()
    };
    let before = groups(state);
    let mut retained = HashMap::new();
    for (id, group) in groups(&trial) {
        if retained
            .insert(before[&id], group)
            .is_some_and(|other| other != group)
        {
            return false;
        }
    }
    true
}
