//! Move an obstructing through via and refit both layers as a single tentative edit.
use super::*;
use eda_model::Via;

pub(crate) fn eligible(via: &Via) -> bool {
    !via.locked && via.layer_mask == 3 && !via.testpoints.iter().any(|&used| used)
}

impl Solver<'_> {
    pub(super) fn clear_vias(
        &mut self,
        state: &mut ProjectState,
        drivers: &[Copper],
        motion: Point,
    ) -> Result<()> {
        for i in 0..state.pcb.vias.len() {
            let via = &state.pcb.vias[i];
            if !self.movable.contains(&via.id) {
                continue;
            }
            let id = via.id;
            let center = P::from(via.position);
            let mut targets = Vec::new();
            for driver in drivers.iter().filter(|d| {
                d.net_id != Some(via.net_id)
                    && d.layers & state.pcb.board.expand(via.layer_mask) != 0
            }) {
                let (a, b, radius) = match driver.shape {
                    Shape::Capsule(a, b, r) => (a, b, r),
                    Shape::Circle(a, r) => (a, a, r),
                    _ => continue,
                };
                let contact = crate::geometry::closest(center, a, b);
                let (dx, dy) = (center.x - contact.x, center.y - contact.y);
                let distance = dx.hypot(dy);
                let land = via.diameter as f64 / 2.;
                let drill = via.drill as f64 / 2.;
                let mut gap = radius
                    + (land
                        + crate::checks::physical::gap(
                            &state.pcb,
                            Some(via.net_id),
                            driver.net_id,
                            driver.layers & state.pcb.board.expand(via.layer_mask),
                            self.rules.copper_clearance.max(driver.clearance),
                        )
                        .0 as f64)
                        .max(drill + self.rules.drill_copper_clearance as f64);
                if let Some((_, r)) = driver.drill {
                    gap = gap
                        .max(r + land + self.rules.drill_copper_clearance as f64)
                        .max(r + drill + self.rules.hole_clearance.unwrap_or(0) as f64);
                }
                if distance >= gap {
                    continue;
                }
                // Round outwards by one native unit. Prefer the current side of
                // the obstacle and never teleport a via across a sliding trace.
                let mut add = |x: f64, y: f64| {
                    let norm = x.hypot(y);
                    if norm > 0. {
                        let k = (gap + 1.) / norm;
                        let p = Point::new(
                            (contact.x + x * k).round() as i64,
                            (contact.y + y * k).round() as i64,
                        );
                        if !targets.contains(&p) {
                            targets.push(p);
                        }
                    }
                };
                add(dx, dy);
                if motion != Point::default() {
                    add(motion.x as f64, motion.y as f64);
                } else if a.x != b.x || a.y != b.y {
                    add(a.y - b.y, b.x - a.x);
                    add(b.y - a.y, a.x - b.x);
                } else {
                    for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                        add(x, y);
                    }
                }
            }
            if targets.is_empty() {
                continue;
            }
            let at = via.position;
            targets.sort_by(|a, b| {
                let length =
                    |p: &Point| (p.x.abs_diff(at.x) as f64).hypot(p.y.abs_diff(at.y) as f64);
                length(a).total_cmp(&length(b))
            });
            let mut moved = false;
            for target in targets {
                self.remaining = self.remaining.checked_sub(1).ok_or(SEARCH_LIMIT)?;
                if target != at
                    && crate::route_nodes::push_via(state, self.original, id, target).is_ok()
                {
                    moved = true;
                    break;
                }
            }
            if !moved {
                return Err(EngineError::SlideObstruction {
                    object_id: id,
                    position: at,
                    reason: "Via cannot move with its connected copper",
                });
            }
        }
        Ok(())
    }
}
