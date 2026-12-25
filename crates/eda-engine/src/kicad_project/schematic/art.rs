use super::*;
use eda_model::schematic::{DrawingKind::*, FillStyle, GraphicFill, PenStyle, SheetGraphic};

#[derive(Clone, Copy)]
pub(super) struct Defaults {
    width: f64,
    dash: [u32; 2],
}
impl Default for Defaults {
    fn default() -> Self {
        Self {
            width: 0.1524,
            dash: [11000, 4000],
        }
    }
}
impl Defaults {
    pub(super) fn project(path: &Path) -> Result<Self> {
        let settings = settings::read(path)?;
        let Some(d) = settings.pointer("/schematic/drawing") else {
            return Ok(Self::default());
        };
        let get = |name: &str, fallback: f64| -> Result<f64> {
            let Some(v) = d.get(name) else {
                return Ok(fallback);
            };
            v.as_f64()
                .with_context(|| format!("Invalid schematic drawing setting {name}"))
        };
        let width = get("default_line_thickness", 6.)? * 0.0254;
        let dash = get("dashed_lines_dash_length_ratio", 12.)? - 1.;
        let gap = get("dashed_lines_gap_length_ratio", 3.)? + 1.;
        ensure!(
            (0.0001..=100.).contains(&width)
                && (0.1..=1000.).contains(&dash)
                && (0.1..=1000.).contains(&gap),
            "Unsupported schematic line width or dash settings"
        );
        Ok(Self {
            width,
            dash: [dash, gap].map(|v| (v * 1000.).round() as u32),
        })
    }
}
pub(super) fn optional<'a>(n: &'a Node, key: &str) -> Result<Option<&'a Node>> {
    n.children(key).next().map(|_| n.one(key)).transpose()
}
fn fields(n: &Node, allowed: &[&str]) -> Result<()> {
    for child in &n.items()[1..] {
        let name = child.atom(0)?;
        ensure!(allowed.contains(&name), "Unsupported drawing field {name}");
    }
    Ok(())
}
pub(super) fn rgba(node: &Node) -> Result<Option<([u8; 3], u8)>> {
    let Some(c) = optional(node, "color")? else {
        return Ok(None);
    };
    ensure!(c.items().len() == 5, "Invalid drawing color");
    let rgb = [
        c.atom(1)?.parse()?,
        c.atom(2)?.parse()?,
        c.atom(3)?.parse()?,
    ];
    let a = c.atom(4)?.parse::<f64>()?;
    ensure!((0.0..=1.).contains(&a), "Invalid drawing opacity");
    Ok((rgb != [0; 3] || a != 0.).then_some((rgb, (a * 255.).round() as u8)))
}
pub(super) fn appearance(n: &Node, d: Defaults, old: bool) -> Result<SheetGraphic> {
    let tag = n.atom(0)?;
    let mut g = SheetGraphic {
        color: [0, 0, 194],
        ..Default::default()
    };
    let mut width = 0.;
    if let Some(s) = optional(n, "stroke")? {
        fields(s, &["width", "color", "type"])?;
        if optional(s, "width")?.is_some() {
            width = s.scalar("width")?.parse::<f64>()?;
        }
        let pen = if optional(s, "type")?.is_some() {
            s.scalar("type")?
        } else {
            "default"
        };
        g.style.pen = match pen {
            "default" if old && tag == "polyline" => PenStyle::Dash,
            "default" | "solid" => PenStyle::Solid,
            "dash" => PenStyle::Dash,
            "dot" => PenStyle::Dot,
            "dash_dot" => PenStyle::DashDot,
            "dash_dot_dot" => PenStyle::DashDotDot,
            _ => bail!("Unsupported stroke {pen}"),
        };
        if let Some((color, a)) = rgba(s)? {
            g.color = color;
            g.style.alpha = a;
        }
    }
    ensure!(
        width.is_finite() && width.abs() <= 100.,
        "Invalid drawing width"
    );
    g.style.border = width >= 0.;
    let nm = (if width <= 0. { d.width } else { width } * 1e6).round() as u32;
    g.width_um = nm / 1000;
    g.style.extra_nm = (nm % 1000) as u16;
    g.style.dash = d.dash;
    if let Some(f) = optional(n, "fill")? {
        fields(f, &["type", "color"])?;
        let explicit = rgba(f)?;
        let stroke = (g.color, g.style.alpha);
        let (style, (color, alpha)) = match f.scalar("type")? {
            "none" => (None, stroke),
            "outline" => (Some(FillStyle::Solid), stroke),
            "background" => (Some(FillStyle::Solid), ([255, 255, 194], 255)),
            "color" => (
                Some(FillStyle::Solid),
                explicit.unwrap_or(([0, 0, 194], 255)),
            ),
            "hatch" => (Some(FillStyle::Hatch), stroke),
            "reverse_hatch" => (Some(FillStyle::ReverseHatch), stroke),
            "cross_hatch" => (Some(FillStyle::CrossHatch), stroke),
            bad => bail!("Unsupported fill {bad}"),
        };
        g.style.fill = style.map(|style| GraphicFill {
            style,
            color,
            alpha,
        });
    }
    Ok(g)
}
pub(super) fn figure(n: &Node, d: Defaults, old: bool) -> Result<SheetGraphic> {
    let tag = n.atom(0)?;
    let mut g = appearance(n, d, old)?;
    let point = |p: &Node| -> Result<Point> {
        ensure!(p.items().len() == 3, "Expected two coordinates");
        xy(p)
    };
    let radius = || parse_length(n.scalar("radius")?, Unit::Millimeter).map_err(anyhow::Error::msg);
    match tag {
        "polyline" | "bezier" => {
            fields(n, &["pts", "stroke", "fill", "uuid"])?;
            let list = n.one("pts")?;
            fields(list, &["xy"])?;
            ensure!(
                (3..=SheetGraphic::MAX_POINTS + 1).contains(&list.items().len()),
                "Invalid number of drawing points"
            );
            let mut points = list.children("xy").map(point).collect::<Result<Vec<_>>>()?;
            g.set_points(&points);
            if tag == "bezier" {
                ensure!(points.len() == 4, "Cubic Bezier requires four points");
                g.kind = Bezier;
            } else if g.start == g.end && g.three_corners() {
                points.pop();
                g.set_points(&points);
                g.kind = Polygon;
            }
            g.collapsed = points.iter().all(|&p| p == g.start);
        }
        "rectangle" => {
            fields(n, &["start", "end", "radius", "stroke", "fill", "uuid"])?;
            g.start = point(n.one("start")?)?;
            g.end = point(n.one("end")?)?;
            g.kind = Rectangle;
            g.collapsed = g.start.x == g.end.x || g.start.y == g.end.y;
            if optional(n, "radius")?.is_some() {
                let r = radius()?;
                ensure!(r >= 0 && r <= g.max_corner(), "Invalid corner radius");
                if r > 0 {
                    g.kind = RoundRectangle;
                    g.corner_radius = Some(r);
                }
            }
        }
        "circle" => {
            fields(n, &["center", "radius", "stroke", "fill", "uuid"])?;
            g.kind = Circle;
            g.start = point(n.one("center")?)?;
            let r = radius()?;
            ensure!(r >= 0, "Negative radius");
            g.collapsed = r == 0;
            g.end = Point::new(
                g.start.x.checked_add(r).context("Radius overflow")?,
                g.start.y,
            );
        }
        "arc" => {
            fields(n, &["start", "mid", "end", "stroke", "fill", "uuid"])?;
            g.kind = Arc;
            g.start = point(n.one("start")?)?;
            g.controls.push(point(n.one("mid")?)?);
            g.end = point(n.one("end")?)?;
        }
        _ => unreachable!(),
    }
    ensure!(g.valid(), "Invalid drawing geometry or width");
    Ok(g)
}
pub(super) fn read(
    doc: &Node,
    d: Defaults,
    notices: &mut BTreeSet<String>,
) -> Result<Vec<SheetGraphic>> {
    let old =
        optional(doc, "version")?.is_some() && doc.scalar("version")?.parse::<u32>()? <= 20211123;
    let legacy =
        optional(doc, "version")?.is_some() && doc.scalar("version")?.parse::<u32>()? <= 20230121;
    let mut items = vec![];
    let mut budget = eda_model::schematic::ImageBudget::default();
    for (idx, n) in doc.children("image").enumerate() {
        items.push(picture(n, legacy).with_context(|| {
            format!(
                "Schematic image #{} {}",
                idx + 1,
                n.value("uuid").unwrap_or("")
            )
        })?);
        budget.include(items.last().unwrap())?;
    }
    items.reverse();
    for n in doc.items() {
        let Ok(tag @ ("polyline" | "bezier" | "arc" | "rectangle" | "circle")) = n.atom(0) else {
            continue;
        };
        let label = format!(
            "{tag} #{} {}",
            items.len() + 1,
            n.value("uuid").unwrap_or("")
        );
        let g = figure(n, d, old).with_context(|| format!("Schematic drawing {label}"))?;
        if g.collapsed {
            notices.insert(format!(
                "Collapsed {label} retained at its source coordinates."
            ));
        }
        if !g.style.border && g.style.fill.is_none() {
            notices.insert(format!(
                "{label} has no visible border or fill. Use Sheet text and drawings to edit."
            ));
        }
        items.push(g);
    }
    Ok(items)
}

pub(super) fn power(n: &Node, d: Defaults) -> Result<eda_model::schematic::PowerFigure> {
    let shape = figure(n, d, false)?;
    let line_override = optional(n, "stroke")?
        .map(rgba)
        .transpose()?
        .flatten()
        .is_some();
    let mode = n.children("fill").next().and_then(|f| f.value("type").ok());
    Ok(eda_model::schematic::PowerFigure {
        shape,
        line_override,
        fill_override: mode == Some("color"),
        background: mode == Some("background"),
    })
}

fn picture(n: &Node, legacy: bool) -> Result<SheetGraphic> {
    use eda_model::schematic::{GraphicStyle, MAX_IMAGE_DATA, SheetImage};
    fields(n, &["at", "scale", "uuid", "data"])?;
    let at = n.one("at")?;
    ensure!(at.items().len() == 3, "Expected image center");
    let c = xy(at)?;
    let raw = if optional(n, "scale")?.is_some() {
        n.scalar("scale")?
    } else {
        "1"
    };
    let scale = raw.parse::<f64>()?;
    ensure!(scale.is_finite() && scale >= 0., "Invalid image scale");
    let data = n.one("data")?;
    let mut encoded = String::new();
    for i in 1..data.items().len() {
        let part = data.atom(i)?;
        ensure!(
            encoded.len() + part.len() <= MAX_IMAGE_DATA,
            "Image too large"
        );
        encoded.push_str(part);
    }
    let (mut pic, ppi) = SheetImage::from_base64(&encoded)?;
    let dpi = if legacy { 300 } else { ppi };
    if optional(n, "uuid")?.is_some() {
        pic.id = n.scalar("uuid")?.parse()?;
    }
    pic.imported = Some((c, raw.into(), dpi));
    let unit = 10_000_000. / f64::from(dpi) * if scale == 0. { 1. } else { scale };
    let [w, h] = pic.pixels.map(|v| (f64::from(v) * unit).round() as i64);
    ensure!(
        w > 0
            && h > 0
            && w < 1 << 40
            && h < 1 << 40
            && c.x.unsigned_abs() < 1 << 40
            && c.y.unsigned_abs() < 1 << 40,
        "Invalid image extents"
    );
    let start = Point::new(c.x - w / 2, c.y - h / 2);
    let g = SheetGraphic {
        kind: Image,
        start,
        end: Point::new(start.x + w, start.y + h),
        width_um: 200,
        color: [34, 58, 107],
        style: GraphicStyle {
            border: false,
            ..Default::default()
        },
        image: Some(Box::new(pic)),
        ..Default::default()
    };
    ensure!(g.valid(), "Invalid image metadata or frame");
    Ok(g)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    #[test]
    fn images_retain_source_order_and_reject_incomplete_records() -> Result<()> {
        let data = STANDARD.encode(b"P6\n2 1\n255\n\xff\0\0\0\xff\0");
        let (a, b) = data.split_at(9);
        let first = format!(r#"(image(at 10 20)(scale 0)(data "{a}" {b}))"#);
        let second = format!("(image(at 12 20)(scale 2)(data {data}))");
        let parse = |body: &str| {
            read(
                &Node::parse(&format!("(kicad_sch(version 20250114){body})"))?,
                Defaults::default(),
                &mut BTreeSet::new(),
            )
        };
        let figures = parse(&format!("{first}{second}"))?;
        let top = figures[1].image.as_ref().unwrap();
        let bottom = figures[0].image.as_ref().unwrap();
        assert_ne!(top.id, bottom.id);
        assert_eq!(top.data, bottom.data);
        assert_eq!(top.imported.as_ref().unwrap().1, "0");
        assert_eq!(figures[1].end.x - figures[1].start.x, 66667);
        assert_eq!(figures[0].end.x - figures[0].start.x, 133333);
        for bad in [
            "(image(at 1 2))",
            "(image(at 1 2)(data broken))",
            &second.replace("scale 2", "scale 1e30"),
            &second.replace("scale 2", "scale -3"),
            &second.replace("at 12 20", "at 12 20)(at 5 5"),
        ] {
            assert!(parse(bad).unwrap_err().to_string().contains("image #1"));
        }
        Ok(())
    }
}
