//! Sheet graphics. Point lists use fractions of the object's bounding frame.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Graphic {
    pub points: Vec<XY>,
    pub ink: [u8; 3],
    pub fill: [u8; 3],
    pub filled: bool,
    pub width: f64,
    pub start: f64,
    pub sweep: f64,
    pub png: String,
    pub quarter: u8,
    pub flip: bool,
    pub stretch: bool,
}
impl Default for Graphic {
    fn default() -> Self {
        Self {
            points: vec![],
            ink: [25, 51, 79],
            fill: [190, 218, 235],
            filled: false,
            width: 0.25,
            start: 0.,
            sweep: 90.,
            png: String::new(),
            quarter: 0,
            flip: false,
            stretch: false,
        }
    }
}
impl Graphic {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub(super) fn valid(&self) -> bool {
        self.points.len() <= 4096
            && self.points.iter().flatten().all(|x| (0.0..=1.).contains(x))
            && (0.01..=10.).contains(&self.width)
            && self.start.is_finite()
            && self.start.abs() <= 360.
            && self.sweep.abs() <= 360.
            && self.quarter < 4
            && self.png.len() <= 6_000_000
    }
    pub(super) fn check_picture(&self) -> Result<()> {
        check_image(&STANDARD.decode(&self.png)?)
    }
    pub fn aspect(&self) -> Option<f64> {
        let header = STANDARD.decode(self.png.get(..32)?).ok()?;
        let [w, h] = [16, 20].map(|i| {
            header
                .get(i..i + 4)
                .and_then(|bytes| bytes.try_into().ok())
                .map(u32::from_be_bytes)
        });
        let (w, h) = (f64::from(w?), f64::from(h?));
        if !(1.0..=2048.).contains(&w) || !(1.0..=2048.).contains(&h) {
            return None;
        }
        Some(if self.quarter.is_multiple_of(2) {
            w / h
        } else {
            h / w
        })
    }
    pub fn embed(&mut self, bytes: &[u8]) -> Result<()> {
        check_image(bytes)?;
        self.png = STANDARD.encode(bytes);
        Ok(())
    }
}
fn check_image(bytes: &[u8]) -> Result<()> {
    ensure!(bytes.len() <= 4_000_000, "Compressed picture exceeds 4 MB");
    ensure!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() >= 24,
        "Invalid PNG"
    );
    for &size in bytes[16..24].as_chunks::<4>().0 {
        ensure!(
            (1..=2048).contains(&u32::from_be_bytes(size)),
            "Picture exceeds 2048 px"
        );
    }
    resvg::tiny_skia::Pixmap::decode_png(bytes)?;
    Ok(())
}
// Adjacent edges may share only their common endpoint. Non-adjacent
// edges must not intersect, including tangencies or collinear overlap.
fn simple_polygon(points: &[XY]) -> bool {
    let n = points.len();
    if !(3..=4096).contains(&n) {
        return false;
    }
    let side = |a: XY, b: XY, p: XY| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let separated = |a, b, c, d| {
        let (x, y) = (side(a, b, c), side(a, b, d));
        x.min(y) > 1e-9 || x.max(y) < -1e-9
    };
    for i in 0..n {
        let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
        if a == b
            || (side(a, b, c).abs() < 1e-9
                && (a[0] - b[0]) * (c[0] - b[0]) + (a[1] - b[1]) * (c[1] - b[1]) >= 0.)
        {
            return false;
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (points[j], points[(j + 1) % n]);
            if (0..2).any(|k| a[k].max(b[k]) < c[k].min(d[k]) || c[k].max(d[k]) < a[k].min(b[k])) {
                continue;
            }
            if !separated(a, b, c, d) && !separated(c, d, a, b) {
                return false;
            }
        }
    }
    true
}

impl Object {
    /// Store a counterclockwise arc, swapping ends if the middle point
    /// lies on the clockwise route from the first to the last point.
    pub fn arc_through([a, b, c]: [XY; 3]) -> Option<Self> {
        let delta = |p: XY| [p[0] - a[0], p[1] - a[1]];
        let ([u, v], [x, y]) = (delta(b), delta(c));
        let det = 2. * (u * y - v * x);
        if det.abs() < 1e-9 {
            return None;
        }
        let (l, m) = (u * u + v * v, x * x + y * y);
        let center = [a[0] + (l * y - m * v) / det, a[1] + (u * m - x * l) / det];
        let (start, end) = if det < 0. { (a, c) } else { (c, a) };
        Self::graphic_from(Kind::Arc, &[center, start, end])
    }

    pub fn graphic_points(&self) -> Vec<XY> {
        let [x, y] = self.at;
        let [w, h] = self.size;
        match self.kind {
            Kind::Rectangle => vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]],
            Kind::Circle | Kind::Arc => {
                let g = &self.graphic;
                let (start, sweep) = if self.kind == Kind::Circle {
                    (0., 360.)
                } else {
                    (g.start, g.sweep)
                };
                (0..=96)
                    .map(|i| {
                        let a = (start + sweep * i as f64 / 96.).to_radians();
                        [x + w * (1. + a.cos()) / 2., y + h * (1. - a.sin()) / 2.]
                    })
                    .collect()
            }
            _ => self
                .graphic
                .points
                .iter()
                .map(|[u, v]| [x + u * w, y + v * h])
                .collect(),
        }
    }
    pub fn graphic_from(k: Kind, points: &[XY]) -> Option<Self> {
        let [a, b, ..] = points else { return None };
        if !points.iter().flatten().all(|n| n.is_finite()) {
            return None;
        }
        let mut o = Self::new(k, *a);
        let g = &mut o.graphic;
        if matches!(k, Kind::Circle | Kind::Arc) {
            let r = (b[0] - a[0]).hypot(b[1] - a[1]);
            if r < 0.5 {
                return None;
            }
            o.at = a.map(|v| v - r);
            o.size = [2. * r; 2];
            if k == Kind::Arc {
                let angle = |p: XY| (a[1] - p[1]).atan2(p[0] - a[0]).to_degrees();
                if points.get(2) == Some(a) {
                    return None;
                }
                g.start = angle(*b);
                g.sweep = (angle(*points.get(2)?) - g.start).rem_euclid(360.);
                if g.sweep < 0.01 {
                    return None;
                }
            }
        } else {
            for i in 0..2 {
                let min = points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
                let max = points
                    .iter()
                    .map(|p| p[i])
                    .fold(f64::NEG_INFINITY, f64::max);
                o.at[i] = min;
                o.size[i] = (max - min).max(1.);
            }
            if matches!(k, Kind::Line | Kind::Region) {
                if a == b || (k == Kind::Region && !simple_polygon(points)) {
                    return None;
                }
                g.points = points
                    .iter()
                    .map(|p| std::array::from_fn(|i| (p[i] - o.at[i]) / o.size[i]))
                    .collect();
                g.filled = k == Kind::Region;
            } else if a[0] == b[0] || a[1] == b[1] {
                return None;
            }
        }
        o.size.iter().all(|v| *v <= 3000.).then_some(o)
    }
    pub fn transform_graphic(&mut self, mirror: bool) {
        if !self.kind.graphical() {
            return;
        }
        let g = &mut self.graphic;
        for p in &mut g.points {
            *p = if mirror {
                [1. - p[0], p[1]]
            } else {
                [p[1], 1. - p[0]]
            };
        }
        if mirror {
            g.start = (180. - g.start - g.sweep).rem_euclid(360.);
            g.flip = !g.flip;
            g.quarter = (4 - g.quarter) % 4;
        } else {
            g.start = (g.start + 90.).rem_euclid(360.);
            g.quarter = (g.quarter + 1) % 4;
            let d = (self.size[0] - self.size[1]) / 2.;
            self.at = [self.at[0] + d, self.at[1] - d];
            self.size.swap(0, 1);
        }
    }
}
pub(super) fn draw(p: &mut Page, o: &Object) -> Result<()> {
    let g = &o.graphic;
    let [x, y] = o.at;
    let [w, h] = o.size;
    let ink = rgb(g.ink);
    let color = rgb(g.fill);
    let fill = if g.filled { color.as_str() } else { "none" };
    match o.kind {
        Kind::Picture => {
            check_image(&STANDARD.decode(&g.png)?)?;
            let (w0, h0) = if g.quarter % 2 == 1 { (h, w) } else { (w, h) };
            write!(
                p.svg,
                r#"<g transform="translate({} {}) rotate({}) scale({} 1)"><image x="{}" y="{}" width="{w0}" height="{h0}" preserveAspectRatio="{}" xlink:href="data:image/png;base64,{}"/></g>"#,
                x + w / 2.,
                y + h / 2.,
                -90 * i32::from(g.quarter),
                if g.flip { -1 } else { 1 },
                -w0 / 2.,
                -h0 / 2.,
                if g.stretch { "none" } else { "xMidYMid meet" },
                g.png
            )?;
        }
        Kind::Arc | Kind::Circle => {
            let (cx, cy, r) = (x + w / 2., y + h / 2., w / 2.);
            if o.kind == Kind::Circle || g.sweep.abs() == 360. {
                write!(
                    p.svg,
                    r#"<circle cx="{cx}" cy="{cy}" r="{r}" stroke="{ink}" stroke-width="{}" fill="{fill}"/>"#,
                    g.width
                )?;
            } else {
                let at = |v: f64| [cx + r * v.to_radians().cos(), cy - r * v.to_radians().sin()];
                let [a, b] = at(g.start);
                let [c, d] = at(g.start + g.sweep);
                write!(
                    p.svg,
                    r#"<path d="M{a} {b} A{r} {r} 0 {} {} {c} {d}" stroke="{ink}" stroke-width="{}" fill="none"/>"#,
                    u8::from(g.sweep.abs() > 180.),
                    u8::from(g.sweep < 0.),
                    g.width
                )?;
            }
        }
        _ => {
            let mut points = o.graphic_points();
            if o.kind == Kind::Region {
                points.push(points[0]);
            }
            p.path(
                &points,
                &ink,
                g.width,
                if o.kind == Kind::Line { "none" } else { fill },
            );
        }
    }
    Ok(())
}
