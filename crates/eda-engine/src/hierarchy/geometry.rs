//! Editing a symbol outline and its electrical terminals.
use super::*;

#[derive(Clone, Copy)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}
pub(super) fn add(a: Point, b: Point) -> Result<Point, EngineError> {
    Ok(Point::new(
        a.x.checked_add(b.x).ok_or(EngineError::InvalidGeometry)?,
        a.y.checked_add(b.y).ok_or(EngineError::InvalidGeometry)?,
    ))
}
fn edge(symbol: &SheetSymbol, p: Point) -> Result<Edge, EngineError> {
    let a = symbol.position;
    let b = add(a, symbol.dimensions())?;
    Ok([
        (a.x.abs_diff(p.x), Edge::Left),
        (b.x.abs_diff(p.x), Edge::Right),
        (a.y.abs_diff(p.y), Edge::Top),
        (b.y.abs_diff(p.y), Edge::Bottom),
    ]
    .into_iter()
    .min_by_key(|e| e.0)
    .unwrap()
    .1)
}
fn on_edge(symbol: &SheetSymbol, p: Point, side: Edge) -> Result<Point, EngineError> {
    let a = symbol.position;
    let b = add(a, symbol.dimensions())?;
    let x = p.x.clamp(a.x, b.x);
    let y = p.y.clamp(a.y, b.y);
    Ok(match side {
        Edge::Left => Point::new(a.x, y),
        Edge::Right => Point::new(b.x, y),
        Edge::Top => Point::new(x, a.y),
        Edge::Bottom => Point::new(x, b.y),
    })
}
pub fn edge_point(symbol: &SheetSymbol, p: Point) -> Result<Point, EngineError> {
    on_edge(symbol, p, edge(symbol, p)?)
}

struct TerminalMotion {
    id: Id,
    old: Point,
    new: Point,
    side: Edge,
}

/// Rebuild from the original sheet for each preview and commit. A labeled entry
/// stub belongs to the entry; a port sitting on a real pin leaves that pin fixed.
pub fn set_geometry(
    s: &mut ProjectState,
    id: Id,
    at: Point,
    size: Option<Point>,
) -> Result<(), EngineError> {
    set_geometry_with_options(s, id, at, size, true).map(|_| ())
}

pub fn set_geometry_with_options(
    s: &mut ProjectState,
    id: Id,
    at: Point,
    size: Option<Point>,
    optimize_wires: bool,
) -> Result<Vec<Id>, EngineError> {
    use crate::schematic_selection::{Transform, islands, reposition_with_options};
    if let Some(port) = s
        .schematic
        .sheets
        .iter()
        .flat_map(|sheet| &sheet.ports)
        .find(|t| t.id == id)
    {
        if size.is_some() {
            return Err(EngineError::InvalidGeometry);
        }
        let t = Transform {
            anchor: port.position,
            destination: at,
            rotation: 0,
        };
        return reposition_with_options(
            s,
            &[id],
            t,
            true,
            crate::commands::DragOptions::on_sheet(optimize_wires),
        );
    }
    let source = s
        .schematic
        .sheets
        .iter()
        .any(|p| !p.buses.is_empty())
        .then(|| (s.schematic.clone(), crate::bus::analyze(s).taps));
    let mut moves = Vec::new();
    let mut sheet_id = None;
    let physical = compile_islands(s, false);
    let signature = islands(s, &HashSet::new());
    for sheet in &mut s.schematic.sheets {
        for sym in &mut sheet.symbols {
            if sym.id == id {
                let old = sym.clone();
                let dims = size.unwrap_or_else(|| sym.dimensions());
                if dims.x < ENTRY_PITCH || dims.y < ENTRY_PITCH {
                    return Err(invalid("Sheet symbol is too small"));
                }
                add(at, dims)?;
                sym.position = at;
                sym.size = Some(dims);
                for (i, t) in old.entries.iter().enumerate() {
                    let side = edge(&old, t.position)?;
                    let new = if size.is_some() {
                        // Retain absolute positions along the edge during resize.
                        if on_edge(sym, t.position, side)? != t.position {
                            return Err(invalid("Resize a free edge, or move the entry first"));
                        }
                        t.position
                    } else {
                        let offset = Point::new(
                            t.position
                                .x
                                .checked_sub(old.position.x)
                                .ok_or(EngineError::InvalidGeometry)?,
                            t.position
                                .y
                                .checked_sub(old.position.y)
                                .ok_or(EngineError::InvalidGeometry)?,
                        );
                        add(at, offset)?
                    };
                    moves.push(TerminalMotion {
                        id: t.id,
                        old: t.position,
                        new,
                        side,
                    });
                    sym.entries[i].position = new;
                }
            } else if let Some(i) = sym.entries.iter().position(|t| t.id == id) {
                if size.is_some() {
                    return Err(EngineError::InvalidGeometry);
                }
                let side = edge(sym, at)?;
                let new = on_edge(sym, at, side)?;
                moves.push(TerminalMotion {
                    id,
                    old: sym.entries[i].position,
                    new,
                    side,
                });
                sym.entries[i].position = new;
            } else {
                continue;
            }
            if sym
                .entries
                .iter()
                .map(|e| e.position)
                .collect::<HashSet<_>>()
                .len()
                != sym.entries.len()
            {
                return Err(invalid("Two entries would occupy the same point"));
            }
            sheet_id = Some(sheet.id);
            break;
        }
        if sheet_id.is_some() {
            break;
        }
    }
    let sheet = sheet_id.ok_or(EngineError::UnknownId)?;
    let mut bridges = HashSet::new();
    for m in moves.into_iter().filter(|m| m.old != m.new) {
        let Some(net) = physical.iter().find(|n| n.drawing_ids.contains(&m.id)) else {
            continue;
        };
        if net.pins.is_empty() && net.drawing_ids.len() == 1 {
            continue;
        }
        if net.pins.is_empty()
            && net.drawing_ids.len() == 3
            && let Some(w) = s.schematic.wires.iter_mut().find(|w| {
                net.drawing_ids.contains(&w.id)
                    && w.vertices.len() == 2
                    && w.vertices.contains(&m.old)
            })
            && let Some(l) = s.schematic.labels.iter_mut().find(|l| {
                net.drawing_ids.contains(&l.id)
                    && l.position != m.old
                    && w.vertices.contains(&l.position)
            })
        {
            let len = i64::try_from(
                l.position
                    .x
                    .abs_diff(m.old.x)
                    .max(l.position.y.abs_diff(m.old.y)),
            )
            .map_err(|_| EngineError::InvalidGeometry)?;
            let tail = add(
                m.new,
                match m.side {
                    Edge::Left => Point::new(-len, 0),
                    Edge::Right => Point::new(len, 0),
                    Edge::Top => Point::new(0, -len),
                    Edge::Bottom => Point::new(0, len),
                },
            )?;
            l.position = tail;
            for p in &mut w.vertices {
                *p = if *p == m.old { m.new } else { tail };
            }
            continue;
        }
        let mut vertices = vec![m.old, Point::new(m.old.x, m.new.y), m.new];
        vertices.dedup();
        let id = Id::new_v4();
        bridges.insert(id);
        s.schematic.wires.push(Wire {
            width_um: None,
            color: Default::default(),
            id,
            sheet_id: sheet,
            vertices,
        });
    }
    if signature != islands(s, &bridges) {
        return Err(invalid("Position would change schematic connectivity"));
    }
    let mut changed = vec![id];
    if let Some((original, taps)) = source {
        changed.extend(crate::bus::extend_interfaces(
            &original,
            &mut s.schematic,
            sheet,
            optimize_wires,
        )?);
        if !taps.is_subset(&crate::bus::analyze(s).taps) {
            return Err(invalid("Position would detach a bus connection"));
        }
    }
    Ok(changed)
}
