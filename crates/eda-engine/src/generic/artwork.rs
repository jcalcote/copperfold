//! Footprint-local mechanical paths and silk trimmed around pad and hole envelopes.
use super::*;
use crate::library::authoring::mm;
use eda_model::{Footprint, schematic::LegendLine};

fn rectangle(l: i64, b: i64, r: i64, t: i64) -> Vec<Point> {
    [(l, b), (r, b), (r, t), (l, t), (l, b)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec()
}

// Remove the interval inside each expanded box. The square expansion is
// conservative even at rounded corners and includes the stroke end caps.
fn trim(a: Point, b: Point, boxes: &[(Point, i64, i64)], gap: i64) -> Vec<Vec<Point>> {
    let mut blocked = Vec::new();
    for &(p, w, h) in boxes {
        let (mut lo, mut hi) = (0_f64, 1_f64);
        for (x, y, c, r) in [(a.x, b.x, p.x, w / 2 + gap), (a.y, b.y, p.y, h / 2 + gap)] {
            if x == y {
                if (x - c).abs() > r {
                    hi = -1.;
                }
            } else {
                let t = |d: i64| (c + d - x) as f64 / (y - x) as f64;
                lo = lo.max(t(-r).min(t(r)));
                hi = hi.min(t(-r).max(t(r)));
            }
        }
        if lo <= hi {
            blocked.push((lo, hi));
        }
    }
    blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |t: f64| {
        Point::new(
            a.x + ((b.x - a.x) as f64 * t).round() as i64,
            a.y + ((b.y - a.y) as f64 * t).round() as i64,
        )
    };
    let mut pieces = vec![];
    let mut start = 0.;
    for (lo, hi) in blocked.into_iter().chain([(1., 1.)]) {
        if lo > start && at(start) != at(lo) {
            pieces.push(vec![at(start), at(lo)]);
        }
        start = start.max(hi);
    }
    pieces
}

pub(super) fn generate(
    fp: &mut Footprint,
    body: &PackageBody,
    boxes: &[(Point, i64, i64)],
    key: &str,
) -> Result<()> {
    ensure!(
        (200..=500000).contains(&body.width_um)
            && (200..=500000).contains(&body.height_um)
            && (!body.round || body.width_um == body.height_um),
        "Body dimensions must be 0.2–500 mm. Round bodies need equal dimensions."
    );
    ensure!(
        body.x_um.unsigned_abs() <= 500000
            && body.y_um.unsigned_abs() <= 500000
            && body.courtyard_um <= 500000
            && body.clearance_um <= 500000,
        "Check body center and clearances"
    );
    let units = |u: i64| mm(u as f64 / 1000.);
    let (x, y) = (units(body.x_um.into()), units(body.y_um.into()));
    let (w, h) = (
        units(body.width_um.into()) / 2,
        units(body.height_um.into()) / 2,
    );
    let outline = |d: i64| {
        if body.round {
            (0..=64)
                .map(|i| {
                    let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 64.).sin_cos();
                    Point::new(
                        x + ((w + d) as f64 * cos).round() as i64,
                        y + ((w + d) as f64 * sin).round() as i64,
                    )
                })
                .collect()
        } else {
            rectangle(x - w - d, y - h - d, x + w + d, y + h + d)
        }
    };
    fp.details.assembly = outline(0);
    let (mut l, mut b, mut r, mut t) = (x - w, y - h, x + w, y + h);
    for &(p, pw, ph) in boxes {
        l = l.min(p.x - pw / 2);
        r = r.max(p.x + pw / 2);
        b = b.min(p.y - ph / 2);
        t = t.max(p.y + ph / 2);
    }
    let margin = units(body.courtyard_um.into());
    fp.details.courtyard = rectangle(l - margin, b - margin, r + margin, t + margin);
    let gap = units(body.clearance_um.into()) + mm(0.075) + 2;
    let mut silk: Vec<_> = outline(mm(0.15))
        .windows(2)
        .flat_map(|pair| trim(pair[0], pair[1], boxes, gap))
        .collect();
    ensure!(
        !silk.is_empty(),
        "No silk remains. Increase body size or reduce silk clearance."
    );
    if body.mark != PackageMark::None {
        let first = &fp.pads[0];
        let p = if body.mark == PackageMark::PinOne {
            fp.pads.iter().find(|p| p.number == "1").unwrap_or(first)
        } else {
            first
        };
        let (px, py) = (p.position.x, p.position.y);
        let side = if px - l <= r - px { -1 } else { 1 };
        let cx = if side < 0 { l } else { r } + side * (gap + mm(0.50));
        let d = mm(0.30);
        let q = |dx, dy| Point::new(cx + side * dx, py + dy);
        match body.mark {
            PackageMark::PinOne => silk.push(vec![q(d, -d), q(-d, 0), q(d, d), q(d, -d)]),
            PackageMark::Positive | PackageMark::Negative => {
                silk.push(vec![q(-d, 0), q(d, 0)]);
                if body.mark == PackageMark::Positive {
                    silk.push(vec![q(0, -d), q(0, d)]);
                }
            }
            PackageMark::None => {}
        }
    }
    ensure!(
        fp.details
            .courtyard
            .iter()
            .chain(silk.iter().flatten())
            .all(|p| p.x.abs().max(p.y.abs()) <= mm(500.)),
        "Artwork extends beyond ±500 mm"
    );
    fp.legend = silk
        .into_iter()
        .enumerate()
        .map(|(i, vertices)| LegendLine {
            id: id("silk", key, i),
            bottom: false,
            width: mm(0.15),
            vertices,
        })
        .collect();
    Ok(())
}
