//! Exact paste contacts in doubled native units or doubled plot ticks. All
//! aperture centers, endpoints, radii and half widths lie on this lattice.
use super::{P, Shape};

#[derive(Clone, Copy)]
struct V(i128, i128);
impl From<P> for V {
    fn from(p: P) -> Self {
        Self((p.x * 2.) as i128, (p.y * 2.) as i128)
    }
}
impl std::ops::Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1)
    }
}
impl V {
    fn cross(self, b: Self) -> i128 {
        self.0 * b.1 - self.1 * b.0
    }
    fn dot(self, b: Self) -> i128 {
        self.0 * b.0 + self.1 * b.1
    }
    fn squared(self) -> i128 {
        self.dot(self)
    }
}

// Squared cross products at the native board limit can exceed i128.
fn product(a: i128, b: i128) -> (u128, u128) {
    let (lo, hi) = a.unsigned_abs().carrying_mul(b.unsigned_abs(), 0);
    (hi, lo)
}
fn near(p: V, a: V, b: V, r2: i128) -> bool {
    let line = b - a;
    let along = (p - a).dot(line);
    if along <= 0 {
        return (p - a).squared() <= r2;
    }
    if along >= line.squared() {
        return (p - b).squared() <= r2;
    }
    let area = line.cross(p - a);
    product(area, area) <= product(r2, line.squared())
}
fn intersects(a: V, b: V, c: V, d: V, r2: i128) -> bool {
    let straddles =
        |a: V, b: V, c: V, d: V| (b - a).cross(c - a).signum() * (b - a).cross(d - a).signum() < 0;
    straddles(a, b, c, d) && straddles(c, d, a, b)
        || near(a, c, d, r2)
        || near(b, c, d, r2)
        || near(c, a, b, r2)
        || near(d, a, b, r2)
}

// Each aperture is a point, line or axis-aligned rectangle swept by a disk.
struct Core {
    corners: [V; 4],
    edges: usize,
    radius: i128,
}
impl Core {
    fn new(shape: Shape) -> Self {
        let (a, b, r, edges) = match shape {
            Shape::Oriented(..) => unreachable!(),
            Shape::Circle(p, r) => (p, p, r, 1),
            Shape::Capsule(a, b, r) => (a, b, r, 1),
            Shape::Rect(a, b) => (a, b, 0., 4),
            Shape::RoundedRect(a, b, r) => (a, b, r, 4),
        };
        let radius = (r * 2.) as i128;
        let (mut a, mut b) = (V::from(a), V::from(b));
        let corners = if edges == 1 {
            [a, b, b, b]
        } else {
            b = b - V(radius, radius);
            a = a - V(-radius, -radius);
            [a, V(b.0, a.1), b, V(a.0, b.1)]
        };
        Self {
            corners,
            edges,
            radius,
        }
    }
    fn contains(&self, p: V) -> bool {
        let [a, _, b, _] = self.corners;
        self.edges == 4 && (a.0..=b.0).contains(&p.0) && (a.1..=b.1).contains(&p.1)
    }
    fn edges(&self) -> impl Iterator<Item = (V, V)> + '_ {
        (0..self.edges).map(|i| (self.corners[i], self.corners[(i + 1) % 4]))
    }
}
pub(super) fn touches(a: Shape, b: Shape) -> bool {
    // Oblique corners do not lie on the doubled lattice.
    if matches!(a, Shape::Oriented(..)) || matches!(b, Shape::Oriented(..)) {
        return crate::geometry::separation(a, b) <= 1e-6;
    }
    let (a, b) = (Core::new(a), Core::new(b));
    let r2 = (a.radius + b.radius).pow(2);
    a.contains(b.corners[0])
        || b.contains(a.corners[0])
        || a.edges()
            .any(|(p, q)| b.edges().any(|(r, s)| intersects(p, q, r, s, r2)))
}

pub(super) fn inside(p: P, fill: &[P]) -> bool {
    let p = V::from(p);
    let mut inside = false;
    for i in 0..fill.len() {
        let a = V::from(fill[i]);
        let b = V::from(fill[(i + 1) % fill.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && ((b - a).cross(p - a) > 0) == (b.1 > a.1) {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_tick_tangency_and_positive_gap() {
        for scale in [1., 50_000_000.] {
            let p = |x: f64, y: f64| P {
                x: x * scale,
                y: y * scale,
            };
            let line = Shape::Capsule(p(0., 0.), p(300., 400.), 49.5 * scale);
            let other = |delta| Shape::Capsule(p(50., 235.), p(50., 335.), 51.5 * scale - delta);
            assert!(touches(line, other(0.)));
            assert!(!touches(line, other(0.5)));
        }
    }
}
