//! Instance lettering lives in PCB coordinates like other editable primitives.
//! Carry a child in the owner's local frame exactly once per transaction.
use crate::geometry::rotate;
use eda_model::{
    BoardComponent, Id, Pcb, Point,
    primitive::{Face, Primitive},
};
use std::collections::HashMap;

pub(crate) fn reflect(p: &mut Primitive) {
    p.rotation = (360 - p.rotation) % 360;
    p.mirror_x ^= true;
    p.face = match p.face {
        Face::TopOverlay => Face::BottomOverlay,
        Face::BottomOverlay => Face::TopOverlay,
        face => face,
    }
}
fn mount(p: &mut Primitive, c: &BoardComponent) {
    let q = rotate(p.points[0], c.rotation, c.bottom);
    p.points[0] = Point::new(c.position.x + q.x, c.position.y + q.y);
    if c.bottom {
        reflect(p)
    }
    p.rotation = (p.rotation + c.rotation) % 360;
}
pub(crate) fn instance(mut p: Primitive, c: &BoardComponent) -> Primitive {
    p.id = Id::new_v4();
    p.caption.as_mut().unwrap().owner = Some(c.id);
    mount(&mut p, c);
    p
}

pub(crate) fn reconcile(before: &Pcb, after: &mut Pcb, objects: &mut Vec<Id>) {
    if !after.board.primitives.iter().any(|p| p.caption.is_some()) {
        return;
    }
    let old: HashMap<_, _> = before
        .board
        .primitives
        .iter()
        .filter(|p| p.caption.is_some())
        .map(|p| (p.id, p))
        .collect();
    if before.components != after.components {
        let prior: HashMap<_, _> = before.components.iter().map(|c| (c.id, c)).collect();
        let current: HashMap<_, _> = after.components.iter().map(|c| (c.id, c)).collect();
        for p in &mut after.board.primitives {
            let Some(id) = p.caption_owner() else {
                continue;
            };
            let (Some(&a), Some(&b), Some(&source)) =
                (prior.get(&id), current.get(&id), old.get(&p.id))
            else {
                continue;
            };
            if (a.position, a.rotation, a.bottom) == (b.position, b.rotation, b.bottom) {
                continue;
            }
            // A group/whole-board translation may already include the child.
            let q = source.points[0];
            let local = rotate(
                Point::new(q.x - a.position.x, q.y - a.position.y),
                (360 - a.rotation) % 360,
                false,
            );
            p.points[0] = Point::new(if a.bottom { -local.x } else { local.x }, local.y);
            p.rotation = (360 + source.rotation - a.rotation) % 360;
            p.mirror_x = source.mirror_x;
            p.face = source.face;
            if a.bottom {
                reflect(p)
            }
            mount(p, b);
        }
    }
    after.refresh_captions();
    for p in &after.board.primitives {
        if p.caption.is_some()
            && old.get(&p.id).is_some_and(|&q| q != p)
            && !objects.contains(&p.id)
        {
            objects.push(p.id);
        }
    }
}
