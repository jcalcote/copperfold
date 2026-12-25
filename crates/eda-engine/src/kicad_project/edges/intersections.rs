//! Source topology is independent of plotting tolerance. Cubics and rational
//! circular quadrants are enclosed by their control hulls. Separate those
//! hulls or subdivide, never use a display chord as evidence of clearance.
use super::*;

// Millimetres. Below the 0.00164 nm clearance at (45.018, 43.000081)
// on a two-millimetre circle centered at (45,45).
const TOL: f64 = 2e-11;
type Cubic = [Pair; 4];

#[derive(Clone, Copy)]
struct Segment {
    controls: Cubic,
    weights: [f64; 4],
}
impl Segment {
    fn plain(controls: Cubic) -> Self {
        Self {
            controls,
            weights: [1.; 4],
        }
    }
    fn split(self) -> [Self; 2] {
        let mut left = self;
        let mut right = self;
        let mut work = self;
        for j in 1..4 {
            for i in 0..4 - j {
                let sum = work.weights[i] + work.weights[i + 1];
                let a = work.controls[i];
                work.controls[i] = step(a, sub(work.controls[i + 1], a), work.weights[i + 1] / sum);
                work.weights[i] = sum * 0.5;
            }
            left.controls[j] = work.controls[0];
            left.weights[j] = work.weights[0];
            right.controls[3 - j] = work.controls[3 - j];
            right.weights[3 - j] = work.weights[3 - j];
        }
        [left, right]
    }
    fn ends(self) -> [Pair; 2] {
        [self.controls[0], self.controls[3]]
    }
    fn range(self, axis: Pair, origin: Pair) -> Pair {
        self.controls
            .into_iter()
            .map(|p| dot(sub(p, origin), axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| {
                (lo.min(q), hi.max(q))
            })
    }
    fn span(self) -> f64 {
        self.controls
            .into_iter()
            .map(|q| norm(sub(q, self.controls[0])))
            .fold(0., f64::max)
    }
    fn separated(self, b: Self, shared: &[Pair]) -> bool {
        let test = |axis: Pair| {
            let length = norm(axis);
            if length == 0. {
                return false;
            }
            let origin = self.controls[0];
            let (l, h) = self.range(axis, origin);
            let (u, v) = b.range(axis, origin);
            if l - v > TOL * length || u - h > TOL * length {
                return true;
            }
            // At a common endpoint, sharing just a supporting line is
            // harmless if the open interiors lie strictly apart. All
            // interior Bernstein weights are positive.
            if shared.is_empty() || h > u && v > l || h == l && u == v {
                return false;
            }
            let boundary = if h <= u { h } else { v };
            let safe = |s: Self, min, max| {
                min == max
                    || s.ends()
                        .into_iter()
                        .all(|p| dot(sub(p, origin), axis) != boundary || shared.contains(&p))
            };
            safe(self, l, h) && safe(b, u, v)
        };
        if test((1., 0.)) || test((0., 1.)) {
            return true;
        }
        for p in [self.controls, b.controls] {
            for i in 1..4 {
                for j in 0..i {
                    let (x, y) = sub(p[i], p[j]);
                    if test((-y, x)) {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn disjoint(self, b: Self, shared: &[Pair], budget: &mut usize, depth: usize) -> Result<bool> {
        if self.separated(b, shared) {
            return Ok(true);
        }
        ensure!(
            *budget > 0 && depth < 108,
            "Ambiguous Edge.Cuts curve contact near {:?}",
            self.controls[0]
        );
        *budget -= 1;
        let (larger, smaller) = if self.span() >= b.span() {
            (self, b)
        } else {
            (b, self)
        };
        if larger.span() <= TOL {
            return Ok(false);
        }
        for piece in larger.split() {
            if !piece.disjoint(smaller, shared, budget, depth + 1)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn check(self, other: Self, allow_endpoints: bool, budget: &mut usize) -> Result<()> {
        let common = self
            .ends()
            .into_iter()
            .filter(|p| allow_endpoints && other.ends().contains(p))
            .collect::<Vec<_>>();
        ensure!(
            self.disjoint(other, &common, budget, 0)?,
            "Intersecting Edge.Cuts curves near {:?}",
            self.controls[0]
        );
        Ok(())
    }
    fn simple(self, budget: &mut usize, depth: usize) -> Result<()> {
        // A strictly monotone projection precludes a self-intersection.
        let d = sub(self.controls[3], self.controls[0]);
        if norm(d) > 0.
            && self
                .controls
                .windows(2)
                .all(|p| dot(sub(p[1], p[0]), d) >= 0.)
        {
            return Ok(());
        }
        ensure!(
            *budget > 0 && depth < 48,
            "Ambiguous Edge.Cuts cubic near {:?}",
            self.controls[0]
        );
        *budget -= 1;
        let [a, b] = self.split();
        a.check(b, true, budget)?;
        a.simple(budget, depth + 1)?;
        b.simple(budget, depth + 1)
    }
}

// Exact positive-weight rational quadratic on each interval of at most
// ninety degrees, elevated to a rational cubic for the common subdivision.
fn circular(
    center: Pair,
    radius: f64,
    start: f64,
    sweep: f64,
    ends: Option<[Pair; 2]>,
) -> Vec<Segment> {
    let count = (sweep.abs() / FRAC_PI_2).ceil().max(1.) as usize;
    let delta = sweep / count as f64;
    let w = (delta * 0.5).cos();
    let point = |a: f64, r: f64| step(center, (a.cos(), a.sin()), r);
    (0..count)
        .map(|i| {
            let a = start + i as f64 * delta;
            let p = ends
                .filter(|_| i == 0)
                .map_or_else(|| point(a, radius), |e| e[0]);
            let q = ends
                .filter(|_| i + 1 == count)
                .map_or_else(|| point(a + delta, radius), |e| e[1]);
            let ctrl = point(a + delta * 0.5, radius / w);
            let elevate = |p| step(p, sub(ctrl, p), 2. * w / (1. + 2. * w));
            let weight = (1. + 2. * w) / 3.;
            Segment {
                controls: [p, elevate(p), elevate(q), q],
                weights: [1., weight, weight, 1.],
            }
        })
        .collect()
}

pub(super) fn check(
    lines: &[[Pair; 2]],
    arcs: &[Arc],
    circles: &[(Pair, f64)],
    cubics: &[Cubic],
) -> Result<()> {
    let mut budget = 250_000;
    for (i, &(center, r)) in circles.iter().enumerate() {
        for &[a, b] in lines {
            let v = sub(b, a);
            let t = (dot(sub(center, a), v) / dot(v, v)).clamp(0., 1.);
            let near = norm(sub(step(a, v, t), center));
            let far = norm(sub(a, center)).max(norm(sub(b, center)));
            ensure!(
                near > r + TOL || far < r - TOL,
                "Intersecting Edge.Cuts circle at {center:?}"
            );
        }
        for &(c, s) in &circles[..i] {
            let d = norm(sub(c, center));
            ensure!(
                d > r + s + TOL || d < (r - s).abs() - TOL,
                "Intersecting Edge.Cuts circles at {center:?}"
            );
        }
        for arc in arcs {
            let d = sub(center, arc.center);
            let mut low = f64::INFINITY;
            let mut high = 0_f64;
            let mut add = |v: f64| {
                low = low.min(v);
                high = high.max(v)
            };
            for e in arc.ends {
                add(norm(sub(center, e)))
            }
            if norm(d) > TOL {
                for sign in [1., -1.] {
                    let p = step(arc.center, d, sign * arc.radius / norm(d));
                    if arc.contains(p) {
                        add(norm(sub(center, p)))
                    }
                }
            }
            ensure!(
                low > r + TOL || high < r - TOL,
                "Intersecting Edge.Cuts arc and circle at {center:?}"
            );
        }
    }
    if cubics.is_empty() {
        return Ok(());
    }
    let mut circular_segments = vec![];
    for a in arcs {
        circular_segments.extend(
            circular(
                a.center,
                a.radius,
                a.start,
                a.sweep * a.direction,
                Some(a.ends),
            )
            .into_iter()
            .map(|s| (s, Some(a.ends))),
        );
    }
    for &(center, r) in circles {
        circular_segments.extend(
            circular(center, r, 0., TAU, None)
                .into_iter()
                .map(|s| (s, None)),
        );
    }
    for (i, &controls) in cubics.iter().enumerate() {
        let c = Segment::plain(controls);
        c.simple(&mut budget, 0)?;
        for &[a, b] in lines {
            c.check(Segment::plain([a, a, b, b]), true, &mut budget)?
        }
        for &(piece, ends) in &circular_segments {
            let shared = ends.is_some_and(|v| {
                v.iter()
                    .any(|e| c.ends().contains(e) && piece.ends().contains(e))
            });
            c.check(piece, shared, &mut budget)?;
        }
        for &q in &cubics[..i] {
            c.check(Segment::plain(q), true, &mut budget)?
        }
    }
    Ok(())
}

pub(super) fn native(board: &eda_model::pcb::Board) -> Result<()> {
    let has_curve = |s: &ProfileSpan| s.curve.is_some();
    if !board
        .drawings
        .outline
        .iter()
        .chain(board.primitives.iter().flat_map(|p| &p.profile))
        .any(has_curve)
    {
        return Ok(());
    }
    let pair = |p: Point| (p.x as f64 * 0.00000254, p.y as f64 * 0.00000254);
    let mut lines = vec![];
    let mut arcs = vec![];
    let mut circles = vec![];
    let mut cubics = vec![];
    let mut gather = |points: &[Point], spans: &[ProfileSpan]| -> Result<()> {
        if spans.is_empty() {
            lines.extend(
                points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(&a, &b)| [pair(a), pair(b)]),
            );
        }
        for span in spans {
            let a = pair(*points.get(span.start).context("Invalid profile start")?);
            let b = pair(*points.get(span.end).context("Invalid profile end")?);
            match span.curve {
                Some(ProfileCurve::Circle { center }) => {
                    circles.push((pair(center), norm(sub(a, pair(center)))))
                }
                Some(ProfileCurve::Bezier { controls: [c, d] }) => {
                    cubics.push([a, pair(c), pair(d), b])
                }
                None => {
                    if let Some(mid) = span.mid {
                        arcs.push(build_arc([a, pair(mid), b], &mut vec![])?)
                    } else if a != b {
                        lines.push([a, b])
                    }
                }
            }
        }
        Ok(())
    };
    gather(&board.outline, &board.drawings.outline)?;
    for p in board.primitives.iter().filter(|p| p.cut()) {
        if p.kind == Kind::Slot || p.profile.is_empty() {
            gather(&p.path(), &[])?
        } else {
            gather(&p.points, &p.profile)?
        }
    }
    check(&lines, &arcs, &circles, &cubics)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contacts_between_display_chords() {
        let test = |a: &str, x: &str, y: &str, limit: i32| {
            for nm in [limit - 1, limit, limit + 1, limit + 50] {
                let y2 = if a.contains("circle") {
                    43. + nm as f64 * 1e-6
                } else {
                    45.25 - nm as f64 * 1e-6
                };
                let start = if a.contains("circle") { 42 } else { 46 };
                let doc=Node::parse(&format!("(board(gr_rect(start 40 40)(end 70 60)(layer Edge.Cuts)){a}(gr_rect(start {x} {start})(end {y} {y2:.6})(layer Edge.Cuts)))")).unwrap();
                let got = outline(&doc);
                assert_eq!(
                    got.is_ok(),
                    nm <= limit,
                    "{a} with {nm} nm: {:?}",
                    got.err()
                );
            }
        };
        test(
            "(gr_circle(center 45 45)(end 47 45)(layer Edge.Cuts))",
            "45.018",
            "45.030",
            81,
        );
        test(
            "(gr_curve(pts(xy 43 43)(xy 40 46)(xy 46 46)(xy 46 43))(layer Edge.Cuts))(gr_line(start 46 43)(end 43 43)(layer Edge.Cuts))",
            "43.394",
            "43.398",
            71,
        );
    }
    #[test]
    fn tangency_crossing_and_shared_endpoints() {
        let circle = ((0., 0.), 1.);
        let tangent = [(-2., 1.), (2., 1.)];
        assert!(check(&[tangent], &[], &[circle], &[]).is_err());
        assert!(check(&[], &[], &[circle, ((2., 0.), 1.)], &[]).is_err());
        assert!(check(&[], &[], &[circle, ((2.000001, 0.), 1.)], &[]).is_ok());
        let arc = build_arc([(-1., 0.), (0., 1.), (1., 0.)], &mut vec![]).unwrap();
        assert!(check(&[], std::slice::from_ref(&arc), &[((0., 2.), 1.)], &[]).is_err());
        let horizontal = [(-2., 1.), (-1., 1.), (1., 1.), (2., 1.)];
        assert!(check(&[], &[], &[circle], &[horizontal]).is_err());
        assert!(check(&[], &[arc], &[], &[horizontal]).is_err());
        let arch = [(-2., -2.), (-1., 2.), (1., 2.), (2., -2.)];
        assert!(check(&[], &[], &[], &[arch, horizontal]).is_err());
        let other = [(2., -2.), (3., -1.), (4., -1.), (5., 0.)];
        assert!(check(&[], &[], &[], &[arch, other]).is_ok());
        let recross = [(2., -2.), (1., 5.), (-1., -5.), (-2., 0.)];
        assert!(check(&[], &[], &[], &[arch, recross]).is_err());
    }
}
