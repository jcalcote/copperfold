//! Work in native coordinates in f64, rounding only the final corners.
use super::*;

fn point(x: f64, y: f64) -> Point {
    Point::new(x.round() as i64, y.round() as i64)
}
fn vector(a: Point, b: Point) -> (f64, f64) {
    ((b.x - a.x) as f64, (b.y - a.y) as f64)
}
fn angle(a: Point, b: Point) -> f64 {
    let (x, y) = vector(a, b);
    y.atan2(x).to_degrees()
}

pub(super) fn center(v: &[Point]) -> Point {
    let mid = |axis: fn(&Point) -> i64| {
        (v.iter().map(axis).min().unwrap() + v.iter().map(axis).max().unwrap()) / 2
    };
    Point::new(mid(|p| p.x), mid(|p| p.y))
}

pub(super) fn translate(v: &mut [Point], a: Point, b: Point) {
    for p in v {
        p.x += b.x - a.x;
        p.y += b.y - a.y;
    }
}

#[derive(Clone, Copy)]
pub(in super::super) struct Dimensions {
    pub center: Point,
    pub width: i64,
    pub height: i64,
    pub degrees: f64,
    clockwise: bool,
}
impl Dimensions {
    pub fn read(v: &[Point]) -> Self {
        let (x, y) = vector(v[0], v[1]);
        let (u, w) = vector(v[0], v[3]);
        Self {
            center: center(v),
            width: x.hypot(y).round() as i64,
            height: u.hypot(w).round() as i64,
            degrees: angle(v[0], v[1]),
            clockwise: x * w < y * u,
        }
    }
    pub fn corners(self) -> Vec<Point> {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let half = self.width as f64 / 2.;
        let high = self.height as f64 / if self.clockwise { -2. } else { 2. };
        [(-half, -high), (half, -high), (half, high), (-half, high)]
            .map(|(x, y)| {
                point(
                    self.center.x as f64 + x * cos - y * sin,
                    self.center.y as f64 + x * sin + y * cos,
                )
            })
            .to_vec()
    }
}

// Project the cursor diagonal onto one side. The other displacement is
// its perpendicular complement, leaving the far corner exactly in place.
pub(in super::super) fn resize(v: &mut [Point], i: usize, at: Point) {
    let far = v[(i + 2) % 4];
    let (x, y) = vector(far, v[(i + 1) % 4]);
    let (u, w) = vector(far, at);
    let t = (x * u + y * w) / (x * x + y * y);
    let p = point(x * t, y * t);
    v[i] = at;
    v[(i + 1) % 4] = Point::new(far.x + p.x, far.y + p.y);
    v[(i + 3) % 4] = Point::new(at.x - p.x, at.y - p.y);
}

// The stored short sides can have slightly different slopes after rounding.
// Derive both new corners from one common normal to the retained edge.
pub(in super::super) fn slide_fill(v: &mut [Point], i: usize, at: Point) {
    let a = v[(i + 3) % 4];
    let b = v[(i + 2) % 4];
    let (x, y) = vector(a, b);
    let (u, w) = vector(a, at);
    let scale = (x * w - y * u) / (x * x + y * y);
    let delta = point(-y * scale, x * scale);
    v[i] = Point::new(a.x + delta.x, a.y + delta.y);
    v[(i + 1) % 4] = Point::new(b.x + delta.x, b.y + delta.y);
}

// Intersect the parallel through the pointer with each neighboring side.
// A straight vertex has no unique intersection, so move it by the normal.
pub(in super::super) fn slide(v: &mut [Point], i: usize, at: Point) {
    let n = v.len();
    let j = (i + 1) % n;
    let (x, y) = vector(v[i], v[j]);
    for (k, other) in [(i, (i + n - 1) % n), (j, (j + 1) % n)] {
        let (u, w) = vector(v[k], v[other]);
        let (dx, dy) = vector(v[k], at);
        let det = x * w - y * u;
        let cross = x * dy - y * dx;
        let (tx, ty) = if det == 0. {
            let scale = cross / (x * x + y * y);
            (-y * scale, x * scale)
        } else {
            (u * cross / det, w * cross / det)
        };
        v[k] = point(v[k].x as f64 + tx, v[k].y as f64 + ty);
    }
}

impl Drag {
    pub(super) fn preview(&self, at: Point) -> FixedCopper {
        let mut result = self.old.clone();
        let v = &mut result.vertices;
        let fill = result.kind == CopperKind::Fill;
        match self.handle {
            Handle::Body | Handle::Rotate => {
                let pivot = center(v);
                let mut degrees = self.degrees;
                if matches!(self.handle, Handle::Rotate) {
                    degrees += angle(pivot, at) - angle(pivot, self.anchor);
                }
                if fill && degrees != 0. {
                    let mut d = Dimensions::read(v);
                    d.degrees += degrees;
                    *v = d.corners();
                }
                for p in v.iter_mut() {
                    let mut q = if fill {
                        *p
                    } else {
                        let (x, y) = vector(pivot, *p);
                        let (s, c) = degrees.to_radians().sin_cos();
                        point(
                            pivot.x as f64 + x * c - y * s,
                            pivot.y as f64 + x * s + y * c,
                        )
                    };
                    if self.flip_x {
                        q.x = 2 * pivot.x - q.x;
                    }
                    if self.flip_y {
                        q.y = 2 * pivot.y - q.y;
                    }
                    *p = q;
                }
                if matches!(self.handle, Handle::Body) {
                    translate(v, self.anchor, at);
                }
            }
            Handle::Vertex(i) if fill => resize(v, i, at),
            Handle::Vertex(i) => v[i] = at,
            Handle::Insert(i) => v.insert(i + 1, at),
            Handle::Edge(i) if fill => slide_fill(v, i, at),
            Handle::Edge(i) => slide(v, i, at),
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fill() -> FixedCopper {
        FixedCopper {
            id: Id::new_v4(),
            net_id: Some(Id::new_v4()),
            kind: CopperKind::Fill,
            layer: Layer::TopCopper,
            locked: false,
            vertices: FixedCopper::rectangle(
                Point::new(1000000, 2000000),
                Point::new(6000000, 3000000),
            ),
        }
    }
    #[test]
    fn rotated_numeric_and_graphical_fill_agree_and_preserve_far_corner() {
        let mut f = fill();
        let mut d = Dimensions::read(&f.vertices);
        let pivot = d.center;
        d.degrees = 30.001;
        f.vertices = d.corners();
        assert!(f.valid_geometry());
        assert_eq!(center(&f.vertices), pivot);
        assert!((Dimensions::read(&f.vertices).degrees - 30.001).abs() < 0.0001);
        let mut motion = Drag {
            old: f.clone(),
            anchor: pivot,
            handle: Handle::Body,
            copy: true,
            degrees: 90.,
            flip_x: false,
            flip_y: false,
        };
        let copy = motion.preview(pivot);
        assert_eq!(copy.net_id, f.net_id);
        assert!(copy.valid_geometry());
        assert!((Dimensions::read(&copy.vertices).degrees - 120.001).abs() < 0.0001);
        for i in 0..4 {
            motion.handle = Handle::Vertex(i);
            let at = Point::new(f.vertices[i].x + 100000, f.vertices[i].y + 120000);
            let edited = motion.preview(at);
            assert_eq!(edited.vertices[i], at);
            assert_eq!(edited.vertices[(i + 2) % 4], f.vertices[(i + 2) % 4]);
            assert!(edited.valid_geometry());
            motion.handle = Handle::Edge(i);
            let edited = motion.preview(at);
            assert_eq!(edited.vertices[(i + 2) % 4], f.vertices[(i + 2) % 4]);
            assert!(edited.valid_geometry());
        }
    }
    #[test]
    fn rotated_bridge_edge_resizes_without_magnifying_native_roundoff() {
        let mm = |x: f64, y: f64| point(x / 0.00000254, y / 0.00000254);
        let mut f = fill();
        let mut d = Dimensions::read(&FixedCopper::rectangle(mm(3., 11.5), mm(8., 12.5)));
        for degrees in [30., 30.001, 45., 60., 123.456] {
            d.degrees = degrees;
            for i in 0..4 {
                for at in [mm(5.7, 10.6), mm(2., 15.), mm(32., 21.)] {
                    f.vertices = d.corners();
                    slide_fill(&mut f.vertices, i, at);
                    assert!(f.valid_geometry());
                    for j in [(i + 2) % 4, (i + 3) % 4] {
                        assert_eq!(f.vertices[j], d.corners()[j]);
                    }
                }
            }
        }
    }
    #[test]
    fn slide_and_split_are_distinct_and_mirror_keeps_notch() {
        let mut f = fill();
        f.kind = CopperKind::Region;
        f.vertices = vec![
            Point::new(0, 0),
            Point::new(20, 0),
            Point::new(15, 5),
            Point::new(5, 5),
        ];
        slide(&mut f.vertices, 0, Point::new(7, 2));
        assert_eq!(f.vertices[0..2], [Point::new(2, 2), Point::new(18, 2)]);
        let mut motion = Drag {
            old: f,
            anchor: Point::default(),
            handle: Handle::Insert(0),
            copy: false,
            degrees: 0.,
            flip_x: false,
            flip_y: false,
        };
        motion.old = motion.preview(Point::new(7, 3));
        assert!(motion.old.valid_geometry());
        assert_eq!(motion.old.vertices.len(), 5);
        motion.handle = Handle::Body;
        motion.flip_x = true;
        assert_eq!(
            motion.preview(Point::default()).vertices[1],
            Point::new(13, 3)
        );
    }
}
