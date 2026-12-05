//! One sheet symbol instantiates one child schematic. Interface matching is scoped
//! to that instance; an identically named port on another child is unrelated.
use crate::EngineError;
use crate::connectivity::{CompiledNet, compile, compile_islands};
use eda_model::schematic::{PortDirection, SheetSymbol, SheetTerminal};
use eda_model::{
    DocumentKind, DocumentRef, Finding, Id, NetLabel, Point, ProjectState, Severity, Wire,
};
use std::collections::{BTreeSet, HashMap, HashSet};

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
    let name = name.trim();
    if name.is_empty()
        || name.len() > 72
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
    {
        return Err(invalid(
            "Use letters, digits, spaces, underscores or hyphens for the sheet name",
        ));
    }
    let path = format!("{name}.edasch");
    if s.manifest
        .documents
        .iter()
        .any(|d| d.path.eq_ignore_ascii_case(&path))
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
    let id = child.id;
    source.symbols.push(SheetSymbol {
        id: Id::new_v4(),
        child: id,
        position,
        entries: vec![],
    });
    s.manifest.documents.push(DocumentRef {
        id: file,
        kind: DocumentKind::Schematic,
        path,
        format_version: 1,
    });
    s.schematic.sheets.push(child);
    Ok(id)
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
        term.position = Point::new(
            symbol.position.x,
            symbol
                .position
                .y
                .checked_add((symbol.entries.len() as i64 + 1) * ENTRY_PITCH)
                .ok_or(EngineError::InvalidGeometry)?,
        );
        symbol.entries.push(term);
    } else {
        let page = s
            .schematic
            .sheets
            .iter_mut()
            .find(|s| s.id == owner && s.file.is_some())
            .ok_or(EngineError::UnknownId)?;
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

pub(crate) fn edit_terminal(
    s: &mut ProjectState,
    id: Id,
    name: &str,
    io: PortDirection,
) -> Result<(), EngineError> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(invalid("Enter a terminal name"));
    }
    let group = terminal_groups(s)
        .find(|g| g.iter().any(|t| t.id == id))
        .ok_or(EngineError::UnknownId)?;
    if group
        .iter()
        .any(|t| t.id != id && t.name.eq_ignore_ascii_case(name))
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
                    if !others
                        .iter()
                        .any(|o| o.name.eq_ignore_ascii_case(&t.name) && o.io == t.io)
                    {
                        result.push(Finding {
                            rule_id: "ERC_SHEET_INTERFACE".into(),
                            severity: Severity::Error,
                            document_id: s.schematic.file_id(sheet),
                            object_ids: vec![t.id],
                            position: Some(t.position),
                            measured: None,
                            required: None,
                            explanation: format!(
                                "{}: {} ({:?}) has no matching sheet entry/port on {}",
                                sheet.name,
                                t.name,
                                t.io,
                                if sheet.id == parent.id {
                                    &child.name
                                } else {
                                    &parent.name
                                }
                            ),
                        });
                    }
                }
            }
        }
    }
    result
}

type PinKey = (Id, Id);
fn membership(nets: &[CompiledNet]) -> BTreeSet<(Vec<String>, Vec<PinKey>)> {
    nets.iter()
        .filter(|n| !n.pins.is_empty())
        .map(|n| {
            (
                n.names.clone(),
                n.pins
                    .iter()
                    .map(|p| (p.component_id, p.symbol_pin_id))
                    .collect(),
            )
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
            s.schematic
                .labels
                .iter()
                .find(|l| n.drawing_ids.contains(&l.id))
                .map(|l| (l.sheet_id, l.position))
        })
}

pub(crate) fn transfer(s: &mut ProjectState, child: Id, objects: &[Id]) -> Result<(), EngineError> {
    let (parent, symbol) = s
        .schematic
        .sheets
        .iter()
        .find_map(|p| {
            p.symbols
                .iter()
                .find(|sym| sym.child == child)
                .map(|sym| (p.id, sym.clone()))
        })
        .ok_or(EngineError::UnknownId)?;
    let before = compile(s);
    let expected = membership(&before);
    let selected: HashSet<_> = objects.iter().copied().collect();
    let mut remaining = selected.clone();
    if selected.is_empty() {
        return Err(invalid("Select schematic objects to move"));
    }
    macro_rules! transfer_items {
        ($items:ident) => {
            for item in &mut s.schematic.$items {
                if remaining.remove(&item.id) {
                    if item.sheet_id != parent {
                        return Err(invalid("Select objects on the parent sheet"));
                    }
                    item.sheet_id = child;
                }
            }
        };
    }
    transfer_items!(components);
    transfer_items!(wires);
    transfer_items!(labels);
    transfer_items!(junctions);
    if !remaining.is_empty() {
        return Err(EngineError::UnknownId);
    }
    let mut pin_net = HashMap::new();
    let mut object_net = HashMap::new();
    for (i, n) in before.iter().enumerate() {
        for p in &n.pins {
            pin_net.insert((p.component_id, p.symbol_pin_id), i);
        }
        for id in &n.drawing_ids {
            object_net.insert(*id, i);
        }
    }
    let mut fragments = vec![Vec::new(); before.len()];
    for island in compile_islands(s, false) {
        let owner = island
            .pins
            .first()
            .and_then(|p| pin_net.get(&(p.component_id, p.symbol_pin_id)))
            .or_else(|| island.drawing_ids.iter().find_map(|id| object_net.get(id)));
        if let Some(&i) = owner
            && let Some((sheet, at)) = island_anchor(s, &island)
        {
            fragments[i].push((sheet, at, island.names));
        }
    }
    let mut entries = symbol.entries;
    let mut ports = Vec::new();
    for (n, mut pieces) in before.iter().zip(fragments) {
        if !pieces.iter().any(|p| p.0 == parent) || !pieces.iter().any(|p| p.0 == child) {
            continue;
        }
        if !n.pins.iter().any(|p| selected.contains(&p.component_id))
            && !n.drawing_ids.iter().any(|id| selected.contains(id))
        {
            continue;
        }
        let [name] = n.names.as_slice() else {
            return Err(invalid(
                "Give each net crossing the sheet boundary one unambiguous label first",
            ));
        };
        pieces.sort_by_key(|p| (p.0, p.1.y, p.1.x));
        let existing = entries.iter().any(|e| e.name.eq_ignore_ascii_case(name));
        let single_child = pieces.iter().filter(|p| p.0 == child).count() == 1;
        let mut first_child = !existing;
        for (sheet, at, names) in pieces {
            if sheet != parent && sheet != child {
                continue;
            }
            if sheet == child && first_child {
                ports.push(SheetTerminal {
                    id: Id::new_v4(),
                    position: at,
                    name: name.clone(),
                    io: PortDirection::Unspecified,
                });
                first_child = false;
                if single_child {
                    continue;
                }
            }
            if !names.iter().any(|v| v.eq_ignore_ascii_case(name)) {
                s.schematic.labels.push(NetLabel {
                    id: Id::new_v4(),
                    sheet_id: sheet,
                    position: at,
                    name: name.clone(),
                });
            }
        }
        if !existing {
            let y = symbol
                .position
                .y
                .checked_add((entries.len() as i64 + 1) * ENTRY_PITCH)
                .ok_or(EngineError::InvalidGeometry)?;
            let entry = Point::new(symbol.position.x, y);
            let stub = Point::new(
                entry
                    .x
                    .checked_sub(2 * ENTRY_PITCH)
                    .ok_or(EngineError::InvalidGeometry)?,
                y,
            );
            s.schematic.wires.push(Wire {
                id: Id::new_v4(),
                sheet_id: parent,
                vertices: vec![stub, entry],
            });
            s.schematic.labels.push(NetLabel {
                id: Id::new_v4(),
                sheet_id: parent,
                position: stub,
                name: name.clone(),
            });
            entries.push(SheetTerminal {
                id: Id::new_v4(),
                position: entry,
                name: name.clone(),
                io: PortDirection::Unspecified,
            });
        }
    }
    s.schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == child)
        .ok_or(EngineError::UnknownId)?
        .ports
        .extend(ports);
    s.schematic
        .sheets
        .iter_mut()
        .flat_map(|p| &mut p.symbols)
        .find(|sym| sym.child == child)
        .unwrap()
        .entries = entries;
    if membership(&compile(s)) != expected {
        return Err(invalid(
            "Transfer would change pin connectivity. Check the selection and sheet symbol clearance",
        ));
    }
    Ok(())
}

pub(crate) fn save_group(saved: &ProjectState, current: &ProjectState, ids: &[Id]) -> Vec<Id> {
    let mut result: BTreeSet<_> = ids.iter().copied().collect();
    if result.is_empty()
        || !saved
            .schematic
            .sheets
            .iter()
            .chain(&current.schematic.sheets)
            .any(|s| s.file.is_some())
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
