//! Bounded, via-free routing of an explicit airwire selection.
use super::{Graph, Proposal, Terminal, trial};
use crate::{Coordinate, EngineError, RouteLeg, checks, signals};
use eda_model::{Id, Layer, Point, ProjectState, Track, Unit, stack::native_um as u};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seed_tracks: Vec<Id>,
    pub connections: Vec<(Id, Point, Point)>,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub guide: Vec<Point>,
    #[serde(default)]
    pub width_um: u32,
}
#[derive(Debug, Serialize)]
pub struct Review {
    pub tracks: Vec<Track>,
    pub completed: usize,
    pub pairs: usize,
}
type Result<T> = std::result::Result<T, String>;
fn distance(a: Point, b: Point) -> f64 {
    ((a.x - b.x) as f64).hypot((a.y - b.y) as f64)
}
fn corridor(req: &Request, a: Point, b: Point) -> Vec<Point> {
    let mut g = req.guide.clone();
    if g.is_empty() {
        return g;
    }
    if distance(a, g[0]) + distance(b, *g.last().unwrap())
        > distance(b, g[0]) + distance(a, *g.last().unwrap())
    {
        g.reverse()
    }
    g.insert(0, a);
    g.push(b);
    // Keep explicit entry and exit indices even when a terminal is on the guide.
    g
}
// Each capsule is convex. Prove coverage of whole segments, never just the
// vertices. At joins subdivide conservatively until both ends share a capsule.
fn covered(g: &[Point], a: Point, b: Point, margin: f64, depth: u8) -> bool {
    use crate::geometry::{Shape, separation};
    if g.windows(2).any(|w| {
        let tube = Shape::Capsule(w[0].into(), w[1].into(), margin);
        [a, b]
            .into_iter()
            .all(|p| separation(tube, Shape::Circle(p.into(), 0.)) <= 0.)
    }) {
        return true;
    }
    if depth == 0 {
        return false;
    }
    let mid = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    mid != a
        && mid != b
        && covered(g, a, mid, margin, depth - 1)
        && covered(g, mid, b, margin, depth - 1)
}
fn fits(g: &[Point], width: u32, track: i64, path: &[Point]) -> bool {
    if g.is_empty() {
        return true;
    }
    let gap = (u(width) - track) as f64 / 2.;
    gap >= 0. && path.windows(2).all(|w| covered(g, w[0], w[1], gap, 14))
}
fn shift(p: Point, vertical: bool, d: i64) -> Point {
    if vertical {
        Point::new(p.x + d, p.y)
    } else {
        Point::new(p.x, p.y + d)
    }
}
fn elbow(v: &mut Vec<Point>, b: Point, first: bool) {
    let a = *v.last().unwrap();
    let (x, y) = (b.x - a.x, b.y - a.y);
    let d = x.abs().min(y.abs());
    if d != 0 && x.abs() != y.abs() {
        v.push(if first {
            Point::new(a.x + x.signum() * d, a.y + y.signum() * d)
        } else {
            Point::new(b.x - x.signum() * d, b.y - y.signum() * d)
        });
    }
    if a != b {
        v.push(b)
    }
}
fn paths(a: Point, b: Point, g: &[Point], d: i64, width: u32, track: i64) -> Vec<Vec<Point>> {
    let vertical = (b.x - a.x).abs() < (b.y - a.y).abs();
    let mut paths = vec![];
    for first in [true, false] {
        let mut v = vec![a];
        if !g.is_empty() {
            let spine = &g[1..g.len() - 1];
            elbow(&mut v, shift(spine[0], vertical, d), first);
            let entry = v.len() - 1;
            for &q in &spine[1..] {
                elbow(&mut v, shift(q, vertical, d), first)
            }
            // Neither outside lead can cover an excursion along the run.
            if !fits(spine, width, track, &v[entry..]) {
                continue;
            }
            elbow(&mut v, b, !first);
        } else if d == 0 {
            elbow(&mut v, b, first)
        } else {
            let mut q = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
            q = shift(q, vertical, d);
            elbow(&mut v, q, first);
            elbow(&mut v, b, !first);
        }
        // Drop only redundant forward vertices. Never hide a reversal.
        let mut clean: Vec<Point> = vec![];
        for q in v {
            while clean.len() >= 2 {
                let b = clean[clean.len() - 1];
                let a = clean[clean.len() - 2];
                let (x, y) = ((b.x - a.x) as i128, (b.y - a.y) as i128);
                let (dx, dy) = ((q.x - b.x) as i128, (q.y - b.y) as i128);
                if x * dy != y * dx || x * dx + y * dy <= 0 {
                    break;
                }
                clean.pop();
            }
            clean.push(q)
        }
        let v = clean;
        if !paths.contains(&v) {
            paths.push(v)
        }
    }
    paths
}
fn offsets() -> impl Iterator<Item = i32> {
    std::iter::once(0).chain(
        [250, 500, 750, 1000, 1500, 2000, 3000, 4000, 6000, 8000]
            .into_iter()
            .flat_map(|i| [i, -i]),
    )
}
fn access(g: &Graph, t: Terminal, l: Layer, other: Terminal) -> Vec<Point> {
    let mut v: Vec<_> = g
        .terminals
        .iter()
        .filter(|p| p.group == t.group && p.layers & l.bit() != 0)
        .map(|p| p.position)
        .collect();
    v.sort_by(|a, b| distance(*a, other.position).total_cmp(&distance(*b, other.position)));
    v.dedup();
    v.truncate(3);
    v
}
// The user draws the middle of the corridor. Connect its ends to exact
// contacts using the same octilinear entry and exit as the first candidate.
fn with_leads(guide: &[Point]) -> Vec<Point> {
    if guide.len() < 3 {
        return guide.to_vec();
    }
    let mut spine = vec![guide[0]];
    elbow(&mut spine, guide[1], true);
    spine.extend_from_slice(&guide[2..guide.len() - 1]);
    elbow(&mut spine, *guide.last().unwrap(), false);
    spine
}
// Try centered lane slots first. Filling the center of a two-lane guide
// with the first net can otherwise strand the second one.
fn slots(req: &Request, a: Point, b: Point, width: i64, gap: i64) -> Vec<i64> {
    let mut candidates = vec![];
    if !req.guide.is_empty() {
        let count = req.connections.len().div_ceil(req.layers.len()) as i64;
        let pitch = width + gap + 2;
        for i in 0..count {
            let offset = (2 * i + 1 - count) * pitch / 2;
            if offset.abs() * 2 + width <= u(req.width_um) {
                candidates.push(offset)
            }
        }
        let vertical = a.x.abs_diff(b.x) < a.y.abs_diff(b.y);
        let axis = |p: Point| if vertical { p.x } else { p.y };
        let side = (axis(a) + axis(b) - axis(req.guide[0]) - axis(*req.guide.last().unwrap())) / 2;
        candidates.sort_by_key(|&d| d.abs_diff(side));
    }
    for off in offsets() {
        let d = u(off.unsigned_abs()) * i64::from(off.signum());
        if !candidates.contains(&d) {
            candidates.push(d)
        }
    }
    candidates
}
impl Request {
    pub fn track_width(
        &self,
        s: &ProjectState,
        (id, a, b): (Id, Point, Point),
        layer: Layer,
    ) -> i64 {
        let rules = checks::physical::settings(s, id, layer.bit());
        s.pcb
            .tracks
            .iter()
            .find(|t| {
                t.net_id == id
                    && self.seed_tracks.contains(&t.id)
                    && [a, b]
                        .iter()
                        .any(|q| t.vertices.first() == Some(q) || t.vertices.last() == Some(q))
                    && t.width >= rules.default_track_width
                    && rules.maximum_track_width.is_none_or(|w| w >= t.width)
            })
            .map_or_else(|| super::route_width(&rules), |t| t.width)
    }
}
fn single(
    s: &ProjectState,
    req: &Request,
    l: Layer,
    g: &Graph,
    edge: (Id, Terminal, Terminal),
    progress: &mut impl FnMut(usize) -> bool,
    done: usize,
) -> Result<ProjectState> {
    let (net, start, end) = edge;
    let rules = checks::physical::settings(s, net, l.bit());
    let width = req.track_width(s, (net, start.position, end.position), l);
    let mut work = super::Workspace::new(s);
    let mut best = None;
    if !req.guide.is_empty() && u(req.width_um) < width {
        return Err(format!(
            "Guide is {} µm wide. Track needs at least {:.1} µm",
            req.width_um,
            width as f64 * 0.00254
        ));
    }
    let mut last =
        "No accessible terminal on this layer or route does not fit the guide".to_string();
    let mut attempts = 0;
    for a in access(g, start, l, end) {
        for b in access(g, end, l, start) {
            let guide = corridor(req, a, b);
            let tube = with_leads(&guide);
            for off in slots(req, a, b, width, rules.copper_clearance) {
                if !progress(done) {
                    return Err("Cancelled".into());
                }
                for v in paths(a, b, &guide, off, req.width_um, width) {
                    if v.len() < 2 || !fits(&tube, req.width_um, width, &v) {
                        continue;
                    }
                    let spec = Proposal {
                        net_id: net,
                        guided: true,
                        replace: vec![],
                        width: width.to_string(),
                        width_unit: Unit::Native,
                        legs: vec![RouteLeg {
                            layer: l,
                            width: None,
                            via: None,
                            vertices: v
                                .into_iter()
                                .map(|q| Coordinate {
                                    x: q.x.to_string(),
                                    y: q.y.to_string(),
                                    unit: Unit::Native,
                                })
                                .collect(),
                        }],
                    };
                    attempts += 1;
                    match work.screen(spec.clone()) {
                        Err(e) => last = e.to_string(),
                        Ok(r) => {
                            if best
                                .as_ref()
                                .is_none_or(|(cost, _): &(f64, ProjectState)| r.score.total < *cost)
                            {
                                let mut test = s.clone();
                                match trial::apply(&mut test, spec) {
                                    Ok(_) => best = Some((r.score.total, test)),
                                    Err(e) => last = e.to_string(),
                                }
                            }
                        }
                    }
                }
                if best.is_some() && (!guide.is_empty() || off == 0 || attempts >= 8) {
                    break;
                }
            }
            if let Some((_, test)) = best {
                return Ok(test);
            }
        }
    }
    Err(last)
}
/// Require both lanes to pass every guide station in order. Intersect the
/// centerline with perpendicular cross sections at the ends and angle
/// bisectors at bends. Between crossings a convex capsule contains each
/// complete straight run iff it contains both ends with the trace radius.
fn traverses(req: &Request, t: &Track) -> bool {
    use crate::geometry::{P, Shape, separation};
    if req.guide.is_empty() {
        return true;
    }
    let margin = (u(req.width_um) - t.width) as f64 / 2.;
    if margin < 0. {
        return false;
    }
    let g = corridor(req, t.vertices[0], *t.vertices.last().unwrap());
    let spine = &g[1..g.len() - 1];
    let unit = |a: Point, b: Point| {
        let length = distance(a, b);
        ((b.x - a.x) as f64 / length, (b.y - a.y) as f64 / length)
    };
    let mut vertices = t.vertices.iter().copied().map(P::from);
    let mut a = vertices.next().unwrap();
    let mut b = vertices.next().unwrap();
    for (j, &q) in spine.iter().enumerate() {
        let (dx, dy) = if j == 0 {
            unit(q, spine[1])
        } else if j + 1 == spine.len() {
            unit(spine[j - 1], q)
        } else {
            let left = unit(spine[j - 1], q);
            let right = unit(q, spine[j + 1]);
            (left.0 + right.0, left.1 + right.1)
        };
        let along = |p: P| (p.x - q.x as f64) * dx + (p.y - q.y as f64) * dy;
        let inside = |p: P| {
            j == 0
                || separation(
                    Shape::Capsule(spine[j - 1].into(), q.into(), margin),
                    Shape::Circle(p, 0.),
                ) <= 0.
        };
        if !inside(a) {
            return false;
        }
        loop {
            let (x, y) = (along(a), along(b));
            if x <= 0. && y >= 0. && y > x {
                let f = -x / (y - x);
                a = P {
                    x: a.x + f * (b.x - a.x),
                    y: a.y + f * (b.y - a.y),
                };
                if !inside(a) {
                    return false;
                }
                break;
            }
            if !inside(b) {
                return false;
            }
            a = b;
            let Some(next) = vertices.next() else {
                return false;
            };
            b = next;
        }
    }
    true
}
pub(super) fn pair(
    s: &ProjectState,
    req: &Request,
    l: Layer,
    p: &eda_model::signals::Pair,
    progress: &mut impl FnMut(usize) -> bool,
    done: usize,
) -> Result<ProjectState> {
    let lanes = signals::pair_lanes(s, p, None).ok_or("Pair needs two point-to-point lanes")?;
    for net in p.nets() {
        let n = s
            .pcb
            .nets
            .iter()
            .find(|n| n.id == net)
            .ok_or("Unknown mate")?;
        if Graph::build(s, n).groups != 2 {
            return Err("Pair needs two open point-to-point lanes".into());
        }
    }
    let mut last = "Both lanes must fit the guide".to_string();
    let old = checks::drc(s);
    let old_shapes = super::graph::shapes(s);
    let previous: Vec<_> = s
        .pcb
        .nets
        .iter()
        .map(|n| (n, Graph::from_shapes(s, n, &old_shapes)))
        .collect();
    let mut candidates = vec![];
    if !req.guide.is_empty() {
        let ends: Vec<_> = previous
            .iter()
            .filter(|(n, _)| p.nets().contains(&n.id))
            .flat_map(|(_, g)| g.terminals.iter().filter(|t| t.pad).map(|t| t.position))
            .collect();
        if let [a, b, c, d] = ends.as_slice() {
            let vertical = a.x.abs_diff(b.x) < a.y.abs_diff(b.y);
            let axis = |q: &Point| if vertical { q.x } else { q.y };
            let center = (axis(a) + axis(b) + axis(c) + axis(d)) / 4;
            let target = req.guide.iter().map(axis).sum::<i64>() / req.guide.len() as i64;
            candidates.push(((target - center) as f64 * 0.00254).round() as i32);
        }
    }
    for offset_um in candidates.into_iter().chain(offsets()) {
        if !progress(done) {
            return Err("Cancelled".into());
        }
        let bundle = signals::Bundle {
            pair: Some(p.name.clone()),
            lanes: lanes.clone(),
            layer: l,
            offset_um,
            ..Default::default()
        };
        let mut next = s.clone();
        if let Err(e) = signals::apply(&mut next, &signals::Action::Route { bundle }) {
            last = e.to_string();
            continue;
        }
        let tracks = &next.pcb.tracks[s.pcb.tracks.len()..];
        if tracks.len() != 2 || !tracks.iter().all(|t| traverses(req, t)) {
            continue;
        }
        let new_shapes = super::graph::shapes(&next);
        if previous.iter().any(|(n, prior)| {
            let current = Graph::from_shapes(&next, n, &new_shapes);
            p.nets().contains(&n.id) && current.groups != 1
                || trial::preserve(prior, &current, &HashSet::new()).is_err()
        }) {
            last = "Pair would leave an open or split existing copper".into();
            continue;
        }
        if let Some(f) = checks::drc(&next).into_iter().find(|f| !old.contains(f)) {
            last = f.explanation;
            continue;
        }
        let batch = Id::new_v4();
        for t in tracks {
            next.pcb.board.routing.generated.insert(t.id, batch);
        }
        return Ok(next);
    }
    Err(last)
}
pub fn review(
    s: &ProjectState,
    r: &Request,
    progress: impl FnMut(usize) -> bool,
) -> Result<Review> {
    run(&mut s.clone(), r, progress)
}
fn run(
    s: &mut ProjectState,
    r: &Request,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Review> {
    let board = &s.pcb.board;
    if !(1..=64).contains(&r.connections.len())
        || r.layers.is_empty()
        || r.layers.len() > 64
        || r.layers.iter().any(|l| !board.signal(*l))
        || r.layers
            .iter()
            .map(|l| l.bit())
            .collect::<HashSet<_>>()
            .len()
            != r.layers.len()
    {
        return Err("Select 1–64 connections and distinct signal layers".into());
    }
    if r.guide.len() == 1
        || r.guide.len() > 64
        || (!r.guide.is_empty()
            && (!(1..=100000).contains(&r.width_um) || r.guide.windows(2).any(|w| w[0] == w[1])))
        || r.guide
            .iter()
            .any(|p| p.x.unsigned_abs() > 10_000_000_000 || p.y.unsigned_abs() > 10_000_000_000)
    {
        return Err(
            "Use 2–64 distinct successive guide points and a positive width up to 100 mm".into(),
        );
    }
    for &(id, a, b) in &r.connections {
        let n = s
            .pcb
            .nets
            .iter()
            .find(|n| n.id == id)
            .ok_or("Unknown net")?;
        let nets = board
            .signals
            .pairs
            .iter()
            .find(|p| p.nets().contains(&id))
            .map_or(vec![id], |p| p.nets().to_vec());
        for id in &nets {
            let member = s
                .pcb
                .nets
                .iter()
                .find(|n| n.id == *id)
                .ok_or("Missing pair member")?;
            if board.stack.iter().any(|row| row.plane == Some(*id)) {
                return Err(format!("{} · ActiveRoute excludes plane nets", member.name));
            }
            if member.member_pad_ids.len() > 20 {
                return Err(format!(
                    "{} · ActiveRoute supports up to 20 pads per net",
                    member.name
                ));
            }
        }
        if !Graph::build(s, n).connections.iter().any(|c| {
            [a, b] == [c.start.position, c.end.position]
                || [b, a] == [c.start.position, c.end.position]
        }) {
            return Err(format!("{} · select a current airwire", n.name));
        }
    }
    if r.seed_tracks.iter().any(|id| {
        !s.pcb.tracks.iter().any(|t| {
            t.id == *id
                && r.connections.iter().any(|&(net, a, b)| {
                    net == t.net_id
                        && [a, b]
                            .iter()
                            .any(|q| t.vertices.first() == Some(q) || t.vertices.last() == Some(q))
                })
        })
    }) {
        return Err("Select an airwire attached to each seed track".into());
    }
    let count = s.pcb.tracks.len();
    let mut paired = HashSet::new();
    let mut unique = HashSet::new();
    for &(id, a, b) in &r.connections {
        if unique.contains(&(id, b, a)) || !unique.insert((id, a, b)) {
            return Err("Select each airwire once".into());
        }
    }
    let mut order = r.connections.clone();
    if let (Some(first), Some(last)) = (r.guide.first(), r.guide.last()) {
        let vertical = first.x.abs_diff(last.x) < first.y.abs_diff(last.y);
        order.sort_by_key(|(_, a, b)| {
            if vertical {
                i128::from(a.x) + i128::from(b.x)
            } else {
                i128::from(a.y) + i128::from(b.y)
            }
        });
    }
    order.sort_by_key(|(id, _, _)| {
        std::cmp::Reverse(
            board
                .routing
                .planning
                .nets
                .get(id)
                .map_or(0, |i| i.priority),
        )
    });
    let mut layers = r.layers.clone();
    let mut load = std::collections::HashMap::<u64, usize>::new();
    for (done, (net, a, b)) in order.into_iter().enumerate() {
        if !progress(done) {
            return Err("Cancelled".into());
        }
        let n = s
            .pcb
            .nets
            .iter()
            .find(|n| n.id == net)
            .ok_or("Unknown net")?;
        let graph = Graph::build(s, n);
        let at = |p| {
            graph
                .terminals
                .iter()
                .find(|v| v.position == p)
                .copied()
                .ok_or("Connection endpoint changed")
        };
        let (start, end) = (at(a)?, at(b)?);
        if paired.contains(&net) && start.group == end.group {
            continue;
        }
        if start.group == end.group {
            return Err(format!("{} is already connected", n.name));
        }
        let board = &s.pcb.board;
        let mates = board.signals.pairs.iter().find(|p| p.nets().contains(&net));
        let nets = mates.map_or(vec![net], |p| p.nets().to_vec());
        let plan = &board.routing.planning;
        let eligible = |l| {
            nets.iter().all(|id| {
                plan.nets
                    .get(id)
                    .is_none_or(|i| !i.protect && (i.allowed.is_empty() || i.allowed.contains(&l)))
            })
        };
        let vertical = a.x.abs_diff(b.x) < a.y.abs_diff(b.y);
        layers.sort_by_key(|l| {
            (
                load.get(&l.bit()).copied().unwrap_or(0),
                plan.directions
                    .iter()
                    .find(|(k, _)| l == k)
                    .map_or(0, |(_, d)| {
                        d.abs_diff(if vertical { 90 } else { 0 }).min(180 - d)
                    }),
            )
        });
        let mut error = "No enabled layer or net is protected".to_string();
        let mut winner = None;
        for &l in layers.iter().filter(|&&l| eligible(l)) {
            let candidate = if let Some(p) = mates {
                pair(s, r, l, p, &mut progress, done)
            } else {
                single(s, r, l, &graph, (net, start, end), &mut progress, done)
            };
            match candidate {
                Ok(next) => {
                    winner = Some((l, next));
                    break;
                }
                Err(e) => error = e,
            }
        }
        let Some((layer, next)) = winner else {
            return Err(format!("{} · {error}", n.name));
        };
        if mates.is_some() {
            paired.extend(nets)
        }
        *load.entry(layer.bit()).or_default() += 1;
        *s = next;
    }
    if !progress(r.connections.len()) {
        return Err("Cancelled".into());
    }
    Ok(Review {
        tracks: s.pcb.tracks[count..].to_vec(),
        completed: r.connections.len(),
        pairs: paired.len() / 2,
    })
}
pub(crate) fn apply(
    s: &mut ProjectState,
    spec: &Request,
) -> std::result::Result<Vec<Id>, EngineError> {
    run(s, spec, |_| true)
        .map(|r| r.tracks.iter().map(|t| t.id).collect())
        .map_err(EngineError::Signal)
}
