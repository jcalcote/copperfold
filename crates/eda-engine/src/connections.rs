//! Electrical links inside one package, separate from copper geometry.
use eda_model::{
    BoardComponent, Component, Footprint, Id, ProjectState,
    connections::{BoardConnections, Connections},
};
use std::collections::{BTreeMap, HashMap, HashSet};

pub fn pins(s: &ProjectState, c: &Component) -> Connections {
    s.symbols
        .symbols
        .iter()
        .find(|sym| sym.id == c.symbol_id)
        .map_or_else(
            || c.part_options.pin_connections.clone(),
            |sym| {
                c.part_options
                    .pin_connections
                    .inherit(&sym.display.pin_connections)
            },
        )
}
pub fn pads(c: &BoardComponent, f: &Footprint) -> Connections {
    if c.connections.source_board {
        return c.connections.local.clone();
    }
    c.connections
        .local
        .inherit(&f.details.connections())
        .inherit(&c.connections.from_symbol)
}
pub fn jumper(c: &BoardComponent, f: &Footprint, id: Id) -> u16 {
    c.connections
        .jumpers
        .get(&id)
        .or_else(|| f.details.jumpers.get(&id))
        .copied()
        .unwrap_or_default()
}
type Resolved<T> = (Vec<Vec<T>>, Vec<(Id, String)>);
pub(crate) fn pin_groups(s: &ProjectState) -> Resolved<(Id, Id)> {
    let symbols: HashMap<_, _> = s.symbols.symbols.iter().map(|x| (x.id, x)).collect();
    let mut owners = HashMap::<_, Vec<_>>::new();
    for c in &s.schematic.components {
        if let Some(sym) = symbols.get(&c.symbol_id)
            && (!sym.display.pin_connections.absent() || !c.part_options.pin_connections.absent())
        {
            owners.entry(c.physical_id()).or_default().push((c, *sym));
        }
    }
    let mut edges = vec![];
    let mut issues = vec![];
    for parts in owners.values() {
        let (c, sym) = parts[0];
        let spec = c
            .part_options
            .pin_connections
            .inherit(&sym.display.pin_connections);
        let (links, errors) = spec.resolve(parts.iter().flat_map(|(part, unit)| {
            unit.pins
                .iter()
                .map(|p| (p.number.as_str(), (part.id, p.id)))
        }));
        edges.extend(links);
        issues.extend(
            errors
                .into_iter()
                .map(|msg| (c.id, format!("{} Pin Connections · {msg}", c.designator))),
        );
    }
    (edges, issues)
}

pub fn discrete_groups(c: &BoardComponent, f: &Footprint) -> BTreeMap<u16, Vec<Id>> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    if c.connections.discrete {
        for p in &f.pads {
            let id = jumper(c, f, p.id);
            if (1..=1000).contains(&id) && !p.number.trim().is_empty() {
                groups.entry(id).or_default().push(p.id);
            }
        }
    }
    groups
}
fn links(c: &BoardComponent, f: &Footprint) -> (Vec<Vec<Id>>, Vec<String>) {
    let (mut groups, mut issues) =
        pads(c, f).resolve(f.pads.iter().map(|p| (p.number.as_str(), p.id)));
    if c.connections.discrete {
        let discrete = discrete_groups(c, f);
        if discrete.is_empty() || discrete.values().any(|p| p.len() < 2) {
            issues.push(
                "Set matching nonzero Jumper IDs (1–1000) on at least two pads per jumper.".into(),
            );
        }
        groups.extend(discrete.into_values().filter(|p| p.len() > 1));
    }
    (groups, issues)
}
pub(crate) fn board_groups(s: &ProjectState) -> Resolved<Id> {
    let mut edges = vec![];
    let mut issues = vec![];
    let footprints: HashMap<_, _> = s.footprints.footprints.iter().map(|f| (f.id, f)).collect();
    let by_land: HashMap<_, _> = s
        .pcb
        .pads
        .iter()
        .map(|p| ((p.component_id, p.footprint_pad_id), p))
        .collect();
    for c in &s.pcb.components {
        let Some(&f) = footprints.get(&c.footprint_id) else {
            continue;
        };
        let (groups, errors) = links(c, f);
        let issue = |msg: String| (c.id, format!("{} Pad Connections · {msg}", c.designator));
        issues.extend(errors.into_iter().map(issue));
        for group in groups {
            let members: Vec<_> = group
                .iter()
                .filter_map(|id| by_land.get(&(c.id, *id)))
                .collect();
            if members.len() != group.len() || members.iter().any(|p| p.net_id != members[0].net_id)
            {
                issues.push(issue(format!(
                    "Missing pad or conflicting nets at {}. Repair the assignments before routing.",
                    members
                        .iter()
                        .map(|p| p.number.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            } else {
                edges.push(members.iter().map(|p| p.id).collect());
            }
        }
    }
    (edges, issues)
}

/// Combine geometric islands only for routing obligations.
pub fn routing_groups(s: &ProjectState, members: &[&crate::geometry::Copper]) -> Vec<usize> {
    let mut groups = crate::pours::groups(s, members);
    let Some(net) = members.first().and_then(|m| m.net_id) else {
        return groups;
    };
    let mut owners = HashSet::new();
    let mut by_land = HashMap::new();
    for p in s.pcb.pads.iter().filter(|p| p.net_id == Some(net)) {
        owners.insert(p.component_id);
        by_land.insert((p.component_id, p.footprint_pad_id), p.id);
    }
    let mut index = HashMap::new();
    for c in s.pcb.components.iter().filter(|c| owners.contains(&c.id)) {
        let Some(f) = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
        else {
            continue;
        };
        for group in links(c, f).0 {
            if index.is_empty() {
                index.extend(members.iter().enumerate().map(|(i, m)| (m.object_id, i)));
            }
            let Some(joined) = group
                .iter()
                .map(|id| Some(groups[*index.get(by_land.get(&(c.id, *id))?)?]))
                .collect::<Option<HashSet<_>>>()
            else {
                continue;
            };
            if let Some(first) = joined.iter().min() {
                for g in &mut groups {
                    if joined.contains(g) {
                        *g = *first;
                    }
                }
            }
        }
    }
    groups
}

pub(crate) fn transfer(s: &ProjectState, c: &Component) -> BoardConnections {
    BoardConnections {
        discrete: c.part_options.jumper,
        from_symbol: pins(s, c),
        comment: c
            .part_options
            .jumper
            .then(|| c.part_options.comment.clone())
            .flatten(),
        ..Default::default()
    }
}

use crate::{Command, EngineError, commands::ApplyEffects};
use eda_model::{PcbPad, Point};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Edit {
    Symbol {
        symbol: Id,
        settings: Connections,
    },
    Pins {
        component: Id,
        settings: Connections,
        discrete: bool,
        footprint: Option<Id>,
        comment: Option<String>,
    },
    Footprint {
        footprint: Id,
        settings: Connections,
        jumpers: BTreeMap<Id, u16>,
    },
    Pads {
        #[serde(default)]
        reset: bool,
        component: Id,
        settings: Connections,
        discrete: bool,
        footprint: Id,
        comment: Option<String>,
        jumpers: BTreeMap<Id, u16>,
    },
    Net {
        pad: Id,
        net: Option<Id>,
    },
    Display {
        visible: bool,
        component: Option<Id>,
        net: Option<Id>,
    },
    Place {
        footprint: Id,
        designator: String,
        position: Point,
        copy: Option<Id>,
    },
    Remove {
        component: Id,
    },
    BackAnnotate {
        component: Id,
    },
}
fn fail(msg: impl Into<String>) -> EngineError {
    EngineError::Signal(msg.into())
}
fn validate(settings: &Connections, numbers: &[String]) -> Result<(), EngineError> {
    if let Some(msg) = settings
        .resolve(numbers.iter().map(|n| (n.as_str(), ())))
        .1
        .first()
    {
        return Err(fail(msg));
    }
    Ok(())
}
fn check_model(
    f: &Footprint,
    settings: &Connections,
    jumpers: &BTreeMap<Id, u16>,
) -> Result<(), EngineError> {
    validate(
        settings,
        &f.pads.iter().map(|p| p.number.clone()).collect::<Vec<_>>(),
    )?;
    if jumpers.iter().any(|(id, n)| {
        *n > 1000
            || !f
                .pads
                .iter()
                .any(|p| p.id == *id && !p.number.trim().is_empty())
    }) {
        return Err(fail("Choose numbered pads and Jumper IDs from 0 to 1000."));
    }
    Ok(())
}
fn model(s: &ProjectState, fp: Id) -> Result<&Footprint, EngineError> {
    s.footprints
        .footprints
        .iter()
        .find(|f| f.id == fp)
        .ok_or(EngineError::MissingLibraryObject)
}
fn owner(s: &ProjectState, id: Id) -> Result<&BoardComponent, EngineError> {
    s.pcb
        .components
        .iter()
        .find(|c| c.id == id)
        .ok_or(EngineError::UnknownId)
}
pub(crate) fn check_part(
    s: &ProjectState,
    c: &Component,
    fp: Option<Id>,
    discrete: bool,
    settings: &Connections,
) -> Result<(), EngineError> {
    let mut numbers = vec![];
    for part in s
        .schematic
        .components
        .iter()
        .filter(|p| p.physical_id() == c.physical_id())
    {
        if part.part_options.locked {
            return Err(fail("Unlock the package before editing connections."));
        }
        let sym = s
            .symbols
            .symbols
            .iter()
            .find(|v| v.id == part.symbol_id)
            .ok_or(EngineError::UnknownId)?;
        numbers.extend(sym.pins.iter().map(|p| p.number.clone()));
    }
    if discrete {
        let f = model(s, fp.ok_or_else(|| fail("Choose a Jumper footprint."))?)?;
        if !c.part_options.on_board()
            || c.part_options.exclude_from_bom
            || f.pads.len() < 2
            || numbers.len() != f.pads.len()
            || !numbers
                .iter()
                .all(|n| f.pads.iter().filter(|p| p.number == *n).count() == 1)
        {
            return Err(fail(
                "Use an on-board BOM component with matching numbered pins and pads.",
            ));
        }
    }
    validate(settings, &numbers)
}
pub fn pending(s: &ProjectState, b: &BoardComponent) -> bool {
    b.connections.discrete
        && s.schematic.components.iter().any(|p| {
            p.physical_id() == b.source_component_id
                && (!p.part_options.jumper
                    || p.footprint_id != Some(b.footprint_id)
                    || p.part_options.comment != b.connections.comment)
        })
}
pub(crate) fn check_pin_conflict(s: &ProjectState) -> Result<(), EngineError> {
    let (edges, _) = pin_groups(s);
    if edges.is_empty() {
        return Ok(());
    }
    let terminals: HashSet<_> = edges.into_iter().flatten().collect();
    for net in crate::connectivity::compile(s) {
        if net.names.len() < 2 {
            continue;
        }
        let names: Vec<_> = net
            .pins
            .iter()
            .filter(|p| terminals.contains(&(p.component_id, p.symbol_pin_id)))
            .filter_map(|p| {
                Some(format!(
                    "{}.{}",
                    s.schematic
                        .components
                        .iter()
                        .find(|c| c.id == p.component_id)?
                        .designator,
                    p.number
                ))
            })
            .collect();
        if !names.is_empty() {
            return Err(fail(format!(
                "{} · conflicting schematic nets {}. Correct the names or Pin Connections.",
                names.join(", "),
                net.names.join(", ")
            )));
        }
    }
    Ok(())
}
fn set_pins(
    s: &mut ProjectState,
    id: Id,
    settings: Connections,
    discrete: bool,
    fp: Option<Id>,
    comment: Option<String>,
) -> Result<ApplyEffects, EngineError> {
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.id == id)
        .ok_or(EngineError::UnknownId)?;
    check_part(s, c, fp, discrete, &settings)?;
    let key = c.physical_id();
    let changed = c.footprint_id != fp;
    if changed && !discrete {
        return Err(fail(
            "Use the component model selector to change a standard footprint.",
        ));
    }
    for p in s
        .schematic
        .components
        .iter_mut()
        .filter(|p| p.physical_id() == key)
    {
        if p.part_options.lock_value && p.part_options.comment != comment {
            return Err(fail("Unlock Comment before changing it."));
        }
        p.part_options.pin_connections = settings.clone();
        p.part_options.jumper = discrete;
        p.part_options.comment = comment.clone();
    }
    if changed {
        let effects = crate::commands::apply(
            s,
            Command::SetComponent {
                component_id: id,
                designator: None,
                value: None,
                footprint_id: Some(fp),
            },
        )?;
        check_pin_conflict(s)?;
        return Ok(effects);
    }
    check_pin_conflict(s)?;
    Ok((vec![id], vec![s.schematic.id], vec![]))
}
pub(crate) fn apply(s: &mut ProjectState, mut edit: Edit) -> Result<ApplyEffects, EngineError> {
    match &mut edit {
        Edit::Pins { settings, .. }
        | Edit::Symbol { settings, .. }
        | Edit::Footprint { settings, .. }
        | Edit::Pads { settings, .. } => settings.normalize(),
        _ => {}
    }
    let mut changed = vec![];
    let mut docs = vec![s.pcb.id];
    let mut check = vec![];
    match edit {
        Edit::Symbol { symbol, settings } => {
            let root = s
                .symbols
                .symbols
                .iter()
                .find(|x| x.id == symbol)
                .ok_or(EngineError::UnknownId)?;
            let family = root.unit.map(|u| u.family);
            let same = |sym: &eda_model::Symbol| {
                sym.id == symbol || family.is_some() && sym.unit.map(|u| u.family) == family
            };
            validate(
                &settings,
                &s.symbols
                    .symbols
                    .iter()
                    .filter(|sym| same(sym))
                    .flat_map(|sym| sym.pins.iter().map(|p| p.number.clone()))
                    .collect::<Vec<_>>(),
            )?;
            for sym in s.symbols.symbols.iter_mut().filter(|sym| same(sym)) {
                sym.display.pin_connections = settings.clone();
                changed.push(sym.id);
            }
            docs = vec![s.symbols.id];
        }
        Edit::Pins {
            component,
            settings,
            discrete,
            footprint,
            comment,
        } => return set_pins(s, component, settings, discrete, footprint, comment),
        Edit::BackAnnotate { component } => {
            let b = owner(s, component)?;
            if !pending(s, b) {
                return Err(fail("No pending jumper change."));
            }
            let c = s
                .schematic
                .components
                .iter()
                .find(|c| c.physical_id() == b.source_component_id)
                .ok_or(EngineError::UnknownId)?;
            return set_pins(
                s,
                c.id,
                c.part_options.pin_connections.clone(),
                true,
                Some(b.footprint_id),
                b.connections.comment.clone(),
            );
        }
        Edit::Footprint {
            footprint,
            settings,
            jumpers,
        } => {
            check_model(model(s, footprint)?, &settings, &jumpers)?;
            let f = s
                .footprints
                .footprints
                .iter_mut()
                .find(|f| f.id == footprint)
                .unwrap();
            f.details.duplicate_pad_numbers_are_jumpers = settings.duplicates;
            f.details.jumper_pad_groups = settings.groups;
            f.details.jumpers = jumpers;
            changed.push(footprint);
            docs = vec![s.footprints.id];
            check.extend(
                s.pcb
                    .components
                    .iter()
                    .filter(|b| b.footprint_id == footprint)
                    .map(|b| b.id),
            );
        }
        Edit::Pads {
            reset,
            component,
            settings,
            discrete,
            footprint,
            comment,
            jumpers,
        } => {
            let b = owner(s, component)?;
            let f = model(s, footprint)?;
            check_model(f, &settings, &jumpers)?;
            if !discrete && jumpers != b.connections.jumpers {
                return Err(fail("Set Component Type to Jumper before editing pad IDs."));
            }
            if footprint != b.footprint_id {
                if !discrete || f.pads.len() < 2 {
                    return Err(fail("Choose a compatible jumper footprint."));
                }
                let mut pads = vec![];
                for old in s.pcb.pads.iter().filter(|p| p.component_id == component) {
                    let mut candidates = f.pads.iter().filter(|p| p.number == old.number);
                    let pad = candidates
                        .next()
                        .ok_or_else(|| fail("Missing pad on new jumper."))?;
                    if candidates.next().is_some()
                        || pads.iter().any(|p: &PcbPad| p.number == old.number)
                    {
                        return Err(fail("Ambiguous jumper pad numbers."));
                    }
                    pads.push(PcbPad {
                        footprint_pad_id: pad.id,
                        mask_expansion: pad.mask_expansion,
                        paste_expansion: pad.paste_expansion,
                        ..old.clone()
                    });
                }
                if pads.len() != f.pads.len()
                    || !crate::eco::detached_routes(s, component, footprint, &pads).is_empty()
                {
                    return Err(fail(
                        "Check jumper length and attached routes before changing models.",
                    ));
                }
                let b = s
                    .pcb
                    .components
                    .iter_mut()
                    .find(|b| b.id == component)
                    .unwrap();
                b.footprint_id = footprint;
                b.kicad_id = s
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == footprint)
                    .and_then(|f| f.details.kicad_id.clone());
                s.pcb.pads.retain(|p| p.component_id != component);
                s.pcb.pads.extend(pads);
            }
            let b = s
                .pcb
                .components
                .iter_mut()
                .find(|b| b.id == component)
                .unwrap();
            b.connections.discrete = discrete;
            b.connections.source_board &=
                !reset && (!settings.absent() || b.connections.local.absent());
            b.connections.local = settings;
            b.connections.jumpers = jumpers;
            b.connections.comment = comment;
            changed.push(component);
            check.push(component);
        }
        Edit::Net { pad, net } => {
            let p = s
                .pcb
                .pads
                .iter()
                .find(|p| p.id == pad)
                .ok_or(EngineError::UnknownId)?;
            let b = owner(s, p.component_id)?;
            if !b.connections.discrete
                || net.is_some_and(|id| !s.pcb.nets.iter().any(|n| n.id == id))
            {
                return Err(fail("Choose a jumper pad and a loaded net."));
            }
            let f = model(s, b.footprint_id)?;
            let groups = links(b, f).0;
            let mut lands = HashSet::from([p.footprint_pad_id]);
            loop {
                let count = lands.len();
                for g in &groups {
                    if g.iter().any(|id| lands.contains(id)) {
                        lands.extend(g);
                    }
                }
                if lands.len() == count {
                    break;
                }
            }
            changed.extend(
                s.pcb
                    .pads
                    .iter()
                    .filter(|p| p.component_id == b.id && lands.contains(&p.footprint_pad_id))
                    .map(|p| p.id),
            );
            assign(s, &changed, net);
        }
        Edit::Display {
            visible,
            component,
            net,
        } => {
            if component.is_some() && net.is_some()
                || net.is_some_and(|id| !s.pcb.nets.iter().any(|n| n.id == id))
                || component.is_some_and(|id| {
                    !s.pcb
                        .components
                        .iter()
                        .any(|c| c.id == id && c.connections.discrete)
                })
            {
                return Err(fail("Choose a loaded net or jumper component."));
            }
            for b in s
                .pcb
                .components
                .iter_mut()
                .filter(|b| b.connections.discrete && component.is_none_or(|id| id == b.id))
            {
                let Some(f) = s
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == b.footprint_id)
                else {
                    continue;
                };
                for (id, lands) in discrete_groups(b, f) {
                    if net.is_none()
                        || s.pcb.pads.iter().any(|p| {
                            p.component_id == b.id
                                && p.net_id == net
                                && lands.contains(&p.footprint_pad_id)
                        })
                    {
                        if visible {
                            b.connections.hidden.remove(&id);
                        } else {
                            b.connections.hidden.insert(id);
                        }
                    }
                }
                changed.push(b.id);
            }
        }
        Edit::Place {
            footprint,
            designator,
            position,
            copy,
        } => {
            if designator.trim().is_empty()
                || s.pcb
                    .components
                    .iter()
                    .any(|b| b.designator.eq_ignore_ascii_case(&designator))
            {
                return Err(fail("Choose an unused designator."));
            }
            let f = model(s, footprint)?;
            if f.pads.is_empty() {
                return Err(fail("Choose a footprint with pads."));
            }
            let id = Id::new_v4();
            let mut b = BoardComponent {
                placement: None,
                standalone: None,
                hardware: None,
                id,
                source_component_id: id,
                designator,
                position,
                footprint_id: footprint,
                rotation: 0.into(),
                bottom: false,
                kicad_id: f.details.kicad_id.clone(),
                fab_references: None,
                legend: None,
                connections: Default::default(),
                condensed: false,
                swap_enabled: None,
                pending_gate_swap: None,
            };
            if let Some(original) = copy {
                let other = owner(s, original)?;
                if other.footprint_id != footprint {
                    return Err(fail("Copy must use the same footprint."));
                }
                b.connections = other.connections.clone();
                b.bottom = other.bottom;
                b.rotation = other.rotation;
            }
            let pads: Vec<_> = f
                .pads
                .iter()
                .map(|p| PcbPad {
                    source_nc: false,
                    id: Id::new_v4(),
                    component_id: id,
                    footprint_pad_id: p.id,
                    number: p.number.clone(),
                    net_id: None,
                    source_tenting: None,
                    faces: None,
                    assembly_accessible: false,
                    testpoints: [false; 4],
                    mask_expansion: p.mask_expansion,
                    paste_expansion: p.paste_expansion,
                })
                .collect();
            let captions: Vec<_> = f
                .details
                .captions
                .iter()
                .cloned()
                .map(|p| crate::captions::instance(p, &b))
                .collect();
            if let Some(id) = copy {
                let original = owner(s, id)?;
                let annotations = s
                    .pcb
                    .board
                    .primitives
                    .iter()
                    .filter(|p| p.mark.is_some() && p.caption_owner() == Some(id))
                    .map(|p| {
                        let mut item = p.clone();
                        item.id = Id::new_v4();
                        item.mark.as_mut().unwrap().owner = Some(b.id);
                        crate::captions::carry_dimension(
                            p,
                            &mut item,
                            original,
                            &b,
                            &s.pcb.board.drawings,
                        );
                        item
                    })
                    .collect::<Vec<_>>();
                s.pcb.board.primitives.extend(annotations);
            }
            s.pcb.board.primitives.extend(captions);
            s.pcb.pads.extend(pads);
            s.pcb.components.push(b);
            changed.push(id);
        }
        Edit::Remove { component } => {
            let b = owner(s, component)?;
            if !b.connections.discrete && b.source_component_id != b.id {
                return Err(fail("Remove the source component through Update PCB."));
            }
            if let Some(reason) = crate::eco::links::removal_warning(s, component) {
                return Err(fail(reason));
            }
            let ids: HashSet<_> = s
                .pcb
                .pads
                .iter()
                .filter(|p| p.component_id == component)
                .map(|p| p.id)
                .collect();
            s.pcb.components.retain(|c| c.id != component);
            s.pcb.pads.retain(|p| p.component_id != component);
            s.pcb
                .board
                .primitives
                .retain(|p| p.caption_owner() != Some(component));
            s.pcb.board.timing.pins.retain(|id, _| !ids.contains(id));
            for n in &mut s.pcb.nets {
                n.member_pad_ids.retain(|id| !ids.contains(id));
            }
            changed.push(component);
        }
    }
    let before = changed.len();
    for id in check {
        propagate(s, id, &mut changed)?;
    }
    if changed.len() != before && !docs.contains(&s.pcb.id) {
        docs.push(s.pcb.id);
    }
    if docs.contains(&s.schematic.id) || docs.contains(&s.symbols.id) {
        check_pin_conflict(s)?;
    }
    Ok((changed, docs, vec![]))
}
fn assign(s: &mut ProjectState, ids: &[Id], net: Option<Id>) {
    for n in &mut s.pcb.nets {
        n.member_pad_ids.retain(|id| !ids.contains(id));
        if Some(n.id) == net {
            n.member_pad_ids.extend_from_slice(ids);
            n.member_pad_ids.sort_unstable();
        }
    }
    for p in s.pcb.pads.iter_mut().filter(|p| ids.contains(&p.id)) {
        p.net_id = net;
    }
}
fn propagate(s: &mut ProjectState, id: Id, changed: &mut Vec<Id>) -> Result<(), EngineError> {
    let b = owner(s, id)?;
    let groups = links(b, model(s, b.footprint_id)?).0;
    loop {
        let count = changed.len();
        for group in &groups {
            let members: Vec<_> = s
                .pcb
                .pads
                .iter()
                .filter(|p| p.component_id == id && group.contains(&p.footprint_pad_id))
                .collect();
            let nets: HashSet<_> = members.iter().filter_map(|p| p.net_id).collect();
            if nets.len() > 1 {
                return Err(fail(format!(
                    "{} · pads {} have conflicting nets. Correct the assignment first.",
                    owner(s, id)?.designator,
                    members
                        .iter()
                        .map(|p| p.number.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
            if let Some(net) = nets.iter().next() {
                let missing: Vec<_> = members
                    .iter()
                    .filter(|p| p.net_id.is_none())
                    .map(|p| p.id)
                    .collect();
                if !missing.is_empty() {
                    assign(s, &missing, Some(*net));
                    changed.extend(missing);
                }
            }
        }
        if changed.len() == count {
            break;
        }
    }
    Ok(())
}
