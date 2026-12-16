//! Materialize generic footprints. Array transforms never move a schematic pin.
use super::*;
use crate::library::authoring::{mm, pad};
use eda_model::{
    Footprint, PadShape,
    schematic::{FootprintHole, LegendLine, PlatedSlot},
};
use std::collections::HashSet;

pub const MAX_ARRAYS: usize = 16;
pub const MAX_PADS: usize = 1024;

pub fn array_preset(package: &str) -> Result<Vec<PadArray>> {
    let fp = pattern(package)?;
    let p = &fp.pads[0];
    let um = |v| (crate::library::authoring::length(v) * 1000.).round() as u32;
    let mut a = PadArray {
        columns: fp.pads.len() as u16,
        width_um: um(p.width),
        height_um: um(p.height),
        drill_um: um(p.drill),
        shape: fp.pads.last().unwrap().shape,
        mount: if p.drill == 0 {
            ArrayMount::Smd
        } else {
            ArrayMount::ThroughHole
        },
        square_first: p.shape == PadShape::Rectangle,
        ..Default::default()
    };
    if matches!(package, "SOT23" | "SOT23-5") {
        // The opposite bank has one fewer contact and runs bottom to top.
        let rows = a.columns.div_ceil(2);
        a.columns = 1;
        a.rows = rows;
        a.pitch_y_um = um(p.position.y - fp.pads[1].position.y);
        a.x_um = -(um(-p.position.x) as i32);
        let b = PadArray {
            rows: rows - 1,
            pitch_y_um: 1900,
            first: (rows + 1).to_string(),
            x_um: -a.x_um,
            rotation: 180,
            ..a.clone()
        };
        return Ok(vec![a, b]);
    }
    if let Some(q) = fp.pads.get(1) {
        if p.position.x == q.position.x {
            ensure!(fp.pads.len().is_multiple_of(2), "Unequal bank lengths");
            a.rows = a.columns / 2;
            a.columns = 2;
            a.pitch_y_um = um(p.position.y - q.position.y);
            a.pitch_x_um = um(fp.pads.last().unwrap().position.x - p.position.x);
            a.numbering = ArrayOrder::Counterclockwise;
        } else {
            a.pitch_x_um = um(q.position.x - p.position.x);
        }
    }
    Ok(vec![a])
}

fn um(n: i64) -> i64 {
    mm(n as f64 / 1000.)
}
// JEDEC-style row labels omit letters easily confused with digits.
fn row_name(mut n: usize) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";
    let mut name = String::new();
    loop {
        name.insert(0, LETTERS[n % LETTERS.len()] as char);
        if n < LETTERS.len() {
            return name;
        }
        n = n / LETTERS.len() - 1;
    }
}
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|x| !x.is_empty())
}
fn grid(a: &PadArray, index: i64) -> (i64, i64) {
    let (cols, rows) = (i64::from(a.columns), i64::from(a.rows));
    let (x, y) = (index % cols, index / cols);
    let (c, r) = (index / rows, index % rows);
    match a.numbering {
        ArrayOrder::Rows => (x, y),
        ArrayOrder::Columns => (c, r),
        ArrayOrder::SnakeRows => (if y % 2 == 1 { cols - 1 - x } else { x }, y),
        ArrayOrder::SnakeColumns => (c, if c % 2 == 1 { rows - 1 - r } else { r }),
        ArrayOrder::Counterclockwise if cols == 2 => (c, if c == 1 { rows - 1 - r } else { r }),
        ArrayOrder::Counterclockwise => (if y == 0 { x } else { cols - 1 - x }, 1 - y),
    }
}
fn position(a: &PadArray, col: i64, row: i64) -> (Point, bool) {
    let (cols, rows) = (i64::from(a.columns), i64::from(a.rows));
    let (mut x, y, swap) = if a.ring_um > 0 {
        let step = if a.spacing_mdeg == 0 {
            360.0 / cols as f64
        } else {
            a.spacing_mdeg as f64 / 1000.
        };
        let angle = step * col as f64;
        let (sin, cos) = (a.start_mdeg as f64 / 1000. + angle).to_radians().sin_cos();
        let radius = f64::from(a.ring_um);
        (
            radius * cos,
            radius * sin,
            a.rotate_items && (angle / 90.).round() as i32 % 2 != 0,
        )
    } else {
        let x = (2 * col + 1 - cols) * i64::from(a.pitch_x_um)
            + 2 * (row % 2) * i64::from(a.stagger_x_um);
        let y = (rows - 1 - 2 * row) * i64::from(a.pitch_y_um)
            + 2 * (col % 2) * i64::from(a.stagger_y_um);
        (x as f64 / 2., y as f64 / 2., false)
    };
    if a.mirror {
        x = -x;
    }
    let (x, y) = match a.rotation {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    };
    (
        Point::new(
            mm((f64::from(a.x_um) + x) / 1000.),
            mm((f64::from(a.y_um) + y) / 1000.),
        ),
        swap,
    )
}

pub fn array_pattern(arrays: &[PadArray]) -> Result<Footprint> {
    ensure!(
        (1..=MAX_ARRAYS).contains(&arrays.len()),
        "Use 1 to {MAX_ARRAYS} arrays"
    );
    let mut remaining = MAX_PADS;
    for a in arrays {
        let count = usize::from(a.columns) * usize::from(a.rows);
        ensure!(
            count > 0 && count <= remaining,
            "Use 1 to {MAX_PADS} positions in total"
        );
        remaining -= count;
        ensure!(
            a.omit.len() <= 8192 && a.names.len() <= 20480 && a.first.len() <= 18,
            "Pad list too long"
        );
    }
    super::guides::validate(arrays)?;
    let key = format!("array-v1-{:x}", Sha256::digest(serde_json::to_vec(arrays)?));
    let mut fp = pattern("TestPad")?;
    let proto = fp.pads.remove(0);
    fp.id = id("fp", &key, 0);
    fp.details.pad_arrays = arrays.to_vec();
    let mut numbers = HashSet::new();
    let mut bounds: Vec<(Point, i64, i64)> = Vec::new();
    for a in arrays {
        let n = usize::from(a.columns) * usize::from(a.rows);
        ensure!(
            n > 0 && n <= MAX_PADS - bounds.len(),
            "Use 1 to {MAX_PADS} positions in total"
        );
        ensure!(
            a.numbering != ArrayOrder::Counterclockwise || a.columns == 2 || a.rows == 2,
            "Counterclockwise needs two rows or two columns"
        );
        ensure!(
            [0, 90, 180, 270].contains(&a.rotation),
            "Use a quarter-turn rotation"
        );
        ensure!(
            a.x_um.unsigned_abs() <= 500_000
                && a.y_um.unsigned_abs() <= 500_000
                && a.pitch_x_um <= 500_000
                && a.pitch_y_um <= 500_000,
            "Offset or pitch exceeds 500 mm"
        );
        let hole = a.mount == ArrayMount::NonPlated;
        let drill = if a.mount == ArrayMount::Smd {
            0
        } else {
            a.drill_um
        };
        ensure!(
            a.mount == ArrayMount::Smd || (100..=50000).contains(&drill),
            "Drill must be 0.1–50 mm"
        );
        let slot = if drill == 0 || a.slot_um == 0 {
            drill
        } else {
            a.slot_um
        };
        ensure!(
            slot >= drill && (!hole || slot == drill),
            "Use round non-plated holes or a plated slot at least as long as the drill diameter"
        );
        let (mut dw, mut dh) = if a.horizontal_slot {
            (slot, drill)
        } else {
            (drill, slot)
        };
        let (mut w, mut h) = if hole {
            (drill, drill)
        } else {
            (a.width_um, a.height_um)
        };
        ensure!(
            (50..=50000).contains(&w) && (50..=50000).contains(&h),
            "Pad dimensions must be 0.05–50 mm"
        );
        ensure!(
            hole || a.shape != PadShape::Circle || w == h,
            "Round pads require equal dimensions"
        );
        ensure!(
            hole || a.shape != PadShape::RoundedRectangle || a.radius_um <= w.min(h) / 2,
            "Corner radius exceeds half the shorter side"
        );
        if drill > 0 && !hole {
            ensure!(
                dw <= w.saturating_sub(250) && dh <= h.saturating_sub(250),
                "Allow at least 0.125 mm of copper around each drill or slot"
            );
        }
        if matches!(a.rotation, 90 | 270) {
            std::mem::swap(&mut w, &mut h);
            std::mem::swap(&mut dw, &mut dh);
        }
        let (w, h) = (um(w.into()), um(h.into()));
        ensure!(
            a.ring_um <= 500000
                && a.start_mdeg.unsigned_abs() <= 360000
                && a.spacing_mdeg.unsigned_abs() <= 360000
                && a.stagger_x_um.unsigned_abs() <= 500000
                && a.stagger_y_um.unsigned_abs() <= 500000,
            "Check radius, angle or stagger"
        );
        if a.ring_um > 0 {
            ensure!(
                a.rows == 1
                    && a.numbering == ArrayOrder::Rows
                    && !a.bga
                    && a.stagger_x_um == 0
                    && a.stagger_y_um == 0,
                "Circular placement uses one row in sequence"
            );
            let quarter = if a.spacing_mdeg == 0 {
                4 % n == 0
            } else {
                a.spacing_mdeg % 90000 == 0
            };
            ensure!(
                !a.rotate_items
                    || quarter
                    || ((hole || a.shape == PadShape::Circle) && drill == slot),
                "Rotate items requires round pads without slots or 90° steps"
            );
        }
        let mut omitted = HashSet::new();
        for word in words(&a.omit) {
            let site = word
                .parse::<usize>()
                .context("Omit by site number, e.g. 1,6")?;
            ensure!(
                (1..=n).contains(&site) && omitted.insert(site),
                "Invalid or repeated omitted site {site}"
            );
        }
        ensure!(omitted.len() < n, "Keep at least one site per array");
        let names: Vec<_> = words(&a.names).collect();
        ensure!(
            names.is_empty()
                || (!hole
                    && !a.bga
                    && names.len() == n - omitted.len()
                    && names.iter().all(|n| n.len() <= 18
                        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))),
            "Provide one alphanumeric name per populated pad, or clear the list"
        );
        let prefix = a.first.trim_end_matches(|c: char| c.is_ascii_digit());
        let start = a.first[prefix.len()..].parse::<u32>().unwrap_or(0);
        ensure!(
            hole || a.bga
                || !names.is_empty()
                || (prefix.len() <= 8
                    && prefix.bytes().all(|b| b.is_ascii_alphabetic())
                    && start > 0
                    && a.step > 0),
            "Use a positive starting number (1 or A1) and increment"
        );
        let mut populated = 0;
        for i in 0..n {
            let (col, row) = grid(a, i as i64);
            if omitted.contains(&(1 + row as usize * usize::from(a.columns) + col as usize)) {
                continue;
            }
            let (pos, swap) = position(a, col, row);
            let (w, h, dw, dh) = if swap { (h, w, dh, dw) } else { (w, h, dw, dh) };
            ensure!(
                pos.x.abs() + w / 2 <= mm(500.) && pos.y.abs() + h / 2 <= mm(500.),
                "Array extends beyond ±500 mm"
            );
            for &(other, ow, oh) in &bounds {
                ensure!(
                    2 * (other.x - pos.x).abs() > w + ow || 2 * (other.y - pos.y).abs() > h + oh,
                    "Pad or hole envelopes touch or overlap. Check pitch and offsets."
                );
            }
            bounds.push((pos, w, h));
            if hole {
                fp.holes.push(FootprintHole {
                    position: pos,
                    diameter: w,
                    mask_expansion: None,
                });
                continue;
            }
            let number = if a.bga {
                format!("{}{}", row_name(row as usize), col + 1)
            } else if !names.is_empty() {
                names[populated].to_string()
            } else {
                format!(
                    "{prefix}{}",
                    start
                        .checked_add(i as u32 * u32::from(a.step))
                        .context("Pad number overflow")?
                )
            };
            populated += 1;
            ensure!(numbers.insert(number.clone()), "Duplicate pad {number}");
            let mut p = pad(&proto, &number, pos);
            p.id = id("pad", &key, fp.pads.len());
            p.width = w;
            p.height = h;
            p.drill = um(drill.into());
            p.layer_mask = if drill == 0 { 1 } else { 3 };
            p.shape = if a.square_first && populated == 1 {
                PadShape::Rectangle
            } else {
                a.shape
            };
            if p.shape == PadShape::RoundedRectangle && a.radius_um > 0 {
                p.corner_radius = Some(um(a.radius_um.into()).min(w.min(h) / 2));
            }
            if slot > drill {
                fp.details.slots.push(PlatedSlot {
                    pad: p.id,
                    width: um(dw.into()),
                    height: um(dh.into()),
                });
            }
            fp.pads.push(p);
        }
    }
    let first = fp
        .pads
        .first()
        .context("A component needs at least one electrical pad")?;
    let x = first.position.x;
    let y = bounds.iter().map(|(p, _, h)| p.y + h / 2).max().unwrap() + mm(0.42);
    fp.legend = vec![LegendLine {
        id: id("mark", &key, 0),
        bottom: false,
        width: mm(0.15),
        vertices: vec![Point::new(x - mm(0.28), y), Point::new(x + mm(0.28), y)],
    }];
    ensure!(
        arrays[1..].iter().all(|a| a.body.is_none()),
        "Set the common package body on the first array only"
    );
    if let Some(body) = &arrays[0].body {
        super::artwork::generate(&mut fp, body, &bounds, &key)?;
    }
    fp.name = format!("CF_Array_{}P_{}", fp.pads.len(), &key[9..21]);
    Ok(fp)
}
