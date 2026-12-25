//! Decorative sheet geometry. These coordinates never enter the net graph.
mod raster;
use super::{Point, Rgb};
pub use raster::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
#[derive(
    Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DrawingKind {
    #[default]
    Line,
    Rectangle,
    Ellipse,
    RoundRectangle,
    Circle,
    Polygon,
    Arc,
    Bezier,
    Image,
}
#[derive(
    Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PenStyle {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}
#[derive(
    Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FillStyle {
    #[default]
    Solid,
    Hatch,
    ReverseHatch,
    CrossHatch,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GraphicFill {
    pub style: FillStyle,
    pub color: Rgb,
    pub alpha: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct GraphicStyle {
    pub locked: bool,
    pub border: bool,
    pub alpha: u8,
    pub pen: PenStyle,
    /// Dash and gap in thousandths of the line width, excluding round caps.
    pub dash: [u32; 2],
    /// Fractional part of width_um.
    pub extra_nm: u16,
    pub fill: Option<GraphicFill>,
}
impl Default for GraphicStyle {
    fn default() -> Self {
        Self {
            locked: false,
            border: true,
            alpha: 255,
            pen: PenStyle::Solid,
            dash: [11000, 4000],
            extra_nm: 0,
            fill: None,
        }
    }
}
impl GraphicStyle {
    fn plain(&self) -> bool {
        *self == Self::default()
    }
}
#[derive(
    Default, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SheetGraphic {
    pub kind: DrawingKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Box<SheetImage>>,
    pub start: Point,
    pub end: Point,
    pub width_um: u32,
    pub color: Rgb,
    /// Interior vertices, arc through-point or cubic controls. For a polygon
    /// end is the last independent vertex. The return to start is implicit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Point>,
    #[serde(default, skip_serializing_if = "GraphicStyle::plain")]
    pub style: GraphicStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<i64>,
    /// Retain collapsed source objects without allowing accidental zero-size placements.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
}
impl SheetGraphic {
    pub const MAX_POINTS: usize = 100_000;
    pub fn legacy(&self) -> bool {
        matches!(
            self.kind,
            DrawingKind::Line | DrawingKind::Ellipse | DrawingKind::Rectangle
        ) && self.style.plain()
            && self.controls.is_empty()
            && !self.collapsed
            && self.corner_radius.is_none()
            && (10..=5000).contains(&self.width_um)
    }
    pub fn width_mm(&self) -> f64 {
        self.width_um as f64 * 0.001 + self.style.extra_nm as f64 * 0.000001
    }
    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        std::iter::once(self.start)
            .chain(self.controls.iter().copied())
            .chain(std::iter::once(self.end))
    }
    pub fn point_mut(&mut self, i: usize) -> &mut Point {
        if i == 0 {
            &mut self.start
        } else if i == self.controls.len() + 1 {
            &mut self.end
        } else {
            &mut self.controls[i - 1]
        }
    }
    pub fn set_points(&mut self, p: &[Point]) {
        self.start = p[0];
        self.end = p[p.len() - 1];
        self.controls = p[1..p.len() - 1].to_vec();
    }
    pub fn max_corner(&self) -> i64 {
        (self
            .start
            .x
            .abs_diff(self.end.x)
            .min(self.start.y.abs_diff(self.end.y))
            / 2) as i64
    }
    pub fn three_corners(&self) -> bool {
        let mut other = None;
        self.points()
            .filter(|p| *p != self.start)
            .any(|p| *other.get_or_insert(p) != p)
    }
    pub fn valid(&self) -> bool {
        use DrawingKind::*;
        if self.controls.len() > Self::MAX_POINTS - 2
            || (self.kind == Image) != self.image.is_some()
            || self.style.extra_nm >= 1000
            || !(100..=100_000_000)
                .contains(&(u64::from(self.width_um) * 1000 + u64::from(self.style.extra_nm)))
            || self.style.dash.iter().any(|r| !(100..=1000000).contains(r))
            || self
                .points()
                .any(|p| p.x.unsigned_abs() >= 1 << 40 || p.y.unsigned_abs() >= 1 << 40)
            || (self.kind == RoundRectangle) != self.corner_radius.is_some()
            || self
                .corner_radius
                .is_some_and(|r| r <= 0 || r > self.max_corner())
        {
            return false;
        }
        let a = self.start;
        let b = self.end;
        // Bound generated dash runs, hatch intersections and arc subdivision
        // before accepting a file or a transaction. Use control polygon length
        // as an upper bound for cubic length.
        let span = |a: Point, b: Point| ((a.x - b.x) as f64).hypot((a.y - b.y) as f64);
        let length = match self.kind {
            Circle => span(a, b) * TAU,
            Image | Rectangle | RoundRectangle | Ellipse => span(a, b) * 3.,
            Arc if self.controls.len() == 1 => {
                let Some(s) = Sweep::through(a, self.controls[0], b) else {
                    return false;
                };
                if s.radius > 1e12 {
                    return false;
                }
                let radii = if self.style.fill.is_some() && a != b {
                    2.
                } else {
                    0.
                };
                s.radius * (s.angle.abs() + radii)
            }
            _ => {
                self.points()
                    .zip(self.points().skip(1))
                    .map(|(a, b)| span(a, b))
                    .sum::<f64>()
                    + span(a, b)
            }
        } * 0.00000254;
        let units = length / self.width_mm();
        if length > 100_000.
            || (self.style.border
                && self.style.pen != PenStyle::Solid
                && units > 100_000. * (self.style.dash[1] as f64 / 1000.))
            || (self.style.fill.is_some_and(|f| f.style != FillStyle::Solid) && units > 500_000.)
        {
            return false;
        }
        // Limit adversarial all-to-all crossings before parity subdivision.
        if self.style.fill.is_some() && self.controls.len() > 1024 {
            let mut intervals = Vec::with_capacity(2 * (self.controls.len() + 2));
            for (p, q) in self
                .points()
                .zip(self.points().chain(std::iter::once(a)).skip(1))
            {
                intervals.push((p.x.min(q.x), false));
                intervals.push((p.x.max(q.x), true));
            }
            intervals.sort_unstable();
            let (mut open, mut pairs) = (0usize, 0usize);
            for (_, end) in intervals {
                if end {
                    open -= 1;
                } else {
                    pairs += open;
                    open += 1;
                }
                if pairs > 2_000_000 {
                    return false;
                }
            }
        }
        let collapsed = match self.kind {
            Image => {
                return !self.collapsed
                    && self.controls.is_empty()
                    && a.x < b.x
                    && a.y < b.y
                    && self.style.fill.is_none()
                    && self.style.pen == PenStyle::Solid
                    && self.image.as_ref().is_some_and(|i| i.valid());
            }
            Polygon => return !self.collapsed && self.three_corners(),
            Line => self.points().all(|p| p == a),
            Bezier if self.controls.len() == 2 => self.points().all(|p| p == a),
            Arc if self.controls.len() == 1 => return !self.collapsed,
            Rectangle | Ellipse | RoundRectangle if self.controls.is_empty() => {
                a.x == b.x || a.y == b.y
            }
            Circle if self.controls.is_empty() => a == b,
            _ => return false,
        };
        collapsed == self.collapsed
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    /// Native coordinates, retained at full precision until an edit is applied.
    pub center: [f64; 2],
    pub radius: f64,
    pub start: f64,
    pub angle: f64,
}
impl Sweep {
    pub fn through(a: Point, m: Point, b: Point) -> Option<Self> {
        let (x, y) = ((m.x - a.x) as f64, (m.y - a.y) as f64);
        let (u, v) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let d = 2. * (x * v - y * u);
        let (cx, cy) = if a == b {
            (x / 2., y / 2.)
        } else {
            if d == 0. {
                return None;
            }
            let r = x * x + y * y;
            let t = u * u + v * v;
            ((v * r - y * t) / d, (x * t - u * r) / d)
        };
        let radius = cx.hypot(cy);
        if radius == 0. {
            return None;
        }
        let start = (-cy).atan2(-cx);
        let angle = if a == b {
            -TAU
        } else {
            Self::sweep(start, (v - cy).atan2(u - cx), d > 0.)
        };
        Some(Self {
            center: [a.x as f64 + cx, a.y as f64 + cy],
            radius,
            start,
            angle,
        })
    }
    pub fn sweep(start: f64, end: f64, clockwise: bool) -> f64 {
        let direction = if clockwise { 1. } else { -1. };
        let angle = ((end - start) * direction).rem_euclid(TAU);
        direction * if angle < 1e-12 { TAU } else { angle }
    }
    pub fn center_point(self) -> Point {
        Point::new(self.center[0].round() as i64, self.center[1].round() as i64)
    }
    pub fn point(self, t: f64) -> Point {
        let a = self.start + self.angle * t;
        Point::new(
            (self.center[0] + self.radius * a.cos()).round() as i64,
            (self.center[1] + self.radius * a.sin()).round() as i64,
        )
    }
    pub fn vector(self, q: Point) -> (f64, f64) {
        let x = q.x as f64 - self.center[0];
        let y = q.y as f64 - self.center[1];
        (x.hypot(y), y.atan2(x))
    }
    pub fn apply(self, g: &mut SheetGraphic) {
        g.set_points(&[self.point(0.), self.point(0.5), self.point(1.)]);
    }
}
