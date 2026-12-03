use eda_model::{ElectricalType, Id, Point, ProjectState};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledPin {
    pub component_id: Id,
    pub symbol_pin_id: Id,
    pub number: String,
    pub position: Point,
    pub electrical_type: ElectricalType,
    pub required: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledNet {
    pub names: Vec<String>,
    pub pins: Vec<CompiledPin>,
    pub wired: bool,
    pub drawing_ids: Vec<Id>,
}

struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    fn root(&mut self, n: usize) -> usize {
        if self.parent[n] != n {
            self.parent[n] = self.root(self.parent[n]);
        }
        self.parent[n]
    }
    fn join(&mut self, a: usize, b: usize) {
        let root_a = self.root(a);
        let root_b = self.root(b);
        self.parent[root_b] = root_a;
    }
}

fn rotated(point: Point, rotation: u16) -> Point {
    match rotation {
        90 => Point::new(-point.y, point.x),
        180 => Point::new(-point.x, -point.y),
        270 => Point::new(point.y, -point.x),
        _ => point,
    }
}

pub(crate) fn on_segment(p: Point, a: Point, b: Point) -> bool {
    let cross = (i128::from(p.x) - i128::from(a.x)) * (i128::from(b.y) - i128::from(a.y))
        - (i128::from(p.y) - i128::from(a.y)) * (i128::from(b.x) - i128::from(a.x));
    cross == 0
        && p.x >= a.x.min(b.x)
        && p.x <= a.x.max(b.x)
        && p.y >= a.y.min(b.y)
        && p.y <= a.y.max(b.y)
}

/// Branch dots at electrically joined vertices of orthogonal wires. A crossing
/// without a vertex on either wire has no node in the connectivity graph.
pub fn wire_junctions(wires: &[eda_model::Wire]) -> Vec<(Id, Point)> {
    let mut rows = HashMap::new();
    let mut columns = HashMap::new();
    let mut vertices = std::collections::HashSet::new();
    for wire in wires {
        for &point in &wire.vertices {
            vertices.insert((wire.sheet_id, point));
        }
        for pair in wire.vertices.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.y == b.y {
                rows.entry((wire.sheet_id, a.y))
                    .or_insert_with(Vec::new)
                    .push((a.x.min(b.x), a.x.max(b.x)));
            } else if a.x == b.x {
                columns
                    .entry((wire.sheet_id, a.x))
                    .or_insert_with(Vec::new)
                    .push((a.y.min(b.y), a.y.max(b.y)));
            }
        }
    }
    let rays = |segments: Option<&Vec<(i64, i64)>>, at: i64| {
        let mut left = false;
        let mut right = false;
        for &(lo, hi) in segments.into_iter().flatten() {
            left |= lo < at && at <= hi;
            right |= lo <= at && at < hi;
        }
        u8::from(left) + u8::from(right)
    };
    vertices
        .into_iter()
        .filter(|(sheet, p)| {
            rays(rows.get(&(*sheet, p.y)), p.x) + rays(columns.get(&(*sheet, p.x)), p.y) >= 3
        })
        .collect()
}

pub fn compile(state: &ProjectState) -> Vec<CompiledNet> {
    let mut positions = HashMap::<(Id, Point), usize>::new();
    let mut nodes = Vec::<(Id, Point)>::new();
    let mut add = |sheet_id: Id, point: Point| {
        *positions.entry((sheet_id, point)).or_insert_with(|| {
            let index = nodes.len();
            nodes.push((sheet_id, point));
            index
        })
    };
    let mut pins = Vec::new();
    for component in &state.schematic.components {
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == component.symbol_id)
        {
            for pin in &symbol.pins {
                let local = rotated(pin.position, component.rotation);
                let point = Point::new(
                    component.position.x + local.x,
                    component.position.y + local.y,
                );
                let node = add(component.sheet_id, point);
                pins.push((
                    node,
                    CompiledPin {
                        component_id: component.id,
                        symbol_pin_id: pin.id,
                        number: pin.number.clone(),
                        position: point,
                        electrical_type: pin.electrical_type,
                        required: pin.required,
                    },
                ));
            }
        }
    }
    for wire in &state.schematic.wires {
        for point in &wire.vertices {
            add(wire.sheet_id, *point);
        }
    }
    for junction in &state.schematic.junctions {
        add(junction.sheet_id, junction.position);
    }
    let mut labels = Vec::new();
    for label in &state.schematic.labels {
        labels.push((
            add(label.sheet_id, label.position),
            label.sheet_id,
            label.name.clone(),
            label.id,
        ));
    }
    let mut groups = DisjointSet::new(nodes.len());
    for wire in &state.schematic.wires {
        for pair in wire.vertices.windows(2) {
            let mut hits = nodes
                .iter()
                .enumerate()
                .filter_map(|(index, (sheet, point))| {
                    (*sheet == wire.sheet_id && on_segment(*point, pair[0], pair[1]))
                        .then_some(index)
                });
            if let Some(first) = hits.next() {
                for next in hits {
                    groups.join(first, next);
                }
            }
        }
    }
    let mut name_anchor = HashMap::<(Id, String), usize>::new();
    for (node, sheet, name, _) in &labels {
        if let Some(first) = name_anchor.insert((*sheet, name.to_lowercase()), *node) {
            groups.join(first, *node);
        }
    }
    let mut by_root = HashMap::<usize, CompiledNet>::new();
    for (node, pin) in pins {
        by_root.entry(groups.root(node)).or_default().pins.push(pin);
    }
    for (node, _, name, id) in labels {
        let net = by_root.entry(groups.root(node)).or_default();
        net.drawing_ids.push(id);
        if !net.names.contains(&name) {
            net.names.push(name);
        }
    }
    for wire in &state.schematic.wires {
        if let Some(first) = wire
            .vertices
            .first()
            .and_then(|point| positions.get(&(wire.sheet_id, *point)))
        {
            let net = by_root.entry(groups.root(*first)).or_default();
            net.drawing_ids.push(wire.id);
            net.wired = true;
        }
    }
    for j in &state.schematic.junctions {
        let root = groups.root(positions[&(j.sheet_id, j.position)]);
        if let Some(net) = by_root.get_mut(&root) {
            net.drawing_ids.push(j.id);
        }
    }
    let mut nets: Vec<_> = by_root.into_values().collect();
    for net in &mut nets {
        net.drawing_ids.sort_unstable();
        net.names
            .sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
        net.names
            .dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
        net.pins
            .sort_by_key(|pin| (pin.component_id, pin.symbol_pin_id));
    }
    nets.sort_by_key(|net| {
        net.pins
            .first()
            .map(|pin| (pin.component_id, pin.symbol_pin_id))
    });
    nets
}

pub fn valid_wire(points: &[Point]) -> bool {
    points.len() >= 2
        && points
            .windows(2)
            .all(|p| p[0] != p[1] && (p[0].x == p[1].x || p[0].y == p[1].y))
}

/// Return the two interior cut ends in the direction of the wire segment.
pub fn cut_ends(a: Point, b: Point, center: Point, half_gap: i64) -> Option<(Point, Point)> {
    if half_gap <= 0 {
        return None;
    }
    let vertical = a.x == b.x;
    if !vertical && a.y != b.y {
        return None;
    }
    let (from, to, at) = if vertical {
        (a.y, b.y, center.y)
    } else {
        (a.x, b.x, center.x)
    };
    let low = at.checked_sub(half_gap)?;
    let high = at.checked_add(half_gap)?;
    if low <= from.min(to) || high >= from.max(to) {
        return None;
    }
    let point = |v| {
        if vertical {
            Point::new(a.x, v)
        } else {
            Point::new(v, a.y)
        }
    };
    Some(if from < to {
        (point(low), point(high))
    } else {
        (point(high), point(low))
    })
}
