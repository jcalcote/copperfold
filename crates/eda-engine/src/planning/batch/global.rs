//! Global strategy. The project is immutable, and only objects created by
//! this job can be assigned a finite displacement cost.
use super::*;
use eda_model::{Finding, Point, stack::native_um as u};
use std::collections::{HashMap, VecDeque};

type Cell = (u64, i64, i64);
fn cell(l: Layer, q: Point) -> Cell {
    (l.bit(), q.x.div_euclid(u(1000)), q.y.div_euclid(u(1000)))
}
#[derive(Default, Debug, Serialize)]
pub struct Metrics {
    /// Layer mask, x and y in mm, estimated lanes, demand, conflict history.
    pub hotspots: Vec<(u64, i64, i64, u8, usize, usize)>,
    pub reserved: usize,
    pub rescanned: usize,
    pub promoted: usize,
    pub sampled_cells: usize,
    pub scarce_escapes: usize,
    pub bottlenecks: usize,
    pub conflicts: usize,
    pub history_cells: usize,
    pub displaced: usize,
    pub recovered: usize,
    pub rollbacks: usize,
    pub optimized: usize,
    pub vias_saved: usize,
}
#[derive(Default)]
struct Load {
    reserved: usize,
    lanes: u8,
    demand: usize,
    history: usize,
}
#[derive(Default)]
struct Pressure {
    reservations: HashMap<usize, Vec<Cell>>,
    exits: Vec<usize>,
    cells: HashMap<Cell, Load>,
    weight: f64,
}
#[derive(Default, Copy, Clone)]
pub(super) struct Bias<'a> {
    pub movable: Option<&'a HashMap<Id, (usize, f64)>>,
    field: Option<&'a Pressure>,
    pub polish: bool,
}
impl Bias<'_> {
    pub fn price(self, l: Layer, q: Point, near: f64) -> f64 {
        let Some(field) = self.field else { return 0. };
        let load = field.cells.get(&cell(l, q));
        let demand = load.map_or(0, |v| v.demand.saturating_sub(v.lanes.max(1) as usize));
        let history = load.map_or(0, |v| v.history);
        let spacing = if self.polish {
            // Pack to one edge in a crowded channel. Else seek free space.
            let gap = (near / u(750) as f64).clamp(0., 1.);
            if demand > 0 { gap } else { 1. - gap }
        } else {
            0.
        };
        load.map_or(0., |v| v.reserved.min(3) as f64 * 6.)
            + field.weight * (demand.min(6) as f64 * 0.2 + history.min(12) as f64 * 2. + spacing)
    }
}
impl Pressure {
    fn analyze(
        &mut self,
        s: &ProjectState,
        tasks: &[Item],
        order: &mut [usize],
        req: &Request,
        stats: &mut Metrics,
        live: &mut impl FnMut() -> bool,
    ) {
        self.weight = f64::from(s.pcb.board.routing.planning.costs.congestion);
        self.exits = vec![usize::MAX; tasks.len()];
        let mut ranking = vec![(usize::MAX, Reverse(0)); tasks.len()];
        for (i, t) in tasks.iter().enumerate() {
            if !live() {
                return;
            }
            if t.reason.is_some() {
                continue;
            }
            let mut cells = HashMap::<Cell, u8>::new();
            let exits = maze::Map::new(s, t.net, &t.layers, req).survey(
                [t.start, t.end],
                u(req.grid_um),
                |l, q, n| {
                    cells
                        .entry(cell(l, q))
                        .and_modify(|m| *m = (*m).min(n))
                        .or_insert(n);
                },
            );
            self.exits[i] = exits;
            if req.propagate && exits > 0 {
                let mut reserved = vec![];
                for (&key, &lanes) in &cells {
                    if lanes == 1
                        || (exits <= 2
                            && [t.start, t.end].iter().any(|t| {
                                let x = t.position.x.div_euclid(u(1000));
                                let y = t.position.y.div_euclid(u(1000));
                                x.abs_diff(key.1) <= 1 && y.abs_diff(key.2) <= 1
                            }))
                    {
                        reserved.push(key);
                    }
                }
                stats.reserved += reserved.len();
                for key in &reserved {
                    self.cells
                        .entry(*key)
                        .or_insert(Load {
                            lanes: cells[key],
                            ..Default::default()
                        })
                        .reserved += 1;
                }
                self.reservations.insert(i, reserved);
            }
            let mut narrow = 0usize;
            for (key, lanes) in cells {
                let v = self.cells.entry(key).or_insert(Load {
                    lanes,
                    ..Load::default()
                });
                v.lanes = v.lanes.min(lanes);
                v.demand += 1;
                narrow += usize::from(lanes <= 1);
            }
            stats.scarce_escapes += usize::from(exits <= 2);
            ranking[i] = (exits, Reverse(narrow.min(1)));
        }
        stats.sampled_cells = self.cells.len();
        stats.bottlenecks = self
            .cells
            .values()
            .filter(|v| v.demand > v.lanes as usize)
            .count();
        // Start on the opposite side of parallel banks to the fast router.
        // Stable sorting retains lane order for equally constrained terminals.
        order.reverse();
        order.sort_by_key(|&i| (Reverse(tasks[i].priority), ranking[i]));
    }
}

#[derive(Clone)]
struct Path {
    task: usize,
    proposal: Proposal,
    ids: Vec<Id>,
}
#[derive(Clone)]
struct Layout {
    state: ProjectState,
    paths: Vec<Path>,
}
impl Layout {
    fn add(&mut self, task: usize, p: Proposal) -> Result<(), String> {
        let (a, b) = (self.state.pcb.tracks.len(), self.state.pcb.vias.len());
        trial::install(&mut self.state, p.clone()).map_err(|e| e.to_string())?;
        let pcb = &self.state.pcb;
        let ids = pcb.tracks[a..]
            .iter()
            .map(|t| t.id)
            .chain(pcb.vias[b..].iter().map(|v| v.id))
            .collect();
        self.paths.push(Path {
            task,
            proposal: p,
            ids,
        });
        Ok(())
    }
    fn take(&mut self, task: usize) {
        let i = self.paths.iter().position(|v| v.task == task).unwrap();
        let path = self.paths.remove(i);
        self.state.pcb.tracks.retain(|t| !path.ids.contains(&t.id));
        self.state.pcb.vias.retain(|v| !path.ids.contains(&v.id));
    }
    fn owners(
        &self,
        tasks: &[Item],
        frozen: &HashSet<usize>,
        pass: usize,
    ) -> HashMap<Id, (usize, f64)> {
        let mut map = HashMap::new();
        for p in &self.paths {
            if frozen.contains(&p.task) {
                continue;
            }
            let complexity = p
                .proposal
                .legs
                .iter()
                .map(|v| v.vertices.len())
                .sum::<usize>();
            let cost = (800.
                + f64::from(tasks[p.task].priority) * 25.
                + complexity as f64 * 50.
                + p.proposal.legs.len() as f64 * 250.)
                * pass as f64;
            for id in &p.ids {
                map.insert(*id, (p.task, cost));
            }
        }
        map
    }
    fn proposals(&self) -> Vec<Proposal> {
        self.paths.iter().map(|p| p.proposal.clone()).collect()
    }
    // Reproduce the exact future apply order, checking all original airwires,
    // including those that closed incidentally or through a repoured plane.
    fn verify(&self, base: &ProjectState, tasks: &[Item], required: &[bool]) -> Result<(), String> {
        let mut replay = base.clone();
        apply(&mut replay, self.proposals()).map_err(|e| e.to_string())?;
        let joined = connectivity(&replay, tasks);
        if required.iter().zip(&joined).any(|(&a, &b)| a && !b)
            || self.paths.iter().any(|p| !joined[p.task])
        {
            return Err("Replacement would reopen another connection".into());
        }
        Ok(())
    }
}
pub(super) fn connectivity(s: &ProjectState, tasks: &[Item]) -> Vec<bool> {
    let shapes = graph::shapes(s);
    let mut graphs = HashMap::new();
    tasks
        .iter()
        .map(|item| {
            let g = graphs.entry(item.net).or_insert_with(|| {
                Graph::from_shapes(
                    s,
                    s.pcb.nets.iter().find(|n| n.id == item.net).unwrap(),
                    &shapes,
                )
            });
            connected(g, item)
        })
        .collect()
}
struct Solver<'a> {
    base: &'a ProjectState,
    tasks: &'a [Item],
    req: &'a Request,
    stats: Metrics,
    pressure: Pressure,
}
impl Solver<'_> {
    /// Work on a private branch. Reinsert each displaced path once at most;
    /// never leave a partial chain in the accepted layout.
    fn negotiate(
        &mut self,
        current: &Layout,
        first: usize,
        pass: usize,
        live: &mut impl FnMut() -> bool,
    ) -> Result<Layout, String> {
        let mut trial = current.clone();
        let mut queue = VecDeque::from([first]);
        let mut frozen = HashSet::new();
        while let Some(i) = queue.pop_front() {
            if !live() {
                return Err("Stopped".into());
            }
            if !frozen.insert(i) || frozen.len() > 8 {
                return Err("Displacement limit".into());
            }
            let t = &self.tasks[i];
            let Some((_, mut ends)) = endpoints(&trial.state, t)? else {
                continue;
            };
            let custom = self.req.retries.get(pass - 1);
            let owners = if custom.is_some_and(|r| !r.displace) {
                HashMap::new()
            } else {
                trial.owners(self.tasks, &frozen, pass)
            };
            let mut map = maze::Map::with_fallback(
                &trial.state,
                t.net,
                &t.layers,
                self.req,
                custom.and_then(|r| r.fallback_um),
            );
            let mut req = self.req.clone();
            if let Some(r) = custom {
                req.grid_um = r.grid_um;
                req.max_nodes = r.max_nodes;
                if r.reverse {
                    ends.reverse()
                }
                if r.via_miser {
                    req.strategy = Strategy::ViaMiser
                }
            } else if i == first {
                // Reverse to try the other terminal's lattice. Subsequent
                // negotiations alternate endpoints and refine the pitch.
                if pass % 2 == 1 {
                    ends.reverse()
                }
                req.grid_um = (req.grid_um / pass as u32).max(50);
            }
            req.cleanup = false;
            map.bias = Bias {
                field: Some(&self.pressure),
                movable: Some(&owners),
                polish: false,
            };
            let p = map.search(ends, 0, &req, live)?;
            let hits = map.blockers(&p).ok_or("Unmovable obstruction")?;
            self.stats.conflicts += hits.len();
            if !hits.is_empty() {
                for (layer, q) in map.conflict_points(&p) {
                    self.pressure
                        .cells
                        .entry(cell(layer, q))
                        .or_default()
                        .history += 1;
                }
            }
            for owner in hits {
                trial.take(owner);
                queue.push_back(owner);
            }
            trial.add(i, p)?;
        }
        Ok(trial)
    }
}

impl Solver<'_> {
    fn polish(
        &mut self,
        current: &mut Layout,
        live: &mut impl FnMut() -> bool,
        mut progress: impl FnMut(usize, usize),
    ) {
        let required = connectivity(&current.state, self.tasks);
        // Verify in bounded groups. A bad shortcut on one group cannot
        // discard every other valid improvement on a large board.
        let paths = current.paths.clone();
        for (batch, chunk) in paths.chunks(32).enumerate() {
            let mut trial = current.clone();
            let mut count = 0;
            for (k, path) in chunk.iter().enumerate() {
                progress(batch * 32 + k, path.task);
                if !live() {
                    return;
                }
                let t = &self.tasks[path.task];
                let mut candidate = trial.clone();
                candidate.take(path.task);
                let Ok(Some((_, ends))) = endpoints(&candidate.state, t) else {
                    continue;
                };
                let mut map = maze::Map::new(&candidate.state, t.net, &t.layers, self.req);
                map.bias = Bias {
                    field: Some(&self.pressure),
                    polish: true,
                    ..Default::default()
                };
                let mut best = map.quality(&path.proposal);
                let mut replacement = None;
                let mut req = self.req.clone();
                req.max_vias = (path.proposal.legs.len() - 1) as u8;
                // First try a common layer, then a via-averse reroute.
                for limit in [0, req.max_vias] {
                    req.max_vias = limit;
                    req.strategy = Strategy::ViaMiser;
                    if let Ok(p) = map.search(ends, 0, &req, live) {
                        let score = map.quality(&p);
                        if score < best {
                            best = score;
                            replacement = Some(p);
                        }
                    }
                    if limit == path.proposal.legs.len() as u8 - 1 {
                        break;
                    }
                }
                if let Some(p) = replacement
                    && candidate.add(path.task, p).is_ok()
                {
                    trial = candidate;
                    count += 1;
                }
            }
            if count > 0 && live() {
                if trial.verify(self.base, self.tasks, &required).is_ok() {
                    self.stats.vias_saved += current
                        .state
                        .pcb
                        .vias
                        .len()
                        .saturating_sub(trial.state.pcb.vias.len());
                    self.stats.optimized += count;
                    *current = trial;
                } else {
                    self.stats.rollbacks += 1
                }
            }
        }
    }
}
pub(super) fn solve(
    base: &ProjectState,
    req: &Request,
    tasks: &[Item],
    mut order: Vec<usize>,
    initial: &[Finding],
    live: &mut impl FnMut() -> bool,
    publish: &mut impl FnMut(Update),
) -> Result<Review, String> {
    let mut solver = Solver {
        base,
        req,
        tasks,
        stats: Metrics::default(),
        pressure: Pressure::default(),
    };
    solver
        .pressure
        .analyze(base, tasks, &mut order, req, &mut solver.stats, live);
    let mut current = Layout {
        state: base.clone(),
        paths: vec![],
    };
    let mut reasons = vec![None; tasks.len()];
    let mut findings = initial.to_vec();
    let mut result = Review {
        requested: tasks.len(),
        passes: 1,
        ..Default::default()
    };
    if req.analysis_only {
        order.clear();
        result.passes = 0;
    }
    let staged = tasks.len() - order.len();
    for k in 0..order.len() {
        let i = order[k];
        if let Some(keys) = solver.pressure.reservations.remove(&i) {
            for key in keys {
                solver.pressure.cells.get_mut(&key).unwrap().reserved -= 1;
            }
        }
        let t = &tasks[i];
        publish(Update {
            requested: tasks.len(),
            pass: 1,
            done: staged + k,
            total: tasks.len(),
            completed: staged + current.paths.len(),
            net: t.name.clone(),
        });
        if !live() {
            result.stopped = true;
            break;
        }
        if t.reason.is_some() {
            reasons[i] = t.reason.clone();
            continue;
        }
        let reserve = if t.layers.len() == 1 && !base.pcb.board.fixed_copper.is_empty() {
            order.len() - k - 1
        } else {
            0
        };
        let (a, b) = (current.state.pcb.tracks.len(), current.state.pcb.vias.len());
        let bias = Bias {
            field: Some(&solver.pressure),
            ..Default::default()
        };
        match route(
            &mut current.state,
            t,
            reserve,
            req,
            live,
            &mut findings,
            bias,
        ) {
            Ok(Some(proposal)) => {
                let pcb = &current.state.pcb;
                let ids = pcb.tracks[a..]
                    .iter()
                    .map(|t| t.id)
                    .chain(pcb.vias[b..].iter().map(|v| v.id))
                    .collect();
                if req.propagate {
                    // Recheck escapes near changed copper before choosing the next task.
                    let near = |q: Point| {
                        pcb.tracks[a..].iter().any(|tr| {
                            tr.vertices.windows(2).any(|w| {
                                let r = u(1800);
                                q.x >= w[0].x.min(w[1].x) - r
                                    && q.x <= w[0].x.max(w[1].x) + r
                                    && q.y >= w[0].y.min(w[1].y) - r
                                    && q.y <= w[0].y.max(w[1].y) + r
                            })
                        }) || pcb.vias[b..].iter().any(|v| {
                            q.x.abs_diff(v.position.x) <= u(1800) as u64
                                && q.y.abs_diff(v.position.y) <= u(1800) as u64
                        })
                    };
                    let mut promote = HashSet::new();
                    for &j in &order[k + 1..] {
                        let other = &tasks[j];
                        if other.reason.is_some()
                            || other.net == t.net
                            || !(near(other.start.position) || near(other.end.position))
                        {
                            continue;
                        }
                        if !live() {
                            break;
                        }
                        let exits = maze::Map::new(&current.state, other.net, &other.layers, req)
                            .survey([other.start, other.end], u(req.grid_um), |_, _, _| {});
                        solver.stats.rescanned += 1;
                        if exits > 0 && exits < solver.pressure.exits[j] {
                            promote.insert(j);
                        }
                        solver.pressure.exits[j] = exits;
                    }
                    if !promote.is_empty() {
                        solver.stats.promoted += promote.len();
                        order[k + 1..].sort_by_key(|&j| {
                            (
                                Reverse(tasks[j].priority),
                                !promote.contains(&j),
                                solver.pressure.exits[j],
                            )
                        });
                    }
                }
                current.paths.push(Path {
                    task: i,
                    proposal,
                    ids,
                });
            }
            Ok(None) => {}
            Err(err) => reasons[i] = Some(err),
        }
    }
    let mut joined = connectivity(&current.state, tasks);
    let passes = if req.retries.is_empty() {
        req.passes as usize
    } else {
        req.retries.len() + 1
    };
    'rounds: for pass in 1..passes {
        let pending: Vec<_> = order
            .iter()
            .copied()
            .filter(|&i| !joined[i] && tasks[i].reason.is_none())
            .collect();
        if pending.is_empty() || result.stopped {
            break;
        }
        result.passes = pass + 1;
        for (k, &i) in pending.iter().enumerate() {
            if joined[i] {
                continue;
            }
            publish(Update {
                requested: tasks.len(),
                pass: pass + 1,
                done: k,
                total: pending.len(),
                completed: joined.iter().filter(|v| **v).count(),
                net: format!("Negotiate · {}", tasks[i].name),
            });
            if !live() {
                result.stopped = true;
                break 'rounds;
            }
            let mut required = joined.clone();
            required[i] = true;
            let before = solver.stats.conflicts;
            match solver.negotiate(&current, i, pass, live).and_then(|trial| {
                trial.verify(base, tasks, &required)?;
                Ok(trial)
            }) {
                Ok(trial) => {
                    current = trial;
                    joined = connectivity(&current.state, tasks);
                    solver.stats.displaced += solver.stats.conflicts - before;
                    solver.stats.recovered += 1;
                }
                Err(err) => {
                    if solver.stats.conflicts > before {
                        solver.stats.rollbacks += 1
                    }
                    reasons[i] = Some(err);
                }
            }
        }
    }
    if req.cleanup && !current.paths.is_empty() && live() {
        let total = current.paths.len();
        let completed = joined.iter().filter(|v| **v).count();
        solver.polish(&mut current, live, |k, i| {
            publish(Update {
                requested: tasks.len(),
                pass: result.passes,
                done: k,
                total,
                completed,
                net: format!("Optimize · {}", tasks[i].name),
            })
        });
    }
    result.stopped |= !live();
    solver.stats.history_cells = solver
        .pressure
        .cells
        .values()
        .filter(|v| v.history > 0)
        .count();
    solver.stats.hotspots = solver
        .pressure
        .cells
        .iter()
        .filter(|(_, v)| v.history > 0 || v.demand > v.lanes as usize)
        .map(|(&(l, x, y), v)| (l, x, y, v.lanes, v.demand, v.history))
        .collect();
    solver.stats.hotspots.sort_unstable();
    result.optimization = Some(solver.stats);
    result.proposals = current.proposals();
    summarize(base, &current.state, tasks, &reasons, &mut result);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn congestion_history_is_local_and_spacing_preference_reverses() {
        let l = Layer::TopCopper;
        let q = Point::new(u(2200), u(7000));
        let key = cell(l, q);
        let mut p = Pressure {
            weight: 100.,
            ..Default::default()
        };
        let prices = |field: &Pressure, layer| {
            let b = Bias {
                field: Some(field),
                polish: true,
                ..Default::default()
            };
            [b.price(layer, q, 0.), b.price(layer, q, u(900) as f64)]
        };
        let [near, far] = prices(&p, l);
        assert!(near > far);
        p.cells.insert(
            key,
            Load {
                reserved: 0,
                lanes: 1,
                demand: 3,
                history: 0,
            },
        );
        let [tight, wide] = prices(&p, l);
        assert!(tight < wide);
        p.cells.get_mut(&key).unwrap().history += 1;
        assert!(prices(&p, l)[0] > tight);
        assert_eq!(prices(&p, Layer::BottomCopper), [near, far]);
    }
}

#[cfg(test)]
#[test]
fn polish_removes_obsolete_layer_changes() {
    use eda_model::{
        Net,
        pcb::{CopperKind, FixedCopper},
    };
    let mut base = crate::fixture::empty_project("Escape");
    let net = Id::new_v4();
    let at = |x| Point::new(u(x), u(15000));
    base.pcb.nets.push(Net {
        id: net,
        name: "Signal".into(),
        member_pad_ids: vec![],
        color: None,
        preserve_loops: false,
    });
    for x in [4000, 46000] {
        let id = Id::new_v4();
        base.pcb
            .board
            .primitives
            .push(eda_model::primitive::Primitive {
                id,
                points: vec![at(x)],
                net_id: Some(net),
                width: u(800),
                height: u(800),
                ..Default::default()
            });
        base.pcb.nets[0].member_pad_ids.push(id);
    }
    for x in [4000, 45000] {
        base.pcb.tracks.push(Track {
            width_nm: None,
            id: Id::new_v4(),
            net_id: net,
            locked: true,
            layer: Layer::TopCopper,
            width: u(250),
            vertices: vec![at(x), at(x + 1000)],
        });
    }
    let g = Graph::build(&base, &base.pcb.nets[0]);
    let terminal = |x| *g.terminals.iter().find(|t| t.position == at(x)).unwrap();
    let ends = [terminal(5000), terminal(45000)];
    let req = Request {
        strategy: Strategy::GloballyOptimizedMain,
        max_nodes: 50000,
        ..Default::default()
    };
    let t = Item {
        net,
        name: "Signal".into(),
        start: ends[0],
        end: ends[1],
        priority: 0,
        layers: vec![Layer::TopCopper, Layer::BottomCopper],
        reason: None,
        nearby: vec![],
    };
    let mut blocked = base.clone();
    blocked.pcb.board.fixed_copper.push(FixedCopper {
        id: Id::new_v4(),
        layer: Layer::TopCopper,
        net_id: None,
        kind: CopperKind::Fill,
        locked: true,
        vertices: FixedCopper::rectangle(
            Point::new(u(24000), u(350)),
            Point::new(u(25000), u(29650)),
        ),
    });
    let p = maze::Map::new(&blocked, net, &t.layers, &req)
        .search(ends, 0, &req, &mut || true)
        .unwrap();
    let mut layout = Layout {
        state: base.clone(),
        paths: vec![],
    };
    layout.add(0, p).unwrap();
    assert_eq!(layout.state.pcb.vias.len(), 2);
    let mut solver = Solver {
        base: &base,
        tasks: &[t],
        req: &req,
        stats: Metrics::default(),
        pressure: Pressure::default(),
    };
    solver.polish(&mut layout, &mut || true, |_, _| {});
    assert_eq!(solver.stats.vias_saved, 2, "{:?}", solver.stats);
    assert!(layout.state.pcb.vias.is_empty());
    assert!(layout.state.pcb.tracks.starts_with(&base.pcb.tracks));
    assert_eq!(layout.paths[0].proposal.legs[0].vertices.len(), 2);
}
