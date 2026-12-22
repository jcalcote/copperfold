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
    let (x, y) = (o.width as f64 / 2., o.height as f64 / 2.);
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
        Shape::Circle(at, x)
    } else {
        Shape::RoundedRect(a, b, x.min(y))
    };
    Copper {
        object_id: o.id,
        net_id: o.net_id,
        shape,
        layers: o.layers(),
        clearance: 0,
        drill: (o.drill > 0).then_some((at, o.drill as f64 / 2.)),
    }
}
pub(crate) fn edit(
    s: &mut ProjectState,
    object_id: Option<Id>,
    mut item: Option<Primitive>,
) -> Result<Id, EngineError> {
    let id = object_id.unwrap_or_else(Id::new_v4);
    if let Some(p) = &mut item {
        p.id = id;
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
        if !p.valid()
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
            if let Some(mask) = mask {
                v.layer_mask = mask;
            }
            v.position = p.points[0];
            v.net_id = p.net_id.unwrap();
            v.diameter = p.width;
            v.drill = p.drill;
            v.tented = p.tented;
            v.locked = p.locked;
        } else {
            pcb.vias.remove(i);
        }
    } else if object_id.is_some() {
        return Err(EngineError::UnknownId);
    } else if let Some(p) = item {
        if p.kind == Kind::Via {
            pcb.vias.push(eda_model::Via {
                micro: None,
                id,
                net_id: p.net_id.unwrap(),
                position: p.points[0],
                diameter: p.width,
                drill: p.drill,
                layer_mask: mask.unwrap_or(3),
                locked: p.locked,
                tented: p.tented,
                testpoints: [false; 4],
            })
        } else {
            list.push(p)
        }
    } else {
        return Err(EngineError::InvalidGeometry);
    }
    Ok(id)
}
