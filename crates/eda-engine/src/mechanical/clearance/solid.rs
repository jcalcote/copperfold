//! Split concave solids into convex cells using their supporting planes.
//! For two cells A,B, clip A×B to the requested vertical slab, then
//! project (a,b) -> a.xy-b.xy. This is a convex polygon. Its vertices
//! come from vertex pairs or an edge of one cell against a vertex of
//! the other at a slab boundary. Keep both witnesses throughout.
use super::super::measure::{at, cross, dot, edges, normal, sub};
use super::*;
const ROUND: f64 = 1e-9;
pub(super) const EPS: f64 = 0.000005;
pub(super) struct Cell {
    points: Vec<V>,
    edges: Vec<(V, V)>,
    bb: Bounds,
}
type Faces = Vec<Vec<V>>;
fn ring(f: &[V]) -> impl Iterator<Item = (V, V)> + '_ {
    f.iter().copied().zip(f.iter().copied().cycle().skip(1))
}
fn near(a: V, b: V) -> bool {
    sub(a, b).iter().all(|x| x.abs() < ROUND)
}
fn unique(points: impl Iterator<Item = V>) -> Vec<V> {
    let mut out = vec![];
    for p in points {
        if !out.iter().any(|&x| near(x, p)) {
            out.push(p)
        }
    }
    out
}
fn center(points: &[V]) -> V {
    std::array::from_fn(|i| points.iter().map(|v| v[i]).sum::<f64>() / points.len() as f64)
}
fn sides([a, b]: Bounds) -> Faces {
    let mut faces = vec![];
    for i in 0..3 {
        for end in [a, b] {
            faces.push(
                [(a, a), (b, a), (b, b), (a, b)]
                    .map(|(u, v)| {
                        let mut p = end;
                        p[(i + 1) % 3] = u[(i + 1) % 3];
                        p[(i + 2) % 3] = v[(i + 2) % 3];
                        p
                    })
                    .to_vec(),
            );
        }
    }
    faces
}
fn cell(f: &Faces) -> Cell {
    let points = unique(f.iter().flatten().copied());
    let bb = bounds(points.iter().copied());
    Cell {
        points,
        bb,
        edges: f.iter().flat_map(|f| ring(f)).collect(),
    }
}
pub(super) fn bounding(bb: Bounds) -> Cell {
    cell(&sides(bb))
}
fn split(faces: Faces, p: V, n: V) -> Option<Vec<Faces>> {
    let distance = |v| dot(sub(v, p), n);
    let spans = |s: f64| faces.iter().flatten().any(|v| distance(*v) * s > ROUND);
    if !spans(1.) || !spans(-1.) {
        return Some(vec![faces]);
    }
    let mut pieces = [vec![], vec![]];
    let mut plane = vec![];
    for face in faces {
        let mut parts = [vec![], vec![]];
        for (a, b) in ring(&face) {
            let da = distance(a);
            let db = distance(b);
            if da.abs() <= ROUND {
                plane.push(a);
                for f in &mut parts {
                    f.push(a)
                }
            } else {
                parts[usize::from(da > 0.)].push(a);
                if db.abs() > ROUND && da.signum() != db.signum() {
                    let x = at(a, sub(b, a), da / (da - db));
                    plane.push(x);
                    for f in &mut parts {
                        f.push(x)
                    }
                }
            }
        }
        for (part, half) in parts.into_iter().zip(&mut pieces) {
            if part.len() >= 3 {
                half.push(part);
            }
        }
    }
    let mut cap = unique(plane.into_iter());
    if cap.len() < 3 {
        return None;
    }
    let c = center(&cap);
    let u = sub(cap[0], c);
    let v = cross(n, u);
    let angle = |&p: &V| dot(sub(p, c), u).atan2(dot(sub(p, c), v));
    cap.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    for part in &mut pieces {
        part.push(cap.clone())
    }
    Some(pieces.into())
}
fn contains(tris: &[Tri], p: V) -> Option<bool> {
    let mut angle = 0.;
    for t in tris {
        let [a, b, c] = t.map(|v| sub(v, p));
        let [x, y, z] = [a, b, c].map(|v| dot(v, v).sqrt());
        angle += 2.
            * dot(a, cross(b, c)).atan2(x * y * z + dot(a, b) * z + dot(b, c) * x + dot(c, a) * y);
    }
    let winding = angle.abs() / (4. * std::f64::consts::PI);
    if winding < 1e-5 {
        Some(false)
    } else if (winding - 1.).abs() < 1e-5 {
        Some(true)
    } else {
        None
    }
}
pub(super) fn cells(tris: &[Tri]) -> Option<Vec<Cell>> {
    if tris.len() > 2048 || tris.is_empty() {
        return None;
    }
    let bb = bounds(tris.iter().flatten().copied());
    let mut pieces = vec![sides(bb)];
    let mut planes = Vec::<(V, V)>::new();
    for &t in tris {
        let n = normal(t);
        let n = n.map(|x| x / dot(n, n).sqrt());
        if !n.iter().all(|x| x.is_finite()) {
            return None;
        }
        if !planes.iter().any(|&(p, d)| {
            (near(d, n) || near(d, n.map(|x| -x)))
                && t.iter().all(|&v| dot(sub(v, p), d).abs() < ROUND)
        }) {
            planes.push((t[0], n));
        }
    }
    if planes.len() > 256 {
        return None;
    }
    let points = unique(tris.iter().flatten().copied());
    // Convex case: skip the arrangement of exterior regions entirely.
    if planes.iter().all(|&(p, n)| {
        [1., -1.]
            .iter()
            .any(|s| points.iter().all(|&v| dot(sub(v, p), n) * s <= ROUND))
    }) && contains(tris, center(&points))?
    {
        return Some(vec![Cell {
            bb,
            points,
            edges: tris.iter().copied().flat_map(edges).collect(),
        }]);
    }
    for (p, n) in planes {
        let mut next = vec![];
        for f in pieces {
            next.extend(split(f, p, n)?);
            if next.len() > 512 {
                return None;
            }
        }
        pieces = next;
    }
    let mut result = vec![];
    for f in pieces {
        let part = cell(&f);
        if contains(tris, center(&part.points))? {
            result.push(part)
        }
    }
    (!result.is_empty()).then_some(result)
}

#[derive(Clone, Copy)]
struct Sample {
    a: V,
    b: V,
    d: V,
}
impl Sample {
    fn new(a: V, b: V) -> Self {
        Self { a, b, d: sub(a, b) }
    }
    fn along(self, end: Self, t: f64) -> Self {
        Self::new(
            at(self.a, sub(end.a, self.a), t),
            at(self.b, sub(end.b, self.b), t),
        )
    }
    fn norm(self) -> f64 {
        self.d[0].hypot(self.d[1])
    }
}
fn area(a: V, b: V) -> f64 {
    cross(a, b)[2]
}
fn hull(mut points: Vec<Sample>) -> Vec<Sample> {
    points.sort_unstable_by(|a, b| a.d[0].total_cmp(&b.d[0]).then(a.d[1].total_cmp(&b.d[1])));
    let mut hull = Vec::<Sample>::new();
    for _ in 0..2 {
        let start = hull.len();
        for &p in &points {
            while hull.len() >= start + 2 {
                let n = hull.len();
                let (a, b) = (hull[n - 2].d, hull[n - 1].d);
                if area(sub(b, a), sub(p.d, a)) > 0. {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        points.reverse();
    }
    hull
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Gap {
    pub distance: f64,
    pub witness: [V; 2],
    pub interior: bool,
    pub within_z: bool,
}
impl Gap {
    pub fn fails(&self, h: f64) -> bool {
        self.within_z && (self.interior || self.distance + EPS < h)
    }
}
pub(super) fn gap(a: &Cell, b: &Cell, v: f64, budget: &mut usize) -> Option<Gap> {
    let count = a.points.len() * b.points.len()
        + a.edges.len() * b.points.len()
        + b.edges.len() * a.points.len();
    if count > 200_000 {
        return None;
    }
    if *budget < count {
        *budget = 0;
        return None;
    }
    *budget -= count;
    let mut samples = vec![];
    let mut closest = None::<Sample>;
    for &x in &a.points {
        for &y in &b.points {
            let t = Sample::new(x, y);
            if closest.is_none_or(|c| t.d[2].abs() < c.d[2].abs()) {
                closest = Some(t)
            }
            if t.d[2].abs() <= v + ROUND {
                samples.push(t)
            }
        }
    }
    let dz = (a.bb[0][2] - b.bb[1][2]).max(b.bb[0][2] - a.bb[1][2]);
    if dz + EPS >= v {
        let c = closest?;
        return Some(Gap {
            distance: c.norm(),
            witness: [c.a, c.b],
            interior: false,
            within_z: false,
        });
    }
    if v.is_finite() {
        for (e, p, reverse) in [(a, b, false), (b, a, true)] {
            for &(x, y) in &e.edges {
                let d = sub(y, x);
                if d[2].abs() <= ROUND {
                    continue;
                }
                for &z in &p.points {
                    for target in [z[2] - v, z[2] + v] {
                        let u = (target - x[2]) / d[2];
                        if (0.0..1.).contains(&u) {
                            let q = at(x, d, u);
                            samples.push(if reverse {
                                Sample::new(z, q)
                            } else {
                                Sample::new(q, z)
                            });
                        }
                    }
                }
            }
        }
    }
    let h = hull(samples);
    if h.len() < 3 {
        return None;
    }
    let mut best = h[0];
    let mut inside = true;
    let mut through = None;
    for (&p, &q) in h.iter().zip(h.iter().cycle().skip(1)) {
        let d = sub(q.d, p.d);
        let len = d[0].hypot(d[1]);
        if len < ROUND {
            continue;
        }
        if area(p.d, q.d) <= EPS * len {
            inside = false
        }
        let t = -(p.d[0] * d[0] + p.d[1] * d[1]) / (len * len);
        let c = p.along(q, t.clamp(0., 1.));
        if c.norm() < best.norm() {
            best = c
        }
        let o = h[0];
        let w = [area(p.d, q.d), area(q.d, o.d), area(o.d, p.d)];
        let sum = w.iter().sum::<f64>();
        if sum > 0. && w.iter().all(|&x| x >= 0.) && w[0] + w[1] > 0. {
            through = Some(o.along(p, w[1] / (w[0] + w[1])).along(q, w[2] / sum));
        }
    }
    if inside {
        best = through?
    }
    Some(Gap {
        distance: best.norm(),
        witness: [best.a, best.b],
        interior: inside,
        within_z: true,
    })
}
