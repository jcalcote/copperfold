//! A batch is a revision-bound set of additions. Retry passes can discard
//! their own speculative work, never a pre-route from the project.
mod global;
mod maze;
use super::{Graph, Proposal, Scope, Terminal, graph, job, trial};
use crate::EngineError;
use eda_model::{Id, Layer, ProjectState, Track, Via};
pub use global::Metrics;
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::HashSet, time::Instant};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    #[default]
    Default,
    ViaMiser,
    Orthogonal,
    GloballyOptimizedMain,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    pub scope: Scope,
    pub strategy: Strategy,
    pub layers: Vec<Layer>,
    pub grid_um: u32,
    pub max_nodes: usize,
    pub max_vias: u8,
    pub passes: u8,
    pub cleanup: bool,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            scope: Scope::default(),
            strategy: Strategy::Default,
            layers: vec![],
            grid_um: 500,
            max_nodes: 25000,
            max_vias: 2,
            passes: 2,
            cleanup: true,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub net: Id,
    pub name: String,
    pub start: Terminal,
    pub end: Terminal,
    pub reason: Option<String>,
    #[serde(skip)]
    layers: Vec<Layer>,
    #[serde(skip)]
    priority: u8,
}
#[derive(Debug, Default, Serialize)]
pub struct Review {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimization: Option<Metrics>,
    pub requested: usize,
    pub completed: usize,
    pub remaining: Vec<Item>,
    pub proposals: Vec<Proposal>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub length_mm: f64,
    pub bends: usize,
    pub elapsed_ms: u128,
    pub passes: usize,
    pub stopped: bool,
    pub import_notes: Vec<String>,
    pub baseline_findings: usize,
}
#[derive(Default, Debug, Serialize)]
pub struct Update {
    pub pass: usize,
    pub done: usize,
    pub total: usize,
    pub completed: usize,
    pub net: String,
}
fn connected(g: &Graph, item: &Item) -> bool {
    let group = |t: Terminal| {
        g.terminals
            .iter()
            .find(|x| x.id == t.id && x.position == t.position)
            .map(|x| x.group)
    };
    group(item.start).is_some_and(|i| group(item.end) == Some(i))
}
fn endpoints(s: &ProjectState, item: &Item) -> Result<Option<(Graph, [Terminal; 2])>, String> {
    let n = s
        .pcb
        .nets
        .iter()
        .find(|n| n.id == item.net)
        .ok_or("Unknown net")?;
    let g = Graph::build(s, n);
    if connected(&g, item) {
        return Ok(None);
    }
    let access = |t: Terminal, other: Terminal| {
        let group = g
            .terminals
            .iter()
            .find(|v| v.id == t.id && v.position == t.position)?
            .group;
        let mask = item.layers.iter().fold(0, |m, l| m | l.bit());
        g.terminals
            .iter()
            .filter(|a| a.group == group && a.layers & mask != 0)
            .min_by_key(|a| {
                let dx = i128::from(a.position.x) - i128::from(other.position.x);
                let dy = i128::from(a.position.y) - i128::from(other.position.y);
                dx * dx + dy * dy
            })
            .copied()
    };
    let start = access(item.start, item.end).ok_or("No enabled start layer")?;
    let end = access(item.end, start).ok_or("No enabled destination layer")?;
    Ok(Some((g, [start, end])))
}
fn route(
    s: &mut ProjectState,
    item: &Item,
    reserve: usize,
    req: &Request,
    live: &mut impl FnMut() -> bool,
    findings: &mut Vec<eda_model::Finding>,
    bias: global::Bias,
) -> Result<Option<Proposal>, String> {
    let Some((g, [start, end])) = endpoints(s, item)? else {
        return Ok(None);
    };
    let n = s.pcb.nets.iter().find(|n| n.id == item.net).unwrap();
    let search = |reserve, live: &mut _| {
        let mut map = maze::Map::new(s, item.net, &item.layers);
        map.bias = bias;
        map.search([start, end], reserve, req, live)
    };
    let p = match search(reserve, live) {
        Err(_) if reserve > 0 && live() => search(0, live)?,
        other => other?,
    };
    let mut next = s.clone();
    let ids = trial::install(&mut next, p.clone()).map_err(|e| e.to_string())?;
    crate::route_nodes::validate(s, &next, &ids).map_err(|e| e.to_string())?;
    let group = Graph::build(&next, n);
    if !connected(&group, item) || group.groups >= g.groups {
        return Err("Path missed the requested groups".into());
    }
    trial::preserve(&g, &group, &HashSet::new()).map_err(|e| e.to_string())?;
    // Reuse the last accepted DRC. Never advance it for a rejected path.
    let after = crate::checks::drc(&next);
    let shapes = graph::shapes(&next);
    check_findings(findings, &after, &shapes, &HashSet::from([item.net]))?;
    if !s.pcb.board.pours.polygons.is_empty() || s.pcb.board.stack.iter().any(|l| l.plane.is_some())
    {
        let prior = graph::shapes(s);
        let b = &s.pcb.board;
        for n in s.pcb.nets.iter().filter(|n| {
            n.id != item.net
                && (b.stack.iter().any(|l| l.plane == Some(n.id))
                    || b.pours
                        .polygons
                        .iter()
                        .any(|p| p.zone == eda_model::pcb::Zone::Pour(n.id)))
        }) {
            trial::preserve(
                &Graph::from_shapes(s, n, &prior),
                &Graph::from_shapes(&next, n, &shapes),
                &HashSet::new(),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    *findings = after;
    *s = next;
    Ok(Some(p))
}
fn check_findings(
    baseline: &[eda_model::Finding],
    new: &[eda_model::Finding],
    shapes: &[crate::geometry::Copper],
    affected: &HashSet<Id>,
) -> Result<(), String> {
    for f in new {
        if baseline.contains(f) {
            continue;
        }
        if f.rule_id == "DRC_UNROUTED"
            && !f.object_ids.is_empty()
            && f.object_ids.iter().all(|id| {
                shapes
                    .iter()
                    .any(|c| c.object_id == *id && c.net_id.is_some_and(|n| affected.contains(&n)))
            })
        {
            continue;
        }
        return Err(format!("{} · {}", f.rule_id, f.explanation));
    }
    Ok(())
}
fn summarize(
    s: &ProjectState,
    state: &ProjectState,
    tasks: &[Item],
    reasons: &[Option<String>],
    result: &mut Review,
) {
    let shapes = graph::shapes(state);
    let mut graphs = std::collections::HashMap::new();
    for (i, item) in tasks.iter().enumerate() {
        let g = graphs.entry(item.net).or_insert_with(|| {
            Graph::from_shapes(
                state,
                state.pcb.nets.iter().find(|n| n.id == item.net).unwrap(),
                &shapes,
            )
        });
        if !connected(g, item) {
            let mut missed = item.clone();
            missed.reason = reasons[i].clone().or_else(|| Some("Not attempted".into()));
            result.remaining.push(missed);
        }
    }
    result.completed = tasks.len() - result.remaining.len();
    result.tracks = state.pcb.tracks[s.pcb.tracks.len()..].to_vec();
    result.vias = state.pcb.vias[s.pcb.vias.len()..].to_vec();
    for t in &result.tracks {
        result.bends += t.vertices.len().saturating_sub(2);
        for w in t.vertices.windows(2) {
            result.length_mm +=
                ((w[1].x - w[0].x) as f64).hypot((w[1].y - w[0].y) as f64) * 0.00000254
        }
    }
}
fn better(a: &Review, b: &Review, strategy: Strategy) -> bool {
    let key = |r: &Review| {
        (
            r.remaining.len(),
            if strategy == Strategy::ViaMiser {
                r.vias.len()
            } else {
                0
            },
            (r.length_mm * 1000.) as u64 + r.vias.len() as u64 * 5000 + r.bends as u64 * 250,
        )
    };
    key(a) < key(b)
}
pub fn review(
    s: &ProjectState,
    req: &Request,
    mut live: impl FnMut() -> bool,
    mut publish: impl FnMut(Update),
) -> Result<Review, String> {
    let now = Instant::now();
    let b = &s.pcb.board;
    if req.scope.guided
        || !(50..=2000).contains(&req.grid_um)
        || !(1..=8).contains(&req.passes)
        || !(1..=250000).contains(&req.max_nodes)
        || req.max_vias > 8
        || req.layers.iter().any(|&l| !b.signal(l))
    {
        return Err("Check batch scope, signal layers and search limits".into());
    }
    let report = job::scan(s, &req.scope, |_| live())?;
    let mut tasks = vec![];
    for row in report.rows {
        let layers: Vec<_> = row
            .layers
            .into_iter()
            .filter(|l| req.layers.is_empty() || req.layers.contains(l))
            .collect();
        for i in row.selected {
            let c = &row.graph.connections[i];
            tasks.push(Item {
                net: row.net,
                name: row.name.clone(),
                priority: row.priority,
                start: c.start,
                end: c.end,
                layers: layers.clone(),
                reason: match row.status.as_str() {
                    "Protected" | "Needs pair routing" => Some(row.status.clone()),
                    _ if layers.is_empty() => Some("No permitted layer".into()),
                    _ => None,
                },
            });
        }
    }
    let mut best = None;
    let mut order: Vec<_> = (0..tasks.len()).collect();
    order.sort_by_key(|&i| {
        let t = &tasks[i];
        let a = t.start.position;
        let b = t.end.position;
        (
            Reverse(t.priority),
            if a.x.abs_diff(b.x) > a.y.abs_diff(b.y) {
                a.y + b.y
            } else {
                a.x + b.x
            },
        )
    });
    if req.strategy == Strategy::GloballyOptimizedMain {
        let mut result = global::solve(
            s,
            req,
            &tasks,
            order,
            &report.findings,
            &mut live,
            &mut publish,
        )?;
        result.elapsed_ms = now.elapsed().as_millis();
        result.import_notes = report.import_notes;
        result.baseline_findings = report.findings.len();
        return Ok(result);
    }
    let mut blocked = HashSet::new();
    let mut stopped = false;
    let mut passes = 0;
    for pass in 0..req.passes as usize {
        passes += 1;
        // Rip up the previous speculative pass. Failing nets go first within
        // their priority band. Only retain an improvement on the original scope.
        if pass > 0 {
            order.reverse();
            order.sort_by_key(|i| (Reverse(tasks[*i].priority), !blocked.contains(i)));
        }
        blocked.clear();
        let mut state = s.clone();
        let mut findings = report.findings.clone();
        let mut result = Review {
            requested: tasks.len(),
            ..Default::default()
        };
        let mut reasons = vec![None; tasks.len()];
        let mut done = 0;
        for (k, &i) in order.iter().enumerate() {
            let item = &tasks[i];
            publish(Update {
                pass: passes,
                done: k,
                total: tasks.len(),
                completed: done,
                net: item.name.clone(),
            });
            if !live() {
                stopped = true;
                break;
            }
            if let Some(e) = &item.reason {
                reasons[i] = Some(e.clone());
                continue;
            }
            let reserve = if item.layers.len() == 1 && !b.fixed_copper.is_empty() {
                order.len() - k - 1
            } else {
                0
            };
            match route(
                &mut state,
                item,
                reserve,
                req,
                &mut live,
                &mut findings,
                Default::default(),
            ) {
                Ok(p) => {
                    result.proposals.extend(p);
                    done += 1
                }
                Err(e) => {
                    reasons[i] = Some(e);
                    blocked.insert(i);
                }
            }
        }
        summarize(s, &state, &tasks, &reasons, &mut result);
        if best
            .as_ref()
            .is_none_or(|r| better(&result, r, req.strategy))
        {
            best = Some(result)
        }
        if stopped || blocked.is_empty() || tasks.len() < 2 {
            break;
        }
    }
    let mut r = best.unwrap();
    r.elapsed_ms = now.elapsed().as_millis();
    r.passes = passes;
    r.stopped = stopped;
    r.import_notes = report.import_notes;
    r.baseline_findings = report.findings.len();
    Ok(r)
}

pub(crate) fn apply(
    s: &mut ProjectState,
    proposals: Vec<Proposal>,
) -> Result<Vec<Id>, EngineError> {
    if proposals.is_empty() || proposals.iter().any(|p| !p.replace.is_empty()) {
        return Err(EngineError::Signal("Batch requires additive routes".into()));
    }
    // Replay the reviewed geometry once. Revalidating the full board for
    // every prefix would stall the owner for minutes on a large selection.
    let original = s.clone();
    let mut ids = vec![];
    let mut affected = HashSet::new();
    for p in proposals {
        affected.insert(p.net_id);
        ids.extend(trial::install(s, p)?);
    }
    crate::route_nodes::validate(&original, s, &ids)?;
    let before = graph::shapes(&original);
    let after = graph::shapes(s);
    for n in &s.pcb.nets {
        let prior = Graph::from_shapes(&original, n, &before);
        let current = Graph::from_shapes(s, n, &after);
        trial::preserve(&prior, &current, &HashSet::new())?;
        if affected.contains(&n.id) && current.groups >= prior.groups {
            return Err(EngineError::Signal(
                "Batch must improve each routed net".into(),
            ));
        }
    }
    let baseline = crate::checks::drc(&original);
    check_findings(&baseline, &crate::checks::drc(s), &after, &affected)
        .map_err(EngineError::Signal)?;
    let batch = Id::new_v4();
    for id in &ids {
        s.pcb.board.routing.generated.insert(*id, batch);
    }
    Ok(ids)
}
