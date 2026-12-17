//! Generate physical metal before board, obstacle and thermal clipping.
use super::*;
use eda_model::pcb::{Hatch, Polygon, PourMode};

fn projection([x, y]: XY, [u, v]: XY) -> f64 {
    x * u + y * v
}
fn extent(points: &Ring, axis: XY) -> (f64, f64) {
    points
        .iter()
        .map(|&p| projection(p, axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

/// Clip parallel tracks independently before crossing the two families. This
/// keeps minimum-length filtering local to each span of a concave outline.
fn stripes(boundary: &Ring, axis: XY, pitch: f64, width: f64, min: f64) -> Areas {
    let normal = [-axis[1], axis[0]];
    let (start, end) = extent(boundary, axis);
    let (lo, hi) = extent(boundary, normal);
    let mut tracks = Vec::new();
    for n in ((lo - width / 2.) / pitch).ceil() as i64..=((hi + width / 2.) / pitch).floor() as i64
    {
        let center = n as f64 * pitch;
        let point = |x: f64, y: f64| [x * axis[0] + y * normal[0], x * axis[1] + y * normal[1]];
        let a = center - width / 2.;
        let b = center + width / 2.;
        tracks.push(vec![
            point(start, a),
            point(end, a),
            point(end, b),
            point(start, b),
        ]);
    }
    let mut spans = boundary.overlay(&tracks, Intersect, FillRule::NonZero);
    if min > 0. {
        spans.retain(|s| {
            let (a, b) = extent(&s[0], axis);
            b - a >= min
        });
    }
    spans
}

pub(super) fn metal(z: &Polygon) -> Areas {
    use std::f64::consts::FRAC_1_SQRT_2 as D;
    let boundary = ring(&z.outline);
    let p = z.pattern;
    let width = p.track_width as f64;
    let min = p.min_length as f64;
    // The authored outline is the centerline, including for outline-only.
    let mut paths: Areas = boundary
        .iter()
        .zip(boundary.iter().cycle().skip(1))
        .filter(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) >= min)
        .map(|(&[x, y], &[u, v])| {
            vec![envelope(
                Shape::Capsule(P { x, y }, P { x: u, y: v }, width / 2.),
                0.,
            )]
        })
        .collect();
    let axes: &[XY] = match p.hatch {
        Hatch::Horizontal => &[[1., 0.]],
        Hatch::Vertical => &[[0., 1.]],
        Hatch::Grid90 => &[[1., 0.], [0., 1.]],
        Hatch::Grid45 => &[[D, D], [D, -D]],
    };
    if p.mode == PourMode::Hatched {
        if p.track_width >= p.grid_size {
            paths.push(vec![boundary]);
        } else {
            for &axis in axes {
                paths.extend(stripes(&boundary, axis, p.grid_size as f64, width, min));
            }
        }
    }
    // Union first so overlapping strokes don't cancel or produce separate
    // copper islands. The common pour pipeline then applies all exclusions.
    paths.overlay(&Areas::new(), Union, FillRule::NonZero)
}
