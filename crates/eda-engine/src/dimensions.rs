use crate::EngineError;
use eda_model::{
    Id, Point, ProjectState,
    dimensions::{Owner, owners},
    primitive::Reference,
};
pub fn anchors(s: &ProjectState) -> Vec<(Reference, Point, &'static str)> {
    let mut out = vec![];
    for (owner, o) in owners(s) {
        for (feature, p) in o.points.into_iter().enumerate() {
            out.push((Reference { owner, feature }, p, o.name))
        }
    }
    out.sort_by_key(|(r, _, name)| (*name != "Pad", *name == "Component", r.owner, r.feature));
    out
}

pub const DELETION: &str = "Deletion affects attached dimensions";
const INVALID: EngineError = EngineError::SlideBlocked(
    "Invalid or ambiguous dimension reference · detach or adjust the dimension first",
);

fn compatible(a: &Owner, b: &Owner) -> bool {
    if a.name != b.name || a.points.len() != b.points.len() {
        return false;
    }
    let mut d = a
        .points
        .iter()
        .zip(&b.points)
        .map(|(p, q)| (q.x - p.x, q.y - p.y));
    let Some(first) = d.next() else { return false };
    if d.all(|x| x == first) {
        return true;
    }
    // Reversing even a two-point owner is not a translation.
    if a.points
        .iter()
        .enumerate()
        .any(|(i, q)| *q != b.points[i] && b.points.contains(q))
    {
        return false;
    }
    !a.indexed
        || a.points
            .iter()
            .zip(&b.points)
            .filter(|(p, q)| p != q)
            .count()
            <= 1
}

pub(crate) fn reconcile(
    before: &ProjectState,
    after: &mut ProjectState,
    choice: Option<bool>,
    changed: &mut Vec<Id>,
) -> Result<(), EngineError> {
    let attached = |s: &ProjectState| {
        s.pcb
            .board
            .primitives
            .iter()
            .any(|o| o.references != [None; 2])
    };
    if !attached(before) && !attached(after) {
        return Ok(());
    }
    let old = owners(before);
    let new = owners(after);
    let list = &mut after.pcb.board.primitives;
    let mut remove = vec![];
    for prev in before
        .pcb
        .board
        .primitives
        .iter()
        .filter(|p| p.references != [None; 2])
    {
        if prev.locked && !list.iter().any(|q| q.id == prev.id) {
            return Err(crate::copper_lock::LOCKED);
        }
    }
    for o in list.iter_mut().filter(|o| o.references != [None; 2]) {
        let prev = before.pcb.board.primitives.iter().find(|p| p.id == o.id);
        for i in 0..2 {
            let Some(r) = o.references[i] else { continue };
            let existing = prev.filter(|p| p.references[i] == Some(r));
            let Some(owner) = new.get(&r.owner) else {
                if existing.is_none() {
                    return Err(INVALID);
                }
                if o.locked {
                    return Err(crate::copper_lock::LOCKED);
                }
                match choice {
                    None => return Err(EngineError::SlideBlocked(DELETION)),
                    Some(true) => {
                        remove.push(o.id);
                        changed.push(o.id);
                        break;
                    }
                    Some(false) => {
                        o.references[i] = None;
                        changed.push(o.id);
                        continue;
                    }
                }
            };
            let q = *owner.points.get(r.feature).ok_or(INVALID)?;
            if let Some(p) = existing {
                let source = old.get(&r.owner).ok_or(INVALID)?;
                if !compatible(source, owner) || source.points.get(r.feature) != Some(&p.points[i])
                {
                    return Err(INVALID);
                }
                if p.points[i] != q && (o.locked || p.locked) {
                    return Err(crate::copper_lock::LOCKED);
                }
                if p.points[i] == o.points[i] && p.points[i] != q {
                    o.points[i] = q;
                    changed.push(o.id);
                }
            }
            if o.points[i] != q {
                return Err(INVALID);
            }
        }
    }
    list.retain(|o| !remove.contains(&o.id));
    Ok(())
}
