//! Bounded track and through-via displacement for interactive sliding and placement.
use crate::geometry::{Copper, P, Shape, board_distance, copper, separation};
use crate::{EngineError, checks, gloss::slide_with_movable};
use eda_model::{Id, Point, ProjectState, RuleSettings, Track};
use std::collections::HashSet;

type Result<T> = std::result::Result<T, EngineError>;
const SEARCH_LIMIT: EngineError = EngineError::SlideBlocked("Track shove search limit reached");
const PINNED: EngineError = EngineError::SlideBlocked("No clearance around anchored copper");

fn layer(track: &Track) -> u64 {
    track.layer.bit()
}

fn segment(pair: &[Point], width: i64) -> Shape {
    Shape::Capsule(pair[0].into(), pair[1].into(), width as f64 / 2.)
}

fn normal(track: &Track, index: usize) -> Result<(i64, i64)> {
    let pair = track
        .vertices
        .windows(2)
        .nth(index)
        .ok_or(EngineError::InvalidGeometry)?;
    let dx = i128::from(pair[1].x) - i128::from(pair[0].x);
    let dy = i128::from(pair[1].y) - i128::from(pair[0].y);
    if (dx == 0 && dy == 0) || (dx != 0 && dy != 0 && dx.abs() != dy.abs()) {
        return Err(EngineError::SlideBlocked(
            "Only horizontal, vertical and 45-degree segments can slide",
        ));
    }
    Ok((-dy.signum() as i64, dx.signum() as i64))
}

pub(crate) mod vias;

#[derive(Default)]
pub struct Displaced {
    pub removed: Vec<Id>,
    pub tracks: Vec<Track>,
    pub vias: Vec<eda_model::Via>,
}

impl Displaced {
    // An old run may have split into two or disappeared. Compare by ID
    // when previewing such an edit. Newly drilled vias are drawn by the draft.
    pub(crate) fn rerouted(before: &ProjectState, after: &ProjectState) -> Self {
        use std::collections::HashMap;
        let old_tracks: HashMap<_, _> = before.pcb.tracks.iter().map(|t| (t.id, t)).collect();
        let old_vias: HashMap<_, _> = before.pcb.vias.iter().map(|v| (v.id, v)).collect();
        let kept: HashSet<_> = after
            .pcb
            .tracks
            .iter()
            .map(|t| t.id)
            .chain(after.pcb.vias.iter().map(|v| v.id))
            .collect();
        Self {
            removed: old_tracks
                .keys()
                .chain(old_vias.keys())
                .filter(|id| !kept.contains(id))
                .copied()
                .collect(),
            tracks: after
                .pcb
                .tracks
                .iter()
                .filter(|t| old_tracks.get(&t.id).copied() != Some(*t))
                .cloned()
                .collect(),
            vias: after
                .pcb
                .vias
                .iter()
                .filter(|v| old_vias.get(&v.id).is_some_and(|old| *old != *v))
                .cloned()
                .collect(),
        }
    }

    pub(crate) fn between(before: &ProjectState, after: &ProjectState) -> Self {
        Self {
            removed: vec![],
            tracks: before
                .pcb
                .tracks
                .iter()
                .zip(&after.pcb.tracks)
                .filter(|(a, b)| a != b)
                .map(|(_, b)| b.clone())
                .collect(),
            vias: before
                .pcb
                .vias
                .iter()
                .zip(&after.pcb.vias)
                .filter(|(a, b)| a != b)
                .map(|(_, b)| b.clone())
                .collect(),
        }
    }
    pub(crate) fn ids(&self) -> Vec<Id> {
        self.tracks
            .iter()
            .map(|t| t.id)
            .chain(self.vias.iter().map(|v| v.id))
            .collect()
    }
    pub fn install(self, state: &mut ProjectState) {
        if !self.removed.is_empty() {
            state.pcb.tracks.retain(|t| !self.removed.contains(&t.id));
            state.pcb.vias.retain(|v| !self.removed.contains(&v.id));
        }
        for edit in self.tracks {
            if let Some(t) = state.pcb.tracks.iter_mut().find(|t| t.id == edit.id) {
                *t = edit;
            } else {
                state.pcb.tracks.push(edit);
            }
        }
        for edit in self.vias {
            if let Some(v) = state.pcb.vias.iter_mut().find(|v| v.id == edit.id) {
                *v = edit;
            }
        }
    }
}

struct Solver<'a> {
    original: &'a ProjectState,
    push_vias: bool,
    rules: RuleSettings,
    movable: HashSet<Id>,
    remaining: usize,
    zero_miter: bool,
}

impl<'a> Solver<'a> {
    fn new(state: &'a ProjectState, fixed: &[Id], push_vias: bool) -> Self {
        Self {
            original: state,
            push_vias,
            rules: checks::constraints(state),
            movable: state
                .pcb
                .tracks
                .iter()
                .filter(|t| !t.locked)
                .map(|t| t.id)
                .chain(
                    state
                        .pcb
                        .vias
                        .iter()
                        .filter(|v| push_vias && vias::eligible(v))
                        .map(|v| v.id),
                )
                .filter(|id| !fixed.contains(id))
                .collect(),
            remaining: 1024,
            zero_miter: false,
        }
    }

    fn conflicts(&self, driver: &Copper, shape: Shape, clearance: i64) -> bool {
        separation(driver.shape, shape) < clearance.max(driver.clearance) as f64
            || driver.drill.is_some_and(|(p, r)| {
                separation(Shape::Circle(p, r), shape) < self.rules.drill_copper_clearance as f64
            })
    }

    fn settle(
        &mut self,
        state: &mut ProjectState,
        drivers: &[Copper],
        motion: Point,
        ancestors: &mut Vec<Id>,
    ) -> Result<()> {
        if ancestors
            .iter()
            .filter(|id| self.movable.contains(id))
            .count()
            >= 24
        {
            return Err(SEARCH_LIMIT);
        }
        if drivers.is_empty() {
            return Ok(());
        }
        if self.push_vias {
            self.clear_vias(state, drivers, motion)?;
        }
        loop {
            let mut collision = None;
            'tracks: for (index, track) in state.pcb.tracks.iter().enumerate() {
                if ancestors.contains(&track.id) {
                    continue;
                }

                for (seg, pair) in track.vertices.windows(2).enumerate() {
                    let hits: Vec<_> = drivers
                        .iter()
                        .filter(|d| {
                            d.net_id != Some(track.net_id)
                                && d.layers & layer(track) != 0
                                && self.conflicts(
                                    d,
                                    segment(pair, track.width),
                                    crate::checks::physical::gap(
                                        &state.pcb,
                                        d.net_id,
                                        Some(track.net_id),
                                        layer(track),
                                        self.rules.copper_clearance,
                                    )
                                    .0,
                                )
                        })
                        .collect();
                    if !hits.is_empty() {
                        // A diagonal entry and its parallel run may both touch a new
                        // bank. Slide the run first so the entry can shorten with it.
                        let parallel = hits.iter().any(|hit| match hit.shape {
                            Shape::Capsule(a, b, _) => {
                                (b.x - a.x) * (pair[1].y - pair[0].y) as f64
                                    == (b.y - a.y) * (pair[1].x - pair[0].x) as f64
                            }
                            _ => false,
                        });
                        if parallel {
                            collision = Some((index, seg, hits));
                            break 'tracks;
                        }
                        collision.get_or_insert((index, seg, hits));
                    }
                }
            }
            let Some((index, seg, hits)) = collision else {
                return Ok(());
            };
            let victim = &state.pcb.tracks[index];
            let victim_id = victim.id;
            if !self.movable.contains(&victim_id) {
                return Err(PINNED);
            }
            let offsets = shove_offsets(&state.pcb, victim, seg, &hits, motion, &self.rules)?;
            let mut options = self.movable.clone();
            // Ancestors are held at their final positions by the last substep.
            for ancestor in ancestors.iter() {
                options.remove(ancestor);
            }
            let mut success = false;
            for delta in offsets {
                let before = state.pcb.tracks.clone();
                let vias = self.push_vias.then(|| state.pcb.vias.clone());
                if self
                    .advance(state, index, seg, delta, ancestors, &options)
                    .is_ok()
                {
                    success = true;
                    break;
                }
                state.pcb.tracks = before;
                if let Some(vias) = vias {
                    state.pcb.vias = vias;
                }
                if self.remaining == 0 {
                    break;
                }
            }
            if !success {
                return Err(if self.remaining == 0 {
                    SEARCH_LIMIT
                } else {
                    PINNED
                });
            }
        }
    }

    fn advance(
        &mut self,
        state: &mut ProjectState,
        index: usize,
        seg: usize,
        delta: Point,
        ancestors: &mut Vec<Id>,
        final_movable: &HashSet<Id>,
    ) -> Result<()> {
        let original = state.pcb.tracks[index].clone();
        let (nx, ny) = normal(&original, seg)?;
        let amount = (i128::from(delta.x) * i128::from(nx) + i128::from(delta.y) * i128::from(ny))
            / i128::from(nx * nx + ny * ny);
        let amount = crate::gloss::limited_distance(&original, seg, amount, self.zero_miter);
        if amount == 0 {
            // A neighbor already at its limit cannot clear the driving copper.
            return if ancestors.is_empty() {
                Ok(())
            } else {
                Err(PINNED)
            };
        }
        let delta = Point::new(
            (amount * i128::from(nx))
                .try_into()
                .map_err(|_| EngineError::InvalidGeometry)?,
            (amount * i128::from(ny))
                .try_into()
                .map_err(|_| EngineError::InvalidGeometry)?,
        );
        // Sample closer than the exclusion distance to keep the route from jumping
        // a narrow neighbor when the pointer advances by many grids in one frame.
        let spacing = (original.width / 2 + self.rules.copper_clearance / 2).max(1) as u64;
        let count = delta
            .x
            .unsigned_abs()
            .max(delta.y.unsigned_abs())
            .div_ceil(spacing)
            .max(1);
        if count > self.remaining as u64 {
            return Err(SEARCH_LIMIT);
        }
        let mut intermediate = final_movable.clone();
        intermediate.extend(ancestors.iter().copied());
        for i in 1..=count {
            self.remaining = self.remaining.checked_sub(1).ok_or(SEARCH_LIMIT)?;
            let fraction = |n: i64| (i128::from(n) * i128::from(i) / i128::from(count)) as i64;
            state.pcb.tracks[index]
                .vertices
                .clone_from(&original.vertices);
            let path = slide_with_movable(
                state,
                original.id,
                seg,
                Point::new(fraction(delta.x), fraction(delta.y)),
                if i == count {
                    final_movable
                } else {
                    &intermediate
                },
                self.zero_miter,
            )?;
            state.pcb.tracks[index].vertices = path;
            // Only newly shaped segments can initiate a shove. An unrelated existing
            // violation elsewhere on this track must leave its neighbors untouched.
            let drivers: Vec<_> = state.pcb.tracks[index]
                .vertices
                .windows(2)
                .filter(|p| !original.vertices.windows(2).any(|old| old == *p))
                .map(|p| Copper {
                    clearance: 0,
                    object_id: original.id,
                    net_id: Some(original.net_id),
                    layers: layer(&original),
                    shape: segment(p, original.width),
                    drill: None,
                })
                .collect();
            ancestors.push(original.id);
            let result = self.settle(state, &drivers, delta, ancestors);
            ancestors.pop();
            result?;
        }
        Ok(())
    }
}

// Project the interfering capsules (or via) onto the obstacle segment's normal.
// Return the exact offsets that clear them on either side, in motion preference order.
fn shove_offsets(
    pcb: &eda_model::Pcb,
    track: &Track,
    seg: usize,
    hits: &[&Copper],
    motion: Point,
    rules: &RuleSettings,
) -> Result<Vec<Point>> {
    let a = track.vertices[seg];
    let (nx, ny) = normal(track, seg)?;
    let norm = (nx as f64).hypot(ny as f64);
    let project =
        |p: P| ((p.x - a.x as f64) * nx as f64 + (p.y - a.y as f64) * ny as f64) / (norm * norm);
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for hit in hits {
        let (p, q, r) = match hit.shape {
            Shape::Circle(p, r) => (p, p, r),
            Shape::Capsule(p, q, r) => (p, q, r),
            _ => return Err(PINNED),
        };
        let clearance = (r + crate::checks::physical::gap(
            pcb,
            Some(track.net_id),
            hit.net_id,
            layer(track),
            rules.copper_clearance.max(hit.clearance),
        )
        .0 as f64)
            .max(
                hit.drill
                    .map_or(0., |(_, r)| r + rules.drill_copper_clearance as f64),
            );
        let gap = (clearance + track.width as f64 / 2.) / norm;
        lo = lo.min(project(p).min(project(q)) - gap);
        hi = hi.max(project(p).max(project(q)) + gap);
    }
    let sign = i128::from(motion.x) * i128::from(nx) + i128::from(motion.y) * i128::from(ny);
    let limits = if sign > 0 {
        vec![hi.ceil() + 1.]
    } else if sign < 0 {
        vec![lo.floor() - 1.]
    } else if -lo < hi {
        vec![lo.floor() - 1., hi.ceil() + 1.]
    } else {
        vec![hi.ceil() + 1., lo.floor() - 1.]
    };
    limits
        .into_iter()
        .map(|k| {
            let k = k as i128;
            Ok(Point::new(
                (k * i128::from(nx)).try_into().map_err(|_| PINNED)?,
                (k * i128::from(ny)).try_into().map_err(|_| PINNED)?,
            ))
        })
        .collect()
}

pub fn push_slide(state: &ProjectState, id: Id, seg: usize, offset: Point) -> Result<Vec<Track>> {
    Ok(push_slide_with_miter(state, id, seg, offset, false, false)?.tracks)
}

pub(super) fn push_slide_with_miter(
    state: &ProjectState,
    id: Id,
    seg: usize,
    offset: Point,
    zero_miter: bool,
    push_vias: bool,
) -> Result<Displaced> {
    let index = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.id == id)
        .ok_or(EngineError::UnknownId)?;
    if state.pcb.tracks[index].locked {
        return Err(crate::copper_lock::LOCKED);
    }
    let mut trial = state.clone();
    let mut solver = Solver::new(state, &[id], push_vias);
    solver.zero_miter = zero_miter;
    let movable = solver.movable.clone();
    solver.advance(&mut trial, index, seg, offset, &mut Vec::new(), &movable)?;
    let edits = Displaced::between(state, &trial);
    if !edits.vias.is_empty() {
        crate::route_nodes::validate(state, &trial, &edits.ids())?;
    }
    Ok(edits)
}

pub(crate) fn settle_route(
    state: &mut ProjectState,
    new_ids: &[Id],
    push_vias: bool,
) -> Result<Vec<Id>> {
    let mut solver = Solver::new(state, new_ids, push_vias);
    let outline: Vec<P> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(Into::into)
        .collect();
    let all = copper(state);
    if crate::keepout::violations(state, &all)
        .iter()
        .any(|(_, id, _)| new_ids.contains(id))
    {
        return Err(EngineError::SlideBlocked("PCB keepout"));
    }
    let holes = crate::geometry::nonplated_holes(state);
    for part in all.iter().filter(|s| new_ids.contains(&s.object_id)) {
        let (inside, gap) = board_distance(part.shape, &outline);
        let gap = gap.min(crate::board_shape::cut_gap(state, part.shape));
        let inside = inside && gap > 0.;
        if crate::fixed_copper::obstructs(state, *part, &solver.rules) {
            return Err(EngineError::SlideBlocked("Fixed copper clearance"));
        }
        if !inside || gap < solver.rules.board_edge_clearance as f64 {
            return Err(EngineError::SlideBlocked("Board edge clearance"));
        }
        for fixed in all.iter().filter(|s| {
            !solver.movable.contains(&s.object_id)
                && s.layers & part.layers != 0
                && s.net_id != part.net_id
        }) {
            let space = crate::checks::physical::between(
                &state.pcb,
                part,
                fixed,
                solver.rules.copper_clearance,
            );
            if solver.conflicts(part, fixed.shape, space)
                || solver.conflicts(fixed, part.shape, space)
            {
                return Err(PINNED);
            }
        }
        if holes.iter().any(|h| {
            separation(
                Shape::Circle(h.position.into(), h.diameter as f64 / 2.),
                part.shape,
            ) < solver.rules.drill_copper_clearance as f64
        }) {
            return Err(EngineError::SlideBlocked("Mounting hole clearance"));
        }
    }
    // The whole proposed route, including its via annuli and drills, is one obstacle.
    let drivers: Vec<_> = all
        .into_iter()
        .filter(|c| new_ids.contains(&c.object_id))
        .collect();
    let mut trial = state.clone();
    solver.settle(
        &mut trial,
        &drivers,
        Point::default(),
        &mut new_ids.to_vec(),
    )?;
    let edits = Displaced::between(state, &trial);
    let ids = edits.ids();
    if !edits.vias.is_empty() {
        crate::route_nodes::validate(state, &trial, &ids)?;
    }
    edits.install(state);
    Ok(ids)
}

pub fn install_tracks(state: &mut ProjectState, edits: Vec<Track>) {
    for edit in edits {
        if let Some(t) = state.pcb.tracks.iter_mut().find(|t| t.id == edit.id) {
            *t = edit;
        }
    }
}
