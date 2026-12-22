//! Local edits on explicit PCB track selections. Replacements retain the first run's identity.
use crate::{
    EngineError, checks,
    geometry::{self, Shape},
};
use eda_model::{
    Id, Layer, Point, ProjectState, Track,
    pcb::{CopperKind, FixedCopper},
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

fn round(t: &Track, radius: u32, at: Option<usize>) -> Result<(Vec<Track>, Vec<Primitive>)> {
    let mut arcs = Vec::new();
    let mut runs = Vec::new();
    let mut points = vec![t.vertices[0]];
    let mut next = t.id;
    for (i, p) in t.vertices.windows(3).enumerate() {
        if at.is_none_or(|j| j == i)
            && let Some(arc) = bend(t, p, eda_model::stack::native_um(radius) as f64)?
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

fn drop_at(t: &Track, a: Point, b: Point, lands: &[geometry::Copper]) -> Option<FixedCopper> {
    let land = lands.iter().find(|p| {
        p.net_id == Some(t.net_id) && p.layers & t.layer.bit() != 0 && p.shape.center() == a
    })?;
    let r = match land.shape {
        Shape::Circle(_, r) | Shape::Capsule(_, _, r) => r,
        Shape::Rect(p, q) | Shape::RoundedRect(p, q, _) => {
            (q.x - p.x).abs().min((q.y - p.y).abs()) / 2.
        }
    };
    let (dx, dy) = (b.x as f64 - a.x as f64, b.y as f64 - a.y as f64);
    let length = dx.hypot(dy);
    let half = t.width as f64 / 2.;
    let reach = (2. * r).min(length / 2.);
    if half >= r * 0.8 || reach <= r {
        return None;
    }
    let point = |x: f64, y: f64| {
        Point::new(
            (a.x as f64 + (dx * x - dy * y) / length).round() as i64,
            (a.y as f64 + (dy * x + dx * y) / length).round() as i64,
        )
    };
    let region = FixedCopper {
        id: Id::new_v4(),
        kind: CopperKind::Teardrop,
        locked: false,
        layer: t.layer,
        net_id: Some(t.net_id),
        vertices: vec![
            a,
            point(0.35 * r, -0.9 * r),
            point(reach, -half),
            point(reach, half),
            point(0.35 * r, 0.9 * r),
        ],
    };
    region.valid_geometry().then_some(region)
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
    radius: u32,
) -> Result<()> {
    if radius == 0 {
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
        for id in edit(s, ids, RouteAction::Round, None, Some(radius))? {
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
    use RouteAction::*;
    let selected: HashSet<_> = ids.iter().copied().collect();
    if ids.is_empty()
        || ids.len() != selected.len()
        || segment.is_some()
            && (ids.len() != 1 || !matches!(action, Round | Retrace | UnrouteSegment))
    {
        return Err(BAD);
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
    if action == Gloss {
        changed = crate::gloss::selected(&mut trial, Some(&selected));
    } else if matches!(action, Teardrops | RemoveTeardrops) {
        let lands = geometry::lands(s);
        let fixed = &mut trial.pcb.board.fixed_copper;
        for t in &tracks {
            let n = t.vertices.len();
            for (a, b) in [
                (t.vertices[0], t.vertices[1]),
                (t.vertices[n - 1], t.vertices[n - 2]),
            ] {
                let same = |f: &FixedCopper| {
                    f.kind == CopperKind::Teardrop
                        && f.net_id == Some(t.net_id)
                        && f.layer == t.layer
                        && f.vertices.first() == Some(&a)
                        && f.vertices.len() == 5
                        && {
                            let q = f.vertices[2];
                            let r = f.vertices[3];
                            let tip = Point::new(q.x.midpoint(r.x), q.y.midpoint(r.y));
                            geometry::separation(
                                Shape::Circle(tip.into(), 0.),
                                Shape::Capsule(a.into(), b.into(), 0.),
                            ) < 2.
                        }
                };
                if let Some(i) = fixed.iter().position(same) {
                    if action == RemoveTeardrops {
                        if fixed[i].locked {
                            return Err(crate::copper_lock::LOCKED);
                        }
                        changed.push(fixed.remove(i).id);
                    }
                } else if action == Teardrops
                    && let Some(region) = drop_at(t, a, b, &lands)
                {
                    changed.push(region.id);
                    fixed.push(region);
                }
            }
        }
    } else {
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
                let policy = checks::physical::settings(s, t.net_id, t.layer.bit());
                let width = policy
                    .preferred_track_width
                    .unwrap_or(policy.default_track_width)
                    .max(policy.default_track_width);
                if action == Retrace && width == t.width {
                    continue;
                }
                if let Some(j) = segment {
                    if j >= t.vertices.len() - 1 {
                        return Err(BAD);
                    }
                    let mut runs = Vec::new();
                    for (points, w) in [
                        (&t.vertices[..=j], t.width),
                        (&t.vertices[j..=j + 1], width),
                        (&t.vertices[j + 1..], t.width),
                    ] {
                        if points.len() > 1 {
                            runs.push(Track {
                                id: if runs.is_empty() { t.id } else { Id::new_v4() },
                                vertices: points.to_vec(),
                                width: w,
                                ..*t
                            });
                        }
                    }
                    runs
                } else if action == Retrace {
                    vec![Track { width, ..t.clone() }]
                } else {
                    return Err(BAD);
                }
            };
            changed.push(t.id);
            for r in runs.iter().skip(1) {
                changed.push(r.id);
                parent.insert(r.id, t.id);
            }
            trial.pcb.tracks.splice(i..=i, runs);
        }
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    if action != RemoveTeardrops {
        checks::physical::guard(&trial, &changed)?;
        if parent.is_empty() && action != Teardrops {
            crate::route_nodes::validate(s, &trial, &changed)?
        } else if action != Teardrops {
            preserve(s, &trial, &ids, &parent)?;
            // Parent IDs were normalized above. Check only local geometry here,
            // keeping a full-board pour and DRC out of the interactive preview.
            crate::route_nodes::validate(&trial, &trial, &changed)?;
        } else if let Some(f) = checks::drc(&trial).into_iter().find(|f| {
            f.severity != eda_model::Severity::Warning
                && f.rule_id != "DRC_UNROUTED"
                && f.object_ids.iter().any(|id| changed.contains(id))
        }) {
            return Err(EngineError::RouteEdit(format!(
                "Route edit blocked by {} · {}",
                f.rule_id, f.explanation
            )));
        }
    }
    *s = trial;
    Ok(changed)
}
