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
    let mut items = vec![];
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
