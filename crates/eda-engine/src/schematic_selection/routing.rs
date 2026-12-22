//! Short, orthogonal paths for the cut edges of a dragged subcircuit.
//! Only the span between the moving endpoint and its next anchor is elastic.
use super::*;
use crate::commands::simplify_collinear_wire;
use eda_model::{Schematic, schematic::PortFacing};

#[derive(Default)]
struct Occupied {
    pins: HashSet<Point>,
    label_axes: Vec<(Point, bool)>,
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
            // Break ties in favor of a bend that leaves the label on a
            // straight segment without losing its along-wire coordinate.
            let displaced = self
                .label_axes
                .iter()
                .filter(|&&(p, horizontal)| {
                    !path.windows(2).any(|e| {
                        let (a, b) = (e[0], e[1]);
                        if horizontal {
                            a.y == b.y && a.x.min(b.x) < p.x && p.x < a.x.max(b.x)
                        } else {
                            a.x == b.x && a.y.min(b.y) < p.y && p.y < a.y.max(b.y)
                        }
                    })
                })
                .count();
            candidates.push((score + displaced as u128, path));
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
    seam_labels: HashMap<Point, usize>,
    wires: Vec<&'a Wire>,
    protected: HashSet<Id>,
    join: bool,
    local: bool,
}

impl Leads<'_> {
    fn trim(
        &self,
        w: &Wire,
        points: &mut Vec<Point>,
        retired: &mut HashSet<Id>,
        mut joined: impl FnMut(Id, bool, Option<RidingLabel>),
    ) -> [bool; 2] {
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
                .chain(other().flat_map(|v| crate::connectivity::contacts(v, self.local)))
                .filter(|&p| p != a && p != b && on_segment(p, a, b))
                .min_by_key(|&p| distance(p, a));
            if let Some(p) = stop {
                points.insert(i, p);
                break;
            }
            // Defer releasing a lone label at a record end until all
            // ordinary join checks below have passed. Never cross a T or
            // release a label at a terminal, junction or style boundary.
            let seam = self.seam_labels.get(&b);
            if self.fixed.contains(&b) && (i + 1 < points.len() || seam.is_none()) {
                break;
            }
            // A bend on the interior of another wire is also a branch. A
            // crossing with no vertex on either path is deliberately absent.
            let mut touching =
                other().filter(|v| v.vertices.windows(2).any(|e| on_segment(b, e[0], e[1])));
            if i + 1 < points.len() {
                // A redundant inline handle on either run is not a contact.
                if self.local && on_segment(b, a, points[i + 1]) {
                    if other().any(|v| crate::connectivity::contacts(v, true).any(|p| p == b)) {
                        break;
                    }
                } else if touching.next().is_some() {
                    break;
                }
                i += 1;
                continue;
            }
            let Some(next) = touching.next() else { break };
            if !self.join
                || touching.next().is_some()
                || next.color != w.color
                || next.width_um != w.width_um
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
            joined(
                current,
                forward,
                seam.map(|&index| RidingLabel {
                    index,
                    horizontal: axis,
                    corner: axis != (b.y == c.y),
                }),
            );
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
                width_um: None,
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
        seam_labels: HashMap::new(),
        fixed,
        wires: trunks.iter().collect(),
        protected,
        join: true,
        local: false,
    };
    let mut retired = HashSet::new();
    leads.trim(source, &mut path, &mut retired, |_, _, _| {});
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
    riders: &HashMap<usize, Vec<RidingLabel>>,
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
        // Prefer one shared fanout corridor clear of the label text. Keep
        // the bends on the component side even when dragging the bus end.
        let (mut left, mut right) = (high, low);
        for &(_, _, index, _, _, _) in &spans {
            for rider in riders
                .get(&index)
                .into_iter()
                .flatten()
                .filter(|r| !r.corner)
            {
                let p = target.labels[rider.index].position;
                let x = if horizontal { p.x } else { p.y };
                let width = if horizontal { labels[&p] } else { 0 };
                left = left.min(x.div_euclid(step) - 1);
                right = right.max(x.saturating_add(width).div_euclid(step) + 1);
            }
        }
        let need = spans.len() as i64 - 1;
        let stationary_pin = occupied.pins.contains(&spans[0].4);
        if left - low >= need && (forward != stationary_pin || high - right < need) {
            high = left;
        } else if high - right >= need {
            low = right;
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
    t: OrientedTransform,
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
                width_um: None,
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
    let mut leads = Leads {
        seam_labels: HashMap::new(),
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
        local: crate::connectivity::local_labels(original),
    };
    // A free label can be several records down a lead. Only release it
    // as a routing obstacle once we know the lead reached its record.
    let mut candidates = HashMap::new();
    if options.optimize_wires && !tips.is_empty() {
        for (i, labels) in riding_labels(
            original,
            sheet,
            |_| true,
            changed,
            Some(&mut leads.seam_labels),
        ) {
            for rider in &labels {
                leads
                    .fixed
                    .remove(&original.schematic.labels[rider.index].position);
            }
            candidates.insert(original.schematic.wires[i].id, labels);
        }
    }
    let mut riders = HashMap::new();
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
        let mut labels = candidates.remove(&w.id).unwrap_or_default();
        for (side, dest) in dests.iter().enumerate() {
            if dest.is_none() {
                continue;
            }
            if side == 1 {
                points.reverse();
            }
            axes[side] = Some(
                leads.trim(w, &mut points, &mut retired, |id, forward, seam| {
                    if let Some(mut rider) = seam {
                        if side == 1 && rider.corner {
                            rider.horizontal = !rider.horizontal;
                        }
                        labels.push(rider);
                    }
                    if let Some(mut others) = candidates.remove(&id) {
                        if forward == (side == 1) {
                            for rider in others.iter_mut().filter(|r| r.corner) {
                                rider.horizontal = !rider.horizontal;
                            }
                        }
                        labels.extend(others);
                    }
                }),
            );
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
        // Beyond the stop, bends and their captions stay verbatim.
        labels.retain(|r| {
            let p = original.schematic.labels[r.index].position;
            !points[lo..hi].windows(2).any(|e| on_segment(p, e[0], e[1]))
        });
        for rider in &labels {
            occupied
                .points
                .remove(&original.schematic.labels[rider.index].position);
        }
        if !labels.is_empty() {
            riders.insert(index, labels);
        }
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
        occupied
            .points
            .extend(crate::connectivity::contacts(w, leads.local));
        occupied
            .edges
            .extend(w.vertices.windows(2).map(|e| (e[0], e[1])));
    }
    for run in &runs {
        occupied.points.insert(run.points[0]);
        occupied.points.insert(*run.points.last().unwrap());
    }
    let mut planned = if t.alternate_bend {
        HashMap::new()
    } else {
        parallel_bends(&runs, &mut occupied, target, sheet, step, &riders)
    };
    // Short spans have fewer possible lanes. Reserve them first. Break ties
    // geometrically, independently of random UUIDs and selection order.
    runs.sort_by_key(|r| {
        let a = r.points[0];
        let b = *r.points.last().unwrap();
        (distance(a, b), a.x, a.y, b.x, b.y)
    });
    for run in runs {
        occupied.label_axes.clear();
        let attached = riders
            .get(&run.index)
            .map(Vec::as_slice)
            .unwrap_or_default();
        occupied.label_axes.extend(
            attached
                .iter()
                .filter(|l| !l.corner)
                .map(|l| (target.labels[l.index].position, l.horizontal)),
        );
        let mut route = |a, b, axes: Option<[bool; 2]>| {
            let axes = if t.alternate_bend {
                // Prefer the opposite departure and arrival axes. Retain
                // obstacle avoidance and the final connectivity comparison.
                Some(axes.unwrap_or([true, false]).map(|axis| !axis))
            } else {
                axes
            };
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
        for rider in attached {
            let label = &mut target.labels[rider.index];
            let next = follow_lead(&result, label.position, rider, &occupied)?;
            if next != label.position {
                label.position = next;
                changed.push(label.id);
            }
            occupied.points.insert(next);
        }
        occupied.reserve(&result);
        target.wires[run.index].vertices = result;
    }
    target.wires.retain(|w| !retired.contains(&w.id));
    Ok((bridges, retired))
}

/// Only a label belonging to the interior of one moving wire rides that wire.
/// Endpoints, shared sites, power symbols and explicit selections remain anchors.
struct RidingLabel {
    index: usize,
    horizontal: bool,
    corner: bool,
}

pub(super) fn carried_labels(
    state: &ProjectState,
    sheet: Id,
    selected: &HashSet<Id>,
    ids: &[Id],
) -> Vec<NetLabel> {
    let mut indices: Vec<_> = riding_labels(state, sheet, |id| selected.contains(&id), ids, None)
        .into_values()
        .flatten()
        .map(|r| r.index)
        .collect();
    indices.sort_unstable();
    indices
        .into_iter()
        .map(|i| state.schematic.labels[i].clone())
        .collect()
}

fn riding_labels(
    state: &ProjectState,
    sheet: Id,
    moving_wire: impl Fn(Id) -> bool,
    changed: &[Id],
    mut seam_labels: Option<&mut HashMap<Point, usize>>,
) -> HashMap<usize, Vec<RidingLabel>> {
    let sch = &state.schematic;
    let mut riders = HashMap::<usize, Vec<RidingLabel>>::new();
    let mut counts = HashMap::new();
    for (p, _) in anchors(state, sch, sheet) {
        *counts.entry(p).or_insert(0usize) += 1;
    }
    let moving: Vec<_> = sch
        .wires
        .iter()
        .enumerate()
        .filter(|(_, w)| w.sheet_id == sheet && moving_wire(w.id))
        .collect();
    for flag in sch
        .labels
        .iter()
        .filter(|l| l.sheet_id == sheet && l.is_power_flag())
    {
        *counts.entry(flag.position).or_default() += 1;
    }
    for (index, l) in sch.labels.iter().enumerate() {
        let p = l.position;
        if l.sheet_id != sheet
            || l.power.is_some()
            || crate::bus::indexed(&l.name)
            || changed.contains(&l.id)
            || counts.get(&p) != Some(&1)
        {
            continue;
        }
        let Some(&(i, w)) = moving
            .iter()
            .find(|(_, w)| w.vertices.windows(2).any(|e| on_segment(p, e[0], e[1])))
        else {
            continue;
        };
        if w.vertices.first() == Some(&p) || w.vertices.last() == Some(&p) {
            if let Some(seams) = seam_labels.as_deref_mut() {
                seams.insert(p, index);
            }
            continue;
        }
        if sch.wires.iter().enumerate().any(|(j, other)| {
            i != j
                && other.sheet_id == sheet
                && other.vertices.windows(2).any(|e| on_segment(p, e[0], e[1]))
        }) {
            continue;
        }
        // Two adjacent edges meeting at p describe one vertex. An unrelated
        // crossing or a self-intersection at p has no unique attachment.
        let mut hits = w.vertices.windows(2).filter(|e| on_segment(p, e[0], e[1]));
        let Some(e) = hits.next() else { continue };
        let horizontal = e[0].y == e[1].y;
        if !horizontal && e[0].x != e[1].x {
            continue;
        }
        let mut corner = false;
        if let Some(next) = hits.next() {
            if e[1] != p
                || next[0] != p
                || hits.next().is_some()
                || (p.x != next[1].x && p.y != next[1].y)
            {
                continue;
            }
            corner = horizontal != (p.y == next[1].y);
        }
        riders.entry(i).or_default().push(RidingLabel {
            index,
            horizontal,
            corner,
        });
    }
    riders
}

/// Retain the position along the original axis whenever possible. If a span
/// shrinks past its label, use an interior point on the nearest parallel leg.
fn follow_lead(
    path: &[Point],
    pos: Point,
    rider: &RidingLabel,
    occupied: &Occupied,
) -> Result<Point, EngineError> {
    // Follow the intersection of the two legs, even when the old point
    // remains somewhere on a newly lengthened leg.
    let horizontal = rider.horizontal;
    if rider.corner
        && let Some(p) = path
            .windows(3)
            .filter(|v| {
                let (a, b, c) = (v[0], v[1], v[2]);
                if horizontal {
                    a.y == b.y && b.x == c.x
                } else {
                    a.x == b.x && b.y == c.y
                }
            })
            .map(|v| v[1])
            .filter(|p| *p == pos || !occupied.points.contains(p))
            .min_by_key(|&p| distance(p, pos))
    {
        return Ok(p);
    }

    if !path.contains(&pos) && path.windows(2).any(|e| on_segment(pos, e[0], e[1])) {
        return Ok(pos);
    }
    path.windows(2)
        .filter_map(|e| {
            let (a, b) = (e[0], e[1]);
            let along = a.y == b.y;
            let (u, v, x) = if along {
                (a.x, b.x, pos.x)
            } else {
                (a.y, b.y, pos.y)
            };
            // Several riders on a collapsing leg can project to the same
            // point. Try separated alternatives before rejecting the refit.
            // Bisect successively finer intervals, bounded independently
            // of drawing units. Stop at the first safe site on each leg.
            let alternatives = (1..=8).flat_map(|depth| {
                let divisions = 1_i128 << depth;
                (1..divisions).step_by(2).map(move |k| {
                    (i128::from(u) + (i128::from(v) - i128::from(u)) * k / divisions) as i64
                })
            });
            std::iter::once(x)
                .chain(alternatives)
                .enumerate()
                .find_map(|(rank, t)| {
                    if t <= u.min(v) || t >= u.max(v) {
                        return None;
                    }
                    let p = if along {
                        Point::new(t, a.y)
                    } else {
                        Point::new(a.x, t)
                    };
                    if !on_segment(p, a, b)
                        || occupied.points.contains(&p)
                        || occupied
                            .edges
                            .iter()
                            .any(|&(c, d)| (c, d) != (a, b) && on_segment(p, c, d))
                    {
                        return None;
                    }
                    Some((
                        (!rider.corner && horizontal != along, rank, distance(p, pos)),
                        p,
                    ))
                })
        })
        .min_by_key(|(score, _)| *score)
        .map(|(_, p)| p)
        .ok_or(EngineError::ConnectivityChanged)
}

/// Preview and commit the same interior vertex reshape. Explicit endpoint
/// rewiring remains a separate edit with its original connectivity semantics.
pub fn reshape_wire(
    state: &mut ProjectState,
    wire_id: Id,
    path: Vec<Point>,
) -> Result<Vec<Id>, EngineError> {
    if !valid_wire(&path) {
        return Err(EngineError::InvalidGeometry);
    }
    let sch = &state.schematic;
    let index = sch
        .wires
        .iter()
        .position(|w| w.id == wire_id)
        .ok_or(EngineError::UnknownId)?;
    let w = &sch.wires[index];
    let mut changed = vec![wire_id];
    if w.vertices.first() == path.first() && w.vertices.last() == path.last() {
        let mut occupied = obstacles(state, sch, w.sheet_id)?.0;
        let riders = riding_labels(state, w.sheet_id, |id| id == wire_id, &[], None);
        for other in sch
            .wires
            .iter()
            .filter(|v| v.id != wire_id && v.sheet_id == w.sheet_id)
        {
            occupied.reserve(&other.vertices);
        }
        let mut moves = Vec::new();
        for r in riders.get(&index).into_iter().flatten() {
            let l = &sch.labels[r.index];
            // Moving a vertex on both axes inserts one compensating
            // elbow on either side. The original vertex remains between them.
            let moved_vertex = w
                .vertices
                .iter()
                .position(|&p| p == l.position)
                .filter(|&i| {
                    r.corner
                        && path.len() == w.vertices.len() + 2
                        && path[..i] == w.vertices[..i]
                        && path[i + 3..] == w.vertices[i + 1..]
                })
                .map(|i| path[i + 1]);
            let next = match moved_vertex {
                Some(p) => p,
                None => follow_lead(&path, l.position, r, &occupied)?,
            };
            if next != l.position {
                if occupied.points.contains(&next)
                    || occupied.edges.iter().any(|&(a, b)| on_segment(next, a, b))
                {
                    return Err(EngineError::ConnectivityChanged);
                }
                moves.push((r.index, next));
                changed.push(l.id);
            }
            occupied.points.insert(next);
        }
        // A fixed-end reshape is a connected edit, even when there are no
        // labels to carry. Roll back labels and geometry together on failure.
        let before = islands(state, &HashSet::new());
        let taps = crate::bus::analyze(state);
        let old = std::mem::replace(&mut state.schematic.wires[index].vertices, path);
        for (i, p) in &mut moves {
            std::mem::swap(&mut state.schematic.labels[*i].position, p);
        }
        if before != islands(state, &HashSet::new())
            || !taps.same_connections(&crate::bus::analyze(state))
        {
            state.schematic.wires[index].vertices = old;
            for (i, p) in moves {
                state.schematic.labels[i].position = p;
            }
            return Err(EngineError::ConnectivityChanged);
        }
    } else {
        state.schematic.wires[index].vertices = path;
    }
    Ok(changed)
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
            occupied.pins.extend(
                sym.pins
                    .iter()
                    .map(|pin| crate::connectivity::pin_position(part, pin.position)),
            );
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
    for b in state
        .schematic
        .sheets
        .iter()
        .filter(|p| p.id == sheet)
        .flat_map(|p| &p.buses)
    {
        occupied.reserve(&b.vertices);
    }
    occupied.reserve(path);
    let mut candidate = occupied.find(start, end, None, step, Some(avoid_crossings));
    if !occupied.clear(&candidate) || occupied.through_body(&candidate) {
        return None;
    }
    candidate.remove(0);
    Some(candidate)
}
