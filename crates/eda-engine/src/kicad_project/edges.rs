//! KiCad board contours. Keep true cardinal extrema as vertices.
use super::*;
use eda_model::{
    Point,
    primitive::{Face, Kind, Primitive},
};
use layout::{mm, xy};
use std::f64::consts::{FRAC_PI_2, TAU};

const LIMIT: usize = 4096;
type Pair = (f64, f64);
const EPS: f64 = 1e-8; // millimetres, well below KiCad's nanometre grid
fn sub(a: Pair, b: Pair) -> Pair {
    (a.0 - b.0, a.1 - b.1)
}
fn dot(a: Pair, b: Pair) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
fn step(p: Pair, v: Pair, t: f64) -> Pair {
    (p.0 + t * v.0, p.1 + t * v.1)
}
fn norm(a: Pair) -> f64 {
    a.0.hypot(a.1)
}
fn coords(p: &Node) -> Result<Pair> {
    xy(p)?;
    ensure!(p.items().len() == 3, "Invalid edge coordinates");
    Ok((p.atom(1)?.parse()?, -p.atom(2)?.parse::<f64>()?))
}

struct Arc {
    ends: [Pair; 2],
    center: Pair,
    radius: f64,
    direction: f64,
    start: f64,
    sweep: f64,
}
impl Arc {
    fn contains(&self, p: Pair) -> bool {
        let (x, y) = sub(p, self.center);
        let angle = ((y.atan2(x) - self.start) * self.direction).rem_euclid(TAU);
        angle <= self.sweep + EPS / self.radius || (TAU - angle) * self.radius <= EPS
    }

    // Shared endpoints are allowed, but not a second crossing close to the
    // endpoint. Reflect a known root across the chord midpoint to avoid a
    // poorly conditioned square root for tangencies.
    fn crosses_line(&self, [a, b]: [Pair; 2]) -> bool {
        let v = sub(b, a);
        let len = norm(v);
        let unit = (v.0 / len, v.1 / len);
        let t = dot(sub(self.center, a), unit);
        let hit = |u: f64| u >= -EPS && u <= len + EPS && self.contains(step(a, unit, u));
        if self.ends.contains(&a) && self.ends.contains(&b) {
            return false;
        }
        if self.ends.contains(&a) {
            return 2. * t > EPS && hit(2. * t);
        }
        if self.ends.contains(&b) {
            return 2. * (len - t) > EPS && hit(2. * t - len);
        }
        let dist = norm(sub(step(a, unit, t), self.center));
        if dist > self.radius + EPS {
            return false;
        }
        let half = ((self.radius - dist) * (self.radius + dist)).max(0.).sqrt();
        hit(t - half) || hit(t + half)
    }

    fn crosses_arc(&self, other: &Arc) -> bool {
        let v = sub(other.center, self.center);
        let d = norm(v);
        let r = self.radius;
        let s = other.radius;
        if d > r + s + EPS || d + EPS < (r - s).abs() {
            return false;
        }
        if d < EPS {
            // On a common circle, overlap requires an endpoint strictly
            // inside the other span or coincident departures at a join.
            return self.ends.iter().enumerate().any(|(i, &p)| {
                if let Some(j) = other.ends.iter().position(|&q| p == q) {
                    (i == j) == (self.direction == other.direction)
                } else {
                    other.contains(p)
                }
            }) || other
                .ends
                .iter()
                .any(|&p| !self.ends.contains(&p) && self.contains(p));
        }
        let unit = (v.0 / d, v.1 / d);
        let perp = (-unit.1, unit.0);
        let mut common = self.ends.iter().filter(|p| other.ends.contains(p));
        if let Some(&p) = common.next() {
            if common.next().is_some() {
                return false;
            }
            let distance = dot(sub(self.center, p), perp);
            let q = step(p, perp, 2. * distance);
            return distance.abs() > EPS && self.contains(q) && other.contains(q);
        }
        let t = ((r - s) * (r + s) + d * d) / (2. * d);
        let mid = step(self.center, unit, t);
        let half = ((r - t) * (r + t)).max(0.).sqrt();
        [half, -half].iter().any(|&h| {
            let q = step(mid, perp, h);
            self.contains(q) && other.contains(q)
        })
    }
}
fn arc(n: &Node, edges: &mut Vec<(Point, Point)>) -> Result<Arc> {
    let coords = |tag: &str| coords(n.one(tag)?);
    let (x, y) = coords("start")?;
    let (m, h) = coords("mid")?;
    let (a, b) = coords("end")?;
    let (u, v, s, t) = (m - x, h - y, a - x, b - y);
    let d = 2. * (u * t - v * s);
    let cx = x + ((u * u + v * v) * t - (s * s + t * t) * v) / d;
    let cy = y + ((s * s + t * t) * u - (u * u + v * v) * s) / d;
    let radius = (cx - x).hypot(cy - y);
    ensure!(
        (0.00001..100000.).contains(&radius),
        "Degenerate or unsafe board arc"
    );
    let start = (y - cy).atan2(x - cx);
    let distance = |angle: f64| ((angle - start) * d.signum()).rem_euclid(TAU);
    let sweep = distance((b - cy).atan2(a - cx));
    let mut cuts = (0..4)
        .map(|i| distance(i as f64 * FRAC_PI_2))
        // Endpoint rounding can leave a nanometre sliver at a nominal tangent.
        // Omit a split only when it cannot add a native radial increment.
        .filter(|&v| {
            let near = v.min(sweep - v);
            near > 0. && (near * radius > 0.001 || radius * (1. - near.cos()) > 0.000001)
        })
        .collect::<Vec<_>>();
    cuts.sort_by(f64::total_cmp);
    cuts.push(sweep);
    let mut prev = xy(n.one("start")?)?;
    let end = xy(n.one("end")?)?;
    ensure!(prev != end && sweep > 0., "Collapsed board arc");
    let mut from = 0.;
    // Sagitta <= r*theta^2/8, allowing √0.5 µm CAM rounding plus native units.
    for to in cuts {
        let count = ((to - from) * (radius / (8. * 0.00028)).sqrt()).ceil() as usize;
        ensure!(
            edges.len() + count <= LIMIT,
            "Board arc expansion limit exceeded"
        );
        for i in 1..=count {
            let angle = start + d.signum() * (from + (to - from) * i as f64 / count as f64);
            let q = if to == sweep && i == count {
                end
            } else {
                Point::new(
                    mm(cx + radius * angle.cos())?,
                    mm(cy + radius * angle.sin())?,
                )
            };
            if prev != q {
                edges.push((prev, q));
                prev = q;
            }
        }
        from = to;
    }
    Ok(Arc {
        ends: [(x, y), (a, b)],
        center: (cx, cy),
        radius,
        direction: d.signum(),
        start,
        sweep,
    })
}
pub(super) fn outline(doc: &Node) -> Result<(Point, Vec<Point>, Vec<Primitive>)> {
    let mut edges = Vec::new();
    let mut arcs = vec![];
    let mut lines = vec![];
    let mut joins = BTreeMap::new();
    let mut locked = false;
    for n in doc
        .items()
        .iter()
        .filter(|n| n.value("layer").ok() == Some("Edge.Cuts"))
    {
        if n.atom(0)? == "target" {
            continue;
        }
        ensure!(edges.len() < LIMIT, "Board edge limit exceeded");
        let a = xy(n.one("start")?)?;
        let b = xy(n.one("end")?)?;
        let ends = [coords(n.one("start")?)?, coords(n.one("end")?)?];
        ensure!(a != b, "Collapsed board edge");
        locked |= layout::copper_locked(n)?;
        if n.atom(0)? != "gr_rect" {
            for (q, p) in [a, b].into_iter().zip(ends) {
                let (exact, count) = joins.entry((q.x, q.y)).or_insert((p, 0));
                ensure!(
                    *exact == p && *count < 2,
                    "Branch or unresolved board edge join"
                );
                *count += 1;
            }
        }
        match n.atom(0)? {
            "gr_arc" => arcs.push(arc(n, &mut edges)?),
            "gr_line" => {
                lines.push(ends);
                edges.push((a, b));
            }
            "gr_rect" => {
                layout::validate_rectangle(n)?;
                let [x, y] = ends;
                let (u, v) = ((x.0, y.1), (y.0, x.1));
                lines.extend([[x, u], [u, y], [y, v], [v, x]]);
                let c = Point::new(a.x, b.y);
                let d = Point::new(b.x, a.y);
                edges.extend([(a, c), (c, b), (b, d), (d, a)]);
            }
            other => bail!("Review unsupported board edge {other}"),
        }
    }
    ensure!(edges.len() <= LIMIT, "Board edge limit exceeded");
    ensure!(
        joins.values().all(|(_, count)| *count == 2),
        "Open board outline"
    );
    for (i, arc) in arcs.iter().enumerate() {
        ensure!(
            !lines.iter().any(|&l| arc.crosses_line(l))
                && !arcs[..i].iter().any(|other| arc.crosses_arc(other)),
            "Intersecting board arc"
        );
    }
    let mut rings = vec![];
    while let Some((first, mut end)) = edges.pop() {
        let mut points = vec![first];
        while end != first {
            points.push(end);
            let mut candidates = edges
                .iter()
                .enumerate()
                .filter(|&(_, &(a, b))| a == end || b == end);
            let (i, _) = candidates.next().context("Open board outline")?;
            ensure!(candidates.next().is_none(), "Branch in board outline");
            let (a, b) = edges.swap_remove(i);
            end = if a == end { b } else { a };
        }
        ensure!(
            crate::board_shape::valid_outline(&points),
            "Invalid board outline"
        );
        rings.push(points);
    }
    // A strictly contained ring cannot have the leftmost point.
    let i = rings
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| p.iter().map(|q| q.x).min())
        .context("No board outline")?
        .0;
    let mut points = rings.swap_remove(i);
    let origin = points
        .iter()
        .fold(points[0], |p, q| Point::new(p.x.min(q.x), p.y.min(q.y)));
    let local = |p: Point| Point::new(p.x - origin.x, p.y - origin.y);
    let native = |(x, y): Pair| -> Result<Point> { Ok(Point::new(mm(x)?, mm(y)?)) };
    points.iter_mut().for_each(|p| *p = local(*p));
    let mut profiles = vec![];
    for ring in rings {
        let mut curves = vec![];
        for a in &arcs {
            if ring.contains(&native(a.ends[0])?) {
                curves.push(a)
            }
        }
        let mut item = Primitive {
            id: Id::new_v4(),
            kind: Kind::Cutout,
            width: 1,
            face: Face::Mechanical,
            locked,
            points: ring.iter().copied().map(local).collect(),
            ..Default::default()
        };
        if !curves.is_empty() {
            // Require two outward semicircles with equal radii, joined
            // directly by parallel tangents. Reject all other curved holes.
            let [a, b] = curves.as_slice() else {
                bail!("Unsupported curved cutout")
            };
            let tangent = |a: &Arc, b: &Arc| -> bool {
                let v = sub(b.center, a.center);
                let len = norm(v);
                let angle = a.start + a.direction * a.sweep / 2.;
                len > EPS
                    && (a.sweep - std::f64::consts::PI).abs() * a.radius < EPS
                    && dot(v, (angle.cos(), angle.sin())) < 0.
                    && a.ends.iter().all(|&q| {
                        dot(sub(q, a.center), v).abs() < EPS * len
                            && b.ends.iter().any(|&r| {
                                norm(sub(sub(r, q), v)) < EPS
                                    && lines.iter().any(|l| *l == [q, r] || *l == [r, q])
                            })
                    })
            };
            ensure!(
                tangent(a, b) && tangent(b, a) && (a.radius - b.radius).abs() < EPS,
                "Unsupported curved cutout"
            );
            item.kind = Kind::Slot;
            item.points = vec![local(native(a.center)?), local(native(b.center)?)];
            item.width = mm(2. * a.radius)?;
        }
        ensure!(item.valid(), "Invalid internal board profile");
        profiles.push(item);
    }
    let board = eda_model::pcb::Board {
        outline: points,
        primitives: profiles,
        ..Default::default()
    };
    ensure!(
        crate::board_shape::valid_cuts(&board),
        "Multiple contours or invalid board outline"
    );
    Ok((origin, board.outline, board.primitives))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn curve(points: &str) -> Arc {
        arc(
            &Node::parse(&format!("(gr_arc {points})")).unwrap(),
            &mut Vec::new(),
        )
        .unwrap()
    }
    #[test]
    fn reject_intersections_between_chord_samples_even_at_adjacent_edges() {
        let a = curve("(start 40 40)(mid 55 39)(end 70 40)");
        let b = [(40., -40.), (40.5, -39.9335)];
        assert!(a.crosses_line(b));
        assert!(a.crosses_line([b[1], b[0]]));
        assert!(!a.crosses_line([(40., -40.), (40.5, -39.93)]));
        let upper = curve("(start -1 0)(mid 0 -1)(end 1 0)");
        assert!(upper.crosses_line([(-2., 1.), (2., 1.)]));
        assert!(!upper.crosses_line([(1., 0.), (1., -2.)]));
        assert!(!upper.crosses_arc(&curve("(start -1 0)(mid 0 1)(end 1 0)")));
        assert!(upper.crosses_arc(&curve("(start 1 0)(mid 0 -1)(end -1 0)")));
        assert!(upper.crosses_arc(&curve("(start 1 0)(mid 0 -1)(end 1 -2)")));
        assert!(upper.crosses_arc(&curve("(start -1 -0.5)(mid 0 0.5)(end 1 -0.5)")));
        assert!(!upper.crosses_arc(&curve("(start 1 0)(mid 2 1)(end 3 0)")));
    }
}
