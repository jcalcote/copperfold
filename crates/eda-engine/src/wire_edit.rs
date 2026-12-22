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
    if crate::bus::find(s, w.id).is_some() {
        return spans(w, &nodes(&crate::bus::geometry(s)));
    }
    spans(w, &nodes(s))
}

pub(crate) fn remove(
    s: &mut ProjectState,
    selected: Vec<Span>,
) -> Result<ApplyEffects, EngineError> {
    let (buses, scalar): (Vec<_>, Vec<_>) = selected
        .into_iter()
        .partition(|span| crate::bus::find(s, span.wire).is_some());
    if !buses.is_empty() {
        let mut view = crate::bus::geometry(s);
        let mut result = remove(&mut view, buses)?;
        if !scalar.is_empty() {
            result.0.extend(remove(s, scalar)?.0);
        }
        crate::bus::store_geometry(s, view);
        return Ok(result);
    }
    let mut pending: HashSet<_> = scalar.into_iter().collect();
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
        let first_fragment = result.len();
        let mut path = vec![];
        let mut id = w.id;
        let mut flush = |path: &mut Vec<Point>| {
            if path.len() >= 2 {
                if id != w.id {
                    changed.push(id)
                }
                result.push(Wire {
                    width_um: w.width_um,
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
        for part in &result[first_fragment..] {
            check_ends(
                s,
                w,
                [part.vertices[0], part.vertices[part.vertices.len() - 1]],
            )?;
        }
    }
    if !pending.is_empty() {
        return Err(EngineError::InvalidGeometry);
    }
    s.schematic.wires = result;
    Ok((changed, vec![s.schematic.id], vec![]))
}

/// Desktop Break Wire uses a full length clipped to the picked span. The
/// automation command retains its stricter positive interior half-gap.
pub fn gap(span: Span, center: Point, length: Option<i64>) -> Option<(Point, Point)> {
    let Span { a, b, .. } = span;
    let Some(length) = length else {
        return Some((a, b));
    };
    if length <= 0 || a == b {
        return None;
    }
    let delta_x = i128::from(b.x) - i128::from(a.x);
    let delta_y = i128::from(b.y) - i128::from(a.y);
    let dx = delta_x as f64;
    let dy = delta_y as f64;
    let size = dx.hypot(dy);
    if length as f64 >= size {
        return Some((a, b));
    }
    // Only integer multiples of the primitive direction are on the
    // original line. Rounding x and y independently can open a distant tap.
    let (mut steps, mut remainder) = (delta_x.abs(), delta_y.abs());
    while remainder != 0 {
        (steps, remainder) = (remainder, steps % remainder);
    }
    let pitch = size / steps as f64;
    if pitch > length as f64 {
        return None;
    }
    let along = (((i128::from(center.x) - i128::from(a.x)) as f64 * dx
        + (i128::from(center.y) - i128::from(a.y)) as f64 * dy)
        / size)
        .clamp(0., size);
    let project = |d: f64| {
        let k = ((d / pitch).round() as i128).clamp(0, steps);
        Point::new(
            (i128::from(a.x) + k * (delta_x / steps)) as i64,
            (i128::from(a.y) + k * (delta_y / steps)) as i64,
        )
    };
    let half = length as f64 / 2.;
    let ends = (project(along - half), project(along + half));
    (ends.0 != ends.1 && ends != (a, b)).then_some(ends)
}

// A cut may open connections, but a newly exposed endpoint cannot
// turn a previously unjoined crossing into a T.
pub(crate) fn check_ends(
    state: &ProjectState,
    wire: &Wire,
    points: [Point; 2],
) -> Result<(), EngineError> {
    let sheet = wire.sheet_id;
    for p in points {
        if wire.vertices.first() == Some(&p) || wire.vertices.last() == Some(&p) {
            continue;
        }
        if state
            .schematic
            .sheets
            .iter()
            .filter(|s| s.id == sheet)
            .flat_map(|s| &s.buses)
            .any(|b| !b.entry && crate::bus::hit(b, p))
        {
            return Err(EngineError::WireEdit(
                "Cut would create a bus tap. Move the cut away from the bus.",
            ));
        }
        if crate::connectivity::ambiguous_crossing(state, sheet, p) {
            return Err(EngineError::WireEdit(
                "Cut would connect crossing wires. Move the cut away from the crossing.",
            ));
        }
    }
    Ok(())
}

pub fn preview_gap(
    state: &ProjectState,
    span: Span,
    center: Point,
    length: Option<i64>,
) -> Result<(Point, Point), EngineError> {
    if crate::bus::find(state, span.wire).is_some() {
        return preview_gap(&crate::bus::geometry(state), span, center, length);
    }
    let wire = state
        .schematic
        .wires
        .iter()
        .find(|w| w.id == span.wire)
        .ok_or(EngineError::UnknownId)?;
    let (left, right) = gap(span, center, length).ok_or(EngineError::WireEdit(
        "Cannot represent this gap on the wire. Choose a larger length or Segment.",
    ))?;
    check_ends(state, wire, [left, right])?;
    Ok((left, right))
}

pub(crate) fn cut(
    state: &mut ProjectState,
    span: Span,
    center: Point,
    length: Option<i64>,
) -> Result<ApplyEffects, EngineError> {
    if crate::bus::find(state, span.wire).is_some() {
        let mut view = crate::bus::geometry(state);
        let result = cut(&mut view, span, center, length)?;
        crate::bus::store_geometry(state, view);
        return Ok(result);
    }
    let s = &state.schematic;
    let index = s
        .wires
        .iter()
        .position(|w| w.id == span.wire)
        .ok_or(EngineError::UnknownId)?;
    if !segments(state, &s.wires[index]).contains(&span) {
        return Err(EngineError::InvalidGeometry);
    }
    let (left, right) = preview_gap(state, span, center, length)?;
    if (left, right) == (span.a, span.b) {
        return remove(state, vec![span]);
    }
    let wires = &mut state.schematic.wires;
    let wire = &mut wires[index];
    let mut tail = wire.vertices.split_off(span.edge + 1);
    wire.vertices.push(left);
    wire.vertices.dedup();
    tail.insert(0, right);
    tail.dedup();
    let mut changed = vec![span.wire];
    if wire.vertices.len() < 2 {
        wire.vertices = tail;
    } else if tail.len() > 1 {
        let id = Id::new_v4();
        let second = Wire {
            id,
            vertices: tail,
            ..*wire
        };
        wires.push(second);
        changed.push(id);
    }
    Ok((changed, vec![state.schematic.id], vec![]))
}

/// Insert inline handles only at new branches created by the placed wire.
/// Keep each original object intact for its references, colors and undo.
pub(crate) fn split_new_branches(
    state: &mut ProjectState,
    previous: &HashSet<(Id, Point)>,
    changed: &mut Vec<Id>,
) {
    let new = schematic_junctions(state)
        .into_iter()
        .filter(|p| !previous.contains(p))
        .collect::<Vec<_>>();
    for w in &mut state.schematic.wires {
        let mut path = Vec::new();
        for pair in w.vertices.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            path.push(a);
            let mut extra = new
                .iter()
                .filter(|(sheet, p)| {
                    *sheet == w.sheet_id && *p != a && *p != b && on_segment(*p, a, b)
                })
                .map(|(_, p)| *p)
                .collect::<Vec<_>>();
            extra.sort_by_key(|p| (p.x.abs_diff(a.x), p.y.abs_diff(a.y)));
            path.extend(extra);
        }
        if path.len() >= w.vertices.len() && !path.is_empty() {
            path.push(*w.vertices.last().expect("nonempty wire"));
            w.vertices = path;
            if !changed.contains(&w.id) {
                changed.push(w.id)
            }
        }
    }
}
