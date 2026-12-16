//! Segment sub-selection uses the electrical span under the pointer, including
//! implicit T nodes. Revalidate the exact span at execution so stale picks fail.
use crate::commands::{ApplyEffects, EngineError};
use crate::connectivity::{on_segment, schematic_junctions};
use eda_model::{Id, Point, ProjectState, Wire};
use std::collections::HashSet;
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Span {
    pub wire: Id,
    pub edge: usize,
    pub a: Point,
    pub b: Point,
}

fn spans(w: &Wire, nodes: &[(Id, Point)]) -> Vec<Span> {
    let mut out = vec![];
    for (edge, line) in w.vertices.windows(2).enumerate() {
        let [a, b] = [line[0], line[1]];
        let mut points = vec![a, b];
        points.extend(
            nodes
                .iter()
                .filter(|(sheet, p)| *sheet == w.sheet_id && on_segment(*p, a, b))
                .map(|(_, p)| *p),
        );
        points.sort_by_key(|p| u128::from(p.x.abs_diff(a.x)) + u128::from(p.y.abs_diff(a.y)));
        points.dedup();
        out.extend(points.windows(2).map(|e| Span {
            wire: w.id,
            edge,
            a: e[0],
            b: e[1],
        }));
    }
    out
}

fn nodes(s: &ProjectState) -> Vec<(Id, Point)> {
    let mut n = schematic_junctions(s);
    n.extend(
        s.schematic
            .junctions
            .iter()
            .map(|j| (j.sheet_id, j.position)),
    );
    n
}

pub fn segments(s: &ProjectState, w: &Wire) -> Vec<Span> {
    spans(w, &nodes(s))
}

pub(crate) fn remove(
    s: &mut ProjectState,
    selected: Vec<Span>,
) -> Result<ApplyEffects, EngineError> {
    let mut pending: HashSet<_> = selected.into_iter().collect();
    if pending.is_empty() {
        return Err(EngineError::InvalidGeometry);
    }
    let nodes = nodes(s);
    let mut changed = vec![];
    let mut result = vec![];
    for w in &s.schematic.wires {
        if !pending.iter().any(|p| p.wire == w.id) {
            result.push(w.clone());
            continue;
        }
        changed.push(w.id);
        let mut path = vec![];
        let mut id = w.id;
        let mut flush = |path: &mut Vec<Point>| {
            if path.len() >= 2 {
                if id != w.id {
                    changed.push(id)
                }
                result.push(Wire {
                    id,
                    sheet_id: w.sheet_id,
                    color: w.color,
                    vertices: std::mem::take(path),
                });
                id = Id::new_v4();
            }
        };
        for span in spans(w, &nodes) {
            if pending.remove(&span) {
                flush(&mut path)
            } else {
                if path.is_empty() {
                    path.push(span.a)
                }
                path.push(span.b);
            }
        }
        flush(&mut path);
    }
    if !pending.is_empty() {
        return Err(EngineError::InvalidGeometry);
    }
    s.schematic.wires = result;
    Ok((changed, vec![s.schematic.id], vec![]))
}
