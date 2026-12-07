//! Physical-package edits retain independent schematic occurrence IDs.
use crate::EngineError;
use eda_model::{Id, ProjectState, Symbol};
use std::collections::{HashMap, HashSet};

pub(crate) fn rebind(
    state: &mut ProjectState,
    index: usize,
    symbol_id: Id,
) -> Result<Vec<Id>, EngineError> {
    let c = &mut state.schematic.components[index];
    let symbol = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == symbol_id)
        .ok_or(EngineError::MissingLibraryObject)?;
    let mut changed = vec![c.id];
    if c.symbol_id == symbol_id {
        return Ok(changed);
    }
    state.schematic.bindings.retain(|b| {
        if b.component_id == c.id {
            changed.push(b.id);
            false
        } else {
            true
        }
    });
    if let Some(id) = c.footprint_id {
        let fp = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == id)
            .ok_or(EngineError::MissingLibraryObject)?;
        crate::commands::bind_library_pins(
            symbol,
            fp,
            c.id,
            &mut state.schematic.bindings,
            &mut changed,
        )?;
    }
    c.symbol_id = symbol_id;
    Ok(changed)
}

fn compatible(a: &Symbol, b: &Symbol) -> bool {
    let (Some(x), Some(y)) = (a.unit, b.unit) else {
        return false;
    };
    x.family == y.family
        && x.style == y.style
        && a.pins.len() == b.pins.len()
        && a.pins.iter().all(|p| {
            b.pins.iter().any(|q| {
                p.position == q.position
                    && p.name == q.name
                    && p.electrical_type == q.electrical_type
                    && p.inversion == q.inversion
            })
        })
}
pub fn interchangeable(s: &ProjectState, a: Id, b: Id) -> bool {
    let symbol = |id| s.symbols.symbols.iter().find(|t| t.id == id);
    symbol(a)
        .zip(symbol(b))
        .is_some_and(|(a, b)| compatible(a, b))
}

pub struct PackingChange {
    pub component_id: Id,
    pub package_id: Id,
    pub symbol_id: Id,
    pub current: String,
    pub designator: String,
    pub proposed: String,
}

/// Fill numbered packages first. Keep intentionally grouped unannotated siblings
/// together by treating each source package as one candidate for packing.
pub fn packing(state: &ProjectState, sheet: Option<Id>, strict: bool) -> Vec<PackingChange> {
    let symbols: HashMap<_, _> = state.symbols.symbols.iter().map(|s| (s.id, s)).collect();
    let mut grouped = std::collections::BTreeMap::<_, Vec<_>>::new();
    for c in &state.schematic.components {
        if let Some(id) = c.package_id {
            grouped.entry(id).or_default().push(c);
        }
    }
    let mut dest: Vec<_> = grouped
        .iter()
        .filter(|(_, cs)| !cs[0].designator.ends_with('?') && !cs[0].designator.is_empty())
        .map(|(&id, cs)| {
            (
                id,
                cs[0],
                cs.iter()
                    .filter_map(|c| symbols.get(&c.symbol_id).copied())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    dest.sort_by_key(|(id, c, _)| (&c.designator, *id));
    let mut changes = vec![];
    'package: for members in grouped
        .values()
        .filter(|cs| cs[0].designator.ends_with('?') || cs[0].designator.is_empty())
    {
        if members
            .iter()
            .any(|c| c.part_options.lock_designator || sheet.is_some_and(|s| s != c.sheet_id))
        {
            continue;
        }
        let first = members[0];
        for (target, owner, used) in &mut dest {
            if owner.footprint_id != first.footprint_id
                || owner.value != first.value
                || owner.part_options.matching_id != first.part_options.matching_id
                || strict && first.part_options.matching_id.is_empty()
            {
                continue;
            }
            if state
                .manifest
                .variants
                .values()
                .any(|v| v.parts.get(&owner.physical_id()) != v.parts.get(&first.physical_id()))
            {
                continue;
            }
            let mut slots = used.clone();
            let mut plan = vec![];
            for c in members {
                let Some(src) = symbols.get(&c.symbol_id) else {
                    break;
                };
                let Some(u) = src.unit else { break };
                if symbols
                    .get(&owner.symbol_id)
                    .and_then(|s| s.unit)
                    .is_none_or(|v| v.family != u.family)
                {
                    break;
                }
                let sym = if !slots.iter().any(|s| s.overlaps_unit(src)) {
                    Some(*src)
                } else if c.part_options.lock_part {
                    None
                } else {
                    state
                        .symbols
                        .symbols
                        .iter()
                        .filter(|candidate| {
                            compatible(src, candidate)
                                && !slots.iter().any(|s| s.overlaps_unit(candidate))
                        })
                        .min_by_key(|s| s.unit.unwrap().number)
                };
                let Some(sym) = sym else { break };
                slots.push(sym);
                plan.push(PackingChange {
                    component_id: c.id,
                    package_id: *target,
                    symbol_id: sym.id,
                    current: src.part_designator(&c.designator),
                    designator: owner.designator.clone(),
                    proposed: sym.part_designator(&owner.designator),
                });
            }
            if plan.len() == members.len() {
                *used = slots;
                changes.extend(plan);
                continue 'package;
            }
        }
        dest.push((
            first.physical_id(),
            first,
            members
                .iter()
                .filter_map(|c| symbols.get(&c.symbol_id).copied())
                .collect(),
        ));
    }
    changes
}

/// Replace the unit definitions together so a pin can move between units without
/// an intermediate invalid library. Preserve placed endpoints and stable IDs.
pub(crate) fn update_definitions(
    state: &mut ProjectState,
    family: Id,
    mut units: Vec<Symbol>,
) -> Result<Vec<Id>, EngineError> {
    let reject = |message: &str| EngineError::LibraryImport(message.into());
    let root = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == family)
        .ok_or(EngineError::MissingLibraryObject)?
        .clone();
    let origin = root
        .import
        .as_ref()
        .ok_or_else(|| reject("Choose a component with a mapped footprint"))?;
    let old: HashSet<_> = state
        .symbols
        .symbols
        .iter()
        .filter(|s| s.id == family || s.unit.is_some_and(|u| u.family == family))
        .map(|s| s.id)
        .collect();
    if !units
        .iter()
        .any(|s| s.id == family && s.unit.is_some_and(|u| u.style == 1))
    {
        return Err(reject(
            "Keep the original component and a normal part in its library",
        ));
    }
    for symbol in &mut units {
        let u = symbol
            .unit
            .ok_or_else(|| reject("Missing unit definition"))?;
        if u.family != family || u.number == 0 || u.style == 0 || symbol.pins.is_empty() {
            return Err(reject(
                "Provide a numbered unit, display mode and at least one pin",
            ));
        }
        symbol.name.clone_from(&root.name);
        let mut source = origin.clone();
        if symbol.id != family {
            source.step_model = None;
        }
        symbol.import = Some(source);
    }
    for c in state
        .schematic
        .components
        .iter()
        .filter(|c| old.contains(&c.symbol_id))
    {
        let previous = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .unwrap();
        let new = units.iter().find(|s| s.id == c.symbol_id).ok_or_else(|| {
            reject("Remove or reassign placed instances before deleting their unit")
        })?;
        if previous.unit.map(|u| (u.family, u.number, u.style))
            != new.unit.map(|u| (u.family, u.number, u.style))
            || previous.pins.len() != new.pins.len()
            || previous.pins.iter().any(|p| {
                !new.pins.iter().any(|q| {
                    q.id == p.id
                        && q.number == p.number
                        && q.position == p.position
                        && q.hidden_net == p.hidden_net
                        && q.shared == p.shared
                })
            })
        {
            return Err(reject(
                "A placed unit must retain its part, hotspots and pad assignments",
            ));
        }
    }
    let mut ids: Vec<_> = old.iter().copied().collect();
    ids.extend(units.iter().map(|s| s.id));
    ids.sort_unstable();
    ids.dedup();
    state.symbols.symbols.retain(|s| !old.contains(&s.id));
    state.symbols.symbols.extend(units);
    eda_format::project_io::validate_project(state)
        .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
    Ok(ids)
}
