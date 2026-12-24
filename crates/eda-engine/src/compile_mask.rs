//! Filter an already materialized circuit, never the editable source.
//! Native coordinates are inclusive, zero tolerance. Body contours, pin
//! hotspots and lead ends, wire and bus centerlines, and whole sheet boxes
//! must fit a single mask. Graphical text, captions and stroke thickness do
//! not affect containment. Point objects use their electrical hotspot.
use eda_model::{Id, Point, ProjectState};
use std::collections::{HashMap, HashSet};

pub(crate) fn changes_mode(before: &ProjectState, after: &ProjectState) -> bool {
    let mode = |s: &ProjectState| {
        (
            crate::connectivity::automatic_hierarchy(s),
            s.schematic.sheets.iter().any(|p| !p.ports.is_empty()),
        )
    };
    before.manifest.automatic_root().is_some() && mode(before) != mode(after)
}

pub(crate) fn project(view: &mut ProjectState, document: Option<Id>) {
    let s = &mut view.schematic;
    let mut removed = HashSet::new();
    let mut pending = vec![];
    for p in &mut s.sheets {
        let masks = &p.masks;
        let point = |at| masks.iter().any(|m| m.contains(at));
        p.ports.retain(|port| !point(port.position));
        p.buses.retain(|bus| {
            !masks
                .iter()
                .any(|m| bus.vertices.iter().all(|v| m.contains(*v)))
        });
        p.symbols.retain_mut(|symbol| {
            let a = symbol.position;
            let size = symbol.dimensions();
            let b = Point::new(a.x.saturating_add(size.x), a.y.saturating_add(size.y));
            if masks.iter().any(|m| m.contains(a) && m.contains(b)) {
                pending.push(symbol.child);
                return false;
            }
            symbol.entries.retain(|entry| !point(entry.position));
            true
        });
    }
    let children: HashMap<_, _> = s.sheets.iter().map(|p| (p.id, &p.symbols)).collect();
    while let Some(id) = pending.pop() {
        if removed.insert(id)
            && let Some(symbols) = children.get(&id)
        {
            pending.extend(symbols.iter().map(|sym| sym.child));
        }
    }
    s.sheets
        .retain(|p| !removed.contains(&p.id) && document.is_none_or(|id| p.id == id));
    let pages: HashMap<_, _> = s.sheets.iter().map(|p| (p.id, &p.masks)).collect();
    let point = |id, at| {
        pages
            .get(&id)
            .is_some_and(|ms| !ms.iter().any(|m| m.contains(at)))
    };
    s.labels.retain(|l| point(l.sheet_id, l.position));
    s.junctions.retain(|j| point(j.sheet_id, j.position));
    s.wires.retain(|w| {
        pages
            .get(&w.sheet_id)
            .is_some_and(|ms| !ms.iter().any(|m| w.vertices.iter().all(|v| m.contains(*v))))
    });
    let symbols: HashMap<_, _> = view
        .symbols
        .symbols
        .iter()
        .map(|sym| (sym.id, sym))
        .collect();
    s.components.retain(|c| {
        let Some(ms) = pages.get(&c.sheet_id) else {
            return false;
        };
        let Some(sym) = symbols.get(&c.symbol_id) else {
            return true;
        };
        !ms.iter().any(|m| {
            let contains = |p| {
                crate::commands::translated_pin(c.position, p, c.rotation, c.mirrored)
                    .is_ok_and(|at| m.contains(at))
            };
            crate::alignment::symbol_body_corners(sym)
                .into_iter()
                .all(contains)
                && sym.pins.iter().all(|pin| {
                    contains(pin.position)
                        && pin.lead.is_none_or(|v| {
                            contains(Point::new(
                                pin.position.x.saturating_add(v.x),
                                pin.position.y.saturating_add(v.y),
                            ))
                        })
                })
        })
    });
    let parts: HashSet<_> = s.components.iter().map(|c| c.id).collect();
    s.bindings.retain(|b| parts.contains(&b.component_id));
}
