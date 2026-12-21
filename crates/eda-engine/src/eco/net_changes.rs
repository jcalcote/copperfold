//! Compare the bipartite graph of old and proposed nets by stable pad identity.
use super::{EcoOperation, EcoRow};
use crate::geometry::{copper, copper_groups};
use eda_model::{Id, Net, ProjectState};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(super) struct Desired {
    pub net: Net,
    pub dependencies: Vec<Id>,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopperIsland {
    pub pads: BTreeSet<Id>,
    pub tracks: BTreeSet<Id>,
    pub vias: BTreeSet<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetChange {
    pub before: Vec<Net>,
    pub after: Vec<Net>,
    /// (existing PCB identity, proposed destination). Destination IDs are proposal-local.
    pub retain: Option<(Id, Id)>,
    pub islands: Vec<CopperIsland>,
    pub constrained: BTreeSet<Id>,
}

impl NetChange {
    fn named_transfer(&self) -> bool {
        self.before.len() > 1
            && self.before.len() == self.after.len()
            && self
                .before
                .iter()
                .all(|old| self.after.iter().any(|new| new.name == old.name))
    }
    pub fn problem(&self) -> Option<&'static str> {
        if self.named_transfer() {
            return None;
        }
        if self.before.len() > 1 && self.after.len() > 1 {
            return Some(
                "Several nets split and merge together. Stage the schematic changes separately.",
            );
        }
        let Some((old, new)) = self.retain else {
            return Some("Choose which net keeps the PCB identity.");
        };
        if !self.before.iter().any(|n| n.id == old) || !self.after.iter().any(|n| n.id == new) {
            return Some("The chosen net identity is outside this change.");
        }
        if self.constrained.iter().any(|id| *id != old) {
            return Some(
                "A retiring net owns a design rule. Retain that net or revise its scoped rule first.",
            );
        }
        None
    }
    pub fn destinations(&self, island: &CopperIsland) -> Vec<&Net> {
        self.after
            .iter()
            .filter(|n| n.member_pad_ids.iter().any(|p| island.pads.contains(p)))
            .collect()
    }
    pub(super) fn apply(&self, state: &mut ProjectState) {
        let matches: HashMap<Id, Id> = if self.named_transfer() {
            self.after
                .iter()
                .filter_map(|new| {
                    self.before
                        .iter()
                        .find(|old| old.name == new.name)
                        .map(|old| (new.id, old.id))
                })
                .collect()
        } else {
            let (old, new) = self.retain.expect("validated net identity");
            HashMap::from([(new, old)])
        };
        let final_id = |id| matches.get(&id).copied().unwrap_or(id);
        let fallback = |old| {
            if self.after.len() == 1 {
                final_id(self.after[0].id)
            } else {
                old
            }
        };
        let old_ids: HashSet<_> = self.before.iter().map(|n| n.id).collect();
        let pcb = &mut state.pcb;
        pcb.nets.retain(|n| !old_ids.contains(&n.id));
        let mut owners = HashMap::new();
        for proposed in &self.after {
            let mut net = proposed.clone();
            net.id = final_id(net.id);
            owners.extend(net.member_pad_ids.iter().map(|p| (*p, net.id)));
            pcb.nets.push(net);
        }
        for pad in &mut pcb.pads {
            if let Some(id) = owners.get(&pad.id) {
                pad.net_id = Some(*id);
            } else if pad.net_id.is_some_and(|id| old_ids.contains(&id)) {
                pad.net_id = None;
            }
        }
        let mut assignments = HashMap::new();
        for island in &self.islands {
            let targets = self.destinations(island);
            let [single] = targets.as_slice() else {
                continue;
            };
            let net = final_id(single.id);
            assignments.extend(
                island
                    .tracks
                    .iter()
                    .chain(&island.vias)
                    .map(|id| (*id, net)),
            );
        }
        for track in &mut pcb.tracks {
            if old_ids.contains(&track.net_id) {
                track.net_id = assignments
                    .get(&track.id)
                    .copied()
                    .unwrap_or_else(|| fallback(track.net_id));
            }
        }
        for row in &mut pcb.board.stack {
            if let Some(id) = &mut row.plane
                && old_ids.contains(id)
            {
                *id = fallback(*id);
            }
        }
        for item in &mut pcb.board.primitives {
            if let Some(id) = &mut item.net_id
                && old_ids.contains(id)
            {
                *id = fallback(*id);
            }
        }
        for item in &mut pcb.board.fixed_copper {
            if let Some(id) = &mut item.net_id
                && old_ids.contains(id)
            {
                *id = fallback(*id);
            }
        }
        for z in &mut pcb.board.pours.polygons {
            if let eda_model::pcb::Zone::Pour(id) = &mut z.zone
                && old_ids.contains(id)
            {
                *id = fallback(*id);
            }
        }
        for via in &mut pcb.vias {
            if old_ids.contains(&via.net_id) {
                via.net_id = assignments
                    .get(&via.id)
                    .copied()
                    .unwrap_or_else(|| fallback(via.net_id));
            }
        }
    }
}

pub(crate) fn islands(state: &ProjectState, nets: &[Net]) -> Vec<CopperIsland> {
    let all = copper(state);
    let tracks: HashSet<_> = state.pcb.tracks.iter().map(|t| t.id).collect();
    let vias: HashSet<_> = state.pcb.vias.iter().map(|v| v.id).collect();
    let mut result = Vec::new();
    for net in nets {
        let shapes: Vec<_> = all
            .iter()
            .filter(|shape| shape.net_id == Some(net.id))
            .collect();
        let mut groups = BTreeMap::<usize, CopperIsland>::new();
        for (shape, group) in shapes.iter().zip(copper_groups(&shapes)) {
            let island = groups.entry(group).or_default();
            let id = shape.object_id;
            if tracks.contains(&id) {
                island.tracks.insert(id);
            } else if vias.contains(&id) {
                island.vias.insert(id);
            } else {
                island.pads.insert(id);
            }
        }
        result.extend(
            groups
                .into_values()
                .filter(|i| !i.tracks.is_empty() || !i.vias.is_empty()),
        );
    }
    result
}

pub(super) fn compare(
    state: &ProjectState,
    desired: &[Desired],
    next_id: &mut impl FnMut() -> Id,
) -> Vec<EcoRow> {
    let old = &state.pcb.nets;
    let mut by_pad = HashMap::new();
    for (i, net) in old.iter().enumerate() {
        by_pad.extend(net.member_pad_ids.iter().map(|p| (*p, i)));
    }
    let mut links = vec![Vec::new(); desired.len()];
    let mut reverse = vec![Vec::new(); old.len()];
    for (i, d) in desired.iter().enumerate() {
        let neighbors: BTreeSet<_> = d
            .net
            .member_pad_ids
            .iter()
            .filter_map(|pad| by_pad.get(pad).copied())
            .collect();
        for j in neighbors {
            links[i].push(j);
            reverse[j].push(i);
        }
    }
    // A name alone can match completely replaced membership only when neither
    // side is already claimed by a stable pad match.
    for (i, d) in desired.iter().enumerate() {
        if links[i].is_empty()
            && let Some(j) = old.iter().position(|n| n.name == d.net.name)
            && reverse[j].is_empty()
        {
            links[i].push(j);
            reverse[j].push(i);
        }
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for i in 0..desired.len() {
        if !seen.insert(i) {
            continue;
        }
        let mut group = Vec::new();
        let mut past = BTreeSet::new();
        let mut todo = vec![i];
        while let Some(next) = todo.pop() {
            group.push(next);
            for &j in &links[next] {
                if past.insert(j) {
                    todo.extend(reverse[j].iter().copied().filter(|k| seen.insert(*k)));
                }
            }
        }
        group.sort_unstable();
        let reason = group.iter().find_map(|&k| desired[k].problem.clone());
        let dependencies = group
            .iter()
            .flat_map(|&k| desired[k].dependencies.iter().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let operation = if group.len() == 1 && past.len() <= 1 {
            let mut net = desired[i].net.clone();
            if let Some(&j) = past.first() {
                net.id = old[j].id;
                net.preserve_loops = old[j].preserve_loops;
                if old[j] == net && reason.is_none() {
                    continue;
                }
            }
            EcoOperation::UpsertNet { net }
        } else {
            let before: Vec<_> = past.iter().map(|&k| old[k].clone()).collect();
            let after: Vec<_> = group
                .iter()
                .map(|&k| {
                    let mut new = desired[k].net.clone();
                    // Carry a board-only protection through both splits and merges.
                    new.preserve_loops = links[k].iter().any(|&j| old[j].preserve_loops);
                    new
                })
                .collect();
            let retain = before.iter().find_map(|b| {
                after
                    .iter()
                    .find(|a| a.name == b.name)
                    .map(|a| (b.id, a.id))
            });
            let islands = islands(state, &before);
            let constrained = state
                .manifest
                .constraints
                .iter()
                .chain(&state.pcb.applied_constraints)
                .filter(|c| c.scope_kind == "net" && before.iter().any(|n| n.id == c.scope_id))
                .map(|c| c.scope_id)
                .collect();
            EcoOperation::ReviewNets {
                change: NetChange {
                    before,
                    after,
                    retain,
                    islands,
                    constrained,
                },
            }
        };
        rows.push(EcoRow {
            id: next_id(),
            enabled: true,
            valid: reason.is_none(),
            reason,
            dependencies,
            operation,
        });
    }
    for net in old
        .iter()
        .enumerate()
        .filter_map(|(i, net)| reverse[i].is_empty().then_some(net))
    {
        rows.push(EcoRow {
            id: next_id(),
            enabled: true,
            valid: true,
            reason: None,
            dependencies: vec![],
            operation: EcoOperation::RemoveNet { net_id: net.id },
        });
    }
    rows
}
