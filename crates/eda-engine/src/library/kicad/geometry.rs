use super::{Node, id};
use crate::library::librepcb::{self, append_arc};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    ElectricalType, Pin, Point,
    schematic::{
        PinFunction, PinFunctions, PinGraphic, ScriptPosition, SymbolStroke, SymbolText,
        SymbolTextSpan, TextAnchor,
    },
};
// Some third-party exports use scientific notation for near-zero coordinates.
pub(super) fn mm(value: &str) -> Result<i64> {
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

fn three_point_arc(item: &Node) -> Result<(Vec<Point>, Point)> {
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
    let k = 0.5 / (sweep.to_radians() / 2.).tan();
    let x = (a.x + b.x) as f64 / 2. - (b.y - a.y) as f64 * k;
    let y = (a.y + b.y) as f64 / 2. + (b.x - a.x) as f64 * k;
    Ok((vertices, Point::new(x.round() as i64, y.round() as i64)))
}

pub(super) fn footprint_arc(item: &Node) -> Result<Vec<Point>> {
    if let Some(stroke) = item.children("stroke").next() {
        ensure!(
            matches!(stroke.value("type")?, "solid" | "default"),
            "unsupported silkscreen arc stroke"
        );
    }
    drawing_arc(item)
}
pub(super) fn drawing_arc(item: &Node) -> Result<Vec<Point>> {
    if item.children("angle").next().is_none() {
        return Ok(three_point_arc(item)?.0);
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

pub(super) fn coord(node: &Node) -> Result<Point> {
    Ok(Point::new(mm(node.atom(1)?)?, -mm(node.atom(2)?)?))
}
pub(super) fn quarter(angle: &str) -> Result<i32> {
    let degrees = angle.parse::<f64>()?;
    ensure!(
        degrees.is_finite() && degrees % 90. == 0.,
        "unsupported angle {angle}"
    );
    Ok((degrees.rem_euclid(360.) / 90.) as i32)
}
pub(crate) fn unit_style(unit: &Node) -> Result<(u16, u16)> {
    let mut suffix = unit.atom(1)?.rsplitn(3, '_');
    let style = suffix.next().context("missing body style")?.parse()?;
    let unit = suffix.next().context("missing unit number")?.parse()?;
    Ok((unit, style))
}
pub(super) struct SymbolDrawing {
    pub display: eda_model::schematic::SymbolDisplay,
    pub annotation_colors: Vec<Option<[u8; 3]>>,
    pub annotation_alpha: Vec<u8>,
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

pub(crate) fn sheet_note(item: &Node) -> Result<Option<SymbolText>> {
    text(item, true, false)
}
fn symbol_text(item: &Node, power: bool) -> Result<Option<SymbolText>> {
    text(item, false, power)
}
fn text(item: &Node, sheet: bool, power_text: bool) -> Result<Option<SymbolText>> {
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
            matches!(field.atom(0)?, "font" | "justify" | "hide")
                || power_text && field.atom(0)? == "color",
            "unsupported symbol text effect"
        );
    }
    let (value, spans) = annotation_spans(item.atom(1)?)?;
    let font = effects.one("font")?;
    let (mut bold, mut italic) = (false, false);
    for field in &font.items()[1..] {
        match field.atom(0)? {
            "size" => (),
            "face" | "color" | "thickness" if power_text => (),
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
    let angle = if sheet {
        angle.rem_euclid(360) * 10
    } else {
        angle
    };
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
        position: if sheet {
            Point::new(mm(at.atom(1)?)?, mm(at.atom(2)?)?)
        } else {
            coord(at)?
        },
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

/// Only the area closes. Partition at intersections with parity winding, retaining
/// the original pen path separately. A contour containing holes needs an interior
/// mesh because a native filled stroke describes just one simple region.
fn regions(path: &[Point]) -> Result<Vec<Vec<Point>>> {
    use i_overlay::{core::fill_rule::FillRule, float::simplify::SimplifyShape};
    let mut simple = path.to_vec();
    if librepcb::validate_symbol_fill(&mut simple).is_ok() {
        return Ok(vec![simple]);
    }
    let mut result = vec![];
    let input: Vec<_> = path.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    for area in input.simplify_shape(FillRule::EvenOdd) {
        let mut holes = vec![];
        let mut points = vec![];
        for ring in area {
            if !points.is_empty() {
                holes.push(points.len());
            }
            points.extend(
                ring.into_iter()
                    .map(|[x, y]| Point::new(x.round() as i64, y.round() as i64)),
            );
        }
        if holes.is_empty() && librepcb::validate_symbol_fill(&mut points).is_ok() {
            result.push(points);
            continue;
        }
        let xy: Vec<_> = points
            .iter()
            .flat_map(|p| [p.x as f64, p.y as f64])
            .collect();
        let indices = earcutr::earcut(&xy, &holes, 2).context("Triangulating symbol area")?;
        ensure!(
            earcutr::deviation(&xy, &holes, 2, &indices) < 1e-8,
            "Incomplete even-odd symbol area"
        );
        result.extend(
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| tri.iter().map(|&i| points[i]).collect()),
        );
    }
    Ok(result)
}

pub(super) fn text_alpha(n: &Node) -> Result<Option<u8>> {
    let mut alpha = None;
    for source in std::iter::once(n)
        .chain(n.children("effects"))
        .chain(n.children("effects").flat_map(|e| e.children("font")))
    {
        // All-zero RGBA means inheritance in KiCad, unlike colored alpha zero.
        if color(source)?.is_some() {
            alpha = Some((source.one("color")?.atom(4)?.parse::<f64>()? * 255.).round() as u8);
        }
    }
    Ok(alpha)
}

pub(super) fn color(item: &Node) -> Result<Option<[u8; 3]>> {
    if item.children("color").next().is_none() {
        return Ok(None);
    }
    let c = item.one("color")?;
    ensure!(c.items().len() == 5, "Invalid symbol color");
    let rgb = [
        c.atom(1)?.parse()?,
        c.atom(2)?.parse()?,
        c.atom(3)?.parse()?,
    ];
    let alpha = c.atom(4)?.parse::<f64>()?;
    ensure!((0.0..=1.).contains(&alpha), "Invalid opacity");
    Ok((rgb != [0; 3] || alpha != 0.).then_some(rgb))
}

pub(super) fn symbol(sym: &Node, owner: &str, number: u16, style: u16) -> Result<SymbolDrawing> {
    let mut drawing = drawing(sym, owner, number, style, false)?;
    drawing.display.fields = super::fields::read(sym, &[], None)?;
    Ok(drawing)
}

fn drawing(
    sym: &Node,
    owner: &str,
    number: u16,
    style: u16,
    isolated_private: bool,
) -> Result<SymbolDrawing> {
    let mut display = eda_model::schematic::SymbolDisplay::default();
    let mut annotations = Vec::new();
    let mut annotation_colors = vec![];
    let mut annotation_alpha = vec![];
    let power = sym.children("power").next().is_some();
    let mut pins = Vec::new();
    let mut strokes = Vec::new();
    for unit in sym.children("symbol") {
        let (n, body) = unit_style(unit)?;
        if (n != 0 && n != number) || (body != 0 && body != style) {
            continue;
        }
        for (index, item) in unit.items().iter().enumerate().skip(2) {
            let kind = item.atom(0)?;
            // The reader unquotes text. In (text "private" (at ...)) the
            // first atom is the content. A visibility marker precedes it.
            if !isolated_private
                && kind != "pin"
                && item.atom(1).ok() == Some("private")
                && (!matches!(kind, "text" | "text_box") || item.atom(2).is_ok())
            {
                // Strip only the editor visibility marker, preserving the full
                // source fragment when this version cannot display a primitive.
                let mut fields = item.items().to_vec();
                fields.remove(1);
                let block = Node::List(vec![
                    Node::Atom("symbol".into()),
                    Node::Atom("private_0_0".into()),
                    Node::List(fields),
                ]);
                let isolated = Node::List(vec![block]);
                match drawing(
                    &isolated,
                    &format!("{owner}/private/{n}/{body}/{index}"),
                    number,
                    style,
                    true,
                ) {
                    Ok(d) if !d.artwork.is_empty() || !d.annotations.is_empty() => {
                        display.private_artwork.extend(d.artwork);
                        display.private_text.extend(d.annotations);
                    }
                    _ => display.private_source.push(serde_json::to_string(item)?),
                }
                continue;
            }
            let mut line = None;
            let mut fill_color = None;
            let mut filled = false;
            let mut hollow = false;
            let mut background = false;
            let mut separate_outline = None;
            let (vertices, width) = match kind {
                "pin" => {
                    let num = item.value("number")?;
                    let graphic = |style: &str| -> Result<PinGraphic> {
                        use PinGraphic::*;
                        Ok(match style {
                            "line" => Line,
                            "clock" => Clock,
                            "inverted" => Inverted,
                            "inverted_clock" => InvertedClock,
                            "input_low" => InputLow,
                            "output_low" => OutputLow,
                            "clock_low" => ClockLow,
                            "edge_clock_high" => EdgeClockHigh,
                            "non_logic" => NonLogic,
                            _ => bail!("unsupported pin style {style} on pin {num}"),
                        })
                    };
                    let style = graphic(item.atom(2)?)?;
                    let hidden = item
                        .items()
                        .iter()
                        .any(|v| matches!(v,Node::Atom(a) if a=="hide"))
                        || item.children("hide").any(|n| n.atom(1).ok() != Some("no"));
                    let role = |ty: &str| -> Result<ElectricalType> {
                        Ok(match ty {
                            "passive" => ElectricalType::Passive,
                            "bidirectional" => ElectricalType::Bidirectional,
                            "input" => ElectricalType::Input,
                            "output" => ElectricalType::Output,
                            "power_in" => ElectricalType::PowerInput,
                            "power_out" => ElectricalType::PowerOutput,
                            "no_connect" => ElectricalType::NoConnect,
                            "open_collector" => ElectricalType::OpenCollector,
                            "open_emitter" => ElectricalType::OpenEmitter,
                            "tri_state" => ElectricalType::TriState,
                            "free" => ElectricalType::Free,
                            "unspecified" => ElectricalType::Unspecified,
                            role => bail!("pin {num} has unsupported electrical role {role}"),
                        })
                    };
                    let electrical_type = role(item.atom(1)?)?;
                    let mut defs = PinFunctions {
                        graphic: style,
                        ..Default::default()
                    };
                    let mut names = std::collections::HashSet::from([item.value("name")?]);
                    for alt in item.children("alternate") {
                        let name = alt
                            .atom(1)
                            .with_context(|| format!("Missing function name on pin {num}"))?;
                        ensure!(
                            alt.items().len() == 4 && !name.trim().is_empty() && names.insert(name),
                            "Invalid or duplicate function {name:?} on pin {num}. Supply unique names, type and graphic and retry."
                        );
                        defs.alternatives.push(PinFunction {
                            name: name.into(),
                            electrical_type: role(alt.atom(2)?)?,
                            graphic: graphic(alt.atom(3)?)?,
                        });
                    }
                    let at = item.one("at")?;
                    let position = coord(at)?;
                    let len = mm(item.value("length")?)?;
                    let (dx, dy) = match quarter(at.atom(3)?)? {
                        0 => (len, 0),
                        1 => (0, -len),
                        2 => (-len, 0),
                        _ => (0, len),
                    };
                    let dir = crate::geometry::rotate(
                        Point::new(1, 0),
                        ((4 - quarter(at.atom(3)?)?) % 4 * 90) as u16,
                        false,
                    );
                    display.pin_text.insert(
                        id(owner, "pin", num),
                        super::fields::pin(sym, item, dir, len)?,
                    );
                    let tip = Point::new(position.x + dx, position.y + dy);
                    let (lead_end, mut inversion, decorations) = crate::pin_functions::decoration(
                        tip,
                        &display.pin_text[&id(owner, "pin", num)],
                        style,
                    );
                    if hidden {
                        inversion = None;
                    } else {
                        for (i, vertices) in decorations.into_iter().enumerate() {
                            let kind = match style {
                                PinGraphic::Clock | PinGraphic::InvertedClock => "clock".into(),
                                PinGraphic::InputLow | PinGraphic::OutputLow => "active-low".into(),
                                _ => format!("decoration-{i}"),
                            };
                            let id = id(owner, &kind, num);
                            defs.decorations.push(id);
                            strokes.push(SymbolStroke {
                                ink: Default::default(),
                                id,
                                width: mm("0.15")?,
                                filled: false,
                                vertices,
                            });
                        }
                    }
                    if defs != PinFunctions::default() {
                        display.pin_functions.insert(id(owner, "pin", num), defs);
                    }
                    pins.push(Pin {
                        lead: None,
                        additional_pad_numbers: Vec::new(),
                        shared: n == 0,
                        hidden_net: None,
                        inversion,
                        hidden,
                        id: id(owner, "pin", num),
                        name: if electrical_type == ElectricalType::PowerInput {
                            crate::kicad_project::names::schematic_name(item.value("name")?)
                        } else {
                            item.value("name")?.into()
                        },
                        number: num.into(),
                        position,
                        electrical_type,
                        required: !matches!(
                            electrical_type,
                            ElectricalType::NoConnect | ElectricalType::Free
                        ),
                    });
                    if hidden {
                        continue;
                    }
                    if len == 0 && lead_end == tip {
                        continue;
                    }
                    display
                        .pin_text
                        .get_mut(&id(owner, "pin", num))
                        .unwrap()
                        .lead_stroke = Some(id(owner, "graphic", &strokes.len().to_string()));
                    (vec![position, lead_end], mm("0.15")?)
                }
                "text" => {
                    if let Some(text) = symbol_text(item, power)? {
                        let e = item.one("effects")?;
                        annotation_colors
                            .push(color(e.one("font")?)?.or(color(e)?).or(color(item)?));
                        annotation_alpha.push(text_alpha(item)?.unwrap_or(255));
                        annotations.push(text);
                    }
                    continue;
                }
                "arc" | "circle" | "rectangle" | "polyline" => {
                    let mut center = None;
                    let mut pts = if kind == "circle" {
                        symbol_circle(item)?
                    } else if kind == "arc" {
                        let (path, c) = three_point_arc(item)?;
                        center = Some(c);
                        path
                    } else if kind == "rectangle" {
                        let a = coord(item.one("start")?)?;
                        let b = coord(item.one("end")?)?;
                        vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a]
                    } else {
                        item.one("pts")?.items()[1..]
                            .iter()
                            .enumerate()
                            .map(|(i, p)| {
                                ensure!(
                                    p.atom(0)? == "xy" && p.items().len() == 3,
                                    "Malformed polyline point {i}"
                                );
                                coord(p).with_context(|| format!("Invalid polyline point {i}"))
                            })
                            .collect::<Result<Vec<_>>>()?
                    };
                    ensure!(pts.len() >= 2, "empty {kind}");
                    let pen = item.one("stroke")?;
                    let width = mm(pen.scalar("width")?)?;
                    let width = if kind == "polyline" && width == 0 {
                        mm("0.1524")?
                    } else {
                        width
                    };
                    line = color(pen)?;
                    if item.children("fill").next().is_some() {
                        let fill = item.one("fill")?;
                        fill_color = color(fill)?;
                        match fill.value("type")? {
                            "none" => hollow = true,
                            mode @ ("background" | "outline" | "color") => {
                                if kind == "polyline" {
                                    let areas = regions(&pts)?;
                                    let single = areas.len() == 1
                                        && pts.first() == pts.last()
                                        && pts[..pts.len() - 1] == areas[0];
                                    for area in areas {
                                        strokes.push(SymbolStroke {
                                            ink: eda_model::schematic::SymbolInk {
                                                line,
                                                fill: fill_color,
                                                background: mode == "background",
                                                ..Default::default()
                                            },
                                            id: id(owner, "graphic", &strokes.len().to_string()),
                                            vertices: area,
                                            width: if single { width.max(0) } else { 0 },
                                            filled: true,
                                        });
                                    }
                                    if single || width < 0 {
                                        continue;
                                    }
                                    strokes.push(SymbolStroke {
                                        ink: eda_model::schematic::SymbolInk {
                                            line,
                                            ..Default::default()
                                        },
                                        id: id(owner, "graphic", &strokes.len().to_string()),
                                        vertices: pts,
                                        width,
                                        filled: false,
                                    });
                                    continue;
                                }
                                let mut boundary = pts.clone();
                                // KiCad fills a sector. Its radii close the area only.
                                if let Some(c) = center {
                                    ensure!(
                                        c.x.unsigned_abs() <= i32::MAX as u64
                                            && c.y.unsigned_abs() <= i32::MAX as u64,
                                        "filled arc center outside supported range"
                                    );
                                    boundary.push(c);
                                }

                                match librepcb::validate_symbol_fill(&mut boundary) {
                                    Ok(()) => {
                                        background = mode == "background";
                                        filled = true;
                                        separate_outline =
                                            if kind == "arc" { Some(pts) } else { None };
                                        pts = boundary;
                                    }
                                    Err(_) if mode == "background" => {} // retain the legacy path for degenerate areas
                                    Err(e) => return Err(e),
                                }
                            }
                            other => bail!("unsupported {kind} fill {other}"),
                        }
                    }
                    ensure!(pts.len() >= 2, "empty {kind}");

                    // KiCad uses negative pen width for background fills with no outline.
                    if width < 0 {
                        separate_outline = None;
                    }
                    if width < 0 && !filled {
                        continue;
                    }
                    (pts, width.max(0))
                }
                _ => bail!("unsupported symbol feature {kind}"),
            };
            strokes.push(SymbolStroke {
                ink: eda_model::schematic::SymbolInk {
                    background,
                    line,
                    fill: fill_color,
                    source_hollow: hollow
                        && vertices.len() >= 4
                        && vertices.first() == vertices.last(),
                    ..Default::default()
                },
                id: id(owner, "graphic", &strokes.len().to_string()),
                vertices,
                width: if separate_outline.is_some() { 0 } else { width },
                filled,
            });
            if let Some(vertices) = separate_outline {
                strokes.push(SymbolStroke {
                    ink: eda_model::schematic::SymbolInk {
                        line,
                        ..Default::default()
                    },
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
        // Ordinary hidden pins keep their physical hotspot. Only an invisible
        // power input can create an implicit global supply by name.
        if power || pin.electrical_type != ElectricalType::PowerInput {
            continue;
        }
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
    if power && pins.len() == 1 && pins[0].electrical_type == ElectricalType::PowerInput {
        display.physical_supply_global = Some(sym.one("power")?.atom(1).ok() != Some("local"));
    }
    Ok(SymbolDrawing {
        annotation_colors,
        annotation_alpha,
        display,
        pins,
        artwork: strokes,
        annotations,
    })
}

#[test]
fn semicircle_keeps_the_pen_path_open() {
    let arc = Node::parse("(arc (start -1 0) (mid 0 1) (end 1 0))").unwrap();
    let (pen, center) = three_point_arc(&arc).unwrap();
    assert_eq!(center, Point::new(0, 0));
    assert!(!pen.contains(&center));
    assert_eq!(pen.last(), Some(&Point::new(mm("1").unwrap(), 0)));
}
