//! A batch is a revision-bound set of additions. Retry passes can discard
//! their own speculative work, never a pre-route from the project.
mod electrical;
mod layout;
pub use layout::{Comparison, Intent, Move};
mod global;
mod maze;
use super::{Graph, Proposal, Scope, Terminal, graph, job, trial};
use crate::EngineError;
use eda_model::{Id, Layer, ProjectState, Track, Via};
pub use global::Metrics;
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::HashSet, time::Instant};

/// Explicit retries after the initial main pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retry {
    #[serde(default)]
    pub fallback_um: Option<u32>,
    pub grid_um: u32,
    pub max_nodes: usize,
    pub reverse: bool,
    pub displace: bool,
    pub via_miser: bool,
}
/// Optional job-local capacity limits supplied by the board designer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Power {
    pub net: Id,
    pub load_ma: u32,
    pub width_um: u32,
    pub rated_ma: u32,
    pub via_ma: u32,
    pub min_drill_um: u32,
}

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
    pub placement: Option<Intent>,
    pub propagate: bool,
    pub strategy: Strategy,
    pub description: String,
    pub strict_orthogonal: bool,
    pub via_miser: bool,
    pub layers: Vec<Layer>,
    pub grid_um: u32,
    pub max_nodes: usize,
    pub max_vias: u8,
    pub passes: u8,
    pub cleanup: bool,
    pub reverse_order: bool,
    pub retries: Vec<Retry>,
    pub analysis_only: bool,
    pub power: Vec<Power>,
}
impl Request {
    pub fn validate_strategy(&self) -> Result<(), String> {
        let req = self;
        if self.description.chars().count() > 256
            || (self.propagate || self.placement.is_some())
                && self.strategy != Strategy::GloballyOptimizedMain
        {
            return Err("Check description and global routing settings".into());
        }
        if req.retries.len() > 7
            || req.retries.iter().any(|v| {
                v.fallback_um.is_some_and(|w| !(1..=100000).contains(&w))
                    || !(50..=2000).contains(&v.grid_um)
                    || !(1..=250000).contains(&v.max_nodes)
            })
            || (!req.retries.is_empty() || req.analysis_only)
                && req.strategy != Strategy::GloballyOptimizedMain
        {
            return Err("Use up to seven valid retry passes with Globally Optimized Main".into());
        }
        if !(50..=2000).contains(&req.grid_um)
            || !(1..=8).contains(&req.passes)
            || !(1..=250000).contains(&req.max_nodes)
            || req.max_vias > 8
        {
            return Err("Check batch scope, signal layers and search limits".into());
        }

        Ok(())
    }
    fn orthogonal(&self) -> bool {
        self.strict_orthogonal || self.strategy == Strategy::Orthogonal
    }
    fn avoid_vias(&self) -> bool {
        self.via_miser || self.strategy == Strategy::ViaMiser
    }
}
impl Default for Request {
    fn default() -> Self {
        Self {
            scope: Scope::default(),
            placement: None,
            propagate: false,
            strategy: Strategy::Default,
            description: String::new(),
            strict_orthogonal: false,
            via_miser: false,
            layers: vec![],
            grid_um: 500,
            max_nodes: 25000,
            max_vias: 2,
            passes: 2,
            cleanup: true,
            reverse_order: false,
            retries: vec![],
            analysis_only: false,
            power: vec![],
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub net: Id,
    pub name: String,
    pub start: Terminal,
    pub end: Terminal,
    pub reason: Option<String>,
    #[serde(default)]
    pub nearby: Vec<String>,
    #[serde(skip)]
    layers: Vec<Layer>,
    #[serde(skip)]
    priority: u8,
}
#[derive(Debug, Default, Serialize)]
pub struct Review {
    #[serde(skip)]
    accepted: Option<Reviewed>,
    pub placement: Option<Comparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimization: Option<Metrics>,
    pub pairs: usize,
    pub timed: usize,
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
    pub requested: usize,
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
        let mut map = maze::Map::new(s, item.net, &item.layers, req);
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
    // A previous finding can account for only one current occurrence.
    let mut unmatched: Vec<_> = baseline.iter().collect();
    for f in new {
        if let Some(i) = unmatched.iter().position(|&prior| prior == f) {
            unmatched.swap_remove(i);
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
    let index = super::Index::new(graph::shapes(state));
    let shapes = &index.copper;
    let mut graphs = std::collections::HashMap::new();
    for (i, item) in tasks.iter().enumerate() {
        let g = graphs.entry(item.net).or_insert_with(|| {
            Graph::from_shapes(
                state,
                state.pcb.nets.iter().find(|n| n.id == item.net).unwrap(),
                shapes,
            )
        });
        if !connected(g, item) {
            let mut missed = item.clone();
            missed.reason = reasons[i].clone().or_else(|| Some("Not attempted".into()));
            let mut near = std::collections::BTreeSet::new();
            for t in [item.start, item.end] {
                use crate::geometry::{Copper, Shape, separation};
                use eda_model::stack::native_um;
                let layers = item.layers.iter().fold(0, |m, l| m | l.bit()) & t.layers;
                let center = Shape::Circle(t.position.into(), 0.);
                let nominal = crate::checks::physical::candidate_settings(state, item.net, layers);
                let width = super::route_width(&nominal);
                let probe = Copper {
                    object_id: Id::nil(),
                    layers,
                    net_id: Some(item.net),
                    shape: Shape::Circle(t.position.into(), width as f64 / 2.),
                    drill: None,
                    clearance: nominal.copper_clearance,
                };
                for k in index.query(&probe, native_um(1000)) {
                    let c = &shapes[k];
                    if c.net_id == Some(item.net)
                        || separation(c.shape, center) > native_um(1000) as f64
                    {
                        continue;
                    }
                    let label = if let Some(pad) =
                        state.pcb.pads.iter().find(|p| p.id == c.object_id)
                        && let Some(part) = state
                            .pcb
                            .components
                            .iter()
                            .find(|p| p.id == pad.component_id)
                    {
                        format!("{}.{}", part.designator, pad.number)
                    } else if let Some(n) = state.pcb.nets.iter().find(|n| Some(n.id) == c.net_id) {
                        n.name.clone()
                    } else {
                        "Fixed copper".into()
                    };
                    let actual = separation(c.shape, probe.shape);
                    let gap = crate::checks::physical::between(
                        &state.pcb,
                        &probe,
                        c,
                        c.clearance.max(probe.clearance),
                    );
                    if layers.count_ones() == 1 && actual < gap as f64 {
                        near.insert(format!(
                            "! {label} · nominal {:.0} µm track leaves {:.1} µm, needs {:.1} µm",
                            width as f64 * 0.00254,
                            actual * 0.00254,
                            gap as f64 * 0.00254
                        ));
                    } else {
                        near.insert(label);
                    }
                }
            }
            missed.nearby = near.into_iter().take(8).collect();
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
fn better(a: &Review, b: &Review, req: &Request) -> bool {
    let key = |r: &Review| {
        (
            r.remaining.len(),
            if req.avoid_vias() { r.vias.len() } else { 0 },
            (r.length_mm * 1000.) as u64 + r.vias.len() as u64 * 5000 + r.bends as u64 * 250,
        )
    };
    key(a) < key(b)
}

/// Snapshot of the exact copper displayed to the operator. The checksum
/// catches inconsistent edits in trusted local transport, including trimming
/// both proposals and rendered geometry. It does not authenticate the sender.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reviewed {
    board: Id,
    revision: u64,
    moves: Vec<Move>,
    proposals: Vec<Proposal>,
    tracks: Vec<Track>,
    vias: Vec<Via>,
    checksum: [u8; 32],
}
impl Reviewed {
    fn digest(&self) -> Result<[u8; 32], serde_json::Error> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        serde_json::to_writer(
            &mut hash,
            &(
                self.board,
                self.revision,
                &self.moves,
                &self.proposals,
                &self.tracks,
                &self.vias,
            ),
        )?;
        Ok(hash.finalize().into())
    }
}
impl Review {
    fn moves(&self) -> &[Move] {
        self.placement.as_ref().map_or(&[], |c| c.moves.as_slice())
    }
    pub fn command(&self) -> crate::Command {
        let review = self
            .accepted
            .as_ref()
            .filter(|r| {
                r.moves == self.moves()
                    && r.proposals == self.proposals
                    && r.tracks == self.tracks
                    && r.vias == self.vias
            })
            .cloned()
            .map(Box::new);
        if !self.moves().is_empty() {
            crate::Command::ApplyLayoutBatch { review }
        } else {
            crate::Command::ApplyRouteBatch { review }
        }
    }
}

pub(crate) fn commit(
    s: &mut ProjectState,
    reviewed: Option<Box<Reviewed>>,
    layout: bool,
) -> Result<Vec<Id>, EngineError> {
    let mismatch = || EngineError::Signal("Missing, stale or altered routing review".into());
    let r = reviewed.ok_or_else(mismatch)?;
    if r.digest().map_err(|_| mismatch())? != r.checksum
        || r.board != s.pcb.id
        || r.revision != s.pcb.revision
        || layout == r.moves.is_empty()
    {
        return Err(mismatch());
    }
    let tracks = s.pcb.tracks.len();
    let vias = s.pcb.vias.len();
    let ids = if layout {
        layout::apply(s, r.moves, r.proposals)?
    } else {
        apply(s, r.proposals)?
    };
    // The engine allocates new object IDs on replay. All other fields,
    // including actual drill, span and owner net, must match the preview.
    if s.pcb.tracks.len() != tracks + r.tracks.len()
        || s.pcb.vias.len() != vias + r.vias.len()
        || s.pcb.tracks[tracks..]
            .iter()
            .zip(r.tracks)
            .any(|(actual, mut expected)| {
                expected.id = actual.id;
                *actual != expected
            })
        || s.pcb.vias[vias..]
            .iter()
            .zip(r.vias)
            .any(|(actual, mut expected)| {
                expected.id = actual.id;
                *actual != expected
            })
    {
        return Err(mismatch());
    }
    Ok(ids)
}

/// Replay a diagnostic log on a detached copy for the batch probe example.
pub fn diagnostic_snapshot(
    s: &ProjectState,
    moves: Vec<Move>,
    proposals: Vec<Proposal>,
) -> Result<ProjectState, EngineError> {
    let mut next = s.clone();
    if !moves.is_empty() {
        layout::apply(&mut next, moves, proposals)?;
    } else if !proposals.is_empty() {
        apply(&mut next, proposals)?;
    }
    Ok(next)
}
pub fn review(
    s: &ProjectState,
    req: &Request,
    mut live: impl FnMut() -> bool,
    mut publish: impl FnMut(Update),
) -> Result<Review, String> {
    req.validate_strategy()?;
    let mut result = if let Some(intent) = &req.placement {
        layout::compare(s, req, intent, &mut live, &mut publish)
    } else {
        run(s, req, &mut live, &mut publish)
    }?;
    if !result.moves().is_empty() || (!req.analysis_only && !result.proposals.is_empty()) {
        for power in &req.power {
            use eda_model::stack::native_um;
            if result
                .tracks
                .iter()
                .any(|t| t.net_id == power.net && t.width < native_um(power.width_um))
                || result.vias.iter().any(|v| {
                    v.net_id == power.net
                        && (v.drill < native_um(power.min_drill_um) || power.via_ma < power.load_ma)
                })
            {
                return Err("Installed route conflicts with power rating".into());
            }
        }
        let mut accepted = Reviewed {
            board: s.pcb.id,
            revision: s.pcb.revision,
            moves: result.moves().to_vec(),
            proposals: result.proposals.clone(),
            tracks: result.tracks.clone(),
            vias: result.vias.clone(),
            checksum: [0; 32],
        };
        accepted.checksum = accepted.digest().map_err(|e| e.to_string())?;
        result.accepted = Some(accepted);
    }
    Ok(result)
}
fn run(
    s: &ProjectState,
    req: &Request,
    mut live: impl FnMut() -> bool,
    mut publish: impl FnMut(Update),
) -> Result<Review, String> {
    let now = Instant::now();
    let b = &s.pcb.board;
    if req.scope.guided || req.layers.iter().any(|&l| !b.signal(l)) {
        return Err("Check batch scope and signal layers".into());
    }
    let mut power_ids = HashSet::new();
    for v in &req.power {
        if !power_ids.insert(v.net)
            || !s.pcb.nets.iter().any(|n| n.id == v.net)
            || v.load_ma == 0
            || v.load_ma > v.rated_ma
            || !(1..=100000).contains(&v.width_um)
            || v.min_drill_um > 100000
            || b.signals.pairs.iter().any(|p| p.nets().contains(&v.net))
        {
            return Err("Check power net, unique ratings, current and qualified width".into());
        }
    }
    let mut report = job::scan(s, &req.scope, |_| live())?;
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
                nearby: vec![],
                reason: match row.status.as_str() {
                    "Protected" | "Needs pair routing" => Some(row.status.clone()),
                    _ if layers.is_empty() => Some("No permitted layer".into()),
                    _ => None,
                },
            });
        }
    }
    if tasks.is_empty() && req.scope != Scope::default() {
        return Err("No open connections in the selected scope".into());
    }
    let original = s;
    let mut stage = s.clone();
    let baseline = report.findings.len();
    let prefix = if req.analysis_only {
        Default::default()
    } else {
        electrical::prepare(&mut stage, &mut tasks, req, &mut live, &mut publish)
    };
    let s = &stage;
    if !prefix.paths.is_empty() {
        report.findings = crate::checks::drc(s)
    }
    let mut best = None;
    let mut order: Vec<_> = (0..tasks.len())
        .filter(|i| !prefix.joined.contains(i))
        .collect();
    let staged = tasks.len() - order.len();
    if staged > 0 {
        publish(Update {
            pass: 1,
            total: tasks.len(),
            requested: tasks.len(),
            done: staged,
            completed: staged,
            net: "Electrical groups validated".into(),
        });
    }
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
    if req.reverse_order {
        order.reverse();
        order.sort_by_key(|&i| Reverse(tasks[i].priority));
    }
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
        result.baseline_findings = baseline;
        prefix.finish(original, s, &mut result);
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
        let mut done = staged;
        for (k, &i) in order.iter().enumerate() {
            let item = &tasks[i];
            publish(Update {
                requested: tasks.len(),
                pass: passes,
                done: staged + k,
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
        if best.as_ref().is_none_or(|r| better(&result, r, req)) {
            best = Some(result)
        }
        if stopped || blocked.is_empty() || tasks.len() < 2 {
            break;
        }
    }
    let mut r = best.unwrap();
    r.elapsed_ms = now.elapsed().as_millis();
    r.passes = passes;
    r.stopped = stopped || !live();
    r.import_notes = report.import_notes;
    r.baseline_findings = baseline;
    prefix.finish(original, s, &mut r);
    Ok(r)
}

/// Independently attempt one original connection without committing it.
pub fn probe(s: &ProjectState, item: &Item, req: &Request) -> Result<(), String> {
    if !(50..=2000).contains(&req.grid_um)
        || !(1..=250000).contains(&req.max_nodes)
        || req.max_vias > 8
    {
        return Err("Invalid probe settings".into());
    }
    let net = s
        .pcb
        .nets
        .iter()
        .find(|n| n.id == item.net)
        .ok_or("Unknown net")?;
    let graph = Graph::build(s, net);
    if connected(&graph, item) {
        return Err("Already connected".into());
    }
    let plan = s.pcb.board.routing.planning.nets.get(&item.net);
    let mut task = item.clone();
    task.layers = s
        .pcb
        .board
        .layers()
        .into_iter()
        .filter(|&l| {
            s.pcb.board.signal(l)
                && (req.layers.is_empty() || req.layers.contains(&l))
                && plan.is_none_or(|p| p.allowed.is_empty() || p.allowed.contains(&l))
        })
        .collect();
    let mut state = s.clone();
    route(
        &mut state,
        &task,
        0,
        req,
        &mut || true,
        &mut crate::checks::drc(s),
        Default::default(),
    )
    .map(|_| ())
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
    let affected: HashSet<_> = proposals.iter().map(|p| p.net_id).collect();
    let ids = electrical::replay(s, proposals)?;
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
