//! Local normalization at the end of a schematic edit. Never sweep unrelated drawings.
use crate::{
    connectivity::{on_segment, schematic_junctions},
    schematic_selection::islands,
};
use eda_model::{Id, Point, ProjectState, Wire};
use std::collections::HashSet;

fn simplify(w: &mut Wire, fixed: &HashSet<(Id, Point)>) {
    let mut path = Vec::<Point>::new();
    for &c in &w.vertices {
        if path.last() == Some(&c) {
            continue;
        }
        while let [.., a, b] = path.as_slice() {
            if fixed.contains(&(w.sheet_id, *b)) || !on_segment(*b, *a, c) || a == &c {
                break;
            }
            path.pop();
        }
        path.push(c);
    }
    w.vertices = path;
}

// Orient both paths so their seam is at the end of a and start of b.
// A partial overlap is safe only if its disappearing endpoints aren't junctions.
fn join(a: &Wire, b: &Wire, fixed: &HashSet<(Id, Point)>) -> Option<Vec<Point>> {
    if a.sheet_id != b.sheet_id || a.color != b.color || a.width_um != b.width_um {
        return None;
    }
    let (x, y) = (&a.vertices, &b.vertices);
    if x.len() < 2 || y.len() < 2 {
        return None;
    }
    for (run, other) in [(x, y), (y, x)] {
        if let [u, v] = other.as_slice()
            && run.windows(2).any(|edge| {
                let (lo, hi) = (&edge[0], &edge[1]);
                on_segment(*u, *lo, *hi)
                    && on_segment(*v, *lo, *hi)
                    && [u, v]
                        .iter()
                        .all(|z| *z == lo || *z == hi || !fixed.contains(&(a.sheet_id, **z)))
            })
        {
            return Some(run.clone());
        }
    }
    for (p, q, rev) in [(x[x.len() - 2], x[x.len() - 1], false), (x[1], x[0], true)] {
        for (r, s, back) in [(y[0], y[1], false), (y[y.len() - 1], y[y.len() - 2], true)] {
            if p == s
                || !on_segment(r, p, q)
                || !on_segment(q, r, s)
                || !on_segment(q, p, s)
                || fixed.contains(&(a.sheet_id, q))
                || fixed.contains(&(a.sheet_id, r))
            {
                continue;
            }
            let mut path = x.clone();
            if rev {
                path.reverse()
            }
            path.pop();
            if back {
                path.extend(y.iter().rev().skip(1))
            } else {
                path.extend_from_slice(&y[1..])
            }
            if rev {
                path.reverse()
            }
            return Some(path);
        }
    }
    None
}

pub(crate) fn normalize(old: &ProjectState, state: &mut ProjectState, changed: &mut Vec<Id>) {
    let mut active: HashSet<_> = changed.iter().copied().collect();
    let mut sites = Vec::new();
    let local = crate::connectivity::local_labels(state);
    for sch in [&old.schematic, &state.schematic] {
        for c in sch.components.iter().filter(|c| active.contains(&c.id)) {
            if let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) {
                sites.extend(
                    symbol
                        .pins
                        .iter()
                        .filter(|p| !p.hidden)
                        .map(|p| (c.sheet_id, crate::connectivity::pin_position(c, p.position))),
                );
            }
        }
        for w in sch.wires.iter().filter(|w| active.contains(&w.id)) {
            // A redundant inline point at a bare crossing never activates
            // cleanup of the unrelated wire passing through that point.
            sites.extend(crate::connectivity::contacts(w, local).map(|p| (w.sheet_id, p)));
        }
        sites.extend(
            sch.junctions
                .iter()
                .filter(|j| active.contains(&j.id))
                .map(|j| (j.sheet_id, j.position)),
        );
    }
    let wires = &state.schematic.wires;
    if sites.is_empty() {
        return;
    }
    let mut fixed: HashSet<_> = schematic_junctions(state).into_iter().collect();
    fixed.extend(
        state
            .schematic
            .junctions
            .iter()
            .map(|j| (j.sheet_id, j.position)),
    );
    for page in &state.schematic.sheets {
        for b in &page.buses {
            if b.entry {
                fixed.insert((page.id, b.vertices[1]));
            } else {
                for w in wires.iter().filter(|w| w.sheet_id == page.id) {
                    for &p in w.vertices.first().into_iter().chain(w.vertices.last()) {
                        if crate::bus::hit(b, p) {
                            fixed.insert((page.id, p));
                        }
                    }
                }
            }
        }
        fixed.extend(
            page.ports
                .iter()
                .chain(page.symbols.iter().flat_map(|s| &s.entries))
                .map(|p| (page.id, p.position)),
        );
    }
    let mut next = wires.clone();
    let mut retired = HashSet::new();
    let mut touched = Vec::new();
    let sites: HashSet<_> = sites.into_iter().collect();
    for w in &mut next {
        if active.contains(&w.id) || w.vertices.iter().any(|p| sites.contains(&(w.sheet_id, *p))) {
            active.insert(w.id);
            simplify(w, &fixed);
        }
    }
    let mut protected: HashSet<_> = state
        .schematic
        .sheets
        .iter()
        .flat_map(|s| s.net_colors.keys().copied())
        .collect();
    if !protected.is_empty() {
        for page in &state.schematic.sheets {
            for (instance, _) in crate::channels::views(&state.schematic, page.id) {
                for wire in wires.iter().filter(|w| w.sheet_id == page.id) {
                    if protected.contains(&crate::channels::scoped(instance, wire.id)) {
                        protected.insert(wire.id);
                    }
                }
            }
        }
    }
    let mut work: Vec<_> = next
        .iter()
        .filter(|w| active.contains(&w.id))
        .map(|w| w.id)
        .collect();
    // Prefer retaining existing IDs, especially the selected object, over new bridges.
    let prior: HashSet<_> = old.schematic.wires.iter().map(|w| w.id).collect();
    work.sort_by_key(|id| (prior.contains(id), changed.contains(id)));
    while let Some(id) = work.pop() {
        let Some(i) = next.iter().position(|w| w.id == id) else {
            continue;
        };
        let Some((j, path)) = next
            .iter()
            .enumerate()
            .filter(|(j, w)| *j != i && !protected.contains(&w.id))
            .find_map(|(j, w)| join(&next[i], w, &fixed).map(|p| (j, p)))
        else {
            continue;
        };
        next[i].vertices = path;
        if !protected.contains(&id) && !prior.contains(&id) && prior.contains(&next[j].id) {
            next[i].id = next[j].id;
            next[j].id = id;
        }
        let survivor = next[i].id;
        retired.insert(next.remove(j).id);
        work.push(survivor);
    }
    if &next == wires {
        return;
    }
    let original_by_id: std::collections::HashMap<_, _> = wires.iter().map(|w| (w.id, w)).collect();
    for w in &next {
        if original_by_id.get(&w.id).copied() != Some(w) {
            touched.push(w.id)
        }
    }
    // Removing a vertex can open a crossing. Compare physical islands, including
    // passive flags, ignoring only the identities subsumed by this operation.
    let before = islands(state, &retired);
    let original = std::mem::replace(&mut state.schematic.wires, next);
    if before != islands(state, &retired) {
        state.schematic.wires = original;
        return;
    }
    // A newly placed extension might be consumed immediately. Report the
    // surviving wire first so clients can select it after placement.
    let absorbed: HashSet<_> = retired.difference(&prior).copied().collect();
    changed.retain(|id| !absorbed.contains(id));
    touched.extend(retired.intersection(&prior).copied());
    touched.sort();
    for id in touched {
        if !changed.contains(&id) {
            changed.push(id)
        }
    }
}
