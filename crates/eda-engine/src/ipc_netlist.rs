//! IPC-D-356A electrical test records for the two-layer board model.
use crate::{checks, export::ExportError, geometry::lands, solder_mask};
use eda_model::{Id, PadShape, ProjectState, project::FabricationOutput as F};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt::Write,
};

fn field(value: &str, width: usize, name: &str) -> Result<(), ExportError> {
    if value.is_empty()
        || value.len() > width
        || !value.is_ascii()
        || value.trim() != value
        || value.bytes().any(|b| b.is_ascii_control())
    {
        return Err(ExportError::Netlist(format!(
            "{name} '{value}' cannot be represented in {width} ASCII columns"
        )));
    }
    Ok(())
}
fn quantize(v: i64, limit: i64) -> Result<i64, ExportError> {
    // 1 IPC inch-mode increment = 0.0001 inch = 1,000 native units.
    let n = (i128::from(v) + i128::from(v.signum()) * 500) / 1000;
    if n.abs() > i128::from(limit) {
        return Err(ExportError::Netlist(
            "Coordinate or dimension exceeds its IPC field".into(),
        ));
    }
    Ok(n as i64)
}
fn dimension(v: i64) -> Result<i64, ExportError> {
    let n = quantize(v, 9999)?;
    if v < 0 || v > 0 && n == 0 {
        return Err(ExportError::Netlist(
            "Feature is below IPC output resolution".into(),
        ));
    }
    Ok(n)
}
pub fn generate(s: &ProjectState) -> Result<String, ExportError> {
    let board = &s.pcb.board;
    if board.layers().len() != 2
        || (!board.land_policies.is_empty()
            && crate::geometry::copper(s)
                .iter()
                .any(|c| c.drill.is_some() && c.layers != 3))
        || !crate::artwork::placed(s).slots.is_empty()
        || s.pcb.vias.iter().any(|v| {
            v.layer_mask != 3
                || board
                    .via_type(v.layer_mask)
                    .is_some_and(|t| !t.lands_um.is_empty())
        })
        || board.primitives.iter().any(|p| p.land())
    {
        return Err(ExportError::Netlist(
            "IPC requires two foils, uniform through vias, round bores and component pads".into(),
        ));
    }
    let geom = lands(s);
    let rules = checks::constraints(s);
    let masks: Vec<HashSet<Id>> = [rules.top_mask_expansion, rules.bottom_mask_expansion]
        .iter()
        .enumerate()
        .map(|(i, e)| {
            solder_mask::openings(s, &geom, 1 << i, e.unwrap_or_default())
                .into_iter()
                .map(|c| c.object_id)
                .collect()
        })
        .collect();
    let lands: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .map(|p| (p.id, p))
        .collect();
    let comps: HashMap<_, _> = s.pcb.components.iter().map(|c| (c.id, c)).collect();
    let pads: HashMap<_, _> = s.pcb.pads.iter().map(|p| (p.id, p)).collect();
    let vias: HashMap<_, _> = s.pcb.vias.iter().map(|v| (v.id, v)).collect();
    let names: HashMap<_, _> = s.pcb.nets.iter().map(|n| (n.id, n.name.as_str())).collect();
    let mut used: BTreeSet<String> = names.values().map(|s| s.to_string()).collect();
    if used.len() != s.pcb.nets.len() {
        return Err(ExportError::Netlist("Ambiguous net names".into()));
    }
    let mut alias = BTreeMap::new();
    let mut out = String::from(
        "C  Copperfold bare board electrical test\r\nP  JOB Copperfold\r\nP  UNITS CUST 0\r\n",
    );
    let mut counter = 0;
    for name in names.values().copied().collect::<BTreeSet<_>>() {
        field(name, 65, "Net name")?;
        // Parameter readers split an alias value into whitespace-delimited words.
        if name.contains("  ") {
            return Err(ExportError::Netlist(format!(
                "Repeated spaces in net name '{name}' would be lost in an IPC alias"
            )));
        }
        if name.len() > 14 || name == "N/C" || name.starts_with("NNAME") || name.contains(' ') {
            let short = loop {
                counter += 1;
                let a = format!("NNAME{counter}");
                if used.insert(a.clone()) {
                    break a;
                }
            };
            writeln!(out, "P  {short} {name}\r").unwrap();
            alias.insert(name, short);
        }
    }
    let mut count = 0;
    let mut pins = BTreeMap::new();
    for g in geom.iter().filter(|c| {
        pads.contains_key(&c.object_id) || (vias.contains_key(&c.object_id) && c.drill.is_some())
    }) {
        count += 1;

        let net = match g.net_id {
            None => "N/C",
            Some(id) => {
                let name = names
                    .get(&id)
                    .ok_or_else(|| ExportError::Netlist("Missing pad or via net".into()))?;
                alias.get(name).map_or(*name, String::as_str)
            }
        };
        let (reference, pin, w, h, rotation) = if let Some(p) = pads.get(&g.object_id) {
            let land = lands[&p.footprint_pad_id];
            let part = comps[&p.component_id];
            if land.layer_mask & !3 != 0 || board.placement.inner.contains_key(&p.id) {
                return Err(ExportError::Netlist(
                    "Unsupported pad stack or rotation".into(),
                ));
            }
            let angle = land.frame.angle(part.rotation, part.bottom);
            if land.frame.offset != Default::default()
                || (angle.fract() != 0. && land.shape != PadShape::Circle)
            {
                return Err(ExportError::Netlist(
                    "IPC cannot encode eccentric pads or fractional land rotations".into(),
                ));
            }
            field(&part.designator, 6, "Reference")?;
            field(&p.number, 4, "Pin")?;
            if part.designator == "VIA" {
                return Err(ExportError::Netlist(
                    "VIA is reserved as a reference".into(),
                ));
            }
            (
                part.designator.as_str(),
                p.number.as_str(),
                land.width,
                if land.shape == PadShape::Circle {
                    0
                } else {
                    land.height
                },
                (360 - angle as u16 % 360) % 360,
            )
        } else {
            ("VIA", "", vias[&g.object_id].diameter, 0, 0)
        };
        if reference != "VIA"
            && pins
                .insert((reference, pin), g.net_id)
                .is_some_and(|id| id != g.net_id)
        {
            return Err(ExportError::Netlist(format!(
                "Conflicting nets on {reference}.{pin}"
            )));
        }
        let code = if g.drill.is_some() { 317 } else { 327 };
        let hole = if let Some((_, r)) = g.drill {
            format!("D{:04}P", dimension((r * 2.).round() as i64)?)
        } else {
            "      ".into()
        };
        let access = match (g.layers, g.drill.is_some()) {
            (1, false) => 1,
            (2, false) => 2,
            (3, true) => 0,
            _ => return Err(ExportError::Netlist("Unsupported layer span".into())),
        };
        if g.net_id.is_none() && s.output_job.fabrication_enabled(F::OmitUnconnected) {
            continue;
        }
        let pos = g.shape.center();
        // Apply the same physical origin as Gerber and NC before rounding.
        let [ox, oy] = s.output_job.registration.unwrap_or_default().origin_nm;
        let coordinate = |v: i64, offset: i64| {
            let n = i128::from(v) * 127 - i128::from(offset) * 50;
            let tick = (n + n.signum() * 63500) / 127000;
            if tick.abs() > 999999 {
                Err(ExportError::CoordinateRange)
            } else {
                Ok(tick as i64)
            }
        };
        let x = coordinate(pos.x, ox)?;
        let y = coordinate(pos.y, oy)?;
        let mask = u8::from(!masks[0].contains(&g.object_id))
            + 2 * u8::from(!masks[1].contains(&g.object_id));
        if (access == 1 && mask & 2 == 0) || (access == 2 && mask & 1 == 0) {
            return Err(ExportError::Netlist(
                "Mask opening on absent pad face".into(),
            ));
        }
        let pin_mark = if reference == "VIA" { ' ' } else { '-' };
        writeln!(out,"{code}{net:<14}   {reference:<6}{pin_mark}{pin:<4} {hole}A{access:02}X{x:+07}Y{y:+07}X{:04}Y{:04}R{rotation:03} S{mask}\r",dimension(w)?,dimension(h)?).unwrap();
    }
    if count != pads.len() + vias.len() {
        return Err(ExportError::Netlist("Missing placed pad geometry".into()));
    }
    out.push_str("999\r\n");
    Ok(out)
}
