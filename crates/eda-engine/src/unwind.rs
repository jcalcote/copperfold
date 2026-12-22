//! Remove the picked route edges, then follow their actual copper contacts.
use crate::{
    EngineError,
    geometry::{self, Copper, Shape},
};
use eda_model::{Id, ProjectState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pick {
    pub object_id: Id,
    pub segment_index: usize,
}

fn shapes(s: &ProjectState) -> Vec<(Pick, Copper)> {
    let tracks: HashSet<_> = s.pcb.tracks.iter().map(|t| t.id).collect();
    let mut index = HashMap::<Id, usize>::new();
    geometry::copper(s)
        .into_iter()
        .map(|c| {
            let mut segment_index = 0;
            if tracks.contains(&c.object_id) {
                let i = index.entry(c.object_id).or_default();
                segment_index = *i;
                *i += 1;
            }
            (
                Pick {
                    object_id: c.object_id,
                    segment_index,
                },
                c,
            )
        })
        .collect()
}
fn touches(a: &Copper, b: &Copper) -> bool {
    a.layers & b.layers != 0 && a.net_id == b.net_id && geometry::separation(a.shape, b.shape) == 0.
}
// Copper overlap is a contact, including a gap between centerline ends.
// The one exception is a shortcut across a short routed fillet joining
// those two ends. Walk through that arc first.
fn adjacent(s: &ProjectState, a: &Copper, b: &Copper) -> bool {
    if !touches(a, b) {
        return false;
    }
    let (Shape::Capsule(x, y, _), Shape::Capsule(u, v, _)) = (a.shape, b.shape) else {
        return true;
    };
    if geometry::separation(Shape::Capsule(x, y, 0.), Shape::Capsule(u, v, 0.)) < 0.5 {
        return true;
    }
    !s.pcb.board.primitives.iter().any(|o| {
        if !o.routed
            || !o.arc()
            || o.net_id != a.net_id
            || o.layers() & a.layers & b.layers == 0
            || o.id == a.object_id
            || o.id == b.object_id
        {
            return false;
        }
        let path = o.path();
        let (Some(&start), Some(&end)) = (path.first(), path.last()) else {
            return false;
        };
        let left = |p| [x, y].contains(&p);
        let right = |p| [u, v].contains(&p);
        (left(start.into()) && right(end.into())) || (left(end.into()) && right(start.into()))
    })
}
fn removable(s: &ProjectState) -> HashSet<Id> {
    s.pcb
        .tracks
        .iter()
        .filter(|t| !t.locked)
        .map(|t| t.id)
        .chain(
            s.pcb
                .vias
                .iter()
                .filter(|v| !v.locked && !v.testpoints.contains(&true))
                .map(|v| v.id),
        )
        .chain(
            s.pcb
                .board
                .primitives
                .iter()
                .filter(|o| !o.locked && o.routed)
                .map(|o| o.id),
        )
        .collect()
}

pub struct Removed(Vec<Copper>);
impl Removed {
    pub fn capture(s: &ProjectState, picks: &[Pick]) -> Self {
        Self(
            shapes(s)
                .into_iter()
                .filter_map(|(p, c)| picks.contains(&p).then_some(c))
                .collect(),
        )
    }
    pub fn next(&self, s: &ProjectState) -> Vec<Pick> {
        let candidates = removable(s);
        let mut next = Vec::new();
        for (p, c) in shapes(s) {
            if candidates.contains(&p.object_id)
                && !next.contains(&p)
                && self.0.iter().any(|a| adjacent(s, a, &c))
            {
                next.push(p)
            }
        }
        next
    }
}

pub(crate) fn apply(
    s: &mut ProjectState,
    picks: Vec<Pick>,
    both: bool,
) -> Result<Vec<Id>, EngineError> {
    let all = shapes(s);
    let selected: HashSet<_> = picks.iter().copied().collect();
    if !both && picks.len() > 1 {
        return Err(EngineError::RouteEdit(
            "Backspace requires one free end. Use Ctrl+Delete for a selection.".into(),
        ));
    }
    if selected.len() != picks.len()
        || picks.is_empty()
        || (!both && picks.len() != 1)
        || picks.iter().any(|p| !all.iter().any(|(k, _)| p == k))
    {
        return Err(EngineError::InvalidGeometry);
    }
    let mut candidates = removable(s);
    if both {
        candidates.extend(
            s.pcb
                .board
                .primitives
                .iter()
                .filter(|o| !o.locked && o.kind == eda_model::primitive::Kind::Pad)
                .map(|o| o.id),
        );
    }
    if picks.iter().any(|p| !candidates.contains(&p.object_id)) {
        return Err(EngineError::RouteEdit(
            "Choose unlocked routing without protected testpoints".into(),
        ));
    }
    if !both {
        let removed = Removed::capture(s, &picks);
        let contacts: HashSet<_> = all
            .iter()
            .filter(|(p, c)| !selected.contains(p) && removed.0.iter().any(|a| adjacent(s, a, c)))
            .map(|(p, _)| p)
            .collect();
        let anchored = s.pcb.board.fixed_copper.iter().any(|f| {
            removed.0.iter().any(|a| {
                !s.pcb.board.drops.owns(f)
                    && f.net_id == a.net_id
                    && f.bit() & a.layers != 0
                    && crate::fixed_copper::gap(&crate::fixed_copper::outline(f), a.shape) == 0.
            })
        });
        if contacts.len() != 1 || anchored {
            return Err(EngineError::RouteEdit(
                "Backspace needs a free end with one contact. Ctrl+Delete unwinds both ways."
                    .into(),
            ));
        }
    }
    let mut changed = Vec::new();
    for p in &picks {
        if !changed.contains(&p.object_id) {
            changed.push(p.object_id)
        }
    }
    s.pcb.vias.retain(|v| !changed.contains(&v.id));
    s.pcb.board.primitives.retain(|o| !changed.contains(&o.id));
    for i in (0..s.pcb.tracks.len()).rev() {
        let t = &s.pcb.tracks[i];
        if !changed.contains(&t.id) {
            continue;
        }
        let mut runs = Vec::new();
        let mut start = 0;
        for end in 0..t.vertices.len() {
            if end == t.vertices.len() - 1
                || selected.contains(&Pick {
                    object_id: t.id,
                    segment_index: end,
                })
            {
                if end > start {
                    let id = if runs.is_empty() {
                        t.id
                    } else {
                        let id = Id::new_v4();
                        changed.push(id);
                        id
                    };
                    runs.push(eda_model::Track {
                        id,
                        vertices: t.vertices[start..=end].to_vec(),
                        ..*t
                    });
                }
                start = end + 1;
            }
        }
        s.pcb.tracks.splice(i..=i, runs);
    }
    Ok(changed)
}
