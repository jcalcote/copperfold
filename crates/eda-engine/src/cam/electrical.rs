//! Connectivity of positive copper. Neither file attributes nor the electrical
//! reference participate in constructing the islands.
use super::*;
use i_overlay::{
    core::{
        fill_rule::FillRule::NonZero,
        overlay_rule::OverlayRule::{Difference, Intersect},
    },
    float::single::SingleFloatOverlay,
};
use std::{collections::BTreeSet, f64::consts::TAU};
mod compare;
pub use compare::*;

pub type Member = (usize, usize);
type Ring = Vec<[f64; 2]>;
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Extraction {
    pub islands: [usize; 2],
    pub groups: Vec<Vec<Member>>,
    pub profile_checked: bool,
    #[serde(skip)]
    source: [u8; 32],
    /// Post-drill contours per group and source layer, for CAM picking only.
    #[serde(skip)]
    pub contours: Vec<Vec<(usize, Vec<Vec<Point>>)>>,
}
impl Extraction {
    /// A split stroke can have a different net on each side of a bore.
    pub fn group_at(&self, member: Member, point: Point) -> Option<usize> {
        let mut groups = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.contains(&member));
        let (first, _) = groups.next()?;
        if groups.next().is_none() {
            return Some(first);
        }
        self.contours.iter().position(|pieces| {
            pieces.iter().any(|(i, area)| {
                *i == member.0
                    && area
                        .iter()
                        .filter(|ring| {
                            let mut a = ring.last().unwrap();
                            let mut inside = false;
                            for b in *ring {
                                let cross = Point(b.0 - a.0, b.1 - a.1)
                                    .cross(Point(point.0 - a.0, point.1 - a.1));
                                if (a.1 > point.1) != (b.1 > point.1) && (cross > 0) == (b.1 > a.1)
                                {
                                    inside = !inside
                                }
                                a = b;
                            }
                            inside
                        })
                        .count()
                        % 2
                        == 1
            })
        })
    }
}
const SEGMENTS: usize = 128;
// 50 nm margin covers overlay grid rounding within our 1 m window.
// Use inscribed/circumscribed arcs in opposite directions on tools and
// copper. A change in connectivity or membership is inconclusive.
const MARGIN: f64 = 50000.;
fn outline(f: &Feature, t: &Aperture, outer: bool) -> Result<Ring> {
    let delta = if outer { MARGIN } else { -MARGIN };
    let radius = if outer {
        (t.radius as f64 + delta) / (TAU / (2 * SEGMENTS) as f64).cos()
    } else {
        t.radius as f64 + delta
    };
    ensure!(
        t.width.min(t.height) > 200_000 && (t.radius == 0 || radius > 0.),
        "feature below extraction precision"
    );
    let mut ring = vec![];
    let arc = |ring: &mut Ring, x: f64, y: f64, angle: f64, n: usize| {
        for k in 0..=n {
            let (sin, cos) = (angle + TAU * k as f64 / SEGMENTS as f64).sin_cos();
            ring.push([x + radius * cos, y + radius * sin]);
        }
    };
    match f.kind {
        Kind::Stroke(a, b) => {
            ensure!(t.shape == "Circle", "unsupported non-circular stroke");
            let theta = ((b.1 - a.1) as f64).atan2((b.0 - a.0) as f64);
            arc(
                &mut ring,
                b.0 as f64,
                b.1 as f64,
                theta - TAU / 4.,
                SEGMENTS / 2,
            );
            arc(
                &mut ring,
                a.0 as f64,
                a.1 as f64,
                theta + TAU / 4.,
                SEGMENTS / 2,
            );
        }
        Kind::Hit(c) | Kind::Flash(c) => {
            let x = t.width as f64 / 2. - t.radius as f64;
            let y = t.height as f64 / 2. - t.radius as f64;
            for (k, (dx, dy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
                .into_iter()
                .enumerate()
            {
                if t.radius == 0 {
                    ring.push([c.0 as f64 + dx * (x + delta), c.1 as f64 + dy * (y + delta)]);
                } else {
                    arc(
                        &mut ring,
                        c.0 as f64 + dx * x,
                        c.1 as f64 + dy * y,
                        k as f64 * TAU / 4.,
                        SEGMENTS / 4,
                    );
                }
            }
        }
        _ => anyhow::bail!("slots and regions unsupported"),
    }
    if t.angle != 0. {
        let c = f.kind.center();
        let (sin, cos) = t.angle.to_radians().sin_cos();
        for p in &mut ring {
            let (x, y) = (p[0] - c.0 as f64, p[1] - c.1 as f64);
            *p = [
                c.0 as f64 + x * cos - y * sin,
                c.1 as f64 + y * cos + x * sin,
            ];
        }
    }
    Ok(ring)
}
struct Bore {
    ids: Vec<Member>,
    plated: bool,
    center: Point,
    diameter: i64,
}
fn profile(layer: &Layer) -> Result<Vec<Point>> {
    ensure!(
        !layer.negative && (3..=1024).contains(&layer.features.len()),
        "unsupported profile size or polarity"
    );
    let mut path = vec![];
    for f in &layer.features {
        let Kind::Stroke(start, end) = f.kind else {
            anyhow::bail!("unsupported profile feature")
        };
        ensure!(
            !f.clear && start != end && path.last().is_none_or(|p| *p == start),
            "unsupported profile cutout or discontinuous outline"
        );
        if path.is_empty() {
            path.push(start)
        }
        path.push(end);
    }
    ensure!(path.pop() == Some(path[0]), "open profile");
    decode::check_contour(&path, &mut 1_000_000).context("unsupported profile")?;
    Ok(path)
}

// Conservative enclosure check. A profile edge in a feature bounding box
// may trim copper, even if every stroke endpoint is inside the board.
fn enclosed(path: &[Point], lo: Point, hi: Point) -> bool {
    let mut inside = false;
    let mut a = *path.last().unwrap();
    for &b in path {
        if a.0.min(b.0) <= hi.0
            && a.0.max(b.0) >= lo.0
            && a.1.min(b.1) <= hi.1
            && a.1.max(b.1) >= lo.1
        {
            return false;
        }
        let cross = Point(b.0 - a.0, b.1 - a.1).cross(Point(lo.0 - a.0, lo.1 - a.1));
        if (a.1 > lo.1) != (b.1 > lo.1) && (cross > 0) == (b.1 > a.1) {
            inside = !inside
        }
        a = b;
    }
    inside
}

impl Snapshot {
    fn source(&self, a: &[Assignment]) -> Result<[u8; 32]> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        serde_json::to_writer(&mut hash, &(a, &self.layers))?;
        Ok(hash.finalize().into())
    }

    pub fn extract(&self, a: &[Assignment]) -> Result<Extraction> {
        ensure!(a.len() == self.layers.len(), "incomplete assignments");
        ensure!(
            a.iter().filter(|v| v.role.foil()).count() == 2
                && !a.iter().any(|v| v.role == Role::Laser),
            "only two foils and mechanical through drills supported"
        );
        if let Some(issue) = self.issues(a).iter().find(|i| i.feature.is_none()) {
            anyhow::bail!("{}", issue.reason)
        }
        let boundary = a
            .iter()
            .position(|v| v.role == Role::Profile)
            .map(|i| profile(&self.layers[i]))
            .transpose()?;
        let mut bores = Vec::<Bore>::new();
        let mut total = 0;
        for (i, (l, v)) in self.layers.iter().zip(a).enumerate() {
            if !l.drill && !v.role.foil() {
                continue;
            }
            total += l.features.len();
            ensure!(
                total <= 512,
                "extraction limited to 512 copper and drill features"
            );
            ensure!(!l.negative, "negative copper unsupported");
            for (j, f) in l.features.iter().enumerate() {
                ensure!(
                    !f.clear && !matches!(f.kind, Kind::Region(_) | Kind::Slot(..)),
                    "{} #{}: clear, region or slot unsupported for electrical extraction. Review plotted geometry directly",
                    l.name,
                    j + 1
                );
                let (p, q) = f.bounds(l);
                ensure!(
                    boundary.as_ref().is_none_or(|path| enclosed(path, p, q)),
                    "{} #{} may intersect or fall outside profile",
                    l.name,
                    j + 1
                );
                ensure!(
                    [p.0, p.1, q.0, q.1].iter().all(|x| x.abs() <= 500 * MM),
                    "outside ±500 mm extraction window"
                );
                if let Kind::Hit(c) = f.kind {
                    let plated = v.role != Role::Nonplated;
                    let d = l.tools[&f.tool].width;
                    if let Some(b) = bores
                        .iter_mut()
                        .find(|b| b.center == c && b.diameter == d && b.plated == plated)
                    {
                        b.ids.push((i, j));
                    } else {
                        for b in &bores {
                            let distance =
                                ((b.center.0 - c.0) as f64).hypot((b.center.1 - c.1) as f64);
                            ensure!(
                                distance > (b.diameter + d) as f64 * 0.501 + 2. * MARGIN,
                                "overlapping or ambiguous bores"
                            );
                        }
                        bores.push(Bore {
                            ids: vec![(i, j)],
                            plated,
                            center: c,
                            diameter: d,
                        });
                    }
                }
            }
        }
        let mut inner = self.solve(a, &bores, false)?;
        let outer = self.solve(a, &bores, true)?;
        ensure!(
            inner.groups == outer.groups && inner.islands == outer.islands,
            "ambiguous copper contact or drill isolation within polygon bounds"
        );
        inner.source = self.source(a)?;
        Ok(inner)
    }
    fn solve(&self, a: &[Assignment], bores: &[Bore], outer: bool) -> Result<Extraction> {
        let polygon = |(i, j): Member, positive| {
            let l = &self.layers[i];
            let f = &l.features[j];
            outline(f, &l.tools[&f.tool], positive)
        };
        let cuts = bores
            .iter()
            .map(|b| polygon(b.ids[0], !outer))
            .collect::<Result<Vec<_>>>()?;
        let mut groups = Vec::<BTreeSet<Member>>::new();
        let mut contours = Vec::<Vec<_>>::new();
        let mut islands = [0; 2];
        let mut budget = 15_000_000usize;
        for (side, role) in [Role::Top, Role::Bottom].into_iter().enumerate() {
            let i = a
                .iter()
                .position(|v| v.role == role)
                .context("missing foil")?;
            let l = &self.layers[i];
            let lands = (0..l.features.len())
                .map(|j| polygon((i, j), outer))
                .collect::<Result<Vec<_>>>()?;
            let pieces = lands.overlay(&cuts, Difference, NonZero);
            islands[side] = pieces.len();
            let mut seen = vec![0; l.features.len()];
            for piece in pieces {
                let len = piece.iter().map(Vec::len).sum::<usize>();
                budget = budget
                    .checked_sub(len * (lands.len() + bores.len()))
                    .context("extraction complexity limit")?;
                let mut ids = BTreeSet::new();
                let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                for p in &piece[0] {
                    for k in 0..2 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                for (j, land) in lands.iter().enumerate() {
                    if (0..2).any(|k| {
                        land.iter().all(|p| p[k] < lo[k]) || land.iter().all(|p| p[k] > hi[k])
                    }) {
                        continue;
                    }
                    if !piece.overlay(land, Intersect, NonZero).is_empty() {
                        seen[j] += 1;
                        ids.insert((i, j));
                    }
                }
                ensure!(!ids.is_empty(), "unresolved island");
                for b in bores.iter().filter(|b| b.plated) {
                    // A plated wall is continuous. Require the island to reach
                    // its actual cut boundary, including inner contours.
                    let r = b.diameter as f64 / 2.;
                    let d = piece
                        .iter()
                        .flatten()
                        .map(|p| (p[0] - b.center.0 as f64).hypot(p[1] - b.center.1 as f64))
                        .fold(f64::INFINITY, f64::min);
                    let wall = if outer {
                        r - MARGIN
                    } else {
                        (r + MARGIN) / (TAU / (2 * SEGMENTS) as f64).cos()
                    };
                    if d <= wall + 5000. {
                        ids.extend(&b.ids)
                    } else {
                        ensure!(d > r * 1.001 + 2. * MARGIN, "ambiguous plated contact")
                    }
                }
                let mut areas = vec![(
                    i,
                    piece
                        .into_iter()
                        .map(|ring| {
                            ring.into_iter()
                                .map(|p| Point(p[0].round() as i64, p[1].round() as i64))
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>(),
                )];
                // Only bore identities link pieces. A cut stroke can belong to
                // more than one island without connecting those islands.
                for k in (0..groups.len()).rev() {
                    if groups[k]
                        .intersection(&ids)
                        .any(|&(layer, _)| self.layers[layer].drill)
                    {
                        ids.extend(groups.swap_remove(k));
                        areas.extend(contours.swap_remove(k));
                    }
                }
                groups.push(ids);
                contours.push(areas);
            }
            for (j, n) in seen.into_iter().enumerate() {
                ensure!(n > 0, "{} #{} entirely removed by drill", l.name, j + 1);
                ensure!(
                    n == 1 || !matches!(l.features[j].kind, Kind::Flash(_)),
                    "{} #{} split land",
                    l.name,
                    j + 1
                );
            }
        }
        let groups = groups
            .into_iter()
            .map(|g| g.into_iter().collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let mut paired = groups.into_iter().zip(contours).collect::<Vec<_>>();
        paired.sort_by(|a, b| a.0.cmp(&b.0));
        let (groups, contours) = paired.into_iter().unzip();
        Ok(Extraction {
            profile_checked: a.iter().any(|v| v.role == Role::Profile),
            source: [0; 32],
            groups,
            islands,
            contours,
        })
    }
}
