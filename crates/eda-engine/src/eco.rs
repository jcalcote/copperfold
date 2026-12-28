mod classes;
pub mod footprints;
pub(crate) mod links;
mod net_changes;
use crate::connectivity::board_nets;
use crate::geometry::{copper, separation};
pub use classes::GeneratedClass;
use eda_model::{
    BoardComponent, Constraint, Id, Net, PcbPad, Point, ProjectRevision, ProjectState,
};
pub(crate) use net_changes::islands as routed_islands;
pub use net_changes::{CopperIsland, NetChange};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoProposal {
    /// Unresolved terminal mappings remain visible independently of ECO rows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unplaced_terminals: Vec<String>,
    /// Explicit manual pairs of otherwise unrelated removal/addition row IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_matches: Vec<(Id, Id)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
    pub id: Id,
    pub project_revision: ProjectRevision,
    pub schematic_revision: u64,
    pub symbol_revision: u64,
    pub footprint_revision: u64,
    pub constraint_revision: u64,
    pub pcb_revision: u64,
    pub rows: Vec<EcoRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoRow {
    pub id: Id,
    pub enabled: bool,
    pub valid: bool,
    pub reason: Option<String>,
    pub dependencies: Vec<Id>,
    pub operation: EcoOperation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum EcoOperation {
    AddComponent {
        component: Box<BoardComponent>,
        pads: Vec<PcbPad>,
    },
    Connections {
        pcb_component_id: Id,
        settings: eda_model::connections::BoardConnections,
    },
    Assembly {
        pcb_component_id: Id,
        policy: eda_model::pcb::PlacementPolicy,
        flags: eda_model::pcb::Hardware,
    },
    UpdateDesignator {
        pcb_component_id: Id,
        designator: String,
    },
    UpdateFootprint {
        pcb_component_id: Id,
        footprint_id: Id,
        pads: Vec<PcbPad>,
        affected_pad_ids: Vec<Id>,
        affected_route_ids: Vec<Id>,
    },
    UpsertNet {
        net: Net,
    },
    ReviewNets {
        change: NetChange,
    },
    RemoveComponent {
        pcb_component_id: Id,
    },
    RemoveNet {
        net_id: Id,
    },
    DirectiveClass {
        name: String,
        members: Vec<String>,
        packages: Option<Vec<Id>>,
    },
    GeneratedClasses {
        updates: Vec<GeneratedClass>,
        remove: Vec<String>,
    },
    DifferentialPairs {
        pairs: Vec<eda_model::signals::Pair>,
    },
    UpsertConstraint {
        constraint: Constraint,
    },
    RemoveConstraint {
        constraint_id: Id,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoExecution {
    pub executed: Vec<Id>,
    pub pending: Vec<Id>,
}

pub(crate) fn detached_routes(
    state: &ProjectState,
    component_id: Id,
    footprint_id: Id,
    pads: &[PcbPad],
) -> Vec<Id> {
    let old_shapes = copper(state);
    let mut next = state.clone();
    if let Some(component) = next
        .pcb
        .components
        .iter_mut()
        .find(|component| component.id == component_id)
    {
        component.footprint_id = footprint_id;
    }
    next.pcb.pads.retain(|pad| pad.component_id != component_id);
    next.pcb.pads.extend_from_slice(pads);
    let new_shapes: HashMap<_, _> = copper(&next)
        .into_iter()
        .filter(|shape| pads.iter().any(|pad| pad.id == shape.object_id))
        .map(|shape| (shape.object_id, shape))
        .collect();
    let route_nets: HashMap<_, _> = state
        .pcb
        .tracks
        .iter()
        .map(|track| (track.id, track.net_id))
        .chain(state.pcb.vias.iter().map(|via| (via.id, via.net_id)))
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(|o| o.routed)
                .filter_map(|o| Some((o.id, o.net_id?))),
        )
        .collect();
    let mut affected = HashSet::new();
    for pad in state
        .pcb
        .pads
        .iter()
        .filter(|pad| pad.component_id == component_id)
    {
        let Some(net_id) = pad.net_id else { continue };
        let Some(old_pad) = old_shapes.iter().find(|shape| shape.object_id == pad.id) else {
            continue;
        };
        let replacement = new_shapes.get(&pad.id);
        for route in &old_shapes {
            if route_nets.get(&route.object_id) == Some(&net_id)
                && old_pad.layers & route.layers != 0
                && separation(old_pad.shape, route.shape) == 0.0
                && replacement.is_none_or(|shape| {
                    shape.layers & route.layers == 0 || separation(shape.shape, route.shape) > 0.0
                })
            {
                affected.insert(route.object_id);
            }
        }
    }
    let mut affected: Vec<_> = affected.into_iter().collect();
    affected.sort();
    affected
}

/// Explicit occurrence bindings take precedence over the legacy number fallback.
pub fn mapped_footprint_pads(
    state: &ProjectState,
    component_id: Id,
    pin_id: Id,
    number: &str,
) -> Vec<Id> {
    let Some(footprint) = state
        .schematic
        .components
        .iter()
        .find(|c| c.id == component_id)
        .and_then(|c| {
            state
                .footprints
                .footprints
                .iter()
                .find(|fp| Some(fp.id) == c.footprint_id)
        })
    else {
        return Vec::new();
    };
    let mut bindings = state
        .schematic
        .bindings
        .iter()
        .filter(|b| b.component_id == component_id && b.symbol_pin_id == pin_id)
        .peekable();
    if bindings.peek().is_none() {
        return footprint
            .pads
            .iter()
            .filter(|p| p.number == number)
            .map(|p| p.id)
            .collect();
    }
    bindings
        .filter_map(|b| {
            footprint
                .pads
                .iter()
                .find(|p| p.id == b.footprint_pad_id)
                .map(|p| p.id)
        })
        .collect()
}

/// Commands requiring exactly one physical terminal must reject ambiguous mappings.
pub fn mapped_footprint_pad(
    state: &ProjectState,
    component_id: Id,
    pin_id: Id,
    number: &str,
) -> Option<Id> {
    match mapped_footprint_pads(state, component_id, pin_id, number).as_slice() {
        [id] => Some(*id),
        _ => None,
    }
}

impl EcoProposal {
    /// An unavailable comparison must never look like a synchronized design.
    pub fn pending_count(&self) -> anyhow::Result<usize> {
        if let Some(message) = &self.unavailable {
            anyhow::bail!("Cannot compare schematic and PCB · {message}")
        }
        Ok(self.rows.len())
    }
}
pub fn propose(state: &ProjectState, revision: ProjectRevision) -> EcoProposal {
    propose_with_id(state, revision, Id::new_v4())
}

pub fn check_pending_swaps(state: &ProjectState) -> Result<(), crate::EngineError> {
    if state
        .pcb
        .components
        .iter()
        .any(|c| c.pending_gate_swap.is_some())
    {
        return Err(crate::EngineError::PendingGateSwap);
    }
    Ok(())
}

/// Resolve the package and optional physical land in the compiled schematic,
/// then return the drawing occurrence, channel and actual pin location.
pub fn reference_target(
    state: &ProjectState,
    package: Id,
    land: Option<Id>,
) -> Option<(Id, Option<Id>, Point)> {
    let full = crate::channels::expanded(state);
    for part in full
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board() && c.physical_id() == package)
    {
        let point =
            if let Some(land) = land {
                let symbol = full
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == part.symbol_id)?;
                let Some(pin) = symbol.pins.iter().find(|p| {
                    mapped_footprint_pads(&full, part.id, p.id, &p.number).contains(&land)
                }) else {
                    continue;
                };
                crate::connectivity::pin_position(part, pin.position)
            } else {
                part.position
            };
        let (source, channel, _) = crate::channels::locate(&state.schematic, part.id)?;
        return Some((source.id, channel, point));
    }
    None
}

// Rebuild the reviewed comparison against the current owner state.
pub fn verify(state: &ProjectState, proposal: &EcoProposal) -> Result<(), String> {
    check_pending_swaps(state).map_err(|e| e.to_string())?;
    let mut current = propose_with_id(state, proposal.project_revision, proposal.id);
    current.match_nets(state, &proposal.net_matches)?;
    for (row, sent) in current.rows.iter_mut().zip(&proposal.rows) {
        row.enabled = sent.enabled;
        if let (EcoOperation::ReviewNets { change: a }, EcoOperation::ReviewNets { change: b }) =
            (&mut row.operation, &sent.operation)
        {
            if b.retain.is_some_and(|(old, new)| {
                !a.before.iter().any(|n| n.id == old) || !a.after.iter().any(|n| n.id == new)
            }) || a.named_transfer() && b.retain != a.retain
            {
                return Err("Invalid retained PCB net identity".into());
            }
            a.retain = b.retain;
        }
    }
    if current != *proposal {
        return Err("Comparison changed. Refresh and review before applying.".into());
    }
    current.pending_count().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn verify_selection(
    state: &ProjectState,
    proposal: &EcoProposal,
    enabled: &[Id],
) -> Result<(), String> {
    verify(state, proposal)?;
    let mut available: HashSet<_> = proposal.rows.iter().map(|r| r.id).collect();
    if enabled.iter().any(|id| !available.remove(id)) {
        return Err("Unknown or duplicated ECO row selection".into());
    }
    Ok(())
}

fn propose_with_id(state: &ProjectState, revision: ProjectRevision, id: Id) -> EcoProposal {
    use sha2::{Digest, Sha256};
    let mut index = 0_u64;
    let mut next_id = || {
        index += 1;
        let mut h = Sha256::new();
        h.update(id.as_bytes());
        h.update(index.to_le_bytes());
        Id::from_bytes(h.finalize()[..16].try_into().unwrap())
    };
    let mut proposal = EcoProposal {
        unplaced_terminals: unplaced_terminals(state)
            .into_iter()
            .map(|(_, reason)| reason)
            .collect(),
        net_matches: vec![],
        unavailable: state
            .manifest
            .require(&[
                eda_model::DocumentKind::Schematic,
                eda_model::DocumentKind::Pcb,
            ])
            .err(),
        id,
        project_revision: revision,
        schematic_revision: state.schematic.revision,
        symbol_revision: state.symbols.revision,
        footprint_revision: state.footprints.revision,
        constraint_revision: state.manifest.revision,
        pcb_revision: state.pcb.revision,
        rows: vec![],
    };
    if proposal.unavailable.is_none() {
        proposal.unavailable = crate::simulation::virtual_parts::blocker(state);
    }
    if proposal.unavailable.is_some() {
        return proposal;
    }
    let physical = crate::channels::expanded(state);
    let state = physical.as_ref();
    if state.manifest.exact_names()
        && let Some(reason) = crate::bus::analyze(state).unresolved
    {
        proposal.unavailable = Some(reason);
        return proposal;
    }
    let mut rows = Vec::new();
    let mut source_to_pcb = HashMap::<Id, Id>::new();
    let mut pad_lookup = HashMap::<(Id, Id), Id>::new();
    let mut add_dependencies = HashMap::<Id, Id>::new();
    for component in &state.pcb.components {
        if source_to_pcb
            .insert(component.source_component_id, component.id)
            .is_some()
        {
            proposal.unavailable =
                Some("Duplicate PCB source identity. Repair Component Links first.".into());
            return proposal;
        }
    }
    for pad in &state.pcb.pads {
        if pad_lookup
            .insert((pad.component_id, pad.footprint_pad_id), pad.id)
            .is_some()
        {
            proposal.unavailable = Some("Duplicate PCB land identity".into());
            return proposal;
        }
    }
    let packages: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c.physical_id()))
        .collect();
    if state
        .pcb
        .components
        .iter()
        .any(|c| packages.values().any(|v| *v == c.id))
    {
        proposal.unavailable = Some("PCB identity collides with a source package".into());
        return proposal;
    }
    let mut seen_packages = HashSet::new();
    // Stage this ECO beyond the board and previously placed packages. Fill one
    // column to board height before starting the next, leaving room to pick parts.
    const GAP: i64 = 1_000_000; // 100 mil
    let outlines: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|fp| (fp.id, crate::geometry::footprint_bounds(fp)))
        .collect();
    let board = &state.pcb.board.outline;
    let bottom = board.iter().map(|p| p.y).min().unwrap_or(0);
    let top = board.iter().map(|p| p.y).max().unwrap_or(bottom);
    let right = board.iter().map(|p| p.x).max().unwrap_or(0);
    let mut column_x = state
        .pcb
        .components
        .iter()
        .flat_map(|c| {
            crate::geometry::placed_footprint_corners(
                c,
                outlines.get(&c.footprint_id).copied().unwrap_or_default(),
            )
        })
        .map(|p| p.x)
        .fold(right, i64::max)
        + GAP;
    let mut next_y = bottom;
    let mut column_width = 0;
    for source in state
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board() && seen_packages.insert(c.physical_id()))
    {
        let mapping_issue = links::mapping_issue(state, source);
        if let Some(existing_id) = source_to_pcb.get(&source.physical_id()) {
            let existing = state
                .pcb
                .components
                .iter()
                .find(|component| component.id == *existing_id)
                .expect("mapped PCB component");
            if existing.footprint_id != source.footprint_id.unwrap_or_else(Id::nil)
                || mapping_issue.is_some()
                || state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == existing.footprint_id)
                    .is_some_and(|f| {
                        f.pads
                            .iter()
                            .any(|p| !pad_lookup.contains_key(&(*existing_id, p.id)))
                    })
            {
                let row_id = next_id();
                let footprint = source.footprint_id.and_then(|id| {
                    state
                        .footprints
                        .footprints
                        .iter()
                        .find(|item| item.id == id)
                });
                let previous_model = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|fp| fp.id == existing.footprint_id);
                let old_pads: Vec<_> = state
                    .pcb
                    .pads
                    .iter()
                    .filter(|pad| pad.component_id == *existing_id)
                    .collect();
                let mut seen_numbers = HashSet::new();
                let pads: Vec<PcbPad> = footprint.map_or_else(Vec::new, |item| {
                    item.pads
                        .iter()
                        .map(|pad| {
                            seen_numbers.insert(pad.number.as_str());
                            old_pads
                                .iter()
                                .find(|old| old.number == pad.number)
                                .map_or_else(
                                    || PcbPad {
                                        source_nc: false,
                                        source_tenting: None,
                                        faces: None,
                                        assembly_accessible: false,
                                        mask_expansion: pad.mask_expansion,
                                        testpoints: [false; 4],
                                        paste_expansion: pad.paste_expansion,
                                        id: next_id(),
                                        component_id: *existing_id,
                                        footprint_pad_id: pad.id,
                                        number: pad.number.clone(),
                                        net_id: None,
                                    },
                                    |old| {
                                        let prior = previous_model.and_then(|fp| {
                                            fp.pads.iter().find(|p| p.id == old.footprint_pad_id)
                                        });
                                        PcbPad {
                                            footprint_pad_id: pad.id,
                                            paste_expansion: if old.paste_expansion
                                                == prior.and_then(|p| p.paste_expansion)
                                            {
                                                pad.paste_expansion
                                            } else {
                                                old.paste_expansion
                                            },
                                            mask_expansion: if old.mask_expansion
                                                == prior.and_then(|p| p.mask_expansion)
                                            {
                                                pad.mask_expansion
                                            } else {
                                                old.mask_expansion
                                            },
                                            ..(*old).clone()
                                        }
                                    },
                                )
                        })
                        .collect()
                });
                let retained: HashSet<_> = pads.iter().map(|pad| pad.id).collect();
                let mut affected_pad_ids: Vec<_> = old_pads
                    .iter()
                    .filter(|pad| !retained.contains(&pad.id))
                    .map(|pad| pad.id)
                    .collect();
                let affected_route_ids = detached_routes(
                    state,
                    *existing_id,
                    source.footprint_id.unwrap_or_else(Id::nil),
                    &pads,
                );
                let missing_mapping = state
                    .symbols
                    .symbols
                    .iter()
                    .find(|symbol| symbol.id == source.symbol_id)
                    .is_none_or(|symbol| {
                        symbol.pins.iter().any(|pin| {
                            mapped_footprint_pads(state, source.id, pin.id, &pin.number).is_empty()
                        })
                    });
                let connected_removed = old_pads
                    .iter()
                    .any(|pad| affected_pad_ids.contains(&pad.id) && pad.net_id.is_some());
                if let (Some(old), Some(new)) = (
                    state
                        .footprints
                        .footprints
                        .iter()
                        .find(|f| f.id == existing.footprint_id),
                    footprint,
                ) {
                    for p in &old_pads {
                        if let (Some(a), Some(b)) = (
                            old.pads.iter().find(|d| d.id == p.footprint_pad_id),
                            new.pads.iter().find(|d| d.number == p.number),
                        ) && (
                            a.position,
                            a.width,
                            a.height,
                            a.shape,
                            a.drill,
                            a.layer_mask,
                        ) != (
                            b.position,
                            b.width,
                            b.height,
                            b.shape,
                            b.drill,
                            b.layer_mask,
                        ) {
                            affected_pad_ids.push(p.id);
                        }
                    }
                }
                let valid = footprint.is_some()
                    && mapping_issue.is_none()
                    && !missing_mapping
                    && !connected_removed
                    && affected_route_ids.is_empty()
                    && footprint.is_some_and(|item| seen_numbers.len() == item.pads.len());
                let reason = if mapping_issue.is_some() {
                    mapping_issue
                } else if footprint.is_none() {
                    Some(format!("{} has no available footprint", source.designator))
                } else if missing_mapping {
                    Some("new footprint cannot map every symbol pin".into())
                } else if connected_removed {
                    Some("new footprint removes connected pads".into())
                } else if !affected_route_ids.is_empty() {
                    Some("existing routes may detach from changed footprint".into())
                } else if footprint.is_some_and(|item| seen_numbers.len() != item.pads.len()) {
                    Some("new footprint has duplicate pad numbers".into())
                } else {
                    None
                };
                pad_lookup.retain(|(component_id, _), _| component_id != existing_id);
                for pad in &pads {
                    pad_lookup.insert((*existing_id, pad.footprint_pad_id), pad.id);
                }
                add_dependencies.insert(source.physical_id(), row_id);
                rows.push(EcoRow {
                    id: row_id,
                    enabled: true,
                    valid,
                    reason,
                    dependencies: vec![],
                    operation: EcoOperation::UpdateFootprint {
                        pcb_component_id: *existing_id,
                        footprint_id: source.footprint_id.unwrap_or_else(Id::nil),
                        pads,
                        affected_pad_ids,
                        affected_route_ids,
                    },
                });
            }
            let opts = &source.part_options;
            let schematic = opts.assembly_flags();
            let baseline = existing.placement.as_ref();
            let changed = baseline.map_or(
                opts.exclude_from_pos_files || opts.reconcile_assembly,
                |p| p.schematic != schematic || p.reconcile != opts.reconcile_assembly,
            );
            if changed {
                let mut flags = schematic.clone();
                if let Some(prior) = baseline
                    && prior.reconcile == opts.reconcile_assembly
                    && let Some(board) = existing.assembly_flags()
                {
                    if prior.schematic.exclude_from_bom == schematic.exclude_from_bom {
                        flags.exclude_from_bom = board.exclude_from_bom;
                    }
                    if prior.schematic.exclude_from_pos_files == schematic.exclude_from_pos_files {
                        flags.exclude_from_pos_files = board.exclude_from_pos_files;
                    }
                    if prior.schematic.dnp == schematic.dnp {
                        flags.dnp = board.dnp;
                    }
                }
                let policy = eda_model::pcb::PlacementPolicy {
                    schematic,
                    reconcile: opts.reconcile_assembly,
                    electrical: existing.hardware.is_none().then(|| flags.clone()),
                    source_uuid: baseline.and_then(|p| p.source_uuid),
                };
                rows.push(EcoRow {
                    id: next_id(),
                    enabled: true,
                    valid: true,
                    reason: None,
                    dependencies: vec![],
                    operation: EcoOperation::Assembly {
                        pcb_component_id: existing.id,
                        policy,
                        flags,
                    },
                });
            }
            let mut settings = crate::connections::transfer(state, source);
            // A paired import keeps the as-read board until the user
            // accepts this row. Explicit choices still win per setting.
            settings.local = existing.connections.local.clone();
            settings.source_board = existing.connections.source_board
                && settings.local.inherit(&settings.from_symbol) == settings.local;
            settings.hidden = existing.connections.hidden.clone();
            settings.jumpers = existing.connections.jumpers.clone();
            if !settings.discrete {
                settings.comment = existing.connections.comment.clone();
            }
            if settings != existing.connections {
                let valid = existing.connections.discrete == settings.discrete
                    || !state
                        .pcb
                        .pads
                        .iter()
                        .any(|p| p.component_id == existing.id && p.net_id.is_some());
                rows.push(EcoRow {
                    id: next_id(),
                    enabled: true,
                    valid,
                    reason: (!valid).then(|| {
                        format!(
                            "{} · review assigned nets before changing jumper type",
                            existing.designator
                        )
                    }),
                    dependencies: vec![],
                    operation: EcoOperation::Connections {
                        pcb_component_id: existing.id,
                        settings,
                    },
                });
            }
            if existing.designator != source.designator {
                rows.push(EcoRow {
                    id: next_id(),
                    enabled: true,
                    valid: true,
                    reason: None,
                    dependencies: vec![],
                    operation: EcoOperation::UpdateDesignator {
                        pcb_component_id: *existing_id,
                        designator: source.designator.clone(),
                    },
                });
            }
            continue;
        }
        let row_id = next_id();
        let pcb_id = next_id();
        let footprint = source.footprint_id.and_then(|id| {
            state
                .footprints
                .footprints
                .iter()
                .find(|footprint| footprint.id == id)
        });
        let valid = mapping_issue.is_none();
        let footprint_id = source.footprint_id.unwrap_or_else(Id::nil);
        let (lo, hi) = outlines.get(&footprint_id).copied().unwrap_or_default();
        let height = hi.y - lo.y;
        if next_y != bottom && next_y + height > top {
            column_x += column_width + GAP;
            column_width = 0;
            next_y = bottom;
        }
        let position = Point::new(column_x - lo.x, next_y - lo.y);
        column_width = column_width.max(hi.x - lo.x);
        next_y += height + GAP;
        let component = BoardComponent {
            placement: Some(eda_model::pcb::PlacementPolicy {
                schematic: source.part_options.assembly_flags(),
                reconcile: source.part_options.reconcile_assembly,
                electrical: (!source.part_options.linked_hardware)
                    .then(|| source.part_options.assembly_flags()),
                source_uuid: None,
            }),
            standalone: None,
            hardware: source.part_options.hardware(),
            kicad_id: footprint.and_then(|f| f.details.kicad_id.clone()),
            fab_references: None,
            connections: crate::connections::transfer(state, source),
            condensed: false,
            swap_enabled: None,
            pending_gate_swap: None,
            legend: footprint.filter(|f| f.details.mounting_hole).map(|_| {
                eda_model::pcb::DesignatorStyle {
                    visible: false,
                    ..Default::default()
                }
            }),
            id: pcb_id,
            source_component_id: source.physical_id(),
            footprint_id,
            position,
            rotation: 0.into(),
            bottom: false,
            designator: source.designator.clone(),
        };
        let pads: Vec<_> = footprint
            .map(|footprint| {
                footprint
                    .pads
                    .iter()
                    .map(|pad| {
                        let pcb_pad = PcbPad {
                            source_nc: false,
                            source_tenting: None,
                            faces: None,
                            assembly_accessible: false,
                            mask_expansion: pad.mask_expansion,
                            testpoints: [false; 4],
                            paste_expansion: pad.paste_expansion,
                            id: next_id(),
                            component_id: pcb_id,
                            footprint_pad_id: pad.id,
                            number: pad.number.clone(),
                            net_id: None,
                        };
                        pad_lookup.insert((pcb_id, pad.id), pcb_pad.id);
                        pcb_pad
                    })
                    .collect()
            })
            .unwrap_or_default();
        source_to_pcb.insert(source.physical_id(), pcb_id);
        add_dependencies.insert(source.physical_id(), row_id);
        rows.push(EcoRow {
            id: row_id,
            enabled: true,
            valid,
            reason: mapping_issue,
            dependencies: vec![],
            operation: EcoOperation::AddComponent {
                component: Box::new(component),
                pads,
            },
        });
    }
    let assigned_pads: HashSet<_> = state
        .pcb
        .pads
        .iter()
        .filter(|p| p.net_id.is_some())
        .map(|p| p.id)
        .collect();
    let mut desired = Vec::new();
    let mut compiled = HashMap::new();
    for net in board_nets(state) {
        if net.names.is_empty() && !net.wired {
            continue;
        }
        let mut member_ids = Vec::new();
        let mut dependencies = Vec::new();
        let mut invalid = false;
        for pin in &net.pins {
            let lands =
                mapped_footprint_pads(state, pin.component_id, pin.symbol_pin_id, &pin.number);
            let Some(pcb_component_id) = source_to_pcb.get(&packages[&pin.component_id]) else {
                invalid = true;
                continue;
            };
            invalid |= lands.is_empty()
                && !state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.id == pin.component_id)
                    .and_then(|c| {
                        state
                            .footprints
                            .footprints
                            .iter()
                            .find(|f| Some(f.id) == c.footprint_id)
                    })
                    .is_some_and(|f| f.details.unplaced_terminals.contains(&pin.number));
            for land in lands {
                if let Some(pad_id) = pad_lookup.get(&(*pcb_component_id, land)) {
                    member_ids.push(*pad_id);
                } else {
                    invalid = true;
                }
            }
            if let Some(row_id) = add_dependencies.get(&packages[&pin.component_id])
                && !dependencies.contains(row_id)
            {
                dependencies.push(*row_id);
            }
        }
        member_ids.sort();
        member_ids.dedup();
        if member_ids.is_empty() && !invalid {
            continue;
        }
        let name = net.names.first().cloned().unwrap_or_default();
        if name.is_empty() && !member_ids.iter().any(|p| assigned_pads.contains(p)) {
            continue;
        }
        let problem = if name.is_empty() {
            Some(
                "Name the disconnected schematic branch before updating its routed pads."
                    .to_owned(),
            )
        } else if net.names.len() > 1 {
            Some(format!(
                "Resolve conflicting schematic net names: {}",
                net.names.join(", ")
            ))
        } else {
            invalid.then(|| "One or more source pins have no mapped PCB pad".into())
        };
        if problem.is_none() {
            compiled.extend(net.drawing_ids.iter().map(|id| (*id, name.clone())));
        }
        desired.push(net_changes::Desired {
            net: Net {
                color: crate::appearance::net_color(state, &net),
                id: next_id(),
                name: if name.is_empty() {
                    "(unnamed)".into()
                } else {
                    name
                },
                preserve_loops: false,
                member_pad_ids: member_ids,
            },
            dependencies,
            problem,
        });
    }
    // A board declaration can supply an unassigned contact, but cannot
    // merge two independently named schematic nets.
    let mut assignment = HashMap::new();
    for (i, d) in desired.iter().enumerate() {
        for p in &d.net.member_pad_ids {
            assignment.insert(*p, i);
        }
    }
    let mut handled = HashSet::new();
    for source in state.schematic.components.iter().filter(|c| {
        c.part_options.on_board() && !c.part_options.jumper && handled.insert(c.physical_id())
    }) {
        let Some(&owner) = source_to_pcb.get(&source.physical_id()) else {
            continue;
        };
        let Some(f) = state
            .footprints
            .footprints
            .iter()
            .find(|f| Some(f.id) == source.footprint_id)
        else {
            continue;
        };
        let mut settings = f
            .details
            .connections()
            .inherit(&crate::connections::pins(state, source));
        if let Some(c) = state.pcb.components.iter().find(|c| c.id == owner) {
            settings = c.connections.local.inherit(&settings);
        }
        for group in settings
            .resolve(f.pads.iter().map(|p| (p.number.as_str(), p)))
            .0
        {
            let ids: Vec<_> = group
                .iter()
                .filter_map(|p| pad_lookup.get(&(owner, p.id)).copied())
                .collect();
            let nets: HashSet<_> = ids
                .iter()
                .filter_map(|id| assignment.get(id).copied())
                .collect();
            if nets.len() > 1 {
                let reason = format!(
                    "{} · conflicting nets on internally connected pads {}. Correct the wiring or Pad Connections.",
                    source.designator,
                    group
                        .iter()
                        .map(|p| p.number.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                for i in nets {
                    desired[i].problem = Some(reason.clone());
                }
            } else if let Some(&i) = nets.iter().next() {
                let d = &mut desired[i].net.member_pad_ids;
                d.extend(ids);
                d.sort_unstable();
                d.dedup();
            }
        }
    }
    // A source-declared isolated contact belongs to the physical occurrence.
    // Keep its single-pad net until an actual schematic assignment supersedes it.
    let physical_nc = state
        .pcb
        .pads
        .iter()
        .filter(|p| {
            p.source_nc
                && pad_lookup.get(&(p.component_id, p.footprint_pad_id)) == Some(&p.id)
                && source_to_pcb.values().any(|id| *id == p.component_id)
        })
        .map(|p| p.id)
        .collect::<HashSet<_>>();
    for net in &state.pcb.nets {
        if let [pad] = net.member_pad_ids.as_slice()
            && physical_nc.contains(pad)
            && !assignment.contains_key(pad)
        {
            desired.push(net_changes::Desired {
                net: net.clone(),
                dependencies: vec![],
                problem: None,
            });
        }
    }
    // A shared terminal cannot simultaneously belong to distinct compiled nets.
    let mut seen_pads = HashSet::new();
    let mut conflicts = HashSet::new();
    for id in desired.iter().flat_map(|n| &n.net.member_pad_ids) {
        if !seen_pads.insert(*id) {
            conflicts.insert(*id);
        }
    }
    for net in &mut desired {
        if let Some(pad) = net
            .net
            .member_pad_ids
            .iter()
            .find(|id| conflicts.contains(id))
        {
            net.problem = Some(format!(
                "Pad {pad} is mapped to more than one schematic net. Repair the pin mapping."
            ));
        }
    }
    if state.manifest.exact_names()
        || crate::connectivity::local_labels(state)
        || state.schematic.sheets.iter().any(|s| s.file.is_some())
    {
        let mut seen = HashSet::new();
        let mut ambiguous = HashSet::new();
        let exact = crate::connectivity::power_names(state);
        let key = |name: &str| {
            if state.manifest.exact_names() {
                name.to_owned()
            } else {
                crate::connectivity::name_key(name, &exact)
            }
        };
        for net in &desired {
            let name = key(&net.net.name);
            if !seen.insert(name.clone()) {
                ambiguous.insert(name);
            }
        }
        for net in &mut desired {
            if net.problem.is_none() && ambiguous.contains(&key(&net.net.name)) {
                net.problem = Some(format!(
                    "Separate schematic nets use the name {}. Check the sheet interface or give the local nets distinct PCB names.",
                    net.net.name
                ));
            }
        }
    }
    // Old members matter too. A broken replacement may have no proposed
    // pad for a previously wired pin. Never drop its assignment independently.
    let replacements: HashMap<_, _> = rows
        .iter()
        .filter_map(|r| match r.operation {
            EcoOperation::UpdateFootprint {
                pcb_component_id, ..
            } => Some((pcb_component_id, r.id)),
            _ => None,
        })
        .collect();
    let mut old_dependencies = HashMap::<Id, Vec<Id>>::new();
    for pad in &state.pcb.pads {
        if let Some(net) = pad.net_id
            && let Some(dep) = replacements.get(&pad.component_id)
        {
            old_dependencies.entry(net).or_default().push(*dep);
        }
    }
    // Both ends matter when a package changes type. A schematic Jumper
    // disappears from the proposed pin set, while a board Jumper can already
    // have local membership. Neither permits a partial transfer of its nets.
    let changes: HashMap<_, _> = rows
        .iter()
        .filter_map(|r| match &r.operation {
            EcoOperation::Connections {
                pcb_component_id, ..
            } => Some((*pcb_component_id, r)),
            _ => None,
        })
        .collect();
    let affected: HashMap<_, _> = pad_lookup
        .iter()
        .map(|(&(owner, _), &pad)| (owner, pad))
        .chain(state.pcb.pads.iter().map(|p| (p.component_id, p.id)))
        .filter_map(|(owner, pad)| {
            let r = changes.get(&owner)?;
            Some((pad, (r.id, r.reason.clone())))
        })
        .collect();
    let before: HashMap<_, _> = state.pcb.nets.iter().map(|n| (n.id, n)).collect();
    for mut row in net_changes::compare(state, &desired, &mut next_id) {
        let mut include = |id: &Id| {
            for &dep in old_dependencies.get(id).into_iter().flatten() {
                if !row.dependencies.contains(&dep) {
                    row.dependencies.push(dep)
                }
            }
        };
        match &row.operation {
            EcoOperation::RemoveNet { net_id } => include(net_id),
            EcoOperation::UpsertNet { net } => include(&net.id),
            EcoOperation::ReviewNets { change } => {
                for n in &change.before {
                    include(&n.id)
                }
            }
            _ => {}
        }
        let mut require = |net: &Net| {
            for (id, problem) in net
                .member_pad_ids
                .iter()
                .filter_map(|pad| affected.get(pad))
            {
                if !row.dependencies.contains(id) {
                    row.dependencies.push(*id);
                }
                if problem.is_some() {
                    row.valid = false;
                    row.reason = problem.clone();
                }
            }
        };
        match &row.operation {
            EcoOperation::RemoveNet { net_id } => require(before[net_id]),
            EcoOperation::UpsertNet { net } => {
                if let Some(old) = before.get(&net.id) {
                    require(old);
                }
                require(net);
            }
            EcoOperation::ReviewNets { change } => {
                for net in change.before.iter().chain(&change.after) {
                    require(net);
                }
            }
            _ => {}
        }
        rows.push(row)
    }
    let source_ids: HashSet<_> = state
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board())
        .map(|component| component.physical_id())
        .collect();
    for component in &state.pcb.components {
        if !source_ids.contains(&component.source_component_id)
            && component.source_component_id != component.id
        {
            let reason = links::removal_warning(state, component.id);
            rows.push(EcoRow {
                id: next_id(),
                enabled: true,
                valid: true,
                reason,
                dependencies: vec![],
                operation: EcoOperation::RemoveComponent {
                    pcb_component_id: component.id,
                },
            });
        }
    }
    // Check the intended names after all renames. Comparing against today's
    // PCB names alone misses duplicate additions and blocks legitimate swaps.
    let mut owners = HashMap::new();
    let mut duplicates = HashSet::new();
    for part in &state.schematic.components {
        if !part.part_options.on_board() || part.designator.ends_with('?') {
            continue;
        }
        let key = part.designator.trim().to_lowercase();
        if owners
            .insert(key.clone(), part.physical_id())
            .is_some_and(|id| id != part.physical_id())
        {
            duplicates.insert(key);
        }
    }
    for row in &mut rows {
        let (id, name) = match &row.operation {
            EcoOperation::AddComponent { component, .. } => (component.id, &component.designator),
            EcoOperation::UpdateDesignator {
                pcb_component_id,
                designator,
            } => (*pcb_component_id, designator),
            _ => continue,
        };
        if duplicates.contains(&name.trim().to_lowercase()) {
            row.valid = false;
            row.reason = Some(format!(
                "Duplicate physical designator {name}. Review schematic annotation."
            ));
        } else if state.pcb.components.iter().any(|c| {
            c.id != id
                && c.designator.eq_ignore_ascii_case(name)
                && !source_ids.contains(&c.source_component_id)
        }) {
            row.valid = false;
            row.reason = Some(format!(
                "PCB designator {name} already exists. Review Component Links first."
            ));
        }
    }
    let first_rule = rows.len();
    let mut sources = state.manifest.constraints.clone();
    let mut members = HashMap::new();
    if let Err(msg) = crate::requirements::validate_source(state) {
        proposal.unavailable = Some(msg);
        return proposal;
    }
    if state.manifest.managed().is_some() {
        let used: HashSet<_> = sources
            .iter()
            .filter_map(crate::requirements::group)
            .filter_map(|g| g.set)
            .collect();
        sources.retain(|r| r.scope_kind != crate::requirements::SET || used.contains(&r.scope_id));
        let names = crate::requirements::nets(state);
        for row in &mut sources {
            let Some(mut g) = crate::requirements::group(row) else {
                continue;
            };
            let mut deps = vec![];
            g.compiled.clone_from(&g.nets);
            if row.scope_kind == "source_net" {
                g.name.clone_from(&names[&row.scope_id]);
            }
            for id in &mut g.nets {
                let name = &names[id];
                if let Some((target,dep))=rows.iter().find_map(|r|match &r.operation{EcoOperation::UpsertNet{net} if net.name==*name=>Some((net.id,r.id)),_=>None}){
 *id=target;deps.push(dep);
 }else if let Some(n)=state.pcb.nets.iter().find(|n|n.name==*name) && !rows.iter().any(|r|matches!(&r.operation,EcoOperation::ReviewNets{change} if change.before.iter().any(|b|b.id==n.id))){
 *id=n.id;
 }else{proposal.unavailable=Some(format!("{}: review ambiguous or missing member {name}",g.name));return proposal}
            }
            if row.scope_kind == "class"
                && state
                    .pcb
                    .board
                    .routing
                    .classes
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(&g.name))
            {
                proposal.unavailable =
                    Some(format!("Rename local class {} before transfer", g.name));
                return proposal;
            }
            g.record_mapping();
            row.value = serde_json::to_string(&g).unwrap();
            members.insert(row.id, deps);
        }
    }
    for source in &sources {
        let existing = state.pcb.applied_constraints.iter().find(|item| {
            item.rule_id == source.rule_id
                && item.scope_kind == source.scope_kind
                && item.scope_id == source.scope_id
        });
        let target = Constraint {
            id: existing.map_or_else(&mut next_id, |item| item.id),
            ..source.clone()
        };
        if existing.is_some_and(|item| item == &target) {
            continue;
        }
        let dependencies: Vec<_> = if let Some(deps) = members.get(&source.id) {
            deps.clone()
        } else if source.scope_kind == "net" {
            rows.iter()
                .filter_map(|row| match &row.operation {
                    EcoOperation::UpsertNet { net } if net.id == source.scope_id => Some(row.id),
                    EcoOperation::ReviewNets { change }
                        if change.before.iter().any(|n| n.id == source.scope_id) =>
                    {
                        Some(row.id)
                    }
                    _ => None,
                })
                .collect()
        } else {
            vec![]
        };
        let valid = members.contains_key(&source.id) || (source.scope_kind == "project" && source.scope_id == state.manifest.id)
            || (source.scope_kind == "net" && (state.pcb.nets.iter().any(|net| net.id == source.scope_id)
                || rows.iter().any(|row| matches!(&row.operation, EcoOperation::UpsertNet { net } if net.id == source.scope_id))));
        rows.push(EcoRow {
            id: next_id(),
            enabled: true,
            valid,
            reason: (!valid).then(|| "constraint scope has no PCB target".into()),
            dependencies,
            operation: EcoOperation::UpsertConstraint { constraint: target },
        });
    }
    for target in &state.pcb.applied_constraints {
        if !sources.iter().any(|source| {
            source.rule_id == target.rule_id
                && source.scope_kind == target.scope_kind
                && source.scope_id == target.scope_id
        }) {
            rows.push(EcoRow {
                id: next_id(),
                enabled: true,
                valid: true,
                reason: None,
                dependencies: vec![],
                operation: EcoOperation::RemoveConstraint {
                    constraint_id: target.id,
                },
            });
        }
    }
    order_width_updates(&mut rows[first_rule..], &state.pcb.applied_constraints);
    link_width_changes(&mut rows[first_rule..], &state.pcb.applied_constraints);
    proposal.rows = rows;
    crate::signals::propose(state, &mut proposal, next_id());
    classes::propose(state, &mut proposal, next_id(), &compiled);
    classes::user_defined(state, &mut proposal, next_id);
    proposal
}

// A changed definition and the subscriber edits that depend on it form
// one transaction. The same applies when a project switches between legacy
// scalars and a group. Unrelated edits, including other sets, stay independent.
fn link_width_changes(changes: &mut [EcoRow], applied: &[Constraint]) {
    use crate::requirements::{GROUP, SET, WIDTH, group};
    let mut owners = HashMap::new();
    let mut links = Vec::new();
    for row in changes.iter() {
        let (id, new) = match &row.operation {
            EcoOperation::UpsertConstraint { constraint: c } => (c.id, Some(c)),
            EcoOperation::RemoveConstraint { constraint_id } => (*constraint_id, None),
            _ => continue,
        };
        for c in applied.iter().find(|c| c.id == id).into_iter().chain(new) {
            if c.scope_kind == SET || (c.scope_kind == "project" && c.rule_id == GROUP) {
                owners.insert(c.scope_id, row.id);
            }
            if let Some(key) = group(c).and_then(|g| g.set) {
                links.push((row.id, key));
            }
            if c.scope_kind == "project" && WIDTH.contains(&c.rule_id.as_str()) {
                links.push((row.id, c.scope_id));
            }
        }
    }
    for (member, key) in links {
        if let Some(&owner) = owners.get(&key) {
            for (id, dep) in [(member, owner), (owner, member)] {
                if let Some(row) = changes.iter_mut().find(|r| r.id == id)
                    && !row.dependencies.contains(&dep)
                {
                    row.dependencies.push(dep);
                }
            }
        }
    }
}

// A partial ECO must never tighten one end of a range past an existing limit.
// Arrange relaxations before tightening, depending only on conflicting values.
fn order_width_updates(rows: &mut [EcoRow], applied: &[Constraint]) {
    fn width(c: &Constraint) -> Option<(usize, i64)> {
        let index = [
            "DRC_TRACK_WIDTH",
            "TRACK_WIDTH_PREFERRED",
            "DRC_TRACK_WIDTH_MAX",
        ]
        .iter()
        .position(|id| *id == c.rule_id)?;
        let unit = if c.unit == "mil" {
            eda_model::Unit::Mil
        } else {
            eda_model::Unit::Millimeter
        };
        Some((index, eda_model::units::parse_length(&c.value, unit).ok()?))
    }
    let changes: HashMap<_, _> = rows
        .iter()
        .filter_map(|r| match &r.operation {
            EcoOperation::UpsertConstraint { constraint } => Some((constraint.id, r.id)),
            EcoOperation::RemoveConstraint { constraint_id } => Some((*constraint_id, r.id)),
            _ => None,
        })
        .collect();
    for row in rows.iter_mut() {
        let EcoOperation::UpsertConstraint { constraint: c } = &row.operation else {
            continue;
        };
        let Some((index, value)) = width(c) else {
            continue;
        };
        for old in applied
            .iter()
            .filter(|a| a.scope_id == c.scope_id && a.scope_kind == c.scope_kind)
        {
            if let Some((other, limit)) = width(old)
                && ((other < index && limit > value) || (other > index && limit < value))
            {
                if let Some(id) = changes.get(&old.id) {
                    row.dependencies.push(*id);
                } else {
                    row.valid = false;
                    row.reason = Some("Conflicting applied width limits".into());
                }
            }
        }
    }
    // In a valid range only the middle value can depend on another
    // changing limit while itself being a prerequisite.
    rows.sort_by_key(|r| match &r.operation {
        EcoOperation::UpsertConstraint { constraint } if width(constraint).is_some() => {
            if constraint.rule_id == "TRACK_WIDTH_PREFERRED" {
                1
            } else if r
                .dependencies
                .iter()
                .any(|id| changes.values().any(|v| v == id))
            {
                2
            } else {
                0
            }
        }
        _ => 0,
    });
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RowCheck {
    pub row_id: Id,
    pub valid: bool,
    pub enabled: bool,
    pub reason: Option<String>,
    pub dependencies: Vec<Id>,
}
pub fn validate_rows(proposal: &EcoProposal, enabled: &[Id]) -> Vec<RowCheck> {
    let selected: HashSet<_> = enabled.iter().copied().collect();
    // Validate prerequisites to a fixed point so linked width changes can
    // require one another even when the user disables a later row.
    let mut executable:HashSet<_>=proposal.rows.iter().filter(|r|{
        r.enabled && r.valid && selected.contains(&r.id) && !matches!(&r.operation,EcoOperation::ReviewNets{change} if change.problem().is_some())
    }).map(|r|r.id).collect();
    loop {
        let before = executable.len();
        for row in &proposal.rows {
            if row.dependencies.iter().any(|id| !executable.contains(id)) {
                executable.remove(&row.id);
            }
        }
        if executable.len() == before {
            break;
        }
    }
    proposal
        .rows
        .iter()
        .map(|row| {
            let enabled = row.enabled && selected.contains(&row.id);
            let blocked = row.dependencies.iter().find(|id| !executable.contains(*id));
            let review_problem = match &row.operation {
                EcoOperation::ReviewNets { change } => change.problem(),
                _ => None,
            };
            let valid = row.valid && blocked.is_none() && review_problem.is_none();
            RowCheck {
                row_id: row.id,
                valid,
                enabled,
                reason: row
                    .reason
                    .clone()
                    .or_else(|| review_problem.map(str::to_owned))
                    .or_else(|| {
                        blocked.map(|id| {
                            let prerequisite = proposal.rows.iter().find(|r| r.id == *id);
                            match prerequisite.map(|r| &r.operation) {
                                Some(EcoOperation::AddComponent { component, .. }) => format!(
                                    "Requires Add {} to be enabled and valid",
                                    component.designator
                                ),
                                Some(EcoOperation::UpsertNet { net }) => format!(
                                    "Requires the {} net update to be enabled and valid",
                                    net.name
                                ),
                                Some(
                                    EcoOperation::UpsertConstraint { .. }
                                    | EcoOperation::RemoveConstraint { .. },
                                ) => "Requires the related width change for consistent values and links"
                                    .into(),
                                _ => format!("Requires enabled and valid change {id}"),
                            }
                        })
                    }),
                dependencies: row.dependencies.clone(),
            }
        })
        .collect()
}

fn seed_lengths(state: &mut ProjectState, footprint: Id, pads: &[PcbPad]) {
    let Some(fp) = state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == footprint)
    else {
        return;
    };
    let lengths: HashMap<_, _> = fp
        .pads
        .iter()
        .filter_map(|p| Some((p.id, p.package_um.filter(|v| *v > 0)?)))
        .collect();
    for pad in pads {
        if let Some(&length) = lengths.get(&pad.footprint_pad_id) {
            state.pcb.board.timing.pins.entry(pad.id).or_insert(length);
        }
    }
}

pub fn execute(state: &mut ProjectState, proposal: &EcoProposal, enabled: &[Id]) -> EcoExecution {
    match preview(state, proposal, enabled) {
        Ok((trial, result)) => {
            *state = trial;
            result
        }
        Err(_) => EcoExecution {
            executed: vec![],
            pending: enabled.to_vec(),
        },
    }
}

/// Check the final selection together. Intermediate row order cannot determine
/// whether a project limit is safe after net overrides are added or removed.
pub fn preview(
    state: &ProjectState,
    proposal: &EcoProposal,
    enabled: &[Id],
) -> Result<(ProjectState, EcoExecution), String> {
    verify_selection(state, proposal, enabled)?;
    let mut trial = state.clone();
    let result = execute_verified(&mut trial, proposal, enabled);
    if trial.manifest.managed().is_some()
        || trial.pcb.applied_constraints != state.pcb.applied_constraints
        || trial.pcb.nets != state.pcb.nets
        || trial.pcb.pads != state.pcb.pads
        || trial.pcb.board.routing != state.pcb.board.routing
    {
        crate::requirements::board(&trial)?;
    }
    Ok((trial, result))
}
pub(crate) fn execute_verified(
    state: &mut ProjectState,
    proposal: &EcoProposal,
    enabled: &[Id],
) -> EcoExecution {
    if proposal.unavailable.is_some() || state.schematic.id.is_nil() || state.pcb.id.is_nil() {
        return EcoExecution {
            executed: vec![],
            pending: enabled.to_vec(),
        };
    }
    let mut executed = Vec::new();
    let mut pending = Vec::new();
    for (row, check) in proposal.rows.iter().zip(validate_rows(proposal, enabled)) {
        if !check.valid || !check.enabled {
            pending.push(row.id);
            continue;
        }
        match &row.operation {
            EcoOperation::AddComponent { component, pads } => {
                state.pcb.components.push(*component.clone());
                if let Some(fp) = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|fp| fp.id == component.footprint_id)
                {
                    state.pcb.board.primitives.extend(
                        fp.details
                            .captions
                            .iter()
                            .cloned()
                            .map(|p| crate::captions::instance(p, component)),
                    );
                }
                seed_lengths(state, component.footprint_id, pads);
                state.pcb.pads.extend(pads.iter().cloned());
            }
            EcoOperation::Assembly {
                pcb_component_id,
                policy,
                flags,
            } => {
                if let Some(c) = state
                    .pcb
                    .components
                    .iter_mut()
                    .find(|c| c.id == *pcb_component_id)
                {
                    c.placement = Some(policy.clone());
                    if c.hardware.is_some() {
                        c.hardware = Some(flags.clone());
                    }
                }
            }
            EcoOperation::Connections {
                pcb_component_id,
                settings,
            } => {
                if let Some(c) = state
                    .pcb
                    .components
                    .iter_mut()
                    .find(|c| c.id == *pcb_component_id)
                {
                    let jumpers = std::mem::take(&mut c.connections.jumpers);
                    c.connections = settings.clone();
                    c.connections.jumpers = jumpers;
                }
            }
            EcoOperation::UpdateDesignator {
                pcb_component_id,
                designator,
            } => {
                if let Some(component) = state
                    .pcb
                    .components
                    .iter_mut()
                    .find(|component| component.id == *pcb_component_id)
                {
                    component.designator.clone_from(designator);
                }
            }
            EcoOperation::UpdateFootprint {
                pcb_component_id,
                footprint_id,
                pads,
                affected_pad_ids,
                ..
            } => {
                if let Some(component) = state
                    .pcb
                    .components
                    .iter_mut()
                    .find(|component| component.id == *pcb_component_id)
                {
                    component.connections.jumpers = pads
                        .iter()
                        .filter_map(|new| {
                            let prior = state.pcb.pads.iter().find(|p| p.id == new.id)?;
                            Some((
                                new.footprint_pad_id,
                                *component.connections.jumpers.get(&prior.footprint_pad_id)?,
                            ))
                        })
                        .collect();
                    component.footprint_id = *footprint_id;
                    component.kicad_id = state
                        .footprints
                        .footprints
                        .iter()
                        .find(|f| f.id == *footprint_id)
                        .and_then(|f| f.details.kicad_id.clone());
                }
                state.pcb.board.timing.pins.retain(|id, _| {
                    !affected_pad_ids.contains(id) || pads.iter().any(|p| p.id == *id)
                });
                seed_lengths(state, *footprint_id, pads);
                state
                    .pcb
                    .pads
                    .retain(|pad| pad.component_id != *pcb_component_id);
                state.pcb.pads.extend(pads.iter().cloned());
                for net in &mut state.pcb.nets {
                    net.member_pad_ids.retain(|id| {
                        !affected_pad_ids.contains(id) || pads.iter().any(|p| p.id == *id)
                    });
                }
            }
            EcoOperation::ReviewNets { change } => change.apply(state),
            EcoOperation::UpsertNet { net } => {
                if let Some(existing) = state.pcb.nets.iter_mut().find(|old| old.id == net.id) {
                    *existing = net.clone();
                } else {
                    state.pcb.nets.push(net.clone());
                }
                for pad in &mut state.pcb.pads {
                    if pad.net_id == Some(net.id) && !net.member_pad_ids.contains(&pad.id) {
                        pad.net_id = None;
                    }
                    if net.member_pad_ids.contains(&pad.id) {
                        pad.net_id = Some(net.id);
                    }
                }
            }
            EcoOperation::RemoveComponent { pcb_component_id } => {
                state
                    .pcb
                    .board
                    .primitives
                    .retain(|p| p.caption_owner() != Some(*pcb_component_id));
                let removed: HashSet<_> = state
                    .pcb
                    .pads
                    .iter()
                    .filter(|pad| pad.component_id == *pcb_component_id)
                    .map(|pad| pad.id)
                    .collect();
                state
                    .pcb
                    .components
                    .retain(|component| component.id != *pcb_component_id);
                state
                    .pcb
                    .pads
                    .retain(|pad| pad.component_id != *pcb_component_id);
                for net in &mut state.pcb.nets {
                    net.member_pad_ids.retain(|id| !removed.contains(id));
                }
                state
                    .pcb
                    .board
                    .timing
                    .pins
                    .retain(|id, _| !removed.contains(id));
            }
            EcoOperation::RemoveNet { net_id } => {
                state.pcb.nets.retain(|net| net.id != *net_id);

                for pad in &mut state.pcb.pads {
                    if pad.net_id == Some(*net_id) {
                        pad.net_id = None;
                    }
                }
            }
            EcoOperation::DirectiveClass {
                name,
                members,
                packages,
            } => classes::update(state, name, members, packages),
            EcoOperation::GeneratedClasses { updates, remove } => {
                classes::apply(&mut state.pcb, updates, remove)
            }
            EcoOperation::DifferentialPairs { pairs } => {
                state.pcb.board.signals.pairs = pairs.clone();
            }
            EcoOperation::UpsertConstraint { constraint } => {
                if let Some(existing) = state
                    .pcb
                    .applied_constraints
                    .iter_mut()
                    .find(|item| item.id == constraint.id)
                {
                    *existing = constraint.clone();
                } else {
                    state.pcb.applied_constraints.push(constraint.clone());
                }
            }
            EcoOperation::RemoveConstraint { constraint_id } => {
                state
                    .pcb
                    .applied_constraints
                    .retain(|item| item.id != *constraint_id);
            }
        }
        executed.push(row.id);
    }
    if !executed.is_empty() {
        // A partial ECO can remove board nets before regenerating classes.
        let policy = &mut state.pcb.board.routing;
        for class in &mut policy.classes {
            if let Some(owner) = policy.user_classes.get_mut(&class.name) {
                let exists = |id: &Id| state.pcb.nets.iter().any(|n| n.id == *id);
                owner.members.retain(exists);
                owner.added.retain(exists);
            }
            if policy.generated_classes.contains_key(&class.name)
                || policy.user_classes.contains_key(&class.name)
            {
                class
                    .nets
                    .retain(|id| state.pcb.nets.iter().any(|n| n.id == *id));
            }
        }
        if let Some(scope) = &mut policy.kicad_default {
            scope
                .nets
                .retain(|id| state.pcb.nets.iter().any(|n| n.id == *id));
            policy.update_default();
        }
        policy.component_classes.retain(|_, ids| {
            ids.retain(|id| {
                state
                    .pcb
                    .components
                    .iter()
                    .any(|c| c.source_component_id == *id)
            });
            !ids.is_empty()
        });
        crate::drawings::reconcile(state);
        state.pcb.refresh_captions();
    }
    EcoExecution { executed, pending }
}

impl EcoProposal {
    pub fn requires_matching(&self) -> bool {
        let mut adds = false;
        let mut removes = false;
        let mut nets = false;
        let mut retired = false;
        for row in &self.rows {
            match &row.operation {
                EcoOperation::AddComponent { .. } => adds = true,
                EcoOperation::RemoveComponent { .. } => removes = true,
                EcoOperation::UpsertNet { .. } => nets = true,
                EcoOperation::RemoveNet { .. } => retired = true,
                EcoOperation::ReviewNets { change } if change.problem().is_some() => return true,
                _ => {}
            }
        }
        adds && removes || nets && retired
    }
}

/// Keep legacy row receipts separate from engineering object identities.
pub fn affected(before: &eda_model::Pcb, after: &eda_model::Pcb) -> Vec<Id> {
    let mut ids = vec![];
    macro_rules! changes {
        ($($field:ident).+)=>{
            {
                let mut old:HashMap<_,_>=before.$($field).+.iter().map(|x|(x.id,x)).collect();
                for item in &after.$($field).+{if old.remove(&item.id)!=Some(item){ids.push(item.id)}}
                ids.extend(old.into_keys());
            }
        }
    }
    changes!(components);
    changes!(pads);
    changes!(nets);
    changes!(tracks);
    changes!(board.primitives);
    changes!(vias);
    changes!(applied_constraints);
    if before.board.signals.pairs != after.board.signals.pairs {
        ids.push(after.id)
    }
    ids.sort();
    ids
}

/// Return live, unsuppressible evidence independently of saved reports and ERC filters.
pub fn unplaced_terminals(state: &ProjectState) -> Vec<(Id, String)> {
    let physical = crate::channels::expanded(state);
    let state = physical.as_ref();
    let mut issues = vec![];
    for c in state
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board())
    {
        let model = |id| {
            state
                .footprints
                .footprints
                .iter()
                .find(|f| Some(f.id) == id)
        };
        let current = model(c.footprint_id);
        let installed = state
            .pcb
            .components
            .iter()
            .find(|b| b.source_component_id == c.physical_id())
            .and_then(|b| model(Some(b.footprint_id)));
        let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) else {
            continue;
        };
        let origin = symbol
            .import
            .as_ref()
            .and_then(|o| model(Some(o.footprint_id)));

        if ![current, installed, origin]
            .into_iter()
            .flatten()
            .any(|f| !f.details.unplaced_terminals.is_empty())
        {
            continue;
        }
        for p in &symbol.pins {
            if let Some(f) = [current, installed, origin]
                .into_iter()
                .flatten()
                .find(|f| f.details.unplaced_terminals.contains(&p.number))
            {
                if mapped_footprint_pads(state, c.id, p.id, &p.number).is_empty() {
                    issues.push((c.id,format!("{}.{} · {} · unmapped terminal on {}. Correct the footprint or pin mapping and revalidate before manufacture.",c.designator,p.number,p.name,f.name)));
                } else if let Some(old) = installed.filter(|m| {
                    Some(m.id) != c.footprint_id && m.details.unplaced_terminals.contains(&p.number)
                }) {
                    issues.push((c.id,format!("{}.{} · {} · installed {} still lacks this terminal. Update PCB Document and revalidate before manufacture.",c.designator,p.number,p.name,old.name)));
                }
            }
        }
    }
    issues
}
pub fn terminal_blocker(state: &ProjectState) -> Option<String> {
    unplaced_terminals(state).into_iter().next().map(|(_, s)| s)
}
