//! Follow one unbranched PCB connection. A stored polyline can contain a
//! T-junction, so the removable intervals are finer than track record IDs.
use crate::connectivity::on_segment;
use crate::geometry::{Shape, lands, separation};
use eda_model::{Id, Layer, Point, ProjectState};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy)]
pub struct Interval {
    pub track: Id,
    pub layer: Layer,
    pub ends: [Point; 2],
}

pub struct Connection {
    pub intervals: Vec<Interval>,
    pub vias: Vec<Id>,
    // Surviving runs of each touched record in original traversal order.
    remaining: HashMap<Id, Vec<Vec<Point>>>,
}

fn layer_bit(layer: Layer) -> u64 {
    if layer == Layer::TopCopper { 1 } else { 2 }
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

pub fn connection(state: &ProjectState, seed: Id, pick: Point, layer: Layer) -> Option<Connection> {
    if !matches!(layer, Layer::TopCopper | Layer::BottomCopper) {
        return None;
    }
    let lands = lands(state);
    let land = lands.iter().find(|p| p.object_id == seed);
    // Pad seeds prefer the active layer. A pad may have just changed nets in
    // an ECO, so choose by actual contact and follow the picked track's net.
    let track = state.pcb.tracks.iter().find(|t| t.id == seed).or_else(|| {
        let land = land?;
        state
            .pcb
            .tracks
            .iter()
            .filter(|t| {
                land.layers & layer_bit(t.layer) != 0
                    && t.vertices.windows(2).any(|v| {
                        separation(
                            land.shape,
                            Shape::Capsule(v[0].into(), v[1].into(), t.width as f64 / 2.),
                        ) == 0.
                    })
            })
            .min_by_key(|t| (t.layer != layer, t.layer != Layer::TopCopper, t.id))
    })?;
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
    let tracks: Vec<_> = state
        .pcb
        .tracks
        .iter()
        .filter(|t| t.net_id == track.net_id)
        .collect();
    // Sort sites by X so a segment tests only contacts within its X extent.
    let mut sites = [BTreeSet::new(), BTreeSet::new()];
    for t in &tracks {
        sites[usize::from(t.layer == Layer::BottomCopper)]
            .extend(t.vertices.iter().map(|p| (p.x, p.y)));
    }
    for land in &lands {
        let p = land.shape.center();
        for (i, sites) in sites.iter_mut().enumerate() {
            if land.layers & (1 << i) != 0 {
                sites.insert((p.x, p.y));
            }
        }
    }
    let mut pieces = Vec::new();
    let mut neighbors = HashMap::<(Point, u64), Vec<usize>>::new();
    let via_sites: HashSet<_> = vias
        .iter()
        .filter(|v| v.layer_mask & 3 == 3)
        .map(|v| v.position)
        .collect();
    // Both sides of a through via share one node. Other coincident traces
    // on opposite layers stay independent.
    let node = |p, layer| {
        (
            p,
            if via_sites.contains(&p) {
                3
            } else {
                layer_bit(layer)
            },
        )
    };
    for t in tracks {
        for edge in t.vertices.windows(2) {
            let mut stops: Vec<_> = sites[usize::from(t.layer == Layer::BottomCopper)]
                .range((edge[0].x.min(edge[1].x), i64::MIN)..=(edge[0].x.max(edge[1].x), i64::MAX))
                .map(|&(x, y)| Point::new(x, y))
                .filter(|&p| on_segment(p, edge[0], edge[1]))
                .collect();
            stops.sort_unstable_by_key(|p| (p.x.abs_diff(edge[0].x), p.y.abs_diff(edge[0].y)));
            for pair in stops.windows(2) {
                let index = pieces.len();
                for &p in pair {
                    neighbors.entry(node(p, t.layer)).or_default().push(index);
                }
                pieces.push(Interval {
                    track: t.id,
                    layer: t.layer,
                    ends: [pair[0], pair[1]],
                });
            }
        }
    }
    let pick = land.map_or(pick, |p| p.shape.center());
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
            if arms.len() == 2
                && !pads.iter().any(|pad| {
                    pad.layers & key.1 != 0 && separation(pad.shape, point_shape(p)) == 0.
                })
            {
                stack.push(if arms[0] == i { arms[1] } else { arms[0] });
            }
        }
    }
    let intervals: Vec<_> = pieces
        .iter()
        .enumerate()
        .filter(|(i, _)| removed.contains(i))
        .map(|(_, p)| *p)
        .collect();
    // Some legacy drawings have overlapping copper with no centerline node.
    // Do not delete through such a contact: its branch boundary is ambiguous.
    let copper = crate::geometry::copper(state);
    let widths: HashMap<_, _> = state
        .pcb
        .tracks
        .iter()
        .filter(|t| t.net_id == track.net_id)
        .map(|t| (t.id, t.width))
        .collect();
    let land_ids: HashSet<_> = lands.iter().map(|p| p.object_id).collect();
    for e in &intervals {
        let width = widths[&e.track];
        let shape = Shape::Capsule(e.ends[0].into(), e.ends[1].into(), width as f64 / 2.);
        if copper.iter().any(|other| {
            if other.object_id == e.track || other.layers & layer_bit(e.layer) == 0 {
                return false;
            }
            match other.shape {
                Shape::Capsule(a, b, _) if other.net_id == Some(track.net_id) => {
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
    let vias = vias
        .iter()
        .filter(|v| {
            neighbors
                .get(&(v.position, v.layer_mask & 3))
                .is_some_and(|arms| arms.iter().all(|i| removed.contains(i)))
        })
        .map(|v| v.id)
        .collect();
    Some(Connection {
        intervals,
        vias,
        remaining,
    })
}

impl Connection {
    pub fn track_count(&self) -> usize {
        self.remaining.len()
    }
    pub(crate) fn apply(mut self, state: &mut ProjectState) -> Vec<Id> {
        let mut changed = self.vias.clone();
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
