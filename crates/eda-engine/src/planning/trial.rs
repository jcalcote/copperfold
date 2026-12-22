use super::{Graph, Index, graph};
use crate::{Command, EngineError, checks, commands::RouteLeg, geometry};
use eda_model::{Id, ProjectState, Unit, stack::native_um};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub net_id: Id,
    pub legs: Vec<RouteLeg>,
    pub width: String,
    pub width_unit: Unit,
    #[serde(default)]
    pub replace: Vec<Id>,
    #[serde(default)]
    pub guided: bool,
}
#[derive(Debug, Default, Serialize)]
pub struct Score {
    pub length_um: f64,
    pub bends: usize,
    pub vias: usize,
    pub off_axis_um: f64,
    pub congestion: usize,
    pub timing_warnings: usize,
    pub total: f64,
}
#[derive(Debug, Serialize)]
pub struct Trial {
    pub score: Score,
    pub before: usize,
    pub after: usize,
    pub checked_nets: Vec<Id>,
    pub tracks: Vec<eda_model::Track>,
    pub vias: Vec<eda_model::Via>,
}
fn bad(msg: &str) -> EngineError {
    EngineError::Signal(msg.into())
}
fn score(s: &ProjectState, ids: &[Id], warnings: usize) -> Score {
    let p = &s.pcb.board.routing.planning;
    let mut r = Score {
        timing_warnings: warnings,
        vias: s.pcb.vias.iter().filter(|v| ids.contains(&v.id)).count(),
        ..Default::default()
    };
    for t in s.pcb.tracks.iter().filter(|t| ids.contains(&t.id)) {
        let heading = p
            .directions
            .iter()
            .find(|x| x.0 == t.layer)
            .map(|x| f64::from(x.1).to_radians());
        for w in t.vertices.windows(2) {
            let (dx, dy) = ((w[1].x - w[0].x) as f64, (w[1].y - w[0].y) as f64);
            r.length_um += dx.hypot(dy) * 0.00254;
            if let Some(a) = heading {
                r.off_axis_um += (dx * a.sin() - dy * a.cos()).abs() * 0.00254
            }
        }
        r.bends += t
            .vertices
            .windows(3)
            .filter(|v| {
                (v[1].x - v[0].x) as i128 * (v[2].y - v[1].y) as i128
                    != (v[1].y - v[0].y) as i128 * (v[2].x - v[1].x) as i128
            })
            .count();
    }
    let index = Index::new(geometry::copper(s));
    let near = native_um(1000);
    for a in index.copper.iter().filter(|a| ids.contains(&a.object_id)) {
        r.congestion += index
            .query(a, near)
            .iter()
            .filter(|&&j| {
                let b = &index.copper[j];
                a.net_id != b.net_id && geometry::separation(a.shape, b.shape) < near as f64
            })
            .count()
    }
    let c = &p.costs;
    r.total = r.length_um * c.length as f64
        + r.bends as f64 * c.bend as f64
        + r.vias as f64 * c.via as f64
        + r.off_axis_um * c.wrong_way as f64
        + r.congestion as f64 * c.congestion as f64
        + r.timing_warnings as f64 * c.timing as f64;
    r
}
/// Immutable baseline shared by alternatives. Screen is local and advisory.
/// Only the reviewed single proposal and commit run complete post-repour DRC.
pub struct Workspace<'a> {
    state: &'a ProjectState,
    shapes: Vec<geometry::Copper>,
    groups: std::collections::HashMap<Id, Graph>,
}
impl<'a> Workspace<'a> {
    pub fn new(state: &'a ProjectState) -> Self {
        Self {
            state,
            shapes: graph::shapes(state),
            groups: Default::default(),
        }
    }
    pub fn screen(&mut self, p: Proposal) -> Result<Trial, EngineError> {
        let mut next = self.state.clone();
        run(self, &mut next, p, false).map(|result| result.0)
    }
}
pub(super) fn preserve(old: &Graph, new: &Graph, remove: &HashSet<Id>) -> Result<(), EngineError> {
    let mut group = std::collections::HashMap::new();
    for t in old.terminals.iter().filter(|t| !remove.contains(&t.id)) {
        let target = new
            .terminals
            .iter()
            .find(|v| v.id == t.id && v.position == t.position)
            .ok_or_else(|| bad("Lost terminal"))?;
        if group
            .insert(t.group, target.group)
            .is_some_and(|g| g != target.group)
        {
            return Err(bad("Trial disconnects existing copper after repour"));
        }
    }
    Ok(())
}
pub(super) fn install(s: &mut ProjectState, p: Proposal) -> Result<Vec<Id>, EngineError> {
    let net = p.net_id;
    let board = &s.pcb.board;
    if board
        .routing
        .planning
        .nets
        .get(&net)
        .is_some_and(|n| n.protect)
    {
        return Err(bad("Net is protected"));
    }
    if board.signals.pairs.iter().any(|d| d.nets().contains(&net)) {
        return Err(bad("Pair requires coordinated routing"));
    }
    if p.legs.iter().any(|leg| {
        leg.vertices.iter().any(|v| {
            v.to_native().is_ok_and(|q| {
                q.x.unsigned_abs() >= 10_000_000_000 || q.y.unsigned_abs() >= 10_000_000_000
            })
        })
    }) {
        return Err(bad("Trial coordinates outside board limits"));
    }
    if p.legs.is_empty() || p.legs.last().is_some_and(|l| l.via.is_some()) {
        return Err(bad("Check legs. Guided trials cannot add vias"));
    }
    let remove: HashSet<_> = p.replace.iter().copied().collect();
    if remove.len() != p.replace.len() {
        return Err(bad("Duplicate replacement ID"));
    }
    for id in &remove {
        if !board.routing.generated.contains_key(id)
            || !(s
                .pcb
                .tracks
                .iter()
                .any(|t| t.id == *id && t.net_id == net && !t.locked)
                || s.pcb.vias.iter().any(|t| {
                    t.id == *id && t.net_id == net && !t.locked && !t.testpoints.contains(&true)
                }))
        {
            return Err(bad(
                "Replacement requires unlocked generated copper on this net",
            ));
        }
    }
    s.pcb.tracks.retain(|t| !remove.contains(&t.id));
    s.pcb.vias.retain(|v| !remove.contains(&v.id));
    let width_unit = p.width_unit;
    let cmd = if p.legs.len() == 1 {
        let l = p.legs.into_iter().next().unwrap();
        Command::CommitRoute {
            net_id: net,
            layer: l.layer,
            width: l.width.unwrap_or(p.width),
            width_unit,
            vertices: l.vertices,
            push_obstacles: false,
            push_vias: false,
            walkaround: false,
            auto_neck: false,
            remove_antennas: false,
            loop_removal: Default::default(),
            radius_um: None,
        }
    } else {
        Command::CommitRouteWithVias {
            net_id: net,
            width: p.width,
            width_unit,
            legs: p.legs,
            push_obstacles: false,
            push_vias: false,
            walkaround: false,
            auto_neck: false,
            remove_antennas: false,
            loop_removal: Default::default(),
            radius_um: None,
        }
    };
    let (ids, _, _) = crate::commands::apply_with_options(s, cmd, false)?;
    if p.guided && s.pcb.vias.iter().any(|v| ids.contains(&v.id)) {
        return Err(bad("Guided trials cannot insert vias"));
    }
    Ok(ids)
}
fn run(
    base: &mut Workspace<'_>,
    s: &mut ProjectState,
    p: Proposal,
    complete: bool,
) -> Result<(Trial, Vec<Id>), EngineError> {
    let net = p.net_id;
    let before = base.state;
    let remove: HashSet<_> = p.replace.iter().copied().collect();
    let mut ids = install(s, p.clone())?;
    crate::route_nodes::validate(before, s, &ids)?;
    if !before
        .pcb
        .tracks
        .iter()
        .filter(|t| !remove.contains(&t.id))
        .eq(s.pcb.tracks.iter().filter(|t| !ids.contains(&t.id)))
        || !before
            .pcb
            .vias
            .iter()
            .filter(|v| !remove.contains(&v.id))
            .eq(s.pcb.vias.iter().filter(|v| !ids.contains(&v.id)))
    {
        return Err(bad("Trial changed existing copper"));
    }
    let b = graph::shapes(s);
    let mut checked_nets = vec![];
    let mut counts = (0, 0);
    for n in &s.pcb.nets {
        if n.id != net
            && !s.pcb.board.stack.iter().any(|r| r.plane == Some(n.id))
            && !s
                .pcb
                .board
                .pours
                .polygons
                .iter()
                .any(|z| matches!(z.zone,eda_model::pcb::Zone::Pour(id) if id==n.id))
        {
            continue;
        }
        checked_nets.push(n.id);
        let old = base
            .groups
            .entry(n.id)
            .or_insert_with(|| Graph::from_shapes(before, n, &base.shapes));
        let new = Graph::from_shapes(s, n, &b);
        preserve(old, &new, &remove)?;
        if n.id == net {
            counts = (old.groups, new.groups)
        }
    }
    if counts.1 > counts.0 || counts.1 == counts.0 && remove.is_empty() {
        return Err(bad(
            "Trial must join disconnected groups or replace generated copper",
        ));
    }
    let warnings = crate::signals::timing::reports(s)
        .iter()
        .map(|r| r.issues.len())
        .sum();
    if complete {
        let baseline = checks::drc(before);
        for f in checks::drc(s) {
            // An improved multi-drop net may still have a different nearest open endpoint.
            if f.rule_id == "DRC_UNROUTED"
                && counts.1 < counts.0
                && f.object_ids.iter().all(|id| {
                    b.iter()
                        .any(|c| c.net_id == Some(net) && c.object_id == *id)
                })
            {
                continue;
            }
            if !baseline.contains(&f) {
                return Err(bad(&format!("{} · {}", f.rule_id, f.explanation)));
            }
        }
    }
    let result = Trial {
        score: score(s, &ids, warnings),
        before: counts.0,
        after: counts.1,
        checked_nets,
        tracks: s
            .pcb
            .tracks
            .iter()
            .filter(|t| ids.contains(&t.id))
            .cloned()
            .collect(),
        vias: s
            .pcb
            .vias
            .iter()
            .filter(|t| ids.contains(&t.id))
            .cloned()
            .collect(),
    };
    let batch = Id::new_v4();
    let generated = &mut s.pcb.board.routing.generated;
    generated.retain(|id, _| !remove.contains(id));
    for id in &ids {
        generated.insert(*id, batch);
    }
    ids.extend(p.replace);
    Ok((result, ids))
}
pub fn evaluate(s: &ProjectState, p: Proposal) -> Result<Trial, EngineError> {
    run(&mut Workspace::new(s), &mut s.clone(), p, true).map(|x| x.0)
}
pub(crate) fn apply(s: &mut ProjectState, p: Proposal) -> Result<Vec<Id>, EngineError> {
    let before = s.clone();
    run(&mut Workspace::new(&before), s, p, true).map(|x| x.1)
}
