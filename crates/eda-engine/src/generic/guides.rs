//! Nominal, direct-dimension starting points. No IPC land calculations.
use super::*;
use PackageGuide::*;
use eda_model::PadShape;

pub const GUIDES: [PackageGuide; 10] = [
    Header, Socket, Terminal, Axial, Radial, Dip, Sip, Soic, Sop, Tssop,
];

pub fn guide_name(g: PackageGuide) -> &'static str {
    match g {
        Header => "Pin header",
        Socket => "Socket strip",
        Terminal => "Terminal block",
        Axial => "Axial",
        Radial => "Radial",
        Dip => "DIP",
        Sip => "SIP",
        Soic => "SOIC",
        Sop => "SOP",
        Tssop => "TSSOP",
    }
}

pub(super) fn eligible(f: &Family, g: PackageGuide) -> bool {
    let dynamic = f.pins == "*";
    let count = f.pins.split_whitespace().count();
    match g {
        Header | Socket | Terminal => dynamic,
        Axial | Radial => !dynamic && count == 2,
        Sip => dynamic || count >= 3,
        _ => !dynamic && count >= 4 && count.is_multiple_of(2),
    }
}

/// Fixed symbols keep their electrical pin inventory. Dynamic strips use the
/// selected package count where possible, including for the SIP guide.
pub fn guides(f: &Family, package: &str) -> Vec<PadArray> {
    let dynamic = f.pins == "*";
    let preset = array_preset(package).ok();
    let count = if dynamic {
        preset.as_ref().map_or(2, |banks| {
            banks
                .iter()
                .map(|a| usize::from(a.columns) * usize::from(a.rows))
                .sum()
        })
    } else {
        f.pins.split_whitespace().count()
    };
    GUIDES
        .into_iter()
        .filter(|g| eligible(f, *g))
        .map(|g| {
            let mut a = guide_template(g, count as u16);
            // Retain the selected lead spacing and drill when adding a body
            // to one of the named passive presets.
            if ((g == Axial && package.starts_with("Axial"))
                || (g == Radial && package.starts_with("Radial")))
                && let Some([stock]) = preset.as_deref()
            {
                a.pitch_x_um = stock.pitch_x_um;
                a.width_um = stock.width_um;
                a.height_um = stock.height_um;
                a.drill_um = stock.drill_um;
            }
            if g == Radial
                && matches!(
                    f.key,
                    "electro" | "tantalum" | "supercap" | "battery" | "cell"
                )
            {
                a.body.as_mut().unwrap().mark = PackageMark::Positive;
            }
            a
        })
        .collect()
}
pub(super) fn guide_template(g: PackageGuide, n: u16) -> PadArray {
    let mut a = PadArray {
        columns: n,
        guide: Some(g),
        ..Default::default()
    };
    let mut b = PackageBody::default();
    let n = u32::from(n);
    (b.width_um, b.height_um) = match g {
        Header | Socket => {
            a.numbering = ArrayOrder::Columns;
            (2540 * n, if g == Header { 2540 } else { 3000 })
        }
        Terminal => {
            a.pitch_x_um = 5080;
            a.width_um = 2800;
            a.drill_um = 1350;
            (5080 * n, 7600)
        }
        Axial | Radial => {
            a.square_first = false;
            a.width_um = 1700;
            a.drill_um = 900;
            b.mark = PackageMark::None;
            b.round = g == Radial;
            if b.round {
                a.pitch_x_um = 5000;
                (8000, 8000)
            } else {
                a.pitch_x_um = 10160;
                (6300, 2500)
            }
        }
        Sip => {
            a.width_um = 1650;
            a.drill_um = 850;
            (2540 * n, 3500)
        }
        Dip | Soic | Sop | Tssop => {
            a.numbering = ArrayOrder::Counterclockwise;
            a.rows = a.columns / 2;
            a.columns = 2;
            let (span, pitch, length, width, body, end) = match g {
                Dip => (7620, 2540, 1650, 1650, 6400, 2540),
                Soic => (5400, 1270, 1600, 650, 3900, 1200),
                Sop => (6000, 1270, 1800, 650, 4400, 1400),
                _ => (5800, 650, 1500, 350, 4400, 1100),
            };
            a.pitch_x_um = span;
            a.pitch_y_um = pitch;
            a.width_um = length;
            a.height_um = width;
            if g == Dip {
                a.drill_um = 850;
            } else {
                a.mount = ArrayMount::Smd;
                a.shape = PadShape::Rectangle;
                a.square_first = false;
                a.drill_um = 0;
            }
            (body, (n / 2 - 1) * pitch + end)
        }
    };
    if a.shape == PadShape::Circle {
        a.height_um = a.width_um;
    }
    a.body = Some(b);
    a
}

pub(super) fn validate(arrays: &[PadArray]) -> Result<()> {
    if arrays.iter().all(|a| a.guide.is_none()) {
        return Ok(());
    }
    ensure!(
        arrays.len() == 1,
        "Switch to manual arrays before adding a bank"
    );
    let a = &arrays[0];
    let g = a.guide.unwrap();
    let count = usize::from(a.columns) * usize::from(a.rows);
    let dual = matches!(g, Dip | Soic | Sop | Tssop);
    ensure!(
        if dual {
            a.columns == 2 && a.rows >= 2
        } else if matches!(g, Header | Socket) {
            true
        } else if matches!(g, Axial | Radial) {
            a.columns == 2 && a.rows == 1
        } else {
            a.rows == 1
        },
        "Check guided row and column counts"
    );
    ensure!(a.body.is_some(), "Guided packages require body dimensions");
    let mut expected = guide_template(g, count as u16);
    expected.columns = a.columns;
    expected.rows = a.rows;
    expected.body.clone_from(&a.body);
    expected.pitch_x_um = a.pitch_x_um;
    expected.pitch_y_um = a.pitch_y_um;
    expected.width_um = a.width_um;
    expected.height_um = a.height_um;
    if expected.mount == ArrayMount::ThroughHole {
        expected.drill_um = a.drill_um;
    }
    ensure!(
        a == &expected,
        "Switch to manual arrays to customize this pattern"
    );
    Ok(())
}

pub fn guide_examples() -> Vec<PadArray> {
    GUIDES
        .into_iter()
        .zip([10, 6, 4, 2, 2, 14, 8, 8, 8, 14])
        .map(|(g, n)| {
            let mut a = guide_template(g, n);
            if g == Header {
                a.columns = 5;
                a.rows = 2;
                a.body.as_mut().unwrap().width_um = 12700;
                a.body.as_mut().unwrap().height_um = 5080;
            }
            if g == Radial {
                a.body.as_mut().unwrap().mark = PackageMark::Positive;
            }
            a
        })
        .collect()
}

// Resize only axes that still have the suggested value. Catalog pad settings
// are independent of the drawn body, so a measured override must survive.
pub fn follow_pitch(before: &PadArray, after: &mut PadArray) {
    fn nominal(a: &PadArray) -> (u32, u32) {
        let w = a.pitch_x_um.saturating_mul(a.columns.into());
        let span = a.pitch_y_um.saturating_mul(a.rows.saturating_sub(1).into());
        let size = match a.guide {
            Some(Header) => (w, span.saturating_add(a.pitch_y_um)),
            Some(Socket) => (w, span.saturating_add(3000)),
            Some(Terminal | Sip) => (w, 0),
            Some(Dip) => (0, span.saturating_add(2540)),
            Some(Soic) => (0, span.saturating_add(1200)),
            Some(Sop) => (0, span.saturating_add(1400)),
            Some(Tssop) => (0, span.saturating_add(1100)),
            _ => (0, 0),
        };
        (size.0.min(500000), size.1.min(500000))
    }
    let (old_w, old_h) = nominal(before);
    let (w, h) = nominal(after);
    if let Some(body) = after.body.as_mut().filter(|b| !b.round) {
        if body.width_um == old_w {
            body.width_um = w;
        }
        if body.height_um == old_h {
            body.height_um = h;
        }
    }
}
