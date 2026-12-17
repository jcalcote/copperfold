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
    pub class: Option<String>,
    pub components: Vec<Id>,
    pub between: bool,
    pub room: Option<String>,
    pub area: Vec<Point>,
    pub connection: Option<[Id; 2]>,
    pub guided: bool,
}
#[derive(Debug, Serialize)]
pub struct Row {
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
    pub import_notes: Vec<String>,
    pub rows: Vec<Row>,
    pub findings: Vec<Finding>,
}
pub(super) fn scan(
    s: &ProjectState,
    scope: &Scope,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Report, String> {
    let p = &s.pcb;
    let b = &p.board;
    b.routing.validate(p)?;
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
    let class = scope
        .class
        .as_ref()
        .map(|name| {
            b.routing
                .classes
                .iter()
                .find(|c| &c.name == name)
                .ok_or("Unknown class")
        })
        .transpose()?;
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
    let all = graph::shapes(s);
    let mut rows = vec![];
    for (k, n) in p.nets.iter().enumerate() {
        if !progress(k) {
            return Err("Cancelled".into());
        }
        if !scope.nets.is_empty() && !scope.nets.contains(&n.id)
            || class.is_some_and(|c| !c.nets.contains(&n.id))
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
            .filter(|&l| b.signal(l) && (intent.allowed.is_empty() || intent.allowed.contains(&l)))
            .collect();
        let component = |id| {
            p.pads
                .iter()
                .any(|a| a.id == id && scope.components.contains(&a.component_id))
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
                    !component(a.id) || !component(d.id)
                } else {
                    !component(a.id) && !component(d.id)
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
            let access = |group| {
                graph
                    .terminals
                    .iter()
                    .filter(|t| t.group == group)
                    .fold(0, |v, t| v | t.layers)
            };
            let (x, y) = (access(a.group), access(d.group));
            let available = layers.iter().fold(0, |m, l| m | l.bit());
            blocked |=
                x & available == 0 || y & available == 0 || scope.guided && x & y & available == 0;
            selected.push(j)
        }
        if selected.is_empty()
            && (!scope.components.is_empty() || !region.is_empty() || scope.connection.is_some())
        {
            continue;
        }
        let status = if graph.groups == 0 {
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
    Ok(Report {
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
            let mut out = shared.lock().unwrap();
            if discard.load(Ordering::Relaxed) {
                out.error = Some("Cancelled".into())
            } else {
                match result {
                    Ok(b) => {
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
            status,
            cancel,
            stop,
        }
    }
    pub fn pause(&self, paused: bool) {
        let mut p = self.status.lock().unwrap();
        if p.routing.is_some() && !p.finished {
            p.paused = paused;
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn guided(s: ProjectState, revision: ProjectRevision, r: super::guided::Request) -> Self {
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
            status,
            cancel,
            stop: Default::default(),
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel()
    }
}
