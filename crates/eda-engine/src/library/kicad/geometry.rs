use super::{Node, id};
use crate::library::librepcb::{self, append_arc};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    ElectricalType, Footprint, FootprintPad, PadShape, Pin, Point,
    schematic::{LegendLine, ScriptPosition, SymbolStroke, SymbolText, SymbolTextSpan, TextAnchor},
};
// Some third-party exports use scientific notation for near-zero coordinates.
fn mm(value: &str) -> Result<i64> {
    if value.contains(['e', 'E']) {
        let n = value.parse::<f64>()? * (10_000. / 0.0254);
        ensure!(
            n.is_finite() && n.abs() <= i32::MAX as f64,
            "invalid library length {value}"
        );
        return Ok(n.round() as i64);
    }
    librepcb::mm(value)
}

fn three_point_arc(item: &Node) -> Result<Vec<Point>> {
    let a = coord(item.one("start")?)?;
    let m = coord(item.one("mid")?)?;
    let b = coord(item.one("end")?)?;
    let (ux, uy) = (m.x - a.x, m.y - a.y);
    let (vx, vy) = (b.x - m.x, b.y - m.y);
    let cross = i128::from(ux) * i128::from(vy) - i128::from(uy) * i128::from(vx);
    ensure!(cross != 0, "degenerate three-point arc");
    let dot = i128::from(ux) * i128::from(vx) + i128::from(uy) * i128::from(vy);
    let sweep = 2. * (cross as f64).atan2(dot as f64).to_degrees();
    let mut vertices = vec![a];
    append_arc(&mut vertices, a, b, sweep)?;
    vertices.push(b);
    Ok(vertices)
}

fn footprint_arc(item: &Node) -> Result<Vec<Point>> {
    if let Some(stroke) = item.children("stroke").next() {
        ensure!(
            matches!(stroke.value("type")?, "solid" | "default"),
            "unsupported silkscreen arc stroke"
        );
    }
    if item.children("angle").next().is_none() {
        return three_point_arc(item);
    }
    ensure!(
        item.children("mid").next().is_none(),
        "ambiguous footprint arc"
    );
    // In the older spelling, start is the center and end is the first point on
    // the rim. Reflect the sweep along with Y when converting to native axes.
    let center = coord(item.one("start")?)?;
    let start = coord(item.one("end")?)?;
    let degrees = item.value("angle")?.parse::<f64>()?;
    ensure!(
        degrees != 0. && degrees.abs() <= 360.,
        "invalid footprint arc angle"
    );
    let sweep = -degrees.to_radians();
    let mut vertices = vec![start];
    librepcb::append_arc_interior(
        &mut vertices,
        start,
        (center.x as f64, center.y as f64),
        sweep,
    )?;
    let (sin, cos) = sweep.sin_cos();
    let dx = (start.x - center.x) as f64;
    let dy = (start.y - center.y) as f64;
    vertices.push(Point::new(
        center.x + (dx * cos - dy * sin).round() as i64,
        center.y + (dx * sin + dy * cos).round() as i64,
    ));
    Ok(vertices)
}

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
pub(super) fn unit_style(unit: &Node) -> Result<(u16, u16)> {
    let mut suffix = unit.atom(1)?.rsplitn(3, '_');
    let style = suffix.next().context("missing body style")?.parse()?;
    let unit = suffix.next().context("missing unit number")?.parse()?;
    Ok((unit, style))
}
pub(super) struct SymbolDrawing {
    pub pins: Vec<Pin>,
    pub artwork: Vec<SymbolStroke>,
    pub annotations: Vec<SymbolText>,
}

/// Strip KiCad's markup while retaining formatting over UTF-8 display ranges.
fn annotation_spans(input: &str) -> Result<(String, Vec<SymbolTextSpan>)> {
    let mut value = String::new();
    let mut spans: Vec<SymbolTextSpan> = Vec::new();
    let mut styles = vec![(ScriptPosition::Baseline, false)];
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        let (script, overbar) = *styles.last().unwrap();
        if matches!(c, '_' | '^' | '~' | '$') && chars.peek() == Some(&'{') {
            chars.next();
            let next = match c {
                '_' if script == ScriptPosition::Baseline => (ScriptPosition::Subscript, overbar),
                '^' if script == ScriptPosition::Baseline => (ScriptPosition::Superscript, overbar),
                '~' if !overbar => (script, true),
                _ => bail!("unsupported nested script or variable in symbol text {input}"),
            };
            styles.push(next);
        } else if c == '}' && styles.len() > 1 {
            styles.pop();
        } else {
            ensure!(
                c != '{' || styles.len() == 1,
                "unsupported nested brace in symbol text"
            );
            let start = value.len();
            value.push(c);
            if script != ScriptPosition::Baseline || overbar {
                if let Some(last) = spans.last_mut()
                    && last.script == script
                    && last.overbar == overbar
                    && last.range.end == start
                {
                    last.range.end = value.len();
                } else {
                    spans.push(SymbolTextSpan {
                        range: start..value.len(),
                        script,
                        overbar,
                    });
                }
            }
        }
    }
    ensure!(styles.len() == 1, "unclosed symbol text markup in {input}");
    Ok((value, spans))
}

fn symbol_text(item: &Node) -> Result<Option<SymbolText>> {
    let effects = item.one("effects")?;
    if effects
        .children("hide")
        .any(|h| h.atom(1).ok() != Some("no"))
        || effects
            .items()
            .iter()
            .any(|v| matches!(v, Node::Atom(a) if a == "hide"))
    {
        return Ok(None);
    }
    for field in &effects.items()[1..] {
        ensure!(
            matches!(field.atom(0)?, "font" | "justify" | "hide"),
            "unsupported symbol text effect"
        );
    }
    let (value, spans) = annotation_spans(item.atom(1)?)?;
    let font = effects.one("font")?;
    let (mut bold, mut italic) = (false, false);
    for field in &font.items()[1..] {
        match field.atom(0)? {
            "size" => (),
            tag @ ("bold" | "italic") => {
                let enabled = match field.atom(1)? {
                    "yes" => true,
                    "no" => false,
                    other => bail!("invalid symbol font setting {other}"),
                };
                if tag == "bold" {
                    bold = enabled;
                } else {
                    italic = enabled;
                }
            }
            other => bail!("unsupported symbol text font attribute {other}"),
        }
    }
    let size = font.one("size")?;
    let height = mm(size.atom(2)?)?;
    ensure!(
        height > 0 && mm(size.atom(1)?)? == height,
        "unsupported symbol text size"
    );
    let at = item.one("at")?;
    // KiCad symbol graphic text stores angles in tenths of a degree.
    let angle: i32 = at.atom(3)?.parse()?;
    ensure!(angle % 900 == 0, "unsupported symbol text rotation {angle}");
    let mut horizontal = TextAnchor::Center;
    let mut vertical = TextAnchor::Center;
    if let Some(justify) = effects.children("justify").next() {
        for i in 1..justify.items().len() {
            match justify.atom(i)? {
                "left" => horizontal = TextAnchor::Start,
                "right" => horizontal = TextAnchor::End,
                "top" => vertical = TextAnchor::Start,
                "bottom" => vertical = TextAnchor::End,
                other => bail!("unsupported symbol text alignment {other}"),
            }
        }
    }
    Ok(Some(SymbolText {
        value,
        spans,
        bold,
        italic,
        position: coord(at)?,
        height,
        rotation: (-(angle / 10)).rem_euclid(360) as u16,
        horizontal,
        vertical,
    }))
}

fn symbol_circle(item: &Node) -> Result<Vec<Point>> {
    let c = coord(item.one("center")?)?;
    let r = mm(item.value("radius")?)?;
    ensure!(r > 0, "invalid symbol circle radius");
    let extrema = [
        Point::new(c.x + r, c.y),
        Point::new(c.x, c.y + r),
        Point::new(c.x - r, c.y),
        Point::new(c.x, c.y - r),
    ];
    let mut points = Vec::new();
    for a in extrema {
        points.push(a);
        librepcb::append_arc_interior(
            &mut points,
            a,
            (c.x as f64, c.y as f64),
            std::f64::consts::FRAC_PI_2,
        )?;
    }
    points.push(extrema[0]);
    Ok(points)
}

/// A filled polyline can double back along the edge of its fill (e.g. a
/// relay contact and its stem). Preserve that path for stroking, and remove
/// zero-area excursions only from the implicitly closed fill boundary.
fn split_retraced_edges(points: &mut Vec<Point>) -> Option<Vec<Point>> {
    let mut outline = None;
    if points.len() > 2048 {
        return None;
    }
    let size = points.len() - usize::from(points.len() > 1 && points.first() == points.last());
    let mut boundary = points[..size].to_vec();
    boundary.dedup();
    while boundary.len() >= 3 {
        let n = boundary.len();
        let spike = (0..n).find(|&i| {
            let [a, b, c] = [(i + n - 1) % n, i, (i + 1) % n].map(|j| boundary[j]);
            let (x, y) = (i128::from(b.x - a.x), i128::from(b.y - a.y));
            let (u, v) = (i128::from(c.x - b.x), i128::from(c.y - b.y));
            x * v == y * u && x * u + y * v < 0
        });
        let Some(i) = spike else {
            break;
        };
        outline.get_or_insert_with(|| points.clone());
        boundary.remove(i);
        boundary.dedup();
        if boundary.first() == boundary.last() {
            boundary.pop();
        }
    }
    if outline.is_some() {
        *points = boundary;
    }
    outline
}

pub(super) fn symbol(sym: &Node, owner: &str, number: u16, style: u16) -> Result<SymbolDrawing> {
    let mut annotations = Vec::new();
    let mut pins = Vec::new();
    let mut strokes = Vec::new();
    for unit in sym.children("symbol") {
        let (n, body) = unit_style(unit)?;
        if (n != 0 && n != number) || (body != 0 && body != style) {
            continue;
        }
        for item in unit.items().iter().skip(2) {
            let kind = item.atom(0)?;
            let mut filled = false;
            let mut separate_outline = None;
            let (vertices, width) = match kind {
                "pin" => {
                    let num = item.value("number")?;
                    let style = item.atom(2)?;
                    ensure!(
                        matches!(style, "line" | "clock" | "inverted" | "inverted_clock"),
                        "unsupported pin style {style} on pin {num}"
                    );
                    let hidden = item
                        .items()
                        .iter()
                        .any(|v| matches!(v,Node::Atom(a) if a=="hide"))
                        || item.children("hide").any(|n| n.atom(1).ok() != Some("no"));
                    let electrical_type = match item.atom(1)? {
                        "passive" => ElectricalType::Passive,
                        "bidirectional" => ElectricalType::Bidirectional,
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
                    let tip = Point::new(position.x + dx, position.y + dy);
                    let mut lead_end = tip;
                    let inversion = if matches!(style, "inverted" | "inverted_clock") && !hidden {
                        ensure!(len > 0, "inversion bubble requires a pin lead");
                        let radius = mm("0.635")?.min(len / 3);
                        ensure!(radius > 0, "inverted lead too short");
                        let (x, y) = (dx.signum() * radius, dy.signum() * radius);
                        lead_end = Point::new(tip.x - 2 * x, tip.y - 2 * y);
                        Some(eda_model::schematic::InversionBubble {
                            center: Point::new(tip.x - x, tip.y - y),
                            radius,
                        })
                    } else {
                        None
                    };
                    pins.push(Pin {
                        additional_pad_numbers: Vec::new(),
                        shared: n == 0,
                        hidden_net: None,
                        inversion,
                        hidden,
                        id: id(owner, "pin", num),
                        name: item.value("name")?.into(),
                        number: num.into(),
                        position,
                        electrical_type,
                        required: electrical_type != ElectricalType::NoConnect,
                    });
                    if hidden {
                        continue;
                    }
                    if matches!(style, "clock" | "inverted_clock") {
                        let d = mm("0.635")?;
                        let (x, y) = (dx.signum() * d, dy.signum() * d);
                        strokes.push(SymbolStroke {
                            id: id(owner, "clock", num),
                            width: mm("0.15")?,
                            filled: false,
                            vertices: vec![
                                Point::new(tip.x + y, tip.y - x),
                                Point::new(tip.x + x, tip.y + y),
                                Point::new(tip.x - y, tip.y + x),
                            ],
                        });
                    }
                    if len == 0 {
                        continue;
                    }
                    (vec![position, lead_end], mm("0.15")?)
                }
                "text" => {
                    if let Some(text) = symbol_text(item)? {
                        annotations.push(text);
                    }
                    continue;
                }
                "arc" | "circle" | "rectangle" | "polyline" => {
                    let mut pts = if kind == "circle" {
                        symbol_circle(item)?
                    } else if kind == "arc" {
                        three_point_arc(item)?
                    } else if kind == "rectangle" {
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
                            "outline" if matches!(kind, "rectangle" | "circle" | "polyline") => {
                                if kind == "polyline" {
                                    separate_outline = split_retraced_edges(&mut pts);
                                    librepcb::validate_symbol_fill(&mut pts)?;
                                } else if kind == "circle" {
                                    pts.pop();
                                }
                                filled = true;
                            }
                            other => bail!("unsupported {kind} fill {other}"),
                        }
                    }
                    ensure!(pts.len() >= 2, "empty {kind}");
                    let width = mm(item.one("stroke")?.value("width")?)?;
                    // KiCad uses negative pen width for background fills with no outline.
                    if width < 0 && item.one("fill")?.value("type")? == "background" {
                        continue;
                    }
                    ensure!(width >= 0, "unsupported negative outline width");
                    (pts, width)
                }
                _ => bail!("unsupported symbol feature {kind}"),
            };
            strokes.push(SymbolStroke {
                id: id(owner, "graphic", &strokes.len().to_string()),
                vertices,
                width: if separate_outline.is_some() { 0 } else { width },
                filled,
            });
            if let Some(vertices) = separate_outline {
                strokes.push(SymbolStroke {
                    id: id(owner, "graphic", &strokes.len().to_string()),
                    vertices,
                    width,
                    filled: false,
                });
            }
        }
    }

    let visible_supply: std::collections::HashSet<_> = pins
        .iter()
        .filter(|p| !p.hidden && p.electrical_type == ElectricalType::PowerInput)
        .map(|p| (p.name.clone(), p.position))
        .collect();
    for pin in pins.iter_mut().filter(|p| p.hidden) {
        ensure!(
            pin.electrical_type == ElectricalType::PowerInput,
            "unsupported hidden pin {}",
            pin.number
        );
        if !visible_supply.contains(&(pin.name.clone(), pin.position)) {
            ensure!(
                !visible_supply.iter().any(|(_, pos)| *pos == pin.position),
                "hidden pin {} conflicts with the visible power pin",
                pin.number
            );
            ensure!(
                !pin.name.is_empty() && pin.name != "~",
                "unnamed hidden power pin {}",
                pin.number
            );
            pin.hidden_net = Some(pin.name.clone());
        }
    }
    Ok(SymbolDrawing {
        pins,
        artwork: strokes,
        annotations,
    })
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
    let mut corner_radius = None;
    let shape = match node.atom(3)? {
        "rect" => PadShape::Rectangle,
        "circle" => PadShape::Circle,
        "oval" => PadShape::Obround,
        "roundrect" => {
            let ratio = node.value("roundrect_rratio")?.parse::<f64>()?;
            ensure!((0.0..=0.5).contains(&ratio), "invalid roundrect radius");
            if ratio == 0. {
                PadShape::Rectangle
            } else if ratio == 0.5 {
                PadShape::Obround
            } else {
                corner_radius = Some((width.min(height) as f64 * ratio).round() as i64);
                PadShape::RoundedRectangle
            }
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
            if names.contains(&"F.Cu")
                && names
                    .iter()
                    .all(|l| matches!(*l, "F.Cu" | "F.Mask" | "F.Paste"))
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
    use eda_model::schematic::{Aperture, PadProcess};
    let process =
        (drill == 0 && !(names.contains(&"F.Mask") && names.contains(&"F.Paste"))).then(|| {
            PadProcess {
                mask: if names.contains(&"F.Mask") {
                    Aperture::Land
                } else {
                    Aperture::Closed
                },
                paste: if names.contains(&"F.Paste") {
                    Aperture::Land
                } else {
                    Aperture::Closed
                },
            }
        });
    Ok(FootprintPad {
        footprint_only: false,
        corner_radius,
        process,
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

pub(super) fn footprint(fp: &Node, owner: &str, notices: &mut Vec<String>) -> Result<Footprint> {
    let mut pads = vec![];
    let mut legend = vec![];
    ensure!(fp.value("layer")? == "F.Cu", "unsupported footprint side");
    for node in fp.items().iter().skip(2) {
        let tag = node.atom(0)?;
        match tag {
            "property" if node.children("hide").any(|h| h.atom(1).ok() == Some("yes")) => (),
            "embedded_fonts" | "duplicate_pad_numbers_are_jumpers" if node.atom(1)? == "no" => (),
            "pad" => pads.push(
                pad(node, owner).with_context(|| format!("pad {}", node.atom(1).unwrap_or("?")))?,
            ),
            "fp_poly" if matches!(node.value("layer")?, "F.Mask" | "F.Paste") => (),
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
                let mut filled_polygon = false;
                let vertices = match tag {
                    "fp_line" => vec![coord(node.one("start")?)?, coord(node.one("end")?)?],
                    "fp_arc" => footprint_arc(node)?,
                    "fp_poly" => {
                        if let Some(stroke) = node.children("stroke").next() {
                            ensure!(
                                matches!(stroke.value("type")?, "default" | "solid"),
                                "unsupported silkscreen polygon stroke style"
                            );
                        }
                        let mut vertices = node
                            .one("pts")?
                            .items()
                            .iter()
                            .skip(1)
                            .map(|point| {
                                ensure!(
                                    point.atom(0)? == "xy",
                                    "unsupported silkscreen polygon vertex"
                                );
                                coord(point)
                            })
                            .collect::<Result<Vec<_>>>()?;
                        ensure!(vertices.len() >= 3, "incomplete silkscreen polygon");
                        if vertices.last() != vertices.first() {
                            vertices.push(vertices[0]);
                        }
                        match node.value("fill")? {
                            "yes" | "solid" => filled_polygon = true,
                            "no" | "none" => (),
                            other => bail!("unsupported silkscreen polygon fill {other}"),
                        }
                        vertices
                    }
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
                    _ => bail!("unsupported legend {tag} on {layer}"),
                };
                let width = mm(node
                    .value("width")
                    .or_else(|_| node.one("stroke")?.value("width"))
                    .with_context(|| format!("reading {tag} width on {layer}"))?)?;
                if filled_polygon {
                    ensure!(width > 0, "filled silkscreen polygon has no outline width");
                    let notice = "Filled silkscreen polygons are imported as outlines.";
                    if !notices.iter().any(|n| n == notice) {
                        notices.push(notice.into());
                    }
                }
                legend.push(LegendLine {
                    id: id(owner, "legend", &legend.len().to_string()),
                    width,
                    vertices,
                });
            }
            _ => bail!("unsupported footprint feature {tag}"),
        }
    }
    for poly in fp
        .children("fp_poly")
        .filter(|n| matches!(n.value("layer"), Ok("F.Mask" | "F.Paste")))
    {
        read_process_polygon(poly, &mut pads)?;
    }
    Ok(Footprint {
        id: id(owner, "footprint", fp.atom(1)?),
        name: fp.atom(1)?.into(),
        pads,
        legend,
    })
}

/// Recognize centered rounded-rectangle openings at CAM resolution. Other polygon
/// shapes must remain unsupported until the native model can retain their outline.
fn read_process_polygon(poly: &Node, pads: &mut [FootprintPad]) -> Result<()> {
    use eda_model::schematic::Aperture;
    for field in poly.items().iter().skip(1) {
        ensure!(
            matches!(
                field.atom(0)?,
                "pts" | "layer" | "width" | "stroke" | "fill" | "uuid" | "tstamp"
            ),
            "unsupported aperture polygon field"
        );
    }
    if let Some(stroke) = poly.children("stroke").next() {
        ensure!(
            matches!(stroke.value("type")?, "solid" | "default"),
            "unsupported aperture stroke style"
        );
    }
    let points = poly
        .one("pts")?
        .children("xy")
        .map(coord)
        .collect::<Result<Vec<_>>>()?;
    ensure!(points.len() >= 4, "invalid aperture polygon");
    let bounds = |v: fn(&Point) -> i64| {
        let mut values = points.iter().map(v);
        let first = values.next().unwrap();
        values.fold((first, first), |(lo, hi), n| (lo.min(n), hi.max(n)))
    };
    let (left, right) = bounds(|p| p.x);
    let (top, bottom) = bounds(|p| p.y);
    let (w, h) = (right - left, bottom - top);
    ensure!(w > 0 && h > 0, "empty aperture polygon");
    let center = Point::new((right + left) / 2, (top + bottom) / 2);
    let mut matching = pads
        .iter_mut()
        .filter(|p| (p.position.x - center.x).abs() <= 1 && (p.position.y - center.y).abs() <= 1);
    let pad = matching
        .next()
        .context("aperture polygon does not match a pad center")?;
    ensure!(matching.next().is_none(), "ambiguous aperture polygon");
    let (hx, hy) = (w as f64 / 2., h as f64 / 2.);
    let local = |p: &Point| ((p.x - center.x) as f64, (p.y - center.y) as f64);
    // The diagonal support of a rounded rectangle retreats by (2 - sqrt(2))*r.
    let support = points
        .iter()
        .map(local)
        .map(|(x, y)| x.abs() + y.abs())
        .fold(0., f64::max);
    let radius = ((hx + hy - support) / (2. - 2f64.sqrt())).clamp(0., hx.min(hy));
    let error = |x: f64, y: f64| {
        let (dx, dy) = (x.abs() - hx + radius, y.abs() - hy + radius);
        (dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - radius).abs()
    };
    let tolerance = mm("0.001")? as f64;
    let mut winding = 0.;
    let mut direction = 0.;
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let ((ax, ay), (bx, by)) = (local(a), local(b));
        let turn = (ax * by - ay * bx).atan2(ax * bx + ay * by);
        if turn.abs() > 1e-10 {
            ensure!(
                direction == 0. || direction == turn.signum(),
                "non-monotonic aperture contour"
            );
            direction = turn.signum();
        }
        winding += turn;
        for fraction in [0., 0.25, 0.5, 0.75] {
            ensure!(
                error(ax + (bx - ax) * fraction, ay + (by - ay) * fraction) <= tolerance,
                "unsupported polygon shape on pad {}",
                pad.number
            );
        }
    }
    ensure!(
        (winding.abs() - std::f64::consts::TAU).abs() < 1e-6,
        "incomplete aperture contour"
    );
    let stroke = mm(poly
        .value("width")
        .or_else(|_| poly.one("stroke")?.value("width"))?)?;
    ensure!(
        stroke >= 0
            && poly
                .children("fill")
                .next()
                .is_none_or(|n| n.atom(1).ok() == Some("solid")),
        "unsupported unfilled aperture"
    );
    let process = pad
        .process
        .as_mut()
        .context("custom aperture overlaps automatic opening")?;
    let opening = if poly.value("layer")? == "F.Mask" {
        &mut process.mask
    } else {
        &mut process.paste
    };
    ensure!(
        *opening == Aperture::Closed,
        "multiple apertures on pad {}",
        pad.number
    );
    *opening = Aperture::Window {
        width: w + stroke,
        height: h + stroke,
        radius: radius.round() as i64 + stroke / 2,
    };
    Ok(())
}
