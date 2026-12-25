//! A display change keeps the same physical terminals, including any pad swaps.
use crate::{EngineError, commands, component_library::updates::connections, schematic_selection};
use eda_model::{Id, ProjectState, Symbol};
use std::collections::HashMap;

pub fn mode_pin_map(old: &Symbol, new: &Symbol) -> Result<HashMap<Id, Id>, EngineError> {
    let unit = old
        .unit
        .filter(|u| new.unit.is_some_and(|v| v.same_slot(*u)))
        .ok_or(EngineError::InvalidGeometry)?;
    let fail = |number: &str, reason: &str| {
        EngineError::LibraryImport(format!(
            "{} unit {} · {} pin {number} {reason}. Check the library mapping before switching.",
            old.name,
            unit.suffix(),
            new.mode_label()
        ))
    };
    let mut ids = HashMap::new();
    for p in &old.pins {
        let q = new
            .pins
            .iter()
            .find(|q| q.number == p.number)
            .ok_or_else(|| fail(&p.number, "is missing"))?;
        if p.name != q.name
            || p.electrical_type != q.electrical_type
            || p.shared != q.shared
            || p.hidden_net != q.hidden_net
            || p.hidden != q.hidden
            || p.required != q.required
            || p.additional_pad_numbers != q.additional_pad_numbers
        {
            return Err(fail(
                &p.number,
                "has a different name, role, visibility or pad mapping",
            ));
        }
        ids.insert(p.id, q.id);
    }
    if let Some(extra) = new
        .pins
        .iter()
        .find(|q| !old.pins.iter().any(|p| p.number == q.number))
    {
        return Err(fail(&extra.number, "is extra"));
    }
    if ids.len() != new.pins.len() || ids.is_empty() {
        return Err(EngineError::InvalidGeometry);
    }
    Ok(ids)
}

pub(crate) fn switch(
    state: &mut ProjectState,
    component: Id,
    style: u16,
) -> Result<Vec<Id>, EngineError> {
    let index = state
        .schematic
        .components
        .iter()
        .position(|c| c.id == component)
        .ok_or(EngineError::UnknownId)?;
    let c = state.schematic.components[index].clone();
    let symbols = &state.symbols.symbols;
    let old = symbols
        .iter()
        .find(|s| s.id == c.symbol_id)
        .ok_or(EngineError::MissingLibraryObject)?;
    let unit = old.unit.ok_or(EngineError::InvalidGeometry)?;
    if unit.style == style {
        return Ok(vec![]);
    }
    let new = symbols
        .iter()
        .find(|s| {
            s.unit
                .is_some_and(|u| u.same_slot(unit) && u.style == style)
        })
        .ok_or_else(|| {
            EngineError::LibraryImport(format!(
                "{} unit {} has no mode {style}. Select another mode.",
                c.designator,
                unit.suffix()
            ))
        })?;
    let ids = mode_pin_map(old, new)?;
    for p in &old.pins {
        let q = new
            .pins
            .iter()
            .find(|q| q.id == ids[&p.id])
            .ok_or(EngineError::MissingLibraryObject)?;
        if old.active_function(p, &c.part_options) != new.active_function(q, &c.part_options) {
            return Err(EngineError::LibraryImport(format!(
                "{} pin {} · incompatible active function. Reset the pin or match definitions before switching.",
                c.designator, p.number
            )));
        }
    }
    let mut moved = HashMap::new();
    for p in old.pins.iter().filter(|p| !p.hidden) {
        let q = new
            .pins
            .iter()
            .find(|q| q.id == ids[&p.id])
            .ok_or(EngineError::MissingLibraryObject)?;
        let at = |point| commands::translated_pin(c.position, point, c.rotation, c.mirrored);
        let to = at(q.position)?;
        if moved
            .insert(at(p.position)?, to)
            .is_some_and(|previous| previous != to)
        {
            return Err(EngineError::LibraryImport(format!(
                "{} pin {} shares a hotspot. Separate coincident pins in the library first.",
                c.designator, p.number
            )));
        }
    }
    moved.retain(|a, b| a != b);
    let attached =
        schematic_selection::pin_labels(state, c.sheet_id, &[component].into_iter().collect());
    let contacts = connections::capture(state, &c, &ids);
    let mut islands = schematic_selection::islands(state, &Default::default());
    for (_, pins) in &mut islands.nets {
        for (owner, pin) in pins.iter_mut() {
            if *owner == component {
                *pin = *ids.get(pin).ok_or(EngineError::MissingLibraryObject)?;
            }
        }
        pins.sort();
    }
    islands.nets.sort();
    let mut changed = vec![component];
    for b in state
        .schematic
        .bindings
        .iter_mut()
        .filter(|b| b.component_id == component)
    {
        b.symbol_pin_id = *ids
            .get(&b.symbol_pin_id)
            .ok_or(EngineError::MissingLibraryObject)?;
        changed.push(b.id);
    }
    let next = &mut state.schematic.components[index];
    next.symbol_id = new.id;
    if let Some(mut group) = c.part_options.swap_groups.clone().or_else(|| {
        state
            .symbols
            .swap_groups
            .get(&old.id)
            .cloned()
            .map(Box::new)
    }) {
        group.pins = group
            .pins
            .into_iter()
            .map(|(id, value)| {
                ids.get(&id)
                    .map(|&target| (target, value))
                    .ok_or(EngineError::MissingLibraryObject)
            })
            .collect::<Result<_, _>>()?;
        next.part_options.swap_groups = Some(group);
    }
    if !moved.is_empty() {
        changed.extend(commands::refit_replacement(
            state, component, c.sheet_id, &moved,
        ));
        for label in &mut state.schematic.labels {
            if attached.iter().any(|l| l.id == label.id)
                && let Some(&to) = moved.get(&label.position)
            {
                label.position = to;
                changed.push(label.id);
            }
        }
    }
    if contacts != connections::capture(state, &c, &HashMap::new())
        || islands != schematic_selection::islands(state, &Default::default())
    {
        return Err(EngineError::LibraryImport(format!(
            "{} unit {} · switching modes would change pin contacts. Move the surrounding wires or labels and retry.",
            c.designator,
            unit.suffix()
        )));
    }
    Ok(changed)
}
