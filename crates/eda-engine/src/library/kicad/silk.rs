//! Fixed footprint overlay strings. Keep the local source alongside the plot geometry.
use super::{
    Node,
    geometry::{coord, mm, quarter},
    id,
};
use anyhow::{Result, bail, ensure};
use eda_model::{
    Point,
    schematic::{FixedLegendText, LegendLine, TextAnchor},
};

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

pub(super) fn import(
    node: &Node,
    owner: &str,
    placement: Option<(f64, bool)>,
    legend: &mut Vec<LegendLine>,
) -> Result<FixedLegendText> {
    let text = node.atom(2)?;
    ensure!(
        !text.is_empty()
            && text.len() <= 256
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " _-*.+/".contains(c)),
        "unsupported legend text or substitution {text}"
    );
    let mut hide = false;
    for item in node.items().iter().skip(3) {
        match item {
            Node::Atom(a) if a == "hide" && !hide => hide = true,
            Node::List(_)
                if matches!(
                    item.atom(0)?,
                    "layer" | "at" | "effects" | "uuid" | "tstamp" | "locked" | "hide" | "unlocked"
                ) => {}
            _ => bail!("unsupported or repeated legend text field"),
        }
    }
    let hidden = flag(node, "hide", hide)?;
    let effects = node.one("effects")?;
    for f in effects.items().iter().skip(1) {
        ensure!(
            matches!(f.atom(0)?, "font" | "justify"),
            "unsupported text effect"
        );
    }
    let (horizontal, vertical, mirror) = alignment(effects)?;
    let font = effects.one("font")?;
    for f in font.items().iter().skip(1) {
        ensure!(
            matches!(f.atom(0)?, "size" | "thickness"),
            "unsupported legend text font"
        );
    }
    let size = font.one("size")?;
    ensure!(size.items().len() == 3, "invalid font size");
    let (height, width) = (mm(size.atom(1)?)?, mm(size.atom(2)?)?);
    let thickness = mm(font.scalar("thickness")?)?;
    ensure!(
        thickness > 0 && width > thickness && height > thickness,
        "invalid legend text dimensions"
    );

    let at = node.one("at")?;
    let mut position = coord(at)?;
    let inline = at.items().len() > 3 && at.atom(at.items().len() - 1)? == "unlocked";
    let angle = match at.items().len() - usize::from(inline) {
        3 => 0,
        4 => quarter(at.atom(3)?)? as u16 * 90,
        _ => bail!("invalid footprint text placement"),
    };
    let display = if flag(node, "unlocked", inline)? {
        angle
    } else {
        angle % 180
    };
    // Inverting the placement gives M R(-parent) R(display).
    // Commute the parent reflection through the rotation by negating the angle.
    let (parent, back) = placement.unwrap_or_default();
    let parent = quarter(&parent.to_string())? as u16 * 90;
    let relative = (360 + display - parent) % 360;
    if back {
        position.x = -position.x;
    }
    let label = FixedLegendText {
        text: text.into(),
        position,
        rotation: if back {
            (360 - relative) % 360
        } else {
            relative
        },
        bottom: (node.scalar("layer")? == "B.SilkS") ^ back,
        mirrored: mirror ^ back,
        hidden,
        horizontal,
        vertical,
        width,
        height,
        thickness,
    };
    strokes(&label, owner, legend)?;
    Ok(label)
}

fn strokes(label: &FixedLegendText, owner: &str, legend: &mut Vec<LegendLine>) -> Result<()> {
    use TextAnchor::*;
    let advance = (label.width - label.thickness) as f64 / 4.75;
    let span = label.text.len() as f64 * 6. - 1.25;
    let left = match label.horizontal {
        Start => 0.,
        Center => span / 2.,
        End => span,
    };
    let top = match label.vertical {
        Start => 0.,
        Center => 3.,
        End => 6.,
    };
    let local = |x: f64, y: f64| {
        let delta = crate::geometry::rotate(
            Point::new(
                ((x - left) * advance).round() as i64,
                ((top - y) * (label.height - label.thickness) as f64 / 6.).round() as i64,
            ),
            label.rotation,
            label.mirrored,
        );
        Point::new(label.position.x + delta.x, label.position.y + delta.y)
    };
    let limit = i64::from(i32::MAX) - (label.thickness + 1) / 2;
    for p in [local(0., 0.), local(span, 6.)] {
        ensure!(
            p.x.abs() <= limit && p.y.abs() <= limit,
            "legend text exceeds library bounds"
        );
    }
    if label.hidden {
        return Ok(());
    }
    for (i, ch) in label.text.chars().enumerate().filter(|(_, c)| *c != ' ') {
        for (y, bits) in crate::legend::fixed_glyph(ch).into_iter().enumerate() {
            for x in 0..5 {
                if bits & (1 << (4 - x)) != 0 {
                    let start = (6 * i + x) as f64;
                    legend.push(LegendLine {
                        bottom: label.bottom,
                        id: id(owner, "legend", &legend.len().to_string()),
                        width: label.thickness,
                        vertices: vec![local(start, y as f64), local(start + 0.75, y as f64)],
                    });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(pose: &str, flags: &str, justify: &str) -> String {
        format!(
            "(fp_text user F (at 1 -2 {pose}) {flags} (layer B.SilkS) (effects(font(size 1 2)(thickness 0.1)){justify}))"
        )
    }

    #[test]
    fn absolute_asymmetric_strokes_survive_parent_normalization() {
        for (pose, flags, display) in [
            ("", "", 0),
            ("0", "", 0),
            ("180", "", 0),
            ("180", "(unlocked no)", 0),
            ("180", "(unlocked yes)", 180),
            ("180 unlocked", "", 180),
            ("unlocked", "", 0),
            ("90", "", 90),
            ("-90", "", 90),
            ("270", "", 90),
            ("-90 unlocked", "", 270),
            ("270", "(unlocked yes)", 270),
        ] {
            for parent in [0, 90, 180, 270] {
                for back in [true, false] {
                    for mirror in [true, false] {
                        let j = if mirror {
                            "(justify left bottom mirror)"
                        } else {
                            "(justify left bottom)"
                        };
                        let node = Node::parse(&label(pose, flags, j)).unwrap();
                        let mut lines = vec![];
                        let t =
                            import(&node, "part", Some((parent.into(), back)), &mut lines).unwrap();
                        assert_eq!(t.bottom, !back);
                        assert_eq!(t.mirrored, mirror ^ back);
                        let world = |p: Point| {
                            crate::geometry::rotate(
                                Point::new(p.x - t.position.x, p.y - t.position.y),
                                parent,
                                back,
                            )
                        };
                        let first = &lines[0].vertices;
                        let a = world(first[0]);
                        let b = world(first[1]);
                        let rise = mm("1").unwrap() - mm("0.1").unwrap();
                        assert_eq!(
                            a,
                            crate::geometry::rotate(Point::new(0, rise), display, false)
                        );
                        assert_eq!(
                            b,
                            crate::geometry::rotate(
                                Point::new(
                                    (0.75 * (mm("2").unwrap() - mm("0.1").unwrap()) as f64 / 4.75)
                                        .round() as i64,
                                    rise
                                ),
                                display,
                                mirror
                            )
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn nine_anchors_and_hidden_labels() {
        for (x, sx) in [("left", 1), ("", 0), ("right", -1)] {
            for (y, sy) in [("top", -1), ("", 0), ("bottom", 1)] {
                let j = if sx == 0 && sy == 0 {
                    String::new()
                } else {
                    format!("(justify {x} {y})")
                };
                for (flag, hidden) in [("(hide yes)", true), ("hide", true), ("(hide no)", false)] {
                    let mut lines = vec![];
                    let t = import(
                        &Node::parse(&label("", flag, &j)).unwrap(),
                        "part",
                        None,
                        &mut lines,
                    )
                    .unwrap();
                    assert_eq!((t.hidden, lines.is_empty()), (hidden, hidden));
                    if !hidden {
                        let points: Vec<_> = lines.iter().flat_map(|l| &l.vertices).collect();
                        let bounds = |axis: fn(&Point) -> i64| {
                            let mut v = points.iter().map(|p| axis(p)).collect::<Vec<_>>();
                            v.sort();
                            (v[0] + v[v.len() - 1] - 2 * axis(&t.position)) as f64
                        };
                        assert!(
                            (bounds(|p| p.x) - (sx * (t.width - t.thickness)) as f64).abs() <= 1.
                        );
                        assert!(
                            (bounds(|p| p.y) - (sy * (t.height - t.thickness)) as f64).abs() <= 1.
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rejects_ambiguous_or_unsafe_overlay() {
        let input = label("0", "(hide no)", "(justify left)");
        for (from, to) in [
            ("left", "left right"),
            ("left", "top bottom"),
            ("left", "top top"),
            ("left", "mirror mirror"),
            ("left", "left)(justify top"),
            ("hide no", "hide yes)(hide no"),
            ("hide no", "hide maybe"),
            ("hide no", "hide yes no"),
            ("hide no", "knockout yes"),
            ("B.SilkS", "B.SilkS knockout"),
            ("B.SilkS", "B.SilkS)(layer B.SilkS"),
            ("-2 0", "-2 45"),
            ("-2 0", "-2 NaN"),
            ("-2 0", "-2 90 0"),
            ("-2 0", "-2 (angle 0)"),
            ("-2 0", "-2 unlocked)(unlocked yes"),
            ("1 -2", "5454 -2"),
            ("1 -2", "1e99 0"),
            ("size 1 2", "size 0 2"),
            ("size 1 2", "size 1 2 3"),
            ("size 1 2", "size 1 2)(bold yes"),
            ("0.1", "0"),
            ("0.1", "1"),
            ("0.1", "0.1 0.2"),
            ("user F", "user ${REFERENCE}"),
            ("user F", "user Ω"),
        ] {
            let node = Node::parse(&input.replace(from, to)).unwrap();
            assert!(import(&node, "part", None, &mut vec![]).is_err(), "{to}");
        }
    }
}
