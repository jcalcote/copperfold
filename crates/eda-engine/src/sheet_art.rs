//! One pen path in sheet millimetres for output, canvas and selection. Only
//! area operations close open paths. Angle calculations use sheet Y down.
pub use eda_model::schematic::Sweep;
use eda_model::{
    Point,
    schematic::{DrawingKind::*, FillStyle, PenStyle, SheetGraphic},
};
use kurbo::{BezPath, PathEl, Shape};

const MM: f64 = 0.00000254;
const ACCURACY: f64 = 0.00001;
fn mm(p: Point) -> kurbo::Point {
    kurbo::Point::new(p.x as f64 * MM, p.y as f64 * MM)
}

pub fn path(g: &SheetGraphic) -> BezPath {
    let a = mm(g.start);
    let b = mm(g.end);
    let mut p = BezPath::new();
    p.move_to(a);
    match g.kind {
        Line | Polygon => {
            for &q in &g.controls {
                p.line_to(mm(q));
            }
            p.line_to(b);
            if g.kind == Polygon {
                p.close_path();
            }
        }
        Image | Rectangle | RoundRectangle if !g.collapsed => {
            return kurbo::RoundedRect::from_points(
                a,
                b,
                g.corner_radius.unwrap_or_default() as f64 * MM,
            )
            .to_path(ACCURACY);
        }
        Image | Rectangle | RoundRectangle => p.line_to(b),
        Ellipse => {
            return kurbo::Ellipse::from_rect(kurbo::Rect::from_points(a, b)).to_path(ACCURACY);
        }
        Circle => {
            let radius = if g.collapsed {
                g.width_mm() * 0.5 + 0.0001
            } else {
                a.distance(b)
            };
            return kurbo::Circle::new(a, radius).to_path(ACCURACY);
        }
        Bezier => {
            if let [c, d] = g.controls.as_slice() {
                p.curve_to(mm(*c), mm(*d), b);
            }
        }
        Arc => {
            if let Some(s) = g
                .controls
                .first()
                .and_then(|m| Sweep::through(g.start, *m, g.end))
            {
                let r = s.radius * MM;
                let arc = kurbo::Arc::new(
                    (s.center[0] * MM, s.center[1] * MM),
                    (r, r),
                    s.start,
                    s.angle,
                    0.,
                );
                p.extend(arc.append_iter(ACCURACY));
                // KiCad plots arcs counterclockwise regardless of the order
                // of the three source points. Preserve their order for edits.
                if s.angle > 0. && g.style.pen != PenStyle::Solid {
                    return p.reverse_subpaths();
                }
                if g.start == g.end {
                    p.close_path();
                }
            }
        }
    }
    p
}
/// Interior and selection boundary. A filled circular arc is a sector.
/// Only its area joins the center. The pen follows the original sweep.
pub fn region(g: &SheetGraphic) -> BezPath {
    let mut p = path(g);
    if g.style.fill.is_some()
        && g.kind == Arc
        && g.start != g.end
        && let Some(s) = g
            .controls
            .first()
            .and_then(|m| Sweep::through(g.start, *m, g.end))
    {
        p.line_to((s.center[0] * MM, s.center[1] * MM));
        p.close_path();
    }
    p
}
pub fn bounds(g: &SheetGraphic) -> [Point; 2] {
    let rect = region(g).bounding_box();
    [rect.origin(), kurbo::Point::new(rect.x1, rect.y1)]
        .map(|p| Point::new((p.x / MM).round() as i64, (p.y / MM).round() as i64))
}
pub fn flatten(path: &BezPath, tolerance: f64) -> Vec<[f64; 2]> {
    let mut pts = vec![];
    kurbo::flatten(path.iter(), tolerance.max(ACCURACY), |e| match e {
        PathEl::MoveTo(p) | PathEl::LineTo(p) => pts.push([p.x, p.y]),
        PathEl::ClosePath if !pts.is_empty() => pts.push(pts[0]),
        _ => {}
    });
    pts
}
pub fn dash(g: &SheetGraphic) -> Vec<f64> {
    use PenStyle::*;
    let width = g.width_mm();
    let [long, gap] = g.style.dash.map(|n| n as f64 * width / 1000.);
    let dot = width * 0.2;
    match g.style.pen {
        Solid => vec![],
        Dash => vec![long, gap],
        Dot => vec![dot, gap],
        DashDot => vec![long, gap, dot, gap],
        DashDotDot => vec![long, gap, dot, gap, dot, gap],
    }
}

/// Clip hatch lines against even-odd interiors, including nested contours.
/// Bucket edge crossings by diagonal so long paths do not require rescanning.
pub fn hatches(g: &SheetGraphic, points: &[[f64; 2]]) -> Vec<[[f64; 2]; 2]> {
    let mut lines = vec![];
    let Some(f) = g.style.fill else { return lines };
    if f.style == FillStyle::Solid || points.len() < 3 {
        return lines;
    }
    // Single diagonals use intercept spacing. The crossed pattern uses
    // perpendicular spacing and an edge aligned to the pattern origin.
    let (step, offset) = if f.style == FillStyle::CrossHatch {
        let unit = g.width_mm() * std::f64::consts::SQRT_2;
        (20. * unit, unit / 4.)
    } else {
        (20. * g.width_mm(), 0.)
    };
    for sign in [1., -1.] {
        if sign < 0. && f.style == FillStyle::Hatch
            || sign > 0. && f.style == FillStyle::ReverseHatch
        {
            continue;
        }
        let mut hits = std::collections::BTreeMap::<i64, Vec<f64>>::new();
        for (&[x, y], &[u, v]) in points.iter().zip(points.iter().cycle().skip(1)) {
            let a = (x + sign * y + offset) / step;
            let b = (u + sign * v + offset) / step;
            for n in a.min(b).ceil() as i64..a.max(b).ceil() as i64 {
                hits.entry(n)
                    .or_default()
                    .push(x + (u - x) * (n as f64 - a) / (b - a));
            }
        }
        for (n, mut xs) in hits {
            xs.sort_by(f64::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                lines.push(pair.map(|x| [x, sign * (step * n as f64 - offset - x)]));
            }
        }
    }
    lines
}
/// A single unoutlined mesh avoids both visible seams and repeated alpha
/// application at internal edges. Leave the source point list untouched.
pub fn interior(points: &[[f64; 2]]) -> anyhow::Result<Vec<[[f64; 2]; 3]>> {
    use i_overlay::{core::fill_rule::FillRule, float::simplify::SimplifyShape};
    let mut tris = vec![];
    if points.len() < 3 {
        return Ok(tris);
    }
    for area in points.simplify_shape(FillRule::EvenOdd) {
        let mut holes = vec![];
        let mut pts = vec![];
        for ring in area {
            if !pts.is_empty() {
                holes.push(pts.len())
            }
            pts.extend(ring);
        }
        let coords = pts.as_flattened();
        let ids = earcutr::earcut(coords, &holes, 2)?;
        anyhow::ensure!(
            earcutr::deviation(coords, &holes, 2, &ids) < 1e-6,
            "Incomplete sheet fill"
        );
        tris.extend(ids.as_chunks::<3>().0.iter().map(|t| t.map(|i| pts[i])));
    }
    Ok(tris)
}
