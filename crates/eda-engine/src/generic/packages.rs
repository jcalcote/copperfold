//! Named catalog presets are input recipes for the same generator as the wizard.
use super::*;
use eda_model::{Footprint, PadShape};

// Earlier development builds stored screen Y instead of board Y for multi-row packages.
// A new identity ensures a corrected pattern only reaches old boards through an ECO.
pub(super) fn dual_row(name: &str) -> bool {
    ["DIP", "SOIC", "Grid", "SOT"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}
pub(super) fn pattern_id(name: &str) -> Id {
    id("fp", name, usize::from(dual_row(name)))
}

pub fn pattern(name: &str) -> Result<Footprint> {
    arrays::materialize(&array_preset(name)?, Some(name))
}

// Preserve the catalog's original pad styles and bare first-pin marks.
// A guided body is added only when the designer explicitly requests one.
fn contacts(guide: PackageGuide, n: u16) -> PadArray {
    let mut a = guides::guide_template(guide, n);
    a.guide = None;
    a.body = None;
    if guide == PackageGuide::Header {
        a.numbering = ArrayOrder::Rows;
    }
    if guide == PackageGuide::Soic {
        a.shape = PadShape::RoundedRectangle;
    }
    a
}

fn count(s: &str) -> Result<u16> {
    let n = s.parse::<u16>()?;
    ensure!((1..=20).contains(&n), "Invalid preset contact count");
    Ok(n)
}

fn strip(columns: u16, pitch: u32, w: u32, h: u32, drill: u32) -> PadArray {
    PadArray {
        columns,
        pitch_x_um: pitch,
        width_um: w,
        height_um: h,
        drill_um: drill,
        square_first: drill != 0,
        shape: if drill == 0 {
            PadShape::RoundedRectangle
        } else if w == h {
            PadShape::Circle
        } else {
            PadShape::Obround
        },
        mount: if drill == 0 {
            ArrayMount::Smd
        } else {
            ArrayMount::ThroughHole
        },
        ..Default::default()
    }
}

pub fn array_preset(name: &str) -> Result<Vec<PadArray>> {
    use PackageGuide::*;
    if name == "QFN16" {
        return physical::perimeter(16, 4000, 650, strip(1, 2540, 900, 350, 0), 0);
    }
    let bank = if let Some(n) = name.strip_prefix("Row5x") {
        strip(count(n)?, 5080, 2200, 2200, 1100)
    } else if let Some(n) = name.strip_prefix("Row") {
        contacts(Header, count(n)?)
    } else if let Some(n) = name.strip_prefix("Terminal") {
        contacts(Terminal, count(n)?)
    } else if let Some(pitch) = name
        .strip_prefix("Axial")
        .or_else(|| name.strip_prefix("Radial"))
    {
        let pitch = pitch.parse::<f64>()?;
        ensure!((2.5..=25.).contains(&pitch), "Invalid pitch");
        let mut a = contacts(
            if name.starts_with("Axial") {
                Axial
            } else {
                Radial
            },
            2,
        );
        a.pitch_x_um = (pitch * 1000.).round() as u32;
        a.square_first = true;
        if a.pitch_x_um >= 15000 {
            a.width_um = 2200;
            a.height_um = 2200;
            a.drill_um = 1100;
        }
        a
    } else if name == "DIP14Osc" {
        PadArray {
            pitch_y_um: 15240,
            width_um: 1800,
            height_um: 1800,
            drill_um: 900,
            ..contacts(Dip, 4)
        }
    } else if let Some(n) = name
        .strip_prefix("DIP")
        .or_else(|| name.strip_prefix("SOIC"))
        .or_else(|| name.strip_prefix("Grid"))
    {
        let n = count(n)?;
        ensure!(n.is_multiple_of(2), "Dual rows need even count");
        if name.starts_with("Grid") {
            PadArray {
                pitch_x_um: 5080,
                width_um: 1800,
                height_um: 1800,
                drill_um: 1000,
                ..contacts(Dip, n)
            }
        } else {
            contacts(if name.starts_with("DIP") { Dip } else { Soic }, n)
        }
    } else {
        match name {
            "TestPad" => PadArray {
                shape: PadShape::Circle,
                ..strip(1, 2540, 1800, 1800, 0)
            },
            "TestHole" => PadArray {
                shape: PadShape::Rectangle,
                ..strip(1, 2540, 1800, 1800, 1000)
            },
            "Inline3" => strip(3, 1270, 1020, 1650, 700),
            "TO220" => strip(3, 2540, 1900, 2500, 1200),
            "SOT23" | "SOT23-5" => {
                let rows = if name == "SOT23" { 2 } else { 3 };
                let left = PadArray {
                    rows,
                    x_um: -1100,
                    pitch_y_um: if rows == 2 { 1900 } else { 950 },
                    ..strip(1, 2540, 1200, 600, 0)
                };
                let right = PadArray {
                    rows: rows - 1,
                    pitch_y_um: 1900,
                    first: (rows + 1).to_string(),
                    x_um: 1100,
                    rotation: 180,
                    ..left.clone()
                };
                return Ok(vec![left, right]);
            }
            _ => {
                // Center pitch, width, height and drill in micrometers.
                let (pitch, w, h, d) = match name {
                    "0402" => (1000, 550, 600, 0),
                    "0603" => (1700, 900, 800, 0),
                    "0805" => (2000, 1150, 1400, 0),
                    "1206" => (3100, 1400, 1800, 0),
                    "1210" => (3100, 1400, 2700, 0),
                    "1812" => (4500, 1600, 3400, 0),
                    "2010" => (4900, 1700, 2800, 0),
                    "2512" => (6100, 1900, 3400, 0),
                    "SOD323" => (2100, 900, 800, 0),
                    "SOD123" => (3300, 1200, 1200, 0),
                    "SMA" => (4200, 2200, 2000, 0),
                    "SMB" => (4300, 2300, 2500, 0),
                    "HC49" => (4880, 1700, 1700, 900),
                    "DO35" => (7620, 1600, 1600, 800),
                    "DO41" => (10160, 2000, 2000, 1100),
                    _ => anyhow::bail!("Unknown land pattern"),
                };
                strip(2, pitch, w, h, d)
            }
        }
    };
    Ok(vec![bank])
}
