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

pub(super) fn axes(hatch: Hatch) -> &'static [XY] {
    use std::f64::consts::FRAC_1_SQRT_2 as D;
    match hatch {
        Hatch::Angled(_) => &[], // Source hatch uses windows. Outline mode needs no stripes.
        Hatch::Horizontal => &[[1., 0.]],
        Hatch::Vertical => &[[0., 1.]],
        Hatch::Grid90 => &[[1., 0.], [0., 1.]],
        Hatch::Grid45 => &[[D, D], [D, -D]],
    }
}
pub(super) fn metal(z: &Polygon) -> Areas {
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
    if p.mode == PourMode::Hatched {
        if p.track_width >= p.grid_size && p.min_length == 0 {
            paths.push(vec![boundary]);
        } else {
            for &axis in axes(p.hatch) {
                paths.extend(stripes(&boundary, axis, p.grid_size as f64, width, min));
            }
        }
    }
    // Union first so overlapping strokes don't cancel or produce separate
    // copper islands. The common pour pipeline then applies all exclusions.
    paths.overlay(&Areas::new(), Union, FillRule::NonZero)
}

/// KiCad's hatch grid is registered to the source page. It cuts square
/// windows in already clipped copper and leaves a border *inside* the
/// boundary. Two families of bands avoid enumerating empty grid cells.
pub(super) fn windows(z: &Polygon, body: Areas) -> Areas {
    let source = z.kicad.as_ref().unwrap();
    let p = z.pattern;
    let angle = match p.hatch {
        Hatch::Grid90 => 0.,
        Hatch::Grid45 => 45.,
        Hatch::Angled(a) => f64::from(a) * 1e-6,
        Hatch::Vertical | Hatch::Horizontal => unreachable!(),
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let pitch = p.grid_size as f64;
    let width = p.track_width.max(z.neck) as f64;
    if pitch <= width || body.is_empty() {
        return body;
    }
    let boundary = ring(&z.outline);
    let mut holes = offset(&body, -width);
    for axis in [[cos, sin], [sin, -cos]] {
        let along = [-axis[1], axis[0]];
        let (low, high) = extent(&boundary, axis);
        let (left, right) = extent(&boundary, along);
        let page = projection([source.origin.x as f64, source.origin.y as f64], axis);
        let shift = z.neck as f64 / 2. - page;
        let start = ((low - shift) / pitch).floor() as i64;
        let end = ((high - shift) / pitch).ceil() as i64;
        let mut bands = vec![];
        for i in start..=end {
            let a = i as f64 * pitch + shift;
            let b = a + pitch - width;
            let point = |x: f64, y: f64| [x * axis[0] + y * along[0], x * axis[1] + y * along[1]];
            bands.push(vec![
                point(a, left),
                point(b, left),
                point(b, right),
                point(a, right),
            ]);
        }
        holes = holes.overlay(&bands, Intersect, FillRule::NonZero);
    }
    // Offset/clip can leave a triangle with two identical vertices at
    // native precision. Discard only these generated windows, never
    // pre-existing clearances or cutouts in the clipped body.
    holes.retain(|shape| {
        let r = &shape[0];
        r.len() != 3
            || !r
                .iter()
                .zip(r.iter().cycle().skip(1))
                .any(|(p, q)| p.map(f64::round) == q.map(f64::round))
    });
    body.overlay(&holes, Difference, FillRule::NonZero)
}
