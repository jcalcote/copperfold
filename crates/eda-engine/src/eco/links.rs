//! Physical component links are PCB-owned. A self-reference marks an explicitly
//! unlinked package, distinct from a stale source UUID after schematic deletion.
use super::*;
use crate::EngineError;

pub(crate) fn apply(
    state: &mut ProjectState,
    changes: Vec<(Id, Option<Id>)>,
) -> Result<Vec<Id>, EngineError> {
    let sources: HashSet<_> = crate::channels::occurrences(&state.schematic)
        .filter(|(c, _, _)| c.part_options.on_board())
        .map(|(_, id, _)| id)
        .collect();
    if state.pcb.components.iter().any(|c| sources.contains(&c.id)) {
        return Err(EngineError::Signal(
            "PCB identity collides with a source package".into(),
        ));
    }
    let mut ids = vec![];
    for (id, source) in changes {
        let board = state
            .pcb
            .components
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(EngineError::UnknownId)?;
        if ids.contains(&id)
            || source.is_some_and(|s| !sources.contains(&s))
            || board.pending_gate_swap.is_some()
        {
            return Err(EngineError::Signal(
                "Review the package links and resolve pending gate swaps first".into(),
            ));
        }
        board.source_component_id = source.unwrap_or(id);
        ids.push(id);
    }
    let mut seen = HashSet::new();
    if !state
        .pcb
        .components
        .iter()
        .all(|c| seen.insert(c.source_component_id))
    {
        return Err(EngineError::Signal(
            "Each source must have exactly one PCB link".into(),
        ));
    }
    Ok(ids)
}

pub(crate) fn mapping_issue(state: &ProjectState, source: &eda_model::Component) -> Option<String> {
    let Some(fp) = state
        .footprints
        .footprints
        .iter()
        .find(|f| Some(f.id) == source.footprint_id)
    else {
        return Some(format!("{} has no available footprint", source.designator));
    };
    let mut used = HashMap::new();
    for part in state
        .schematic
        .components
        .iter()
        .filter(|c| c.physical_id() == source.physical_id())
    {
        let Some(sym) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == part.symbol_id)
        else {
            return Some(format!("{} has no available symbol", part.designator));
        };
        if part.footprint_id != source.footprint_id {
            return Some("Package parts use different footprints".into());
        }
        if part.part_options.linked_hardware && !fp.valid_mounting_hole(sym) {
            return Some(format!(
                "{} needs a pinless footprint with nonplated holes or one isolated plated hole",
                part.designator
            ));
        }
        for pin in &sym.pins {
            let pads = mapped_footprint_pads(state, part.id, pin.id, &pin.number);
            let bindings = state
                .schematic
                .bindings
                .iter()
                .filter(|b| b.component_id == part.id && b.symbol_pin_id == pin.id)
                .count();
            if (pads.is_empty() && !fp.details.unplaced_terminals.contains(&pin.number))
                || pads.len() < bindings
                || pads.iter().any(|id| {
                    used.insert(*id, &pin.number)
                        .is_some_and(|n| n != &pin.number)
                })
            {
                return Some(format!(
                    "{} pin {} has a missing or conflicting pad mapping on {}",
                    source.designator, pin.number, fp.name
                ));
            }
        }
    }
    None
}

pub(crate) fn removal_warning(state: &ProjectState, component: Id) -> Option<String> {
    let ids: HashSet<_> = state
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == component)
        .map(|p| p.id)
        .collect();
    let shapes = copper(state);
    let pads = shapes
        .iter()
        .filter(|s| ids.contains(&s.object_id))
        .collect::<Vec<_>>();
    let mut touching = shapes
        .iter()
        .filter(|s| {
            !ids.contains(&s.object_id)
                && pads
                    .iter()
                    .any(|p| s.layers & p.layers != 0 && separation(p.shape, s.shape) == 0.)
        })
        .map(|s| s.object_id.to_string())
        .collect::<Vec<_>>();
    if !pads.is_empty()
        && crate::fixed_copper::contacts(state, &pads, None)
            .iter()
            .any(|g| !g.is_disjoint(&ids))
    {
        touching.push("fixed copper or pour".into());
    }
    (!touching.is_empty()).then(|| {
        format!(
            "Attached copper will remain. Review and repair after removal · {}",
            touching.join(", ")
        )
    })
}
