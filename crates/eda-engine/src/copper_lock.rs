//! Enforce geometric locks across both direct and indirect PCB edits.
use crate::EngineError;
use eda_model::{Id, Pcb};
use std::collections::{HashMap, HashSet};

pub(crate) const LOCKED: EngineError =
    EngineError::SlideBlocked("Locked copper · unlock the object in Properties before editing");

pub(crate) fn set(board: &mut Pcb, ids: Vec<Id>, locked: bool) -> Result<Vec<Id>, EngineError> {
    let wanted: HashSet<Id> = ids.iter().copied().collect();
    let arcs: HashSet<_> = board
        .board
        .patterns
        .iter()
        .flat_map(|g| g.lanes.iter().flat_map(|l| l.arcs.iter().map(|a| a.id)))
        .collect();
    let members = board
        .tracks
        .iter_mut()
        .map(|t| (t.id, &mut t.locked))
        .chain(board.vias.iter_mut().map(|v| (v.id, &mut v.locked)))
        .chain(
            board
                .board
                .primitives
                .iter_mut()
                .filter(|a| arcs.contains(&a.id))
                .map(|a| (a.id, &mut a.locked)),
        )
        .filter(|(id, _)| wanted.contains(id))
        .collect::<Vec<_>>();
    if wanted.is_empty() || wanted.len() != ids.len() || members.len() != wanted.len() {
        return Err(EngineError::UnknownId);
    }
    let mut changed: Vec<Id> = members
        .into_iter()
        .filter_map(|(id, value)| {
            if *value == locked {
                return None;
            }
            *value = locked;
            Some(id)
        })
        .collect();
    if !locked {
        for g in &mut board.board.patterns {
            if !g.generator_locked() || !g.members().any(|i| wanted.contains(&i)) {
                continue;
            }
            if !g.members().all(|i| wanted.contains(&i)) {
                return Err(EngineError::SlideBlocked(
                    "Select the entire pattern to release its generator lock",
                ));
            }
            g.source.as_mut().unwrap().released = true;
            changed.extend(g.members());
        }
        changed.sort_unstable();
        changed.dedup();
    }
    Ok(changed)
}

/// An ECO can rename or reassign the net. Geometry and identity must survive.
pub(crate) fn check(before: &Pcb, after: &Pcb) -> Result<(), EngineError> {
    if before.board.graphics.iter().any(|g| g.locked) {
        let graphics: HashMap<_, _> = after.board.graphics.iter().map(|g| (g.id, g)).collect();
        for g in before.board.graphics.iter().filter(|g| g.locked) {
            if graphics.get(&g.id).is_none_or(|other| {
                other.bottom != g.bottom
                    || other.material != g.material
                    || other.triangles != g.triangles
            }) {
                return Err(EngineError::SlideBlocked(
                    "Locked graphic · clear Locked in PCB Graphic and apply before editing",
                ));
            }
        }
    }
    for p in before.board.pours.polygons.iter().filter(|p| p.locked) {
        let mut old = p.clone();
        old.locked = false;
        if !after
            .board
            .pours
            .polygons
            .iter()
            .any(|q| q == p || q == &old)
        {
            return Err(EngineError::SlideBlocked(
                "Locked polygon · unlock and apply in Polygon Manager before editing",
            ));
        }
    }
    for item in before.board.fixed_copper.iter().filter(|c| c.locked) {
        if !after.board.fixed_copper.iter().any(|other| {
            other.id == item.id
                && item.layer == other.layer
                && item.vertices == other.vertices
                && item.kind == other.kind
        }) {
            return Err(LOCKED);
        }
    }
    if before.tracks.iter().any(|t| t.locked) {
        let tracks: HashMap<_, _> = after.tracks.iter().map(|t| (t.id, t)).collect();
        for old in before.tracks.iter().filter(|t| t.locked) {
            let t = tracks.get(&old.id).ok_or(LOCKED)?;
            if (t.layer, t.width, &t.vertices) != (old.layer, old.width, &old.vertices) {
                return Err(LOCKED);
            }
        }
    }
    if before.vias.iter().any(|v| v.locked) {
        let vias: HashMap<_, _> = after.vias.iter().map(|v| (v.id, v)).collect();
        for old in before.vias.iter().filter(|v| v.locked) {
            let v = vias.get(&old.id).ok_or(LOCKED)?;
            if (v.position, v.layer_mask, v.diameter, v.drill)
                != (old.position, old.layer_mask, old.diameter, old.drill)
            {
                return Err(LOCKED);
            }
        }
    }
    Ok(())
}

/// Preserve the blocking object's identity and canvas marker in drag previews.
pub(crate) fn describe(board: &Pcb, error: EngineError) -> EngineError {
    let EngineError::SlideObstruction {
        object_id,
        position,
        ..
    } = error
    else {
        return error;
    };
    let reason = if board.vias.iter().any(|v| v.id == object_id && v.locked) {
        "Clearance to locked via"
    } else if board.tracks.iter().any(|t| t.id == object_id && t.locked) {
        "Clearance to locked track"
    } else {
        return error;
    };
    EngineError::SlideObstruction {
        object_id,
        position,
        reason,
    }
}
