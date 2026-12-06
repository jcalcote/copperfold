use super::{Node, id};
use crate::library::librepcb::mm;
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    ElectricalType, Footprint, FootprintPad, PadShape, Pin, Point,
    schematic::{LegendLine, SymbolStroke},
};
fn coord(node: &Node) -> Result<Point> {
    Ok(Point::new(mm(node.atom(1)?)?, -mm(node.atom(2)?)?))
}
fn quarter(angle: &str) -> Result<i32> {
    let degrees = angle.parse::<f64>()?;
    ensure!(
        degrees.is_finite() && degrees % 90. == 0.,
        "unsupported angle {angle}"
    );
    Ok((degrees.rem_euclid(360.) / 90.) as i32)
}
pub(super) fn symbol(sym: &Node, owner: &str) -> Result<(Vec<Pin>, Vec<SymbolStroke>)> {
    ensure!(
        sym.children("extends").next().is_none(),
        "inherited symbol unsupported"
    );
    let mut pins = Vec::new();
    let mut strokes = Vec::new();
    for unit in sym.children("symbol") {
        let name = unit.atom(1)?;
        let suffix: Vec<_> = name.rsplitn(3, '_').take(2).collect();
        ensure!(
            suffix.len() == 2 && suffix.iter().all(|s| matches!(*s, "0" | "1")),
            "multiple units or alternate body in {name}"
        );
        for item in unit.items().iter().skip(2) {
            let kind = item.atom(0)?;
            let mut filled = false;
            let (vertices, width) = match kind {
                "pin" => {
                    let num = item.value("number")?;
                    ensure!(
                        item.atom(2)? == "line"
                            && !item
                                .items()
                                .iter()
                                .any(|v| matches!(v,Node::Atom(a) if a=="hide"))
                            && item.children("hide").next().is_none(),
                        "unsupported pin style or hidden pin {num}"
                    );
                    let electrical_type = match item.atom(1)? {
                        "passive" => ElectricalType::Passive,
                        "input" => ElectricalType::Input,
                        "output" => ElectricalType::Output,
                        "power_in" => ElectricalType::PowerInput,
                        "power_out" => ElectricalType::PowerOutput,
                        "no_connect" => ElectricalType::NoConnect,
                        role => bail!("pin {num} has unsupported electrical role {role}"),
                    };
                    let at = item.one("at")?;
                    let position = coord(at)?;
                    let len = mm(item.value("length")?)?;
                    let (dx, dy) = match quarter(at.atom(3)?)? {
                        0 => (len, 0),
                        1 => (0, -len),
                        2 => (-len, 0),
                        _ => (0, len),
                    };
                    pins.push(Pin {
                        id: id(owner, "pin", num),
                        name: item.value("name")?.into(),
                        number: num.into(),
                        position,
                        electrical_type,
                        required: electrical_type != ElectricalType::NoConnect,
                    });
                    if len == 0 {
                        continue;
                    }
                    (
                        vec![position, Point::new(position.x + dx, position.y + dy)],
                        mm("0.15")?,
                    )
                }
                "rectangle" | "polyline" => {
                    let pts = if kind == "rectangle" {
                        let a = coord(item.one("start")?)?;
                        let b = coord(item.one("end")?)?;
                        vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a]
                    } else {
                        item.one("pts")?
                            .children("xy")
                            .map(coord)
                            .collect::<Result<Vec<_>>>()?
                    };
                    if let Some(fill) = item.children("fill").next() {
                        match fill.value("type")? {
                            "none" | "background" => (),
                            "outline" if kind == "rectangle" => filled = true,
                            other => bail!("unsupported {kind} fill {other}"),
                        }
                    }
                    ensure!(pts.len() >= 2, "empty {kind}");
                    (pts, mm(item.one("stroke")?.value("width")?)?)
                }
                _ => bail!("unsupported symbol feature {kind}"),
            };
            strokes.push(SymbolStroke {
                id: id(owner, "graphic", &strokes.len().to_string()),
                vertices,
                width,
                filled,
            });
        }
    }
    ensure!(!pins.is_empty(), "symbol has no pins");
    Ok((pins, strokes))
}

fn pad(node: &Node, owner: &str) -> Result<FootprintPad> {
    let number = node.atom(1)?;
    for n in node.items().iter().skip(4) {
        let tag = n.atom(0)?;
        ensure!(
            matches!(
                tag,
                "at" | "size"
                    | "layers"
                    | "drill"
                    | "roundrect_rratio"
                    | "solder_mask_margin"
                    | "uuid"
                    | "tstamp"
            ),
            "unsupported pad feature {tag}"
        );
    }
    let at = node.one("at")?;
    let size = node.one("size")?;
    let (mut width, mut height) = (mm(size.atom(1)?)?, mm(size.atom(2)?)?);
    if quarter(at.atom(3).unwrap_or("0"))? % 2 == 1 {
        std::mem::swap(&mut width, &mut height);
    }
    let shape = match node.atom(3)? {
        "rect" => PadShape::Rectangle,
        "circle" => PadShape::Circle,
        "oval" => PadShape::Obround,
        "roundrect" if node.value("roundrect_rratio")?.parse::<f64>()? == 0.25 => {
            PadShape::RoundedRectangle
        }
        shape => bail!("unsupported land shape or radius {shape}"),
    };
    let layers = node.one("layers")?;
    let mut names: Vec<_> = (1..layers.items().len())
        .map(|i| layers.atom(i))
        .collect::<Result<_>>()?;
    names.sort();
    let (layer_mask, drill) = match node.atom(2)? {
        "smd"
            if names == ["F.Cu", "F.Mask", "F.Paste"]
                && node.children("drill").next().is_none() =>
        {
            (1, 0)
        }
        "thru_hole" if names == ["*.Cu", "*.Mask"] => {
            let hole = node.one("drill")?;
            ensure!(hole.items().len() == 2, "slotted or offset drill");
            let d = mm(hole.atom(1)?)?;
            ensure!(d > 0, "invalid drill");
            (3, d)
        }
        _ => bail!("unsupported pad type or layers {names:?}"),
    };
    Ok(FootprintPad {
        id: id(owner, "pad", number),
        number: number.into(),
        position: coord(at)?,
        width,
        height,
        shape,
        drill,
        layer_mask,
        mask_expansion: node
            .children("solder_mask_margin")
            .next()
            .map(|n| mm(n.atom(1)?))
            .transpose()?,
    })
}

pub(super) fn footprint(fp: &Node, owner: &str) -> Result<Footprint> {
    let mut pads = vec![];
    let mut legend = vec![];
    ensure!(fp.value("layer")? == "F.Cu", "unsupported footprint side");
    for node in fp.items().iter().skip(2) {
        let tag = node.atom(0)?;
        match tag {
            "pad" => pads.push(
                pad(node, owner).with_context(|| format!("pad {}", node.atom(1).unwrap_or("?")))?,
            ),
            "layer" | "attr" | "descr" | "tags" | "tedit" | "version" | "generator"
            | "generator_version" | "model" | "uuid" => (),
            _ if tag.starts_with("fp_") || tag == "property" => {
                let layer = node.value("layer")?;
                if matches!(layer, "F.Fab" | "B.Fab" | "F.CrtYd" | "B.CrtYd") {
                    continue;
                }
                ensure!(
                    layer == "F.SilkS",
                    "unsupported fabrication graphic {tag} on {layer}"
                );
                if tag == "fp_text" && node.atom(1)? == "reference"
                    || tag == "property" && node.atom(1)? == "Reference"
                {
                    continue;
                }
                let width = mm(node
                    .value("width")
                    .or_else(|_| node.one("stroke")?.value("width"))?)?;
                let vertices = match tag {
                    "fp_line" => vec![coord(node.one("start")?)?, coord(node.one("end")?)?],
                    "fp_circle" => {
                        ensure!(
                            node.children("fill")
                                .next()
                                .is_none_or(|f| f.atom(1).ok() == Some("none")),
                            "filled silk circle unsupported"
                        );
                        let c = coord(node.one("center")?)?;
                        let b = coord(node.one("end")?)?;
                        let radius = ((b.x - c.x) as f64).hypot((b.y - c.y) as f64);
                        let steps = (std::f64::consts::PI
                            / (1. - mm("0.005")? as f64 / radius).clamp(-1., 1.).acos())
                        .ceil()
                        .max(8.) as usize;
                        ensure!(radius > 0. && steps <= 8192, "invalid silk circle");
                        (0..=steps)
                            .map(|i| {
                                let a = std::f64::consts::TAU * (i % steps) as f64 / steps as f64;
                                Point::new(
                                    c.x + (radius * a.cos()).round() as i64,
                                    c.y + (radius * a.sin()).round() as i64,
                                )
                            })
                            .collect()
                    }
                    _ => bail!("unsupported legend {tag}"),
                };
                legend.push(LegendLine {
                    id: id(owner, "legend", &legend.len().to_string()),
                    width,
                    vertices,
                });
            }
            _ => bail!("unsupported footprint feature {tag}"),
        }
    }
    Ok(Footprint {
        id: id(owner, "footprint", fp.atom(1)?),
        name: fp.atom(1)?.into(),
        pads,
        legend,
    })
}
