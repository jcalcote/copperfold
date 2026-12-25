//! Compose custom metal before expanding it. In particular, eroding each
//! primitive separately loses copper along the seams of a composite land.
use crate::geometry::{self, P};
use anyhow::{Result, ensure};
use eda_model::{Footprint, FootprintPad, Point, schematic::Aperture};
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
type XY = [f64; 2];
type Areas = Vec<Vec<Vec<XY>>>;
fn segments(radius: f64, p: &FootprintPad) -> usize {
    let error = p.frame.max_error_nm.unwrap_or(5000) as f64 / 2.54;
    ((std::f64::consts::PI / (1. - error / radius).clamp(-1., 1.).acos()).round() as usize)
        .clamp(8, 4096)
}
/// Generate a one-sided strip for each straight edge. Fill the exposed
/// corners with inscribed chords starting at the incoming normal, stopping
/// at the outgoing normal. Union/difference handles reentrant corners,
/// intersecting offsets, and complete erosion of narrow necks.
fn expand(a: Areas, delta: f64, p: &FootprintPad) -> Areas {
    if delta == 0. || a.is_empty() {
        return a;
    }
    let mut bands = Areas::new();
    let mut add = |mut ring: Vec<XY>| {
        if crate::pours::area(&ring) < 0. {
            ring.reverse();
        }
        bands.push(vec![ring]);
    };
    let step = std::f64::consts::TAU / segments(delta.abs(), p) as f64;
    for ring in a.iter().flatten() {
        for i in 0..ring.len() {
            let x = ring[i];
            let y = ring[(i + 1) % ring.len()];
            let z = ring[(i + 2) % ring.len()];
            let normal = |a: XY, b: XY| {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let k = delta / dx.hypot(dy);
                [dy * k, -dx * k]
            };
            let u = normal(x, y);
            let v = normal(y, z);
            let plus = |a: XY, b: XY| [a[0] + b[0], a[1] + b[1]];
            add(vec![x, y, plus(y, u), plus(x, u)]);
            let cross = u[0] * v[1] - u[1] * v[0];
            if cross * delta <= 0. {
                continue;
            }
            let angle = cross.atan2(u[0] * v[0] + u[1] * v[1]);
            let (from, to, sign) = if p.frame.reverse_joins {
                (u, v, angle.signum())
            } else {
                (v, u, -angle.signum())
            };
            let mut wedge = vec![y, plus(y, from)];
            let mut turn = step;
            while turn < angle.abs() - 1e-6 {
                let (sin, cos) = (turn * sign).sin_cos();
                wedge.push(plus(
                    y,
                    [from[0] * cos - from[1] * sin, from[0] * sin + from[1] * cos],
                ));
                turn += step;
            }
            wedge.push(plus(y, to));
            add(wedge);
        }
    }
    a.overlay(
        &bands,
        if delta > 0. {
            OverlayRule::Union
        } else {
            OverlayRule::Difference
        },
        FillRule::NonZero,
    )
}
/// The addressable anchor used by the graph lies inside the plotted
/// inscribed polygon. The entire contour participates via artwork::placed.
pub(crate) fn inner_anchor(p: &FootprintPad, shape: geometry::Shape) -> geometry::Shape {
    if p.custom.is_some()
        && let geometry::Shape::Circle(c, r) = shape
    {
        let n = segments(r, p).next_multiple_of(8);
        geometry::Shape::Circle(
            c,
            (r * (std::f64::consts::PI / n as f64).cos() - 1.).max(0.),
        )
    } else {
        shape
    }
}
fn metal(fp: &Footprint, p: &FootprintPad) -> Areas {
    let anchor = geometry::placed_land(p, p.position.into(), 0, false);
    let mut ring: Vec<_> = if let geometry::Shape::Circle(c, r) = anchor {
        let n = segments(r, p).next_multiple_of(8);
        (0..n)
            .map(|i| {
                let theta = (i as f64 + 0.5) * std::f64::consts::TAU / n as f64
                    + p.frame.angle(0, false).to_radians();
                [c.x + r * theta.cos(), c.y + r * theta.sin()]
            })
            .collect()
    } else {
        anchor.outline(1).into_iter().map(|v| [v.x, v.y]).collect()
    };
    ring.dedup();
    let mut result = vec![vec![ring]];
    for r in fp
        .details
        .copper
        .iter()
        .filter(|r| r.pad == Some(p.id) && r.outline.filled)
    {
        let mut ring: Vec<_> = r
            .outline
            .vertices
            .iter()
            .map(|v| [v.x as f64, v.y as f64])
            .collect();
        if crate::pours::area(&ring) < 0. {
            ring.reverse();
        }
        let extra = expand(vec![vec![ring]], r.outline.width as f64 / 2., p);
        result = result.overlay(&extra, OverlayRule::Union, FillRule::NonZero);
    }
    result
}

pub fn contours(fp: &Footprint, p: &FootprintPad, delta: i64) -> Vec<Vec<Point>> {
    expand(metal(fp, p), delta as f64, p)
        .into_iter()
        .flat_map(|area| {
            // Dilation can close the mouth of a recess. Decompose any resulting
            // window with holes into positive triangles, never flash a hole dark.
            if area.len() < 2 {
                return area;
            }
            let mut coords = vec![];
            let mut holes = vec![];
            for (i, ring) in area.iter().enumerate() {
                if i != 0 {
                    holes.push(coords.len());
                }
                coords.extend_from_slice(ring);
            }
            let Ok(indices) = earcutr::earcut(coords.as_flattened(), &holes, 2) else {
                return vec![];
            };
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.iter().map(|&i| coords[i]).collect())
                .collect()
        })
        .filter_map(|ring| {
            let mut path: Vec<_> = ring
                .into_iter()
                .map(|[x, y]| Point::new(x.round() as i64, y.round() as i64))
                .collect();
            path.dedup();
            if path.last() == path.first() {
                path.pop();
            }
            (path.len() >= 3).then_some(path)
        })
        .collect()
}

pub fn validate(fp: &Footprint) -> Result<()> {
    for p in fp.pads.iter().filter(|p| p.custom.is_some()) {
        let paths = fp.details.copper.iter().filter(|r| r.pad == Some(p.id));
        ensure!(
            p.drill == 0
                && p.layer_mask == 1
                && p.width > 0
                && p.height > 0
                && paths.clone().next().is_some(),
            "Pad {} needs a positive surface anchor and custom polygon",
            p.number
        );
        for r in paths {
            let v = &r.outline.vertices;
            ensure!(
                r.outline.filled
                    && r.outline.width >= 0
                    && (3..=2048).contains(&v.len())
                    && v.iter().all(|v| v.x.unsigned_abs() <= 40_000_000_000
                        && v.y.unsigned_abs() <= 40_000_000_000)
                    && crate::board_shape::valid_outline(v),
                "Pad {} · Use a simple filled polygon without crossing or collapsed edges",
                p.number
            );
        }
        let a = metal(fp, p);
        ensure!(
            a.len() == 1 && a[0].len() == 1,
            "Pad {} · Join each polygon to the anchor or another polygon. Remove isolated islands and enclosed voids",
            p.number
        );
        for (name, paste, amount) in [
            ("paste", true, p.paste_expansion),
            ("solder mask", false, p.mask_expansion),
        ] {
            if !enabled(p, paste) {
                continue;
            }
            if let Some(d) = amount.filter(|d| *d < 0) {
                ensure!(
                    !contours(fp, p, d).is_empty(),
                    "Pad {} · Reduce negative {name} expansion to leave a nonempty opening",
                    p.number
                );
            }
        }
    }
    Ok(())
}
pub(crate) fn enabled(p: &FootprintPad, paste: bool) -> bool {
    p.process
        .is_none_or(|w| if paste { w.paste } else { w.mask } == Aperture::Land)
}
/// Reposition every linked primitive in the footprint frame. Independent
/// mask drawings intentionally have no pad linkage.
pub fn reposition(fp: &mut Footprint, old: &FootprintPad) {
    let Some(p) = fp.pads.iter().find(|p| p.id == old.id) else {
        return;
    };
    let angle = p.frame.angle(0, false) - old.frame.angle(0, false);
    if angle == 0. && p.position == old.position {
        return;
    }
    for r in fp.details.copper.iter_mut().filter(|r| r.pad == Some(p.id)) {
        for v in &mut r.outline.vertices {
            let d = P::from(*v).around(old.position.into(), angle);
            *v = Point::new(
                d.x.round() as i64 - old.position.x + p.position.x,
                d.y.round() as i64 - old.position.y + p.position.y,
            );
        }
    }
}

pub fn hits(s: &eda_model::ProjectState, at: Point) -> std::collections::HashSet<eda_model::Id> {
    if !crate::artwork::has_extensions(s) {
        return Default::default();
    }
    crate::artwork::placed(s)
        .regions
        .into_iter()
        .filter(|r| {
            r.pad_clearance.is_some()
                && r.distance(
                    &r.points.iter().copied().map(P::from).collect::<Vec<_>>(),
                    geometry::Shape::Circle(at.into(), 0.),
                ) == 0.
        })
        .map(|r| r.id)
        .collect()
}

pub fn contains(vertices: &[Point], point: P, tolerance: f64) -> bool {
    let ring: Vec<_> = vertices.iter().copied().map(P::from).collect();
    geometry::inside_polygon(point, &ring)
        || ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .any(|(&a, &b)| {
                geometry::separation(
                    geometry::Shape::Capsule(a, b, 0.),
                    geometry::Shape::Circle(point, tolerance),
                ) == 0.
            })
}

pub(crate) fn overlap(fp: &Footprint, i: usize, j: usize) -> bool {
    let a = &fp.pads[i];
    let b = &fp.pads[j];
    if a.custom.is_none() && b.custom.is_none() {
        return false;
    }
    let (a, b) = if a.custom.is_some() { (a, b) } else { (b, a) };
    let ring = contours(fp, a, 0);
    let Some(path) = ring.first() else {
        return true;
    };
    let v: Vec<_> = path.iter().copied().map(P::from).collect();
    let edges = || {
        v.iter()
            .zip(v.iter().cycle().skip(1))
            .map(|(&a, &b)| geometry::Shape::Capsule(a, b, 0.))
    };
    if b.custom.is_none() {
        let shape = geometry::placed_land(b, b.position.into(), 0, false);
        return geometry::inside_polygon(shape.midpoint(), &v)
            || edges().any(|e| geometry::separation(e, shape) == 0.);
    }
    let other = contours(fp, b, 0);
    let Some(path) = other.first() else {
        return true;
    };
    let w: Vec<_> = path.iter().copied().map(P::from).collect();
    geometry::inside_polygon(v[0], &w)
        || geometry::inside_polygon(w[0], &v)
        || w.iter().zip(w.iter().cycle().skip(1)).any(|(&x, &y)| {
            edges().any(|e| geometry::separation(e, geometry::Shape::Capsule(x, y, 0.)) == 0.)
        })
}

/// Replace the pad-linked outlines as one edit. Coordinates are relative to
/// the anchor, in displayed footprint axes, independent of the board side.
pub fn replace(fp: &mut Footprint, index: usize, vertices: &[Point]) -> Result<()> {
    use eda_model::schematic::{CopperRegion, CustomClearance, SymbolStroke};
    let mut next = fp.clone();
    let p = next
        .pads
        .get_mut(index)
        .ok_or_else(|| anyhow::anyhow!("Select an existing pad"))?;
    ensure!(
        p.layer_mask == 1 && p.drill == 0,
        "Select a top surface pad"
    );
    ensure!(
        (3..=2048).contains(&vertices.len())
            && vertices
                .iter()
                .all(|p| p.x.unsigned_abs() < 800_000_000 && p.y.unsigned_abs() < 800_000_000)
            && crate::board_shape::valid_outline(vertices),
        "Remove crossing edges and duplicate points. Use 3 to 2048 corners"
    );
    let zero = Point::default().into();
    let path: Vec<_> = vertices.iter().copied().map(P::from).collect();
    ensure!(
        geometry::inside_polygon(zero, &path)
            && geometry::board_distance(geometry::Shape::Circle(zero, 0.), &path).1 > 0.,
        "Keep the pad origin strictly inside the shape"
    );
    if p.custom.is_none() {
        p.shape = eda_model::PadShape::Rectangle;
        p.corner_radius = None;
        p.height = 2;
        p.width = 2;
        p.custom = Some(CustomClearance::Outline);
    }
    let id = p.id;
    let linked = &mut next.details.copper;
    let key = linked
        .iter()
        .find(|r| r.pad == Some(id))
        .map_or_else(eda_model::Id::new_v4, |r| r.outline.id);
    linked.retain(|r| r.pad != Some(id));
    linked.push(CopperRegion {
        pad: Some(id),
        outline: SymbolStroke {
            id: key,
            ink: Default::default(),
            width: 0,
            filled: true,
            vertices: vertices
                .iter()
                .map(|v| Point::new(v.x + p.position.x, v.y + p.position.y))
                .collect(),
        },
    });
    validate(&next)?;
    for i in 0..next.pads.len() {
        ensure!(
            i == index || !overlap(&next, index, i),
            "Shape touches pad {}. Leave a gap",
            next.pads[i].number
        );
    }
    *fp = next;
    Ok(())
}

/// Both MCP and the component editor save through SaveCustomPart. A placed
/// owner can only be used as the source of a new definition.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// PCB component UUID to copy. Omit when editing a local symbol.
    pub copy_from: Option<eda_model::Id>,
    /// Local component UUID. Omit when copying.
    pub symbol_id: Option<eda_model::Id>,
    pub change: Change,
}
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Native footprint axes, relative to the anchor. No repeated last point.
    Shape {
        pad_index: usize,
        vertices: Vec<Point>,
    },
    /// Native footprint coordinates. Opposite corners.
    MaskRectangle {
        artwork_index: usize,
        corners: [Point; 2],
    },
    DeleteMaskRectangle {
        artwork_index: usize,
    },
}
pub fn rectangle(path: &eda_model::schematic::SymbolStroke) -> bool {
    let [a, b, c, d] = path.vertices.as_slice() else {
        return false;
    };
    path.filled
        && path.width == 0
        && a.x != c.x
        && a.y != c.y
        && ((a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x)
            || (a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y))
}
pub fn set_rectangle(path: &mut eda_model::schematic::SymbolStroke, a: Point, b: Point) {
    path.vertices = vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
}
impl Edit {
    pub fn command(self, s: &eda_model::ProjectState) -> Result<crate::Command> {
        use crate::library::authoring;
        let (mut part, previous) = match (self.copy_from, self.symbol_id) {
            (Some(owner), None) => (authoring::placed_copy(s, owner)?, None),
            (None, Some(id)) => {
                let part = authoring::owned(s, id)?;
                let revision = part.symbol.import.as_ref().unwrap().revision.clone();
                (part, Some(revision))
            }
            _ => anyhow::bail!("Specify either a placed copy_from or a local symbol_id"),
        };
        match self.change {
            Change::Shape {
                pad_index,
                vertices,
            } => replace(&mut part.footprint, pad_index, &vertices)?,
            Change::MaskRectangle { artwork_index, .. }
            | Change::DeleteMaskRectangle { artwork_index } => {
                let artwork = &mut part.footprint.mask_artwork;
                let path = artwork
                    .get_mut(artwork_index)
                    .filter(|m| rectangle(m))
                    .ok_or_else(|| {
                        anyhow::anyhow!("Select an independent solder mask rectangle")
                    })?;
                if let Change::MaskRectangle {
                    corners: [a, b], ..
                } = self.change
                {
                    ensure!(
                        a.x != b.x && a.y != b.y,
                        "Use opposite corners with nonzero width and height"
                    );
                    set_rectangle(path, a, b);
                } else {
                    artwork.remove(artwork_index);
                }
            }
        }
        part.symbol.import.as_mut().unwrap().revision = eda_model::Id::new_v4().to_string();
        Ok(crate::Command::SaveCustomPart {
            part: Box::new(part),
            previous,
        })
    }
}
