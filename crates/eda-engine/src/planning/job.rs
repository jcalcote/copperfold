use super::{Graph, Proposal, Trial, evaluate, graph};
use crate::{checks, geometry};
use eda_model::{Finding, Id, Layer, Point, ProjectRevision, ProjectState};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scope {
    pub nets: Vec<Id>,
    pub layer: Option<Layer>,
    pub class: Option<String>,
    pub classes: Vec<String>,
    pub components: Vec<Id>,
    pub between: bool,
    pub room: Option<String>,
    pub area: Vec<Point>,
    pub connection: Option<[Id; 2]>,
    pub guided: bool,
}
#[derive(Debug, Serialize)]
pub struct Coverage {
    pub layer: Layer,
    pub direction: Option<u16>,
    pub width: i64,
    pub clearance: i64,
    pub width_rule: Option<usize>,
    pub clearance_rule: Option<usize>,
    pub conflict: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Row {
    pub coverage: Vec<Coverage>,
    pub drill_pairs: Vec<[Layer; 2]>,
    pub hint: String,
    pub net: Id,
    pub name: String,
    pub priority: u8,
    pub layers: Vec<Layer>,
    pub graph: Graph,
    pub status: String,
    pub selected: Vec<usize>,
    pub protected: Vec<Id>,
    pub replaceable: Vec<Id>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub counts: std::collections::BTreeMap<String, usize>,
    pub import_notes: Vec<String>,
    pub rows: Vec<Row>,
    pub findings: Vec<Finding>,
}

struct Selection<'a> {
    region: Vec<geometry::P>,
    classes: Vec<&'a eda_model::routing::NetClass>,
}
impl Scope {
    /// Reject missing references before replacing a client's current routing job.
    pub fn validate_references(&self, s: &ProjectState) -> Result<(), String> {
        self.resolve(s)?;
        if let Some([a, b]) = self.connection {
            let shapes = graph::shapes(s);
            let found = s
                .pcb
                .nets
                .iter()
                .filter(|n| self.nets.is_empty() || self.nets.contains(&n.id))
                .filter(|n| {
                    shapes
                        .iter()
                        .any(|shape| shape.object_id == a && shape.net_id == Some(n.id))
                })
                .any(|n| {
                    Graph::from_shapes(s, n, &shapes)
                        .connections
                        .iter()
                        .any(|c| [[a, b], [b, a]].contains(&[c.start.id, c.end.id]))
                });
            if !found {
                return Err("Unknown or obsolete connection".into());
            }
        }
        Ok(())
    }
    fn resolve<'a>(&self, s: &'a ProjectState) -> Result<Selection<'a>, String> {
        let scope = self;
        let p = &s.pcb;
        let b = &p.board;
        let mut area = scope.area.as_slice();
        if let Some(name) = &scope.room {
            if !area.is_empty() {
                return Err("Choose room or area".into());
            }
            area = &b
                .placement
                .rooms
                .iter()
                .find(|r| r.name == *name)
                .ok_or("Unknown room")?
                .outline;
        }
        if !area.is_empty() && !crate::board_shape::valid_outline(area) {
            return Err("Invalid area".into());
        }
        let region: Vec<_> = area.iter().copied().map(geometry::P::from).collect();
        if scope.between && scope.components.len() < 2 {
            return Err("Select at least two components".into());
        }
        let classes = scope
            .class
            .iter()
            .chain(&scope.classes)
            .map(|name| {
                b.routing
                    .classes
                    .iter()
                    .find(|c| &c.name == name)
                    .ok_or("Unknown class")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if classes.iter().any(|c| c.nets.is_empty()) {
            return Err("Choose a nonempty net class".into());
        }
        if scope
            .nets
            .iter()
            .any(|id| !p.nets.iter().any(|n| n.id == *id))
            || scope
                .components
                .iter()
                .any(|id| !p.components.iter().any(|n| n.id == *id))
        {
            return Err("Unknown net or component".into());
        }
        if scope.layer.is_some_and(|l| !b.signal(l)) {
            return Err("Select a signal layer".into());
        }

        Ok(Selection { region, classes })
    }
}
pub(super) fn scan(
    s: &ProjectState,
    scope: &Scope,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Report, String> {
    let p = &s.pcb;
    let b = &p.board;
    b.routing.validate(p)?;
    let Selection { region, classes } = scope.resolve(s)?;
    let base = checks::constraints(s);
    let spans: std::collections::BTreeSet<_> = std::iter::once(3)
        .chain(b.stack.iter().flat_map(|row| {
            row.via_types
                .iter()
                .filter_map(|v| b.span(row.layer, v.end))
        }))
        .filter(|&m| {
            checks::physical::construction_allowed(p, m, b.via_type(m).is_some_and(|v| v.micro))
        })
        .collect();
    let all = graph::shapes(s);
    let mut rows = vec![];
    for (k, n) in p.nets.iter().enumerate() {
        if !progress(k) {
            return Err("Cancelled".into());
        }
        if !scope.nets.is_empty() && !scope.nets.contains(&n.id)
            || !classes.is_empty() && !classes.iter().any(|c| c.nets.contains(&n.id))
        {
            continue;
        }
        let graph = Graph::from_shapes(s, n, &all);
        let intent = b
            .routing
            .planning
            .nets
            .get(&n.id)
            .cloned()
            .unwrap_or_default();
        let layers: Vec<_> = b
            .layers()
            .into_iter()
            .filter(|&l| {
                scope.layer.is_none_or(|v| v == l)
                    && b.signal(l)
                    && (intent.allowed.is_empty() || intent.allowed.contains(&l))
            })
            .collect();
        let coverage = layers
            .iter()
            .map(|&layer| {
                let r = checks::physical::resolve(s, n.id, layer.bit(), &base);
                Coverage {
                    layer,
                    direction: b
                        .routing
                        .planning
                        .directions
                        .iter()
                        .find(|v| v.0 == layer)
                        .map(|v| v.1),
                    width: super::route_width(&r.settings),
                    clearance: r.settings.copper_clearance,
                    width_rule: r.width,
                    clearance_rule: r.clearance,
                    conflict: r.conflict.map(|v| v.1),
                }
            })
            .collect();
        let drill_pairs = spans
            .iter()
            .filter_map(|&m| {
                let rules = checks::physical::via_settings(s, n.id, m);
                let (d, h) =
                    checks::via::size(&rules, super::route_width(&rules), Default::default())
                        .ok()?;
                checks::via::validate_span(s, m, &rules, d, h).ok()?;
                b.terminals(m)
            })
            .collect();
        let component = |end: super::Terminal| {
            // A visible airwire can start at a fanout or route stub. Follow
            // that copper to its component, but stop at a literal pad.
            graph.terminals.iter().any(|t| {
                t.pad
                    && t.group == end.group
                    && (!end.pad || t.id == end.id)
                    && p.pads
                        .iter()
                        .any(|a| a.id == t.id && scope.components.contains(&a.component_id))
            })
        };
        let mut selected = vec![];
        let mut blocked = false;
        for (j, c) in graph.connections.iter().enumerate() {
            let (a, d) = (c.start, c.end);
            if scope
                .connection
                .is_some_and(|v| v != [a.id, d.id] && v != [d.id, a.id])
            {
                continue;
            }
            if !scope.components.is_empty()
                && if scope.between {
                    !component(a) || !component(d)
                } else {
                    !component(a) && !component(d)
                }
            {
                continue;
            }
            if !region.is_empty()
                && ![a, d]
                    .iter()
                    .all(|t| geometry::inside_polygon(t.position.into(), &region))
            {
                continue;
            }
            if scope
                .layer
                .is_some_and(|l| a.layers & d.layers & l.bit() == 0)
            {
                continue;
            }
            let access = |group| {
                graph
                    .terminals
                    .iter()
                    .filter(|t| t.group == group)
                    .fold(0, |v, t| v | t.layers)
            };
            let (x, y) = if scope.connection.is_some() {
                (a.layers, d.layers)
            } else {
                (access(a.group), access(d.group))
            };
            let available = layers.iter().fold(0, |m, l| m | l.bit());
            blocked |=
                x & available == 0 || y & available == 0 || scope.guided && x & y & available == 0;
            selected.push(j)
        }
        if selected.is_empty()
            && (scope.layer.is_some()
                || !scope.components.is_empty()
                || !region.is_empty()
                || scope.connection.is_some())
        {
            continue;
        }
        let status = if graph.groups == 0
            || n.member_pad_ids
                .iter()
                .any(|id| !graph.terminals.iter().any(|t| t.id == *id))
        {
            "Missing terminals"
        } else if graph.connections.is_empty() {
            "Connected"
        } else if intent.protect {
            "Protected"
        } else if b
            .signals
            .pairs
            .iter()
            .any(|pair| pair.nets().contains(&n.id))
        {
            "Needs pair routing"
        } else if blocked {
            "No legal endpoint layer"
        } else {
            "Eligible"
        };
        let mut protected = vec![];
        let mut replaceable = vec![];
        for (id, locked) in p
            .tracks
            .iter()
            .filter(|t| t.net_id == n.id)
            .map(|t| (t.id, t.locked))
            .chain(
                p.vias
                    .iter()
                    .filter(|v| v.net_id == n.id)
                    .map(|v| (v.id, v.locked || v.testpoints.contains(&true))),
            )
        {
            if !locked && !intent.protect && b.routing.generated.contains_key(&id) {
                replaceable.push(id)
            } else {
                protected.push(id)
            }
        }
        protected.extend(
            p.board
                .primitives
                .iter()
                .filter(|v| v.net_id == Some(n.id))
                .map(|v| v.id),
        );
        rows.push(Row {
            coverage,
            drill_pairs,
            hint: match status {
                "Missing terminals" => "Check pad assignment and update the PCB",
                "Protected" => "Review Protect from automation in Routing Topology",
                "Needs pair routing" => "Select either member in ActiveRoute",
                "No legal endpoint layer" => "Review permitted layers or add an escape",
                "Eligible" => "Check endpoint layers and board findings before a trial",
                _ => "No open connections",
            }
            .into(),
            net: n.id,
            name: n.name.clone(),
            priority: intent.priority,
            layers,
            graph,
            status: status.into(),
            selected,
            protected,
            replaceable,
        })
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.priority));
    if !progress(p.nets.len()) {
        return Err("Cancelled".into());
    }
    let mut counts = std::collections::BTreeMap::new();
    for r in &rows {
        *counts.entry(r.status.clone()).or_default() += 1;
    }
    Ok(Report {
        counts,
        import_notes: b.routing.import_notes.clone(),
        rows,
        findings: checks::drc(s),
    })
}
pub fn preflight(s: &ProjectState, scope: &Scope) -> Result<Report, String> {
    scan(s, scope, |_| true)
}
#[derive(Debug, Serialize)]
pub struct Progress {
    pub batch: Option<super::batch::Review>,
    pub routing: Option<super::batch::Update>,
    pub paused: bool,
    pub guided: Option<super::guided::Review>,
    pub revision: ProjectRevision,
    pub done: usize,
    pub total: usize,
    pub finished: bool,
    pub error: Option<String>,
    pub report: Option<Report>,
    pub trial: Option<Trial>,
    pub screens: Vec<Result<Trial, String>>,
}
pub struct Job {
    reviewed: Option<Box<crate::Command>>,
    pub status: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}
impl Job {
    pub fn batch(s: ProjectState, revision: ProjectRevision, r: super::batch::Request) -> Self {
        let status = Arc::new(Mutex::new(Progress {
            batch: None,
            routing: Some(Default::default()),
            paused: false,
            revision,
            done: 0,
            total: 0,
            finished: false,
            error: None,
            report: None,
            guided: None,
            screens: vec![],
            trial: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let reviewed = None;
        let discard = cancel.clone();
        let halt = stop.clone();
        let shared = status.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                super::batch::review(
                    &s,
                    &r,
                    || {
                        loop {
                            if discard.load(Ordering::Relaxed) || halt.load(Ordering::Relaxed) {
                                return false;
                            }
                            if !shared.lock().unwrap().paused {
                                return true;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(40));
                        }
                    },
                    |update| {
                        let mut out = shared.lock().unwrap();
                        out.done = update.done;
                        out.total = update.total;
                        out.routing = Some(update);
                    },
                )
            }))
            .unwrap_or_else(|_| Err("Batch routing worker failed".into()));
            // A pause may arrive while the last path or repour is being checked.
            let mut out = shared.lock().unwrap();
            while out.paused && !discard.load(Ordering::Relaxed) && !halt.load(Ordering::Relaxed) {
                drop(out);
                std::thread::sleep(std::time::Duration::from_millis(40));
                out = shared.lock().unwrap();
            }
            if discard.load(Ordering::Relaxed) {
                out.error = Some("Cancelled".into())
            } else {
                match result {
                    Ok(mut b) => {
                        b.stopped |= halt.load(Ordering::Relaxed);
                        if let Some(update) = &mut out.routing {
                            update.requested = b.requested;
                            update.completed = b.completed;
                            update.net.clear();
                            if !b.stopped {
                                update.done = update.total;
                            }
                        }
                        if !b.stopped {
                            out.done = b.requested;
                        }
                        out.total = b.requested;
                        out.batch = Some(b)
                    }
                    Err(e) => out.error = Some(e),
                }
            }
            out.paused = false;
            out.finished = true;
        });
        Self {
            reviewed,
            status,
            cancel,
            stop,
        }
    }
    pub fn pause(&self, paused: bool) {
        let mut p = self.status.lock().unwrap();
        if p.routing.is_some()
            && !p.finished
            && !self.cancel.load(Ordering::Relaxed)
            && !self.stop.load(Ordering::Relaxed)
        {
            p.paused = paused;
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn guided(s: ProjectState, revision: ProjectRevision, r: super::guided::Request) -> Self {
        let reviewed = Some(Box::new(crate::Command::ApplyGuidedRoutes {
            spec: r.clone(),
        }));
        let status = Arc::new(Mutex::new(Progress {
            batch: None,
            routing: None,
            paused: false,
            revision,
            total: r.connections.len(),
            done: 0,
            finished: false,
            error: None,
            report: None,
            trial: None,
            screens: vec![],
            guided: None,
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let shared = status.clone();
        let stop = cancel.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                super::guided::review(&s, &r, |n| {
                    shared.lock().unwrap().done = n;
                    !stop.load(Ordering::Relaxed)
                })
            }))
            .unwrap_or_else(|_| Err("Routing worker failed".into()));
            let mut progress = shared.lock().unwrap();
            if stop.load(Ordering::Relaxed) {
                progress.error = Some("Cancelled".into())
            } else {
                match result {
                    Ok(r) => progress.guided = Some(r),
                    Err(e) => progress.error = Some(e),
                }
            }
            progress.finished = true;
        });
        Self {
            reviewed,
            status,
            cancel,
            stop: Default::default(),
        }
    }
    pub fn start(
        s: ProjectState,
        revision: ProjectRevision,
        scope: Scope,
        proposal: Option<Proposal>,
    ) -> Self {
        Self::compare(s, revision, scope, proposal, vec![])
    }
    pub fn compare(
        s: ProjectState,
        revision: ProjectRevision,
        scope: Scope,
        proposal: Option<Proposal>,
        alternatives: Vec<Proposal>,
    ) -> Self {
        let reviewed = proposal
            .clone()
            .map(|spec| Box::new(crate::Command::ApplyRouteTrial { spec }));
        let status = Arc::new(Mutex::new(Progress {
            batch: None,
            routing: None,
            paused: false,
            guided: None,
            screens: vec![],
            revision,
            done: 0,
            total: s.pcb.nets.len() + 1 + usize::from(proposal.is_some()) + alternatives.len(),
            finished: false,
            error: None,
            report: None,
            trial: None,
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let shared = status.clone();
        let stop = cancel.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let report = scan(&s, &scope, |n| {
                    shared.lock().unwrap().done = n;
                    !stop.load(Ordering::Relaxed)
                })?;
                shared.lock().unwrap().done += 1;
                if stop.load(Ordering::Relaxed) {
                    return Err("Cancelled".to_string());
                }
                let mut workspace = super::Workspace::new(&s);
                for candidate in alternatives {
                    if stop.load(Ordering::Relaxed) {
                        return Err("Cancelled".to_string());
                    }
                    let result = workspace.screen(candidate).map_err(|e| e.to_string());
                    let mut out = shared.lock().unwrap();
                    if stop.load(Ordering::Relaxed) {
                        return Err("Cancelled".to_string());
                    }
                    out.screens.push(result);
                    out.done += 1;
                }
                if stop.load(Ordering::Relaxed) {
                    return Err("Cancelled".to_string());
                }
                let trial = proposal
                    .map(|p| evaluate(&s, p))
                    .transpose()
                    .map_err(|e| e.to_string());
                Ok((report, trial))
            }))
            .unwrap_or_else(|_| Err("Routing worker failed".into()));
            let mut out = shared.lock().unwrap();
            if stop.load(Ordering::Relaxed) {
                out.screens.clear();
                out.error = Some("Cancelled".into())
            } else {
                match result {
                    Ok((report, trial)) => {
                        out.report = Some(report);
                        match trial {
                            Ok(t) => out.trial = t,
                            Err(e) => out.error = Some(e),
                        }
                        out.done = out.total
                    }
                    Err(e) => out.error = Some(e),
                }
            }
            out.finished = true;
        });
        Self {
            reviewed,
            status,
            cancel,
            stop: Default::default(),
        }
    }
    pub fn check_review(
        &self,
        rev: ProjectRevision,
        command: &crate::Command,
    ) -> Result<(), String> {
        use crate::Command::*;
        let Some(prior) = self.reviewed.as_deref() else {
            return Err("Review superseded. Review the route again".into());
        };
        let state = self.status.lock().unwrap();
        let same = match (prior, command) {
            (ApplyRouteTrial { spec: a }, ApplyRouteTrial { spec: b }) => {
                a == b && state.trial.is_some()
            }
            (ApplyGuidedRoutes { spec: a }, ApplyGuidedRoutes { spec: b }) => {
                a == b && state.guided.is_some()
            }
            _ => false,
        };
        if !same || state.revision != rev || self.cancel.load(Ordering::Relaxed) {
            return Err("Review the current route inputs before applying".into());
        }
        Ok(())
    }
    /// UI actions already holding the progress lock can signal a running worker.
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.request_cancel();
        let mut state = self.status.lock().unwrap();
        state.paused = false;
        state.error = Some("Cancelled".into());
        state.guided = None;
        state.trial = None;
        state.report = None;
        state.batch = None;
        state.screens.clear();
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.request_cancel()
    }
}
