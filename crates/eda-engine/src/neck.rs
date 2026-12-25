//! Local reductions on straight routing legs, before any obstacle displacement.
use crate::{
    EngineError, checks,
    geometry::{Copper, Gap, Shape, copper},
};
use eda_model::{Id, Point, ProjectState, Track};

struct Corridor<'a> {
    state: &'a ProjectState,
    obstacles: &'a [Copper],
    rules: eda_model::RuleSettings,
    visits: usize,
}
impl Corridor<'_> {
    fn clear(&self, t: &Track, a: Point, b: Point, width: i64) -> bool {
        let edge = Copper {
            object_id: t.id,
            net_id: Some(t.net_id),
            layers: t.layer.bit(),
            shape: Shape::Capsule(a.into(), b.into(), width as f64 / 2.),
            drill: None,
            clearance: 0,
        };
        !self.obstacles.iter().any(|o| {
            o.layers & edge.layers != 0
                && Gap::Exact.touches_other_net(
                    edge,
                    *o,
                    checks::physical::between(
                        &self.state.pcb,
                        &edge,
                        o,
                        self.rules.copper_clearance,
                    )
                    .max(1),
                    self.rules.drill_copper_clearance,
                )
        }) && !crate::fixed_copper::obstructs_with(self.state, edge, &self.rules, Gap::Exact)
    }
    fn split(
        &mut self,
        t: &Track,
        a: Point,
        b: Point,
        runs: &mut Vec<Track>,
    ) -> Result<(), EngineError> {
        self.visits += 1;
        if self.visits > 4096 {
            return Err(EngineError::SlideBlocked(
                "Automatic neck-down search limit. Add a waypoint",
            ));
        }
        let min = self.rules.default_track_width;
        let mut width = t.width;
        if min > 0 && min < t.width && !self.clear(t, a, b, t.width) && self.clear(t, a, b, min) {
            let dx = b.x as i128 - a.x as i128;
            let dy = b.y as i128 - a.y as i128;
            // Stay exactly on the centerline. Narrow a free bearing as a unit.
            if (dx == 0 || dy == 0 || dx.abs() == dy.abs())
                && dx.abs().max(dy.abs()) > i128::from(t.width.max(2))
                && (self.clear(t, a, a, t.width) || self.clear(t, b, b, t.width) || {
                    let mid =
                        Point::new((a.x as i128 + dx / 2) as i64, (a.y as i128 + dy / 2) as i64);
                    self.clear(t, mid, mid, t.width)
                })
            {
                let mid = Point::new((a.x as i128 + dx / 2) as i64, (a.y as i128 + dy / 2) as i64);
                self.split(t, a, mid, runs)?;
                return self.split(t, mid, b, runs);
            }
            width = widest(min, t.width, |w| self.clear(t, a, b, w));
        }
        if let Some(last) = runs
            .last_mut()
            .filter(|r| r.width == width || (width < t.width && r.width < t.width))
        {
            // One contiguous neck takes the largest width that clears
            // its tightest section, without staircase transitions.
            last.width = last.width.min(width);
            let p = last.vertices[last.vertices.len() - 2];
            if (p.x == a.x && a.x == b.x && (p.y < a.y) == (a.y < b.y))
                || (p.y == a.y && a.y == b.y && (p.x < a.x) == (a.x < b.x))
            {
                last.vertices.pop();
            }
            last.vertices.push(b);
        } else {
            runs.push(Track {
                id: if runs.is_empty() { t.id } else { Id::new_v4() },
                vertices: vec![a, b],
                width,
                ..*t
            });
        }
        Ok(())
    }
}
pub(super) fn apply(s: &mut ProjectState, ids: &mut Vec<Id>) -> Result<(), EngineError> {
    let obstacles = copper(s);
    let mut changes = Vec::new();
    for (index, t) in s
        .pcb
        .tracks
        .iter()
        .enumerate()
        .rev()
        .take_while(|(_, t)| ids.contains(&t.id))
    {
        let mut corridor = Corridor {
            state: s,
            obstacles: &obstacles,
            rules: checks::physical::candidate_settings(s, t.net_id, t.layer.bit()),
            visits: 0,
        };
        let mut runs = Vec::new();
        for p in t.vertices.windows(2) {
            corridor.split(t, p[0], p[1], &mut runs)?
        }
        if runs.iter().any(|r| r.width != t.width) {
            changes.push((index, runs))
        }
    }
    for (index, runs) in changes {
        ids.extend(runs.iter().skip(1).map(|t| t.id));
        s.pcb.tracks.splice(index..=index, runs);
    }
    Ok(())
}

/// Monotonic clearance search in native units. The caller checks the lower bound.
pub(crate) fn widest(mut lo: i64, mut hi: i64, mut fits: impl FnMut(i64) -> bool) -> i64 {
    while lo < hi {
        let mid = hi - (hi - lo) / 2;
        if fits(mid) { lo = mid } else { hi = mid - 1 }
    }
    lo
}
