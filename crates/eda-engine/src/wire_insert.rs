//! Component placement on a straight schematic wire. The desktop may snap the
//! origin perpendicular to the wire. The transaction checks the exact pin sites.
use crate::EngineError;
use crate::connectivity::on_segment;
use crate::geometry::rotate;
use eda_model::{Id, Point, ProjectState, Symbol, Wire};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Insertion {
    pub wire_id: Id,
    pub origin: Point,
    pub pins: [Point; 2],
    first_edge: usize,
    last_edge: usize,
}

/// Pick the closest wire supporting two pin hotspots. Equal-distance alternatives
/// must be disambiguated by the user before cutting.
pub fn candidate(
    state: &ProjectState,
    sheet: Id,
    symbol: &Symbol,
    origin: Point,
    rotation: u16,
    tolerance: i64,
) -> Result<Option<Insertion>, EngineError> {
    oriented_candidate(state, sheet, symbol, origin, (rotation, false), tolerance)
}
pub fn oriented_candidate(
    state: &ProjectState,
    sheet: Id,
    symbol: &Symbol,
    origin: Point,
    orientation: (u16, bool),
    tolerance: i64,
) -> Result<Option<Insertion>, EngineError> {
    let mut best = None;
    let mut nearest = i64::MAX;
    let offsets: Vec<_> = symbol
        .pins
        .iter()
        .filter(|p| !p.hidden)
        .map(|p| rotate(p.position, orientation.0, orientation.1))
        .collect();
    for w in state.schematic.wires.iter().filter(|w| w.sheet_id == sheet) {
        let mut start = 0;
        while start + 1 < w.vertices.len() {
            let a = w.vertices[start];
            let mut end = start + 1;
            while end + 1 < w.vertices.len() && on_segment(w.vertices[end], a, w.vertices[end + 1])
            {
                end += 1;
            }
            let run = &w.vertices[start..=end];
            let first_index = start;
            start = end;
            let b = w.vertices[end];
            let horizontal = a.y == b.y;
            if a == b || (!horizontal && a.x != b.x) {
                continue;
            }
            let mut shifts = Vec::new();
            for pin in &offsets {
                let shift = if horizontal {
                    a.y - origin.y - pin.y
                } else {
                    a.x - origin.x - pin.x
                };
                if shift.abs() <= tolerance && !shifts.contains(&shift) {
                    shifts.push(shift);
                }
            }
            for shift in shifts {
                if shift.abs() > nearest {
                    continue;
                }
                let origin = if horizontal {
                    Point::new(origin.x, origin.y + shift)
                } else {
                    Point::new(origin.x + shift, origin.y)
                };
                let mut pins = offsets
                    .iter()
                    .map(|p| Point::new(origin.x + p.x, origin.y + p.y))
                    .filter(|p| on_segment(*p, a, b));
                let (Some(first), Some(last)) = (pins.next(), pins.next()) else {
                    continue;
                };
                if first == last || pins.next().is_some() {
                    nearest = shift.abs();
                    best = None;
                    continue;
                }
                let ordered = if (first.x.abs_diff(a.x), first.y.abs_diff(a.y))
                    < (last.x.abs_diff(a.x), last.y.abs_diff(a.y))
                {
                    [first, last]
                } else {
                    [last, first]
                };
                if shift.abs() == nearest {
                    best = None;
                } else {
                    best = Some(Insertion {
                        wire_id: w.id,
                        origin,
                        pins: ordered,
                        first_edge: first_index
                            + run
                                .windows(2)
                                .position(|v| on_segment(ordered[0], v[0], v[1]))
                                .expect("pin on run"),
                        last_edge: first_index
                            + run
                                .windows(2)
                                .rposition(|v| on_segment(ordered[1], v[0], v[1]))
                                .expect("pin on run"),
                    });
                    nearest = shift.abs();
                }
            }
        }
    }
    let Some(plan) = best else {
        return if nearest == i64::MAX {
            Ok(None)
        } else {
            Err(EngineError::WireInsertion(
                "Several wires or pin pairs match this placement",
            ))
        };
    };
    let [a, b] = plan.pins;
    let inside = |p: Point| p != a && p != b && on_segment(p, a, b);
    let drawing = &state.schematic;
    let source = drawing
        .wires
        .iter()
        .find(|w| w.id == plan.wire_id)
        .expect("candidate belongs to drawing");
    let interior: Vec<_> = source
        .vertices
        .iter()
        .copied()
        .filter(|&p| inside(p))
        .collect();
    let occupied = drawing.sheets.iter().filter(|p| p.id == sheet).any(|p| {
        p.ports
            .iter()
            .chain(p.symbols.iter().flat_map(|s| &s.entries))
            .any(|t| inside(t.position))
            || p.buses
                .iter()
                .any(|b| b.entry && b.vertices.last().is_some_and(|&v| inside(v)))
    }) || drawing
        .labels
        .iter()
        .any(|l| l.sheet_id == sheet && inside(l.position))
        || drawing
            .junctions
            .iter()
            .any(|j| j.sheet_id == sheet && inside(j.position))
        || drawing
            .wires
            .iter()
            .filter(|w| w.sheet_id == sheet && w.id != plan.wire_id)
            .any(|w| {
                w.vertices.iter().copied().any(inside)
                    || w.vertices
                        .windows(2)
                        .any(|v| on_segment(a, v[0], v[1]) && on_segment(b, v[0], v[1]))
                    || interior
                        .iter()
                        .any(|&p| w.vertices.windows(2).any(|v| on_segment(p, v[0], v[1])))
            })
        || drawing
            .components
            .iter()
            .filter(|c| c.sheet_id == sheet)
            .any(|c| {
                state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == c.symbol_id)
                    .is_some_and(|s| {
                        s.pins.iter().any(|p| {
                            let d = rotate(p.position, c.rotation, c.mirrored);
                            inside(Point::new(c.position.x + d.x, c.position.y + d.y))
                        })
                    })
            });
    if occupied {
        return Err(EngineError::WireInsertion(
            "A label, junction, pin or wire vertex lies between the pins",
        ));
    }
    Ok(Some(plan))
}

pub(crate) fn cut(
    state: &mut ProjectState,
    sheet: Id,
    symbol_id: Id,
    origin: Point,
    orientation: (u16, bool),
    wire_id: Id,
) -> Result<Vec<Id>, EngineError> {
    let symbol = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == symbol_id)
        .ok_or(EngineError::MissingLibraryObject)?;
    let plan = oriented_candidate(state, sheet, symbol, origin, orientation, 0)?
        .filter(|p| p.wire_id == wire_id)
        .ok_or(EngineError::WireInsertion(
            "Align two pins with one straight wire segment",
        ))?;
    let [a, b] = plan.pins;
    let wires = &mut state.schematic.wires;
    let index = wires
        .iter()
        .position(|w| w.id == wire_id)
        .ok_or(EngineError::UnknownId)?;
    let wire = &mut wires[index];
    let mut tail = wire.vertices.split_off(plan.last_edge + 1);
    wire.vertices.truncate(plan.first_edge + 1);
    wire.vertices.push(a);
    wire.vertices.dedup();
    tail.insert(0, b);
    tail.dedup();
    let mut changed = vec![wire_id];
    if wire.vertices.len() < 2 {
        if tail.len() > 1 {
            wire.vertices = tail;
        } else {
            wires.remove(index);
        }
    } else if tail.len() > 1 {
        let id = Id::new_v4();
        let width_um = wire.width_um;
        let color = wire.color;
        wires.push(Wire {
            width_um,
            color,
            id,
            sheet_id: sheet,
            vertices: tail,
        });
        changed.push(id);
    }
    Ok(changed)
}
