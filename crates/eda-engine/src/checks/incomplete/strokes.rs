//! Imported faceted routes can overlap their own end caps. Follow only
//! exact, unbranched, equal-width line joins; never flood the entire net.
use super::*;

type Site = (Id, u64, Point);
#[derive(Default)]
pub(super) struct Strokes {
    joins: HashMap<Site, Vec<usize>>,
    branched: HashSet<usize>,
    terminal: HashSet<usize>,
}

fn line(part: &Part) -> Option<([Point; 2], f64)> {
    let Area::Path(Line(a, b), w) = part.area else {
        return None;
    };
    (a != b).then(|| ([a, b].map(|p| Point::new(p.x as i64, p.y as i64)), w))
}

impl Strokes {
    pub(super) fn new(parts: &[Part]) -> Self {
        let mut strokes = Self::default();
        for (i, p) in parts.iter().enumerate() {
            if let Some((ends, _)) = line(p) {
                for end in ends {
                    strokes
                        .joins
                        .entry((p.net, p.layers, end))
                        .or_default()
                        .push(i);
                }
            }
        }
        strokes
    }

    // The endpoint graph alone misses a T in an unsplit leg. Inspect
    // center paths during the spatial sweep, before accepting any chain.
    pub(super) fn observe(&mut self, i: usize, a: &Part, j: usize, b: &Part) {
        let Area::Path(path, _) = a.area else {
            return;
        };
        match b.kind {
            Route => {
                let (Some((u, _)), Some((v, _))) = (line(a), line(b)) else {
                    if a.sound(b) {
                        // Arcs may also introduce branches. A native arc
                        // is never an intermediate straight facet.
                        self.branched.extend([i, j]);
                    }
                    return;
                };
                if !u.iter().any(|p| v.contains(p)) && a.sound(b) {
                    self.branched.extend([i, j]);
                }
            }
            Via | Pad if b.covers(path) => {
                self.terminal.insert(i);
            }
            _ => (),
        }
    }

    pub(super) fn continuous(&self, parts: &[Part], a: usize, b: usize) -> bool {
        let (Some(([p, q], width)), Some((_, other))) = (line(&parts[a]), line(&parts[b])) else {
            return false;
        };
        if width != other || self.branched.contains(&a) {
            return false;
        }
        let direction = |a: Point, b: Point| (b.x as i128 - a.x as i128, b.y as i128 - a.y as i128);
        [(p, q), (q, p)].into_iter().any(|(start, mut end)| {
            let mut previous = a;
            let mut length = 0.;
            let mut directions = vec![direction(start, end)];
            loop {
                let site = (parts[a].net, parts[a].layers, end);
                let Some(&[left, right]) = self.joins.get(&site).map(Vec::as_slice) else {
                    return false;
                };
                let next = if left == previous { right } else { left };
                let Some(([x, y], w)) = line(&parts[next]) else {
                    return false;
                };
                if w != width || self.branched.contains(&next) {
                    return false;
                }
                let to = if x == end { y } else { x };
                let (u, v) = direction(end, to);
                // Pairwise across the whole run, including both outer legs.
                // Checking just consecutive turns admits a faceted hairpin.
                if directions.iter().any(|&(x, y)| x * u + y * v < 0) {
                    return false;
                }
                if next == b {
                    return true;
                }
                length += (u as f64).hypot(v as f64);
                if length > 2. * width || self.terminal.contains(&next) {
                    return false;
                }
                directions.push((u, v));
                previous = next;
                end = to;
            }
        })
    }
}
