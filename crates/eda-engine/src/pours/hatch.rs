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
    if end - start < min {
        return Areas::new();
    }
    let mut first = ((lo - width / 2.) / pitch).ceil() as i64;
    let mut last = ((hi + width / 2.) / pitch).floor() as i64;
    if width >= pitch {
        // Outside strips are contained in the outermost strips that cross
        // the bounds. A contained span cannot qualify if its superset fails.
        first = ((lo + width / 2.) / pitch).floor() as i64;
        last = ((hi - width / 2.) / pitch).ceil() as i64;
        if first >= last {
            return vec![vec![boundary.clone()]];
        }
    }
    // Clip only disjoint tracks together. For touching/overlapping strips,
    // interleave families, filter each, and union incrementally to bound memory.
    let stride = (width / pitch).floor() as i64 + 1;
    let mut spans = Areas::new();
    for offset in 0..stride.min(last - first + 1) {
        let mut tracks = Vec::new();
        for n in (first + offset..=last).step_by(stride as usize) {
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
        let mut clipped = boundary.overlay(&tracks, Intersect, FillRule::NonZero);
        if min > 0. {
            clipped.retain(|s| {
                let (a, b) = extent(&s[0], axis);
                b - a >= min
            });
        }
        spans = if spans.is_empty() {
            clipped
        } else {
            spans.overlay(&clipped, Union, FillRule::NonZero)
        };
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
        if p.track_width >= p.grid_size && p.min_length == 0 {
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
