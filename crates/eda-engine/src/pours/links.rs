//! Native hatch contacts. Resolve each land against the same retained
//! pattern. An earlier land's bridge cannot become a later one's target.
use super::*;
use eda_model::pcb::Polygon;

pub(super) struct Relief {
    pub mask: Areas,
    pub tips: Vec<P>,
    pub width: i64,
}
impl Relief {
    // Check all requested spokes before clipping individual arms. Each
    // pair must leave a separate opening through the mask, large enough
    // to survive coordinate rounding on the 1 µm plot grid.
    fn has_gaps(&self, center: P, span: f64) -> bool {
        let bars: Area = self
            .tips
            .iter()
            .take(self.tips.len() / 2)
            .map(|t| {
                spoke(
                    center.x,
                    center.y,
                    span,
                    self.width as f64 / 2.,
                    (t.y - center.y).atan2(t.x - center.x).to_degrees(),
                )
            })
            .collect();
        let openings = self.mask.overlay(&bars, Difference, FillRule::NonZero);
        openings.len() == self.tips.len()
            && openings
                .into_iter()
                .all(|a| !offset(&vec![a], -1000. / 2.54).is_empty())
    }
}
pub(super) struct Land {
    pub id: Id,
    pub center: P,
    pub metal: Areas,
    pub relief: Option<Relief>,
}

pub(super) fn metal(shape: Shape, custom: Option<&[P]>, bore: Option<Shape>) -> Areas {
    let points = shape.outline(24);
    let mut outline: Ring = custom
        .unwrap_or(&points)
        .iter()
        .map(|p| [p.x, p.y])
        .collect();
    if area(&outline) < 0. {
        outline.reverse();
    }
    let land = vec![vec![outline]];
    // A tangent to a faceted circle or an overlap confined to its drill
    // cannot carry current. Use an inscribed land and circumscribed drill.
    if let Some(hole) = bore {
        land.overlay(&envelope(hole, 0.), Difference, FillRule::NonZero)
    } else {
        land
    }
}
pub(super) fn overlaps(a: &Areas, b: &Area) -> bool {
    a.overlay(b, Intersect, FillRule::NonZero)
        .iter()
        .any(|s| s.iter().map(area).sum::<f64>().abs() > 1.)
}

fn bar(c: P, t: P, width: f64) -> Ring {
    let dx = t.x - c.x;
    let dy = t.y - c.y;
    spoke(
        c.x + dx / 2.,
        c.y + dy / 2.,
        dx.hypot(dy) / 2.,
        width / 2.,
        dy.atan2(dx).to_degrees(),
    )
}

// Select local holes before overlay. A large grid may contain tens of
// thousands, most of which cannot affect this cell.
fn nearby(body: &Areas, c: P, r: f64) -> Areas {
    let near = |ring: &Ring| {
        ![(0, c.x), (1, c.y)]
            .iter()
            .any(|&(i, v)| ring.iter().all(|a| a[i] < v - r) || ring.iter().all(|a| a[i] > v + r))
    };
    body.iter()
        .filter(|s| near(&s[0]))
        .map(|s| s.iter().filter(|h| near(h)).cloned().collect())
        .collect()
}

pub(super) fn join(
    z: &Polygon,
    body: Areas,
    board: &Areas,
    cuts: &Areas,
    lands: &[Land],
    min: eda_model::Microns,
) -> Areas {
    let p = z.pattern;
    let width = p.track_width as f64;
    let pitch = p.grid_size as f64;
    let allowed = board
        .overlay(&ring(&z.outline), Intersect, FillRule::NonZero)
        .overlay(cuts, Difference, FillRule::NonZero);
    let masks: Areas = lands
        .iter()
        .filter_map(|l| l.relief.as_ref())
        .flat_map(|r| r.mask.iter().cloned())
        .collect();
    let base = body.overlay(&masks, Difference, FillRule::NonZero);
    if base.is_empty() || eda_model::dimension::scalar(p.track_width, None) < min {
        return base;
    }
    let mut added = Areas::new();
    for land in lands {
        let c = land.center;
        let radius = land.relief.as_ref().map_or(0., |r| {
            r.mask
                .iter()
                .flatten()
                .flatten()
                .map(|q| (q[0] - c.x).hypot(q[1] - c.y))
                .fold(0., f64::max)
                + r.width as f64
        });
        let range = pitch + 2. * width + radius;
        let tracks = nearby(&base, c, range);
        if tracks.is_empty()
            || land.relief.is_none() && tracks.iter().any(|a| overlaps(&land.metal, a))
        {
            continue;
        }
        let local = nearby(&allowed, c, range);
        // Never let an arm enter a neighboring land's relief, even when
        // their two masks overlap.
        let others: Areas = lands
            .iter()
            .filter(|l| l.id != land.id)
            .filter_map(|l| l.relief.as_ref())
            .flat_map(|a| nearby(&a.mask, c, range))
            .collect();
        let space = local.overlay(&others, Difference, FillRule::NonZero);
        let mut conductors = Areas::new();
        for &[u, v] in hatch::axes(p.hatch) {
            let coord = -v * c.x + u * c.y;
            for n in [(coord / pitch).floor(), (coord / pitch).ceil()] {
                let d = n * pitch - coord;
                if d.abs() < width / 2. {
                    continue;
                }
                let tip = P {
                    x: c.x - v * d,
                    y: c.y + u * d,
                };
                // Require the stroke itself at the projected center. A
                // nearby sliver on the side of the link does not qualify.
                let witness = rect(tip.x, tip.y, width / 8., width / 8.);
                if !witness
                    .overlay(&tracks, Difference, FillRule::NonZero)
                    .is_empty()
                {
                    continue;
                }
                let link = vec![vec![bar(c, tip, width)]];
                let path = if let Some(r) = &land.relief {
                    link.overlay(&r.mask, Difference, FillRule::NonZero)
                } else {
                    link
                };
                if path.len() == 1
                    && path
                        .overlay(&space, Difference, FillRule::NonZero)
                        .is_empty()
                    && overlaps(&tracks, &path[0])
                    && (land.relief.is_some() || overlaps(&land.metal, &path[0]))
                {
                    conductors.extend(path);
                }
            }
        }
        let Some(r) = &land.relief else {
            added.extend(conductors);
            continue;
        };
        if eda_model::dimension::scalar(r.width, None) < min || !r.has_gaps(c, radius) {
            continue;
        }
        // Remove necks formed by clipping the band. Re-intersect the
        // opening so rounding can never enlarge it into an exclusion.
        let free = space.overlay(&r.mask, Difference, FillRule::NonZero);
        let band = offset(&r.mask, width).overlay(&free, Intersect, FillRule::NonZero);
        let half = (min.native() as f64 * 0.5 - 1.).max(0.);
        let band = offset(&offset(&band, -half), half).overlay(&band, Intersect, FillRule::NonZero);
        let mut returns = band.overlay(&conductors, Union, FillRule::NonZero);
        returns.retain(|part| overlaps(&tracks, part));
        if returns.is_empty() {
            continue;
        }
        let mut arms = Areas::new();
        for t in &r.tips {
            let dx = t.x - c.x;
            let dy = t.y - c.y;
            let factor = width * 0.25 / dx.hypot(dy);
            let end = P {
                x: t.x + factor * dx,
                y: t.y + factor * dy,
            };
            let arm = vec![bar(c, end, r.width as f64)];
            let witness = rect(
                end.x,
                end.y,
                width.min(r.width as f64) * 0.0625,
                width.min(r.width as f64) * 0.0625,
            );
            if witness
                .overlay(&returns, Difference, FillRule::NonZero)
                .is_empty()
                && arm
                    .overlay(&space, Difference, FillRule::NonZero)
                    .is_empty()
                && overlaps(&land.metal, &arm)
                && overlaps(&returns, &arm)
            {
                arms.push(arm);
            }
        }
        if !arms.is_empty() {
            added.extend(
                returns
                    .overlay(&arms, Union, FillRule::NonZero)
                    .into_iter()
                    .filter(|a| overlaps(&land.metal, a)),
            );
        }
    }
    base.overlay(&added, Union, FillRule::NonZero)
}
