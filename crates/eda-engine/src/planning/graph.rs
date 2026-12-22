use crate::{
    geometry::{self, Copper, Shape},
    pours,
};
use eda_model::{Id, Net, Point, ProjectState, planning::Topology};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize)]
pub struct Terminal {
    pub id: Id,
    pub position: Point,
    pub layers: u64,
    pub group: usize,
    pub pad: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Connection {
    pub start: Terminal,
    pub end: Terminal,
    pub explicit: bool,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Graph {
    pub terminals: Vec<Terminal>,
    pub connections: Vec<Connection>,
    pub groups: usize,
}

pub(super) fn shapes(s: &ProjectState) -> Vec<Copper> {
    let mut c = geometry::copper(s);
    c.extend(geometry::fixed_terminals(s));
    c
}
fn distance(a: Terminal, b: Terminal) -> i128 {
    let (x, y) = (
        a.position.x as i128 - b.position.x as i128,
        a.position.y as i128 - b.position.y as i128,
    );
    x * x + y * y
}
impl Graph {
    pub fn build(s: &ProjectState, n: &Net) -> Self {
        Self::from_shapes(s, n, &shapes(s))
    }
    pub(super) fn from_shapes(s: &ProjectState, n: &Net, all: &[Copper]) -> Self {
        let members: Vec<_> = all.iter().filter(|a| a.net_id == Some(n.id)).collect();
        let groups = pours::groups(s, &members);
        let mut g = Self {
            groups: groups.iter().collect::<HashSet<_>>().len(),
            ..Default::default()
        };
        let pads: HashSet<_> = n.member_pad_ids.iter().copied().collect();
        let mut seen = HashMap::<_, usize>::new();
        let mut add = |t: Terminal| {
            let i = *seen
                .entry((t.id, t.position.x, t.position.y, t.group))
                .or_insert_with(|| {
                    g.terminals.push(t);
                    g.terminals.len() - 1
                });
            g.terminals[i].layers |= t.layers;
        };
        for (a, group) in members.into_iter().zip(groups) {
            let pad = pads.contains(&a.object_id);
            let t = Terminal {
                id: a.object_id,
                position: a.shape.center(),
                layers: a.layers,
                group,
                pad,
            };
            if let Shape::Capsule(x, y, _) = a.shape
                && !pad
            {
                for p in [x, y] {
                    let position = Point::new(p.x.round() as i64, p.y.round() as i64);
                    add(Terminal { position, ..t });
                }
            } else {
                add(t);
            }
        }
        if g.groups <= 1 {
            return g;
        }
        let intent = s
            .pcb
            .board
            .routing
            .planning
            .nets
            .get(&n.id)
            .cloned()
            .unwrap_or_default();
        let mut by_id = HashMap::new();
        for t in g.terminals.iter().filter(|t| t.pad) {
            by_id.entry(t.id).or_insert(*t);
        }
        let mut ordered = Vec::new();
        for id in intent.order.iter().chain(&n.member_pad_ids) {
            if let Some(t) = by_id.remove(id) {
                ordered.push(t)
            }
        }
        let mut desired = intent.from_to.clone();
        desired.extend(super::topology::edges(&ordered, &intent));
        let mut parent: Vec<_> = (0..g
            .terminals
            .iter()
            .map(|t| t.group + 1)
            .max()
            .unwrap_or_default())
            .collect();
        for [a, b] in desired {
            let pad = |id| ordered.iter().find(|t| t.id == id).copied();
            if let (Some(start), Some(end)) = (pad(a), pad(b)) {
                let (left, right) = (parent[start.group], parent[end.group]);
                if left != right {
                    g.connections.push(Connection {
                        start,
                        end,
                        explicit: intent.from_to.contains(&[a, b]),
                    });
                    for v in &mut parent {
                        if *v == right {
                            *v = left
                        }
                    }
                }
            }
        }
        // Prim over physical groups contracted by mandatory connections. Keep exact endpoints.
        let Some(first) = g.terminals.first() else {
            return g;
        };
        let mut reached = HashSet::from([parent[first.group]]);
        let mut best = vec![None; g.terminals.len()];
        let mut current = parent[first.group];
        loop {
            for a in g.terminals.iter().filter(|a| parent[a.group] == current) {
                for (i, &b) in g.terminals.iter().enumerate() {
                    if reached.contains(&parent[b.group]) {
                        continue;
                    }
                    let mut weighted = *a;
                    let mut other = b;
                    match intent.topology {
                        Topology::Horizontal => {
                            weighted.position.y *= 5;
                            other.position.y *= 5;
                        }
                        Topology::Vertical => {
                            weighted.position.x *= 5;
                            other.position.x *= 5;
                        }
                        _ => {}
                    }
                    let d = distance(weighted, other);
                    if best[i].is_none_or(|(old, _)| d < old) {
                        best[i] = Some((d, *a))
                    }
                }
            }
            let next = g
                .terminals
                .iter()
                .enumerate()
                .filter(|(_, b)| !reached.contains(&parent[b.group]))
                .filter_map(|(i, &b)| best[i].map(|(d, a)| (d, a, b)))
                .min_by_key(|t| t.0);
            let Some((_, start, end)) = next else { break };
            g.connections.push(Connection {
                start,
                end,
                explicit: false,
            });
            current = parent[end.group];
            reached.insert(current);
        }
        g
    }
}
pub fn ratsnest(s: &ProjectState) -> Vec<(Id, Point, Point)> {
    let all = shapes(s);
    let mut lines = vec![];
    for n in &s.pcb.nets {
        for c in Graph::from_shapes(s, n, &all).connections {
            lines.push((n.id, c.start.position, c.end.position))
        }
    }
    lines
}
