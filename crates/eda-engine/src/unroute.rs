//! Follow one unbranched PCB connection. A stored polyline can contain a
//! T-junction, so the removable intervals are finer than track record IDs.
mod contacts;
mod interior;
mod room;
use crate::connectivity::on_segment;
use crate::geometry::{Shape, lands, separation};
use contacts::Contacts;
use eda_model::{Id, Layer, Point, ProjectState};
pub(crate) use interior::trim_interior;
pub use room::room;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy)]
pub struct Interval {
    pub track: Id,
    pub layer: Layer,
    pub ends: [Point; 2],
}

impl Interval {
    fn shape(&self, width: i64) -> Shape {
        Shape::Capsule(self.ends[0].into(), self.ends[1].into(), width as f64 / 2.)
    }
}

pub struct Connection {
    pub intervals: Vec<Interval>,
    pub vias: Vec<Id>,
    // Surviving runs of each touched record in original traversal order.
    remaining: HashMap<Id, Vec<Vec<Point>>>,
}

fn layer_bit(layer: Layer) -> u64 {
    layer.bit()
}
fn point_shape(p: Point) -> Shape {
    Shape::Circle(p.into(), 0.)
}
fn distance(p: Point, edge: [Point; 2]) -> f64 {
    separation(
        point_shape(p),
        Shape::Capsule(edge[0].into(), edge[1].into(), 0.),
    )
}

/// Use the same chords as the copper contact solver for topology. Keep
/// routed arcs atomic for edits and use circular lengths for measurements.
pub(crate) fn routed_arcs(pcb: &eda_model::Pcb) -> impl Iterator<Item = eda_model::Track> + '_ {
    pcb.board
        .primitives
        .iter()
        .filter(|p| p.routed)
        .filter_map(|p| {
            Some(eda_model::Track {
                width_nm: p.width_nm,
                id: p.id,
                net_id: p.net_id?,
                width: p.width,
                locked: p.locked,
                layer: pcb
                    .board
                    .layers()
                    .into_iter()
                    .find(|l| l.bit() == p.layers())?,
                vertices: p.path(),
            })
        })
}

pub fn connection(state: &ProjectState, seed: Id, pick: Point, layer: Layer) -> Option<Connection> {
    if !state.pcb.board.signal(layer) {
        return None;
    }
    let lands = lands(state);
    let arcs: Vec<_> = routed_arcs(&state.pcb).collect();
    let routes = || state.pcb.tracks.iter().chain(&arcs);
    let land = lands
        .iter()
        .filter(|p| p.object_id == seed)
        .max_by_key(|p| p.layers.count_ones());
    // On a branch the picked layer must identify a unique arm. Never
    // follow a foreign trace left on a pad by a connectivity change.
    let track = if let Some(land) = land {
        let net = land.net_id?;
        let mut chosen = None;
        for side in std::iter::once(layer).chain(state.pcb.board.layers()) {
            if !state.pcb.board.signal(side) || land.layers & side.bit() == 0 {
                continue;
            }
            let mut hits = routes().filter(|t| {
                t.layer == side
                    && t.vertices.windows(2).any(|v| {
                        separation(
                            land.shape,
                            Shape::Capsule(v[0].into(), v[1].into(), t.width as f64 / 2.),
                        ) == 0.
                    })
            });
            if let Some(t) = hits.next() {
                if t.net_id != net || hits.next().is_some() {
                    return None;
                }
                chosen = Some(t);
                break;
            }
        }
        chosen?
    } else {
        routes().find(|t| t.id == seed)?
    };
    let pick = land.map_or(pick, |p| p.shape.center());
    trace(state, track, pick, None, false)
}

/// Find the redundant, unbranched part of the existing net. A branch,
/// component pin or preserved via in the interior is a hard boundary.
pub(crate) fn replacement(
    state: &ProjectState,
    net: Id,
    start: (Point, Layer),
    end: (Point, Layer),
    mode: crate::LoopRemoval,
    trim: bool,
) -> Option<Connection> {
    if mode == crate::LoopRemoval::Off
        || start.0 == end.0
        || state
            .pcb
            .nets
            .iter()
            .any(|n| n.id == net && n.preserve_loops)
    {
        return None;
    }
    let on = |(p, layer): (Point, Layer)| {
        state.pcb.tracks.iter().find(|t| {
            t.net_id == net
                && t.layer == layer
                && t.vertices
                    .windows(2)
                    .any(|edge| on_segment(p, edge[0], edge[1]))
        })
    };
    let seed = if trim {
        on(end).or_else(|| on(start))?
    } else {
        on(start)?;
        on(end)?
    };
    let plan = trace(state, seed, start.0, Some([start, end]), trim)?;
    if !plan.vias.is_empty()
        && (mode != crate::LoopRemoval::WithVias
            || state
                .pcb
                .vias
                .iter()
                .any(|v| plan.vias.contains(&v.id) && !crate::shove::vias::eligible(v)))
    {
        return None;
    }
    Some(plan)
}

type Site = (Point, u64);
type Terminals = [(Point, Layer); 2];

fn span(
    start: Site,
    end: Site,
    pieces: &[Interval],
    neighbors: &HashMap<Site, Vec<usize>>,
    node: impl Fn(Point, Layer) -> Site,
    blocked: impl Fn(Site) -> bool,
) -> Option<HashSet<usize>> {
    // Walk towards the rejoin from every arm. An existing alternate path,
    // even one passing through a branch, means this loop was intentional.
    let mut path = None;
    for &first in neighbors.get(&start)? {
        let mut steps = HashSet::new();
        let (mut site, mut i) = (start, first);
        while steps.insert(i) {
            let piece = pieces[i];
            let [a, b] = piece.ends.map(|p| node(p, piece.layer));
            site = if site == a { b } else { a };
            if site == end {
                if path.is_some() {
                    return None;
                }
                path = Some(steps);
                break;
            }
            let arms = neighbors.get(&site)?;
            if arms.len() != 2 || blocked(site) {
                break;
            }
            i = if arms[0] == i { arms[1] } else { arms[0] };
        }
    }
    let path = path?;
    if neighbors[&start].len() > 1 && neighbors[&end].len() > 1 {
        let mut visited = HashSet::new();
        let mut pending = vec![start];
        while let Some(site) = pending.pop() {
            if site == end {
                return None;
            }
            if visited.insert(site) {
                for &idx in neighbors.get(&site)? {
                    if !path.contains(&idx) {
                        let e = pieces[idx];
                        pending.extend(e.ends.map(|p| node(p, e.layer)));
                    }
                }
            }
        }
    }
    Some(path)
}

/// A dangling arm is removable only from a new route contact up to a free
/// endpoint. Never run past a junction, through a land or across a layer.
fn antennas(
    endpoints: &[Site],
    pieces: &[Interval],
    neighbors: &HashMap<Site, Vec<usize>>,
    node: impl Fn(Point, Layer) -> Site,
    anchored: impl Fn(Site) -> bool,
    protected: impl Fn(&Interval) -> bool,
) -> HashSet<usize> {
    let mut trim = HashSet::new();
    for &start in endpoints {
        for &first in neighbors.get(&start).into_iter().flatten() {
            let (mut site, mut index) = (start, first);
            let mut arm = HashSet::new();
            while arm.insert(index) {
                let piece = &pieces[index];
                if protected(piece) {
                    break;
                }
                let [a, b] = piece.ends.map(|p| node(p, piece.layer));
                site = if site == a { b } else { a };
                if endpoints.contains(&site) || anchored(site) {
                    break;
                }
                match neighbors[&site].as_slice() {
                    [_] => {
                        trim.extend(arm);
                        break;
                    }
                    [a, b] => index = if index == *a { *b } else { *a },
                    _ => break,
                }
            }
        }
    }
    trim
}

pub(crate) struct Network {
    pub pieces: Vec<Interval>,
    pub neighbors: HashMap<Site, Vec<usize>>,
    via_sites: HashMap<Point, u64>,
}
impl Network {
    // A through via joins both sides. Opposing tracks otherwise stay independent.
    pub fn site(&self, p: Point, layer: Layer) -> Site {
        (
            p,
            self.via_sites
                .get(&p)
                .copied()
                .filter(|&m| m & layer.bit() != 0)
                .unwrap_or(layer.bit()),
        )
    }

    pub fn build<'a>(
        tracks: &[&eda_model::Track],
        lands: impl Iterator<Item = &'a crate::geometry::Copper>,
        via_sites: HashMap<Point, u64>,
        terminals: Option<Terminals>,
    ) -> Self {
        Self::build_at(tracks, lands, via_sites, terminals.into_iter().flatten())
    }

    fn build_at<'a>(
        tracks: &[&eda_model::Track],
        lands: impl Iterator<Item = &'a crate::geometry::Copper>,
        via_sites: HashMap<Point, u64>,
        contacts: impl Iterator<Item = (Point, Layer)>,
    ) -> Self {
        // Sort sites by X so a segment tests only contacts within its X extent.
        let mut sites = std::array::from_fn::<_, 64, _>(|_| BTreeSet::new());
        for (p, l) in contacts {
            sites[l.bit().trailing_zeros() as usize].insert((p.x, p.y));
        }
        for t in tracks {
            sites[t.layer.bit().trailing_zeros() as usize]
                .extend(t.vertices.iter().map(|p| (p.x, p.y)));
        }
        for land in lands {
            let p = land.shape.center();
            for (i, sites) in sites.iter_mut().enumerate() {
                if land.layers & (1 << i) != 0 {
                    sites.insert((p.x, p.y));
                }
            }
        }
        let mut graph = Self {
            pieces: Vec::new(),
            neighbors: HashMap::new(),
            via_sites,
        };
        for t in tracks {
            for edge in t.vertices.windows(2) {
                let mut stops: Vec<_> = sites[t.layer.bit().trailing_zeros() as usize]
                    .range(
                        (edge[0].x.min(edge[1].x), i64::MIN)..=(edge[0].x.max(edge[1].x), i64::MAX),
                    )
                    .map(|&(x, y)| Point::new(x, y))
                    .filter(|&p| on_segment(p, edge[0], edge[1]))
                    .collect();
                stops.sort_unstable_by_key(|p| (p.x.abs_diff(edge[0].x), p.y.abs_diff(edge[0].y)));
                for pair in stops.windows(2) {
                    let index = graph.pieces.len();
                    for &p in pair {
                        let site = graph.site(p, t.layer);
                        graph.neighbors.entry(site).or_default().push(index);
                    }
                    graph.pieces.push(Interval {
                        track: t.id,
                        layer: t.layer,
                        ends: [pair[0], pair[1]],
                    });
                }
            }
        }
        graph
    }
}

fn trace(
    state: &ProjectState,
    track: &eda_model::Track,
    pick: Point,
    terminals: Option<Terminals>,
    trim: bool,
) -> Option<Connection> {
    let lands = lands(state);
    let via_ids: HashSet<_> = state.pcb.vias.iter().map(|v| v.id).collect();
    let pads: Vec<_> = lands
        .iter()
        .filter(|p| !via_ids.contains(&p.object_id))
        .collect();
    let vias: Vec<_> = state
        .pcb
        .vias
        .iter()
        .filter(|v| v.net_id == track.net_id)
        .collect();
    let arcs: Vec<_> = routed_arcs(&state.pcb)
        .filter(|a| a.net_id == track.net_id)
        .collect();
    let tracks: Vec<_> = state
        .pcb
        .tracks
        .iter()
        .chain(&arcs)
        .filter(|t| t.net_id == track.net_id)
        .collect();
    let graph = Network::build(
        &tracks,
        lands.iter(),
        vias.iter()
            .map(|v| (v.position, state.pcb.board.expand(v.layer_mask)))
            .collect(),
        terminals,
    );
    if terminals.is_none()
        && graph
            .neighbors
            .get(&graph.site(pick, track.layer))
            .is_some_and(|arms| {
                (arms.len() > 2
                    || pads
                        .iter()
                        .any(|p| p.shape.center() == pick && p.layers & track.layer.bit() != 0))
                    && arms
                        .iter()
                        .filter(|&&i| graph.pieces[i].track == track.id)
                        .count()
                        > 1
            })
    {
        return None;
    }
    let pieces = &graph.pieces;
    let neighbors = &graph.neighbors;
    let node = |p, layer| graph.site(p, layer);
    let is_pad = |key: Site| {
        pads.iter()
            .any(|pad| pad.layers & key.1 != 0 && separation(pad.shape, point_shape(key.0)) == 0.)
    };
    let removed = if let Some([(a, first), (b, last)]) = terminals {
        let ends = [node(a, first), node(b, last)];
        let mut remove =
            span(ends[0], ends[1], pieces, neighbors, node, is_pad).unwrap_or_default();
        if trim {
            let fixed: HashSet<_> = state
                .pcb
                .tracks
                .iter()
                .filter(|t| t.locked)
                .map(|t| t.id)
                .collect();
            // A tail may be a deliberate pour connection even with no pad
            // or track at its end. Skip such layers until we test filled faces.
            let poured = state
                .pcb
                .board
                .pours
                .polygons
                .iter()
                .filter(|p| !p.shelved && p.zone == eda_model::pcb::Zone::Pour(track.net_id))
                .fold(0, |mask, p| mask | layer_bit(p.layer));
            remove.extend(antennas(
                &ends,
                pieces,
                neighbors,
                node,
                |key| {
                    lands.iter().any(|land| {
                        land.layers & key.1 != 0 && separation(land.shape, point_shape(key.0)) == 0.
                    })
                },
                |e| {
                    fixed.contains(&e.track)
                        || layer_bit(e.layer) & poured != 0
                        || state.pcb.board.fixed_copper.iter().any(|f| {
                            !state.pcb.board.drops.owns(f)
                                && f.net_id == Some(track.net_id)
                                && f.bit() & layer_bit(e.layer) != 0
                        })
                },
            ));
        }
        if remove.is_empty() {
            return None;
        }
        remove
    } else {
        let start = pieces
            .iter()
            .enumerate()
            .filter(|(_, e)| e.track == track.id)
            .min_by(|(_, a), (_, b)| distance(pick, a.ends).total_cmp(&distance(pick, b.ends)))?
            .0;
        let mut removed = HashSet::new();
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if !removed.insert(i) {
                continue;
            }
            let e = pieces[i];
            for p in e.ends {
                let key = node(p, e.layer);
                let arms = &neighbors[&key];
                // A bend already inside the destination pad is still part
                // of the approach when the next interval runs to its center.
                let entry = arms.iter().any(|&j| {
                    pieces[j].ends.iter().any(|&q| {
                        q != p
                            && pads.iter().any(|pad| {
                                pad.layers & key.1 != 0
                                    && pad.shape.center() == q
                                    && separation(point_shape(p), pad.shape) == 0.
                            })
                    })
                });
                if arms.len() == 2 && (!is_pad(key) || entry) {
                    stack.push(if arms[0] == i { arms[1] } else { arms[0] });
                }
            }
        }
        removed
    };
    let intervals: Vec<_> = pieces
        .iter()
        .enumerate()
        .filter(|(i, _)| removed.contains(i))
        .map(|(_, p)| *p)
        .collect();
    // Some legacy drawings have overlapping copper with no centerline node.
    // Do not delete through such a contact: its branch boundary is ambiguous.
    let contacts = if terminals.is_none() {
        Contacts::for_connection(state, track.net_id)
    } else {
        Contacts::new(state)
    };
    let routes: HashMap<_, _> = tracks.iter().map(|t| (t.id, *t)).collect();
    let land_ids: HashSet<_> = lands.iter().map(|p| p.object_id).collect();
    // Several short chords can contact the same track cap at a tangent.
    // Limit the exception to the neighborhood of a shared arc endpoint.
    let mut joints = HashMap::<(Id, Id), Vec<Point>>::new();
    for arc in &arcs {
        for &p in [arc.vertices.first()?, arc.vertices.last()?] {
            for &i in neighbors.get(&node(p, arc.layer))? {
                let other = pieces[i].track;
                joints.entry((other, arc.id)).or_default().push(p);
                joints.entry((arc.id, other)).or_default().push(p);
            }
        }
    }
    for e in &intervals {
        let width = routes[&e.track].width;
        let shape = e.shape(width);
        if contacts.outside_graph(shape, e.layer.bit(), &routes, |id| land_ids.contains(&id)) {
            return None;
        }
        if contacts.copper.iter().any(|other| {
            if other.object_id == e.track || other.layers & layer_bit(e.layer) == 0 {
                return false;
            }
            match other.shape {
                Shape::Capsule(a, b, _) if other.net_id == Some(track.net_id) => {
                    if joints
                        .get(&(e.track, other.object_id))
                        .is_some_and(|points| {
                            points.iter().any(|&p| {
                                let cap = Shape::Circle(
                                    p.into(),
                                    width.max(routes[&other.object_id].width) as f64 / 2.,
                                );
                                separation(shape, cap) == 0. && separation(other.shape, cap) == 0.
                            })
                        })
                    {
                        return false;
                    }
                    let line = Shape::Capsule(a, b, 0.);
                    separation(shape, other.shape) == 0.
                        && !e
                            .ends
                            .iter()
                            .any(|&end| separation(point_shape(end), line) < 1.)
                }
                _ if land_ids.contains(&other.object_id) => {
                    separation(shape, other.shape) == 0.
                        && !e
                            .ends
                            .iter()
                            .any(|&end| separation(point_shape(end), other.shape) == 0.)
                }
                _ => false,
            }
        }) {
            return None;
        }
    }
    let touched: HashSet<_> = intervals.iter().map(|p| p.track).collect();
    if terminals.is_some()
        && state
            .pcb
            .tracks
            .iter()
            .any(|t| t.locked && touched.contains(&t.id))
    {
        return None;
    }
    let remaining = surviving_runs(pieces, &removed, touched);
    if arcs.iter().any(|a| {
        remaining
            .get(&a.id)
            .is_some_and(|runs| terminals.is_some() || !runs.is_empty())
    }) {
        return None;
    }
    let vias: Vec<_> = vias
        .iter()
        .filter(|v| terminals.is_some() || !v.testpoints.contains(&true))
        .filter(|v| !terminals.is_some_and(|ends| ends.iter().any(|e| e.0 == v.position)))
        .filter(|v| {
            neighbors
                .get(&(v.position, state.pcb.board.expand(v.layer_mask)))
                .is_some_and(|arms| arms.iter().all(|i| removed.contains(i)))
        })
        .map(|v| v.id)
        .collect();
    if terminals.is_some()
        && state
            .pcb
            .vias
            .iter()
            .any(|v| v.locked && vias.contains(&v.id))
    {
        return None;
    }
    if !vias.is_empty() && contacts.shared_via(&graph, &vias, &removed, &routes) {
        return None;
    }
    Some(Connection {
        intervals,
        vias,
        remaining,
    })
}

fn surviving_runs(
    pieces: &[Interval],
    removed: &HashSet<usize>,
    touched: HashSet<Id>,
) -> HashMap<Id, Vec<Vec<Point>>> {
    let mut remaining = HashMap::new();
    for id in touched {
        let mut runs = Vec::new();
        let mut run = Vec::new();
        for (i, e) in pieces.iter().enumerate().filter(|(_, e)| e.track == id) {
            if removed.contains(&i) {
                if !run.is_empty() {
                    runs.push(std::mem::take(&mut run));
                }
            } else {
                if run.is_empty() {
                    run.push(e.ends[0]);
                }
                run.push(e.ends[1]);
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
        remaining.insert(id, runs);
    }
    remaining
}

/// Compare the actual runs after neck-down. Earlier clicks are already
/// persisted. Both they and the new runs must support the full bypass width.
pub(crate) fn replace_if_wide(
    state: &mut ProjectState,
    plan: Option<Connection>,
    created: &[Id],
    prior: &[Id],
) -> Vec<Id> {
    let Some(plan) = plan else { return vec![] };
    let traversed: HashSet<_> = created.iter().chain(prior).copied().collect();
    let narrowest = state
        .pcb
        .tracks
        .iter()
        .filter(|t| traversed.contains(&t.id))
        .map(|t| t.width)
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(|o| o.routed && traversed.contains(&o.id))
                .map(|o| o.width),
        )
        .min();
    if narrowest.is_none_or(|width| {
        state
            .pcb
            .tracks
            .iter()
            .any(|t| plan.remaining.contains_key(&t.id) && t.width > width)
    }) {
        return vec![];
    }
    // The active bypass isn't present in the old graph. It can reuse a
    // transition without passing through the center of the via land.
    if !plan.vias.is_empty() {
        let copper = crate::geometry::copper(state);
        if copper
            .iter()
            .filter(|land| plan.vias.contains(&land.object_id))
            .any(|land| {
                copper.iter().any(|run| {
                    traversed.contains(&run.object_id)
                        && land.layers & run.layers != 0
                        && separation(land.shape, run.shape) == 0.
                })
            })
        {
            return vec![];
        }
    }
    plan.apply(state)
}

impl Connection {
    pub fn locked_count(&self, board: &eda_model::Pcb) -> usize {
        board
            .tracks
            .iter()
            .filter(|t| t.locked && self.remaining.contains_key(&t.id))
            .count()
            + board
                .board
                .primitives
                .iter()
                .filter(|o| o.locked && self.remaining.contains_key(&o.id))
                .count()
            + board
                .vias
                .iter()
                .filter(|v| v.locked && self.vias.contains(&v.id))
                .count()
    }

    pub(crate) fn keep_locked(&mut self, board: &eda_model::Pcb) {
        for t in board.tracks.iter().filter(|t| t.locked) {
            self.remaining.remove(&t.id);
        }
        for o in board.board.primitives.iter().filter(|o| o.locked) {
            self.remaining.remove(&o.id);
        }
        self.intervals
            .retain(|e| self.remaining.contains_key(&e.track));
        let locked: HashSet<_> = board
            .vias
            .iter()
            .filter(|v| v.locked)
            .map(|v| v.id)
            .collect();
        self.vias.retain(|id| !locked.contains(id));
    }

    pub fn track_count(&self) -> usize {
        self.remaining.len()
    }
    pub(crate) fn apply(mut self, state: &mut ProjectState) -> Vec<Id> {
        let mut changed = self.vias.clone();
        state.pcb.board.primitives.retain(|o| {
            if o.routed && self.remaining.contains_key(&o.id) {
                changed.push(o.id);
                false
            } else {
                true
            }
        });
        state.pcb.vias.retain(|v| !self.vias.contains(&v.id));
        let mut tracks = Vec::new();
        for t in std::mem::take(&mut state.pcb.tracks) {
            let Some(runs) = self.remaining.remove(&t.id) else {
                tracks.push(t);
                continue;
            };
            changed.push(t.id);
            for (i, vertices) in runs.into_iter().enumerate() {
                let mut keep = t.clone();
                if i > 0 {
                    keep.id = Id::new_v4();
                    changed.push(keep.id);
                }
                keep.vertices = vertices;
                tracks.push(keep);
            }
        }
        state.pcb.tracks = tracks;
        changed
    }
}

/// Exact stacked segments are redundant even when their containing records
/// differ, or the two records were drawn in opposite directions. Give locked
/// tracks priority, then keep the earliest occurrence in document order.
pub fn duplicates(pcb: &eda_model::Pcb, net: Option<Id>) -> Connection {
    let mut seen = HashSet::new();
    let mut removal = Connection {
        intervals: vec![],
        vias: vec![],
        remaining: HashMap::new(),
    };
    for locked in [true, false] {
        for t in pcb
            .tracks
            .iter()
            .filter(|t| t.locked == locked && net.is_none_or(|n| t.net_id == n))
        {
            let mut runs = vec![];
            let mut start = 0;
            for (i, pair) in t.vertices.windows(2).enumerate() {
                let a = (pair[0].x, pair[0].y);
                let b = (pair[1].x, pair[1].y);
                if seen.insert((t.net_id, layer_bit(t.layer), t.width, a.min(b), a.max(b)))
                    || locked
                {
                    continue;
                }
                removal.intervals.push(Interval {
                    track: t.id,
                    layer: t.layer,
                    ends: [pair[0], pair[1]],
                });
                if i > start {
                    runs.push(t.vertices[start..=i].to_vec());
                }
                start = i + 1;
            }
            if start != 0 {
                if start + 1 < t.vertices.len() {
                    runs.push(t.vertices[start..].to_vec());
                }
                removal.remaining.insert(t.id, runs);
            }
        }
    }
    removal
}

pub struct Routing {
    pub ids: Vec<Id>,
    pub tracks: usize,
    pub locked: usize,
}

pub fn routing(pcb: &eda_model::Pcb, net: Option<Id>, include_locked: bool) -> Routing {
    let mut result = Routing {
        ids: vec![],
        tracks: 0,
        locked: 0,
    };
    let items = pcb
        .tracks
        .iter()
        .map(|t| (t.id, t.net_id, t.locked, true))
        .chain(
            pcb.vias
                .iter()
                .filter(|v| !v.testpoints.contains(&true))
                .map(|v| (v.id, v.net_id, v.locked, false)),
        )
        .chain(
            pcb.board
                .primitives
                .iter()
                .filter(|o| o.routed)
                .filter_map(|o| Some((o.id, o.net_id?, o.locked, true))),
        );
    for (id, n, locked, track) in items {
        if net.is_some_and(|x| x != n) {
            continue;
        }
        if locked {
            result.locked += 1;
            if !include_locked {
                continue;
            }
        }
        result.tracks += usize::from(track);
        result.ids.push(id);
    }
    result
}

/// Start at each land on this package. Follow branches and both sides of a
/// via until another pad intervenes, including pads midway along a polyline.
pub fn component(state: &ProjectState, id: Id) -> Result<Connection, crate::EngineError> {
    let pcb = &state.pcb;
    if !pcb.components.iter().any(|c| c.id == id) {
        return Err(crate::EngineError::UnknownId);
    }
    let sources: HashSet<_> = pcb
        .pads
        .iter()
        .filter(|p| p.component_id == id)
        .map(|p| p.id)
        .collect();
    let nets: BTreeSet<_> = pcb
        .pads
        .iter()
        .filter(|p| p.component_id == id)
        .filter_map(|p| p.net_id)
        .collect();
    let all = lands(state);
    let via_ids: HashSet<_> = pcb.vias.iter().map(|v| v.id).collect();
    let mut plan = Connection {
        intervals: vec![],
        vias: vec![],
        remaining: HashMap::new(),
    };
    let arcs: Vec<_> = routed_arcs(pcb).collect();
    for net in nets {
        let tracks: Vec<_> = pcb
            .tracks
            .iter()
            .chain(&arcs)
            .filter(|t| t.net_id == net)
            .collect();
        if tracks.is_empty() {
            continue;
        }
        let radii: HashMap<_, _> = tracks.iter().map(|t| (t.id, t.width as f64 / 2.)).collect();
        // A changed-net or unassigned pad still bounds the arm. Only
        // a source on the routing net may start traversal.
        let lands: Vec<_> = all
            .iter()
            .filter(|p| !via_ids.contains(&p.object_id) || p.net_id == Some(net))
            .collect();
        let pads: Vec<_> = lands
            .iter()
            .copied()
            .filter(|p| !via_ids.contains(&p.object_id))
            .collect();
        let vias: Vec<_> = pcb.vias.iter().filter(|v| v.net_id == net).collect();
        let graph = Network::build(
            &tracks,
            lands.into_iter(),
            vias.iter()
                .map(|v| (v.position, state.pcb.board.expand(v.layer_mask)))
                .collect(),
            None,
        );
        let mut stack = Vec::new();
        let mut stops = HashSet::new();
        for (&site, arms) in &graph.neighbors {
            for pad in &pads {
                if site.1 & pad.layers == 0 {
                    continue;
                }
                // A bend can touch the edge of a pad with its rounded end
                // even when its centerline lies just outside the land.
                let contact = arms.iter().any(|&index| {
                    let piece = graph.pieces[index];
                    layer_bit(piece.layer) & pad.layers != 0
                        && separation(Shape::Circle(site.0.into(), radii[&piece.track]), pad.shape)
                            == 0.
                });
                if !contact {
                    continue;
                }
                // Prefer the next centerline contact over a grazing elbow
                // so a short final approach does not remain on the pad.
                if arms.len() == 2
                    && site.1.is_power_of_two()
                    && separation(point_shape(site.0), pad.shape) > 0.
                    && arms.iter().any(|&index| {
                        graph.pieces[index]
                            .ends
                            .iter()
                            .any(|&p| separation(point_shape(p), pad.shape) == 0.)
                    })
                {
                    continue;
                }
                stops.insert(site);
                if pad.net_id == Some(net) && sources.contains(&pad.object_id) {
                    stack.extend_from_slice(arms);
                }
            }
        }
        let mut removed = HashSet::new();
        while let Some(index) = stack.pop() {
            if !removed.insert(index) {
                continue;
            }
            let piece = graph.pieces[index];
            let sites = piece.ends.map(|p| graph.site(p, piece.layer));
            // An off-center pass through the middle of a pad cannot be
            // split reliably at a known node. Do not delete through it.
            let shape = Shape::Capsule(
                piece.ends[0].into(),
                piece.ends[1].into(),
                radii[&piece.track],
            );
            if pads.iter().any(|pad| {
                pad.layers & layer_bit(piece.layer) != 0
                    && separation(shape, pad.shape) == 0.
                    && !sites.iter().any(|site| {
                        separation(Shape::Circle(site.0.into(), radii[&piece.track]), pad.shape)
                            == 0.
                    })
            }) {
                return Err(crate::EngineError::InvalidCopperSelection);
            }
            for site in sites {
                if !stops.contains(&site) {
                    stack.extend_from_slice(&graph.neighbors[&site]);
                }
            }
        }
        let mut touched = HashSet::new();
        for (i, piece) in graph.pieces.iter().enumerate() {
            if removed.contains(&i) {
                touched.insert(piece.track);
                plan.intervals.push(*piece);
            }
        }
        plan.remaining
            .extend(surviving_runs(&graph.pieces, &removed, touched));
        plan.vias.extend(
            vias.iter()
                .filter(|v| !v.testpoints.contains(&true))
                .filter(|v| {
                    let site = (v.position, state.pcb.board.expand(v.layer_mask));
                    !stops.contains(&site)
                        && graph
                            .neighbors
                            .get(&site)
                            .is_some_and(|arms| arms.iter().all(|i| removed.contains(i)))
                })
                .map(|v| v.id),
        );
    }
    if arcs.iter().any(|a| {
        plan.remaining
            .get(&a.id)
            .is_some_and(|runs| !runs.is_empty())
    }) {
        return Err(crate::EngineError::InvalidCopperSelection);
    }
    Ok(plan)
}

// Resolve a pair of delimiters against the same layer-aware graph as loop
// replacement. A branch, a second path, or a partially traversed object
// must never implicitly extend a selection.
pub(crate) fn revision_span(s: &ProjectState, ids: &[Id]) -> Result<Vec<Id>, crate::EngineError> {
    let [first, last] = ids else {
        return Ok(ids.to_vec());
    };
    let bad =
        || crate::EngineError::RouteEdit("Select a unique, unbranched span on one net".into());
    let lands = lands(s);
    let arcs: Vec<_> = routed_arcs(&s.pcb).collect();
    let mut routes = s.pcb.tracks.iter().chain(&arcs);
    let net = routes
        .clone()
        .find(|t| t.id == *first)
        .map(|t| t.net_id)
        .or_else(|| lands.iter().find(|c| c.object_id == *first)?.net_id)
        .ok_or_else(bad)?;
    let tracks: Vec<_> = routes.by_ref().filter(|t| t.net_id == net).collect();
    let terminals = lands.iter().filter(|l| l.net_id == Some(net));
    let via_sites = terminals
        .clone()
        .map(|l| (l.shape.center(), l.layers))
        .collect();
    let graph = Network::build(&tracks, terminals, via_sites, None);
    let node = |p, l| graph.site(p, l);
    let sites = |id: Id| {
        if let Some(t) = tracks.iter().find(|t| t.id == id) {
            vec![
                node(t.vertices[0], t.layer),
                node(*t.vertices.last().unwrap(), t.layer),
            ]
        } else {
            lands
                .iter()
                .filter(|c| c.object_id == id && c.net_id == Some(net))
                .map(|c| (c.shape.center(), c.layers))
                .collect()
        }
    };
    let mut selected = None;
    for a in sites(*first) {
        for b in sites(*last) {
            if a == b {
                continue;
            }
            let Some(path) = span(a, b, &graph.pieces, &graph.neighbors, node, |_| false) else {
                continue;
            };
            let group: HashSet<_> = path.iter().map(|&i| graph.pieces[i].track).collect();
            if tracks
                .iter()
                .any(|t| ids.contains(&t.id) && !group.contains(&t.id))
                || graph
                    .pieces
                    .iter()
                    .enumerate()
                    .any(|(i, e)| group.contains(&e.track) && !path.contains(&i))
            {
                continue;
            }
            if selected.as_ref().is_some_and(|v| v != &group) {
                return Err(bad());
            }
            selected = Some(group);
        }
    }
    let group = selected.ok_or_else(bad)?;
    Ok(tracks
        .into_iter()
        .filter(|t| group.contains(&t.id))
        .map(|t| t.id)
        .collect())
}
