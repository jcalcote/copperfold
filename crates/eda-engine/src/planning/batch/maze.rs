//! Bounded, octilinear A* with real stack transitions. Candidate generation
//! is deliberately conservative. The trial engine remains the final authority.
use super::Request;
use crate::{
    Coordinate, RouteLeg, checks,
    geometry::{self, Copper, P, Shape},
    planning::{Index, Proposal},
};
use eda_model::{Id, Layer, Point, ProjectState, RuleSettings, Unit, stack::native_um as u};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

struct Region {
    mask: u64,
    ring: Vec<P>,
    track: bool,
    via: bool,
}
struct Transition {
    mask: u64,
    diameter: i64,
    returns: Option<(i64, Vec<Point>)>,
}
struct Plane {
    layer: Layer,
    rules: RuleSettings,
    width: i64,
    angle: Option<u16>,
    valid: bool,
    references: Vec<(Layer, Id)>,
    isolation: i64,
}
pub(super) struct Map<'a> {
    s: &'a ProjectState,
    net: Id,
    reserve: i64,
    index: Index,
    outline: Vec<P>,
    regions: Vec<Region>,
    planes: Vec<Plane>,
    transitions: HashMap<(usize, usize), Transition>,
    radius: i64,
    pub(super) bias: super::global::Bias<'a>,
}
fn ring(v: &[Point]) -> Vec<P> {
    v.iter().copied().map(P::from).collect()
}
impl<'a> Map<'a> {
    pub(super) fn new(s: &'a ProjectState, net: Id, layers: &[Layer], req: &Request) -> Self {
        Self::with_fallback(s, net, layers, req, None)
    }
    pub(super) fn with_fallback(
        s: &'a ProjectState,
        net: Id,
        layers: &[Layer],
        req: &Request,
        fallback: Option<u32>,
    ) -> Self {
        let b = &s.pcb.board;
        let mut copper = geometry::copper(s);
        for h in geometry::bore_obstacles(s, checks::constraints(s).drill_copper_clearance) {
            copper.push(Copper {
                object_id: h.id,
                layers: b.mask(),
                net_id: None,
                clearance: h.required,
                shape: h.shape,
                drill: None,
            });
        }
        let mut regions = vec![];
        for f in &b.fixed_copper {
            if f.net_id != Some(net) {
                regions.push(Region {
                    mask: f.bit(),
                    ring: ring(&f.vertices),
                    track: true,
                    via: true,
                })
            }
        }
        for f in &b.pours.polygons {
            if f.zone == eda_model::pcb::Zone::Keepout {
                regions.push(Region {
                    mask: f.layer.bit(),
                    ring: ring(&f.outline),
                    track: true,
                    via: true,
                })
            }
        }
        for k in crate::keepout::placed(s) {
            regions.push(Region {
                mask: k.layers,
                ring: ring(&k.contour),
                track: k.rules.tracks,
                via: k.rules.vias,
            })
        }
        for o in b.primitives.iter().filter(|o| o.keepout()) {
            for r in crate::keepout::areas(o) {
                regions.push(Region {
                    mask: b.expand(o.layers()),
                    ring: r.into_iter().map(|[x, y]| P { x, y }).collect(),
                    track: o.restrictions[0],
                    via: o.restrictions[1],
                })
            }
        }
        let power = req.power.iter().find(|r| r.net == net);
        let timed: Vec<_> = b
            .timing
            .paths
            .iter()
            .filter(|t| super::electrical::includes(s, t, net))
            .collect();
        let planes: Vec<_> = layers
            .iter()
            .map(|&layer| {
                let rules = checks::physical::settings(s, net, layer.bit());
                let mut valid = true;
                let mut references = vec![];
                let mut specified = None;
                let mut isolation = 0;
                for path in &timed {
                    if path.parallel_um.is_some() {
                        isolation = isolation.max(path.proximity_um.map(u).unwrap_or_default());
                    }
                    if path.profile.is_empty() {
                        continue;
                    }
                    let Some(profile) = b
                        .timing
                        .profiles
                        .iter()
                        .find(|p| p.name == path.profile && p.layer == layer)
                    else {
                        valid = false;
                        continue;
                    };
                    if let Some(w) = profile.width_um {
                        valid &= specified.is_none_or(|v| v == u(w));
                        specified = Some(u(w));
                    }
                    if let Some(r) = profile.reference.zip(profile.reference_net) {
                        references.push(r)
                    }
                }
                let minimum = rules
                    .default_track_width
                    .max(power.map_or(0, |v| u(v.width_um)));
                let implicit = rules.default_track_width == 0
                    && rules.preferred_track_width.unwrap_or_default() == 0;
                let width = specified.unwrap_or_else(|| {
                    if implicit && let Some(w) = fallback {
                        u(w).max(minimum)
                    } else {
                        crate::planning::route_width(&rules).max(minimum)
                    }
                });
                valid &= width >= minimum && rules.maximum_track_width.is_none_or(|v| width <= v);
                Plane {
                    layer,
                    width,
                    valid,
                    references,
                    isolation,
                    rules,
                    angle: b
                        .routing
                        .planning
                        .directions
                        .iter()
                        .find(|(l, _)| *l == layer)
                        .map(|t| t.1),
                }
            })
            .collect();
        let mut transitions = HashMap::new();
        for (i, p) in planes.iter().enumerate() {
            for (j, q) in planes.iter().enumerate() {
                if i == j || !p.valid || !q.valid || timed.iter().any(|p| p.max_vias == Some(0)) {
                    continue;
                }
                let span = b.transition(p.layer, q.layer);
                let mask = b.expand(span);
                let rules = checks::physical::via_settings(s, net, span);
                if checks::physical::construction_allowed(
                    &s.pcb,
                    span,
                    b.via_type(span).is_some_and(|v| v.micro),
                ) && let Ok((diameter, drill)) =
                    checks::via::size(&rules, p.width, checks::via::SizeMode::Preferred)
                    && checks::via::validate_span(s, span, &rules, diameter, drill).is_ok()
                {
                    if power.is_some_and(|v| v.via_ma < v.load_ma || drill < u(v.min_drill_um)) {
                        continue;
                    }
                    let returns = timed
                        .iter()
                        .filter_map(|t| t.return_um)
                        .min()
                        .map(|radius| {
                            let fill = crate::pours::fill(s);
                            let contacts = s
                                .pcb
                                .vias
                                .iter()
                                .filter(|via| {
                                    !p.references.is_empty()
                                        && !q.references.is_empty()
                                        && p.references.iter().chain(&q.references).all(
                                            |&(l, n)| {
                                                via.net_id == n
                                                    && fill.iter().any(|island| {
                                                        island.net == n
                                                            && island.bit == l.bit()
                                                            && island.contacts.contains(&via.id)
                                                    })
                                            },
                                        )
                                })
                                .map(|via| via.position)
                                .collect();
                            (u(radius), contacts)
                        });
                    transitions.insert(
                        (i, j),
                        Transition {
                            mask,
                            diameter,
                            returns,
                        },
                    );
                }
            }
        }
        let radius = b
            .routing
            .rules
            .iter()
            .filter_map(|r| r.clearance.map(u))
            .chain(copper.iter().map(|c| c.clearance))
            .max()
            .unwrap_or(0);
        Self {
            s,
            net,
            reserve: 0,
            index: Index::new(copper),
            outline: ring(&b.outline),
            regions,
            planes,
            transitions,
            radius,
            bias: Default::default(),
        }
    }
    fn clear(&self, i: usize, a: Point, b: Point, target: Option<usize>) -> bool {
        self.edge(i, a, b, target, |_| {}).is_some()
    }
    fn edge(
        &self,
        i: usize,
        a: Point,
        b: Point,
        target: Option<usize>,
        mut hit: impl FnMut(usize),
    ) -> Option<f64> {
        let p = &self.planes[i];
        if !p.valid {
            return None;
        }
        let via = target.is_some();
        let (mask, shape) = if let Some(j) = target {
            let tr = self.transitions.get(&(i, j))?;
            if let Some((radius, contacts)) = &tr.returns
                && !contacts
                    .iter()
                    .any(|q| ((a.x - q.x) as f64).hypot((a.y - q.y) as f64) <= *radius as f64)
            {
                return None;
            }
            (tr.mask, Shape::Circle(a.into(), tr.diameter as f64 / 2.))
        } else {
            (
                p.layer.bit(),
                Shape::Capsule(a.into(), b.into(), p.width as f64 / 2.),
            )
        };
        if !via
            && p.references
                .iter()
                .any(|&(l, n)| n == self.net || !crate::pours::covers(self.s, l.bit(), n, shape))
        {
            return None;
        }
        let gap = p.rules.copper_clearance;
        let (inside, edge) = geometry::board_distance(shape, &self.outline);
        if !inside || edge < p.rules.board_edge_clearance as f64 {
            return None;
        }
        for r in &self.regions {
            if r.mask & mask == 0 || !(if via { r.via } else { r.track }) {
                continue;
            }
            let (inside, d) = geometry::board_distance(shape, &r.ring);
            if inside || d <= (gap + self.reserve) as f64 {
                return None;
            }
        }
        let c = Copper {
            object_id: Id::nil(),
            net_id: Some(self.net),
            layers: mask,
            shape,
            drill: None,
            clearance: gap,
        };
        let mut cost = 0.0_f64;
        let mut nearest = f64::INFINITY;
        for k in self.index.query(
            &c,
            self.radius
                .max(p.isolation)
                .max(gap + if self.bias.polish { u(750) } else { 0 })
                .max(p.rules.drill_copper_clearance),
        ) {
            let other = &self.index.copper[k];
            if c.net_id == other.net_id && !via {
                continue;
            }
            let d = geometry::separation(shape, other.shape);
            let limit = checks::physical::between(&self.s.pcb, &c, other, gap.max(other.clearance));
            if d <= 0. || d < limit as f64 {
                if let Some(&(owner, price)) =
                    self.bias.movable.and_then(|m| m.get(&other.object_id))
                {
                    hit(owner);
                    cost = cost.max(price);
                    continue;
                }
                return None;
            }
            nearest = nearest.min(d - limit as f64);
        }
        // Proximity is a soft preference. The measured parallel length,
        // not an arbitrary all-direction keepout, determines final legality.
        if p.isolation > 0 && nearest < p.isolation as f64 {
            cost += f64::from(self.s.pcb.board.routing.planning.costs.congestion) * 5.
        }
        Some(cost + self.bias.price(p.layer, b, nearest))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Node {
    x: i32,
    y: i32,
    plane: usize,
    dir: u8,
    vias: u8,
}
const STEPS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
fn tails(a: Point, b: Point, ortho: bool) -> [Vec<Point>; 2] {
    let (x, y) = (b.x - a.x, b.y - a.y);
    let d = x.abs().min(y.abs());
    let (dx, dy) = if ortho {
        (x, 0)
    } else {
        (d * x.signum(), d * y.signum())
    };
    [
        Point::new(a.x + dx, a.y + dy),
        Point::new(b.x - dx, b.y - dy),
    ]
    .map(|m| {
        let mut v = vec![a, m, b];
        v.dedup();
        v
    })
}
fn compact(v: &mut Vec<Point>) {
    let mut out: Vec<Point> = vec![];
    for q in v.drain(..) {
        while out.len() > 1 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            if ((b.x - a.x).signum(), (b.y - a.y).signum())
                != ((q.x - b.x).signum(), (q.y - b.y).signum())
            {
                break;
            }
            out.pop();
        }
        if out.last() != Some(&q) {
            out.push(q)
        }
    }
    *v = out
}
// Replace square corners by a legal 45-degree miter. Leave both end
// points and at least half of each adjacent run in place.
fn recorner(v: &mut Vec<Point>, pitch: i64, clear: impl Fn(Point, Point) -> bool) {
    let mut out = vec![v[0]];
    for w in v.windows(3) {
        let [a, b, c] = [w[0], w[1], w[2]];
        let (x, y) = (a.x - b.x, a.y - b.y);
        let (dx, dy) = (c.x - b.x, c.y - b.y);
        if (x.signum() * dx.signum() + y.signum() * dy.signum()) == 0 {
            let d = pitch
                .min(x.abs().max(y.abs()) / 2)
                .min(dx.abs().max(dy.abs()) / 2);
            let p = Point::new(b.x + x.signum() * d, b.y + y.signum() * d);
            let q = Point::new(b.x + dx.signum() * d, b.y + dy.signum() * d);
            if d > 0 && clear(p, q) {
                out.extend([p, q]);
                continue;
            }
        }
        out.push(b);
    }
    out.push(*v.last().unwrap());
    *v = out;
    compact(v);
}

fn finish(map: &Map<'_>, mut paths: Vec<(usize, Vec<Point>)>, req: &Request) -> Proposal {
    let mut legs = vec![];
    for (i, v) in &mut paths {
        let p = &map.planes[*i];
        compact(v);
        if req.cleanup {
            let mut a = 0;
            while a + 2 < v.len() {
                for j in (a + 2..v.len()).rev() {
                    let left = v[a];
                    let right = v[j];
                    let best = tails(left, right, req.orthogonal())
                        .into_iter()
                        .find(|path| {
                            path.len() < j - a + 1
                                && path.windows(2).all(|w| map.clear(*i, w[0], w[1], None))
                        });
                    if let Some(best) = best {
                        v.splice(a..=j, best);
                        break;
                    }
                }
                a += 1
            }
            compact(v);
            if map.bias.polish && !req.orthogonal() {
                recorner(v, u(req.grid_um), |a, b| map.clear(*i, a, b, None));
            }
        }
        legs.push(RouteLeg {
            layer: p.layer,
            width: Some(p.width.to_string()),
            via: None,
            vertices: v
                .iter()
                .map(|q| Coordinate {
                    x: q.x.to_string(),
                    y: q.y.to_string(),
                    unit: Unit::Native,
                })
                .collect(),
        })
    }
    Proposal {
        net_id: map.net,
        width: legs[0].width.clone().unwrap(),
        width_unit: Unit::Native,
        legs,
        guided: false,
        replace: vec![],
    }
}
impl Map<'_> {
    pub(super) fn search(
        &mut self,
        ends: [super::Terminal; 2],
        reserve: usize,
        req: &Request,
        live: &mut impl FnMut() -> bool,
    ) -> Result<Proposal, String> {
        let map = self;
        let s = map.s;
        let layers: Vec<_> = map.planes.iter().map(|p| p.layer).collect();
        map.reserve = reserve.min(5) as i64 * u(750);
        let [start, end] = ends;
        let a = start.position;
        let b = end.position;
        let max_vias = s
            .pcb
            .board
            .timing
            .paths
            .iter()
            .filter(|t| super::electrical::includes(s, t, map.net))
            .filter_map(|p| p.max_vias)
            .map(|limit| {
                limit.saturating_sub(s.pcb.vias.iter().filter(|v| v.net_id==map.net).count() as u32)
            })
            .fold(u32::from(req.max_vias), u32::min) as u8;
        let step = u(req.grid_um);
        let at = |n: Node| Point::new(a.x + i64::from(n.x) * step, a.y + i64::from(n.y) * step);
        let cost = &s.pcb.board.routing.planning.costs;
        let ortho = req.orthogonal();
        let length = |d: i64| d as f64 * 0.00254 * f64::from(cost.length.max(1));
        let estimate = |q: Point| {
            let x = (b.x - q.x).abs();
            let y = (b.y - q.y).abs();
            length(x.max(y)) + length(x.min(y)) * if ortho { 1. } else { 0.414214 }
        };
        let mut queue = BinaryHeap::new();
        let mut dist = HashMap::new();
        let mut prev = HashMap::new();
        for (plane, l) in layers.iter().enumerate() {
            if l.bit() & start.layers != 0 {
                let n = Node {
                    x: 0,
                    y: 0,
                    plane,
                    dir: 9,
                    vias: 0,
                };
                queue.push(Reverse((0, 0, n)));
                dist.insert(n, 0u64);
            }
        }
        let mut visited = 0;
        let mut edges = HashMap::new();
        while let Some(Reverse((_, g, n))) = queue.pop() {
            if dist[&n] != g {
                continue;
            }
            if visited % 128 == 0 && !live() {
                return Err("Cancelled".into());
            }
            visited += 1;
            if visited > req.max_nodes {
                return Err("Search budget exhausted".into());
            }
            let pos = at(n);
            let i = n.plane;
            let p = &map.planes[i];
            if end.layers & p.layer.bit() != 0
                && (pos.x - b.x).abs().max((pos.y - b.y).abs()) <= step * 2
                && let Some(tail) = tails(pos, b, ortho)
                    .into_iter()
                    .find(|t| t.windows(2).all(|w| map.clear(i, w[0], w[1], None)))
            {
                let mut nodes = vec![n];
                while let Some(&prior) = prev.get(nodes.last().unwrap()) {
                    nodes.push(prior)
                }
                nodes.reverse();
                let mut paths: Vec<(usize, Vec<Point>)> = vec![];
                for k in nodes {
                    if paths.last().is_none_or(|v| v.0 != k.plane) {
                        paths.push((k.plane, vec![]))
                    }
                    paths.last_mut().unwrap().1.push(at(k));
                }
                paths.last_mut().unwrap().1.extend_from_slice(&tail[1..]);
                if paths.iter().all(|p| p.1.len() >= 2) {
                    return Ok(finish(map, paths, req));
                }
            }
            let mut push = |next: Node, d: f64| {
                let value = g.saturating_add((d as u64).max(1));
                if dist.get(&next).is_none_or(|&v| value < v) {
                    prev.insert(next, n);
                    dist.insert(next, value);
                    queue.push(Reverse((
                        value.saturating_add(
                            (estimate(at(next))
                                * if map.bias.movable.is_some() {
                                    1.85
                                } else {
                                    1.12
                                }) as u64,
                        ),
                        value,
                        next,
                    )))
                }
            };
            for (dir, (dx, dy)) in STEPS.into_iter().enumerate() {
                if ortho && dir % 2 != 0 {
                    continue;
                }
                let turn = dir.abs_diff(n.dir as usize);
                if n.dir < 8 && turn.min(8 - turn) > if ortho { 2 } else { 1 } {
                    continue;
                }
                let next = Node {
                    x: n.x + dx,
                    y: n.y + dy,
                    dir: dir as u8,
                    ..n
                };
                let Some(extra) = *edges
                    .entry((n.x, n.y, i, dir))
                    .or_insert_with(|| map.edge(i, pos, at(next), None, |_| {}))
                else {
                    continue;
                };
                let angle = (dir % 4) as f64 * 45.;
                let wrong = p
                    .angle
                    .map_or(0., |h| (angle - f64::from(h)).to_radians().sin().abs());
                let bend = if n.dir < 8 && turn != 0 { cost.bend } else { 0 };
                push(
                    next,
                    (if dir % 2 == 0 {
                        1.
                    } else {
                        std::f64::consts::SQRT_2
                    }) * (length(step)
                        + f64::from(req.grid_um) * wrong * f64::from(cost.wrong_way))
                        + f64::from(bend)
                        + extra,
                );
            }
            if n.dir < 8 && n.vias < max_vias {
                for j in 0..layers.len() {
                    if j != i
                        && let Some(extra) = map.edge(i, pos, pos, Some(j), |_| {})
                    {
                        let penalty = if req.avoid_vias() { 5. } else { 1. };
                        push(
                            Node {
                                plane: j,
                                dir: 8,
                                vias: n.vias + 1,
                                ..n
                            },
                            penalty * f64::from(cost.via.max(1)) + extra,
                        )
                    }
                }
            }
        }
        Err("No accessible path on enabled layers".into())
    }
}

impl Map<'_> {
    /// Probe every contact layer. A sample is one free escape direction or one
    /// available lane across a section perpendicular to the direct connection.
    pub(super) fn survey(
        &self,
        ends: [super::Terminal; 2],
        step: i64,
        mut sample: impl FnMut(Layer, Point, u8),
    ) -> usize {
        let [a, b] = ends.map(|t| t.position);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let span = dx.abs().max(dy.abs()).max(1);
        let count = (span / u(1000)).clamp(1, 512);
        let mut exits = [0; 2];
        for (i, p) in self.planes.iter().enumerate() {
            let pitch = (p.width + p.rules.copper_clearance).max(step);
            for (j, t) in ends.iter().enumerate() {
                if t.layers & p.layer.bit() == 0 {
                    continue;
                }
                let z = t.position;
                exits[j] += STEPS
                    .iter()
                    .filter(|&&(x, y)| {
                        self.clear(
                            i,
                            z,
                            Point::new(z.x + i64::from(x) * pitch, z.y + i64::from(y) * pitch),
                            None,
                        )
                    })
                    .count();
            }
            for k in 0..=count {
                let q = Point::new(a.x + dx * k / count, a.y + dy * k / count);
                let lanes = (-2..=2)
                    .filter(|&lane| {
                        let x = q.x - (dy as f64 / span as f64 * (lane * pitch) as f64) as i64;
                        let y = q.y + (dx as f64 / span as f64 * (lane * pitch) as f64) as i64;
                        self.clear(i, Point::new(x, y), Point::new(x, y), None)
                    })
                    .count();
                sample(p.layer, q, lanes as u8);
            }
        }
        exits[0].min(exits[1])
    }
    /// Recheck the *finished* geometry, including shortcuts, tails and vias,
    /// so that only obstacles on this particular path are candidates for rip-up.
    pub(super) fn blockers(&self, p: &Proposal) -> Option<Vec<usize>> {
        let mut owners = vec![];
        let mut hit = |owner| owners.push(owner);
        let plane = |layer| self.planes.iter().position(|l| l.layer == layer);
        for (j, leg) in p.legs.iter().enumerate() {
            let i = plane(leg.layer)?;
            for w in leg.vertices.windows(2) {
                self.edge(
                    i,
                    w[0].to_native().ok()?,
                    w[1].to_native().ok()?,
                    None,
                    &mut hit,
                )?;
            }
            if let Some(next) = p.legs.get(j + 1) {
                let q = leg.vertices.last()?.to_native().ok()?;
                self.edge(i, q, q, Some(plane(next.layer)?), &mut hit)?;
            }
        }
        owners.sort_unstable();
        owners.dedup();
        Some(owners)
    }
}

impl Map<'_> {
    pub(super) fn conflict_points(&self, p: &Proposal) -> Vec<(Layer, Point)> {
        let mut points = vec![];
        for (j, leg) in p.legs.iter().enumerate() {
            let plane = |layer| self.planes.iter().position(|l| l.layer == layer).unwrap();
            let i = plane(leg.layer);
            for w in leg.vertices.windows(2) {
                let a = w[0].to_native().unwrap();
                let b = w[1].to_native().unwrap();
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let n = (dx.abs().max(dy.abs()) / u(500)).clamp(1, 4096);
                let mut prev = a;
                for k in 1..=n {
                    let q = Point::new(a.x + k * dx / n, a.y + k * dy / n);
                    self.edge(i, prev, q, None, |_| points.push((leg.layer, q)));
                    prev = q;
                }
            }
            if let Some(next) = p.legs.get(j + 1) {
                let q = leg.vertices.last().unwrap().to_native().unwrap();
                self.edge(i, q, q, Some(plane(next.layer)), |_| {
                    points.extend([(leg.layer, q), (next.layer, q)])
                });
            }
        }
        points
    }
    pub(super) fn quality(&self, p: &Proposal) -> f64 {
        let cost = &self.s.pcb.board.routing.planning.costs;
        let mut score = p.legs.len().saturating_sub(1) as f64 * f64::from(cost.via);
        for leg in &p.legs {
            let i = self
                .planes
                .iter()
                .position(|l| l.layer == leg.layer)
                .unwrap();
            score += leg.vertices.len().saturating_sub(2) as f64 * f64::from(cost.bend);
            for w in leg.vertices.windows(3) {
                let a = w[0].to_native().unwrap();
                let b = w[1].to_native().unwrap();
                let c = w[2].to_native().unwrap();
                if (a.x - b.x).signum() * (c.x - b.x).signum()
                    + (a.y - b.y).signum() * (c.y - b.y).signum()
                    >= 0
                {
                    score += 2. * f64::from(cost.bend);
                }
            }
            for w in leg.vertices.windows(2) {
                let a = w[0].to_native().unwrap();
                let b = w[1].to_native().unwrap();
                let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
                let wrong = self.planes[i].angle.map_or(0., |angle| {
                    let a = f64::from(angle).to_radians();
                    (dx * a.sin() - dy * a.cos()).abs()
                });
                score += 0.00254
                    * (dx.hypot(dy) * f64::from(cost.length.max(1))
                        + wrong * f64::from(cost.wrong_way));
                score += self.edge(i, a, b, None, |_| {}).unwrap_or(f64::INFINITY);
            }
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorner_respects_blockage_and_endpoints() {
        let a = Point::new(0, 0);
        let b = Point::new(20, 0);
        let c = Point::new(20, 10);
        let mut v = vec![a, b, c];
        recorner(&mut v, 8, |_, _| false);
        assert_eq!(v, [a, b, c]);
        recorner(&mut v, 8, |_, _| true);
        assert_eq!(v, [a, Point::new(15, 0), Point::new(20, 5), c]);
    }
}
