//! Sheet symbols reference child schematics. Interface matching is scoped
//! to that instance; an identically named port on another child is unrelated.
use crate::EngineError;
use crate::connectivity::{CompiledNet, compile, compile_islands};
use eda_model::schematic::{PortDirection, SheetSymbol, SheetTerminal};
use eda_model::{
    DocumentKind, DocumentRef, Finding, Id, NetLabel, Point, ProjectState, Severity, Wire,
};
use std::collections::{BTreeSet, HashMap, HashSet};

mod actions;
pub use actions::{Edit, can_link, relocate_symbol};
mod geometry;
use geometry::add;
pub use geometry::{edge_point, set_geometry, set_geometry_with_options};

pub const ENTRY_PITCH: i64 = 2_000_000;
pub const SYMBOL_WIDTH: i64 = 8_000_000;

fn invalid(message: &str) -> EngineError {
    EngineError::Hierarchy(message.into())
}

pub(crate) fn add_child(
    s: &mut ProjectState,
    parent: Id,
    name: &str,
    position: Point,
) -> Result<Id, EngineError> {
    add_child_document(
        s,
        parent,
        name,
        position,
        eda_format::native::SHEET.filename(name.trim()),
    )
}

pub(crate) fn add_child_document(
    s: &mut ProjectState,
    parent: Id,
    name: &str,
    position: Point,
    path: String,
) -> Result<Id, EngineError> {
    add(position, Point::new(SYMBOL_WIDTH, 2 * ENTRY_PITCH))?;
    let name = name.trim();
    if let Some(error) = s.schematic.channel_designator_error(name) {
        return Err(invalid(error));
    }

    if s.manifest
        .documents
        .iter()
        .any(|d| crate::commands::attachments::member_conflict(&d.path, &path))
    {
        return Err(invalid("A document already uses that name"));
    }
    let source = s
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == parent)
        .ok_or(EngineError::UnknownId)?;
    let file = Id::new_v4();
    let mut child = source.clone();
    child.file = Some((file, 0));
    child.id = Id::new_v4();
    child.name = name.into();
    child.page.title = name.into();
    child.symbols.clear();
    child.ports.clear();
    child.buses.clear();
    child.directives.clear();
    child.masks.clear();
    child.notes.clear();
    child.graphics.clear();
    child.pairs.clear();
    child.net_colors.clear();
    let id = child.id;
    source.symbols.push(SheetSymbol {
        annotations: Default::default(),
        channel: None,
        id: Id::new_v4(),
        child: id,
        size: None,
        position,
        entries: vec![],
    });
    s.manifest.freeze_order();
    s.manifest.documents.push(DocumentRef {
        id: file,
        kind: DocumentKind::Schematic,
        path,
        format_version: 1,
    });
    s.manifest.sync_display_order();
    s.schematic.sheets.push(child);
    Ok(id)
}

pub(crate) fn place_instance(
    s: &mut ProjectState,
    parent: Id,
    child: Id,
    name: &str,
    position: Point,
) -> Result<Id, EngineError> {
    if !s.schematic.sheets.iter().any(|p| {
        p.id == parent
            && p.symbols
                .iter()
                .any(|sym| sym.child == child && sym.channel.is_none())
    }) {
        return Err(invalid("Choose a child of this sheet"));
    }
    link_instance(s, parent, child, name, position)
}

pub(crate) fn link_instance(
    s: &mut ProjectState,
    parent: Id,
    child: Id,
    name: &str,
    position: Point,
) -> Result<Id, EngineError> {
    let name = name.trim();
    if let Some(error) = s.schematic.channel_designator_error(name) {
        return Err(invalid(error));
    }
    let source = s
        .schematic
        .sheets
        .iter()
        .find(|p| p.id == child)
        .ok_or_else(|| invalid("Choose a child sheet"))?;
    let entries = source
        .ports
        .iter()
        .enumerate()
        .map(|(i, t)| {
            Ok(SheetTerminal {
                off_sheet: false,
                hidden_reference: false,
                length: None,
                facing: Default::default(),
                id: Id::new_v4(),
                position: add(position, Point::new(0, (i as i64 + 1) * ENTRY_PITCH))?,
                ..t.clone()
            })
        })
        .collect::<Result<Vec<_>, EngineError>>()?;
    let sheet = s
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == parent)
        .ok_or_else(|| invalid("Choose a child of this sheet"))?;
    let id = Id::new_v4();
    add(
        position,
        Point::new(SYMBOL_WIDTH, (entries.len() as i64 + 2) * ENTRY_PITCH),
    )?;
    sheet.symbols.push(SheetSymbol {
        annotations: Default::default(),
        id,
        child,
        channel: Some(name.into()),
        position,
        size: None,
        entries,
    });
    Ok(id)
}

/// The candidate wire is already in the project, so names propagate from
/// remote labels and from ports on other sheets using normal compilation.
pub type WireEntry = (Id, Point, String, PortDirection);
pub fn wire_entries(state: &ProjectState, wire: &Wire) -> Result<Vec<WireEntry>, EngineError> {
    let sheet = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.id == wire.sheet_id)
        .ok_or(EngineError::UnknownId)?;
    let mut targets = vec![];
    for &point in [wire.vertices.first(), wire.vertices.last()]
        .into_iter()
        .flatten()
    {
        let mut owners = sheet
            .symbols
            .iter()
            .filter(|sym| edge_point(sym, point).ok() == Some(point));
        let Some(sym) = owners.next() else { continue };
        if owners.next().is_some() {
            return Err(invalid(
                "Overlapping sheet symbols · choose a single sheet edge",
            ));
        }
        if !sym.entries.iter().any(|t| t.position == point) {
            if targets.iter().any(|&(id, _)| id == sym.id) {
                return Err(invalid(
                    "A wire cannot create two identical entries on one symbol",
                ));
            }
            targets.push((sym.id, point));
        }
    }
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let nets = compile(state);
    let net = nets
        .iter()
        .find(|n| n.drawing_ids.contains(&wire.id))
        .ok_or(EngineError::UnknownId)?;
    let name = match net.names.as_slice() {
        [name]
            if state.manifest.exact_names()
                || (!name.trim().is_empty() && !crate::bus::indexed(name)) =>
        {
            name.clone()
        }
        [] => {
            let mut taken: HashSet<_> = nets
                .iter()
                .flat_map(|n| &n.names)
                .map(|n| state.manifest.signal_key(n))
                .collect();
            for s in &state.schematic.sheets {
                taken.extend(
                    s.ports
                        .iter()
                        .chain(s.symbols.iter().flat_map(|sym| &sym.entries))
                        .map(|t| state.manifest.signal_key(&t.name)),
                );
            }
            (1u64..)
                .map(|i| format!("Net{i}"))
                .find(|name| !taken.contains(&state.manifest.signal_key(name)))
                .unwrap()
        }
        _ => {
            return Err(invalid(
                "A sheet entry needs one unambiguous scalar net name",
            ));
        }
    };
    targets
        .into_iter()
        .map(|(id, point)| {
            let sym = sheet.symbols.iter().find(|s| s.id == id).unwrap();
            if sym
                .entries
                .iter()
                .any(|t| t.matches_name(&name, state.manifest.exact_names()))
            {
                return Err(invalid("Wire to the existing sheet entry with that name"));
            }
            let io = state
                .schematic
                .sheets
                .iter()
                .find(|p| p.id == sym.child)
                .and_then(|p| {
                    p.ports
                        .iter()
                        .find(|t| t.matches_name(&name, state.manifest.exact_names()))
                })
                .map_or(PortDirection::Unspecified, |t| t.io);
            Ok((id, point, name.clone(), io))
        })
        .collect()
}

pub(crate) fn place_terminal(
    s: &mut ProjectState,
    owner: Id,
    position: Point,
    name: &str,
    io: PortDirection,
) -> Result<Id, EngineError> {
    let id = Id::new_v4();
    let mut term = SheetTerminal {
        off_sheet: false,
        hidden_reference: false,
        length: None,
        facing: Default::default(),
        id,
        position,
        name: String::new(),
        io,
    };
    if let Some(symbol) = s
        .schematic
        .sheets
        .iter_mut()
        .flat_map(|p| &mut p.symbols)
        .find(|s| s.id == owner)
    {
        term.position = edge_point(symbol, position)?;
        if symbol.entries.iter().any(|e| e.position == term.position) {
            return Err(invalid("A sheet entry already occupies this position"));
        }
        symbol.size = Some(symbol.dimensions());
        symbol.entries.push(term);
    } else {
        let page = s
            .schematic
            .sheets
            .iter_mut()
            .find(|s| s.id == owner)
            .ok_or(EngineError::UnknownId)?;
        if page.ports.iter().any(|p| p.position == position) {
            return Err(invalid("A port already occupies this position"));
        }
        page.ports.push(term);
    }
    edit_terminal(s, id, name, io)?;
    Ok(id)
}

fn terminal_groups(s: &mut ProjectState) -> impl Iterator<Item = &mut Vec<SheetTerminal>> {
    s.schematic.sheets.iter_mut().flat_map(|p| {
        std::iter::once(&mut p.ports).chain(p.symbols.iter_mut().map(|s| &mut s.entries))
    })
}

/// Resolve the tip, independent of the port's logical I/O direction.
/// The body extends away from the connected lead or component.
pub fn port_facing(
    state: &ProjectState,
    sheet: Id,
    t: &SheetTerminal,
) -> eda_model::schematic::PortFacing {
    use eda_model::schematic::PortFacing::*;
    if t.facing != Auto {
        return t.facing;
    }
    let at = t.position;
    let toward = |p: Point| {
        if at.x.abs_diff(p.x) >= at.y.abs_diff(p.y) {
            if p.x < at.x { Left } else { Right }
        } else if p.y < at.y {
            Up
        } else {
            Down
        }
    };
    if crate::bus::declaration(state, sheet, t.position, &t.name)
        && let Some(page) = state.schematic.sheets.iter().find(|p| p.id == sheet)
        && let Some(pair) = page
            .buses
            .iter()
            .filter(|b| !b.entry)
            .flat_map(|b| b.vertices.windows(2))
            .find(|pair| pair.contains(&at))
    {
        return toward(if pair[0] == at { pair[1] } else { pair[0] });
    }
    for w in state.schematic.wires.iter().filter(|w| w.sheet_id == sheet) {
        for pair in w.vertices.windows(2) {
            if pair[0] == at {
                return toward(pair[1]);
            }
            if pair[1] == at {
                return toward(pair[0]);
            }
        }
    }
    for c in state
        .schematic
        .components
        .iter()
        .filter(|c| c.sheet_id == sheet)
    {
        if state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .is_some_and(|s| {
                s.pins.iter().any(|pin| {
                    !pin.hidden && crate::connectivity::pin_position(c, pin.position) == at
                })
            })
        {
            return toward(c.position);
        }
    }
    Right
}

pub(crate) fn face_port(
    state: &mut ProjectState,
    id: Id,
    facing: Option<eda_model::schematic::PortFacing>,
) -> Result<(), EngineError> {
    if let Some(f) = facing {
        let port = state
            .schematic
            .sheets
            .iter_mut()
            .flat_map(|s| &mut s.ports)
            .find(|t| t.id == id)
            .ok_or(EngineError::UnknownId)?;
        port.facing = f;
    }
    Ok(())
}

pub(crate) fn edit_terminal(
    s: &mut ProjectState,
    id: Id,
    name: &str,
    io: PortDirection,
) -> Result<(), EngineError> {
    let exact = s.manifest.exact_names();
    let name = if exact { name } else { name.trim() };
    if !eda_model::schematic::valid_signal(name, exact) {
        return Err(invalid("Enter a terminal name"));
    }
    crate::bus::check_declaration(name, exact)?;
    let group = terminal_groups(s)
        .find(|g| g.iter().any(|t| t.id == id))
        .ok_or(EngineError::UnknownId)?;
    if group
        .iter()
        .any(|t| t.id != id && t.matches_name(name, exact))
    {
        return Err(invalid(
            "This interface already has a terminal with that name",
        ));
    }
    let t = group.iter_mut().find(|t| t.id == id).unwrap();
    t.name = name.into();
    t.io = io;
    Ok(())
}

/// Match by the selected entry's old name, never its ordinal or position.
pub fn matching_entries(
    s: &eda_model::Schematic,
    source: Id,
    target: Id,
    exact: bool,
) -> Result<Vec<Id>, EngineError> {
    let (child, port) = s
        .sheets
        .iter()
        .find_map(|p| p.ports.iter().find(|t| t.id == source).map(|t| (p, t)))
        .ok_or(EngineError::UnknownId)?;
    let entry = s
        .instances(child.id)
        .flat_map(|p| &p.entries)
        .find(|t| t.id == target)
        .ok_or(EngineError::UnknownId)?;
    s.instances(child.id)
        .map(|p| {
            let channel = p.channel.as_ref().unwrap_or(&child.name);
            let old = p.entries.iter().find(|t| t.matches_name(&entry.name,exact)).ok_or_else(|| {
                EngineError::Hierarchy(format!(
                    "{channel} has no {} entry. Check for a prior repair and synchronize remaining symbols individually.", entry.name
                ))
            })?;
            if p.entries.iter().any(|t| t.id != old.id && t.matches_name(&port.name,exact)) {
                return Err(EngineError::Hierarchy(format!(
                    "{channel} already has a {} entry. Resolve the conflict individually before applying to all.", port.name
                )));
            }
            Ok(old.id)
        })
        .collect()
}

pub(crate) fn synchronize(s: &mut ProjectState, source: Id, target: Id) -> Result<(), EngineError> {
    let mut change = None;
    for symbol in s.schematic.sheets.iter().flat_map(|p| &p.symbols) {
        let child = s
            .schematic
            .sheets
            .iter()
            .find(|p| p.id == symbol.child)
            .ok_or(EngineError::UnknownId)?;
        for (a, b) in [
            (&symbol.entries, &child.ports),
            (&child.ports, &symbol.entries),
        ] {
            if let Some(t) = a.iter().find(|t| t.id == source)
                && b.iter().any(|t| t.id == target)
            {
                let (name, io) = (t.name.clone(), t.io);
                change = Some((name, io));
            }
        }
    }
    if let Some((name, io)) = change {
        return edit_terminal(s, target, &name, io);
    }
    Err(invalid(
        "Select an entry and port belonging to the same child sheet",
    ))
}

pub fn interface_findings(s: &ProjectState) -> Vec<Finding> {
    let mut result = Vec::new();
    for parent in &s.schematic.sheets {
        for sym in &parent.symbols {
            let Some(child) = s.schematic.sheets.iter().find(|p| p.id == sym.child) else {
                continue;
            };
            for (sheet, items, others) in [
                (parent, &sym.entries, &child.ports),
                (child, &child.ports, &sym.entries),
            ] {
                for t in items {
                    let named = || {
                        others
                            .iter()
                            .filter(|o| o.matches_name(&t.name, s.manifest.exact_names()))
                    };
                    if !named().any(|o| o.io == t.io) {
                        let child_name = sym.channel.as_ref().unwrap_or(&child.name);
                        let (local, peer) = if sheet.id == parent.id {
                            (&parent.name, child_name)
                        } else {
                            (child_name, &parent.name)
                        };
                        let detail = match named().next() {
                            Some(o) => format!("direction differs from {peer} ({:?})", o.io),
                            None => format!("has no matching sheet entry/port on {peer}"),
                        };
                        result.push(Finding {
                            foil: None,
                            width_owner: None,
                            dimensions_pm: None,
                            probe_rule: None,
                            targets: vec![],
                            rule_id: "ERC_SHEET_INTERFACE".into(),
                            severity: Severity::Error,
                            document_id: s.schematic.file_id(sheet),
                            object_ids: vec![t.id],
                            position: Some(t.position),
                            measured: None,
                            required: None,
                            explanation: format!("{local}: {} ({:?}) {detail}", t.caption(), t.io),
                        });
                    }
                }
            }
        }
    }
    result
}

type PinKey = (Id, Id);
type NetMembers = (Vec<String>, Vec<PinKey>, Vec<Id>);
fn membership(nets: &[CompiledNet], originals: &HashSet<Id>) -> BTreeSet<NetMembers> {
    nets.iter()
        .filter_map(|n| {
            let ids: Vec<_> = n
                .drawing_ids
                .iter()
                .copied()
                .filter(|id| originals.contains(id))
                .collect();
            (!ids.is_empty() || !n.pins.is_empty()).then(|| {
                (
                    n.names.clone(),
                    n.pins
                        .iter()
                        .map(|p| (p.component_id, p.symbol_pin_id))
                        .collect(),
                    ids,
                )
            })
        })
        .collect()
}

fn island_anchor(s: &ProjectState, n: &CompiledNet) -> Option<(Id, Point)> {
    if let Some(l) = s
        .schematic
        .labels
        .iter()
        .find(|l| n.drawing_ids.contains(&l.id))
    {
        return Some((l.sheet_id, l.position));
    }
    if let Some(p) = n.pins.first() {
        return Some((
            s.schematic
                .components
                .iter()
                .find(|c| c.id == p.component_id)?
                .sheet_id,
            p.position,
        ));
    }
    s.schematic
        .wires
        .iter()
        .find(|w| n.drawing_ids.contains(&w.id))
        .and_then(|w| Some((w.sheet_id, *w.vertices.first()?)))
        .or_else(|| {
            s.schematic.sheets.iter().find_map(|p| {
                p.ports
                    .iter()
                    .chain(p.symbols.iter().flat_map(|s| &s.entries))
                    .find(|t| n.drawing_ids.contains(&t.id))
                    .map(|t| (p.id, t.position))
            })
        })
}

fn sheet_path(s: &eda_model::Schematic, from: Id, to: Id) -> Result<Vec<(Id, Id)>, EngineError> {
    fn ancestors(s: &eda_model::Schematic, mut id: Id) -> Result<Vec<Id>, EngineError> {
        let mut path = vec![id];
        while let Some(p) = s
            .sheets
            .iter()
            .find(|p| p.symbols.iter().any(|sym| sym.child == id))
        {
            id = p.id;
            if path.contains(&id) {
                return Err(invalid("Recursive sheet hierarchy"));
            }
            path.push(id);
        }
        Ok(path)
    }
    let a = ancestors(s, from)?;
    let b = ancestors(s, to)?;
    let common = a
        .iter()
        .find(|id| b.contains(id))
        .ok_or_else(|| invalid("Sheets have no common parent"))?;
    Ok([a.as_slice(), b.as_slice()]
        .into_iter()
        .flat_map(|path| {
            path.windows(2)
                .take_while(|pair| pair[0] != *common)
                .map(|pair| (pair[1], pair[0]))
        })
        .collect())
}

pub(crate) fn transfer(s: &mut ProjectState, child: Id, objects: &[Id]) -> Result<(), EngineError> {
    let parent = s
        .schematic
        .sheets
        .iter()
        .find(|p| p.symbols.iter().any(|sym| sym.child == child))
        .ok_or(EngineError::UnknownId)?
        .id;
    refactor(s, parent, child, objects, None)
}

pub(crate) fn refactor(
    s: &mut ProjectState,
    source: Id,
    target: Id,
    objects: &[Id],
    position: Option<Point>,
) -> Result<(), EngineError> {
    use crate::schematic_selection::{Block, Transform};
    if source == target || !s.schematic.sheets.iter().any(|p| p.id == target) {
        return Err(invalid("Choose another sheet"));
    }
    if s.schematic.repeated(source) || s.schematic.repeated(target) {
        return Err(invalid(
            "Cannot transfer between repeated and single sheets",
        ));
    }
    let path = sheet_path(&s.schematic, source, target)?;
    let before = compile(s);
    let originals = before
        .iter()
        .flat_map(|n| n.drawing_ids.iter().copied())
        .collect();
    let expected = membership(&before, &originals);
    let mut selected: HashSet<_> = objects.iter().copied().collect();
    if selected.len() != objects.len() {
        return Err(invalid("Duplicate selection"));
    }
    if let [id] = objects
        && let Some(sym) = s
            .schematic
            .sheets
            .iter()
            .find(|p| p.id == source)
            .and_then(|p| p.symbols.iter().find(|sym| sym.id == *id))
            .cloned()
    {
        if s.schematic.repeated(sym.child)
            || sym
                .entries
                .iter()
                .any(|e| crate::bus::declaration(s, source, e.position, &e.name))
        {
            return Err(invalid("Cannot transfer repeated or bus sheet symbols"));
        }
        let moved = relocate_symbol(&sym, position.unwrap_or(sym.position))?;
        selected.extend(sym.entries.iter().map(|t| t.id));
        for sheet in &mut s.schematic.sheets {
            if sheet.id == source {
                sheet.symbols.retain(|o| o.id != *id);
            }
            if sheet.id == target {
                sheet.symbols.push(moved.clone());
            }
        }
        sheet_path(&s.schematic, source, target)?;
    } else {
        let mut block = Block::capture(s, objects)?;
        if !block.directives.is_empty() {
            return Err(invalid(
                "Copy and paste directives on the destination sheet",
            ));
        }
        if !block.masks.is_empty() {
            return Err(invalid(
                "Copy and paste the compile mask on its destination sheet",
            ));
        }
        if !block.buses.is_empty() || block.labels.iter().any(|l| crate::bus::label(s, l)) {
            return Err(invalid(
                "Place a matching bus on the destination sheet before transferring scalar objects",
            ));
        }
        let anchor = block.anchor().ok_or(EngineError::UnknownId)?;
        block.transform(
            Transform {
                anchor,
                destination: position.unwrap_or(anchor),
                rotation: 0,
            },
            s,
        )?;
        macro_rules! move_items {
            ($field:ident) => {
                for mut item in block.$field {
                    if item.sheet_id != source {
                        return Err(invalid("Selection belongs to a different sheet"));
                    }
                    item.sheet_id = target;
                    let id = item.id;
                    *s.schematic.$field.iter_mut().find(|o| o.id == id).unwrap() = item;
                }
            };
        }
        move_items!(components);
        move_items!(wires);
        move_items!(labels);
        move_items!(junctions);
    }
    let after = compile(s);
    let pieces = compile_islands(s, false);

    for n in &before {
        if !n.pins.iter().any(|p| selected.contains(&p.component_id))
            && !n.drawing_ids.iter().any(|id| selected.contains(id))
        {
            continue;
        }
        if after.iter().any(|a| {
            a.names == n.names
                && a.drawing_ids == n.drawing_ids
                && a.pins
                    .iter()
                    .map(|p| (p.component_id, p.symbol_pin_id))
                    .eq(n.pins.iter().map(|p| (p.component_id, p.symbol_pin_id)))
        }) {
            continue;
        }
        let [name] = n.names.as_slice() else {
            return Err(invalid(
                "Give a split net one unambiguous name before moving it",
            ));
        };
        let mut anchors = HashMap::new();
        for island in &pieces {
            if !island
                .drawing_ids
                .iter()
                .any(|id| n.drawing_ids.contains(id))
                && !island.pins.iter().any(|p| {
                    n.pins.iter().any(|q| {
                        q.component_id == p.component_id && q.symbol_pin_id == p.symbol_pin_id
                    })
                })
            {
                continue;
            }
            let Some((sheet, at)) = island_anchor(s, island) else {
                continue;
            };
            // Other branches remain connected through their existing interfaces.
            // A moved symbol must not rewrite the source file of its child.
            if !path.iter().any(|&(p, c)| sheet == p || sheet == c) {
                continue;
            }
            anchors.entry(sheet).or_insert(at);
            if island.pins.is_empty() && !island.wired {
                s.schematic.wires.push(Wire {
                    width_um: None,
                    color: Default::default(),
                    id: Id::new_v4(),
                    sheet_id: sheet,
                    vertices: vec![at, add(at, Point::new(ENTRY_PITCH, 0))?],
                });
            }
            if !s.schematic.labels.iter().any(|l| {
                island.drawing_ids.contains(&l.id)
                    && (if s.manifest.exact_names() {
                        &l.name == name
                    } else {
                        l.name.eq_ignore_ascii_case(name)
                    })
            }) {
                s.schematic.labels.push(NetLabel {
                    style: Default::default(),
                    color: Default::default(),
                    power: None,
                    global: false,
                    id: Id::new_v4(),
                    sheet_id: sheet,
                    position: at,
                    name: name.clone(),
                });
            }
        }
        // One symbol per intervening parent. Install all stubs first so a sheet
        // between two siblings can relay the net even if it has no component.
        let mut ports = Vec::new();
        for &(parent, child) in &path {
            let sym = s
                .schematic
                .sheets
                .iter_mut()
                .find(|p| p.id == parent)
                .unwrap()
                .symbols
                .iter_mut()
                .find(|s| s.child == child)
                .unwrap();
            if sym
                .entries
                .iter()
                .any(|t| t.matches_name(name, s.manifest.exact_names()))
            {
                continue;
            }
            let mut y = ENTRY_PITCH;
            let entry = loop {
                let p = add(sym.position, Point::new(0, y))?;
                if !sym.entries.iter().any(|e| e.position == p) {
                    break p;
                }
                y = y
                    .checked_add(ENTRY_PITCH)
                    .ok_or(EngineError::InvalidGeometry)?;
            };
            if y >= sym.dimensions().y && sym.size.is_some() {
                return Err(invalid(
                    "Enlarge the parent sheet symbol to make room for a new entry",
                ));
            }
            let stub = add(entry, Point::new(-2 * ENTRY_PITCH, 0))?;
            sym.entries.push(SheetTerminal {
                off_sheet: false,
                hidden_reference: false,
                length: None,
                facing: Default::default(),
                id: Id::new_v4(),
                name: name.clone(),
                position: entry,
                io: PortDirection::Unspecified,
            });
            s.schematic.wires.push(Wire {
                width_um: None,
                color: Default::default(),
                id: Id::new_v4(),
                sheet_id: parent,
                vertices: vec![entry, stub],
            });
            s.schematic.labels.push(NetLabel {
                style: Default::default(),
                color: Default::default(),
                power: None,
                global: false,
                id: Id::new_v4(),
                sheet_id: parent,
                position: stub,
                name: name.clone(),
            });
            anchors.entry(parent).or_insert(stub);
            ports.push(child);
        }
        for child in ports {
            let point = *anchors
                .get(&child)
                .ok_or_else(|| invalid("No child connection point for the new port"))?;
            let page = s
                .schematic
                .sheets
                .iter_mut()
                .find(|s| s.id == child)
                .unwrap();
            if !page
                .ports
                .iter()
                .any(|p| p.matches_name(name, s.manifest.exact_names()))
            {
                page.ports.push(SheetTerminal {
                    off_sheet: false,
                    hidden_reference: false,
                    length: None,
                    facing: Default::default(),
                    id: Id::new_v4(),
                    name: name.clone(),
                    position: point,
                    io: PortDirection::Unspecified,
                });
            }
        }
    }
    if membership(&compile(s), &originals) != expected {
        return Err(invalid(
            "Transfer would change pin connectivity. Choose a clear position or revise the selection",
        ));
    }
    Ok(())
}

/// Saving a new sourcing identity must also persist any native definitions it references.
/// The reverse comparison applies the same dependency to undo and discard.
fn catalog_save_links(before: &ProjectState, after: &ProjectState) -> Vec<(Id, Id)> {
    let mut links = vec![];
    if after.symbols.catalog_parts.is_empty() {
        return links;
    }
    let known: HashSet<_> = before.symbols.catalog_parts.iter().map(|p| p.id).collect();
    let footprints: HashSet<_> = before.footprints.footprints.iter().map(|p| p.id).collect();
    let mut acquired = HashSet::new();
    let mut new_patterns = HashSet::new();
    for p in after
        .symbols
        .catalog_parts
        .iter()
        .filter(|p| !known.contains(&p.id))
    {
        acquired.insert(p.id);
        if !footprints.contains(&p.footprint_id) {
            new_patterns.insert(p.footprint_id);
        }
    }
    if acquired.is_empty() {
        return links;
    }
    if !new_patterns.is_empty() {
        links.push((after.symbols.id, after.footprints.id));
    }
    if after
        .pcb
        .components
        .iter()
        .any(|p| new_patterns.contains(&p.footprint_id))
    {
        links.push((after.pcb.id, after.footprints.id));
    }
    let files: HashMap<_, _> = after
        .schematic
        .sheets
        .iter()
        .map(|s| (s.id, after.schematic.file_id(s)))
        .collect();
    for c in &after.schematic.components {
        if c.part_options
            .catalog_part
            .is_some_and(|id| acquired.contains(&id))
            && let Some(file) = files.get(&c.sheet_id)
        {
            links.push((*file, after.symbols.id));
        }
    }
    links
}

pub(crate) fn save_group(saved: &ProjectState, current: &ProjectState, ids: &[Id]) -> Vec<Id> {
    let mut result: BTreeSet<_> = ids.iter().copied().collect();
    let numbered = crate::numbering::linked(saved, current);
    if numbered.iter().any(|id| result.contains(id)) {
        result.extend(numbered);
    }
    // Saving a completed board swap also saves the changed sub-part assignments.
    if saved.pcb != current.pcb {
        let previous: HashMap<_, _> = saved
            .schematic
            .components
            .iter()
            .filter(|c| c.package_id.is_some())
            .map(|c| (c.id, c.symbol_id))
            .collect();
        let sheets: HashMap<_, _> = current
            .schematic
            .sheets
            .iter()
            .map(|s| (s.id, current.schematic.file_id(s)))
            .collect();
        let affected: BTreeSet<_> = current
            .schematic
            .components
            .iter()
            .filter(|c| {
                c.package_id.is_some() && previous.get(&c.id).is_some_and(|s| *s != c.symbol_id)
            })
            .map(|c| sheets[&c.sheet_id])
            .collect();
        if !affected.is_empty()
            && (result.contains(&current.pcb.id) || !affected.is_disjoint(&result))
        {
            result.extend(affected);
            result.insert(current.pcb.id);
        }
    }
    let catalog_links: BTreeSet<_> = catalog_save_links(saved, current)
        .into_iter()
        .chain(catalog_save_links(current, saved))
        .collect();
    if result.is_empty()
        || (catalog_links.is_empty()
            && !saved
                .schematic
                .sheets
                .iter()
                .chain(&current.schematic.sheets)
                .any(|s| s.file.is_some()))
    {
        return result.into_iter().collect();
    }
    fn locations(s: &eda_model::Schematic) -> HashMap<Id, Id> {
        let sheets: HashMap<_, _> = s.sheets.iter().map(|p| (p.id, s.file_id(p))).collect();
        s.components
            .iter()
            .map(|o| (o.id, o.sheet_id))
            .chain(s.wires.iter().map(|o| (o.id, o.sheet_id)))
            .chain(s.labels.iter().map(|o| (o.id, o.sheet_id)))
            .chain(s.junctions.iter().map(|o| (o.id, o.sheet_id)))
            .chain(
                s.sheets
                    .iter()
                    .flat_map(|p| p.symbols.iter().map(move |sym| (sym.id, p.id))),
            )
            .filter_map(|(id, sheet)| Some((id, *sheets.get(&sheet)?)))
            .collect()
    }
    let old = locations(&saved.schematic);
    let mut links: BTreeSet<_> = locations(&current.schematic)
        .into_iter()
        .filter_map(|(id, file)| {
            old.get(&id)
                .filter(|&&previous| previous != file)
                .map(|&previous| (previous, file))
        })
        .collect();
    // Reading two document generations must never duplicate a slot or give
    // siblings different package references. Group the files whose package
    // membership or shared properties changed, leaving local motion independent.
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    struct Member<'a> {
        file: Id,
        occurrence: Id,
        symbol: Id,
        reference: &'a str,
        value: &'a str,
        footprint: Option<Id>,
        locked: bool,
        matching_id: &'a str,
    }
    fn packages(s: &ProjectState) -> HashMap<Id, BTreeSet<Member<'_>>> {
        let files: HashMap<_, _> = s
            .schematic
            .sheets
            .iter()
            .map(|sheet| (sheet.id, s.schematic.file_id(sheet)))
            .collect();
        let mut result = HashMap::<_, BTreeSet<_>>::new();
        for c in &s.schematic.components {
            if let Some(package) = c.package_id {
                result.entry(package).or_default().insert(Member {
                    file: files[&c.sheet_id],
                    occurrence: c.id,
                    symbol: c.symbol_id,
                    reference: &c.designator,
                    value: &c.value,
                    footprint: c.footprint_id,
                    locked: c.part_options.lock_designator,
                    matching_id: &c.part_options.matching_id,
                });
            }
        }
        result
    }
    let before = packages(saved);
    let after = packages(current);
    for pkg in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        if before.get(pkg) != after.get(pkg) {
            let mut files = before
                .get(pkg)
                .into_iter()
                .chain(after.get(pkg))
                .flatten()
                .map(|row| row.file);
            if let Some(first) = files.next() {
                links.extend(files.filter(|f| *f != first).map(|f| (first, f)));
            }
        }
    }
    for (a, b) in links.clone() {
        let sheet = |file| {
            current
                .schematic
                .sheets
                .iter()
                .find(|p| current.schematic.file_id(p) == file)
        };
        if let (Some(src), Some(dst)) = (sheet(a), sheet(b))
            && let Ok(path) = sheet_path(&current.schematic, src.id, dst.id)
        {
            for (parent, child) in path {
                let file = |id| {
                    current.schematic.file_id(
                        current
                            .schematic
                            .sheets
                            .iter()
                            .find(|p| p.id == id)
                            .unwrap(),
                    )
                };
                links.insert((file(parent), file(child)));
            }
        }
    }
    for (a, b) in [(current, saved), (saved, current)] {
        for p in &a.schematic.sheets {
            for sym in &p.symbols {
                if !b.schematic.sheets.iter().any(|s| s.id == sym.child)
                    && let Some(child) = a.schematic.sheets.iter().find(|s| s.id == sym.child)
                {
                    links.insert((a.manifest.id, a.schematic.file_id(p)));
                    if current
                        .manifest
                        .documents
                        .iter()
                        .any(|d| d.id == a.schematic.file_id(child))
                    {
                        links.insert((a.manifest.id, a.schematic.file_id(child)));
                    }
                }
            }
        }
    }
    links.extend(catalog_links);
    loop {
        let n = result.len();
        for &(a, b) in &links {
            if result.contains(&a) || result.contains(&b) {
                result.extend([a, b]);
            }
        }
        if n == result.len() {
            break;
        }
    }
    result.into_iter().collect()
}
