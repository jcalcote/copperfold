//! Dimension-driven patterns. Examples are starting values, never vendor recommendations.
use super::{
    LibraryPart,
    authoring::{self as lib, mm},
};
use anyhow::{Result, ensure};
use eda_model::{
    Id, PadShape, Point,
    schematic::{Aperture, LegendLine, PadProcess, PlatedSlot, ProcessWindow},
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Sot,
    Dpak,
    Qfp,
    Qfn,
    Dfn,
    Bga,
    Pga,
    Lga,
}
use Family::*;
pub const FAMILIES: [Family; 8] = [Sot, Dpak, Qfp, Qfn, Dfn, Bga, Pga, Lga];
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub family: Family,
    pub name: String,
    pub rows: u8,
    pub columns: u8,
    pub pitch_um: u32,
    pub width_um: u32,
    pub length_um: u32,
    pub span_um: u32,
    pub drill_um: u32,
    pub slot_um: u32,
    pub exposed_um: u32,
    pub windows: u8,
    pub web_um: u32,
    #[serde(default)]
    pub omit: Vec<String>,
}
impl Family {
    pub fn grid(self) -> bool {
        matches!(self, Bga | Pga | Lga)
    }
    pub fn preset(self) -> Package {
        let (rows, pitch_um, width_um, length_um, span_um, exposed_um) = match self {
            Sot => (2, 1900, 600, 1000, 2300, 0),
            Dpak => (2, 4600, 1100, 1800, 6000, 0),
            Qfp => (8, 800, 400, 1500, 9000, 0),
            Qfn => (8, 500, 250, 800, 5000, 3000),
            Dfn => (4, 500, 250, 650, 2500, 1200),
            Bga => (6, 1270, 550, 550, 0, 0),
            Pga => (6, 2540, 1600, 1600, 0, 0),
            Lga => (6, 1000, 500, 600, 0, 0),
        };
        Package {
            family: self,
            name: format!("{self:?}").to_uppercase(),
            rows,
            columns: rows,
            pitch_um,
            width_um,
            length_um,
            span_um,
            drill_um: if self == Pga { 800 } else { 0 },
            slot_um: 0,
            exposed_um,
            windows: 2,
            web_um: 200,
            omit: vec![],
        }
    }
}
const ROWS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";
fn row(i: usize) -> String {
    let last = ROWS[i % ROWS.len()] as char;
    if i < ROWS.len() {
        last.to_string()
    } else {
        format!("{}{last}", ROWS[i / ROWS.len() - 1] as char)
    }
}
/// Rebuild the leads of a generated rectangular symbol after laying out its pins.
/// The desktop reads the first point as the electrical end for pin numbering.
fn draw_pin_leads(sym: &mut eda_model::Symbol) {
    for pin in &sym.pins {
        let at = pin.position;
        sym.artwork.push(eda_model::schematic::SymbolStroke {
            id: Id::new_v4(),
            ink: Default::default(),
            width: mm(0.15),
            vertices: vec![at, Point::new(at.x.signum() * 2_000_000, at.y)],
            filled: false,
        });
    }
}

pub fn generate(p: &Package) -> Result<LibraryPart> {
    let family = p.family;
    ensure!(
        !p.name.trim().is_empty() && (1..=32).contains(&p.rows) && (1..=32).contains(&p.columns),
        "Name the pattern and use 1–32 rows and columns"
    );
    ensure!(
        [p.pitch_um, p.width_um, p.length_um]
            .iter()
            .all(|v| (1..=100000).contains(v))
            && p.span_um <= 100000
            && p.exposed_um <= 100000,
        "Check pitch, span and pad sizes"
    );
    ensure!(
        family.grid() || p.span_um > 0,
        "Enter the opposing pad center span"
    );
    ensure!(
        family == Pga || (p.drill_um == 0 && p.slot_um == 0),
        "Drilling requires PGA"
    );
    ensure!(
        family != Pga
            || (p.drill_um > 0
                && (p.slot_um == 0 || (p.slot_um > p.drill_um && p.slot_um < p.length_um))),
        "Check drill and slot length"
    );
    ensure!(
        matches!(family, Qfn | Dfn | Qfp) || p.exposed_um == 0,
        "Center pad requires a perimeter package"
    );
    ensure!(
        family.grid() || p.omit.is_empty(),
        "Only grid patterns allow omitted balls"
    );
    let u = eda_model::stack::native_um;
    let mut part = lib::blank();
    let f = &mut part.footprint;
    let sym = &mut part.symbol;
    f.name = p.name.clone();
    sym.name = p.name.clone();
    sym.pins.clear();
    let template = f.pads[0].clone();
    f.pads.clear();
    f.legend.clear();
    let (w, h, span, pitch) = (u(p.width_um), u(p.length_um), u(p.span_um), u(p.pitch_um));
    let offset = |i: u8, n: u8| (2 * i64::from(i) + 1 - i64::from(n)) * pitch / 2;
    let mut index = 0;
    let mut insert = |number: Option<String>, x, y: i64, width, height| {
        index += 1;
        let label = number.unwrap_or_else(|| index.to_string());
        if p.omit.contains(&label) {
            return;
        }
        let mut pad = lib::pad(&template, &label, Point::new(x, -y));
        pad.shape = match family {
            Bga | Pga if width == height => PadShape::Circle,
            Pga => PadShape::Obround,
            _ => PadShape::Rectangle,
        };
        pad.width = width;
        pad.height = height;
        pad.drill = u(p.drill_um);
        pad.layer_mask = if pad.drill > 0 { 3 } else { 1 };
        if p.slot_um > 0 {
            f.details.slots.push(PlatedSlot {
                pad: pad.id,
                width: pad.drill,
                height: u(p.slot_um),
            })
        }
        f.pads.push(pad)
    };
    match family {
        Bga | Lga | Pga => {
            ensure!(
                family != Bga || w == h,
                "BGA lands require equal width and length"
            );
            for i in 0..p.rows {
                for j in 0..p.columns {
                    insert(
                        Some(format!("{}{}", row(i as usize), j + 1)),
                        offset(j, p.columns),
                        offset(i, p.rows),
                        w,
                        h,
                    )
                }
            }
        }
        Sot | Dpak => {
            insert(Some("1".into()), -span / 2, -pitch / 2, h, w);
            insert(
                Some(if family == Dpak { "3" } else { "2" }.into()),
                -span / 2,
                pitch / 2,
                h,
                w,
            );
            let scale = if family == Dpak { 3 } else { 1 };
            insert(
                Some(if family == Dpak { "2" } else { "3" }.into()),
                span / 2,
                0,
                h * scale,
                w * scale,
            );
        }
        _ => {
            for i in 0..p.rows {
                insert(None, -span / 2, offset(i, p.rows), h, w)
            }
            if family != Dfn {
                for j in 0..p.columns {
                    insert(None, offset(j, p.columns), span / 2, w, h)
                }
            }
            for i in 0..p.rows {
                insert(None, span / 2, -offset(i, p.rows), h, w)
            }
            if family != Dfn {
                for j in 0..p.columns {
                    insert(None, -offset(j, p.columns), -span / 2, w, h)
                }
            }
            if p.exposed_um > 0 {
                let size = u(p.exposed_um);
                insert(None, 0, 0, size, size);
                ensure!(
                    (1..=12).contains(&p.windows) && p.web_um > 0,
                    "Use 1–12 windows per axis and a positive web"
                );
                let ep = f.pads.last_mut().unwrap();
                ep.process = Some(PadProcess {
                    mask: Aperture::Land,
                    paste: Aperture::Closed,
                });
                let web = u(p.web_um);
                let cell = (size - web) / i64::from(p.windows);
                let opening = cell - web;
                ensure!(opening > 0, "Reduce paste web or window count");
                let center = |i: u8| (2 * i64::from(i) + 1 - i64::from(p.windows)) * cell / 2;
                for i in 0..p.windows {
                    for j in 0..p.windows {
                        f.process_windows.push(ProcessWindow {
                            mask: false,
                            paste: true,
                            position: Point::new(center(i), center(j)),
                            width: opening,
                            height: opening,
                            radius: 0,
                        });
                    }
                }
            }
        }
    }
    ensure!(
        f.pads.len() >= 2 && f.pads.len() + p.omit.len() == index,
        "Check missing or duplicate ball designations"
    );
    let half = f.pads.len().div_ceil(2);
    let step = if half > 390 { 500000 } else { 1000000 };
    let sy = (half as i64 + 1) * step / 2;
    for (i, pad) in f.pads.iter().enumerate() {
        sym.pins.push(lib::pin(
            &pad.number,
            Point::new(
                if i < half { -3000000 } else { 3000000 },
                (i % half + 1) as i64 * step - sy,
            ),
        ));
    }
    sym.artwork[0].vertices = vec![(-1, -1), (1, -1), (1, 1), (-1, 1), (-1, -1)]
        .into_iter()
        .map(|(x, y)| Point::new(x * 2000000, y * sy))
        .collect();
    draw_pin_leads(sym);
    let (lo, hi) = crate::geometry::footprint_bounds(f);
    let m = mm(0.4);
    let (l, t, r, b) = (lo.x - m, hi.y + m, hi.x + m, lo.y - m);
    f.legend.push(LegendLine {
        bottom: false,
        id: Id::new_v4(),
        width: mm(0.15),
        vertices: vec![
            Point::new(l, t - m),
            Point::new(l + m, t),
            Point::new(r, t),
            Point::new(r, b),
            Point::new(l, b),
            Point::new(l, t - m),
        ],
    });
    lib::validate(&part)?;
    Ok(part)
}
