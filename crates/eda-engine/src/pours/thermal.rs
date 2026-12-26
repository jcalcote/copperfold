//! Thermal centerline checks and orthogonal rectangular SMT reliefs on imported solid zones.
use super::{Area, Areas, Difference, FillRule, P, Ring, SingleFloatOverlay, geometry, rect};

/// The center may be missing from a generated island, e.g. where the
/// polygon clears a same-net track. Require positive overlap just inside
/// the actual convex land, independent of the faceted relief envelope.
pub(super) fn land_contact(shape: geometry::Shape, custom: Option<&[P]>, center: P, end: P) -> P {
    let (dx, dy) = (end.x - center.x, end.y - center.y);
    let span = dx.hypot(dy);
    let point = |d: f64| P {
        x: center.x + dx * (d / span),
        y: center.y + dy * (d / span),
    };
    let (mut lo, mut hi) = (0., span);
    for _ in 0..48 {
        let mid = (lo + hi) * 0.5;
        if custom.map_or_else(
            || geometry::separation(shape, geometry::Shape::Circle(point(mid), 0.)) == 0.,
            |ring| geometry::inside_polygon(point(mid), ring),
        ) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    // Resolve tangent-only contact conservatively, well below one native unit.
    point(lo - 0.001)
}

#[derive(Default)]
pub(super) struct Reliefs {
    masks: Area,
    arms: Vec<(P, Ring)>,
}

impl Reliefs {
    pub(super) fn add(&mut self, mask: Ring, center: P, rays: &[P], half_width: f64, lo: P, hi: P) {
        self.masks.push(mask);
        for &end in rays {
            // Overlap the center for positive contact even with only one
            // surviving arm. Never extend laterally past the contact edge.
            let (dx, dy) = (end.x - center.x, end.y - center.y);
            let arm = if dx.abs() > dy.abs() {
                let w = half_width.min((hi.y - lo.y) * 0.5);
                let back = w.min((hi.x - lo.x) * 0.5);
                rect(
                    center.x + (dx - dx.signum() * back) * 0.5,
                    center.y,
                    (dx.abs() + back) * 0.5,
                    w,
                )
            } else {
                let w = half_width.min((hi.x - lo.x) * 0.5);
                let back = w.min((hi.y - lo.y) * 0.5);
                rect(
                    center.x,
                    center.y + (dy - dy.signum() * back) * 0.5,
                    w,
                    (dy.abs() + back) * 0.5,
                )
            };
            self.arms.push((end, arm));
        }
    }

    pub(super) fn clip(self, body: Areas) -> Areas {
        if self.masks.is_empty() {
            return body;
        }
        // Require the far end to reach the surrounding pour before adding
        // any arms. Two facing spokes cannot supply each other's return.
        let plane = body.overlay(&self.masks, Difference, FillRule::NonZero);
        let contours: Vec<Vec<Vec<P>>> = plane
            .iter()
            .map(|area| {
                area.iter()
                    .map(|ring| ring.iter().map(|&[x, y]| P { x, y }).collect())
                    .collect()
            })
            .collect();
        let arms: Area = self
            .arms
            .into_iter()
            .filter_map(|(end, arm)| {
                contours
                    .iter()
                    .any(|area| {
                        geometry::inside_polygon(end, &area[0])
                            && !area[1..].iter().any(|r| geometry::inside_polygon(end, r))
                    })
                    .then_some(arm)
            })
            .collect();
        // Remove only relief gaps. All other cuts and the board boundary
        // have already been applied to body and cannot be overwritten.
        let gaps = self.masks.overlay(&arms, Difference, FillRule::NonZero);
        body.overlay(&gaps, Difference, FillRule::NonZero)
    }
}
