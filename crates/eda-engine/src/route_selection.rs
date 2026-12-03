//! Select routed copper up to terminal pads. Unlike a logical net selection,
//! an unrouted gap, another net, or a terminal pad stops traversal.
use crate::geometry::{Copper, Shape, copper, gap_position, separation};
use eda_model::{Id, ProjectState};
use std::collections::HashSet;

/// Seeds may be tracks, vias or pads. With a layer mask, vias may seed traces on
/// the chosen layer but do not participate in traversal or the returned IDs.
pub fn routed_connection(
    state: &ProjectState,
    seeds: &HashSet<Id>,
    single_layer: Option<u64>,
) -> Vec<Id> {
    let shapes = copper(state);
    let pads: HashSet<_> = state.pcb.pads.iter().map(|p| p.id).collect();
    let vias: HashSet<_> = state.pcb.vias.iter().map(|v| v.id).collect();
    let selected: Vec<_> = shapes
        .iter()
        .filter(|s| seeds.contains(&s.object_id))
        .collect();
    let nets: HashSet<_> = selected.iter().filter_map(|s| s.net_id).collect();
    let relevant = |s: &Copper| {
        s.net_id.is_some_and(|n| nets.contains(&n))
            && single_layer.is_none_or(|m| m & s.layers != 0)
    };
    let terminals: Vec<_> = shapes
        .iter()
        .filter(|s| relevant(s) && pads.contains(&s.object_id))
        .collect();
    let edges: Vec<_> = shapes
        .iter()
        .filter(|s| {
            relevant(s)
                && !pads.contains(&s.object_id)
                && (single_layer.is_none() || !vias.contains(&s.object_id))
        })
        .collect();
    let touches = |a: &Copper, b: &Copper| {
        a.net_id == b.net_id && a.layers & b.layers != 0 && separation(a.shape, b.shape) == 0.
    };
    let mut visited = vec![false; edges.len()];
    let mut stack = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        if seeds.contains(&e.object_id)
            || selected.iter().any(|s| {
                (pads.contains(&s.object_id) || vias.contains(&s.object_id)) && touches(s, e)
            })
        {
            visited[i] = true;
            stack.push(i);
        }
    }
    let mut ids = HashSet::new();
    while let Some(i) = stack.pop() {
        let a = edges[i];
        ids.insert(a.object_id);
        for (j, b) in edges.iter().enumerate() {
            if visited[j] || !touches(a, b) {
                continue;
            }
            let joint = Shape::Circle(gap_position(a.shape, b.shape).into(), 0.);
            if terminals.iter().any(|p| {
                p.layers & a.layers & b.layers != 0
                    && p.net_id == a.net_id
                    && separation(p.shape, joint) == 0.
            }) {
                continue;
            }
            visited[j] = true;
            stack.push(j);
        }
    }
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_unstable();
    ids
}
