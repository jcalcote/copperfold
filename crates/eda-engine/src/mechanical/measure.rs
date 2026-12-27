//! Closest witnesses on the displayed triangle meshes, in board coordinates.
//! This measures surfaces only. Enclosure is not a clearance guarantee.
use super::{Bounds, Tri, V, bounds};
use std::collections::HashMap;

const EPS: f64 = 1e-9;
pub(super) fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(super) fn at(a: V, u: V, t: f64) -> V {
    std::array::from_fn(|i| a[i] + t * u[i])
}
pub(super) fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn cross([a, b, c]: V, [x, y, z]: V) -> V {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
pub(super) fn normal([a, b, c]: Tri) -> V {
    cross(sub(b, a), sub(c, a))
}
pub(super) fn edges([a, b, c]: Tri) -> [(V, V); 3] {
    [(a, b), (b, c), (c, a)]
}

/// Flood only across shared mesh edges on the seed plane. Comparing against
/// the seed (not each neighbour) avoids following a gently curved surface.
pub fn face(mesh: &[Tri], seed: usize) -> Vec<Tri> {
    let tri = mesh[seed];
    let n = normal(tri);
    let tolerance = 1e-7 * dot(n, n).sqrt();
    let key = |(a, b): (V, V)| {
        let mut pair = [a, b].map(|p| p.map(|v| if v == 0. { 0 } else { v.to_bits() }));
        pair.sort_unstable();
        pair
    };
    let mut adjacent = HashMap::new();
    for (i, &t) in mesh.iter().enumerate() {
        if t.iter().all(|p| dot(sub(*p, tri[0]), n).abs() <= tolerance) {
            for e in edges(t) {
                adjacent.entry(key(e)).or_insert_with(Vec::new).push(i);
            }
        }
    }
    let mut seen = vec![false; mesh.len()];
    let mut stack = vec![seed];
    let mut out = Vec::new();
    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            out.push(mesh[i]);
            for e in edges(mesh[i]) {
                if let Some(ids) = adjacent.remove(&key(e)) {
                    stack.extend(ids)
                }
            }
        }
    }
    out
}

struct Best {
    pair: [V; 2],
    distance: f64,
}
impl Best {
    fn consider(&mut self, a: V, b: V, reverse: bool) {
        let d = sub(a, b);
        let distance = dot(d, d).sqrt();
        let lower = |[a, b]: [V; 2]| (a[2].min(b[2]), a[2].max(b[2]));
        if distance < self.distance - EPS
            || ((distance - self.distance).abs() <= EPS && lower([a, b]) < lower(self.pair))
        {
            self.pair = if reverse { [b, a] } else { [a, b] };
            self.distance = distance;
        }
    }
    fn triangles(&mut self, a: Tri, b: Tri) {
        // Each minimum is vertex/face, edge/edge (including endpoints),
        // or an edge piercing a face. Parallel overlaps have a boundary witness.
        for (t, other, reverse) in [(a, b, false), (b, a, true)] {
            let n = normal(other);
            let nn = dot(n, n);
            let inside = |p| {
                edges(other)
                    .into_iter()
                    .all(|(x, y)| dot(cross(sub(y, x), sub(p, x)), n) >= -1e-12 * nn)
            };
            for (p, q) in edges(t) {
                let u = sub(q, p);
                if nn > 0. {
                    let h = dot(sub(other[0], p), n);
                    let foot = at(p, n, h / nn);
                    if inside(foot) {
                        self.consider(p, foot, reverse)
                    }
                    let f = h / dot(u, n);
                    if (0.0..=1.0).contains(&f) {
                        let hit = at(p, u, f);
                        if inside(hit) {
                            self.consider(hit, hit, reverse)
                        }
                    }
                }
                for (x, y) in edges(other) {
                    let v = sub(y, x);
                    let w = sub(p, x);
                    let vv = dot(v, v);
                    let f = if vv == 0. {
                        0.
                    } else {
                        (dot(w, v) / vv).clamp(0., 1.)
                    };
                    self.consider(p, at(x, v, f), reverse);
                    if !reverse {
                        let axis = cross(u, v);
                        let denom = dot(axis, axis);
                        if denom > 0. {
                            let s = dot(cross(v, w), axis) / denom;
                            let t = dot(cross(u, w), axis) / denom;
                            if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
                                self.consider(at(p, u, s), at(x, v, t), false);
                            }
                        }
                    }
                }
            }
        }
    }
}

struct Tree {
    bbox: Bounds,
    children: Option<Box<[Tree; 2]>>,
    leaf: Vec<Tri>,
}
impl Tree {
    fn build(mesh: &mut [Tri]) -> Self {
        let bbox = bounds(mesh.iter().flatten().copied());
        if mesh.len() <= 6 {
            return Self {
                bbox,
                children: None,
                leaf: mesh.to_vec(),
            };
        }
        let span = sub(bbox[1], bbox[0]);
        let axis = (0..3).max_by(|&a, &b| span[a].total_cmp(&span[b])).unwrap();
        let center = |t: &Tri| t[0][axis] + t[1][axis] + t[2][axis];
        let mid = mesh.len() / 2;
        mesh.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
        let (a, b) = mesh.split_at_mut(mid);
        Self {
            bbox,
            children: Some(Box::new([Self::build(a), Self::build(b)])),
            leaf: vec![],
        }
    }
    fn gap(&self, other: &Self) -> f64 {
        let [a, b] = self.bbox;
        let [c, d] = other.bbox;
        let v = std::array::from_fn(|i| (a[i] - d[i]).max(c[i] - b[i]).max(0.));
        dot(v, v).sqrt()
    }
    fn visit(&self, other: &Self, best: &mut Best) {
        let gap = self.gap(other);
        if gap > best.distance + EPS {
            return;
        }
        let (a, b) = if let Some(children) = &self.children {
            ((&children[0], other), (&children[1], other))
        } else if let Some(children) = &other.children {
            ((self, &children[0]), (self, &children[1]))
        } else {
            for &a in &self.leaf {
                for &b in &other.leaf {
                    best.triangles(a, b)
                }
            }
            return;
        };
        let order = if a.0.gap(a.1) <= b.0.gap(b.1) {
            [a, b]
        } else {
            [b, a]
        };
        for (left, right) in order {
            left.visit(right, best)
        }
    }
}
/// Degenerate triangles may also represent lines (e.g. board perimeter).
pub fn closest(a: &[Tri], b: &[Tri]) -> Option<[V; 2]> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let mut best = Best {
        pair: [[0.; 3]; 2],
        distance: f64::INFINITY,
    };
    Tree::build(&mut a.to_vec()).visit(&Tree::build(&mut b.to_vec()), &mut best);
    best.distance.is_finite().then_some(best.pair)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interiors_crossings_and_lowest_tie() {
        let a = [[0., 0., 0.], [5., 0., 0.], [0., 5., 0.]];
        let b = [[1., 1., 3.], [1., 2., 3.], [2., 1., 3.]];
        let [p, q] = closest(&[a; 8], &[b; 10]).unwrap();
        assert_eq!(sub(q, p), [0., 0., 3.]);
        let edge = [[-1., 2., 2.], [-1., 2., -2.], [-2., 2., 0.]];
        assert_eq!(closest(&[a], &[edge]), Some([[0., 2., 0.], [-1., 2., 0.]]));
        let crossing = edge.map(|[x, y, z]| [x + 2., y, z]);
        let [p, q] = closest(&[a], &[crossing]).unwrap();
        assert_eq!(p, q);
        assert_eq!(p[2], 0.);
        let wall = [[0., 0., 5.], [0., 0., -1.], [0., 5., 1.]];
        let other = wall.map(|[_, y, z]| [2., y, z]);
        assert_eq!(closest(&[wall], &[other]).unwrap()[0][2], -1.);
    }
    #[test]
    fn face_stops_at_bend_and_disconnected_triangle() {
        let a = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
        let mesh = [
            a,
            [a[1], a[2], [1., 1., 0.]],
            [a[1], a[2], [0., 0., 1.]],
            a.map(|[x, y, z]| [x + 2., y, z]),
        ];
        assert_eq!(face(&mesh, 0), mesh[..2]);
    }
}
