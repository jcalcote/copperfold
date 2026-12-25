//! Overlay strings have a footprint-local template and an editable PCB instance.
use super::{
    Node,
    geometry::{coord, mm},
};
use anyhow::{Result, bail, ensure};
use eda_model::{
    captions::Caption,
    primitive::{Face, Kind, Primitive},
    schematic::TextAnchor,
};

pub(crate) const FONT: &str = "Overlay strings use Copperfold stroke glyphs. Compare letter shapes, spacing and board-edge clipping before fabrication.";

fn flag(node: &Node, tag: &str, inline: bool) -> Result<bool> {
    if node.children(tag).next().is_none() {
        return Ok(inline);
    }
    ensure!(!inline, "duplicate {tag}");
    match node.scalar(tag)? {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => bail!("invalid {tag} flag"),
    }
}

fn alignment(effects: &Node) -> Result<(TextAnchor, TextAnchor, bool)> {
    use TextAnchor::*;
    let (mut x, mut y, mut mirror) = (Center, Center, false);
    if effects.children("justify").next().is_some() {
        let j = effects.one("justify")?;
        ensure!(j.items().len() > 1, "empty justification");
        for index in 1..j.items().len() {
            match j.atom(index)? {
                "left" if x == Center => x = Start,
                "right" if x == Center => x = End,
                "top" if y == Center => y = Start,
                "bottom" if y == Center => y = End,
                "mirror" if !mirror => mirror = true,
                value => bail!("invalid or duplicate justification {value}"),
            }
        }
    }
    Ok((x, y, mirror))
}

pub(crate) fn caption_layer(n: &Node) -> bool {
    n.value("layer")
        .is_ok_and(|s| matches!(s, "F.SilkS" | "B.SilkS") || s.ends_with(".Cu"))
}
pub(crate) const COPPER: &str = "Copper strings use independent Stroke glyphs. Exact source copper is uncertain. Review possible added or lost metal in PCB Properties before plotting.";

// A traditional designator stores quarter turns. Keep an oblique reference
// on the ordinary editable caption path with the designator disabled.
pub(crate) fn reference_caption(n: &Node) -> Result<bool> {
    if n.value("layer")?.ends_with(".Cu") {
        return Ok(true);
    }
    let raw = optional(n, "at")?
        .and_then(|at| at.atom(3).ok())
        .unwrap_or("0");
    Ok(raw != "unlocked" && raw.parse::<f64>()? % 90. != 0.)
}

pub(crate) fn template(n: &Node, placement: Option<(f64, bool)>) -> Result<Option<Primitive>> {
    let field = match (n.atom(0)?, n.atom(1)?) {
        ("property", "Reference") | ("fp_text", "reference") => {
            if !reference_caption(n)? {
                return Ok(None);
            }
            "Reference"
        }
        ("fp_text", "value") => "Value",
        ("fp_text", "user") => "",
        ("property", key) => key,
        _ => bail!("Unknown footprint text type"),
    };
    let mut o = read_text(n, field, false, placement.is_some())?;
    if field == "Reference" {
        o.text = "${REFERENCE}".into();
    }
    let (parent, back) = placement.unwrap_or_default();
    o.set_text_angle(o.text_angle() - parent);
    if back {
        o.points[0].x = -o.points[0].x;
        crate::captions::reflect(&mut o);
    }
    Ok(Some(o))
}

/// Import the effective stroke for the single-line font. KiCad uses bold
/// to select the automatic pen only. Named fields start with the board
/// default pen unless the source explicitly selects automatic thickness.
fn pen(font: &Node, height: i64, advance: i64, custom: bool) -> Result<i64> {
    let bold = flag(font, "bold", false)?;
    let requested = if font.children("thickness").next().is_some() {
        mm(font.scalar("thickness")?)?
    } else if custom {
        59055
    } else {
        0
    };
    ensure!(
        requested >= 0 && height > 0 && advance > 0,
        "Invalid text dimensions"
    );
    let width = if requested > 0 {
        requested
    } else {
        let ratio = if bold { 5 } else { 8 };
        (advance + ratio / 2) / ratio
    };
    let width = width.min((height.min(advance) + 2) / 4);
    ensure!(
        width > 0 && width < height && width < advance,
        "Invalid text dimensions"
    );
    Ok(width)
}

fn optional<'a>(n: &'a Node, tag: &str) -> Result<Option<&'a Node>> {
    n.children(tag).next().map(|_| n.one(tag)).transpose()
}

/// The KiCad parser applies a different default character size once
/// an effects block starts, even if that block contains no font.
pub(crate) fn dimensions<'a>(
    n: &'a Node,
    custom: bool,
    issues: &mut Vec<&'a str>,
) -> Result<(i64, i64, i64)> {
    let Some(effects) = optional(n, "effects")? else {
        return Ok(if custom {
            (mm("1")?, mm("1")?, mm("0.15")?)
        } else {
            (mm("1.27")?, mm("1.27")?, mm("0.15875")?)
        });
    };
    for f in effects.items().iter().skip(1) {
        if !matches!(f.atom(0)?, "font" | "justify") {
            issues.push(f.atom(0)?)
        }
    }
    let default = mm("1.524")?;
    let Some(font) = optional(effects, "font")? else {
        return Ok((
            default,
            default,
            if custom { mm("0.15")? } else { default / 8 },
        ));
    };
    for f in font.items().iter().skip(1) {
        if !matches!(f.atom(0)?, "size" | "thickness" | "bold") {
            issues.push(f.atom(0)?)
        }
    }
    let (height, advance) = if let Some(size) = optional(font, "size")? {
        ensure!(size.items().len() == 3, "Invalid font size");
        (mm(size.atom(1)?)?, mm(size.atom(2)?)?)
    } else {
        (default, default)
    };
    Ok((height, advance, pen(font, height, advance, custom)?))
}

// Retain the decoded source record for inspection after source retirement.
// Quote data atoms so embedded whitespace cannot look like a new field.
fn describe(n: &Node) -> String {
    match n {
        Node::Atom(s) | Node::QuotedNet(s)
            if !s.is_empty()
                && s.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || "-_+.".contains(ch)) =>
        {
            s.clone()
        }
        Node::Atom(s) | Node::QuotedNet(s) => format!("{s:?}"),
        Node::List(items) => format!(
            "({})",
            items.iter().map(describe).collect::<Vec<_>>().join(" ")
        ),
    }
}

pub(crate) fn read(n: &Node, field: &str, free: bool) -> Result<Primitive> {
    read_text(n, field, free, false)
}
fn read_text(n: &Node, field: &str, free: bool, placed: bool) -> Result<Primitive> {
    let i = if free { 1 } else { 2 };
    let text = n.atom(i)?;
    let mut hidden = false;
    let mut locked = false;
    let mut issues = vec![];
    for item in n.items().iter().skip(i + 1) {
        match item {
            Node::Atom(a) if a == "hide" && !hidden => hidden = true,
            Node::Atom(a) if a == "locked" && !locked => locked = true,
            Node::List(_) => match item.atom(0)? {
                "at" | "uuid" | "tstamp" | "layer" | "effects" | "locked" | "hide" | "unlocked"
                | "id" => (),
                other => issues.push(other),
            },
            _ => bail!("Invalid overlay text attribute"),
        }
    }
    let (height, advance, width) = dimensions(n, !matches!(field, "" | "Value"), &mut issues)?;
    let (horizontal, vertical, mirror) = optional(n, "effects")?
        .map(alignment)
        .transpose()?
        .unwrap_or((TextAnchor::Center, TextAnchor::Center, false));
    let (position, rotation, inline) = if let Some(at) = optional(n, "at")? {
        let inline = at.items().len() > 3 && at.atom(at.items().len() - 1)? == "unlocked";
        let rotation = match at.items().len() - usize::from(inline) {
            3 => 0.,
            4 => {
                let deg = at.atom(3)?.parse::<f64>()?;
                let micro = (deg % 360.) * 1e6;
                ensure!(
                    deg.is_finite() && (placed || (micro.round() - micro).abs() < 1e-5),
                    "Invalid text angle"
                );
                deg
            }
            _ => bail!("Invalid overlay text angle"),
        };
        (coord(at)?, rotation, inline)
    } else {
        ensure!(n.atom(0)? == "property", "Missing overlay text position");
        (Default::default(), 0., false)
    };
    let layer = n.one("layer")?;
    if layer.items().len() > 2 {
        issues.push(layer.atom(2)?)
    }
    let face = match layer.atom(1)? {
        "B.SilkS" => Face::BottomOverlay,
        "F.SilkS" => Face::TopOverlay,
        "F.Cu" => Face::Top,
        "B.Cu" => Face::Bottom,
        s => {
            let Some(num) = s.strip_prefix("In").and_then(|s| s.strip_suffix(".Cu")) else {
                bail!("Unsupported text layer {s}")
            };
            let layer = num.parse::<u8>()?;
            ensure!(
                (1..=62).contains(&layer) && num == layer.to_string(),
                "Invalid copper layer"
            );
            Face::Inner(layer)
        }
    };
    let copper_source = if face.signal_layer().is_some() {
        Some(Box::new(eda_model::captions::CopperSource {
            face,
            record: describe(n),
            resolved: Err("Unplaced source".into()),
        }))
    } else {
        None
    };
    let width_nm = copper_source.as_ref().and_then(|_| {
        let raw = n
            .one("effects")
            .ok()?
            .one("font")
            .ok()?
            .scalar("thickness")
            .ok()?;
        eda_model::dimension::retained_nm(
            width,
            Some(eda_model::Microns::parse(raw, "mm")?.nm() as i64),
        )
    });
    let mut p = Primitive {
        width_nm,
        kind: Kind::Text,
        points: vec![position],
        width,
        height,
        face,
        mirror_x: mirror,
        locked: flag(n, "locked", locked)?,
        text: text.into(),
        caption: Some(Box::new(Caption {
            copper_source,
            field: field.into(),
            original: Some(text.into()),
            kicad: true,
            hidden: flag(n, "hide", hidden)?,
            upright: !free && !flag(n, "unlocked", inline)?,
            horizontal,
            vertical,
            advance,
            unsupported: (!issues.is_empty())
                .then(|| format!("Unsupported KiCad attributes ({})", issues.join(", "))),
            ..Default::default()
        })),
        ..Default::default()
    };
    p.set_text_angle(rotation);
    ensure!(p.valid(), "Invalid overlay geometry");
    Ok(p)
}

/// Non-overlay properties can drive overlay substitutions. Keep their values
/// with the owner as hidden parameters without copying any Fab ink.
pub(crate) fn sources(fp: &Node, labels: &mut Vec<Primitive>) -> Result<()> {
    if labels.is_empty() {
        return Ok(());
    }
    for n in fp.children("property") {
        let key = n.atom(1)?;
        if matches!(key, "Reference" | "ki_fp_filters") || caption_layer(n) {
            continue;
        }
        let text = n.atom(2)?;
        // Empty fields shadow same-name project variables too.
        labels.push(Primitive {
            kind: Kind::Text,
            face: Face::TopOverlay,
            points: vec![Default::default()],
            width: 39370,
            height: 393701,
            text: text.into(),
            caption: Some(Box::new(Caption {
                field: key.into(),
                original: Some(text.into()),
                hidden: true,
                kicad: true,
                ..Default::default()
            })),
            ..Default::default()
        })
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn omitted_effects_use_the_source_object_defaults() {
        for (head, field, free) in [
            ("gr_text", "", true),
            ("fp_text user", "", false),
            ("property Value", "Value", false),
        ] {
            let node = Node::parse(&format!("({head} Test(at 0 4)(layer F.SilkS))")).unwrap();
            let p = read(&node, field, free).unwrap();
            assert_eq!(
                (p.height, p.width),
                (mm("1.27").unwrap(), mm("0.15875").unwrap())
            );
        }
    }

    #[test]
    fn empty_effects_and_missing_property_placement() {
        for (field, effects, stroke) in [
            ("Value", "(effects)", "0.1905"),
            ("Note", "(effects)", "0.15"),
            ("Note", "(effects(font))", "0.15"),
            ("Note", "(effects(font(thickness 0.2)))", "0.2"),
        ] {
            let node =
                Node::parse(&format!("(property {field} Test(layer F.SilkS){effects})")).unwrap();
            let p = read(&node, field, false).unwrap();
            assert_eq!(p.points[0], Default::default());
            assert_eq!(
                (p.height, p.width),
                (mm("1.524").unwrap(), mm(stroke).unwrap())
            );
        }
    }

    #[test]
    fn mixer_bold_and_automatic_pens() {
        for (size, style, expected) in [
            ("2 2", "(thickness 0.3)(bold yes)", "0.3"),
            ("2 2", "(thickness 0.15)(bold yes)", "0.15"),
            ("2 2", "(thickness 0)(bold yes)", "0.4"),
            ("2 2", "(bold yes)", "0.4"),
            ("2 2", "(bold no)", "0.25"),
            ("2 1", "", "0.125"),
            ("1 4", "(thickness 0.85)", "0.25"),
        ] {
            let n = Node::parse(&format!(
                "(gr_text Test(at 0 0)(layer F.SilkS)(effects(font(size {size}){style})))"
            ))
            .unwrap();
            let p = read(&n, "", true).unwrap();
            assert!((p.width - mm(expected).unwrap()).abs() <= 1);
            assert!(p.caption.unwrap().unsupported.is_none());
        }
    }

    #[test]
    fn rejects_ambiguous_or_unsafe_overlay() {
        let input = "(fp_text user F (at 1 -2 0)(hide no)(layer B.SilkS)(effects(font(size 1 2)(thickness 0.1))(justify left)))";
        for (from, to) in [
            ("(effects", "(effects)(effects"),
            ("(font", "(font)(font"),
            ("(size", "(size 1 1)(size"),
            ("(at", "(at 0 0)(at"),
            ("left", "left right"),
            ("left", "top bottom"),
            ("left", "top top"),
            ("left", "mirror mirror"),
            ("left", "left)(justify top"),
            ("hide no", "hide yes)(hide no"),
            ("hide no", "hide maybe"),
            ("hide no", "hide yes no"),
            ("B.SilkS", "B.SilkS)(layer B.SilkS"),
            ("-2 0", "-2 45.0000001"),
            ("-2 0", "-2 NaN"),
            ("-2 0", "-2 90 0"),
            ("-2 0", "-2 (angle 0)"),
            ("-2 0", "-2 unlocked)(unlocked yes"),
            ("1 -2", "5455 -2"),
            ("1 -2", "1e99 0"),
            ("size 1 2", "size 0 2"),
            ("size 1 2", "size 1 2 3"),
            ("0.1", "-0.1"),
            ("0.1", "0.1)(bold maybe"),
            ("0.1", "0.1)(bold yes)(bold no"),
            ("0.1", "0.1 0.2"),
        ] {
            let node = Node::parse(&input.replace(from, to)).unwrap();
            assert!(template(&node, None).is_err(), "{to}")
        }
    }
}
