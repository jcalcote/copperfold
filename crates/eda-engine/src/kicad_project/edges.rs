//! KiCad board contours. Keep true cardinal extrema as vertices.
mod intersections;
use super::*;
use eda_model::marks::{Curve, ProfileCurve, ProfileSpan};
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
    build_arc([coords("start")?, coords("mid")?, coords("end")?], edges)
}
fn build_arc([(x, y), (m, h), (a, b)]: [Pair; 3], edges: &mut Vec<(Point, Point)>) -> Result<Arc> {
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
    let mut prev = Point::new(mm(x)?, mm(y)?);
    let end = Point::new(mm(a)?, mm(b)?);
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
type Outline = (Point, Vec<Point>, Vec<Primitive>, Vec<ProfileSpan>);
pub(super) fn outline(doc: &Node) -> Result<Outline> {
    let mut controls = vec![];
    let nm = |(x, y): Pair| Point::new((x * 1e6).round() as i64, (y * 1e6).round() as i64);
    let mut record = |a: Point,
                      b: Point,
                      ends: [Pair; 2],
                      mid: Option<Pair>,
                      width,
                      locked,
                      join,
                      filled,
                      curve|
     -> Result<()> {
        let mut source_nm = vec![nm(ends[0])];
        source_nm.extend(mid.map(nm));
        source_nm.push(nm(ends[1]));
        let mid = mid
            .map(|(x, y)| -> Result<Point> { Ok(Point::new(mm(x)?, mm(y)?)) })
            .transpose()?;
        controls.push((
            a,
            b,
            ProfileSpan {
                id: Id::new_v4(),
                start: 0,
                end: 0,
                mid,
                source_nm,
                width,
                locked,
                join,
                filled,
                curve,
            },
        ));
        Ok(())
    };
    let mut edges = Vec::new();
    let mut arcs = vec![];
    let mut lines = vec![];
    let mut circles = vec![];
    let mut cubics = vec![];
    let mut joins = BTreeMap::new();

    for n in doc
        .items()
        .iter()
        .filter(|n| n.value("layer").ok() == Some("Edge.Cuts"))
    {
        if matches!(n.atom(0)?, "target" | "dimension") {
            continue;
        }
        ensure!(edges.len() < LIMIT, "Board edge limit exceeded");
        let lock = layout::copper_locked(n)?;
        let filled = matches!(n.value("fill").ok(), Some("yes" | "solid"));
        let width = if n.children("stroke").next().is_some() {
            Some(mm(n.one("stroke")?.scalar("width")?.parse()?)?)
        } else if n.children("width").next().is_some() {
            Some(mm(n.scalar("width")?.parse()?)?)
        } else {
            None
        };
        ensure!(width.is_none_or(|w| w >= 0), "Invalid edge width");
        let tag = n.atom(0)?;
        if tag == "gr_circle" {
            let center = xy(n.one("center")?)?;
            let rim = xy(n.one("end")?)?;
            let c = coords(n.one("center")?)?;
            circles.push((c, norm(sub(c, coords(n.one("end")?)?))));
            let path = Curve::Circle.path(&[center, rim]);
            ensure!(
                path.len() > 3 && path.len() + edges.len() <= LIMIT + 1,
                "Degenerate or oversized board circle"
            );
            edges.extend(path.windows(2).map(|p| (p[0], p[1])));
            record(
                rim,
                rim,
                [coords(n.one("center")?)?, coords(n.one("end")?)?],
                None,
                width,
                lock,
                false,
                filled,
                Some(ProfileCurve::Circle { center }),
            )?;
            continue;
        }
        let mut curve = None;
        let (a, b, ends) = if matches!(tag, "gr_poly" | "gr_curve") {
            let pts = n
                .one("pts")?
                .items()
                .iter()
                .skip(1)
                .map(|q| {
                    ensure!(
                        q.atom(0)? == "xy",
                        "Invalid or unsupported point on {tag} Edge.Cuts"
                    );
                    Ok((xy(q)?, coords(q)?))
                })
                .collect::<Result<Vec<_>>>()?;
            if tag == "gr_poly" {
                let mut count = pts.len();
                if pts.first() == pts.last() {
                    count = count.saturating_sub(1)
                }
                ensure!((3..=LIMIT).contains(&count), "Invalid board polygon");
                for i in 0..count {
                    let (a, x) = pts[i];
                    let (b, y) = pts[(i + 1) % count];
                    ensure!(a != b, "Collapsed board polygon edge");
                    lines.push([x, y]);
                    edges.push((a, b));
                    record(a, b, [x, y], None, width, lock, false, filled, None)?;
                }
                continue;
            }
            ensure!(pts.len() == 4, "Expected four cubic controls on Edge.Cuts");
            cubics.push([pts[0].1, pts[1].1, pts[2].1, pts[3].1]);
            curve = Some(ProfileCurve::Bezier {
                controls: [pts[1].0, pts[2].0],
            });
            (pts[0].0, pts[3].0, [pts[0].1, pts[3].1])
        } else {
            (
                xy(n.one("start")?)?,
                xy(n.one("end")?)?,
                [coords(n.one("start")?)?, coords(n.one("end")?)?],
            )
        };
        ensure!(a != b, "Collapsed board edge");
        if tag != "gr_rect" {
            for (q, p) in [a, b].into_iter().zip(ends) {
                let key = nm(p);
                let (_, _, count) = joins.entry((key.x, key.y)).or_insert((q, p, 0));
                ensure!(
                    *count < 2,
                    "Branch in board edge at {}, {} nm",
                    key.x,
                    -key.y
                );
                *count += 1;
            }
            let mid = if n.atom(0)? == "gr_arc" {
                Some(coords(n.one("mid")?)?)
            } else {
                None
            };
            record(a, b, ends, mid, width, lock, false, filled, curve)?;
        }
        match n.atom(0)? {
            "gr_curve" => {
                let pts = n
                    .one("pts")?
                    .children("xy")
                    .map(xy)
                    .collect::<Result<Vec<_>>>()?;
                let path = Curve::Bezier.path(&pts);
                ensure!(
                    path.len() >= 2 && path.len() + edges.len() <= LIMIT + 1,
                    "Degenerate or oversized board cubic"
                );
                edges.extend(path.windows(2).map(|p| (p[0], p[1])));
            }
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
                for ((a, b), ends) in [(a, c), (c, b), (b, d), (d, a)].into_iter().zip([
                    [x, u],
                    [u, y],
                    [y, v],
                    [v, x],
                ]) {
                    record(a, b, ends, None, width, lock, false, filled, None)?;
                    edges.push((a, b))
                }
            }
            other => bail!("Review unsupported board edge {other}"),
        }
    }
    ensure!(edges.len() <= LIMIT, "Board edge limit exceeded");
    // Only unmatched physical endpoints may be paired. A third candidate
    // within tolerance is ambiguous, even if one pair happens to be closer.
    let mut trims = vec![];
    let open = joins
        .iter()
        .filter(|(_, (_, _, n))| *n == 1)
        .collect::<Vec<_>>();
    for (i, &(&(x, y), &(a, p, _))) in open.iter().enumerate() {
        let mut near = open.iter().enumerate().filter(|&(j, &(&(u, v), _))| {
            i != j
                && x.abs_diff(u) <= 10000
                && y.abs_diff(v) <= 10000
                && (x - u).pow(2) + (y - v).pow(2) <= 10000i64.pow(2)
        });
        let Some((j, &(_, &(b, q, _)))) = near.next() else {
            bail!("Open board outline at {x}, {} nm", -y)
        };
        ensure!(
            near.next().is_none(),
            "Ambiguous board join at {x}, {} nm",
            -y
        );
        if i < j {
            // If one line ends *inside* the other, adding a straight
            // interval would retrace the overhang. Trim only that exact
            // collinear part in the derived contour, retaining both originals.
            let mut trim = None;
            for (from, to, at, target) in [(p, q, a, b), (q, p, b, a)] {
                let Some(k) = lines.iter().position(|l| l.contains(&from)) else {
                    continue;
                };
                let Some(j) = lines.iter().position(|l| l.contains(&to)) else {
                    continue;
                };
                let [x, y] = lines[k];
                let far = if x == from { y } else { x };
                let [u, v] = lines[j];
                let other = if u == to { v } else { u };
                let vector = |a, b| {
                    let a = nm(a);
                    let b = nm(b);
                    (i128::from(a.x - b.x), i128::from(a.y - b.y))
                };
                let (dx, dy) = vector(to, from);
                let (rx, ry) = vector(far, to);
                let (tx, ty) = vector(other, to);
                if dx * ry == dy * rx && dx * rx + dy * ry > 0 {
                    ensure!(
                        dx * ty != dy * tx && trim.is_none(),
                        "Ambiguous overlap near {from:?}"
                    );
                    trim = Some((k, from, to, at, target));
                }
            }
            if let Some((k, from, to, at, target)) = trim {
                let [u, v] = lines[k];
                for (idx, &[c, d]) in lines.iter().enumerate() {
                    if idx == k || [c, d].contains(&to) {
                        continue;
                    }
                    let point = |(x, y)| crate::geometry::P {
                        x: x * 1e6,
                        y: y * 1e6,
                    };
                    ensure!(
                        !crate::geometry::segments_intersect(
                            point(from),
                            point(to),
                            point(c),
                            point(d)
                        ),
                        "Crossing near overlap {from:?}"
                    );
                }
                let start = Point::new(mm(u.0)?, mm(u.1)?);
                let end = Point::new(mm(v.0)?, mm(v.1)?);
                let edge = edges
                    .iter_mut()
                    .find(|e| **e == (start, end))
                    .context("Unresolved overlap")?;
                if from == u {
                    edge.0 = target;
                    lines[k][0] = to
                } else {
                    edge.1 = target;
                    lines[k][1] = to
                }
                trims.push((at, target));
                record(target, target, [p, q], None, None, false, true, false, None)?;
                continue;
            }
            lines.push([p, q]);
            if a != b {
                edges.push((a, b));
            }
            record(a, b, [p, q], None, None, false, true, false, None)?;
        }
    }
    ensure!(edges.len() <= LIMIT, "Board edge limit exceeded");
    for ((_, _, span), cubic) in controls
        .iter_mut()
        .filter(|(_, _, s)| matches!(s.curve, Some(ProfileCurve::Bezier { .. })))
        .zip(&cubics)
    {
        span.source_nm = cubic.iter().copied().map(nm).collect();
    }
    for (at, target) in trims {
        for (a, b, _) in &mut controls {
            if *a == at {
                *a = target
            }
            if *b == at {
                *b = target
            }
        }
    }
    // Check source intervals as well as rounded contours, including joins
    // too short to add a distinct sample on the native grid.
    for (i, &[a, b]) in lines.iter().enumerate() {
        for &[c, d] in &lines[..i] {
            if [a, b].iter().any(|v| [c, d].contains(v)) {
                continue;
            }
            let point = |(x, y)| crate::geometry::P {
                x: x * 1e6,
                y: y * 1e6,
            };
            ensure!(
                !crate::geometry::segments_intersect(point(a), point(b), point(c), point(d)),
                "Intersecting board edges near {a:?}"
            )
        }
    }
    for (i, arc) in arcs.iter().enumerate() {
        ensure!(
            !lines.iter().any(|&l| arc.crosses_line(l))
                && !arcs[..i].iter().any(|other| arc.crosses_arc(other)),
            "Intersecting board arc"
        );
    }
    intersections::check(&lines, &arcs, &circles, &cubics)?;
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
        let first = points
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| (p.x, p.y))
            .unwrap()
            .0;
        points.rotate_left(first);
        if (points[1].x, points[1].y) > (points.last().unwrap().x, points.last().unwrap().y) {
            points[1..].reverse()
        }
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
    let spans = |ring: &[Point]| -> Vec<ProfileSpan> {
        let index = |q: Point| ring.iter().position(|&p| p == q);
        controls
            .iter()
            .filter_map(|(a, b, source)| {
                let mut span = source.clone();
                span.start = index(*a)?;
                span.end = index(*b)?;
                match &mut span.curve {
                    Some(ProfileCurve::Circle { center }) => *center = local(*center),
                    Some(ProfileCurve::Bezier { controls }) => {
                        let path = Curve::Bezier.path(&[*a, controls[0], controls[1], *b]);
                        if path.get(1) != Some(&ring[(span.start + 1) % ring.len()]) {
                            std::mem::swap(&mut span.start, &mut span.end);
                            controls.reverse();
                        }
                        *controls = controls.map(local);
                    }
                    None => (),
                }
                span.mid = span.mid.map(local);
                Some(span)
            })
            .collect()
    };
    let outer = spans(&points);
    points.iter_mut().for_each(|p| *p = local(*p));
    let mut profiles = vec![];
    for ring in rings {
        let mut curves = vec![];
        for a in &arcs {
            if ring.contains(&native(a.ends[0])?) {
                curves.push(a)
            }
        }
        let profile = spans(&ring);
        let locked = profile.iter().any(|s| s.locked);
        let mut item = Primitive {
            id: Id::new_v4(),
            kind: Kind::Cutout,
            width: profile
                .iter()
                .filter_map(|s| s.width)
                .max()
                .unwrap_or(1)
                .max(1),
            profile,
            face: Face::Mechanical,
            locked,
            points: ring.iter().copied().map(local).collect(),
            ..Default::default()
        };
        if let [a, b] = curves.as_slice()
            && item.profile.len() == 4
        {
            // Require two outward semicircles with equal radii, joined
            // directly by parallel tangents. Reject all other curved holes.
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
            if tangent(a, b) && tangent(b, a) && (a.radius - b.radius).abs() < EPS {
                let tangencies = [
                    native(a.ends[0])?,
                    native(a.ends[1])?,
                    native(b.ends[0])?,
                    native(b.ends[1])?,
                ];
                for span in &mut item.profile {
                    for index in [&mut span.start, &mut span.end] {
                        *index = tangencies
                            .iter()
                            .position(|&p| p == ring[*index])
                            .context("Missing slot tangency")?;
                    }
                }
                item.kind = Kind::Slot;
                item.points = vec![local(native(a.center)?), local(native(b.center)?)];
                item.width = mm(2. * a.radius)?;
            }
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
    Ok((origin, board.outline, board.primitives, outer))
}

/// Editing an endpoint changes the shared vertex. Dragging one interior
/// sample supplies a new through-point for that arc, never a kink.
fn revise(old: &[Point], next: &mut Vec<Point>, spans: &mut [ProfileSpan]) -> Result<()> {
    if old == next || spans.is_empty() {
        return Ok(());
    }
    let n = old.len();
    ensure!(
        next.len() == n && n > 2 && n <= LIMIT,
        "Edit profile endpoints or one arc through-point"
    );
    ensure!(
        next.iter()
            .all(|p| p.x.unsigned_abs() <= 40_000_000_000 && p.y.unsigned_abs() <= 40_000_000_000),
        "Unsafe edge coordinate"
    );
    let mut sampled = vec![None; n];
    let mut covered = vec![false; n];
    let mut arcs = vec![];
    let mut lines = vec![];
    let pair = |p: Point| (p.x as f64 * 0.00000254, p.y as f64 * 0.00000254);
    let delta = |i: usize| Point::new(next[i].x - old[i].x, next[i].y - old[i].y);
    if let [s] = spans
        && let Some(ProfileCurve::Circle { center }) = &mut s.curve
    {
        ensure!(!s.locked, "Locked board circle");
        let d = delta(0);
        let rim = if (1..n).all(|i| delta(i) == d) {
            center.x += d.x;
            center.y += d.y;
            next[s.start]
        } else {
            let mut changed = (0..n).filter(|&i| old[i] != next[i]);
            let i = changed.next().context("Missing radius handle")?;
            ensure!(
                changed.next().is_none(),
                "Adjust a single circle radius handle"
            );
            next[i]
        };
        let mut ring = Curve::Circle.path(&[*center, rim]);
        ring.pop();
        ensure!(
            ring.len() <= LIMIT && crate::board_shape::valid_outline(&ring),
            "Invalid board circle"
        );
        s.start = 0;
        s.end = 0;
        *next = ring;
        return Ok(());
    }
    let mut total = 0;
    for s in spans.iter_mut() {
        let (mut a, mut b) = (s.start, s.end);
        ensure!(a < n && b < n, "Invalid span");
        if s.join {
            ensure!(
                delta(a) == delta(b),
                "Cannot change an imported closure interval"
            );
        }
        if a == b {
            ensure!(s.join, "Collapsed edge");
            continue;
        }
        if (b + 1) % n == a && s.mid.is_none() && s.curve.is_none() {
            std::mem::swap(&mut a, &mut b)
        }
        if let Some(m) = s.mid {
            // The through-point lies on one of the two paths between the endpoints.
            let left = |q: Point| {
                let x = (old[b].x - old[a].x) as f64;
                let y = (old[b].y - old[a].y) as f64;
                x * (q.y - old[a].y) as f64 - y * (q.x - old[a].x) as f64
            };
            if left(m) * left(old[(a + 1) % n]) <= 0. {
                std::mem::swap(&mut a, &mut b)
            }
        }
        let steps = (n + b - a) % n;
        let changed = (1..steps)
            .map(|k| (a + k) % n)
            .filter(|&i| old[i] != next[i])
            .collect::<Vec<_>>();
        let moved =
            delta(a) != Point::default() || delta(b) != Point::default() || !changed.is_empty();
        ensure!(!(moved && s.locked), "Locked profile");
        for i in 0..steps {
            ensure!(!covered[(a + i) % n], "Overlapping profile");
            covered[(a + i) % n] = true
        }
        let mut path = vec![next[a]];
        if let Some(ProfileCurve::Bezier { controls }) = &mut s.curve {
            let d = delta(a);
            if (1..=steps).all(|i| delta((a + i) % n) == d) {
                for c in controls.iter_mut() {
                    c.x += d.x;
                    c.y += d.y
                }
            } else if let [i] = changed[..] {
                // Adjust the control with the larger Bernstein weight so
                // that the dragged parameter passes through the cursor.
                let t = ((n + i - a) % n) as f64 / steps as f64;
                let w = 3. * t * (1. - t) * t.max(1. - t);
                let c = &mut controls[usize::from(t > 0.5)];
                c.x += (delta(i).x as f64 / w).round() as i64;
                c.y += (delta(i).y as f64 / w).round() as i64;
            } else {
                ensure!(changed.is_empty(), "Adjust one cubic point")
            }
            path = Curve::Bezier.path(&[next[a], controls[0], controls[1], next[b]]);
            ensure!(path.len() >= 2, "Invalid board cubic");
            path.pop();
        } else if let Some(mid) = &mut s.mid {
            if moved {
                let d = delta(a);
                if (1..=steps).all(|i| delta((a + i) % n) == d) {
                    mid.x += d.x;
                    mid.y += d.y
                } else if let [i] = changed[..] {
                    *mid = next[i]
                } else {
                    ensure!(changed.is_empty(), "Adjust a single through-point")
                }
            }
            let mut edges = vec![];
            arcs.push(build_arc(
                [pair(next[a]), pair(*mid), pair(next[b])],
                &mut edges,
            )?);
            if moved {
                path = edges.iter().map(|e| e.0).collect()
            } else {
                path = (0..steps).map(|i| old[(a + i) % n]).collect()
            }
        } else {
            ensure!(steps == 1, "Invalid line");
            lines.push([pair(next[a]), pair(next[b])]);
        }
        total += path.len();
        ensure!(total <= LIMIT, "Profile too large");
        sampled[a] = Some(path);
    }
    for (i, arc) in arcs.iter().enumerate() {
        ensure!(
            !lines.iter().any(|&l| arc.crosses_line(l))
                && !arcs[..i].iter().any(|o| arc.crosses_arc(o)),
            "Intersecting board arc"
        )
    }
    let mut index = vec![0; n];
    let mut out = vec![];
    for (i, path) in sampled.into_iter().enumerate() {
        index[i] = out.len();
        if let Some(mut path) = path {
            out.append(&mut path)
        }
    }
    ensure!(
        covered.into_iter().all(|c| c) && crate::board_shape::valid_outline(&out),
        "Invalid outline"
    );
    for s in spans {
        s.start = index[s.start];
        s.end = index[s.end]
    }
    *next = out;
    Ok(())
}
pub(crate) fn refresh(
    before: &eda_model::pcb::Board,
    board: &mut eda_model::pcb::Board,
) -> Result<()> {
    revise(
        &before.outline,
        &mut board.outline,
        &mut board.drawings.outline,
    )?;
    for p in board
        .primitives
        .iter_mut()
        .filter(|p| p.cut() && !p.profile.is_empty())
    {
        if let Some(old) = before.primitives.iter().find(|q| q.id == p.id) {
            ensure!(
                p.profile == old.profile && p.corner_radii.is_empty(),
                "Invalid cutout control change"
            );
            if p.kind == Kind::Slot {
                ensure!(
                    old.kind == Kind::Slot && p.points.len() == 2,
                    "Invalid slot edit"
                );
                if p.points != old.points || p.width != old.width {
                    ensure!(!p.profile.iter().any(|s| s.locked), "Locked slot");
                    for span in &mut p.profile {
                        if let Some(mid) = &mut span.mid {
                            let i = span.start / 2;
                            let (a, b) = (p.points[i], p.points[1 - i]);
                            let x = a.x as f64 - b.x as f64;
                            let y = a.y as f64 - b.y as f64;
                            let factor = p.width as f64 * 0.5 / x.hypot(y);
                            *mid = Point::new(
                                a.x + (x * factor).round() as i64,
                                a.y + (y * factor).round() as i64,
                            )
                        }
                    }
                }
            } else {
                revise(&old.points, &mut p.points, &mut p.profile)?;
            }
        }
    }
    if before.outline != board.outline
        || before
            .primitives
            .iter()
            .filter(|p| p.cut())
            .ne(board.primitives.iter().filter(|p| p.cut()))
    {
        intersections::native(board)?;
    }
    Ok(())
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
#[cfg(test)]
mod closure_tests {
    use super::*;
    fn fixture(gap: i32, reverse: bool) -> Node {
        let corner = gap as f64 / 1e6;
        let mut lines = vec![];
        for (a, b, mid) in [
            ("0 0", "30 0", "(mid 15 -2)"),
            ("30 0", "30 20", ""),
            ("30 20", "0 20", ""),
            ("0 20", &format!("{corner} 0"), ""),
        ] {
            let kind = if mid.is_empty() { "gr_line" } else { "gr_arc" };
            let (a, b) = if reverse { (b, a) } else { (a, b) };
            lines.push(format!(
                "({kind}(start {a}){mid}(end {b})(layer Edge.Cuts))"
            ));
        }
        if reverse {
            lines.reverse()
        }
        Node::parse(&format!("(board {})", lines.join(""))).unwrap()
    }
    #[test]
    fn bounded_repairs_preserve_authored_endpoints_in_either_direction() {
        for nm in [0, 1, 33, 9999, 10000, 10001, 20000] {
            let a = outline(&fixture(nm, false));
            let b = outline(&fixture(nm, true));
            if nm > 10000 {
                assert!(a.is_err() && b.is_err());
                continue;
            }
            let (_, points, _, spans) = a.unwrap();
            assert_eq!(points, b.unwrap().1);
            assert_eq!(
                spans.iter().filter(|s| s.join).count(),
                usize::from(nm != 0)
            );
            let mut edited = points.clone();
            let mut changed = spans.clone();
            let arc = spans.iter().find(|s| s.mid.is_some()).unwrap();
            edited[arc.start].x += 13;
            if nm == 0 {
                revise(&points, &mut edited, &mut changed).unwrap();
                assert!(crate::board_shape::valid_outline(&edited));
                assert_eq!(changed.iter().find(|s| s.mid.is_some()).unwrap().id, arc.id);
            } else if nm >= 33 {
                assert!(revise(&points, &mut edited, &mut changed).is_err())
            }
        }
    }
    #[test]
    fn reject_ambiguous_endpoints_and_repaired_crossings() {
        for extra in [
            "(gr_line(start 0.005 0)(end 0.006 0)(layer Edge.Cuts))",
            "(gr_line(start 0 0)(end 0 10)(layer Edge.Cuts))",
            "(gr_rect(start 0.002 -1)(end 0.006 1)(layer Edge.Cuts))",
        ] {
            let mut doc = fixture(10000, false);
            let Node::List(ref mut list) = doc else {
                unreachable!()
            };
            list.push(Node::parse(extra).unwrap());
            assert!(outline(&doc).is_err());
        }
    }
}
