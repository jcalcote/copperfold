//! Local edits on explicit PCB track selections. Replacements retain the first run's identity.
use crate::{EngineError, checks, geometry};
use eda_model::{
    Id, Layer, Point, ProjectState, Track,
    primitive::{Face, Kind, Primitive},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteAction {
    Gloss,
    Retrace,
    UnrouteSegment,
    Round,
    Teardrops,
    RemoveTeardrops,
}
type Result<T> = std::result::Result<T, EngineError>;
const BAD: EngineError = EngineError::InvalidGeometry;
const TIGHT: EngineError = EngineError::SlideBlocked(
    "Radius does not fit between the adjacent corners. Choose a smaller radius",
);

fn bend(t: &Track, p: &[Point], radius: f64) -> Result<Option<Primitive>> {
    let face = match t.layer {
        Layer::TopCopper => Face::Top,
        Layer::BottomCopper => Face::Bottom,
        Layer::Inner(n) => Face::Inner(n),
        _ => return Err(BAD),
    };
    let template = Primitive {
        net_id: Some(t.net_id),
        face,
        width: t.width,
        width_nm: t.width_nm,
        routed: true,
        ..Default::default()
    };
    stroke_bend(&template, p, radius)
}
pub(crate) fn stroke_bend(
    template: &Primitive,
    p: &[Point],
    radius: f64,
) -> Result<Option<Primitive>> {
    if p.len() != 3 {
        return Err(BAD);
    }
    let vector = |a: Point, b: Point| {
        let x = b.x as f64 - a.x as f64;
        let y = b.y as f64 - a.y as f64;
        let len = x.hypot(y);
        (x / len, y / len, len)
    };
    let (x, y, l) = vector(p[0], p[1]);
    let (u, v, r) = vector(p[1], p[2]);
    let cross = x * v - y * u;
    let dot = x * u + y * v;
    if cross.abs() < 1e-10 {
        return if dot > 0. { Ok(None) } else { Err(TIGHT) };
    }
    let trim = radius * cross.abs() / (1. + dot);
    if !trim.is_finite() || trim >= l || trim >= r || radius * 2. < template.width as f64 {
        return Err(TIGHT);
    }
    let at = |dx: f64, dy: f64| {
        Point::new(
            (p[1].x as f64 + dx).round() as i64,
            (p[1].y as f64 + dy).round() as i64,
        )
    };
    let a = at(-x * trim, -y * trim);
    let b = at(u * trim, v * trim);
    let c = at(
        -x * trim - y * radius * cross.signum(),
        -y * trim + x * radius * cross.signum(),
    );

    let arc = Primitive {
        id: Id::new_v4(),
        kind: if template.keepout() {
            Kind::KeepoutArc
        } else {
            Kind::Arc
        },
        points: vec![c, a, a, b],
        clockwise: cross < 0.,
        ..template.clone()
    };
    if a == b || !arc.valid() || arc.path().last() != Some(&b) {
        return Err(TIGHT);
    }
    Ok(Some(arc))
}

fn round(t: &Track, radius: i64, at: Option<usize>) -> Result<(Vec<Track>, Vec<Primitive>)> {
    let mut arcs = Vec::new();
    let mut runs = Vec::new();
    let mut points = vec![t.vertices[0]];
    let mut next = t.id;
    for (i, p) in t.vertices.windows(3).enumerate() {
        if at.is_none_or(|j| j == i)
            && let Some(arc) = bend(t, p, radius as f64)?
        {
            let a = arc.points[1];
            let q = *points.last().unwrap();
            let forward = (a.x as f64 - q.x as f64) * (p[1].x as f64 - p[0].x as f64)
                + (a.y as f64 - q.y as f64) * (p[1].y as f64 - p[0].y as f64);
            if forward <= 0. {
                return Err(TIGHT);
            }
            points.push(a);
            runs.push(Track {
                id: next,
                vertices: points,
                ..*t
            });
            points = vec![arc.points[3]];
            next = Id::new_v4();
            arcs.push(arc);
        } else {
            points.push(p[1]);
        }
    }
    let end = *t.vertices.last().ok_or(BAD)?;
    if points.last() == Some(&end) {
        return Err(TIGHT);
    }
    points.push(end);
    runs.push(Track {
        id: next,
        vertices: points,
        ..*t
    });
    Ok((runs, arcs))
}

// Track splits change object IDs. Map all children back to their parent for
// the contact guard so a tee, pad or fixed area cannot be silently abandoned.
pub(crate) fn preserve(
    before: &ProjectState,
    after: &ProjectState,
    ids: &[Id],
    parent: &HashMap<Id, Id>,
) -> Result<()> {
    let selected: HashSet<_> = ids.iter().copied().collect();
    let map = |id| parent.get(&id).copied().unwrap_or(id);
    let contacts = |s: &ProjectState| {
        let shapes = geometry::copper(s);
        let mut links = HashSet::new();
        for a in shapes
            .iter()
            .filter(|a| selected.contains(&map(a.object_id)))
        {
            for b in &shapes {
                let (i, j) = (map(a.object_id), map(b.object_id));
                if i != j
                    && a.net_id == b.net_id
                    && a.layers & b.layers != 0
                    && geometry::separation(a.shape, b.shape) == 0.
                {
                    links.insert((i, j));
                }
            }
        }
        for (i, j) in crate::fixed_copper::attached(s, &shapes) {
            links.insert((map(i), map(j)));
        }
        links
    };
    if !contacts(before).is_subset(&contacts(after)) {
        return Err(EngineError::SlideBlocked(
            "Edit would detach a copper contact",
        ));
    }
    Ok(())
}
pub(super) fn round_route(
    s: &mut ProjectState,
    changed: &mut Vec<Id>,
    created: usize,
    radius: i64,
) -> Result<()> {
    if radius <= 0 {
        return Err(BAD);
    }
    // A waypoint along a straight bearing is not a corner. Remove it
    // before computing tangent distances, without changing reversals.
    for t in s
        .pcb
        .tracks
        .iter_mut()
        .filter(|t| changed[..created].contains(&t.id))
    {
        let mut points = Vec::with_capacity(t.vertices.len());
        for &p in &t.vertices {
            let n = points.len();
            if n >= 2 && crate::connectivity::on_segment(points[n - 1], points[n - 2], p) {
                points.pop();
            }
            points.push(p);
        }
        t.vertices = points;
    }
    let ids = s
        .pcb
        .tracks
        .iter()
        .filter(|t| changed[..created].contains(&t.id) && t.vertices.len() > 2)
        .map(|t| t.id)
        .collect::<Vec<_>>();
    if !ids.is_empty() {
        for id in edit_native(s, ids, RouteAction::Round, None, Some(radius))? {
            if !changed.contains(&id) {
                changed.push(id);
            }
        }
    }
    Ok(())
}
pub(crate) fn edit(
    s: &mut ProjectState,
    ids: Vec<Id>,
    action: RouteAction,
    segment: Option<usize>,
    radius: Option<u32>,
) -> Result<Vec<Id>> {
    edit_native(
        s,
        ids,
        action,
        segment,
        radius.map(eda_model::stack::native_um),
    )
}
fn edit_native(
    s: &mut ProjectState,
    ids: Vec<Id>,
    action: RouteAction,
    segment: Option<usize>,
    radius: Option<i64>,
) -> Result<Vec<Id>> {
    use RouteAction::*;
    let selected: HashSet<_> = ids.iter().copied().collect();
    if ids.is_empty()
        || ids.len() != selected.len()
        || segment.is_some()
            && (ids.len() != 1 || !matches!(action, Round | Retrace | UnrouteSegment))
    {
        return Err(BAD);
    }
    if matches!(action, Teardrops | RemoveTeardrops) {
        if s.pcb
            .tracks
            .iter()
            .any(|t| selected.contains(&t.id) && t.locked)
        {
            return Err(crate::copper_lock::LOCKED);
        }
        if ids.iter().any(|id| {
            !s.pcb.tracks.iter().any(|t| t.id == *id)
                && !geometry::lands(s).iter().any(|l| l.object_id == *id)
        }) {
            return Err(EngineError::UnknownId);
        }
        return crate::teardrops::apply(
            s,
            Some(&ids),
            action == RemoveTeardrops,
            s.pcb.board.drops.settings,
            &mut vec![],
        );
    }
    if segment.is_none() && matches!(action, Gloss | Retrace) {
        return crate::commands::interactive::revise(
            s,
            &ids,
            false,
            (action == Gloss).then_some(2),
        );
    }
    let tracks: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| selected.contains(&t.id))
        .cloned()
        .collect();
    if tracks.len() != ids.len() {
        return Err(EngineError::UnknownId);
    }
    if let Some(j) = segment
        && j >= tracks[0]
            .vertices
            .len()
            .saturating_sub(if action == Round { 2 } else { 1 })
    {
        return Err(BAD);
    }
    if tracks.iter().any(|t| t.locked) {
        return Err(crate::copper_lock::LOCKED);
    }
    if action == UnrouteSegment {
        return crate::unwind::apply(
            s,
            vec![crate::unwind::Pick {
                object_id: ids[0],
                segment_index: segment.ok_or(BAD)?,
            }],
            true,
        );
    }
    let mut trial = s.clone();
    let mut changed = Vec::new();
    let mut parent = HashMap::new();
    for t in &tracks {
        let i = trial
            .pcb
            .tracks
            .iter()
            .position(|r| r.id == t.id)
            .ok_or(BAD)?;
        let runs = if action == Round {
            let (runs, arcs) = round(t, radius.filter(|v| *v > 0).ok_or(BAD)?, segment)?;
            if arcs.is_empty() {
                continue;
            }
            for a in arcs {
                changed.push(a.id);
                parent.insert(a.id, t.id);
                trial.pcb.board.primitives.push(a);
            }
            runs
        } else {
            let mut isolated = s.clone();
            let j = segment.ok_or(BAD)?;
            isolated.pcb.tracks[i].vertices = t.vertices[j..=j + 1].to_vec();
            let (width, exact) = crate::commands::interactive::retrace_width(
                &isolated,
                t.id,
                t.net_id,
                t.layer.bit(),
            )?;
            if action == Retrace
                && eda_model::dimension::scalar(width, exact)
                    == eda_model::dimension::scalar(t.width, t.width_nm)
            {
                continue;
            }
            let mut runs = Vec::new();
            for (points, w, width_nm) in [
                (&t.vertices[..=j], t.width, t.width_nm),
                (&t.vertices[j..=j + 1], width, exact),
                (&t.vertices[j + 1..], t.width, t.width_nm),
            ] {
                if points.len() > 1 {
                    runs.push(Track {
                        id: if runs.is_empty() { t.id } else { Id::new_v4() },
                        vertices: points.to_vec(),
                        width: w,
                        width_nm,
                        ..*t
                    });
                }
            }
            runs
        };
        changed.push(t.id);
        for r in runs.iter().skip(1) {
            changed.push(r.id);
            parent.insert(r.id, t.id);
        }
        trial.pcb.tracks.splice(i..=i, runs);
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    checks::physical::guard(&trial, &changed)?;
    if parent.is_empty() {
        crate::route_nodes::validate(s, &trial, &changed)?
    } else {
        preserve(s, &trial, &ids, &parent)?;
        // Parent IDs were normalized above. Check only local geometry here,
        // keeping a full-board pour and DRC out of the interactive preview.
        crate::route_nodes::validate(&trial, &trial, &changed)?;
    }
    *s = trial;
    Ok(changed)
}
