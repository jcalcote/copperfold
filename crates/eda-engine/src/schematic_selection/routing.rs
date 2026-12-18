//! Short, orthogonal paths for the cut edges of a dragged subcircuit.
//! Only the span between the moving endpoint and its next anchor is elastic.
use super::*;
use crate::commands::simplify_collinear_wire;
use eda_model::{Schematic, schematic::PortFacing};

#[derive(Default)]
struct Occupied {
    ports: HashMap<Point, PortFacing>,
    points: HashSet<Point>,
    edges: Vec<(Point, Point)>,
    bodies: Vec<(Point, Point)>,
}

impl Occupied {
    fn reserve(&mut self, path: &[Point]) {
        self.points.extend(path);
        self.edges.extend(path.windows(2).map(|w| (w[0], w[1])));
    }
    fn clear(&self, path: &[Point]) -> bool {
        // Ordinary interior crossings are legal. A vertex on a segment
        // creates a junction, including both ends of a collinear overlap.
        let a = path[0];
        let b = path[path.len() - 1];
        for pair in path.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            if self
                .points
                .iter()
                .any(|&x| x != a && x != b && on_segment(x, p, q))
            {
                return false;
            }
            if self.edges.iter().any(|&(c, d)| {
                (p != a && on_segment(p, c, d))
                    || (p.x == q.x
                        && c.x == d.x
                        && p.x == c.x
                        && p.y.min(q.y) < c.y.max(d.y)
                        && c.y.min(d.y) < p.y.max(q.y))
                    || (p.y == q.y
                        && c.y == d.y
                        && p.y == c.y
                        && p.x.min(q.x) < c.x.max(d.x)
                        && c.x.min(d.x) < p.x.max(q.x))
            }) {
                return false;
            }
        }
        true
    }

    // Only simplify the seam we just made. A vertex on the interior of
    // a crossing wire can be the sole reason these two wires are connected.
    fn join_at_node(&self, path: &mut Vec<Point>, rest: &[Point]) {
        let n = path.len();
        if n >= 2
            && let Some(&next) = rest.first()
        {
            let at = path[n - 1];
            if on_segment(at, path[n - 2], next)
                && !self
                    .edges
                    .iter()
                    .any(|&(a, b)| at != a && at != b && on_segment(at, a, b))
            {
                path.pop();
            }
        }
        path.extend_from_slice(rest);
    }

    fn through_body(&self, path: &[Point]) -> bool {
        path.windows(2).any(|e| {
            self.bodies.iter().any(|(lo, hi)| {
                e[0].x.min(e[1].x) < hi.x
                    && e[0].x.max(e[1].x) > lo.x
                    && e[0].y.min(e[1].y) < hi.y
                    && e[0].y.max(e[1].y) > lo.y
            })
        })
    }

    fn route(&self, a: Point, b: Point, axes: Option<[bool; 2]>, step: i64) -> Vec<Point> {
        self.find(a, b, axes, step, None)
    }
    fn find(
        &self,
        a: Point,
        b: Point,
        axes: Option<[bool; 2]>,
        step: i64,
        auto: Option<bool>,
    ) -> Vec<Point> {
        if a == b {
            return vec![a];
        }
        let mut candidates = Vec::new();
        let mut add = |v: &[Point]| {
            let path = simplify_collinear_wire(v);
            if !valid_wire(&path)
                || path
                    .windows(2)
                    .any(|p| p[0].x != p[1].x && p[0].y != p[1].y)
            {
                return;
            }
            let length: u128 = path.windows(2).map(|e| distance(e[0], e[1])).sum();
            let end = path[path.len() - 2];
            let wrong = axes.map_or(0, |[start, finish]| {
                usize::from(start != (path[0].y == path[1].y))
                    + usize::from(finish != (end.y == b.y))
            });
            let behind = |at: Point, next: Point| match self.ports.get(&at) {
                Some(PortFacing::Left) => next.x >= at.x,
                Some(PortFacing::Right) => next.x <= at.x,
                Some(PortFacing::Up) => next.y >= at.y,
                Some(PortFacing::Down) => next.y <= at.y,
                _ => false,
            };
            // Prefer straight runs, then the original pin axes. A user-set
            // port direction takes priority over the old wire orientation.
            let misses = usize::from(behind(a, path[1])) + usize::from(behind(b, end));
            let cost = if path.len() == 2 { 0 } else { wrong * 3 };
            let score = length + (misses * 16 + cost + path.len()) as u128 * step as u128;
            candidates.push((score, path));
        };
        add(&[a, Point::new(b.x, a.y), b]);
        add(&[a, Point::new(a.x, b.y), b]);
        let middle = |x: i64, y: i64| {
            let n = (i128::from(y) - i128::from(x)) / 2;
            let grid = i128::from(step);
            let offset = if n.abs() < grid { n } else { n / grid * grid };
            (i128::from(x) + offset) as i64
        };
        let mx = middle(a.x, b.x);
        let my = middle(a.y, b.y);
        for offset in [0, -1, 1, -2, 2, -3, 3, -4, 4, -6, 6, -8, 8] {
            let shift = step.saturating_mul(offset);
            for x in [mx, a.x, b.x] {
                let x = x.saturating_add(shift);
                if a.y != b.y {
                    add(&[a, Point::new(x, a.y), Point::new(x, b.y), b]);
                }
            }
            for y in [my, a.y, b.y] {
                let y = y.saturating_add(shift);
                if a.x != b.x {
                    add(&[a, Point::new(a.x, y), Point::new(b.x, y), b]);
                }
            }
        }
        if auto.is_some() {
            for &(lo, hi) in &self.bodies {
                if lo.x > a.x.max(b.x)
                    || hi.x < a.x.min(b.x)
                    || lo.y > a.y.max(b.y)
                    || hi.y < a.y.min(b.y)
                {
                    continue;
                }
                for x in [lo.x.saturating_sub(step), hi.x.saturating_add(step)] {
                    add(&[a, Point::new(x, a.y), Point::new(x, b.y), b]);
                }
                for y in [lo.y.saturating_sub(step), hi.y.saturating_add(step)] {
                    add(&[a, Point::new(a.x, y), Point::new(b.x, y), b]);
                }
            }
        }
        // Break ties between equivalent drag lanes by preferring fewer
        // crossings. Auto Wire can explicitly trade length for clearance.
        if auto != Some(false) {
            candidates.sort_by_key(|(score, _)| *score);
            candidates.dedup();
            for (cost, path) in &mut candidates {
                for e in path.windows(2) {
                    *cost += self
                        .edges
                        .iter()
                        .filter(|&&(c, d)| {
                            let (u, v) = (e[0], e[1]);
                            if u.x == v.x {
                                c.x.min(d.x) < u.x
                                    && u.x < c.x.max(d.x)
                                    && u.y.min(v.y) < c.y
                                    && c.y < u.y.max(v.y)
                            } else {
                                c.y.min(d.y) < u.y
                                    && u.y < c.y.max(d.y)
                                    && u.x.min(v.x) < c.x
                                    && c.x < u.x.max(v.x)
                            }
                        })
                        .count() as u128
                        * if auto.is_none() { 1 } else { 12 * step as u128 };
                }
            }
        }
        candidates.sort_by_key(|(cost, _)| *cost);
        candidates.dedup();
        // On exhaustion retain a concrete failed proposal for the island
        // check and the desktop's conflict markers.
        let mut fallback = None;
        for (_, path) in &candidates {
            if !self.clear(path) {
                continue;
            }
            if !self.through_body(path) {
                return path.clone();
            }
            fallback.get_or_insert(path);
        }
        fallback.unwrap_or(&candidates[0].1).clone()
    }
}

fn distance(a: Point, b: Point) -> u128 {
    u128::from(a.x.abs_diff(b.x)) + u128::from(a.y.abs_diff(b.y))
}

/// A saved wire boundary is not necessarily an electrical attachment. Walk
/// through same-style degree-two seams, including elbows left by older drags.
/// At a tap, keep the entire remainder verbatim, even if the tap is mid-edge.
struct Leads<'a> {
    fixed: HashSet<Point>,
    wires: Vec<&'a Wire>,
    protected: HashSet<Id>,
    join: bool,
}

impl Leads<'_> {
    fn trim(&self, w: &Wire, points: &mut Vec<Point>, retired: &mut HashSet<Id>) -> [bool; 2] {
        let horizontal = points[0].y == points[1].y;
        let mut current = w.id;
        let mut i = 1;
        loop {
            let (a, b) = (points[i - 1], points[i]);
            let axis = a.y == b.y;
            // Angled authored edges beyond the lead are not elastic.
            if !axis && a.x != b.x && i > 1 {
                i -= 1;
                break;
            }
            let other = || self.wires.iter().copied().filter(|v| v.id != current);
            let stop = self
                .fixed
                .iter()
                .copied()
                .chain(other().flat_map(|v| v.vertices.iter().copied()))
                .filter(|&p| p != a && p != b && on_segment(p, a, b))
                .min_by_key(|&p| distance(p, a));
            if let Some(p) = stop {
                points.insert(i, p);
                break;
            }
            if self.fixed.contains(&b) {
                break;
            }
            // A bend on the interior of another wire is also a branch. A
            // crossing with no vertex on either path is deliberately absent.
            let mut touching =
                other().filter(|v| v.vertices.windows(2).any(|e| on_segment(b, e[0], e[1])));
            if i + 1 < points.len() {
                if touching.next().is_some() {
                    break;
                }
                i += 1;
                continue;
            }
            let Some(next) = touching.next() else { break };
            if !self.join
                || touching.next().is_some()
                || next.color != w.color
                || self.protected.contains(&next.id)
                || retired.contains(&next.id)
                || next.vertices[1..next.vertices.len() - 1].contains(&b)
            {
                break;
            }
            let v = &next.vertices;
            let forward = v[0] == b;
            if !forward && v.last() != Some(&b) {
                break;
            }
            let c = if forward { v[1] } else { v[v.len() - 2] };
            if (b.x != c.x && b.y != c.y) || on_segment(a, b, c) || on_segment(c, a, b) {
                break;
            }
            if forward {
                points.extend_from_slice(&v[1..]);
            } else {
                points.extend(v.iter().rev().skip(1));
            }
            current = next.id;
            retired.insert(current);
            i += 1;
        }
        let fixed_axis = points[i - 1].y == points[i].y;
        points.drain(1..i);
        [horizontal, fixed_axis]
    }
}

type BusRefit = (Vec<Point>, HashSet<Id>);

/// Reuse wire lead trimming and orthogonal routing, but keep bus geometry
/// separate from scalar connectivity. A seam between records is not a tap.
pub(crate) fn refit_bus(
    page: &eda_model::schematic::Sheet,
    line: &eda_model::schematic::Bus,
    mut fixed: HashSet<Point>,
    at: Point,
    dest: Point,
) -> Result<Option<BusRefit>, EngineError> {
    let mut path = line.vertices.clone();
    let reverse = path.last() == Some(&at);
    if reverse {
        path.reverse()
    }
    if path[0] != at
        || fixed.contains(&at)
        || page.buses.iter().any(|b| {
            b.id != line.id
                && if b.entry {
                    b.vertices[0] == at
                } else {
                    crate::bus::hit(b, at)
                }
        })
    {
        return Ok(None);
    }
    let mut occupied = Occupied::default();
    for symbol in &page.symbols {
        let p = symbol.position;
        let size = symbol.dimensions();
        let end = Point::new(p.x.saturating_add(size.x), p.y.saturating_add(size.y));
        occupied.bodies.push((p, end));
        for entry in &symbol.entries {
            let at = entry.position;
            let facing = if at.x == p.x {
                PortFacing::Left
            } else if at.x == end.x {
                PortFacing::Right
            } else if at.y == p.y {
                PortFacing::Up
            } else {
                PortFacing::Down
            };
            occupied.ports.insert(at, facing);
        }
    }
    occupied
        .ports
        .extend(page.ports.iter().map(|p| (p.position, p.facing)));
    let mut protected = HashSet::from([line.id]);
    let mut trunks = Vec::new();
    for b in &page.buses {
        if b.entry {
            fixed.insert(b.vertices[0]);
            occupied.reserve(&b.vertices);
        } else {
            if b.width_um != line.width_um {
                protected.insert(b.id);
            }
            trunks.push(Wire {
                id: b.id,
                sheet_id: b.sheet_id,
                vertices: b.vertices.clone(),
                color: b.color,
            });
        }
    }
    let source = trunks
        .iter()
        .find(|w| w.id == line.id)
        .ok_or(EngineError::UnknownId)?;
    occupied.points.extend(&fixed);
    let leads = Leads {
        fixed,
        wires: trunks.iter().collect(),
        protected,
        join: true,
    };
    let mut retired = HashSet::new();
    leads.trim(source, &mut path, &mut retired);
    for w in &trunks {
        if w.id != line.id && !retired.contains(&w.id) {
            occupied.reserve(&w.vertices);
        }
    }
    occupied.reserve(&path[1..]);
    let direct = [dest, path[1]];
    let mut result = if dest != path[1]
        && (dest.x == path[1].x || dest.y == path[1].y)
        && occupied.clear(&direct)
        && !occupied.through_body(&direct)
    {
        direct.to_vec()
    } else {
        occupied.route(dest, path[1], None, page.snap_grid_native.max(1))
    };
    if !occupied.clear(&result) {
        return Err(EngineError::ConnectivityChanged);
    }
    occupied.join_at_node(&mut result, &path[2..]);
    if reverse {
        result.reverse();
    }
    Ok(Some((result, retired)))
}

struct Run {
    index: usize,
    points: Vec<Point>,
    start: Option<[bool; 2]>,
    end: Option<[bool; 2]>,
}

/// Plan parallel elastic spans together before any one wire claims the middle
/// of the corridor. Work in (along, across) coordinates from moving pin to
/// fixed tap, irrespective of the order in which the wire was drawn.
fn parallel_bends(
    runs: &[Run],
    occupied: &mut Occupied,
    target: &Schematic,
    sheet: Id,
    step: i64,
) -> HashMap<usize, Vec<Point>> {
    let mut groups = BTreeMap::new();
    let mut planned = HashMap::new();
    for r in runs {
        let last = r.points.len() - 1;
        let (a, b, axes, reverse) = match (r.start, r.end) {
            (Some(axes), None) => (r.points[0], r.points[1], axes, false),
            (None, Some(axes)) => (r.points[last], r.points[last - 1], axes, true),
            _ => continue,
        };
        if axes[0] != axes[1]
            || a.x == b.x
            || a.y == b.y
            || occupied.ports.contains_key(&a)
            || occupied.ports.contains_key(&b)
        {
            continue;
        }
        let horizontal = axes[0];
        let (pin, stop, across, shift) = if horizontal {
            (a.x, b.x, a.y, a.y - b.y)
        } else {
            (a.y, b.y, a.x, a.x - b.x)
        };
        groups
            .entry((horizontal, pin, stop > pin, shift))
            .or_insert_with(Vec::new)
            .push((across, stop, r.index, a, b, reverse));
    }
    let labels: HashMap<_, _> = target
        .labels
        .iter()
        .filter(|l| l.sheet_id == sheet)
        .map(|l| (l.position, l.name.chars().count() as i64 * 393_701))
        .collect();
    for ((horizontal, pin, forward, shift), mut spans) in groups {
        if spans.len() < 2 {
            continue;
        }
        spans.sort_by_key(|s| s.0);
        let pitch = spans.windows(2).map(|s| s[1].0 - s[0].0).min().unwrap();
        if pitch == 0 {
            continue;
        }
        let mut low = i64::MIN;
        let mut high = i64::MAX;
        for &(_, stop, _, _, b, _) in &spans {
            let reserve = if horizontal && !forward {
                labels.get(&b).copied().unwrap_or(0)
            } else {
                0
            };
            low = low.max((pin.min(stop) + reserve).div_euclid(step) + 1);
            high = high.min((pin.max(stop) - 1).div_euclid(step));
        }
        if high < low {
            continue;
        }
        let count = spans.len() as i64;
        // Even a nearly touching pair of turns reads as a short at page
        // scale. Keep distinct lanes for every nonzero displacement.
        let preferred = (pitch / 3).min(eda_model::stack::native_um(1500));
        let spacing = (preferred / step).max(1).min((high - low) / (count - 1));
        let descending = forward != (shift > 0);
        // Shift or compress the entire staircase around an obstruction.
        'search: for gap in [spacing, spacing / 2, 1] {
            if gap == 0 || gap > spacing {
                continue;
            }
            let last = high - (count - 1) * gap;
            let center = low + (last - low) / 2;
            for offset in [0, -1, 1, -2, 2, -3, 3, -4, 4, low - center, last - center] {
                let start = center + offset;
                if !(low..=last).contains(&start) {
                    continue;
                }
                let mut paths = Vec::new();
                for (i, &(_, _, index, a, b, reverse)) in spans.iter().enumerate() {
                    let rank = if descending {
                        count - 1 - i as i64
                    } else {
                        i as i64
                    };
                    let lane = (start + rank * gap) * step;
                    let mut path = if horizontal {
                        vec![a, Point::new(lane, a.y), Point::new(lane, b.y), b]
                    } else {
                        vec![a, Point::new(a.x, lane), Point::new(b.x, lane), b]
                    };
                    if !occupied.clear(&path) || occupied.through_body(&path) {
                        break;
                    }
                    if reverse {
                        path.reverse()
                    }
                    paths.push((index, path));
                }
                if paths.len() == spans.len() {
                    for (index, path) in paths {
                        occupied.reserve(&path);
                        planned.insert(index, path);
                    }
                    break 'search;
                }
            }
        }
    }
    planned
}

pub(super) fn reflow(
    original: &ProjectState,
    target: &mut Schematic,
    sheet: Id,
    contacts: &[Contact],
    t: Transform,
    changed: &mut Vec<Id>,
    options: DragOptions,
) -> Result<(HashSet<Id>, HashSet<Id>), EngineError> {
    let mut retired = HashSet::new();
    let mut bridges = HashSet::new();
    if contacts.is_empty() {
        return Ok((bridges, retired));
    }
    let mut tips = HashMap::new();
    let mut runs = Vec::new();
    for contact in contacts {
        let a = contact.site;
        let b = t.point(a)?;
        if a == b {
            continue;
        }
        if let Some((id, first)) = contact.free_tip {
            tips.insert((id, first), b);
        } else {
            // Sliding along an existing run needs no duplicate bridge.
            if target.wires.iter().any(|w| {
                w.sheet_id == sheet
                    && w.vertices
                        .windows(2)
                        .any(|e| on_segment(a, e[0], e[1]) && on_segment(b, e[0], e[1]))
            }) {
                continue;
            }
            let id = Id::new_v4();
            bridges.insert(id);
            runs.push(Run {
                index: target.wires.len(),
                points: vec![a, b],
                start: None,
                end: None,
            });
            target.wires.push(Wire {
                color: Default::default(),
                id,
                sheet_id: sheet,
                vertices: vec![],
            });
        }
    }
    let (mut occupied, grid) = obstacles(original, target, sheet)?;
    let step = options.snap_grid_native.unwrap_or(grid);
    let page = original
        .schematic
        .sheets
        .iter()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?;
    let leads = Leads {
        fixed: anchors(original, &original.schematic, sheet)
            .into_iter()
            .map(|(p, _)| p)
            .chain(
                original
                    .schematic
                    .labels
                    .iter()
                    .filter(|l| l.sheet_id == sheet && l.is_power_flag())
                    .map(|l| l.position),
            )
            .collect(),
        wires: original
            .schematic
            .wires
            .iter()
            .filter(|w| w.sheet_id == sheet)
            .collect(),
        protected: changed
            .iter()
            .copied()
            .chain(tips.keys().map(|(id, _)| *id))
            .chain(page.net_colors.keys().copied())
            .collect(),
        join: options.optimize_wires,
    };
    for (index, w) in original
        .schematic
        .wires
        .iter()
        .enumerate()
        .filter(|(_, w)| w.sheet_id == sheet)
    {
        let dests = [tips.get(&(w.id, true)), tips.get(&(w.id, false))];
        if dests == [None, None] {
            continue;
        }
        let mut points = w.vertices.clone();
        let mut axes = [None, None];
        for (side, dest) in dests.iter().enumerate() {
            if dest.is_none() {
                continue;
            }
            if side == 1 {
                points.reverse();
            }
            axes[side] = Some(leads.trim(w, &mut points, &mut retired));
            if side == 1 {
                points.reverse();
            }
        }
        if let Some(&p) = dests[0] {
            points[0] = p;
        }
        if let Some(&p) = dests[1] {
            *points.last_mut().unwrap() = p;
        }
        let lo = usize::from(axes[0].is_some());
        let hi = points.len() - usize::from(axes[1].is_some());
        occupied.reserve(&points[lo..hi]);
        changed.push(w.id);
        runs.push(Run {
            index,
            points,
            start: axes[0],
            end: axes[1].map(|[a, b]| [b, a]),
        });
    }
    // Reserve the rest only once all the consumed records are known.
    for w in target.wires.iter().filter(|w| {
        w.sheet_id == sheet
            && !retired.contains(&w.id)
            && !tips.contains_key(&(w.id, true))
            && !tips.contains_key(&(w.id, false))
    }) {
        occupied.reserve(&w.vertices);
    }
    for run in &runs {
        occupied.points.insert(run.points[0]);
        occupied.points.insert(*run.points.last().unwrap());
    }
    let mut planned = parallel_bends(&runs, &mut occupied, target, sheet, step);
    // Short spans have fewer possible lanes. Reserve them first. Break ties
    // geometrically, independently of random UUIDs and selection order.
    runs.sort_by_key(|r| {
        let a = r.points[0];
        let b = *r.points.last().unwrap();
        (distance(a, b), a.x, a.y, b.x, b.y)
    });
    for run in runs {
        let mut route = |a, b, axes| {
            planned
                .remove(&run.index)
                .unwrap_or_else(|| occupied.route(a, b, axes, step))
        };
        let p = run.points;
        let last = p.len() - 1;
        let result = if last == 1 {
            if p[0] == p[1] {
                // Dropping directly back onto a fixed terminal can make
                // a previously necessary bridge disappear.
                let id = target.wires[run.index].id;
                if page.net_colors.contains_key(&id) {
                    return Err(EngineError::ConnectivityChanged);
                }
                retired.insert(id);
                continue;
            }
            route(p[0], p[1], run.start.or(run.end))
        } else {
            // The middle of this wire may contain arbitrary authored geometry.
            let split = if run.end.is_some() { last } else { p.len() };
            let mut path = if let Some(axes) = run.start {
                let mut head = route(p[0], p[1], Some(axes));
                occupied.join_at_node(&mut head, &p[2..split]);
                head
            } else {
                p[..split].to_vec()
            };
            if let Some(axes) = run.end {
                let tail = route(p[last - 1], p[last], Some(axes));
                occupied.join_at_node(&mut path, &tail[1..]);
            }
            path
        };
        if !valid_wire(&result) {
            return Err(EngineError::ConnectivityChanged);
        }
        occupied.reserve(&result);
        target.wires[run.index].vertices = result;
    }
    target.wires.retain(|w| !retired.contains(&w.id));
    if options.optimize_wires {
        straighten_labeled_leads(original, target, sheet, &tips, changed)?;
    }
    Ok((bridges, retired))
}

/// A label on a free span should not be the only reason for a dogleg.
/// Reuse the lead walk with ordinary labels omitted, retaining actual
/// terminals, power objects and branches. Only shorten a clear, aligned run.
fn straighten_labeled_leads(
    original: &ProjectState,
    target: &mut Schematic,
    sheet: Id,
    tips: &HashMap<(Id, bool), Point>,
    changed: &mut Vec<Id>,
) -> Result<(), EngineError> {
    let labels: HashMap<_, _> = target
        .labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.sheet_id == sheet
                && l.power.is_none()
                && !crate::bus::indexed(&l.name)
                && !changed.contains(&l.id)
        })
        .map(|(i, l)| (l.id, (i, l.position)))
        .collect();
    if labels.is_empty() || tips.is_empty() {
        return Ok(());
    }
    let fixed: HashSet<_> = anchors(original, target, sheet)
        .into_iter()
        .filter(|(_, id)| !labels.contains_key(id))
        .map(|(p, _)| p)
        .chain(
            target
                .labels
                .iter()
                .filter(|l| l.sheet_id == sheet && l.is_power_flag())
                .map(|l| l.position),
        )
        .collect();
    let (obstacles, _) = obstacles(original, target, sheet)?;

    for index in 0..target.wires.len() {
        let w = &target.wires[index];
        if w.sheet_id != sheet || w.vertices.len() < 4 {
            continue;
        }
        let reverse = tips.contains_key(&(w.id, false));
        if !reverse && !tips.contains_key(&(w.id, true)) {
            continue;
        }
        let mut path = w.vertices.clone();
        if reverse {
            path.reverse()
        }
        let leads = Leads {
            fixed: fixed.clone(),
            wires: target
                .wires
                .iter()
                .filter(|v| v.sheet_id == sheet)
                .collect(),
            protected: HashSet::new(),
            join: false,
        };
        leads.trim(w, &mut path, &mut HashSet::new());
        let (a, b) = (path[0], path[1]);
        if a == b || (a.x != b.x && a.y != b.y) || path.len() >= w.vertices.len() {
            continue;
        }

        let mut occupied = Occupied::default();
        for other in leads.wires.iter().filter(|v| v.id != w.id) {
            occupied.reserve(&other.vertices)
        }
        occupied.reserve(&path[1..]);
        if !occupied.clear(&[a, b]) || !obstacles.clear(&[a, b]) || obstacles.through_body(&[a, b])
        {
            continue;
        }
        let mut moves = Vec::new();
        for &(i, pos) in labels.values() {
            if !w.vertices.windows(2).any(|e| on_segment(pos, e[0], e[1]))
                || path.windows(2).any(|e| on_segment(pos, e[0], e[1]))
            {
                continue;
            }
            let next = if a.x == b.x {
                Point::new(a.x, pos.y)
            } else {
                Point::new(pos.x, a.y)
            };
            if next == a
                || next == b
                || !on_segment(next, a, b)
                || obstacles.points.contains(&next)
                || occupied
                    .edges
                    .iter()
                    .any(|&(p, q)| on_segment(next, p, q) || on_segment(pos, p, q))
            {
                moves.clear();
                break;
            }
            moves.push((i, next));
        }
        if moves.is_empty() {
            continue;
        }
        if reverse {
            path.reverse()
        }
        target.wires[index].vertices = path;
        moves.sort_unstable_by_key(|m| m.0);
        for (i, next) in moves {
            let label = &mut target.labels[i];
            label.position = next;
            changed.push(label.id);
        }
    }
    Ok(())
}

fn obstacles(
    original: &ProjectState,
    target: &Schematic,
    sheet: Id,
) -> Result<(Occupied, i64), EngineError> {
    let mut occupied = Occupied::default();
    for part in target.components.iter().filter(|c| c.sheet_id == sheet) {
        if let Some(sym) = original
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == part.symbol_id)
        {
            let [a, _, b, _] = crate::alignment::symbol_body_corners(sym)
                .map(|local| crate::connectivity::pin_position(part, local));
            occupied.bodies.push((
                Point::new(a.x.min(b.x), a.y.min(b.y)),
                Point::new(a.x.max(b.x), a.y.max(b.y)),
            ));
        }
    }
    for sym in &target
        .sheets
        .iter()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?
        .symbols
    {
        let at = sym.position;
        let size = sym.dimensions();
        occupied.bodies.push((
            at,
            Point::new(at.x.saturating_add(size.x), at.y.saturating_add(size.y)),
        ));
    }
    occupied.points.extend(
        target
            .labels
            .iter()
            .filter(|l| l.sheet_id == sheet && l.is_power_flag())
            .map(|l| l.position),
    );
    for (pos, _) in anchors(original, target, sheet) {
        occupied.points.insert(pos);
    }
    let page = target
        .sheets
        .iter()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?;
    occupied
        .ports
        .extend(page.ports.iter().map(|p| (p.position, p.facing)));
    let step = page.snap_grid_native.max(1);
    Ok((occupied, step))
}

/// Return an orthogonal path excluding the start, or None when blocked.
/// Unlike connected drag, never fall back to a route through an obstacle.
pub fn auto_wire(
    state: &ProjectState,
    sheet: Id,
    path: &[Point],
    end: Point,
    avoid_crossings: bool,
) -> Option<Vec<Point>> {
    let start = *path.last()?;
    if start == end {
        return Some(vec![]);
    }
    let (mut occupied, step) = obstacles(state, &state.schematic, sheet).ok()?;
    for (lo, hi) in &mut occupied.bodies {
        let inside = |p: Point| lo.x <= p.x && p.x <= hi.x && lo.y <= p.y && p.y <= hi.y;
        if !inside(start) && !inside(end) {
            let pad = step / 2;
            lo.x = lo.x.saturating_sub(pad);
            lo.y = lo.y.saturating_sub(pad);
            hi.x = hi.x.saturating_add(pad);
            hi.y = hi.y.saturating_add(pad);
        }
    }
    for w in state.schematic.wires.iter().filter(|w| w.sheet_id == sheet) {
        occupied.reserve(&w.vertices);
    }
    occupied.reserve(path);
    let mut candidate = occupied.find(start, end, None, step, Some(avoid_crossings));
    if !occupied.clear(&candidate) || occupied.through_body(&candidate) {
        return None;
    }
    candidate.remove(0);
    Some(candidate)
}
