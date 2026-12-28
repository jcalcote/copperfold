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
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub arcs: BTreeSet<Id>,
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
    pub(super) fn named_transfer(&self) -> bool {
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
        let options = crate::appearance::NetColorOptions::read(&state.manifest);
        for proposed in &self.after {
            let mut net = proposed.clone();
            net.id = final_id(net.id);
            if !options.compare || !options.generate {
                net.color = self
                    .before
                    .iter()
                    .find(|b| b.id == net.id)
                    .and_then(|b| b.color);
            }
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
                    .chain(&island.arcs)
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
        for arc in pcb.board.primitives.iter_mut().filter(|o| o.routed) {
            if let Some(net) = assignments.get(&arc.id) {
                arc.net_id = Some(*net)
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
    let arcs: HashSet<_> = state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.routed)
        .map(|o| o.id)
        .collect();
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
            } else if arcs.contains(&id) {
                island.arcs.insert(id);
            } else if vias.contains(&id) {
                island.vias.insert(id);
            } else {
                island.pads.insert(id);
            }
        }
        result.extend(
            groups
                .into_values()
                .filter(|i| !i.tracks.is_empty() || !i.vias.is_empty() || !i.arcs.is_empty()),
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
    let options = crate::appearance::NetColorOptions::read(&state.manifest);
    let transfer_colors = options.compare && options.generate;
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
    // Close each member-connected group over surviving names, even when
    // one destination has entirely new pads. Only matching name sets can
    // resolve a many-to-many regroup. Other cases need staged edits.
    for (i, d) in desired.iter().enumerate() {
        if let Some(j) = old.iter().position(|n| n.name == d.net.name)
            && !links[i].contains(&j)
        {
            links[i].push(j);
            reverse[j].push(i);
        }
    }
    let local: HashSet<_> = state
        .pcb
        .components
        .iter()
        .filter(|c| c.id == c.source_component_id || c.connections.discrete)
        .map(|c| c.id)
        .collect();
    let local_pads: HashSet<_> = state
        .pcb
        .pads
        .iter()
        .filter(|p| local.contains(&p.component_id))
        .map(|p| p.id)
        .collect();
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
        let mut reason = group.iter().find_map(|&k| desired[k].problem.clone());
        let dependencies = group
            .iter()
            .flat_map(|&k| desired[k].dependencies.iter().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let operation = if group.len() == 1 && past.len() <= 1 {
            let mut net = desired[i].net.clone();
            if !transfer_colors {
                net.color = past.first().and_then(|&j| old[j].color);
            }
            if let Some(&j) = past.first() {
                net.id = old[j].id;
                net.preserve_loops = old[j].preserve_loops;
                net.member_pad_ids.extend(
                    old[j]
                        .member_pad_ids
                        .iter()
                        .filter(|id| local_pads.contains(id)),
                );
                net.member_pad_ids.sort();
                net.member_pad_ids.dedup();
                if old[j] == net && reason.is_none() {
                    continue;
                }
            }
            EcoOperation::UpsertNet { net }
        } else {
            let before: Vec<_> = past.iter().map(|&k| old[k].clone()).collect();
            let transfer = before.len() == group.len()
                && before
                    .iter()
                    .all(|n| group.iter().any(|&k| desired[k].net.name == n.name));
            let after: Vec<_> = group
                .iter()
                .map(|&k| {
                    let mut new = desired[k].net.clone();
                    if !transfer_colors {
                        new.color = before
                            .iter()
                            .find(|b| b.name == new.name)
                            .and_then(|b| b.color);
                    }
                    // Transfers preserve policy per identity. Only a split or
                    // merge inherits protection across different names.
                    new.preserve_loops = if transfer {
                        before
                            .iter()
                            .any(|b| b.name == new.name && b.preserve_loops)
                    } else {
                        links[k].iter().any(|&j| old[j].preserve_loops)
                    };
                    new
                })
                .collect();
            if before
                .iter()
                .any(|n| n.member_pad_ids.iter().any(|p| local_pads.contains(p)))
            {
                reason = Some("Relink board-only pads before regrouping this net.".into());
            }
            let retain = before.iter().find_map(|b| {
                after
                    .iter()
                    .find(|a| a.name == b.name)
                    .map(|a| (b.id, a.id))
            });
            let islands = islands(state, &before);
            let constrained = before
                .iter()
                .filter(|n| protected(state, n.id))
                .map(|n| n.id)
                .collect();
            if reason.is_none() && before.iter().any(|n| fixed(state, n.id)) {
                reason = Some(
                    "Review attached planes, polygons and fixed copper before regrouping nets."
                        .into(),
                );
            }
            if reason.is_none()
                && islands.iter().any(|i| {
                    !after
                        .iter()
                        .any(|n| n.member_pad_ids.iter().any(|p| i.pads.contains(p)))
                })
            {
                reason = Some(
                    "Detached track, arc or via island has no destination. Repair routing first."
                        .into(),
                );
            }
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
        if !net.member_pad_ids.is_empty()
            && net.member_pad_ids.iter().all(|id| local_pads.contains(id))
        {
            continue;
        }
        let reason = if fixed(state, net.id)
            || state
                .pcb
                .board
                .primitives
                .iter()
                .any(|p| p.routed && p.net_id == Some(net.id))
            || state.pcb.tracks.iter().any(|t| t.net_id == net.id)
            || state.pcb.vias.iter().any(|v| v.net_id == net.id)
        {
            Some("Removing this net would detach copper. Unroute or reassign it first.".into())
        } else if protected(state, net.id) {
            Some("Resolve scoped board rules or pair membership before removing this net.".into())
        } else {
            None
        };
        rows.push(EcoRow {
            id: next_id(),
            enabled: true,
            valid: reason.is_none(),
            reason,
            dependencies: vec![],
            operation: EcoOperation::RemoveNet { net_id: net.id },
        });
    }
    rows
}

fn fixed(state: &ProjectState, id: Id) -> bool {
    let board = &state.pcb.board;
    board.stack.iter().any(|r| r.plane == Some(id))
        || board
            .primitives
            .iter()
            .any(|r| !r.routed && r.net_id == Some(id))
        || board.fixed_copper.iter().any(|r| r.net_id == Some(id))
        || board
            .pours
            .polygons
            .iter()
            .any(|r| matches!(r.zone,eda_model::pcb::Zone::Pour(n) if n==id))
}

fn protected(state: &ProjectState, id: Id) -> bool {
    let board = &state.pcb.board;
    state
        .manifest
        .constraints
        .iter()
        .chain(&state.pcb.applied_constraints)
        .any(|c| {
            c.scope_kind == "net" && c.scope_id == id
                || crate::requirements::group(c).is_some_and(|g| g.nets.contains(&id))
        })
        || board.routing.classes.iter().any(|c| {
            c.nets.contains(&id)
                && !board
                    .routing
                    .user_classes
                    .get(&c.name)
                    .is_some_and(|o| o.added.contains(&id))
                && (!board.routing.generated_classes.contains_key(&c.name)
                    || super::classes::referenced(state, &c.name))
        })
        || board.routing.rules.iter().any(|r| {
            r.net == Some(id) || r.opposing_net == Some(id) || r.exclude_nets.contains(&id)
        })
        || board.signals.pairs.iter().any(|p| p.nets().contains(&id))
        || board.routing.planning.nets.contains_key(&id)
}

impl super::EcoProposal {
    /// Pair only independent add/remove rows, before any selection is reviewed.
    pub fn match_nets(&mut self, state: &ProjectState, matches: &[(Id, Id)]) -> Result<(), String> {
        if matches.is_empty() {
            return Ok(());
        }
        let mut rows = self.rows.clone();
        let mut seen = HashSet::new();
        for &(remove, add) in matches {
            let invalid = || "Choose unique unmatched net rows".to_string();
            if !seen.insert(remove) || !seen.insert(add) {
                return Err(invalid());
            }
            let old = rows
                .iter()
                .find_map(|r| match &r.operation {
                    EcoOperation::RemoveNet { net_id } if r.id == remove => {
                        state.pcb.nets.iter().find(|n| n.id == *net_id)
                    }
                    _ => None,
                })
                .ok_or_else(invalid)?;
            let target = rows.iter_mut().find(|r| r.id == add).ok_or_else(invalid)?;
            let EcoOperation::UpsertNet { net } = &mut target.operation else {
                return Err(invalid());
            };
            if state.pcb.nets.iter().any(|n| n.id == net.id) {
                return Err(invalid());
            }
            if fixed(state, old.id)
                || !islands(state, std::slice::from_ref(old)).is_empty()
                || protected(state, old.id)
            {
                target.valid = false;
                target.reason=Some("Manual reassignment would detach copper or change a scoped rule. Resolve board dependencies first.".into());
            }
            let new = net.id;
            net.id = old.id;
            net.preserve_loops = old.preserve_loops;
            let options = crate::appearance::NetColorOptions::read(&state.manifest);
            if !options.compare || !options.generate {
                net.color = old.color;
            }
            rows.retain(|r| r.id != remove);
            for row in &mut rows {
                row.dependencies.retain(|d| *d != remove);
                if let EcoOperation::UpsertConstraint { constraint } = &mut row.operation
                    && let Some(mut group) = crate::requirements::group(constraint)
                    && group.nets.contains(&new)
                {
                    for id in &mut group.nets {
                        if *id == new {
                            *id = old.id
                        }
                    }
                    group.record_mapping();
                    constraint.value = serde_json::to_string(&group).unwrap();
                }
                if let EcoOperation::DifferentialPairs { pairs } = &mut row.operation {
                    for pair in pairs {
                        if pair.positive == new {
                            pair.positive = old.id
                        }
                        if pair.negative == new {
                            pair.negative = old.id
                        }
                    }
                }
            }
        }
        self.rows = rows;
        self.net_matches = matches.to_vec();
        Ok(())
    }
}
