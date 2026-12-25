//! Optional Un-Routed Net contact quality. This is deliberately independent
//! of island connectivity: an alternate route cannot repair a grazing joint.
mod strokes;
use super::{finding, located};
use crate::geometry::{Copper, P, Shape, closest, inside_polygon, separation};
use eda_model::{Finding, Id, Point, ProjectState};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

// Floating point guard, in native units (well below one grid unit).
const EPS: f64 = 1e-5;
fn distance(a: P, b: P) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
fn at(c: P, r: f64, angle: f64) -> P {
    P {
        x: c.x + r * angle.cos(),
        y: c.y + r * angle.sin(),
    }
}
fn offset(p: P, d: P, t: f64) -> P {
    P {
        x: p.x + t * d.x,
        y: p.y + t * d.y,
    }
}
fn delta(a: P, b: P) -> P {
    P {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}
fn normal(d: P) -> P {
    P { x: -d.y, y: d.x }
}
fn cross(a: P, b: P) -> f64 {
    a.x * b.y - a.y * b.x
}

#[derive(Clone, Copy)]
enum Curve {
    Line(P, P),
    Arc(P, f64, f64, f64),
}
use Curve::*;
impl Curve {
    fn ends(self) -> [P; 2] {
        match self {
            Line(a, b) => [a, b],
            Arc(c, r, start, sweep) => [at(c, r, start), at(c, r, start + sweep)],
        }
    }
    fn gap(self, p: P) -> f64 {
        match self {
            Line(a, b) => distance(p, closest(p, a, b)),
            Arc(c, r, start, sweep) => {
                let angle = (p.y - c.y).atan2(p.x - c.x);
                if ((angle - start) * sweep.signum()).rem_euclid(TAU) <= sweep.abs() {
                    (distance(c, p) - r).abs()
                } else {
                    let [a, b] = self.ends();
                    distance(a, p).min(distance(b, p))
                }
            }
        }
    }
    // Intersect the supporting lines and circles analytically, then clip
    // to both finite paths. Endpoints cover collinear and coincident spans.
    fn crossing(self, other: Self, accept: impl Fn(P) -> bool) -> Option<P> {
        let candidates = match (self, other) {
            (Line(a, b), Line(c, d)) => {
                let (u, v) = (delta(b, a), delta(d, c));
                let k = cross(u, v);
                if k == 0. {
                    return None;
                }
                [offset(a, u, cross(delta(c, a), v) / k); 2]
            }
            (Line(a, b), Arc(c, r, ..)) | (Arc(c, r, ..), Line(a, b)) => {
                let u = delta(b, a);
                let len = distance(a, b);
                if len == 0. {
                    return None;
                }
                let foot = offset(c, normal(u), -cross(u, delta(c, a)) / (len * len));
                let h = distance(c, foot);
                if h > r + EPS {
                    return None;
                }
                let t = ((r - h).max(0.) * (r + h)).sqrt() / len;
                [offset(foot, u, t), offset(foot, u, -t)]
            }
            (Arc(a, r, ..), Arc(b, s, ..)) => {
                let len = distance(a, b);
                if len == 0. || len > r + s + EPS || len + EPS < (r - s).abs() {
                    return None;
                }
                let x = ((r - s) * (r + s) / len + len) / 2.;
                let u = delta(b, a);
                let foot = offset(a, u, x / len);
                let t = ((r - x) * (r + x)).max(0.).sqrt() / len;
                [offset(foot, normal(u), t), offset(foot, normal(u), -t)]
            }
        };
        candidates
            .into_iter()
            .find(|&p| self.gap(p) <= EPS && other.gap(p) <= EPS && accept(p))
    }
    fn stroke(self, w: f64) -> Vec<Self> {
        if w == 0. {
            return vec![self];
        }
        let [a, b] = self.ends();
        let mut edges = vec![Arc(a, w, 0., TAU), Arc(b, w, 0., TAU)];
        match self {
            Line(..) if a != b => {
                let n = normal(delta(b, a));
                for d in [-w, w] {
                    let t = d / distance(a, b);
                    edges.push(Line(offset(a, n, t), offset(b, n, t)));
                }
            }
            Arc(c, r, start, sweep) => {
                for radius in [r - w, r + w] {
                    if radius > 0. {
                        edges.push(Arc(c, radius, start, sweep));
                    }
                }
            }
            _ => (),
        }
        edges
    }
}

fn boundary(s: Shape) -> Vec<Curve> {
    match s {
        Shape::Oriented(a, b, r, t) => {
            let rot = |p: P| p.around(s.midpoint(), t);
            boundary(Shape::RoundedRect(a, b, r))
                .into_iter()
                .map(|curve| match curve {
                    Line(a, b) => Line(rot(a), rot(b)),
                    Arc(c, r, start, sweep) => Arc(rot(c), r, start + t.to_radians(), sweep),
                })
                .collect()
        }
        Shape::Circle(c, r) => vec![Arc(c, r, 0., TAU)],
        Shape::Capsule(a, b, r) => Line(a, b).stroke(r),
        Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
            let r = if let Shape::RoundedRect(_, _, r) = s {
                r
            } else {
                0.
            };
            let mut edges = vec![];
            for x in [a.x, b.x] {
                edges.push(Line(P { x, y: a.y + r }, P { x, y: b.y - r }));
            }
            for y in [a.y, b.y] {
                edges.push(Line(P { x: a.x + r, y }, P { x: b.x - r, y }));
            }
            if r > 0. {
                for x in [a.x + r, b.x - r] {
                    for y in [a.y + r, b.y - r] {
                        edges.push(Arc(P { x, y }, r, 0., TAU));
                    }
                }
            }
            edges
        }
    }
}
fn in_bore(s: Shape, p: P) -> bool {
    match s {
        Shape::Circle(c, r) => distance(c, p) < r - EPS,
        Shape::Capsule(a, b, r) => Line(a, b).gap(p) < r - EPS,
        _ => false,
    }
}
enum Area {
    Path(Curve, f64),
    Land(Shape),
    Fill(Vec<Vec<P>>),
}
impl Area {
    fn contains(&self, p: P) -> bool {
        match self {
            Self::Path(path, w) => path.gap(p) <= w + EPS,
            Self::Land(shape) => separation(Shape::Circle(p, 0.), *shape) <= EPS,
            Self::Fill(rings) => {
                inside_polygon(p, &rings[0]) && !rings[1..].iter().any(|r| inside_polygon(p, r))
                    || ring_edges(rings).any(|e| e.gap(p) <= EPS)
            }
        }
    }
    fn edges(&self) -> Vec<Curve> {
        match self {
            Self::Path(path, w) => path.stroke(*w),
            Self::Land(shape) => boundary(*shape),
            Self::Fill(rings) => ring_edges(rings).collect(),
        }
    }
}
fn ring_edges(rings: &[Vec<P>]) -> impl Iterator<Item = Curve> + '_ {
    rings.iter().flat_map(|r| {
        r.iter()
            .zip(r.iter().cycle().skip(1))
            .map(|(&a, &b)| Line(a, b))
    })
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Route,
    Via,
    Pad,
    Pour,
}
use Kind::*;
struct Part {
    id: Id,
    net: Id,
    layers: u64,
    kind: Kind,
    area: Area,
    center: P,
    bore: Option<Shape>,
    thermal: Option<std::sync::Arc<HashSet<Id>>>,
    edges: Vec<Curve>,
    lo: P,
    hi: P,
}
impl Part {
    fn new(c: &Copper, kind: Kind, area: Area, bore: Option<Shape>) -> Self {
        let mut edges = area.edges();
        let mut lo = P {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut hi = P {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        for &edge in &edges {
            let [a, b] = match edge {
                Arc(p, r, ..) => [
                    P {
                        x: p.x - r,
                        y: p.y - r,
                    },
                    P {
                        x: p.x + r,
                        y: p.y + r,
                    },
                ],
                Line(a, b) => [a, b],
            };
            lo.x = lo.x.min(a.x.min(b.x));
            lo.y = lo.y.min(a.y.min(b.y));
            hi.x = hi.x.max(a.x.max(b.x));
            hi.y = hi.y.max(a.y.max(b.y));
        }
        if let Some(hole) = bore {
            edges.extend(boundary(hole));
        }
        Self {
            id: c.object_id,
            net: c.net_id.unwrap(),
            layers: c.layers,
            kind,
            area,
            center: c.shape.center().into(),
            bore,
            thermal: None,
            edges,
            lo,
            hi,
        }
    }
    fn possible(&self, p: P) -> bool {
        p.x >= self.lo.x - EPS
            && p.x <= self.hi.x + EPS
            && p.y >= self.lo.y - EPS
            && p.y <= self.hi.y + EPS
    }
    fn covers(&self, path: Curve) -> bool {
        path.ends().into_iter().any(|p| self.area.contains(p))
            || self
                .edges
                .iter()
                .any(|&e| e.crossing(path, |p| self.area.contains(p)).is_some())
    }
    fn sound(&self, b: &Self) -> bool {
        if let Area::Path(path, _) = self.area {
            if let Area::Path(other, _) = b.area {
                return path.ends().into_iter().any(|p| other.gap(p) <= EPS)
                    || other.ends().into_iter().any(|p| path.gap(p) <= EPS)
                    || path.crossing(other, |_| true).is_some();
            }
            return b.covers(path);
        }
        b.area.contains(self.center) || b.kind == Via && self.area.contains(b.center)
    }
    // A witness lies on a boundary intersection or a contained boundary
    // component. Include drill and plated slot rims, excluding open interiors.
    fn contact(&self, b: &Self) -> Option<P> {
        self.overlap(b, |_| true)
    }
    fn contains(&self, p: P) -> bool {
        self.possible(p) && !self.bore.is_some_and(|h| in_bore(h, p)) && self.area.contains(p)
    }
    fn overlap(&self, b: &Self, within: impl Fn(P) -> bool) -> Option<P> {
        let accepts = |p| self.contains(p) && b.contains(p) && within(p);
        self.edges
            .iter()
            .chain(&b.edges)
            .flat_map(|e| e.ends())
            .find(|&p| accepts(p))
            .or_else(|| {
                self.edges
                    .iter()
                    .find_map(|&a| b.edges.iter().find_map(|&e| a.crossing(e, accepts)))
            })
    }
}

struct Joint {
    a: usize,
    b: usize,
    at: P,
    why: &'static str,
    sound: u64,
    layers: u64,
}

impl Joint {
    // A stacked land, native arc endpoint, pad extension or split
    // termination can have several pieces at the same joint. Propagate
    // quality only through physical triple overlap, never by ID alone.
    fn same_patch(&self, other: &Self, parts: &[Part]) -> bool {
        let (common, x, y) = if self.a == other.a {
            (self.a, self.b, other.b)
        } else if self.b == other.b {
            (self.b, self.a, other.a)
        } else {
            return false;
        };
        let (common, x, y) = (&parts[common], &parts[x], &parts[y]);
        if common.kind == Route
            && x.kind == Route
            && !matches!(x.area, Area::Path(Arc(..), _))
            && !matches!(y.area, Area::Path(Arc(..), _))
        {
            return false;
        }
        x.overlap(y, |p| common.contains(p)).is_some()
            || common.overlap(x, |p| y.contains(p)).is_some()
            || common.overlap(y, |p| x.contains(p)).is_some()
    }
}

pub(super) fn check(
    s: &ProjectState,
    shapes: &[Copper],
    vias: &HashSet<Id>,
    out: &mut Vec<Finding>,
) {
    let art = crate::artwork::placed(s);
    let pads: HashSet<_> = s.pcb.terminal_pad_ids().collect();
    let bores: HashMap<_, _> = shapes
        .iter()
        .filter_map(|c| {
            let (p, r) = c.drill?;
            Some((c.object_id, art.bore(c.object_id, p, r)))
        })
        .collect();
    let mut parts = Vec::new();
    let mut lands = HashMap::new();
    let arcs: HashMap<_, _> = s
        .pcb
        .board
        .primitives
        .iter()
        .filter_map(|o| {
            let geometry = o.arc_geometry()?;
            let path = o.path();
            Some((o.id, (geometry, [*path.first()?, *path.last()?])))
        })
        .collect();
    let mut seen = HashSet::new();
    for c in shapes.iter().filter(|c| c.net_id.is_some()) {
        let id = c.object_id;
        let (kind, area) = if pads.contains(&id) || vias.contains(&id) {
            lands.insert(id, c);
            (
                if pads.contains(&id) { Pad } else { Via },
                Area::Land(c.shape),
            )
        } else if let Shape::Capsule(a, b, w) = c.shape {
            if let Some(&((center, r, start, sweep), ends)) = arcs.get(&id) {
                if !seen.insert(id) {
                    continue;
                }
                // A three-point import may round the circle center. Keep
                // exact native end caps, but never test interior chord nodes.
                let arc = Arc(center.into(), r, start, sweep);
                for q in ends.map(P::from) {
                    if arc.gap(q) > EPS {
                        parts.push(Part::new(c, Route, Area::Path(Line(q, q), w), None));
                    }
                }
                (Route, Area::Path(arc, w))
            } else {
                (Route, Area::Path(Line(a, b), w))
            }
        } else {
            continue;
        };
        parts.push(Part::new(c, kind, area, bores.get(&id).copied()));
    }
    for ext in crate::artwork::extensions(s, &shapes.iter().collect::<Vec<_>>()) {
        if let Some(&land) = lands.get(&ext.pad) {
            let mut p = Part::new(
                land,
                Pad,
                Area::Fill(vec![ext.ring]),
                bores.get(&ext.pad).copied(),
            );
            p.layers = ext.bit;
            parts.push(p);
        }
    }
    for island in crate::pours::fill(s).iter() {
        let c = Copper {
            object_id: island.polygon,
            net_id: Some(island.net),
            layers: island.bit,
            clearance: 0,
            shape: Shape::Circle(Point::default().into(), 0.),
            drill: None,
        };
        let mut p = Part::new(&c, Pour, Area::Fill(island.outline()), None);
        p.thermal = Some(island.thermal.clone());
        parts.push(p);
    }
    // Sweep by net and horizontal extent. Merge all primitives of an
    // authored object pair on each foil before emitting one diagnostic.
    parts.sort_by(|a, b| a.net.cmp(&b.net).then(a.lo.x.total_cmp(&b.lo.x)));
    let mut runs = strokes::Strokes::new(&parts);
    let mut hits = HashMap::new();
    for (i, a) in parts.iter().enumerate() {
        for (j, b) in parts.iter().enumerate().skip(i + 1) {
            if b.net != a.net || b.lo.x > a.hi.x + EPS {
                break;
            }
            if a.layers & b.layers == 0 || a.lo.y > b.hi.y + EPS || b.lo.y > a.hi.y + EPS {
                continue;
            }
            let (i, a, j, b) = if (a.kind, a.id) > (b.kind, b.id) {
                (j, b, i, a)
            } else {
                (i, a, j, b)
            };
            runs.observe(i, a, j, b);
            if a.id == b.id {
                continue;
            }
            let why = match (a.kind, b.kind) {
                (Route, Route) => "track or arc center paths miss",
                (Route, Via) => "track or arc center path misses via",
                (Route, Pad) => "track or arc center path misses pad",
                (Via, Pad) => "via center misses pad",
                (Via, Via) => "neither via center reaches the other via",
                (Route, Pour) => "pour misses track or arc center path",
                (Via | Pad, Pour) if !b.thermal.as_ref().unwrap().contains(&a.id) => {
                    "direct pour misses pad or via center"
                }
                _ => continue,
            };
            let Some(point) = a.contact(b) else {
                continue;
            };
            let ids = [a.id.min(b.id), a.id.max(b.id)];
            let layers = a.layers & b.layers;
            hits.entry(ids).or_insert_with(Vec::new).push(Joint {
                a: i,
                b: j,
                layers,
                at: point,
                why,
                sound: if a.sound(b) { layers } else { 0 },
            });
        }
    }
    let layers = s.pcb.board.layers();
    for (ids, mut joints) in hits {
        for joint in &mut joints {
            if joint.sound == 0 && runs.continuous(&parts, joint.a, joint.b) {
                joint.sound = joint.layers;
            }
        }
        let mut queue: Vec<_> = joints
            .iter()
            .enumerate()
            .filter_map(|(i, j)| (j.sound != 0).then_some(i))
            .collect();
        while let Some(i) = queue.pop() {
            for j in 0..joints.len() {
                let shared = joints[i].sound & joints[j].layers & !joints[j].sound;
                if shared != 0 && joints[i].same_patch(&joints[j], &parts) {
                    joints[j].sound |= shared;
                    queue.push(j);
                }
            }
        }
        let Some((layer, joint)) = joints.iter().find_map(|joint| {
            let layer = layers
                .iter()
                .find(|l| l.bit() & joint.layers & !joint.sound != 0)?;
            Some((*layer, joint))
        }) else {
            continue;
        };
        let Some(net) = s.pcb.nets.iter().find(|n| n.id == parts[joint.a].net) else {
            continue;
        };
        let (p, why) = (joint.at, joint.why);
        let mut hit = located(
            finding(
                "DRC_INCOMPLETE_CONNECTION",
                s.pcb.id,
                ids.to_vec(),
                format!(
                    "net {} · poor contact on {} · {why}",
                    net.name,
                    s.pcb.board.title(layer)
                ),
            ),
            Point::new(p.x.round() as i64, p.y.round() as i64),
        );
        hit.foil = Some(layer);
        out.push(hit);
    }
}
