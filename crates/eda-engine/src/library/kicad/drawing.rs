//! Shared reader for board and local construction geometry. Keep actual
//! field values and text anchors, including fields hidden in the source.
use super::{
    Node,
    geometry::{coord, drawing_arc, mm},
};
use anyhow::{Result, bail, ensure};
use eda_model::{Point, schematic::DrawingPath};

fn optional<'a>(n: &'a Node, key: &str) -> Result<Option<&'a str>> {
    n.children(key).next().map(|_| n.scalar(key)).transpose()
}

/// KiCad used bare flags before switching to (flag yes/no). Skip the
/// positional arguments, since a label can literally say "locked" or "hide".
fn flag(n: &Node, skip: usize, key: &str) -> Result<bool> {
    let count = n
        .items()
        .iter()
        .skip(skip)
        .filter(|v| matches!(v,Node::Atom(s) if s==key))
        .count();
    let field = optional(n, key)?;
    ensure!(count + usize::from(field.is_some()) <= 1, "Duplicate {key}");
    match field {
        Some("yes" | "true" | "1") => Ok(true),
        Some("no" | "false" | "0") => Ok(false),
        None => Ok(count == 1),
        Some(other) => bail!("Invalid {key} flag {other}"),
    }
}

pub(crate) fn read(parent: &Node, n: &Node, layer: &str) -> Result<DrawingPath> {
    let tag = n.atom(0)?;
    let skip = match tag {
        "fp_text" | "property" => 3,
        "gr_text" | "gr_text_box" | "fp_text_box" => 2,
        _ => 1,
    };
    let mut d = DrawingPath {
        layer: layer.into(),
        ..Default::default()
    };
    d.ink.locked = flag(n, skip, "locked")?;
    d.ink.hidden = flag(n, skip, "hide")?;
    for arg in n.items().iter().skip(skip) {
        if let Node::Atom(token) = arg {
            ensure!(
                matches!(token.as_str(), "hide" | "locked" | "unlocked"),
                "Unknown drawing flag {token}"
            );
        }
    }
    let kind = tag
        .strip_prefix("fp_")
        .or_else(|| tag.strip_prefix("gr_"))
        .unwrap_or(tag);
    if matches!(kind, "text" | "property" | "text_box") {
        let at = if n.children("at").next().is_some() {
            n.one("at")?
        } else {
            n.one("start")?
        };
        ensure!(matches!(at.items().len(), 3 | 4), "Invalid text anchor");
        d.points.push(coord(at)?);
        let angle = optional(n, "angle")?;
        ensure!(
            at.items().len() == 3 || angle.is_none(),
            "Conflicting text angles"
        );
        let deg = if at.items().len() == 4 {
            at.atom(3)?
        } else {
            angle.unwrap_or("0")
        }
        .parse::<f64>()?;
        ensure!(deg.is_finite(), "Invalid text angle");
        let mdeg = ((deg.rem_euclid(360.) * 1000.).round() as u32) % 360000;
        d.rotation = (mdeg / 1000) as u16;
        d.ink.millidegrees = (mdeg % 1000) as u16;
        let text = n.atom(skip - 1)?;
        d.text = Some(text.into());
        if (tag.starts_with("fp_") || tag == "property")
            && (text.contains("${") || text.contains("%V"))
        {
            for field in parent
                .children("property")
                .chain(parent.children("fp_text"))
            {
                let key = field.atom(1)?;
                if key.eq_ignore_ascii_case("reference") || key == "user" {
                    continue;
                }
                let name = key.to_ascii_uppercase();
                if text.to_ascii_uppercase().contains(&format!("${{{name}}}"))
                    || name == "VALUE" && text.contains("%V")
                {
                    d.variables.insert(name, field.atom(2)?.to_owned());
                }
            }
        }
        if tag == "property" || tag == "fp_text" && n.atom(1)? != "user" {
            d.ink.field = n.atom(1)?.into();
        }
        let effects = n.one("effects")?;
        d.ink.hidden |= flag(effects, 1, "hide")?;
        let font = effects.one("font")?;
        let size = font.one("size")?;
        ensure!(size.items().len() == 3, "Invalid font size");
        d.height = mm(size.atom(1)?)?;
        d.ink.font_width = mm(size.atom(2)?)?;
        d.width = optional(font, "thickness")?
            .map(mm)
            .transpose()?
            .filter(|w| *w != 0)
            .unwrap_or((d.height / 7).max(1));
        ensure!(
            d.width > 0 && d.height > 0 && d.ink.font_width > 0,
            "Invalid drawing font"
        );
        if effects.children("justify").next().is_some() {
            let j = effects.one("justify")?;
            for index in 1..j.items().len() {
                match j.atom(index)? {
                    "mirror" if !d.ink.mirror => d.ink.mirror = true,
                    "left" if d.ink.horizontal == 0 => d.ink.horizontal = -1,
                    "right" if d.ink.horizontal == 0 => d.ink.horizontal = 1,
                    "top" if d.ink.vertical == 0 => d.ink.vertical = 1,
                    "bottom" if d.ink.vertical == 0 => d.ink.vertical = -1,
                    arg => bail!("Invalid drawing justification {arg}"),
                }
            }
        }
        return Ok(d);
    }
    let raw = if n.children("stroke").next().is_some() {
        ensure!(n.children("width").next().is_none(), "Conflicting widths");
        let stroke = n.one("stroke")?;
        let pattern = stroke.scalar("type")?;
        match pattern {
            "solid" | "default" => (),
            "dash" | "dot" | "dash_dot" | "dash_dot_dot" => d.ink.pattern = pattern.into(),
            _ => bail!("Unknown drawing stroke {pattern}"),
        }
        stroke.scalar("width")?
    } else {
        n.scalar("width")?
    };
    d.width = mm(raw)?;
    d.filled = match optional(n, "fill")? {
        Some("yes" | "solid") => true,
        Some("no" | "none") | None => false,
        Some(other) => bail!("Unknown drawing fill {other}"),
    };
    ensure!(
        d.width > 0 || d.filled && raw.parse::<f64>()? == 0.,
        "Invalid drawing width"
    );
    let point = |key: &str| -> Result<Point> {
        let p = n.one(key)?;
        ensure!(p.items().len() == 3, "Invalid {key}");
        coord(p)
    };
    d.points = match kind {
        "line" => vec![point("start")?, point("end")?],
        "rect" => {
            let a = point("start")?;
            let b = point("end")?;
            vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a]
        }
        "arc" => {
            optional(n, "angle")?;
            drawing_arc(n)?
        }
        "circle" => {
            let c = point("center")?;
            let end = point("end")?;
            let r = ((c.x - end.x) as f64).hypot((c.y - end.y) as f64);
            let count = ((r / 393.).sqrt() * 2.3).ceil().clamp(64., 8192.) as usize;
            let count = count.next_multiple_of(4);
            (0..=count)
                .map(|i| {
                    let a = std::f64::consts::TAU * (i % count) as f64 / count as f64;
                    Point::new(
                        c.x + (r * a.cos()).round() as i64,
                        c.y + (r * a.sin()).round() as i64,
                    )
                })
                .collect()
        }
        "curve" | "poly" => {
            let mut pts = vec![];
            for p in &n.one("pts")?.items()[1..] {
                match p.atom(0)? {
                    "xy" => pts.push(coord(p)?),
                    "arc" => pts.extend(drawing_arc(p)?),
                    _ => bail!("Unknown polygon vertex"),
                }
            }
            ensure!(pts.len() >= 3, "Invalid drawing path");
            if kind == "curve" {
                let [a, b, c, d] = pts[..] else {
                    bail!("Expected four cubic control points")
                };
                let span = pts
                    .windows(2)
                    .map(|p| (p[0].x - p[1].x).abs() + (p[0].y - p[1].y).abs())
                    .max()
                    .unwrap();
                let count = ((2. * span as f64 / 393.).sqrt().ceil() as usize).clamp(32, 8192);
                (0..=count)
                    .map(|i| {
                        let t = i as f64 / count as f64;
                        let s = 1. - t;
                        let axis = |a: i64, b: i64, c: i64, d: i64| {
                            (s * s * s * a as f64
                                + 3. * s * s * t * b as f64
                                + 3. * s * t * t * c as f64
                                + t * t * t * d as f64)
                                .round() as i64
                        };
                        Point::new(axis(a.x, b.x, c.x, d.x), axis(a.y, b.y, c.y, d.y))
                    })
                    .collect()
            } else {
                if pts.first() != pts.last() {
                    pts.push(pts[0]);
                }
                pts
            }
        }
        _ => bail!("Unknown drawing {tag}"),
    };
    ensure!(
        d.points.windows(2).any(|p| p[0] != p[1]),
        "Degenerate {tag}"
    );
    Ok(d)
}
