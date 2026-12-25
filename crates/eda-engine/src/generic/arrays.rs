//! Materialize generic footprints. Array transforms never move a schematic pin.
use super::*;
use crate::library::authoring::{length, mm};
use eda_model::{
    Footprint, PadShape,
    schematic::{FootprintHole, LegendLine, PlatedSlot},
};
use std::collections::HashSet;

pub const MAX_ARRAYS: usize = 16;
pub const MAX_PADS: usize = 1024;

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
fn position(a: &PadArray, col: i64, row: i64) -> (Point, Option<bool>) {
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
            if !a.rotate_items {
                Some(false)
            } else {
                // Use exact fractions of a turn, including automatic spacing.
                let (num, den) = if a.spacing_mdeg == 0 {
                    (4 * col, cols)
                } else {
                    (i64::from(a.spacing_mdeg) * col, 90000)
                };
                (num % den == 0).then_some(num / den % 2 != 0)
            },
        )
    } else {
        let x = (2 * col + 1 - cols) * i64::from(a.pitch_x_um)
            + 2 * (row % 2) * i64::from(a.stagger_x_um);
        let y = (rows - 1 - 2 * row) * i64::from(a.pitch_y_um)
            + 2 * (col % 2) * i64::from(a.stagger_y_um);
        (x as f64 / 2., y as f64 / 2., Some(false))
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
    materialize(arrays, None)
}

pub(super) fn materialize(arrays: &[PadArray], stock: Option<&str>) -> Result<Footprint> {
    materialize_keyed(arrays, stock, None)
}
pub(super) fn materialize_keyed(
    arrays: &[PadArray],
    stock: Option<&str>,
    physical_key: Option<String>,
) -> Result<Footprint> {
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
    let mut fp = crate::fixture::two_pad("", "1", ("1", "1"), "0", PadShape::Rectangle);
    let proto = fp.pads.pop().unwrap();
    fp.pads.clear();
    let physical = physical_key.is_some();
    let mut key = if let Some(name) = stock {
        fp.name = format!("CF_{name}");
        fp.id = packages::pattern_id(name);
        if packages::dual_row(name) {
            format!("{name}:top")
        } else {
            name.to_owned()
        }
    } else {
        let key = if let Some(key) = physical_key {
            key
        } else {
            format!("array-v1-{:x}", Sha256::digest(serde_json::to_vec(arrays)?))
        };

        fp.id = id("fp", &key, 0);
        fp.details.pad_arrays = arrays.to_vec();
        key
    };
    let mut numbers = HashSet::new();
    let mut bounds: Vec<(Point, i64, i64)> = Vec::new();
    for a in arrays {
        let n = usize::from(a.columns) * usize::from(a.rows);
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
        }
        let mut omitted = HashSet::new();
        for word in words(&a.omit) {
            ensure!(
                word.bytes().all(|b| b.is_ascii_digit()),
                "Omit by site number, e.g. 1,6"
            );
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
            let shape = if a.square_first && populated == 0 {
                PadShape::Rectangle
            } else {
                a.shape
            };
            ensure!(
                swap.is_some() || hole || (shape == PadShape::Circle && drill == slot),
                "Site {} needs a round unslotted pad. Disable Rotate items or use quarter turns.",
                i + 1
            );
            let (w, h, dw, dh) = if swap.unwrap_or(false) {
                (h, w, dh, dw)
            } else {
                (w, h, dw, dh)
            };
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
                    films: Default::default(),
                    clearance: None,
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
            let mut p = proto.clone();
            p.position = pos;
            p.number = number;
            p.id = id("pad", &key, fp.pads.len());
            p.width = w;
            p.height = h;
            p.drill = um(drill.into());
            p.layer_mask = if drill == 0 { 1 } else { 3 };
            p.shape = shape;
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
    // Stock marks were rounded once, after adding offsets in millimeters.
    // Retain that convention, including the mark below single-row presets.
    let vertices = if let Some(name) = stock {
        let exact = |v| (length(v) * 2000.).round() / 2000.;
        let cx = exact(x);
        let edge = exact(first.position.y).abs() + exact(first.height) / 2. + 0.42;
        let y = mm(if packages::dual_row(name) {
            edge
        } else {
            -edge
        });
        vec![Point::new(mm(cx - 0.28), y), Point::new(mm(cx + 0.28), y)]
    } else {
        let legacy = vec![Point::new(x - mm(0.28), y), Point::new(x + mm(0.28), y)];
        if arrays[0].body.is_some() {
            legacy // Replaced by package artwork below.
        } else {
            let mark = terminal_mark(&fp, &bounds);
            if mark != legacy {
                // Never overwrite an older project's materialized definition.
                rekey(&mut fp, &mut key);
            }
            mark
        }
    };
    fp.legend.clear();
    if !vertices.is_empty() {
        fp.legend.push(LegendLine {
            id: id("mark", &key, 0),
            bottom: false,
            width: mm(0.15),
            vertices,
        });
    }
    ensure!(
        arrays[1..].iter().all(|a| a.body.is_none()),
        "Set the common package body on the first array only"
    );
    if let Some(body) = &arrays[0].body {
        super::artwork::generate(&mut fp, body, &bounds, &mut key, physical)?;
    }
    if stock.is_none() {
        fp.name = format!("CF_Array_{}P_{}", fp.pads.len(), &key[9..21]);
    }
    Ok(fp)
}

pub(super) fn rekey(fp: &mut Footprint, key: &mut String) {
    *key = format!("array-v2-{:x}", Sha256::digest(key.as_bytes()));
    fp.id = id("fp", key, 0);
    let mut slots = fp.details.slots.iter_mut().peekable();
    for (i, pad) in fp.pads.iter_mut().enumerate() {
        let new_id = id("pad", key, i);
        if let Some(slot) = slots.next_if(|s| s.pad == pad.id) {
            slot.pad = new_id;
        }
        pad.id = new_id;
    }
}

/// Look outward from the intended pad. Require a clear corridor to the
/// exterior and keep even the stroke caps inside the coordinate limit.
fn terminal_mark(fp: &Footprint, bounds: &[(Point, i64, i64)]) -> Vec<Point> {
    let target = ["1", "A1"]
        .into_iter()
        .find_map(|n| fp.pads.iter().find(|p| p.number == n))
        .unwrap_or(&fp.pads[0]);
    let center = target.position;
    let half = mm(0.28);
    for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
        if blocked(target, bounds, dx, dy, half + mm(0.30)) {
            continue;
        }
        let edge = if dx == 0 { target.height } else { target.width } / 2;
        let d = edge + mm(0.42);
        let endpoints = [-half, half]
            .map(|t| Point::new(center.x + d * dx + t * dy, center.y + d * dy + t * dx));
        if endpoints
            .iter()
            .all(|p| p.x.abs().max(p.y.abs()) + mm(0.075) <= mm(500.))
        {
            return endpoints.to_vec();
        }
    }
    vec![]
}

pub fn array_mark_warning(fp: &Footprint) -> Option<&'static str> {
    (fp.details
        .pad_arrays
        .first()
        .is_some_and(|a| a.body.is_none())
        && fp.legend.is_empty())
    .then_some(
        "Terminal mark omitted. No clear path to the edge. Verify orientation by pad number.",
    )
}

pub(super) fn blocked(
    target: &eda_model::schematic::FootprintPad,
    bounds: &[(Point, i64, i64)],
    dx: i64,
    dy: i64,
    half: i64,
) -> bool {
    let center = target.position;
    let along = |w: i64, h: i64| if dx == 0 { (h, w) } else { (w, h) };
    let edge = along(target.width, target.height).0 / 2;
    bounds.iter().any(|&(pos, w, h)| {
        let x = pos.x - center.x;
        let y = pos.y - center.y;
        let (depth, width) = along(w, h);
        pos != center
            && depth / 2 + x * dx + y * dy >= edge
            && (x * dy - y * dx).abs() <= width / 2 + half
    })
}
