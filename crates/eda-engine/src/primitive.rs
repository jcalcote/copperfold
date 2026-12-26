use crate::{
    EngineError,
    geometry::{Copper, P, Shape},
};
use eda_model::{
    Id, ProjectState,
    primitive::{Kind, Primitive},
};
pub fn pad(o: &Primitive) -> Copper {
    let at = P::from(o.points[0]);
    let (w, h) = o.dimensions();
    let (x, y) = (w as f64 / 2., h as f64 / 2.);
    let (a, b) = (
        P {
            x: at.x - x,
            y: at.y - y,
        },
        P {
            x: at.x + x,
            y: at.y + y,
        },
    );
    let shape = if o.rectangular {
        Shape::Rect(a, b)
    } else if x == y {
        Shape::Circle(at, eda_model::dimension::physical_ticks(w, o.width_nm) / 2.)
    } else {
        Shape::RoundedRect(a, b, x.min(y))
    };
    Copper {
        object_id: o.id,
        net_id: o.net_id,
        shape,
        layers: o.layers(),
        clearance: 0,
        drill: (o.drill > 0).then_some((
            at,
            eda_model::dimension::physical_ticks(o.drill, o.drill_nm) / 2.,
        )),
    }
}
pub(crate) fn edit(
    s: &mut ProjectState,
    object_id: Option<Id>,
    mut item: Option<Primitive>,
    explicit_tenting: bool,
) -> Result<Id, EngineError> {
    let id = object_id.unwrap_or_else(Id::new_v4);
    if let Some(p) = &mut item {
        p.id = id;
        if p.copper_text() && p.caption.is_none() {
            p.caption = Some(Default::default());
        }
        p.joined_from = s
            .pcb
            .board
            .primitives
            .iter()
            .find(|old| {
                old.id == id
                    && old.face == p.face
                    && old.points.first() == p.points.first()
                    && p.net_id.is_none()
            })
            .and_then(|old| old.joined_from);
        if let Some(old) = s.pcb.board.primitives.iter().find(|q| q.id == id) {
            if old.mark.as_ref().is_some_and(|m| {
                p.mark.as_ref().is_none_or(|n| {
                    n.source_record != m.source_record
                        || n.source_layer != m.source_layer
                        || n.review != m.review
                        || n.film != m.film
                        || n.target() != m.target()
                })
            }) || old.caption_owner() != p.caption_owner()
                || old.caption.as_deref().is_some_and(|a| {
                    p.caption.as_deref().is_none_or(|b| {
                        a.copper_source != b.copper_source
                            || a.review != b.review
                            || a.field != b.field
                            || a.original != b.original
                            || (a.unsupported != b.unsupported
                                && !(b.unsupported.is_none() && !b.kicad))
                    })
                })
            {
                return Err(EngineError::InvalidGeometry);
            }
        } else if let Some(m) = &mut p.mark {
            m.review = None;
            m.owner = None
        } else if let Some(c) = &mut p.caption {
            // Copies remain independent even when made from a named parameter.
            c.field.clear();
            c.review = None;
        }
        if !p.valid()
            || matches!(p.face,eda_model::primitive::Face::Inner(n) if !s.pcb.board.signal(eda_model::Layer::Inner(n)))
            || p.net_id
                .is_some_and(|n| !s.pcb.nets.iter().any(|net| net.id == n))
        {
            return Err(EngineError::InvalidGeometry);
        }
    }
    let pcb = &mut s.pcb;
    let mask = item
        .as_ref()
        .and_then(|p| p.span)
        .map(|[a, b]| pcb.board.span(a, b).ok_or(EngineError::InvalidGeometry))
        .transpose()?;
    if mask.is_some_and(|m| m != 3 && pcb.board.via_type(m).is_none()) {
        return Err(EngineError::SlideBlocked(
            "Missing via type. Create Via Types from Used Vias or define this span first.",
        ));
    }
    let ordinary_through = pcb
        .board
        .via_type(3)
        .is_none_or(|v| !v.micro && v.lands_um.is_empty());
    let list = &mut pcb.board.primitives;
    if let Some(i) = list.iter().position(|p| p.id == id) {
        if list[i].locked
            && item.as_ref().is_none_or(|p| {
                let mut unlocked = list[i].clone();
                unlocked.locked = p.locked;
                unlocked != *p
            })
        {
            return Err(crate::copper_lock::LOCKED);
        }
        match item {
            None => {
                list.remove(i);
            }
            Some(p) if p.kind == Kind::Via && list[i].kind == Kind::Via && p.net_id.is_some() => {
                if list[i].span != p.span
                    || list[i].via_micro != p.via_micro
                    || list[i].via_protection != p.via_protection
                    || (mask.is_none() && !ordinary_through && p.via_protection.is_none())
                {
                    return Err(EngineError::SlideBlocked(
                        "Assignment would change the via span, drill process or layer lands",
                    ));
                }
                list.remove(i);
                pcb.vias.push(via_land(&p, mask));
            }
            Some(p) if p.kind == list[i].kind => list[i] = p,
            _ => return Err(EngineError::InvalidGeometry),
        }
    } else if let Some(i) = pcb.vias.iter().position(|v| v.id == id) {
        let v = &mut pcb.vias[i];
        if v.locked {
            return Err(crate::copper_lock::LOCKED);
        }
        if let Some(p) = item {
            if p.kind != Kind::Via {
                return Err(EngineError::InvalidGeometry);
            }
            if p.net_id.is_none() {
                if v.micro.is_some()
                    || v.layer_mask != 3
                    || v.testpoints.contains(&true)
                    || !ordinary_through
                {
                    return Err(EngineError::SlideBlocked(
                        "Only ordinary through vias can be unassigned",
                    ));
                }
                if v.protection.process != Default::default()
                    || pcb.board.via_process != Default::default()
                {
                    return Err(EngineError::SlideBlocked(
                        "Unassigning would discard via fabrication settings",
                    ));
                }
                let mut p = p;
                p.width_nm = v.diameter_nm;
                p.drill_nm = v.drill_nm;
                pcb.vias.remove(i);
                pcb.board.primitives.push(p);
                return Ok(id);
            }
            if let Some(mask) = mask
                && mask != v.layer_mask
            {
                v.micro = None;
                v.layer_mask = mask;
            }
            v.position = p.points[0];
            v.net_id = p.net_id.unwrap();
            v.diameter = p.width;
            v.drill = p.drill;
            for side in 0..2 {
                if v.tented[side] != p.tented[side] {
                    if v.layer_mask & (1 << side) == 0 {
                        return Err(EngineError::InvalidGeometry);
                    }
                    v.protection.inherit_tenting[side] = false;
                }
            }
            v.tented = p.tented;
            v.locked = p.locked;
        } else {
            pcb.vias.remove(i);
        }
    } else if object_id.is_some() {
        return Err(EngineError::UnknownId);
    } else if let Some(p) = item {
        if p.kind == Kind::Via && p.net_id.is_some() {
            let mut via = via_land(&p, mask);
            via.protection.inherit_tenting = std::array::from_fn(|i| {
                !explicit_tenting && via.tented[i] == pcb.board.via_tenting[i]
            });
            pcb.vias.push(via);
        } else {
            list.push(p)
        }
    } else {
        return Err(EngineError::InvalidGeometry);
    }
    Ok(id)
}

pub(crate) fn via_land(p: &Primitive, mask: Option<u64>) -> eda_model::Via {
    eda_model::Via {
        protection: p.via_protection.unwrap_or_default(),
        diameter_nm: p.width_nm,
        drill_nm: p.drill_nm,
        micro: p.via_protection.map(|_| p.via_micro),
        id: p.id,
        net_id: p.net_id.unwrap_or_default(),
        position: p.points[0],
        diameter: p.width,
        drill: p.drill,
        layer_mask: mask.unwrap_or(3),
        locked: p.locked,
        tented: p.tented,
        testpoints: [false; 4],
    }
}

/// Candidate nets physically intercepted by the proposed pad or via.
pub fn touching_nets(s: &ProjectState, p: &Primitive) -> std::collections::HashSet<Id> {
    let mut result = std::collections::HashSet::new();
    // The final net for a selected span is not known until after pickup.
    let mut candidate = p.clone();
    candidate.span = None;
    if !candidate.land() || !candidate.valid() {
        return result;
    }
    let board = &s.pcb.board;
    let mask = p
        .span
        .and_then(|[a, b]| board.span(a, b))
        .unwrap_or(p.layers());
    let mut land = pad(p);
    land.layers = board.expand(mask);
    let overrides = if p.kind == Kind::Via {
        board
            .via_type(mask)
            .map_or(&[][..], |v| v.lands_um.as_slice())
    } else {
        &p.lands_um
    };
    let mut shapes = vec![];
    crate::geometry::stack_land(&mut shapes, board, land, overrides);
    let copper = crate::geometry::copper(s);
    let pours = crate::pours::fill(s);
    for Copper { shape, layers, .. } in shapes {
        for c in &copper {
            if c.object_id != p.id
                && c.layers & layers != 0
                && let Some(n) = c.net_id
                && crate::geometry::separation(shape, c.shape) == 0.
            {
                result.insert(n);
            }
        }
        for f in &s.pcb.board.fixed_copper {
            if f.bit() & layers != 0
                && let Some(n) = f.net_id
                && crate::fixed_copper::gap(&crate::fixed_copper::outline(f), shape) == 0.
            {
                result.insert(n);
            }
        }
        for i in pours.iter() {
            if i.bit & layers != 0 && crate::pours::touches(shape, &i.outline()) {
                result.insert(i.net);
            }
        }
    }
    result
}

pub fn rounded_bend(
    template: &Primitive,
    p: [eda_model::Point; 3],
    radius: i64,
) -> Result<Primitive, EngineError> {
    crate::route_edit::stroke_bend(template, &p, radius as f64)?.ok_or(EngineError::InvalidGeometry)
}

pub(crate) fn draw(
    s: &mut ProjectState,
    items: Vec<Primitive>,
    mut previous: Option<Id>,
) -> Result<Vec<Id>, EngineError> {
    if !(1..=3).contains(&items.len()) {
        return Err(EngineError::InvalidGeometry);
    }
    let mut changed = vec![];
    for item in items {
        if item.routed
            || !(item.stroke() || matches!(item.kind, Kind::KeepoutArc | Kind::KeepoutTrack))
        {
            return Err(EngineError::InvalidGeometry);
        }
        let id = edit(s, None, Some(item), false)?;
        let list = &mut s.pcb.board.primitives;
        let (last, others) = list.split_last_mut().unwrap();
        if let Some(prev) = previous.and_then(|v| others.iter().find(|o| o.id == v))
            && last.stroke()
            && last.layers() != 0
            && last.net_id.is_none()
        {
            last.joined_from = Some(prev.id);
            if !last.joined_to(prev) {
                last.joined_from = None
            }
        }
        previous = Some(id);
        changed.push(id);
    }
    Ok(changed)
}
// Unassigned vias still contribute physical operations.
pub(crate) fn free_vias(b: &eda_model::Board) -> impl Iterator<Item = eda_model::Via> + '_ {
    b.primitives
        .iter()
        .filter(|p| p.kind == eda_model::primitive::Kind::Via)
        .map(|p| {
            let mut v = via_land(p, Some(p.via_mask(b)));
            v.micro = Some(p.via_micro);
            v
        })
}
