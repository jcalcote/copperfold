//! Construct the spine in a common, orthonormal µm frame. Parallel lanes
//! intersect adjacent offset lines instead of translating each bend.
use super::*;
use std::ops::{Add, Mul, Sub};
#[derive(Clone, Copy, Debug)]
struct V(f64, f64);
impl Add for V {
    type Output = Self;
    fn add(self, v: Self) -> Self {
        Self(self.0 + v.0, self.1 + v.1)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, v: Self) -> Self {
        Self(self.0 - v.0, self.1 - v.1)
    }
}
impl Mul<f64> for V {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self(self.0 * k, self.1 * k)
    }
}
impl V {
    fn len(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn dot(self, v: Self) -> f64 {
        self.0 * v.0 + self.1 * v.1
    }
    fn unit(self) -> Self {
        self * (1. / self.len())
    }
    fn perp(self) -> Self {
        Self(-self.1, self.0)
    }
    fn rotate(self, t: f64) -> Self {
        self * t.cos() + self.perp() * t.sin()
    }
    fn native(self) -> Point {
        Point::new(
            (self.0 / 0.00254).round() as i64,
            (self.1 / 0.00254).round() as i64,
        )
    }
}
impl From<Point> for V {
    fn from(p: Point) -> Self {
        Self(p.x as f64 * 0.00254, p.y as f64 * 0.00254)
    }
}
fn length(v: &[V]) -> f64 {
    v.windows(2).map(|e| (e[1] - e[0]).len()).sum()
}

fn corners(v: &[V], radius: f64, percent: f64) -> Vec<V> {
    if percent <= 0. {
        return v.to_vec();
    }
    let mut path = vec![v[0]];
    for e in v.windows(3) {
        let a = e[1] - e[0];
        let b = e[2] - e[1];
        let u = a.unit();
        let w = b.unit();
        let angle = u.perp().dot(w).atan2(u.dot(w));
        if angle.abs() < 1e-6 {
            continue;
        }
        let tangent = (angle.abs() * 0.5).tan();
        let d = (radius * tangent).min(0.5 * a.len().min(b.len())) * percent;
        let start = e[1] - u * d;
        let center = start + u.perp() * (angle.signum() * d / tangent);
        let steps = (angle.abs() * 16.).ceil() as i32;
        for i in 0..=steps {
            path.push(center + (start - center).rotate(angle * i as f64 / steps as f64));
        }
    }
    path.push(*v.last().unwrap());
    path
}
/// Keep the incoming and outgoing tangents of a shifted sleeve parallel
/// to the host. Opposite turns of each ramp cancel the inner/outer length
/// difference, even if the coupled host segments start at different x.
fn lead_ins(path: &mut Vec<V>) {
    let end = path.len() - 1;
    let V(x, y) = path[end - 1];
    let run = path[end].0 - x;
    if y.abs() > 1e-6 && run > 0.01 {
        path.insert(end, V(x + run * 0.25, y));
        path.insert(end + 1, V(x + run * 0.75, 0.));
    }
    let V(x, y) = path[1];
    if y.abs() > 1e-6 && x > 0.01 {
        path.insert(1, V(x * 0.25, 0.));
        path.insert(2, V(x * 0.75, y));
    }
}

/// A trombone folds lengthwise. Two 180-degree returns consume one repeat,
/// with an outside lead at each end to keep the folds clear of the host.
/// A rounded accordion instead folds across the host at every half-turn.
fn folded(p: &Profile, extent: f64, available: f64) -> Result<Vec<V>> {
    let n = p.lobes as usize;
    let rounded = p.style == Style::Rounded;
    let trombone = p.shape == Shape::Trombone;
    let space = p.flat_um as f64;
    let mut pitch = if rounded { space * 2. } else { space };
    let mut local = vec![];
    if trombone {
        let top = if p.single_side {
            2. * n as f64 * pitch
        } else {
            n as f64 * pitch
        };
        let far = pitch + extent;
        local.push(V(0., top));
        local.push(V(far, top));
        for i in 0..n {
            let mid = top - (2 * i + 1) as f64 * pitch;
            local.push(V(far, mid));
            local.push(V(pitch, mid));
            local.push(V(pitch, mid - pitch));
            local.push(V(if i + 1 == n { far + pitch } else { far }, mid - pitch));
        }
        if !p.single_side {
            local.push(V(far + pitch, 0.));
        }
    } else {
        // Clip the radius of a shallow fold so the two quarter arcs meet.
        pitch = pitch.min(extent);
        for i in 0..n {
            let x = 2. * i as f64 * pitch;
            let y = if !p.single_side && i % 2 == 1 {
                -extent
            } else {
                extent
            };
            local.extend([V(x, 0.), V(x, y), V(x + pitch, y), V(x + pitch, 0.)]);
        }
    }
    let width = local.last().unwrap().0;
    let left = (available - width) * 0.5 + p.offset_um as f64;
    let sign = if p.reverse { -1. } else { 1. };
    let mut path = vec![V(0., 0.)];
    if trombone {
        local.insert(0, V(0., 0.));
    }
    for V(x, y) in local {
        let pivot = (1. + p.pivot as f64) * width * 0.5;
        path.push(
            V(left + pivot, p.shift_um as f64)
                + V(x - pivot, sign * y).rotate((p.rotation_deg as f64).to_radians()),
        );
    }
    path.push(V(available, 0.));
    if p.shift_um != 0 && p.rotation_deg == 0 {
        lead_ins(&mut path);
    }
    path.dedup_by(|a, b| (*a - *b).len() < 1e-6);
    if left < pitch * 0.5
        || left + width > available - pitch * 0.5
        || path.iter().any(|a| !(0. ..=available).contains(&a.0))
    {
        return Err(invalid(
            "Not enough straight run for switchbacks. Reduce spacing or length.",
        ));
    }
    let f = if rounded { p.radius_percent } else { p.miter } as f64 / 100.;
    let mut v = if p.style == Style::MiteredLines {
        let mut out = vec![path[0]];
        for w in path.windows(3) {
            let a = w[0] - w[1];
            let b = w[2] - w[1];
            let cut = pitch.min(a.len()).min(b.len()) * 0.5 * f;
            out.extend([w[1] + a.unit() * cut, w[1] + b.unit() * cut]);
        }
        out.push(*path.last().unwrap());
        out
    } else {
        corners(&path, pitch * 0.5, f)
    };
    v.dedup_by(|a, b| (*a - *b).len() < 1e-6);
    Ok(v)
}
fn contour(
    p: &Profile,
    height: f64,
    available: f64,
    spread: f64,
    imported: bool,
) -> Result<Vec<V>> {
    if p.shape == Shape::Trombone
        || !imported && p.shape == Shape::Accordion && p.style == Style::Rounded
    {
        return folded(p, height, available);
    }
    let count = p.lobes as usize;
    let saw = p.shape == Shape::Sawtooth;
    let rounded = p.style == Style::Rounded && !saw;
    let space = p.flat_um as f64;
    let m = p.miter as f64 / 100.;
    let shift = p.shift_um as f64;
    let top = if saw {
        p.tooth_width_um as f64
    } else if rounded && !imported {
        2. * space
    } else {
        space
    };
    let slope = if saw {
        height / (p.angle as f64).to_radians().tan()
    } else if rounded {
        if imported {
            (height * 0.7).max(spread * 1.1)
        } else {
            height.min(space * 2.).max(spread)
        }
    } else {
        height * m
    };
    let ramp = if saw || rounded || p.style == Style::MiteredArcs {
        height
    } else {
        slope
    };
    let gap = if saw { p.min_joint_um as f64 } else { top };
    let span = (top + 2. * slope + gap) * count as f64 - gap;
    let mid = available / 2. + p.offset_um as f64;
    let mut x = mid - span * 0.5;
    let sign = if p.reverse { -1. } else { 1. };
    let centered = saw && count == 1 && !p.single_side;
    let mut path = vec![V(0., 0.)];
    if centered {
        path.push(V(x - slope * 0.5 - gap, 0.));
        path.push(V(x - gap, shift - sign * height * 0.5));
    }
    let pivot = V(mid + p.pivot as f64 * span * 0.5, shift);
    let turn = (p.rotation_deg as f64).to_radians();
    let mut add = |x: f64, y: f64| path.push(pivot + (V(x, shift + y) - pivot).rotate(turn));
    for i in 0..count {
        let side = if !p.single_side && i % 2 != 0 {
            -sign
        } else {
            sign
        };
        let bottom = if centered { -height / 2. } else { 0. };
        let y = bottom + height;
        add(x, side * bottom);
        if ramp < height && ramp > 0. {
            add(x + slope * 0.5, side * (bottom + ramp / 2.));
            add(x + slope * 0.5, side * (y - ramp / 2.));
        }
        add(x + slope, side * y);
        add(x + slope + top, side * y);
        if ramp < height && ramp > 0. {
            add(x + slope * 1.5 + top, side * (y - ramp / 2.));
            add(x + slope * 1.5 + top, side * (bottom + ramp / 2.));
        }
        x += 2. * slope + top;
        add(x, side * bottom);
        x += gap;
    }
    if centered {
        path.push(V(x, shift - sign * height * 0.5));
        path.push(V(x + slope * 0.5, 0.));
    }
    path.push(V(available, 0.));
    if p.shift_um != 0 && p.rotation_deg == 0 {
        lead_ins(&mut path);
    }
    let joint = if saw { p.min_joint_um as f64 } else { 0.005 };
    if path[1].0 < joint
        || path[path.len() - 2].0 > available - joint
        || path.iter().any(|a| !(0. ..=available).contains(&a.0))
    {
        return Err(invalid(
            "Pattern does not fit. Reduce height, spacing or repeat count, or move away from the end.",
        ));
    }
    let factor = if saw {
        p.rounding as f64 / 100.
    } else if rounded {
        p.radius_percent as f64 / 100.
    } else if p.style == Style::MiteredArcs {
        m
    } else {
        0.
    };
    let mut result = corners(&path, space, factor);
    result.dedup_by(|a, b| (*a - *b).len() < 1e-6);
    Ok(result)
}
pub(super) fn compatible(a: [Point; 2], b: [Point; 2]) -> Option<f64> {
    let [o, end] = a.map(V::from);
    let [p, q] = b.map(V::from);
    let u = (end - o).unit();
    let l = (p - o).dot(u);
    let r = (q - o).dot(u);
    let d = (p - o).dot(u.perp());
    ((q - p).dot(u.perp()).abs() < 0.01
        && d.abs() > 0.01
        && l.min(r) < (end - o).len()
        && l.max(r) > 0.)
        .then_some(d.abs())
}

pub(super) fn generate(g: &mut Pattern, target: Option<f64>) -> Result<Vec<Vec<Point>>> {
    let [o, end] = g.lanes[0].leg().map(V::from);
    let u = (end - o).unit();
    let w = u.perp();
    let mut left = 0_f64;
    let mut right = (end - o).len();
    let mut separation = 0.;
    if g.lanes.len() == 2 {
        let mate = g.lanes[1].leg();
        compatible(g.lanes[0].leg(), mate).ok_or(invalid("Choose parallel coupled runs"))?;
        let [a, b] = mate.map(|v| V::from(v) - o);
        left = left.max(a.dot(u).min(b.dot(u)));
        right = right.min(a.dot(u).max(b.dot(u)));
        separation = a.dot(w);
    }
    let span = right - left;
    let p = &mut g.profile;
    let layout = |h| contour(p, h, span, separation.abs(), g.source.is_some());
    let mut height = p.height_um as f64;
    if let Some(add) = target {
        if !add.is_finite() || add <= 0. {
            return Err(invalid("Target already met or exceeded"));
        }
        if !p.clip && p.goal != Goal::Increment && length(&layout(height)?) - span > add + 0.01 {
            return Err(invalid(
                "Predicted overrun. Enable Clip to Target or reduce the height.",
            ));
        }
        if !(p.shape == Shape::Sawtooth && p.fixed_size) {
            let mut lo = if p.shape == Shape::Trombone {
                let pitch = p.flat_um as f64 * if p.style == Style::Rounded { 2. } else { 1. };
                // Return length is independent of transverse pitch. Search down to
                // native height precision, then check the actual result against
                // copper width, paired offsets and obstacles in the normal guard.
                let shortest = 0.5;
                let minimum = length(&layout(shortest)?) - span;
                if minimum > add + 0.01 {
                    return Err(invalid(&format!(
                        "Trombone geometry requires at least {:.4} mm added length at {:.3} mm pitch. Increase target or reduce spacing or folds.",
                        minimum / 1000.,
                        pitch / 1000.
                    )));
                }
                shortest
            } else {
                0.
            };
            let mut hi = 1_000_000.;
            for _ in 0..44 {
                let h = (lo + hi) / 2.;
                if layout(h).is_ok_and(|v| length(&v) - span < add) {
                    lo = h;
                } else {
                    hi = h;
                }
            }
            height = lo;
        }
    }
    let path = layout(height)?;
    if height < 0.5 || p.shape == Shape::Sawtooth && height + 0.001 < p.min_height_um as f64 {
        return Err(invalid(
            "Insufficient height. Reduce repeat count or Min Height.",
        ));
    }
    if let Some(add) = target
        && (length(&path) - span - add).abs() > 0.01
    {
        return Err(invalid(
            "Target does not fit. Reduce spacing, move the sleeve or disable Fixed Size.",
        ));
    }
    if let Some(source) = &g.source {
        let bound = |k: &str| {
            source
                .fields
                .get(k)
                .and_then(|v| v.parse::<f64>().ok())
                .map(|mm| mm * 1000.)
        };
        if bound("min_amplitude").is_some_and(|min| height + 0.0005 < min)
            || bound("max_amplitude").is_some_and(|max| height - 0.0005 > max)
        {
            return Err(invalid(
                "Height outside imported amplitude bounds. Adjust the target or repeat count.",
            ));
        }
    }
    p.height_um = height.round() as u32;
    let mut result = vec![];
    for (k, lane) in g.lanes.iter().enumerate() {
        let [start, finish] = lane.leg().map(V::from);
        let reverse = (finish - start).dot(u) < 0.;
        let dist = if k == 0 {
            -separation / 2.
        } else {
            separation / 2.
        };
        let center = o + u * left + w * (separation / 2.);
        let mut points = vec![];
        for e in path.windows(3) {
            let a = (e[1] - e[0]).unit();
            let b = (e[2] - e[1]).unit();
            let d = 1. + a.dot(b);
            if d < 0.01 {
                return Err(invalid(
                    "Overlapping return. Increase pitch or reduce pivot.",
                ));
            }
            let q = e[1] + (a + b).perp() * (dist / d);
            if q.0 <= 0. || q.0 >= span {
                return Err(invalid("Insufficient room at pattern end"));
            }
            points.push((center + u * q.0 + w * q.1).native());
        }
        if reverse {
            points.reverse();
        }
        let mut v = lane.baseline.clone();
        v.splice(lane.segment + 1..lane.segment + 1, points);
        v.dedup();
        if v == lane.baseline {
            return Err(invalid("No room for a tuning pattern"));
        }
        result.push(v);
    }
    Ok(result)
}

/// Normalized geometry for Properties, without attachments or board transforms.
pub fn profile_diagram(p: &Profile) -> Vec<[f32; 2]> {
    if !p.valid() {
        return vec![];
    }
    let mut q = p.clone();
    q.lobes = q.lobes.min(4);
    q.offset_um = 0;
    q.rotation_deg = 0;
    q.shift_um = 0;
    let span = 1e10;
    let Ok(mut path) = contour(&q, p.height_um as f64, span, 0., false) else {
        return vec![];
    };
    if path.len() < 4 {
        return vec![];
    }
    let end = path.len() - 1;
    let x = path[1].0;
    let w = path[end - 1].0 - x;
    let bottom = path.iter().map(|v| v.1).fold(0., f64::min);
    let top = path.iter().map(|v| v.1).fold(0., f64::max);
    if w <= 0. || top <= bottom {
        return vec![];
    }
    path[0].0 = x - w * 0.08;
    path[end].0 = x + w * 0.08;
    path.iter()
        .map(|pt| {
            [
                ((pt.0 - x) / w) as f32,
                ((top - pt.1) / (top - bottom)) as f32,
            ]
        })
        .collect()
}
