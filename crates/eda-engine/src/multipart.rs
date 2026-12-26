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
    if !c.part_options.pin_assignments.is_empty() {
        let old = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .ok_or(EngineError::MissingLibraryObject)?;
        let mut assignments = std::collections::BTreeMap::new();
        for (number, a) in &c.part_options.pin_assignments {
            let p = old
                .pins
                .iter()
                .find(|p| p.number == *number)
                .ok_or(EngineError::MissingLibraryObject)?;
            let mut candidates = symbol.pins.iter().filter(|q| {
                q.position == p.position
                    && q.name == p.name
                    && q.electrical_type == p.electrical_type
                    && symbol.functions(q) == old.functions(p)
            });
            if let Some(q) = candidates.next()
                && candidates.next().is_none()
                && assignments.insert(q.number.clone(), a.clone()).is_none()
            {
                continue;
            }
            return Err(EngineError::LibraryImport(format!(
                "{} pin {number} · ambiguous assignment. Reset the pin before changing parts.",
                c.designator
            )));
        }
        c.part_options.pin_assignments = assignments;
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
    if let Some(group) = &mut c.part_options.swap_groups {
        let old = state
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == c.symbol_id)
            .ok_or(EngineError::MissingLibraryObject)?;
        let mut next = std::collections::BTreeMap::new();
        for (&id, attr) in &group.pins {
            if let Some(pin) = old.pins.iter().find(|p| p.id == id)
                && let Some(to) = symbol.pins.iter().find(|p| {
                    p.position == pin.position
                        && p.name == pin.name
                        && p.electrical_type == pin.electrical_type
                })
            {
                next.insert(to.id, attr.clone());
            }
        }
        group.pins = next;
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
        && a.annotations == b.annotations
        && a.artwork.len() == b.artwork.len()
        && a.artwork
            .iter()
            .zip(&b.artwork)
            .all(|(a, b)| a.width == b.width && a.filled == b.filled && a.vertices == b.vertices)
        && a.pins.len() == b.pins.len()
        && a.pins.iter().all(|p| {
            b.pins.iter().any(|q| {
                p.position == q.position
                    && p.name == q.name
                    && p.electrical_type == q.electrical_type
                    && p.inversion == q.inversion
                    && p.shared == q.shared
                    && p.hidden_net == q.hidden_net
                    && p.hidden == q.hidden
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
    pub lock_designator: bool,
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
    let review = crate::annotation::Review {
        strict,
        replace: true,
        starts: state
            .schematic
            .sheets
            .iter()
            .filter(|s| sheet.is_none_or(|id| id == s.id))
            .map(|s| (s.id, 1))
            .collect(),
        ..Default::default()
    };
    packing_review(state, &review)
}
pub fn packing_review(
    state: &ProjectState,
    review: &crate::annotation::Review,
) -> Vec<PackingChange> {
    let eligible = review.eligible(state);
    let symbols: HashMap<_, _> = state.symbols.symbols.iter().map(|s| (s.id, s)).collect();
    let mut grouped = std::collections::BTreeMap::<_, Vec<_>>::new();
    for c in &state.schematic.components {
        if let Some(id) = c.package_id {
            grouped.entry(id).or_default().push(c);
        }
    }
    grouped.retain(|id, cs| {
        eligible.contains(id)
            && (!review.per_sheet || cs.iter().all(|p| p.sheet_id == cs[0].sheet_id))
    });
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
        if members.iter().any(|c| c.part_options.lock_designator) {
            continue;
        }
        let first = members[0];
        for (target, owner, used) in &mut dest {
            if review.per_sheet && owner.sheet_id != first.sheet_id
                || owner.footprint_id != first.footprint_id
                || owner.part_options.on_board() != first.part_options.on_board()
                || owner.part_options.dnp != first.part_options.dnp
                || owner.part_options.exclude_from_pos_files
                    != first.part_options.exclude_from_pos_files
                || owner.part_options.exclude_from_bom != first.part_options.exclude_from_bom
                || owner.value != first.value
                || owner.part_options.matching_id != first.part_options.matching_id
                || review.strict && first.part_options.matching_id.trim().is_empty()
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
            // A distinct power section may only be combined if its
            // supply pins are actually connected or explicitly implicit.
            let floating = grouped[target].iter().chain(members).any(|c| {
                symbols.get(&c.symbol_id).is_some_and(|sym| {
                    sym.pins.iter().any(|p| {
                        matches!(
                            sym.effective_type(p, &c.part_options),
                            eda_model::schematic::ElectricalType::PowerInput
                                | eda_model::schematic::ElectricalType::PowerOutput
                        ) && sym.implicit_supply(p, &c.part_options).is_none()
                            && !crate::connectivity::compile(state).iter().any(|n| {
                                (!n.names.is_empty() || n.pins.len() > 1)
                                    && n.pins
                                        .iter()
                                        .any(|v| v.component_id == c.id && v.symbol_pin_id == p.id)
                            })
                    })
                })
            });
            if floating {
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
                } else if c.part_options.lock_part || !review.replace {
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
                // Never move a power terminal to a different physical pin.
                if sym.id != src.id
                    && src.pins.iter().any(|p| {
                        p.shared
                            || src.implicit_supply(p, &c.part_options).is_some()
                            || matches!(
                                src.effective_type(p, &c.part_options),
                                eda_model::schematic::ElectricalType::PowerInput
                                    | eda_model::schematic::ElectricalType::PowerOutput
                            )
                    })
                {
                    break;
                }
                slots.push(sym);
                plan.push(PackingChange {
                    lock_designator: owner.part_options.lock_designator,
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

/// Compare the nets of physical pins before the compiler joins the new
/// siblings. This also distinguishes two separately wired unnamed islands.
pub(crate) fn apply_packing(
    state: &mut ProjectState,
    rows: Vec<PackingChange>,
) -> Result<Vec<Id>, EngineError> {
    let plans: HashMap<_, _> = rows.iter().map(|r| (r.component_id, r)).collect();
    let affected: HashSet<_> = rows.iter().map(|r| r.package_id).collect();
    let symbols: HashMap<_, _> = state.symbols.symbols.iter().map(|s| (s.id, s)).collect();
    let parts: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c))
        .collect();
    let mut destinations = HashMap::new();
    for (i, net) in crate::connectivity::compile_islands(state, true)
        .iter()
        .enumerate()
    {
        for pin in &net.pins {
            let c = parts[&pin.component_id];
            let plan = plans.get(&c.id);
            let target = plan.map_or(c.physical_id(), |r| r.package_id);
            if !affected.contains(&target) {
                continue;
            }
            let sym = symbols
                .get(&c.symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let old = sym
                .pins
                .iter()
                .find(|p| p.id == pin.symbol_pin_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let new = if let Some(row) = plan.filter(|r| r.symbol_id != c.symbol_id) {
                symbols
                    .get(&row.symbol_id)
                    .and_then(|s| {
                        s.pins.iter().find(|p| {
                            p.position == old.position
                                && p.name == old.name
                                && p.electrical_type == old.electrical_type
                        })
                    })
                    .ok_or(EngineError::MissingLibraryObject)?
            } else {
                old
            };
            for number in new.pad_numbers() {
                if destinations
                    .insert((target, number), i)
                    .is_some_and(|other| other != i)
                {
                    return Err(EngineError::LibraryImport(format!(
                        "Packing would join separate nets on shared pin {number}. Review package connections."
                    )));
                }
            }
        }
    }
    let mut changed = vec![];
    for row in rows {
        let index = state
            .schematic
            .components
            .iter()
            .position(|p| p.id == row.component_id)
            .ok_or(EngineError::UnknownId)?;
        changed.extend(rebind(state, index, row.symbol_id)?);
        let c = &mut state.schematic.components[index];
        c.package_id = Some(row.package_id);
        c.part_options.lock_designator = row.lock_designator;
        c.designator = row.designator;
    }
    Ok(changed)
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
    for unit in &mut units {
        // New drawings can replace every geometry ID. Discard only unused
        // base decoration metadata, never an authored function list.
        unit.display
            .pin_functions
            .retain(|id, d| !d.alternatives.is_empty() || unit.pins.iter().any(|p| p.id == *id));
        crate::pin_functions::check_update(state, unit).map_err(EngineError::LibraryImport)?;
    }
    // An appearance-only change also works for unbound and single-part
    // definitions. Do not promote an ordinary symbol to a multipart family.
    let family_members = state
        .symbols
        .symbols
        .iter()
        .filter(|s| s.id == family || s.unit.is_some_and(|u| u.family == family));
    if family_members.clone().count() == units.len()
        && family_members.clone().zip(&units).all(|(old, new)| {
            let mut expected = old.clone();
            expected.display.fields.clone_from(&new.display.fields);
            expected
                .display
                .pin_functions
                .clone_from(&new.display.pin_functions);
            expected.display.pin_text.clone_from(&new.display.pin_text);
            expected == *new
        })
    {
        let ids = family_members.map(|s| s.id).collect::<Vec<_>>();
        for (slot, new) in state
            .symbols
            .symbols
            .iter_mut()
            .filter(|s| ids.contains(&s.id))
            .zip(units)
        {
            *slot = new;
        }
        return Ok(ids);
    }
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
        for g in symbol.artwork.iter().filter(|g| g.filled) {
            crate::library::check_fill(&g.vertices)?;
        }
        symbol.name.clone_from(&root.name);
        let mut source = origin.clone();
        if let Some(existing) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == symbol.id)
            .and_then(|s| s.import.as_ref())
        {
            source.references.exclude_from_sim = existing.references.exclude_from_sim;
        }
        if symbol.id != family {
            source.step_model = None;
            source.spice_models.clear();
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
                        && q.additional_pad_numbers == p.additional_pad_numbers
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

fn gate_occurrences(
    state: &ProjectState,
    first: Id,
    second: Id,
) -> Result<[&eda_model::Component; 2], EngineError> {
    let component = |id| {
        state
            .schematic
            .components
            .iter()
            .find(|c| c.id == id)
            .ok_or(EngineError::UnknownId)
    };
    let (a, b) = (component(first)?, component(second)?);
    if state
        .pcb
        .components
        .iter()
        .filter(|c| c.source_component_id == a.physical_id())
        .count()
        != 1
        || a.footprint_id != b.footprint_id
    {
        return Err(EngineError::Signal(
            "Resolve package identity or footprint differences before swapping".into(),
        ));
    }
    if a.id == b.id
        || a.package_id.is_none()
        || a.package_id != b.package_id
        || a.part_options.locked
        || b.part_options.locked
        || a.part_options.lock_part
        || b.part_options.lock_part
        || !interchangeable(state, a.symbol_id, b.symbol_id)
    {
        return Err(EngineError::LibraryImport(
            "Choose two interchangeable unlocked gates of one package".into(),
        ));
    }
    Ok([a, b])
}

fn board_terminals<'a>(
    state: &'a ProjectState,
    board: Id,
    component: Id,
    pin: Id,
    number: &str,
) -> Result<Vec<&'a eda_model::PcbPad>, EngineError> {
    let lands = crate::eco::mapped_footprint_pads(state, component, pin, number);
    if lands.is_empty() {
        return Err(EngineError::MissingLibraryObject);
    }
    lands
        .into_iter()
        .map(|land| {
            state
                .pcb
                .pads
                .iter()
                .find(|p| p.component_id == board && p.footprint_pad_id == land)
                .ok_or(EngineError::MissingLibraryObject)
        })
        .collect()
}

/// Check only the affected gates. A change elsewhere does not invalidate a swap.
pub(crate) fn check_board_assignments(
    state: &ProjectState,
    first: Id,
    second: Id,
) -> Result<(), EngineError> {
    let [a, b] = gate_occurrences(state, first, second)?;
    crate::signals::check_gates(state, a, b)?;
    let board = state
        .pcb
        .components
        .iter()
        .find(|p| {
            p.source_component_id == a.physical_id() && Some(p.footprint_id) == a.footprint_id
        })
        .ok_or(EngineError::MissingLibraryObject)?;
    verify_assignments(state, first, second, board.id)
}
fn verify_assignments(
    state: &ProjectState,
    first: Id,
    second: Id,
    board_id: Id,
) -> Result<(), EngineError> {
    for net in crate::connectivity::compile(state) {
        for pin in net
            .pins
            .iter()
            .filter(|p| p.component_id == first || p.component_id == second)
        {
            for pad in board_terminals(
                state,
                board_id,
                pin.component_id,
                pin.symbol_pin_id,
                &pin.number,
            )? {
                let actual = state
                    .pcb
                    .nets
                    .iter()
                    .find(|n| Some(n.id) == pad.net_id)
                    .map(|n| n.name.as_str());
                if net.names.len() > 1 || actual != net.names.first().map(String::as_str) {
                    return Err(EngineError::LibraryImport(format!(
                        "Pad {} and its schematic connection differ. Review the design changes before swapping.",
                        pad.number
                    )));
                }
            }
        }
    }
    Ok(())
}

// Reject even unassigned copper or an already-shorted island. Net-based
// routing groups alone miss those physical contacts.
fn isolated(state: &ProjectState, ids: &HashSet<Id>, allow_stubs: bool) -> Result<(), EngineError> {
    let all = crate::geometry::copper(state);
    let selected: Vec<_> = all.iter().filter(|p| ids.contains(&p.object_id)).collect();
    if selected
        .iter()
        .map(|p| p.object_id)
        .collect::<HashSet<_>>()
        .len()
        != ids.len()
    {
        return Err(EngineError::MissingLibraryObject);
    }
    if selected.iter().any(|p| {
        all.iter().any(|q| {
            p.object_id != q.object_id
                && (!allow_stubs || !ids.contains(&q.object_id) || p.net_id != q.net_id)
                && p.layers & q.layers != 0
                && crate::geometry::separation(p.shape, q.shape) == 0.
        })
    }) || crate::fixed_copper::contacts(state, &selected, None)
        .iter()
        .any(|group| !group.is_disjoint(ids))
    {
        return Err(EngineError::Signal(
            "Unroute all involved gate pins first. Check vias, fixed copper, planes and pours."
                .into(),
        ));
    }
    Ok(())
}
/// One click target for every physical land, including stacked and repeated pads.
pub fn interactive_pads(
    state: &ProjectState,
    first: Id,
    second: Id,
) -> Result<[Vec<Id>; 2], EngineError> {
    gate_pads(state, first, second, true)
}
pub(crate) fn gate_pads(
    state: &ProjectState,
    first: Id,
    second: Id,
    interactive: bool,
) -> Result<[Vec<Id>; 2], EngineError> {
    let [a, b] = gate_occurrences(state, first, second)?;
    let board = state
        .pcb
        .components
        .iter()
        .find(|c| c.source_component_id == a.physical_id())
        .ok_or(EngineError::UnknownId)?;
    if board.pending_gate_swap.is_some()
        || interactive
            && (board.swap_enabled != Some(true) || crate::signals::groups(state, a).is_none())
    {
        return Err(EngineError::Signal(
            "Configure both part groups, enable PCB swapping and resolve pending swaps first"
                .into(),
        ));
    }
    crate::signals::check_gates(state, a, b)?;
    check_board_assignments(state, first, second)?;
    let mut ids = HashSet::new();
    let mut pads = [vec![], vec![]];
    for (slot, c) in pads.iter_mut().zip([a, b]) {
        let sym = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .ok_or(EngineError::MissingLibraryObject)?;
        for pin in &sym.pins {
            for pad in board_terminals(state, board.id, c.id, pin.id, &pin.number)? {
                if !ids.insert(pad.id) {
                    return Err(EngineError::Signal(
                        "Shared terminals cannot be swapped interactively".into(),
                    ));
                }
                slot.push(pad.id);
            }
        }
    }
    isolated(state, &ids, false)?;
    Ok(pads)
}
pub(crate) fn stage_board_swap(
    state: &mut ProjectState,
    first: Id,
    second: Id,
) -> Result<Vec<Id>, EngineError> {
    let [a, b] = gate_occurrences(state, first, second)?;
    let board = state
        .pcb
        .components
        .iter()
        .find(|p| p.source_component_id == a.physical_id())
        .ok_or(EngineError::MissingLibraryObject)?;
    let board_id = board.id;
    crate::signals::check_gates(state, a, b)?;
    if board.swap_enabled == Some(true) && crate::signals::groups(state, a).is_none() {
        return Err(EngineError::Signal(
            "Declare a part group before swapping".into(),
        ));
    }
    if board.swap_enabled == Some(false) {
        return Err(EngineError::Signal("Swapping disabled on PCB".into()));
    }
    if board.pending_gate_swap.is_some() {
        return Err(EngineError::LibraryImport(
            "Resolve the pending swap for this package first".into(),
        ));
    }
    check_board_assignments(state, first, second)?;
    let swap = eda_model::pcb::GateSwap {
        first,
        second,
        first_symbol: a.symbol_id,
        second_symbol: b.symbol_id,
    };
    exchange_terminals(state, board_id, swap, false)
}
pub(crate) fn reverse_board_swap(
    state: &mut ProjectState,
    component: Id,
) -> Result<Vec<Id>, EngineError> {
    let board = state
        .pcb
        .components
        .iter()
        .find(|c| c.id == component)
        .ok_or(EngineError::UnknownId)?;
    let swap = board.pending_gate_swap.ok_or(EngineError::StaleEco)?;
    for (id, symbol) in [
        (swap.first, swap.first_symbol),
        (swap.second, swap.second_symbol),
    ] {
        if !state.schematic.components.iter().any(|c| {
            c.id == id && c.physical_id() == board.source_component_id && c.symbol_id == symbol
        }) {
            return Err(EngineError::StaleEco);
        }
    }
    let changed = exchange_terminals(state, component, swap, true)?;
    verify_assignments(state, swap.first, swap.second, component)?;
    Ok(changed)
}
fn exchange_terminals(
    state: &mut ProjectState,
    board_id: Id,
    swap: eda_model::pcb::GateSwap,
    reverse: bool,
) -> Result<Vec<Id>, EngineError> {
    let symbol = |id| {
        state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == id)
            .ok_or(EngineError::MissingLibraryObject)
    };
    let (left, right) = (symbol(swap.first_symbol)?, symbol(swap.second_symbol)?);
    let mut moves = HashMap::new();
    for p in &left.pins {
        let q = right
            .pins
            .iter()
            .find(|q| {
                q.position == p.position
                    && q.name == p.name
                    && q.electrical_type == p.electrical_type
                    && q.shared == p.shared
            })
            .ok_or(EngineError::InvalidGeometry)?;
        let from = board_terminals(state, board_id, swap.first, p.id, &p.number)?;
        let to = board_terminals(state, board_id, swap.second, q.id, &q.number)?;
        // check_board_assignments established a common net for every terminal in each group.
        if from[0].net_id != to[0].net_id {
            for (terminal, net) in from
                .iter()
                .map(|pad| (pad, to[0].net_id))
                .chain(to.iter().map(|pad| (pad, from[0].net_id)))
            {
                if moves
                    .insert(terminal.id, net)
                    .is_some_and(|previous| previous != net)
                {
                    return Err(EngineError::InvalidGeometry);
                }
            }
        }
    }
    let mut copper = HashMap::new();
    let owners: HashMap<_, _> = state.pcb.pads.iter().map(|p| (p.id, p.net_id)).collect();
    for island in crate::eco::routed_islands(state, &state.pcb.nets) {
        if !island.pads.iter().any(|id| moves.contains_key(id)) {
            continue;
        }
        let nets: HashSet<_> = island
            .pads
            .iter()
            .filter_map(|p| moves.get(p).or_else(|| owners.get(p)))
            .copied()
            .collect();
        let mut targets = nets.into_iter();
        let target=targets.next().flatten().filter(|_|targets.next().is_none()).ok_or_else(||EngineError::LibraryImport("A routed connection would bridge the swapped gates. Unroute that connection before swapping.".into()))?;
        copper.extend(
            island
                .tracks
                .into_iter()
                .chain(island.vias)
                .map(|id| (id, target)),
        );
    }
    let pad_ids: Vec<_> = moves.keys().copied().collect();
    let nets: Vec<_> = moves.values().flatten().copied().collect();
    crate::signals::check_assignment(state, &pad_ids, &nets)?;
    if state
        .pcb
        .tracks
        .iter()
        .any(|t| t.locked && copper.contains_key(&t.id))
        || state
            .pcb
            .vias
            .iter()
            .any(|v| v.locked && copper.contains_key(&v.id))
    {
        return Err(EngineError::Signal(
            "Unlock the attached tracks and vias before exchanging gate assignments".into(),
        ));
    }
    let ids = moves.keys().chain(copper.keys()).copied().collect();
    isolated(state, &ids, true)?;
    let mut changed = vec![board_id];
    for p in &mut state.pcb.pads {
        if let Some(net) = moves.get(&p.id) {
            p.net_id = *net;
            changed.push(p.id);
        }
    }
    for net in &mut state.pcb.nets {
        if net.member_pad_ids.iter().any(|p| moves.contains_key(p))
            || moves.values().any(|id| *id == Some(net.id))
        {
            net.member_pad_ids = state
                .pcb
                .pads
                .iter()
                .filter(|p| p.net_id == Some(net.id))
                .map(|p| p.id)
                .collect();
            net.member_pad_ids.sort();
            changed.push(net.id);
        }
    }
    for (id, net) in state
        .pcb
        .tracks
        .iter_mut()
        .map(|t| (t.id, &mut t.net_id))
        .chain(state.pcb.vias.iter_mut().map(|v| (v.id, &mut v.net_id)))
    {
        if let Some(target) = copper.get(&id) {
            *net = *target;
            changed.push(id);
        }
    }
    state
        .pcb
        .board
        .routing
        .planning
        .validate(&state.pcb)
        .map_err(|e| EngineError::Signal(e.into()))?;
    // Even touching pads with identical source nets can diverge after swap.
    isolated(state, &ids, true)?;
    state
        .pcb
        .components
        .iter_mut()
        .find(|p| p.id == board_id)
        .unwrap()
        .pending_gate_swap = (!reverse).then_some(swap);
    Ok(changed)
}
