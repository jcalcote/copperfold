//! Stable board references. The feature index is meaningful only for a
//! compatible owner edit. Never look for replacement owners by position.

use crate::{Id, Point, ProjectState, primitive::Kind};
use std::collections::HashMap;

#[derive(Debug)]
pub struct Owner {
    pub name: &'static str,
    pub points: Vec<Point>,
    // If the editor supplies no persistent vertex IDs, permit a translation
    // or a single changed vertex, and reject ambiguous replacements.
    pub indexed: bool,
}
pub fn owners(s: &ProjectState) -> HashMap<Id, Owner> {
    let mut map = HashMap::new();
    let mut add = |id, name, points, indexed| {
        if map
            .insert(
                id,
                Owner {
                    name,
                    points,
                    indexed,
                },
            )
            .is_some()
        {
            map.get_mut(&id).unwrap().points.clear()
        }
    };
    let p = &s.pcb;
    let parts: HashMap<_, _> = p.components.iter().map(|o| (o.id, o)).collect();
    let pads: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter().map(move |pad| ((f.id, pad.id), pad)))
        .collect();
    for o in &p.pads {
        if let Some(c) = parts.get(&o.component_id)
            && let Some(pad) = pads.get(&(c.footprint_id, o.footprint_pad_id))
        {
            let x = if c.bottom {
                -pad.position.x
            } else {
                pad.position.x
            };
            let y = pad.position.y;
            let (dx, dy) = match c.rotation {
                90 => (-y, x),
                180 => (-x, -y),
                270 => (y, -x),
                _ => (x, y),
            };
            add(
                o.id,
                "Pad",
                vec![Point::new(c.position.x + dx, c.position.y + dy)],
                false,
            )
        }
    }
    for o in &p.components {
        add(o.id, "Component", vec![o.position], false)
    }
    for o in &p.tracks {
        add(o.id, "Track", o.vertices.clone(), true)
    }
    for o in &p.vias {
        add(o.id, "Via", vec![o.position], false)
    }
    for o in &p.board.primitives {
        let (name, points, indexed) = match o.kind {
            Kind::Dimension => continue,
            Kind::Arc | Kind::KeepoutArc => {
                let path = o.path();
                let (Some(a), Some(b)) = (path.first(), path.last()) else {
                    continue;
                };
                ("Arc", vec![o.points[0], *a, *b], false)
            }
            Kind::Pad => ("Free pad", o.points.clone(), false),
            Kind::Via => ("Via", o.points.clone(), false),
            Kind::Text => ("String", o.points.clone(), false),
            _ => ("Primitive", o.points.clone(), true),
        };
        add(o.id, name, points, indexed)
    }
    for o in &p.board.fixed_copper {
        add(o.id, "Fixed copper", o.vertices.clone(), true)
    }
    for o in &p.board.pours.polygons {
        add(o.id, "Polygon", o.outline.clone(), true)
    }
    add(p.id, "Board", p.board.outline.clone(), true);
    map
}
pub fn valid(s: &ProjectState) -> bool {
    let mut attached = s
        .pcb
        .board
        .primitives
        .iter()
        .filter(|p| p.references != [None; 2])
        .peekable();
    if attached.peek().is_none() {
        return true;
    }
    let map = owners(s);
    attached.all(|o| {
        o.references.iter().enumerate().all(|(i, r)| {
            r.is_none_or(|r| {
                map.get(&r.owner)
                    .and_then(|p| p.points.get(r.feature))
                    .is_some_and(|q| Some(q) == o.points.get(i))
            })
        })
    })
}
