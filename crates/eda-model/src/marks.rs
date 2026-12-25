//! Board drawing controls. Coordinates are native units, never cached plot strokes.
use crate::{
    Id, Point,
    primitive::{Axis, Face, Primitive, Units},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    #[default]
    Linear,
    Radial,
    Center,
    Leader,
    Plus,
    Cross,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Film {
    #[default]
    Drawing,
    Mask,
    Paste,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub form: Form,
    pub film: Film,
    pub owner: Option<Id>,
    pub projection: Option<crate::Angle>,
    pub source_layer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_record: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<crate::captions::Review>,
    pub precision_mode: Option<u8>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub override_value: Option<String>,
    pub scale: Option<String>,
    pub units_format: Option<u8>,
    pub suppress_zeroes: Option<bool>,
    pub outward: Option<bool>,
    pub arrow_length: Option<i64>,
    pub extension_offset: Option<i64>,
    pub extension_height: Option<i64>,
    pub leader_length: Option<i64>,
    pub text_frame: Option<u8>,
    pub text_position_mode: Option<u8>,
    pub keep_text_aligned: Option<bool>,
    pub text_stroke: Option<i64>,
    pub cached_anchor: Option<Point>,
}
impl Mark {
    pub fn target(&self) -> bool {
        matches!(self.form, Form::Plus | Form::Cross)
    }
    pub fn valid(&self, p: &Primitive) -> bool {
        let len = 1..=400_000_000;
        p.points.len() == p.anchors()
            && p.net_id.is_none()
            && p.drill == 0
            && p.caption.is_none()
            && p.mask_expansion.is_none()
            && p.paste_expansion.is_none()
            && p.face != Face::Multi
            && (self.film == Film::Drawing || matches!(p.face, Face::Top | Face::Bottom))
            && len.contains(&p.width)
            && len.contains(&p.height)
            && p.rotation < 360
            && !p.ink.fill
            && p.ink.curve.is_none()
            && self.precision_mode.is_none_or(|n| (6..=9).contains(&n))
            && self.cached_anchor.is_none_or(|q| {
                q.x.unsigned_abs() <= 40_000_000_000 && q.y.unsigned_abs() <= 40_000_000_000
            })
            && (0..=400_000_000).contains(&p.ink.font_width)
            && self
                .owner
                .is_none_or(|id| !id.is_nil() && p.references == [None; 2])
            && self
                .scale
                .as_ref()
                .is_none_or(|s| s.parse::<f64>().is_ok_and(|v| v > 0. && v <= 1e9))
            && [
                self.prefix.as_ref(),
                self.override_value.as_ref(),
                self.suffix.as_ref(),
            ]
            .into_iter()
            .flatten()
            .all(|s| s.len() <= 512)
            && self.text_position_mode.unwrap_or(0) <= 2
            && self.text_frame.unwrap_or(0) <= 3
            && self.units_format.unwrap_or(0) <= 2
            && self.text_stroke.is_none_or(|w| len.contains(&w))
            && [
                self.arrow_length,
                self.extension_offset,
                self.extension_height,
                self.leader_length,
            ]
            .into_iter()
            .flatten()
            .all(|v| (0..=400_000_000).contains(&v))
            && (self.form == Form::Linear || p.axis == Axis::Aligned)
            && if self.target() {
                p.references == [None; 2] && p.height > p.width
            } else {
                p.measurement().is_some()
            }
    }
    pub fn decimals(&self, p: &Primitive) -> u8 {
        if let Some(n) = self.precision_mode {
            n.saturating_sub(match p.units {
                Units::Inch => 4,
                Units::Mil => 7,
                _ => 5,
            })
        } else {
            p.precision
                .unwrap_or(if self.source_layer.is_empty() { 2 } else { 4 })
                .min(6)
        }
    }
    pub fn unit_mode(&self) -> u8 {
        self.units_format.unwrap_or(
            if matches!(self.form, Form::Center | Form::Leader)
                || self.form == Form::Radial && !self.source_layer.is_empty()
            {
                0
            } else {
                1
            },
        )
    }
    pub fn value(&self, p: &Primitive, d: f64) -> String {
        let (mult, unit) = match p.units {
            Units::Auto | Units::Mm => (0.00000254, "mm"),
            Units::Mil => (0.0001, "mil"),
            Units::Inch => (0.0000001, "in"),
            Units::Cm => (0.000000254, "cm"),
        };
        let mut s = if let Some(v) = &self.override_value {
            v.clone()
        } else if self.form == Form::Leader && !self.source_layer.is_empty() {
            "Leader".to_owned()
        } else if matches!(self.form, Form::Leader | Form::Center) {
            String::new()
        } else {
            let n = self.decimals(p) as usize;
            let mut v = format!(
                "{:.*}",
                n,
                d * mult
                    * self
                        .scale
                        .as_ref()
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(1.)
            );
            if self.suppress_zeroes == Some(true) && n > 0 {
                v.truncate(v.trim_end_matches('0').trim_end_matches('.').len());
            }
            v
        };
        match self.unit_mode() {
            1 => s += &format!(" {unit}"),
            2 => s += &format!(" ({unit})"),
            _ => (),
        }
        format!(
            "{}{}{}",
            self.prefix
                .as_deref()
                .unwrap_or(if self.form == Form::Radial { "R " } else { "" }),
            s,
            self.suffix.as_deref().unwrap_or("")
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    Arc,
    Circle,
    Bezier,
}
impl Curve {
    pub fn path(self, pts: &[Point]) -> Vec<Point> {
        if pts
            .iter()
            .any(|q| q.x.unsigned_abs() > 40_000_000_000 || q.y.unsigned_abs() > 40_000_000_000)
        {
            return vec![];
        }
        // Reserve 0.71 µm for CAM rounding. For a cubic, the second derivative
        // norm is bounded by six times the largest second difference.
        let tol = 108.;
        let point = |x: f64, y: f64| Point::new(x.round() as i64, y.round() as i64);
        let delta = |a: Point, b: Point| ((a.x - b.x) as f64, (a.y - b.y) as f64);
        if self == Self::Bezier {
            let [a, b, c, d] = pts else { return vec![] };
            let span = pts
                .windows(3)
                .map(|w| {
                    let (x, y) = delta(w[0], w[1]);
                    let (u, v) = delta(w[2], w[1]);
                    (x + u).hypot(y + v)
                })
                .fold(0., f64::max);
            let n = ((0.75 * span / tol).sqrt().ceil() as usize).max(1);
            if n > 32768 {
                return vec![];
            }
            return (0..=n)
                .map(|i| {
                    let t = i as f64 / n as f64;
                    let s = 1. - t;
                    let eval = |a, b, c, d| {
                        s * s * s * a as f64
                            + 3. * s * s * t * b as f64
                            + 3. * s * t * t * c as f64
                            + t * t * t * d as f64
                    };
                    point(eval(a.x, b.x, c.x, d.x), eval(a.y, b.y, c.y, d.y))
                })
                .collect();
        }
        use std::f64::consts::TAU;
        let (cx, cy, a, b, sign) = match (self, pts) {
            (Self::Circle, [c, a]) => (c.x as f64, c.y as f64, a, a, 1.),
            (Self::Arc, [a, m, b]) => {
                let (u, v) = delta(*m, *a);
                let (s, t) = delta(*b, *a);
                let det = 2. * (u * t - v * s);
                if det == 0. {
                    return vec![];
                }
                (
                    a.x as f64 + ((u * u + v * v) * t - (s * s + t * t) * v) / det,
                    a.y as f64 + ((s * s + t * t) * u - (u * u + v * v) * s) / det,
                    a,
                    b,
                    det.signum(),
                )
            }
            _ => return vec![],
        };
        let angle = |q: &Point| (q.y as f64 - cy).atan2(q.x as f64 - cx);
        let r = (a.x as f64 - cx).hypot(a.y as f64 - cy);
        if !(1.0..40e9).contains(&r) {
            return vec![];
        }
        let start = angle(a);
        let sweep = if a == b {
            TAU
        } else {
            ((angle(b) - start) * sign).rem_euclid(TAU)
        };
        let n = ((sweep * (r / (8. * tol)).sqrt()).ceil() as usize)
            .max(8)
            .next_multiple_of(4);
        if n > 32768 {
            return vec![];
        }
        (0..=n)
            .map(|i| {
                if i == 0 {
                    return *a;
                }
                if i == n {
                    return *b;
                }
                let (y, x) = (start + sign * sweep * i as f64 / n as f64).sin_cos();
                point(cx + x * r, cy + y * r)
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ProfileCurve {
    Circle { center: Point },
    Bezier { controls: [Point; 2] },
}

/// Native vertices shared by adjacent spans. Original coordinates are kept
/// independently in source nanometres, including both sides of a healed gap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSpan {
    pub id: Id,
    pub start: usize,
    pub end: usize,
    pub mid: Option<Point>,
    pub source_nm: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<ProfileCurve>,
    #[serde(default)]
    pub filled: bool,
    pub width: Option<i64>,
    pub locked: bool,
    pub join: bool,
}

pub fn valid_spans(points: &[Point], spans: &[ProfileSpan]) -> bool {
    if spans.is_empty() {
        return true;
    }
    if !(3..=4096).contains(&points.len()) || spans.len() > 8192 {
        return false;
    }
    let mut ids = std::collections::HashSet::new();
    let mut degree = vec![0usize; points.len()];
    for s in spans {
        if s.id.is_nil()
            || !ids.insert(s.id)
            || s.start >= degree.len()
            || s.end >= degree.len()
            || s.width.is_some_and(|w| w < 0)
            || s.source_nm.len()
                != 2 + usize::from(s.mid.is_some())
                    + 2 * usize::from(matches!(s.curve, Some(ProfileCurve::Bezier { .. })))
            || s.curve.is_some() && (s.join || s.mid.is_some())
            || s.source_nm.iter().any(|q| {
                q.x.unsigned_abs() > 100_000_000_000 || q.y.unsigned_abs() > 100_000_000_000
            })
            || s.mid.is_some_and(|p| {
                p.x.unsigned_abs() > 40_000_000_000 || p.y.unsigned_abs() > 40_000_000_000
            })
        {
            return false;
        }
        let safe =
            |q: Point| q.x.unsigned_abs() <= 40_000_000_000 && q.y.unsigned_abs() <= 40_000_000_000;
        match s.curve {
            Some(ProfileCurve::Circle { center }) => {
                return spans.len() == 1
                    && s.start == s.end
                    && safe(center)
                    && points[s.start] != center;
            }
            Some(ProfileCurve::Bezier { controls }) if !controls.into_iter().all(safe) => {
                return false;
            }
            _ => (),
        }
        if s.join {
            let (a, b) = (s.source_nm[0], s.source_nm[1]);
            if s.mid.is_some() || a == b || ((a.x - b.x) as f64).hypot((a.y - b.y) as f64) > 10000.
            {
                return false;
            }
            if s.start == s.end {
                continue;
            }
        }
        if s.start == s.end {
            return false;
        }
        degree[s.start] += 1;
        degree[s.end] += 1;
    }
    degree.iter().all(|d| *d == 0 || *d == 2)
}
