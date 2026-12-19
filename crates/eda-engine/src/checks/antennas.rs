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
    let tracks: Vec<_> = state
        .pcb
        .tracks
        .iter()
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
            .map(|c| {
                (
                    c.shape.center(),
                    if c.layers & 3 == 3 { 3 } else { c.layers },
                )
            })
            .collect(),
        None,
    );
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
            // Account for off-center pad entries and tracks that touch by
            // copper area only. A via on its own does not terminate a stub.
            let connected = |shape, mask, via| {
                poured(shape, mask)
                    || members.iter().any(|c| {
                        c.object_id != edge.track
                            && via != Some(c.object_id)
                            && c.layers & mask != 0
                            && separation(shape, c.shape) == 0.
                    })
            };
            let via = lands.iter().find(|c| {
                via_ids.contains(&c.object_id)
                    && c.layers & site.1 != 0
                    && separation(end, c.shape) == 0.
            });
            if connected(end, site.1, via.map(|v| v.object_id))
                || via.is_some_and(|v| connected(v.shape, v.layers, Some(v.object_id)))
            {
                continue;
            }
            let mut ids = vec![];
            if let Some(v) = via {
                ids.push(v.object_id);
            }
            let mut index = first;
            let mut length = 0.;
            while seen.insert(index) {
                let e = &graph.pieces[index];
                if ids.last() != Some(&e.track) {
                    ids.push(e.track);
                }
                let [a, b] = e.ends;
                length += (a.x.abs_diff(b.x) as f64).hypot(a.y.abs_diff(b.y) as f64);
                let next = if a == site.0 { b } else { a };
                site = graph.site(next, e.layer);
                let [left, right] = graph.neighbors[&site].as_slice() else {
                    break;
                };
                let center = Shape::Circle(next.into(), 0.);
                if lands
                    .iter()
                    .any(|land| land.layers & site.1 != 0 && separation(center, land.shape) == 0.)
                    || poured(center, site.1)
                {
                    break;
                }
                index = if *left == index { *right } else { *left };
            }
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
