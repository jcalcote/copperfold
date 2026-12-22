//! Bounded placement search. Only explicit groups may move. Geometry ranks
//! candidates, but connectivity, DRC and actual route trials decide acceptance.
use super::*;
use crate::{
    checks,
    geometry::{self, Shape},
    placement,
};
use eda_model::{Point, stack::native_um as u};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Intent {
    /// Singletons are independent. Other groups translate as rigid units.
    pub groups: Vec<Vec<Id>>,
    pub step_um: u32,
    pub rotate: bool,
    pub refine: bool,
    /// Component centers and maximum separation in micrometres.
    pub proximity: Vec<(Id, Id, u32)>,
}
impl Default for Intent {
    fn default() -> Self {
        Self {
            groups: vec![],
            step_um: 1000,
            rotate: false,
            refine: true,
            proximity: vec![],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub id: Id,
    pub name: String,
    pub from: Point,
    pub to: Point,
    pub before: u16,
    pub after: u16,
}
#[derive(Default, Debug, Serialize)]
pub struct Comparison {
    pub moves: Vec<Move>,
    pub evaluated: usize,
    pub rejected: usize,
    pub fixed: Vec<String>,
    pub trials: Vec<TrialScore>,
    pub selected: usize,
}
#[derive(Debug, Serialize)]
pub struct TrialScore {
    pub passes: usize,
    pub remaining: usize,
    pub estimate: Estimate,
    pub completed: usize,
    pub vias: usize,
    pub length_mm: f64,
    pub scarce: usize,
    pub bottlenecks: usize,
}
#[derive(Default, Debug, Clone, Copy, Serialize)]
pub struct Estimate {
    pub mm: f64,
    pub crossings: usize,
    pub peak: usize,
    pub pressure: usize,
}
impl Estimate {
    fn cost(self) -> f64 {
        self.mm + self.crossings as f64 * 4. + self.pressure as f64 * 2. + self.peak as f64
    }
}
fn fixed(s: &ProjectState) -> HashSet<Id> {
    let shapes = graph::shapes(s);
    let mut ids: HashSet<_> = s.pcb.board.placement.locked.iter().copied().collect();
    let mut pads = HashSet::new();
    for n in &s.pcb.nets {
        let protected = s
            .pcb
            .board
            .routing
            .planning
            .nets
            .get(&n.id)
            .is_some_and(|r| r.protect);
        let g = Graph::from_shapes(s, n, &shapes);
        for t in &g.terminals {
            if t.pad
                && (protected
                    || g.terminals
                        .iter()
                        .any(|p| p.group == t.group && p.id != t.id))
            {
                pads.insert(t.id);
            }
        }
    }
    for p in &s.pcb.pads {
        if pads.contains(&p.id) {
            ids.insert(p.component_id);
        }
    }
    ids
}
fn shape(s: &ProjectState, c: &eda_model::BoardComponent) -> Option<Shape> {
    let [a, b] = placement::bounds(s, c)?;
    Some(Shape::Rect(a.into(), b.into()))
}
fn allowed(s: &ProjectState, ids: &HashSet<Id>) -> bool {
    let poly: Vec<_> = s
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(Into::into)
        .collect();
    if poly.len() < 3 {
        return false;
    }
    for c in s.pcb.components.iter().filter(|c| ids.contains(&c.id)) {
        let Some(body) = shape(s, c) else {
            return false;
        };
        let (inside, gap) = geometry::board_distance(body, &poly);
        if !inside
            || gap <= 0.
            || s.pcb.components.iter().any(|b| {
                b.bottom == c.bottom
                    && b.id != c.id
                    && shape(s, b).is_none_or(|other| geometry::separation(body, other) <= 0.)
            })
            || s.pcb.board.mounting_holes.iter().any(|h| {
                geometry::separation(
                    body,
                    Shape::Circle(h.position.into(), h.diameter as f64 / 2.),
                ) <= 0.
            })
        {
            return false;
        }
    }
    !placement::issues(s)
        .iter()
        .any(|(v, _)| v.iter().any(|id| ids.contains(id)))
}
fn validate(
    old: &ProjectState,
    s: &mut ProjectState,
    ids: &HashSet<Id>,
) -> Result<(), EngineError> {
    let err = || {
        EngineError::Signal(
            "Placement would disturb connectivity, clearance or protected components".into(),
        )
    };
    placement::guard(old, s)?;
    if !allowed(s, ids) || !ids.is_disjoint(&fixed(old)) {
        return Err(err());
    }
    let a = graph::shapes(old);
    let b = graph::shapes(s);
    for n in &s.pcb.nets {
        let mut prior = Graph::from_shapes(old, n, &a);
        let now = Graph::from_shapes(s, n, &b);
        if prior.groups != now.groups {
            return Err(err());
        }
        for t in prior.terminals.iter_mut().filter(|t| t.pad) {
            t.position = now
                .terminals
                .iter()
                .find(|v| v.id == t.id)
                .ok_or_else(err)?
                .position;
        }
        trial::preserve(&prior, &now, &HashSet::new())?;
    }
    let before = checks::drc(old);
    if checks::drc(s)
        .iter()
        .any(|f| f.rule_id != "DRC_UNROUTED" && !before.contains(f))
    {
        return Err(err());
    }
    Ok(())
}
pub(crate) fn apply(
    s: &mut ProjectState,
    moves: Vec<Move>,
    proposals: Vec<Proposal>,
) -> Result<Vec<Id>, EngineError> {
    let old = s.clone();
    let mut ids = HashSet::new();
    if moves.is_empty() {
        return Err(EngineError::InvalidGeometry);
    }
    for m in moves {
        let c = s
            .pcb
            .components
            .iter_mut()
            .find(|c| c.id == m.id)
            .ok_or(EngineError::UnknownId)?;
        if !ids.insert(m.id)
            || c.position != m.from
            || c.rotation != m.before
            || !matches!(m.after, 0 | 90 | 180 | 270)
            || m.to.x.unsigned_abs() >= 1 << 45
            || m.to.y.unsigned_abs() >= 1 << 45
        {
            return Err(EngineError::InvalidGeometry);
        }
        c.position = m.to;
        c.rotation = m.after;
    }
    validate(&old, s, &ids)?;
    let mut result: Vec<_> = ids.into_iter().collect();
    if !proposals.is_empty() {
        result.extend(super::apply(s, proposals)?)
    }
    Ok(result)
}

type Line = (Id, Terminal, Terminal);
fn lines(s: &ProjectState) -> Vec<Line> {
    let all = graph::shapes(s);
    s.pcb
        .nets
        .iter()
        .flat_map(|n| {
            Graph::from_shapes(s, n, &all)
                .connections
                .into_iter()
                .map(|c| (n.id, c.start, c.end))
        })
        .collect()
}
fn estimate(lines: &[Line], pads: &HashMap<Id, Point>) -> Estimate {
    let mut score = Estimate::default();
    let mut segments = Vec::new();
    let mut cells = HashMap::new();
    let point = |t: &Terminal| pads.get(&t.id).copied().unwrap_or(t.position);
    for (net, start, end) in lines {
        let (a, b) = (point(start), point(end));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        score.mm += (dx as f64).hypot(dy as f64) * 0.00000254;
        let n = (dx.abs().max(dy.abs()) / u(2000)).clamp(1, 128);
        let mut last = None;
        for k in 0..=n {
            let cell = (
                (a.x + dx * k / n).div_euclid(u(2000)),
                (a.y + dy * k / n).div_euclid(u(2000)),
            );
            if last == Some(cell) {
                continue;
            }
            last = Some(cell);
            let v = cells.entry(cell).or_insert(0usize);
            score.pressure += v.saturating_sub(2);
            *v += 1;
            score.peak = score.peak.max(*v);
        }
        let (x, y) = (a.into(), b.into());
        for &(other, p, q) in &segments {
            if other != net && geometry::segments_intersect(x, y, p, q) {
                score.crossings += 1
            }
        }
        segments.push((net, x, y));
    }
    score
}
fn nearby(s: &ProjectState, intent: &Intent) -> bool {
    let pos = |id| {
        s.pcb
            .components
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.position)
    };
    intent.proximity.iter().all(|&(a, b, max)| {
        pos(a)
            .zip(pos(b))
            .is_some_and(|(p, q)| ((p.x - q.x) as f64).hypot((p.y - q.y) as f64) <= u(max) as f64)
    })
}
fn moves(old: &ProjectState, new: &ProjectState) -> Vec<Move> {
    old.pcb
        .components
        .iter()
        .zip(&new.pcb.components)
        .filter(|(a, b)| a.position != b.position || a.rotation != b.rotation)
        .map(|(a, b)| Move {
            id: a.id,
            name: a.designator.clone(),
            from: a.position,
            to: b.position,
            before: a.rotation,
            after: b.rotation,
        })
        .collect()
}
fn improve(
    s: &ProjectState,
    intent: &Intent,
    groups: &[Vec<usize>],
    out: &mut Comparison,
    live: &mut impl FnMut() -> bool,
) -> ProjectState {
    let mut work = s.clone();
    let edges = lines(s);
    let mut best = estimate(&edges, &HashMap::new()).cost();
    let step = u(intent.step_um);
    for group in groups {
        let ids = group.iter().map(|&i| s.pcb.components[i].id).collect();
        let mut chosen = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for turn in 0..=if intent.rotate && group.len() == 1 {
                    3
                } else {
                    0
                } {
                    if !live() {
                        return work;
                    }
                    if (dx, dy, turn) == (0, 0, 0) {
                        continue;
                    }
                    out.evaluated += 1;
                    for &i in group {
                        let c = &mut work.pcb.components[i];
                        let origin = &s.pcb.components[i];
                        c.position = Point::new(
                            origin.position.x + step * dx,
                            origin.position.y + step * dy,
                        );
                        c.rotation = (origin.rotation + turn * 90) % 360;
                    }
                    if !nearby(&work, intent) || !allowed(&work, &ids) {
                        out.rejected += 1;
                        continue;
                    }
                    let pads = geometry::lands(&work)
                        .iter()
                        .map(|p| (p.object_id, p.shape.center()))
                        .collect();
                    let cost = estimate(&edges, &pads).cost();
                    if cost + 0.0001 < best {
                        chosen = Some(
                            group
                                .iter()
                                .map(|&i| work.pcb.components[i].clone())
                                .collect::<Vec<_>>(),
                        );
                        best = cost;
                    }
                }
            }
        }
        for (j, &i) in group.iter().enumerate() {
            work.pcb.components[i] = chosen
                .as_ref()
                .map_or(&s.pcb.components[i], |v| &v[j])
                .clone()
        }
    }
    work
}
// Salvage independent groups when a combination disturbs e.g. a pour.
// Never split a rigid group or commit an invalid intermediate state.
fn recover(
    old: &ProjectState,
    board: &mut ProjectState,
    target: &ProjectState,
    groups: &[Vec<usize>],
    intent: &Intent,
    live: &mut impl FnMut() -> bool,
) {
    if groups.is_empty() || !live() {
        return;
    }
    let mut trial = board.clone();
    for &i in groups.iter().flatten() {
        trial.pcb.components[i] = target.pcb.components[i].clone()
    }
    if trial.pcb.components == board.pcb.components {
        return;
    }
    let ids = moves(old, &trial).iter().map(|m| m.id).collect();
    if nearby(&trial, intent) && validate(old, &mut trial, &ids).is_ok() {
        *board = trial;
    } else if groups.len() > 1 {
        let (a, b) = groups.split_at(groups.len() / 2);
        recover(old, board, target, a, intent, live);
        recover(old, board, target, b, intent, live);
    }
}
fn score(s: &ProjectState, r: &Review) -> TrialScore {
    TrialScore {
        passes: r.passes,
        remaining: r.remaining.len(),
        estimate: estimate(&lines(s), &HashMap::new()),
        completed: r.completed,
        vias: r.vias.len(),
        length_mm: r.length_mm,
        scarce: r.optimization.as_ref().map_or(0, |m| m.scarce_escapes),
        bottlenecks: r.optimization.as_ref().map_or(0, |m| m.bottlenecks),
    }
}
pub(super) fn compare(
    s: &ProjectState,
    req: &Request,
    intent: &Intent,
    live: &mut impl FnMut() -> bool,
    publish: &mut impl FnMut(Update),
) -> Result<Review, String> {
    let clock = Instant::now();
    if req.scope != Scope::default()
        || intent.groups.is_empty()
        || !(50..=10000).contains(&intent.step_um)
        || intent
            .proximity
            .iter()
            .any(|&(a, b, r)| a == b || !(1..=1000000).contains(&r))
        || !nearby(s, intent)
        || intent.groups.iter().any(Vec::is_empty)
    {
        return Err(
            "Use All, nonempty movable groups, valid initial proximity and a step of 50–10000 µm"
                .into(),
        );
    }
    let fixed = fixed(s);
    let mut out = Comparison::default();
    let mut groups = vec![];
    let mut seen = HashSet::new();
    for ids in &intent.groups {
        let mut indices = vec![];
        for &id in ids {
            if !seen.insert(id) {
                return Err("Each movable component may appear only once".into());
            }
            let i = s
                .pcb
                .components
                .iter()
                .position(|c| c.id == id)
                .ok_or("Unknown movable component")?;
            indices.push(i);
        }
        if ids.iter().any(|id| fixed.contains(id)) {
            out.fixed.extend(
                indices
                    .iter()
                    .map(|&i| s.pcb.components[i].designator.clone()),
            );
        } else {
            groups.push(indices)
        }
    }
    publish(Update {
        net: "Estimating placement".into(),
        ..Default::default()
    });
    let initial = improve(s, intent, &groups, &mut out, live);
    let mut best = run(s, req, &mut *live, |mut v| {
        v.net = format!("Original · {}", v.net);
        publish(v)
    })?;
    out.trials.push(score(s, &best));
    let mut board = s.clone();
    let mut next = Some(initial);
    for round in 0..=usize::from(intent.refine && !req.analysis_only) {
        if !live() || best.stopped {
            break;
        }
        if round > 0 {
            let missed: HashSet<_> = best
                .remaining
                .iter()
                .flat_map(|r| [r.start.id, r.end.id])
                .collect();
            let connected: HashSet<_> = s
                .pcb
                .pads
                .iter()
                .filter(|p| missed.contains(&p.id))
                .map(|p| p.component_id)
                .collect();
            groups.retain(|g| {
                g.iter()
                    .any(|&i| connected.contains(&s.pcb.components[i].id))
            });
            if groups.is_empty() {
                break;
            }
        }
        publish(Update {
            net: "Evaluating placement".into(),
            ..Default::default()
        });
        let mut candidate = next
            .take()
            .unwrap_or_else(|| improve(&board, intent, &groups, &mut out, live));
        let mut changed = moves(s, &candidate);
        if changed.is_empty() || !live() {
            break;
        }
        let ids = changed.iter().map(|m| m.id).collect();
        if validate(s, &mut candidate, &ids).is_err() {
            out.rejected += 1;
            if groups.len() <= 1 {
                break;
            }
            let mut rescued = board.clone();
            let (a, b) = groups.split_at(groups.len() / 2);
            for part in [a, b] {
                recover(s, &mut rescued, &candidate, part, intent, live)
            }
            if rescued.pcb.components == board.pcb.components || !live() {
                break;
            }
            candidate = rescued;
            changed = moves(s, &candidate);
            if changed.is_empty() {
                break;
            }
        }
        let trial = run(&candidate, req, &mut *live, |mut v| {
            v.net = format!("Placement {} · {}", round + 1, v.net);
            publish(v)
        })?;
        if trial.stopped {
            break;
        }
        let sample = score(&candidate, &trial);
        let key = |v: &TrialScore| v.estimate.cost() + v.scarce as f64 * 3. + v.bottlenecks as f64;
        let wins = if req.analysis_only {
            key(&sample) < key(&out.trials[out.selected])
        } else {
            better(&trial, &best, req)
        };
        out.trials.push(sample);
        if wins && trial.requested == best.requested {
            out.moves = changed;
            out.selected = out.trials.len() - 1;
            best = trial;
            board = candidate;
        } else if round == 0 {
            // A rejected first candidate may still suggest a different local repair.
            board = candidate;
        }
    }
    best.stopped |= !live();
    best.placement = Some(out);
    best.elapsed_ms = clock.elapsed().as_millis();
    Ok(best)
}
