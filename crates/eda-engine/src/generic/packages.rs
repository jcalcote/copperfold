//! Original nominal land patterns. Dimensions are millimeters, centered at the
//! placement origin. Pad numbering is counterclockwise looking down from top.
use super::*;
use crate::library::authoring::{mm, pad};
use eda_model::{Footprint, PadShape, schematic::LegendLine};
// Earlier development builds stored screen Y instead of board Y for multi-row packages.
// A new identity ensures a corrected pattern only reaches old boards through an ECO.
fn dual_row(name: &str) -> bool {
    ["DIP", "SOIC", "Grid", "SOT"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}
pub(super) fn pattern_id(name: &str) -> Id {
    id("fp", name, usize::from(dual_row(name)))
}

pub fn pattern(name: &str) -> Result<Footprint> {
    let mut centers = Vec::new();
    let row = |n: usize, pitch: f64| (0..n).map(move |i| (i as f64 - (n - 1) as f64 / 2.) * pitch);
    let count = |prefix: &str| -> Result<usize> {
        let n = name
            .strip_prefix(prefix)
            .context("Unknown package")?
            .parse::<usize>()?;
        ensure!((1..=20).contains(&n), "Invalid contact count");
        Ok(n)
    };
    // pitch between centers, pad width and height, finished hole diameter
    let (pitch, w, h, d) = match name {
        "0402" => (1., 0.55, 0.6, 0.),
        "0603" => (1.70, 0.90, 0.80, 0.),
        "0805" => (2., 1.15, 1.4, 0.),
        "1206" => (3.1, 1.4, 1.8, 0.),
        "1210" => (3.1, 1.4, 2.7, 0.),
        "1812" => (4.5, 1.6, 3.4, 0.),
        "2010" => (4.9, 1.7, 2.8, 0.),
        "2512" => (6.1, 1.9, 3.4, 0.),
        "SOD323" => (2.1, 0.9, 0.8, 0.),
        "SOD123" => (3.3, 1.2, 1.2, 0.),
        "SMA" => (4.2, 2.2, 2., 0.),
        "SMB" => (4.3, 2.3, 2.5, 0.),
        "HC49" => (4.88, 1.7, 1.7, 0.9),
        "DO35" => (7.62, 1.6, 1.6, 0.8),
        "DO41" => (10.16, 2., 2., 1.1),
        "TestPad" | "TestHole" => {
            centers.push((0., 0.));
            (0., 1.8, 1.8, if name == "TestPad" { 0. } else { 1. })
        }
        "Inline3" | "TO220" => {
            let large = name == "TO220";
            centers.extend(row(3, if large { 2.54 } else { 1.27 }).map(|x| (x, 0.)));
            if large {
                (0., 1.9, 2.5, 1.2)
            } else {
                (0., 1.02, 1.65, 0.7)
            }
        }
        "SOT23" | "SOT23-5" => {
            centers.push((-1.1, -0.95));
            if name == "SOT23" {
                centers.extend([(-1.1, 0.95), (1.1, 0.)]);
            } else {
                centers.extend([(-1.1, 0.), (-1.1, 0.95), (1.1, 0.95), (1.1, -0.95)]);
            }
            (0., 1.2, 0.6, 0.)
        }
        "DIP14Osc" => {
            centers.extend([(-3.81, -7.62), (-3.81, 7.62), (3.81, 7.62), (3.81, -7.62)]);
            (0., 1.8, 1.8, 0.9)
        }
        _ if name.starts_with("DIP") || name.starts_with("SOIC") || name.starts_with("Grid") => {
            let (n, span, step, land) = if name.starts_with("SOIC") {
                (count("SOIC")?, 5.4, 1.27, (0., 1.6, 0.65, 0.))
            } else if name.starts_with("Grid") {
                (count("Grid")?, 5.08, 2.54, (0., 1.8, 1.8, 1.))
            } else {
                (count("DIP")?, 7.62, 2.54, (0., 1.65, 1.65, 0.85))
            };
            ensure!(n % 2 == 0, "Dual rows need even count");
            for sign in [-1., 1.] {
                centers.extend(row(n / 2, step).map(|y| (sign * span / 2., -sign * y)));
            }
            land
        }
        _ if name.starts_with("Row") || name.starts_with("Terminal") => {
            let (n, pitch, size, hole) = if name.starts_with("Terminal") {
                (count("Terminal")?, 5.08, 2.8, 1.35)
            } else if name.starts_with("Row5x") {
                (count("Row5x")?, 5.08, 2.2, 1.1)
            } else {
                (count("Row")?, 2.54, 1.75, 1.)
            };
            centers.extend(row(n, pitch).map(|x| (x, 0.)));
            (0., size, size, hole)
        }
        _ => {
            let pitch = name
                .strip_prefix("Axial")
                .or_else(|| name.strip_prefix("Radial"))
                .context("Unknown land pattern")?
                .parse::<f64>()?;
            ensure!((2.5..=25.).contains(&pitch), "Invalid pitch");
            if pitch >= 15. {
                (pitch, 2.2, 2.2, 1.1)
            } else {
                (pitch, 1.7, 1.7, 0.9)
            }
        }
    };
    if centers.is_empty() {
        centers.extend([(-pitch / 2., 0.), (pitch / 2., 0.)]);
    }
    let mut fp = crate::fixture::two_pad(name, "1", ("1", "1"), "0", PadShape::Rectangle);
    fp.name = format!("CF_{name}");
    fp.id = pattern_id(name);
    let geometry_key = if dual_row(name) {
        format!("{name}:top")
    } else {
        name.to_string()
    };
    let mut proto = fp.pads[0].clone();
    proto.width = mm(w);
    proto.height = mm(h);
    proto.drill = mm(d);
    proto.layer_mask = if d > 0. { 3 } else { 1 };
    let mut max = 0.;
    fp.pads = centers
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            max = f64::max(max, y.abs() + h / 2.);
            let mut p = pad(&proto, &(i + 1).to_string(), Point::new(mm(x), mm(-y)));
            p.id = id("pad", &geometry_key, i);
            p.shape = if name == "TestPad" {
                PadShape::Circle
            } else if d == 0. {
                PadShape::RoundedRectangle
            } else if i == 0 {
                PadShape::Rectangle
            } else if w == h {
                PadShape::Circle
            } else {
                PadShape::Obround
            };
            p
        })
        .collect();
    // Put the first-terminal mark outside copper and the mask aperture.
    let x = centers[0].0;
    let mark_y = mm(if dual_row(name) {
        max + 0.42
    } else {
        -max - 0.42
    });
    fp.legend = vec![LegendLine {
        bottom: false,
        id: id("mark", &geometry_key, 0),
        width: mm(0.15),
        vertices: vec![
            Point::new(mm(x - 0.28), mark_y),
            Point::new(mm(x + 0.28), mark_y),
        ],
    }];
    Ok(fp)
}
