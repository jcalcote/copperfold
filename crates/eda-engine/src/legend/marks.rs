//! Generate ink once for the canvas, hit testing, drawing plots and physical films.
use super::{LegendStroke, P};
use crate::geometry::{Copper, Shape};
use eda_model::{
    Angle, Point,
    marks::{Film, Form},
    primitive::{Kind, Primitive},
};

fn shift(p: P, x: f64, y: f64) -> P {
    P {
        x: p.x + x,
        y: p.y + y,
    }
}
fn native(p: P) -> Point {
    Point::new(p.x.round() as i64, p.y.round() as i64)
}
fn unit(a: P, b: P) -> (f64, f64) {
    let (x, y) = (b.x - a.x, b.y - a.y);
    let d = x.hypot(y).max(1.);
    (x / d, y / d)
}
fn mid(a: P, b: P) -> P {
    P {
        x: (a.x + b.x) / 2.,
        y: (a.y + b.y) / 2.,
    }
}
fn linear(p: &Primitive) -> Option<(P, P)> {
    let (u, v, _) = p.measurement()?;
    let q = P::from(*p.points.get(2).or(p.points.get(1))?);
    let project = |p: P| {
        let d = (q.y - p.y) * u - (q.x - p.x) * v;
        shift(p, -v * d, u * d)
    };
    Some((project(p.points[0].into()), project(p.points[1].into())))
}
pub fn linear_handles(p: &Primitive) -> Option<[Point; 2]> {
    let (c, d) = linear(p)?;
    Some([native(c), native(d)])
}
pub fn elbow(p: &Primitive) -> Option<Point> {
    let m = p.mark.as_ref()?;
    let (u, v, _) = p.measurement()?;
    let length = m.leader_length.unwrap_or(1_500_000) as f64;
    Some(native(shift(p.points[1].into(), length * u, length * v)))
}
/// Imported leaders retain the authored projection. Native placement can
/// collapse the elbow when the tail is dragged inside the measured circle.
pub fn inside_radial(p: &Primitive) -> bool {
    let Some(m) = &p.mark else { return false };
    if m.form != Form::Radial || !m.source_layer.is_empty() && p.text_position == m.cached_anchor {
        return false;
    }
    let (Some(t), Some(c), Some((_, _, radius))) =
        (p.text_position, p.points.first(), p.measurement())
    else {
        return false;
    };
    (t.x as f64 - c.x as f64).hypot(t.y as f64 - c.y as f64) < radius
}
fn anchor(p: &Primitive) -> Option<(P, f64)> {
    let m = p.mark.as_ref()?;
    let (mut at, mut angle) = match m.form {
        Form::Linear => {
            let (c, d) = linear(p)?;
            let (x, y) = unit(c, d);
            let mut a = y.atan2(x);
            if x < 0. || x == 0. && y < 0. {
                a += std::f64::consts::PI
            }
            let mut text = mid(c, d);
            if m.text_position_mode.unwrap_or_default() == 0 {
                let rise = (p.height + m.text_stroke.unwrap_or(p.width)) as f64;
                text = shift(text, -a.sin() * rise, a.cos() * rise)
            }
            (text, a)
        }
        Form::Radial => {
            let e = if inside_radial(p) {
                P::from(p.points[1])
            } else {
                P::from(elbow(p)?)
            };
            let text = p
                .text_position
                .map(P::from)
                .unwrap_or_else(|| shift(e, p.height as f64 * 5., 0.));
            let (x, y) = unit(e, text);
            (
                text,
                y.atan2(x) + if x < 0. { std::f64::consts::PI } else { 0. },
            )
        }
        Form::Center => (P::from(*p.points.first()?), 0.),
        Form::Leader => {
            let at = P::from(*p.points.get(2).or(p.points.get(1))?);
            let (x, y) = unit(p.points[1].into(), at);
            (
                at,
                y.atan2(x) + if x < 0. { std::f64::consts::PI } else { 0. },
            )
        }
        _ => return None,
    };
    if let Some(q) = p.text_position {
        at = q.into()
    }
    if !m.keep_text_aligned.unwrap_or(m.form != Form::Leader) {
        angle = p.ink.angle(p.rotation).degrees().to_radians()
    }
    Some((at, angle))
}
pub fn text_anchor(p: &Primitive) -> Option<Point> {
    Some(native(anchor(p)?.0))
}
/// Intersect the crossbar with the caption in local text coordinates. The
/// removed interval is shared by drawing, film and clearance geometry.
fn knockout(a: P, b: P, at: P, angle: f64, half_width: f64, half_height: f64) -> Option<(P, P)> {
    let (s, c) = angle.sin_cos();
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for (x, y, extent) in [(c, s, half_width), (-s, c, half_height)] {
        let pos = (a.x - at.x) * x + (a.y - at.y) * y;
        let velocity = dx * x + dy * y;
        if velocity.abs() < 1e-6 {
            if pos.abs() > extent {
                return None;
            }
            continue;
        }
        let t = (-extent - pos) / velocity;
        let u = (extent - pos) / velocity;
        start = start.max(t.min(u));
        end = end.min(t.max(u));
        if start >= end {
            return None;
        }
    }
    Some((
        shift(a, dx * start, dy * start),
        shift(a, dx * end, dy * end),
    ))
}
pub fn ink(p: &Primitive) -> Vec<LegendStroke> {
    let mut out = vec![];
    let (Some(m), Some(&first)) = (&p.mark, p.points.first()) else {
        return out;
    };
    if p.ink.hidden {
        return out;
    }
    let a = P::from(first);
    let mut line = |from: P, to: P| {
        if from != to {
            out.push(LegendStroke {
                from,
                to,
                owner: p.id,
                text: true,
                width: p.width as f64,
            })
        }
    };
    let mut cross = |x: f64, y: f64| {
        line(shift(a, x, y), shift(a, -x, -y));
        line(shift(a, -y, x), shift(a, y, -x));
    };
    if m.target() {
        let r = p.height as f64 / 2.;
        cross(r, if m.form == Form::Plus { 0. } else { r });
        let radius = if m.form == Form::Plus { r * 2. / 3. } else { r };
        let count = ((std::f64::consts::TAU * (radius / 864.).sqrt()).ceil() as usize)
            .clamp(32, 8192)
            .next_multiple_of(4);
        let q = |i: usize| {
            let (y, x) = (std::f64::consts::TAU * (i % count) as f64 / count as f64).sin_cos();
            shift(a, x * radius, y * radius)
        };
        for i in 0..count {
            line(q(i), q(i + 1))
        }
        return out;
    }
    let Some((u, v, _)) = p.measurement() else {
        return out;
    };
    let b = P::from(p.points[1]);
    let Some((at, angle)) = anchor(p) else {
        return out;
    };
    let value = p.value().unwrap_or_default();
    let arrow = m.arrow_length.unwrap_or(500000) as f64;
    let width = if p.ink.font_width > 0 {
        p.ink.font_width
    } else {
        p.height
    };
    let w = (value.chars().count() as f64 * width as f64 + p.height as f64) / 2.;
    let h = p.height as f64 * 1.15;
    let mut arrows = vec![];
    match m.form {
        Form::Linear => {
            let (c, d) = linear(p).unwrap();
            for (q, r) in [(a, c), (b, d)] {
                let (x, y) = if q == r && p.axis == eda_model::primitive::Axis::Aligned {
                    (-v, u)
                } else {
                    unit(q, r)
                };
                let start = m.extension_offset.unwrap_or(0) as f64;
                let end = m.extension_height.unwrap_or(230874) as f64;
                line(shift(q, x * start, y * start), shift(r, x * end, y * end))
            }
            let sign = if m.outward.unwrap_or(true) { 1. } else { -1. };
            let text_width = value
                .lines()
                .map(|row| row.chars().count())
                .max()
                .unwrap_or_default() as f64
                * width as f64;
            let text_height =
                (1. + 1.5 * value.lines().count().saturating_sub(1) as f64) * p.height as f64;
            let x = -text_width * 0.5 * p.ink.horizontal as f64 * if p.mirror_x { -1. } else { 1. };
            let y = -text_height * 0.5 * p.ink.vertical as f64 * if p.mirror_y { -1. } else { 1. };
            let center = shift(
                at,
                x * angle.cos() - y * angle.sin(),
                x * angle.sin() + y * angle.cos(),
            );
            if !value.trim().is_empty()
                && let Some((start, end)) = knockout(
                    c,
                    d,
                    center,
                    angle,
                    (text_width + width as f64) * 0.5,
                    (text_height + m.text_stroke.unwrap_or(p.width) as f64 + p.width as f64) * 0.5,
                )
            {
                line(c, start);
                line(end, d);
            } else {
                line(c, d);
            }
            if sign < 0. {
                line(c, shift(c, -u * arrow * 2., -v * arrow * 2.));
                line(d, shift(d, u * arrow * 2., v * arrow * 2.));
            }
            arrows.extend([(c, sign * u, sign * v), (d, -sign * u, -sign * v)])
        }
        Form::Center => cross(b.x - a.x, b.y - a.y),
        Form::Leader | Form::Radial => {
            let elbow = if m.form == Form::Radial {
                cross(arrow, 0.);
                if inside_radial(p) {
                    let (x, y) = unit(b, at);
                    arrows.push((b, x, y));
                    b
                } else {
                    let e = P::from(elbow(p).unwrap());
                    line(b, e);
                    arrows.push((b, u, v));
                    e
                }
            } else {
                let gap = m.extension_offset.unwrap_or_default() as f64;
                let tip = shift(a, u * gap, v * gap);
                line(tip, b);
                arrows.push((tip, u, v));
                b
            };
            let frame = m.text_frame.unwrap_or_default();
            let mut reach = w;
            if matches!(frame, 1 | 3) {
                let radius = if frame == 3 { h.min(w) * 0.5 } else { 0. };
                let count =
                    ((std::f64::consts::FRAC_PI_2 * (radius / 864.).sqrt()).ceil() as usize).max(1);
                let point = |x, y| {
                    shift(
                        at,
                        x * angle.cos() - y * angle.sin(),
                        x * angle.sin() + y * angle.cos(),
                    )
                };
                let mut last = point(w, h - radius);
                for (i, (dx, dy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
                    .into_iter()
                    .enumerate()
                {
                    for j in 0..=count {
                        let (y, x) = (std::f64::consts::FRAC_PI_2
                            * (i as f64 + j as f64 / count as f64))
                            .sin_cos();
                        let next = point(
                            (w - radius) * dx + x * radius,
                            (h - radius) * dy + y * radius,
                        );
                        line(last, next);
                        last = next
                    }
                }
            } else if frame == 2 {
                reach = w.hypot(h);
                let n = ((std::f64::consts::TAU * (reach / 864.).sqrt()).ceil() as usize)
                    .clamp(32, 32768);
                let mut last = shift(at, reach, 0.);
                for i in 1..=n {
                    let (y, x) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
                    let next = shift(at, x * reach, y * reach);
                    line(last, next);
                    last = next
                }
            }
            let (x, y) = unit(at, elbow);
            let dist = if frame == 2 {
                reach
            } else {
                (w / (angle.cos() * x + angle.sin() * y).abs())
                    .min(h / (angle.cos() * y - angle.sin() * x).abs())
            };
            if dist < (at.x - elbow.x).hypot(at.y - elbow.y) {
                line(elbow, shift(at, x * dist, y * dist))
            }
        }
        _ => unreachable!(),
    }
    for (tip, x, y) in arrows {
        for side in [-1., 1.] {
            let (s, c) = 27.5_f64.to_radians().sin_cos();
            line(
                tip,
                shift(
                    tip,
                    arrow * (c * x - side * s * y),
                    arrow * (c * y + side * s * x),
                ),
            )
        }
    }
    if !value.is_empty() {
        let mut label = Primitive {
            kind: Kind::Text,
            id: p.id,
            points: vec![native(at)],
            text: value,
            height: p.height,
            width: m.text_stroke.unwrap_or(p.width),
            ink: p.ink.clone(),
            mirror_x: p.mirror_x,
            mirror_y: p.mirror_y,
            ..Default::default()
        };
        label.ink.set_angle(
            &mut label.rotation,
            Angle::from_micro((angle.to_degrees() * 1e6).round() as i32),
        );
        out.extend(crate::drawings::marks(&label))
    }
    out
}
pub(crate) fn film(p: &Primitive, film: Film) -> impl Iterator<Item = Copper> + '_ {
    let ink = if p.layers() != 0 && p.mark.as_ref().is_some_and(|m| m.film == film) {
        ink(p)
    } else {
        vec![]
    };
    ink.into_iter().map(move |s| Copper {
        object_id: p.id,
        net_id: None,
        layers: p.layers(),
        drill: None,
        clearance: 0,
        shape: Shape::Capsule(s.from, s.to, s.width / 2.),
    })
}
