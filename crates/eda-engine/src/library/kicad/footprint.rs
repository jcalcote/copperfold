use super::{
    Node,
    geometry::{coord, footprint_arc, mm},
    id,
};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    Footprint, FootprintPad, PadShape, Point,
    schematic::{CopperRegion, FootprintDetails, LegendLine, PlatedSlot, SymbolStroke},
};

// Timing pins use integer micrometres. Avoid rounding through native board units.
fn package_um(node: &Node) -> Result<Option<u32>> {
    if node.children("die_length").next().is_none() {
        return Ok(None);
    }
    let field = node.one("die_length")?;
    ensure!(field.items().len() == 2, "invalid die_length");
    let raw = field.atom(1)?;
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    let digits = whole.strip_prefix('+').unwrap_or(whole);
    ensure!(
        (!digits.is_empty() || !fraction.is_empty())
            && digits
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit()),
        "invalid die_length {raw}"
    );
    let fraction = fraction.trim_end_matches('0');
    ensure!(fraction.len() <= 3, "sub-micrometre die_length {raw}");
    let length = format!("{digits}{fraction:0<3}")
        .parse::<u32>()
        .context("die_length overflow")?;
    Ok(Some(length))
}

pub(crate) fn drop_settings(node: &Node) -> Result<std::collections::BTreeMap<String, String>> {
    let mut controls = std::collections::BTreeMap::new();
    if node.children("teardrops").next().is_some() {
        let n = node.one("teardrops")?;
        for item in n.items().iter().skip(1) {
            let key = item.atom(0)?;
            let val = n.scalar(key)?;
            match key {
                "enabled" | "allow_two_segments" | "prefer_zone_connections" | "curved_edges" => {
                    ensure!(matches!(val, "yes" | "no"), "Invalid teardrop {key}")
                }
                "best_length_ratio" | "best_width_ratio" | "max_length" | "max_width"
                | "filter_ratio" => {
                    let f = val.parse::<f64>()?;
                    ensure!(f.is_finite() && f >= 0., "Invalid teardrop {key}");
                }
                _ => bail!("Unknown teardrop setting {key}"),
            }
            controls.insert(key.into(), val.into());
        }
    }
    Ok(controls)
}
fn thermal_size(node: &Node, key: &str) -> Result<Option<i64>> {
    let v = margin(node, key)?;
    ensure!(
        v.is_none_or(|n| (1..=400_000_000).contains(&n)),
        "Invalid {key}"
    );
    Ok(v)
}
fn clearance(node: &Node) -> Result<Option<i64>> {
    let Some(value) = margin(node, "clearance")? else {
        return Ok(None);
    };
    let raw = node.value("clearance")?;
    // A positive sub-unit value must never turn into an explicit zero.
    let mantissa = raw.split(['e', 'E']).next().unwrap_or_default();
    ensure!(
        value > 0 || (value == 0 && !mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'))),
        "negative or unrepresentable clearance {raw}"
    );
    Ok(Some(value))
}

fn margin(node: &Node, name: &str) -> Result<Option<i64>> {
    if node.children(name).next().is_none() {
        return Ok(None);
    }
    let field = node.one(name)?;
    ensure!(field.items().len() == 2, "invalid {name}");
    Ok(Some(mm(field.atom(1)?)?))
}

pub(super) fn pad_angle(at: &Node) -> Result<&str> {
    ensure!(matches!(at.items().len(), 3 | 4), "invalid pad placement");
    let angle = if at.items().len() == 4 {
        at.atom(3)?
    } else {
        "0"
    };
    ensure!(angle.parse::<f64>()?.is_finite(), "invalid pad angle");
    Ok(angle)
}

fn pad_geometry(node: &Node) -> Result<(i64, i64, PadShape, Option<i64>)> {
    let at = node.one("at")?;
    let size = node.one("size")?;
    ensure!(size.items().len() == 3, "invalid pad size");
    let (width, height) = (mm(size.atom(1)?)?, mm(size.atom(2)?)?);
    pad_angle(at)?;
    let mut corner_radius = None;
    let shape = match node.atom(3)? {
        "custom" => match node.one("options")?.scalar("anchor")? {
            "rect" => PadShape::Rectangle,
            "circle" => PadShape::Circle,
            _ => bail!("Use a rect or circle custom anchor"),
        },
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
    ensure!(
        width > 0 && height > 0 && (shape != PadShape::Circle || width == height),
        "invalid pad dimensions"
    );
    Ok((width, height, shape, corner_radius))
}

fn stencil_pad(node: &Node) -> Result<eda_model::schematic::ProcessWindow> {
    ensure!(
        node.atom(1)?.is_empty() && node.atom(2)? == "smd",
        "numbered or drilled stencil pad"
    );
    for field in node.items().iter().skip(4) {
        ensure!(
            matches!(
                field.atom(0)?,
                "at" | "size" | "layers" | "roundrect_rratio" | "uuid" | "tstamp"
            ),
            "unsupported stencil pad field {}",
            field.atom(0)?
        );
    }
    let (width, height, shape, radius) = pad_geometry(node)?;
    let layers = node.one("layers")?;
    Ok(eda_model::schematic::ProcessWindow {
        rotation: eda_model::Angle::import(pad_angle(node.one("at")?)?.parse()?)
            .map_err(anyhow::Error::msg)?,
        mask: layers
            .items()
            .iter()
            .skip(1)
            .any(|l| matches!(l,Node::Atom(a) if a=="F.Mask")),
        paste: layers
            .items()
            .iter()
            .skip(1)
            .any(|l| matches!(l,Node::Atom(a) if a=="F.Paste")),
        position: coord(node.one("at")?)?,
        width,
        height,
        radius: match shape {
            PadShape::Obround | PadShape::Circle => width.min(height) / 2,
            _ => radius.unwrap_or(0),
        },
    })
}

fn slot_size(node: &Node) -> Result<Option<(i64, i64)>> {
    let Some(drill) = node.children("drill").next() else {
        return Ok(None);
    };
    if drill.atom(1)? != "oval" {
        return Ok(None);
    }
    ensure!(node.atom(2)? == "thru_hole", "unsupported slot type");
    let (w, h) = (mm(drill.atom(2)?)?, mm(drill.atom(3)?)?);
    ensure!(w > 0 && h > 0, "invalid slot");
    Ok(Some((w, h)))
}

fn copper_offset(node: &Node) -> Result<Point> {
    let Some(hole) = node.children("drill").next() else {
        return Ok(Point::default());
    };
    let n = if hole.atom(1)? == "oval" { 4 } else { 2 };
    if hole.items().len() == n {
        return Ok(Point::default());
    }
    ensure!(
        hole.items().len() == n + 1,
        "invalid drill or duplicate offset"
    );
    let offset = hole.one("offset")?;
    ensure!(
        offset.items().len() == 3,
        "expected X and Y in drill offset"
    );
    coord(offset)
}

fn polygon(node: &Node, owner: &str, kind: &str, index: usize) -> Result<SymbolStroke> {
    ensure!(silk_filled(node)?, "expected filled polygon");
    if let Some(stroke) = node.children("stroke").next() {
        ensure!(
            matches!(stroke.value("type")?, "solid" | "default"),
            "unsupported polygon stroke"
        );
    }
    let width = mm(node
        .value("width")
        .or_else(|_| node.one("stroke")?.value("width"))?)?;
    let mut vertices = node
        .one("pts")?
        .items()
        .iter()
        .skip(1)
        .map(|p| {
            ensure!(p.atom(0)? == "xy", "unsupported curved polygon");
            coord(p)
        })
        .collect::<Result<Vec<_>>>()?;
    if vertices.first() == vertices.last() {
        vertices.pop();
    }
    ensure!(
        width >= 0
            && (3..=2048).contains(&vertices.len())
            && crate::board_shape::valid_outline(&vertices),
        "invalid filled polygon"
    );
    Ok(SymbolStroke {
        ink: Default::default(),
        id: id(owner, kind, &index.to_string()),
        vertices,
        width,
        filled: true,
    })
}

fn custom_polygon(node: &Node, owner: &str, index: usize) -> Result<SymbolStroke> {
    for n in node.items().iter().skip(1) {
        let name = n.atom(0)?;
        ensure!(
            matches!(name, "pts" | "width" | "stroke" | "fill" | "uuid"),
            "Unsupported polygon field {name}"
        );
        node.one(name)?;
    }
    node.scalar("fill")?;
    let raw = if node.children("stroke").next().is_some() {
        let s = node.one("stroke")?;
        ensure!(
            s.items().len() == 3 && node.children("width").next().is_none(),
            "Use one stroke width"
        );
        s.scalar("type")?;
        s.scalar("width")?
    } else {
        node.scalar("width")?
    };
    let width = raw.parse::<f64>()?;
    ensure!(
        width == 0. || width > 0. && mm(raw)? > 0,
        "Use a representable nonnegative polygon width"
    );
    for n in node.one("pts")?.items().iter().skip(1) {
        ensure!(n.items().len() == 3, "Expected xy vertex");
    }
    polygon(node, owner, "copper", index)
}
fn pad(node: &Node, owner: &str, notices: &mut Vec<String>, bottom: bool) -> Result<FootprintPad> {
    let number = node.atom(1)?;
    if super::protection::land_policy(node)?.is_some() {
        notice(
            notices,
            "Layer-specific land selection belongs to the installed PCB pad. Unplaced library copies retain full nominal lands.",
        );
    }
    let source_tenting = super::protection::pad(node)?;
    if super::protection::split(node) {
        notice(notices, super::protection::SPLIT_NOTICE);
    }
    if source_tenting.is_some() {
        notice(
            notices,
            "KiCad pad tenting is retained for inspection only. Mask layers control openings.",
        );
    }
    let custom = node.atom(3)? == "custom";
    let policy = if custom {
        use eda_model::schematic::CustomClearance;
        let mut seen = std::collections::HashSet::new();
        for n in node.items().iter().skip(4) {
            let name = n.atom(0)?;
            ensure!(seen.insert(name), "Duplicate custom pad {name}");
        }
        ensure!(
            node.atom(2)? == "smd"
                && node
                    .one("layers")?
                    .items()
                    .iter()
                    .any(|l| matches!(l,Node::Atom(s) if s=="F.Cu"))
                && node.one("primitives")?.items().len() > 1
                && node.children("roundrect_rratio").next().is_none(),
            "Expected a custom surface pad with local front copper and filled polygons"
        );
        let options = node.one("options")?;
        for n in options.items().iter().skip(1) {
            ensure!(
                matches!(n.atom(0)?, "anchor" | "clearance"),
                "Unsupported custom option {}",
                n.atom(0)?
            );
        }
        let policy = if options.children("clearance").next().is_some() {
            options.scalar("clearance")?
        } else {
            ensure!(
                node.one("layers")?.items().len() == 2,
                "Missing clearance option. Select outline or convexhull"
            );
            notice(
                notices,
                "Legacy copper-only custom pad without a clearance option uses outline.",
            );
            "outline"
        };
        Some(match policy {
            "outline" => CustomClearance::Outline,
            "convexhull" => {
                notice(
                    notices,
                    "Custom pad convexhull applies to zone clearances. Contact checks use the actual copper outline.",
                );
                CustomClearance::ConvexHull
            }
            _ => bail!("Invalid custom clearance {policy}. Choose outline or convexhull"),
        })
    } else {
        None
    };
    let mut function = None;
    for n in node.items().iter().skip(4) {
        let tag = n.atom(0)?;
        if custom && matches!(tag, "primitives" | "options") {
            continue;
        }
        if tag == "property" && matches!(n.atom(1)?, "pad_prop_bga" | "pad_prop_heatsink") {
            use eda_model::schematic::PadFunction;
            ensure!(
                function.is_none() && n.items().len() == 2,
                "Ambiguous pad property on {number}"
            );
            function = Some(if n.atom(1)? == "pad_prop_bga" {
                ensure!(
                    node.atom(2)? == "smd",
                    "Pad {number}: BGA requires an SMD pad. Remove BGA or convert to SMD and retry"
                );
                PadFunction::Bga
            } else {
                PadFunction::Heatsink
            });
            notice(
                notices,
                &format!(
                    "{} retained. {} Native clearance and courtyard checks still apply.",
                    n.atom(1)?,
                    if custom {
                        "Custom regions have no X2 flash classification."
                    } else {
                        "Enable Gerber X2 for copper flash classification."
                    }
                ),
            );
            continue;
        }
        if tag == "teardrops" {
            if n.value("enabled").ok() != Some("no") {
                notice(
                    notices,
                    "KiCad teardrop parameters retained for review. Attached contours retire on host changes. Add uses native straight taper settings. Inspect before fabrication.",
                );
            }
            continue;
        }
        if matches!(
            tag,
            "remove_unused_layers" | "keep_end_layers" | "zone_layer_connections"
        ) {
            continue;
        }
        ensure!(
            matches!(
                tag,
                "at" | "size"
                    | "tenting"
                    | "padstack"
                    | "layers"
                    | "drill"
                    | "roundrect_rratio"
                    | "solder_mask_margin"
                    | "solder_paste_margin"
                    | "zone_connect"
                    | "thermal_bridge_angle"
                    | "thermal_gap"
                    | "thermal_bridge_width"
                    | "thermal_width"
                    | "die_length"
                    | "clearance"
                    | "uuid"
                    | "tstamp"
            ),
            "unsupported pad feature {tag}"
        );
    }
    let (width, height, shape, corner_radius) = pad_geometry(node)?;
    let at = node.one("at")?;
    let layers = node.one("layers")?;
    let mut names: Vec<_> = (1..layers.items().len())
        .map(|i| layers.atom(i))
        .collect::<Result<_>>()?;
    names.sort();
    ensure!(
        !names.windows(2).any(|w| w[0] == w[1]),
        "Duplicate pad layer"
    );
    let mask_side = match names.as_slice() {
        ["*.Cu", "F.Mask"] => Some(false),
        ["*.Cu", "B.Mask"] => Some(true),
        _ => None,
    };
    let front_stencil = names == ["*.Cu", "*.Mask", "F.Paste"];
    let (layer_mask, drill) = match node.atom(2)? {
        "smd" | "connect"
            if names.contains(&"B.Cu")
                && names
                    .iter()
                    .all(|l| matches!(*l, "B.Cu" | "B.Mask" | "B.Paste"))
                && node.children("drill").next().is_none() =>
        {
            (2, 0)
        }
        "smd" | "connect"
            if names.contains(&"F.Cu")
                && names
                    .iter()
                    .all(|l| matches!(*l, "F.Cu" | "F.Mask" | "F.Paste"))
                && node.children("drill").next().is_none() =>
        {
            (1, 0)
        }
        "thru_hole"
            if names == ["*.Cu", "*.Mask"]
                || names == ["*.Cu"]
                || names == ["*.Cu", "B.Mask", "F.Mask"]
                || mask_side.is_some()
                || front_stencil =>
        {
            let hole = node.one("drill")?;
            let d = if let Some((w, h)) = slot_size(node)? {
                w.min(h)
            } else {
                mm(hole.atom(1)?)?
            };
            ensure!(d > 0, "invalid drill");
            (3, d)
        }
        _ => bail!("unsupported pad type or layers {names:?}"),
    };
    use eda_model::schematic::{Aperture, PadProcess};
    let mask = names.contains(&"F.Mask") || names.contains(&"B.Mask");
    let paste = names.contains(&"F.Paste") || names.contains(&"B.Paste");
    let process = (front_stencil || names == ["*.Cu"] || (drill == 0 && !(mask && paste)))
        .then_some({
            PadProcess {
                mask: if front_stencil || mask {
                    Aperture::Land
                } else {
                    Aperture::Closed
                },
                paste: if paste {
                    Aperture::Land
                } else {
                    Aperture::Closed
                },
            }
        });
    let zone_connect = node
        .children("zone_connect")
        .next()
        .map(|_| {
            node.scalar("zone_connect")?
                .parse::<u16>()
                .map_err(anyhow::Error::from)
        })
        .transpose()?;
    ensure!(
        zone_connect.is_none_or(|z| z <= 3),
        "invalid zone connection"
    );
    // placed_part already reduced the land's absolute rotation into the
    // footprint frame. KiCad adds the spoke offset in board coordinates,
    // so undo the reflection on that offset too. Native fills transform the
    // resulting local direction once, including after a move or flip.
    let local = pad_angle(at)?.parse::<f64>()?.rem_euclid(360.);
    let explicit = node.children("thermal_bridge_angle").next().is_some();
    let offset = if explicit {
        let a = node.scalar("thermal_bridge_angle")?.parse::<f64>()?;
        ensure!(a.is_finite(), "invalid thermal angle");
        a.rem_euclid(360.)
    } else if shape == PadShape::Circle {
        45.
    } else {
        0.
    };
    let thermal_angle = (explicit || local != 0. || (bottom && offset != 0.)).then(|| {
        (local + if bottom { -offset } else { offset })
            .rem_euclid(360.)
            .to_string()
    });
    if zone_connect.is_some() || explicit {
        notice(
            notices,
            "Pad connection overrides apply to solid pours. Review the regenerated thermal spoke angles.",
        );
    }
    let clearance = clearance(node)?;
    ensure!(clearance.is_none_or(|c| c >= 0), "negative pad clearance");
    let rotation = (local * 1e6).round();
    ensure!(
        (rotation - local * 1e6).abs() < 1e-5,
        "pad angle requires more than six decimal places"
    );
    Ok(FootprintPad {
        zone_rules: eda_model::schematic::LandRules {
            teardrops: drop_settings(node)?,
            gap: thermal_size(node, "thermal_gap")?,
            width: {
                let modern = thermal_size(node, "thermal_bridge_width")?;
                let legacy = thermal_size(node, "thermal_width")?;
                ensure!(
                    modern.is_none() || legacy.is_none(),
                    "Ambiguous thermal width"
                );
                modern.or(legacy)
            },
        },
        custom: policy,
        source_tenting,
        mask_side,
        frame: eda_model::schematic::PadFrame {
            function,
            max_error_nm: None,
            reverse_joins: custom && bottom,
            rotation: rotation as u32 % 360_000_000,
            offset: copper_offset(node)?,
            hole_rotation: 0,
        },
        package_um: package_um(node)?,
        clearance,
        paste_expansion: margin(node, "solder_paste_margin")?,
        zone_connect,
        thermal_angle,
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
        mask_expansion: margin(node, "solder_mask_margin")?,
    })
}

fn notice(notices: &mut Vec<String>, message: &str) {
    if !notices.iter().any(|n| n == message) {
        notices.push(message.into());
    }
}
fn silk_filled(node: &Node) -> Result<bool> {
    match node
        .children("fill")
        .next()
        .map(|f| f.atom(1))
        .transpose()?
    {
        None | Some("none" | "no") => Ok(false),
        Some("solid" | "yes") => Ok(true),
        Some(fill) => bail!("unsupported silkscreen fill {fill}"),
    }
}
fn custom_paste(node: &Node, owner: &str, paths: &mut Vec<SymbolStroke>) -> Result<()> {
    ensure!(
        node.atom(1)?.is_empty() && node.atom(2)? == "smd",
        "numbered custom paste aperture"
    );
    for f in node.items().iter().skip(4) {
        ensure!(
            matches!(
                f.atom(0)?,
                "at" | "size"
                    | "layers"
                    | "options"
                    | "primitives"
                    | "zone_connect"
                    | "thermal_bridge_angle"
                    | "uuid"
                    | "tstamp"
            ),
            "unsupported custom paste field {}",
            f.atom(0)?
        );
    }
    let at = node.one("at")?;
    let offset = coord(at)?;
    let rotation =
        eda_model::Angle::import(at.atom(3).unwrap_or("0").parse()?).map_err(anyhow::Error::msg)?;
    let make = |paths: &mut Vec<SymbolStroke>,
                mut vertices: Vec<Point>,
                width: i64,
                filled: bool|
     -> Result<()> {
        if filled && vertices.first() == vertices.last() {
            vertices.pop();
        }
        ensure!(
            width >= 0 && (filled || width > 0),
            "invalid paste primitive width"
        );
        if filled {
            ensure!(
                vertices.len() <= 2048 && crate::board_shape::valid_outline(&vertices),
                "invalid paste polygon"
            );
        }
        for p in &mut vertices {
            let delta = crate::geometry::rotate(*p, rotation, false);
            *p = Point::new(offset.x + delta.x, offset.y + delta.y);
        }
        paths.push(SymbolStroke {
            ink: Default::default(),
            id: id(owner, "paste-path", &paths.len().to_string()),
            vertices,
            width,
            filled,
        });
        Ok(())
    };
    let size = node.one("size")?;
    let (w, h) = (mm(size.atom(1)?)?, mm(size.atom(2)?)?);
    ensure!(w > 0 && h > 0, "empty custom paste anchor");
    match node.one("options")?.value("anchor")? {
        "rect" => make(
            paths,
            vec![
                Point::new(-w / 2, -h / 2),
                Point::new(w - w / 2, -h / 2),
                Point::new(w - w / 2, h - h / 2),
                Point::new(-w / 2, h - h / 2),
            ],
            0,
            true,
        )?,
        "circle" if w == h => make(paths, vec![Point::default(); 2], w, false)?,
        a => bail!("unsupported paste anchor {a}"),
    }
    for primitive in node.one("primitives")?.items().iter().skip(1) {
        ensure!(
            primitive.atom(0)? == "gr_poly",
            "unsupported custom paste primitive {}",
            primitive.atom(0)?
        );
        let pts = primitive
            .one("pts")?
            .items()
            .iter()
            .skip(1)
            .map(|p| {
                ensure!(p.atom(0)? == "xy", "unsupported paste vertex");
                coord(p)
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            silk_filled(primitive)?,
            "unsupported unfilled custom paste polygon"
        );
        make(paths, pts, mm(primitive.value("width")?)?, true)?;
    }
    Ok(())
}

fn keepout(zone: &Node) -> Result<eda_model::schematic::FootprintKeepout> {
    let restriction = zone
        .one("keepout")
        .context("copper fill zones are unsupported")?;
    let blocked = |name| -> Result<bool> {
        match restriction.value(name)? {
            "allowed" => Ok(false),
            "not_allowed" => Ok(true),
            _ => bail!("unknown keepout restriction for {name}"),
        }
    };
    for field in restriction.items().iter().skip(1) {
        ensure!(
            matches!(
                field.atom(0)?,
                "tracks" | "vias" | "pads" | "copperpour" | "footprints"
            ),
            "unsupported keepout restriction"
        );
    }
    if let Some(placement) = zone.children("placement").next() {
        ensure!(
            placement.value("enabled")? == "no",
            "placement rule zones are unsupported"
        );
    }
    let layers = zone.one("layers").or_else(|_| zone.one("layer"))?;
    let mut bits = 0;
    for i in 1..layers.items().len() {
        match layers.atom(i)? {
            "F.Cu" => bits |= 1,
            "B.Cu" => bits |= 2,
            "*.Cu" => bits = 3,
            l if l
                .strip_prefix("In")
                .and_then(|s| s.strip_suffix(".Cu"))
                .is_some_and(|s| s.parse::<u8>().is_ok_and(|n| (1..=30).contains(&n))) => {}
            l => bail!("unsupported keepout layer {l}"),
        }
    }
    ensure!(bits != 0, "keepout is outside the two supported layers");
    let mut polygon = zone
        .one("polygon")?
        .one("pts")?
        .items()
        .iter()
        .skip(1)
        .map(|p| {
            ensure!(p.atom(0)? == "xy", "unsupported curved keepout edge");
            coord(p)
        })
        .collect::<Result<Vec<_>>>()?;
    if polygon.len() > 1 && polygon.first() == polygon.last() {
        polygon.pop();
    }
    ensure!(
        polygon.len() <= 2048 && crate::board_shape::valid_outline(&polygon),
        "invalid keepout polygon"
    );
    Ok(eda_model::schematic::FootprintKeepout {
        polygon,
        layers: bits,
        tracks: blocked("tracks")?,
        vias: blocked("vias")?,
        pads: blocked("pads")?,
        pours: blocked("copperpour")?,
        footprints: blocked("footprints")?,
    })
}

fn units(list: &Node) -> Result<Vec<eda_model::schematic::FootprintUnit>> {
    list.items()[1..]
        .iter()
        .map(|unit| {
            ensure!(
                unit.atom(0)? == "unit" && unit.items().len() == 3,
                "Expected a footprint unit with one name and one pins list"
            );
            let pins = unit.one("pins")?;
            Ok(eda_model::schematic::FootprintUnit {
                name: unit.scalar("name")?.into(),
                pins: (1..pins.items().len())
                    .map(|i| pins.atom(i).map(str::to_owned))
                    .collect::<Result<_>>()?,
            })
        })
        .collect()
}

pub(super) fn footprint(
    fp: &Node,
    owner: &str,
    notices: &mut Vec<String>,
    mounting_hole: bool,
    placement: Option<(f64, bool)>,
) -> Result<Footprint> {
    let mut details = FootprintDetails {
        kicad_id: Some(fp.atom(1)?.into()),
        mounting_hole,
        ..Default::default()
    };
    let flags = super::footprint_attrs(fp)?;
    details.allow_soldermask_bridges = flags.contains("allow_soldermask_bridges");
    details.exclude_from_bom = flags.contains("exclude_from_bom");
    if fp.children("zone_connect").next().is_some() {
        let z = fp.scalar("zone_connect")?.parse::<u16>()?;
        ensure!(z <= 3, "Invalid footprint zone connection");
        details.zone_connect = Some(z);
        notice(
            notices,
            "Footprint zone connection retained. Review generated connections after import.",
        );
    }
    let mut pads = vec![];
    let mut legend = vec![];
    let mut process_windows = vec![];
    let mut mask_artwork = Vec::new();
    let mut paste_artwork = Vec::new();
    let mut keepouts = Vec::new();
    let mut holes = Vec::new();
    ensure!(fp.value("layer")? == "F.Cu", "unsupported footprint side");
    if mounting_hole {
        for circle in fp.children("fp_circle") {
            let stroke = circle.one("stroke")?;
            let center = circle.one("center")?;
            let end = circle.one("end")?;
            circle.scalar("layer")?;
            ensure!(
                center.items().len() == 3
                    && end.items().len() == 3
                    && coord(center)? != coord(end)?
                    && circle.children("width").next().is_none()
                    && matches!(stroke.scalar("type")?, "default" | "solid")
                    && mm(stroke.scalar("width")?)? > 0
                    && matches!(circle.scalar("fill")?, "none" | "no"),
                "expected a nonempty unfilled circle with a solid stroke"
            );
        }
    }
    let local_clearance = clearance(fp)?;
    let version = fp
        .value("version")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| *v >= 10000000);
    let paste_margin = margin(fp, "solder_paste_margin")?;
    let mut occurrences = std::collections::HashMap::<String, usize>::new();
    // Through 20240201 zero meant "inherit" at both override levels.
    // Later formats can explicitly cancel a nonzero board or package margin.
    let specified = |value: &i64| *value != 0 || version.is_some_and(|v| v > 20240201);
    let mask_margin = margin(fp, "solder_mask_margin")?.filter(specified);
    for node in fp.items().iter().skip(2) {
        let tag = node.atom(0)?;
        // Validate before dispatch, including malformed layers beginning with F.Paste.
        if tag.starts_with("fp_") {
            node.scalar("layer")
                .with_context(|| format!("Invalid {tag} layer"))?;
            ensure!(
                node.children("layers").next().is_none(),
                "Unexpected {tag} layers"
            );
        }
        match tag {
            "dimension" => details.dimensions.push(
                crate::kicad_project::marks::read(node).context("Invalid footprint dimension")?,
            ),
            "sheetname" | "sheetfile" => notice(
                notices,
                "KiCad source sheet metadata is omitted from the library footprint.",
            ),
            "property" if node.atom(1)? == "ki_fp_filters" && node.items().len() == 3 => (),
            _ if (tag.starts_with("fp_") || tag == "property")
                && node.value("layer").is_ok_and(crate::drawings::supported) =>
            {
                if tag == "property" && node.children("at").next().is_none() {
                    continue;
                }
                let layer = node.scalar("layer")?;
                let mut d = super::drawing::read(fp, node, layer)
                    .with_context(|| format!("Invalid {tag} on {layer}"))?;
                if d.ink.field.eq_ignore_ascii_case("reference") {
                    d.text = Some("${REFERENCE}".into());
                }
                details.drawings.push(d)
            }
            "property" | "fp_text" if super::silk::caption_layer(node) => {
                if let Some(label) = super::silk::template(node, placement).with_context(|| {
                    format!("Invalid {tag} {:?} on overlay", node.atom(2).unwrap_or("?"))
                })? {
                    notice(
                        notices,
                        if label.copper_text() {
                            super::silk::COPPER
                        } else {
                            super::silk::FONT
                        },
                    );
                    details.captions.push(label);
                }
            }
            "property" if node.children("hide").any(|h| h.atom(1).ok() == Some("yes")) => (),
            "embedded_fonts" if node.atom(1)? == "no" => (),
            "duplicate_pad_numbers_are_jumpers" | "jumper_pad_groups" => {
                let spec = super::connections(fp, "pad")?;
                details.duplicate_pad_numbers_are_jumpers = spec.duplicates;
                details.jumper_pad_groups = spec.groups;
            }
            "units" => {
                details.units = Some(units(fp.one("units")?).context("Check footprint units")?)
            }
            "pad"
                if node.atom(3)? == "custom"
                    && node.one("layers")?.items().len() == 2
                    && matches!(node.value("layers")?, "F.Mask" | "F.Paste") =>
            {
                if node.value("layers")? == "F.Mask" {
                    custom_paste(node, &format!("{owner}/mask"), &mut mask_artwork)?;
                } else {
                    custom_paste(node, owner, &mut paste_artwork)?;
                }
            }
            "fp_arc" if node.value("layer")? == "F.Paste" => {
                let width = mm(node.one("stroke")?.value("width")?)?;
                ensure!(width > 0, "invalid paste arc width");
                paste_artwork.push(SymbolStroke {
                    ink: Default::default(),
                    id: id(owner, "paste-path", &paste_artwork.len().to_string()),
                    vertices: footprint_arc(node)?,
                    width,
                    filled: false,
                });
            }
            "pad"
                if node.atom(2)? == "smd"
                    && node
                        .one("layers")?
                        .items()
                        .iter()
                        .skip(1)
                        .all(|l| matches!(l,Node::Atom(s) if s=="F.Mask" || s=="F.Paste")) =>
            {
                process_windows.push(stencil_pad(node)?)
            }
            "pad" if node.atom(2)? == "np_thru_hole" => {
                ensure!(
                    node.atom(1)?.is_empty() && node.atom(3)? == "circle",
                    "unsupported nonplated pad shape or number"
                );
                for field in node.items().iter().skip(4) {
                    ensure!(
                        matches!(
                            field.atom(0)?,
                            "at" | "size"
                                | "layers"
                                | "drill"
                                | "uuid"
                                | "tstamp"
                                | "clearance"
                                | "solder_mask_margin"
                                | "solder_paste_margin"
                                | "tenting"
                                | "padstack"
                        ),
                        "unsupported nonplated hole field {}",
                        field.atom(0)?
                    );
                }
                let at = node.one("at")?;
                pad_angle(at)?;
                let bore = node.one("drill")?;
                ensure!(bore.items().len() == 2, "slotted or offset nonplated drill");
                let diameter = mm(bore.atom(1)?)?;
                let size = node.one("size")?;
                ensure!(
                    diameter > 0
                        && size.items().len() == 3
                        && diameter == mm(size.atom(1)?)?
                        && diameter == mm(size.atom(2)?)?,
                    "nonplated hole has additional land geometry"
                );
                let layers = node.one("layers")?;
                let mut source_tenting = super::protection::pad(node)?;
                if let Some(flags) = &mut source_tenting {
                    if placement.is_some_and(|(_, bottom)| bottom) {
                        flags.reverse();
                    }
                    notice(
                        notices,
                        "Nonplated hole tenting retained for inspection. Mask layers control openings.",
                    );
                }
                let mut films = eda_model::schematic::HoleFilms {
                    source_tenting,
                    mask: [false; 2],
                    ..Default::default()
                };
                let mut copper = false;
                ensure!(layers.items().len() > 1, "Missing nonplated pad layers");
                for i in 1..layers.items().len() {
                    match layers.atom(i)? {
                        "*.Cu" | "F&B.Cu" if !copper => copper = true,
                        "*.Mask" if films.mask == [false; 2] => films.mask = [true; 2],
                        "F.Mask" if !films.mask[0] => films.mask[0] = true,
                        "B.Mask" if !films.mask[1] => films.mask[1] = true,
                        "F.Paste" if !films.paste[0] => films.paste[0] = true,
                        "B.Paste" if !films.paste[1] => films.paste[1] = true,
                        bad => bail!("Unsupported or duplicate nonplated layer {bad}"),
                    }
                }
                if films.paste.contains(&true) {
                    films.paste_expansion = margin(node, "solder_paste_margin")?
                        .filter(specified)
                        .or(paste_margin);
                    ensure!(
                        (1..=i64::from(i32::MAX))
                            .contains(&(diameter + 2 * films.paste_expansion.unwrap_or_default())),
                        "Check nonplated paste opening"
                    );
                    notice(
                        notices,
                        "Stencil opening on a nonplated hole. Check the paste film before manufacturing.",
                    );
                }
                let mask_expansion = margin(node, "solder_mask_margin")?
                    .filter(specified)
                    .or(mask_margin);
                // mm() limits each operand to a signed 32-bit dimension.
                let opening = diameter + 2 * mask_expansion.unwrap_or_default();
                ensure!(
                    (1..=i64::from(i32::MAX)).contains(&opening),
                    "nonplated hole solder_mask_margin closes the opening or exceeds the library size limit"
                );
                let clearance = match clearance(node)? {
                    Some(0) if version.is_none_or(|v| v < 20241229) => {
                        if version.is_none() && local_clearance.unwrap_or_default() > 0 {
                            notice(
                                notices,
                                "Unknown KiCad version. Explicit zero nonplated hole clearance conservatively inherits footprint clearance.",
                            );
                        }
                        local_clearance
                    }
                    v => v.or(local_clearance),
                };
                if clearance.unwrap_or_default() > 0 {
                    notice(
                        notices,
                        "Nonplated hole clearance uses the larger of the local minimum and native drill-to-copper rule on all copper layers.",
                    );
                }
                holes.push(eda_model::schematic::FootprintHole {
                    films,
                    clearance,
                    position: coord(at)?,
                    diameter,
                    mask_expansion,
                });
            }
            "pad" => {
                let reference = super::property(fp, "Reference").unwrap_or(fp.atom(1)?);
                let mut land = pad(
                    node,
                    owner,
                    notices,
                    placement.is_some_and(|(_, bottom)| bottom),
                )
                .map_err(|e| {
                    anyhow::anyhow!("{reference} pad {} · {e:#}", node.atom(1).unwrap_or("?"))
                })?;
                land.clearance = land
                    .clearance
                    .filter(|c| *c != 0 || version.is_some_and(|v| v >= 20241229))
                    .or(local_clearance);
                if land.custom.is_some()
                    && node.one("layers")?.items().len() == 2
                    && node
                        .one("primitives")?
                        .children("gr_poly")
                        .all(|p| p.scalar("width").is_ok_and(|w| w == "0"))
                {
                    land.frame.reverse_joins = false;
                }
                if land.custom.is_some() {
                    land.mask_expansion = land.mask_expansion.or(mask_margin);
                    land.paste_expansion = land.paste_expansion.or(paste_margin);
                } else {
                    land.mask_expansion = land.mask_expansion.filter(specified).or(mask_margin);
                    land.paste_expansion = land
                        .paste_expansion
                        .filter(|v| *v != 0)
                        .or(paste_margin.filter(|v| *v != 0));
                }
                let occurrence = occurrences.entry(land.number.clone()).or_default();
                if *occurrence > 0 {
                    land.id = id(
                        owner,
                        "repeated-pad",
                        &format!("{}:{}", land.number, occurrence),
                    );
                }
                *occurrence += 1;
                let slot = slot_size(node)?.map(|(width, height)| PlatedSlot {
                    pad: land.id,
                    width,
                    height,
                });
                if land.frame.offset != Point::default() {
                    let p = Point::default().into();
                    let shape = crate::geometry::placed_land(&land, p, 0, false);
                    let bore = crate::geometry::placed_bore(&land, slot.as_ref(), p, 0, false);
                    ensure!(
                        shape.annulus(bore) > 1e-6,
                        "Pad {} · Copper offset leaves no annular ring. Reduce offset, diameter or slot length",
                        land.number
                    );
                }
                details.slots.extend(slot);
                if node.atom(3)? == "custom" {
                    let rotation = land.frame.angle(0, false);
                    for primitive in node.one("primitives")?.items().iter().skip(1) {
                        ensure!(
                            primitive.atom(0)? == "gr_poly",
                            "Check {reference} pad {}. Use filled gr_poly instead of {}",
                            land.number,
                            primitive.atom(0)?
                        );
                        let mut outline = custom_polygon(primitive, owner, details.copper.len())
                            .with_context(|| {
                                format!("Check {reference} pad {} custom polygon", land.number)
                            })?;
                        for vertex in &mut outline.vertices {
                            let delta = crate::geometry::P::from(*vertex)
                                .around(Point::default().into(), rotation);
                            *vertex = Point::new(
                                land.position.x + delta.x.round() as i64,
                                land.position.y + delta.y.round() as i64,
                            );
                        }
                        details.copper.push(CopperRegion {
                            pad: Some(land.id),
                            outline,
                        });
                    }
                }
                pads.push(land);
            }
            "zone" => keepouts.push(keepout(node)?),
            "group" => notice(notices, "KiCad editor groups are flattened."),
            "point" if matches!(node.value("layer")?, "F.Fab" | "B.Fab") => (),
            "solder_mask_margin" | "solder_paste_margin" | "clearance" | "zone_connect" => (),
            "fp_rect" if node.scalar("layer")? == "F.Mask" => {
                for field in node.items().iter().skip(1) {
                    let key = field.atom(0)?;
                    ensure!(
                        matches!(
                            key,
                            "start"
                                | "end"
                                | "stroke"
                                | "fill"
                                | "layer"
                                | "uuid"
                                | "tstamp"
                                | "locked"
                        ),
                        "Unsupported mask rectangle {key}"
                    );
                    node.one(key)?;
                }
                let stroke = node.one("stroke")?;
                ensure!(
                    stroke.items().len() == 3
                        && matches!(stroke.scalar("type")?, "solid" | "default")
                        && stroke.scalar("width")?.parse::<f64>()? == 0.
                        && matches!(node.scalar("fill")?, "yes" | "solid"),
                    "Use a filled mask rectangle with zero stroke"
                );
                let a = node.one("start")?;
                let b = node.one("end")?;
                ensure!(
                    a.items().len() == 3 && b.items().len() == 3,
                    "Check mask rectangle corners"
                );
                let (a, b) = (coord(a)?, coord(b)?);
                ensure!(
                    a.x != b.x && a.y != b.y,
                    "Mask rectangle must have positive area"
                );
                mask_artwork.push(SymbolStroke {
                    ink: Default::default(),
                    id: id(owner, "mask-rectangle", &mask_artwork.len().to_string()),
                    vertices: vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)],
                    filled: true,
                    width: 0,
                });
            }
            "fp_rect" | "fp_line" if node.value("layer")? == "F.Paste" => {
                let a = coord(node.one("start")?)?;
                let b = coord(node.one("end")?)?;
                let pen = node.one("stroke")?;
                ensure!(
                    matches!(pen.value("type")?, "default" | "solid"),
                    "unsupported paste stroke style"
                );
                let stroke = mm(pen.value("width")?)?;
                let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
                if tag == "fp_rect" {
                    ensure!(
                        silk_filled(node)? && stroke >= 0,
                        "unsupported unfilled paste rectangle"
                    );
                } else {
                    ensure!(
                        stroke > 0 && (w == 0 || h == 0),
                        "unsupported diagonal paste stroke"
                    );
                }
                process_windows.push(eda_model::schematic::ProcessWindow {
                    rotation: Default::default(),
                    mask: false,
                    paste: true,
                    position: Point::new((a.x + b.x) / 2, (a.y + b.y) / 2),
                    width: w + stroke,
                    height: h + stroke,
                    radius: stroke / 2,
                });
            }
            "fp_poly" if node.value("layer")? == "F.Cu" => {
                details.copper.push(CopperRegion {
                    pad: None,
                    outline: polygon(node, owner, "copper", details.copper.len())?,
                });
            }
            "fp_poly" if matches!(node.value("layer")?, "F.Mask" | "F.Paste") => (),
            "layer" | "attr" | "descr" | "tags" | "tedit" | "version" | "generator"
            | "generator_version" | "embedded_files" | "model" | "uuid" => (),
            _ if tag.starts_with("fp_") || tag == "property" => {
                let layer = node.value("layer")?;
                ensure!(
                    matches!(layer, "F.SilkS" | "B.SilkS"),
                    "unsupported fabrication graphic {tag} on {layer}"
                );
                let mut filled_polygon = false;
                let vertices = match tag {
                    "fp_line" => vec![coord(node.one("start")?)?, coord(node.one("end")?)?],
                    "fp_arc" => footprint_arc(node)?,
                    "fp_rect" => {
                        let a = coord(node.one("start")?)?;
                        let b = coord(node.one("end")?)?;
                        filled_polygon = silk_filled(node)?;
                        vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a]
                    }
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
                        let c = coord(node.one("center")?)?;
                        let b = coord(node.one("end")?)?;
                        let radius = ((b.x - c.x) as f64).hypot((b.y - c.y) as f64);
                        if silk_filled(node)? {
                            let width = mm(node
                                .value("width")
                                .or_else(|_| node.one("stroke")?.value("width"))?)?;
                            ensure!(
                                radius > 0. && width >= 0,
                                "invalid filled silkscreen circle"
                            );
                            legend.push(LegendLine {
                                bottom: layer == "B.SilkS",
                                id: id(owner, "legend", &legend.len().to_string()),
                                width: (2. * radius).round() as i64 + width,
                                vertices: vec![c, c],
                            });
                            continue;
                        }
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
                    if tag == "fp_poly" && layer == "F.SilkS" {
                        details.top_legend.push(polygon(
                            node,
                            owner,
                            "legend-fill",
                            details.top_legend.len(),
                        )?);
                        continue;
                    }
                    ensure!(width > 0, "filled silkscreen polygon has no outline width");
                    let notice = "Filled silkscreen polygons are imported as outlines.";
                    if !notices.iter().any(|n| n == notice) {
                        notices.push(notice.into());
                    }
                }
                legend.push(LegendLine {
                    bottom: layer == "B.SilkS",
                    id: id(owner, "legend", &legend.len().to_string()),
                    width,
                    vertices,
                });
            }
            "locked" => (), // Position lock belongs to the placed board instance.
            _ => bail!("unsupported footprint feature {tag}"),
        }
    }
    for poly in fp
        .children("fp_poly")
        .filter(|n| matches!(n.value("layer"), Ok("F.Mask" | "F.Paste")))
    {
        if !details.copper.is_empty() && silk_filled(poly)? {
            let layer = poly.value("layer")?;
            let paths = if layer == "F.Mask" {
                &mut mask_artwork
            } else {
                &mut paste_artwork
            };
            paths.push(polygon(poly, owner, layer, paths.len())?);
        } else {
            read_process_polygon(poly, &mut pads)?;
        }
    }
    // Placement uses the axis-aligned extents. Keep actual paths for display.
    let mut pts = details
        .drawings
        .iter()
        .filter(|d| d.layer == "F.CrtYd" && d.text.is_none())
        .flat_map(|d| d.path());
    if let Some(first) = pts.next() {
        let (mut lo, mut hi) = (first, first);
        for p in pts {
            lo.x = lo.x.min(p.x);
            lo.y = lo.y.min(p.y);
            hi.x = hi.x.max(p.x);
            hi.y = hi.y.max(p.y);
        }
        if lo.x < hi.x && lo.y < hi.y {
            details.courtyard = vec![lo, Point::new(hi.x, lo.y), hi, Point::new(lo.x, hi.y), lo];
        }
    }
    if !details.slots.is_empty() || !details.copper.is_empty() {
        notice(
            notices,
            "Extended footprint geometry retained. Review routing checks and fabrication outputs.",
        );
    }
    super::silk::sources(fp, &mut details.captions)?;
    if !details.captions.is_empty() {
        // There is no placement designator or board parameters in a library.
        // Use local fields only and identify deferred substitutions explicitly.
        let mut preview = eda_model::Pcb::default();
        preview.board.primitives = std::mem::take(&mut details.captions);
        for p in &mut preview.board.primitives {
            p.caption.as_mut().unwrap().owner = Some(eda_model::Id::nil());
        }
        preview.refresh_captions();
        for p in &mut preview.board.primitives {
            let c = p.caption.as_mut().unwrap();
            c.owner = None;
            if placement.is_none()
                && let Err(reason) = &c.display
            {
                notice(
                    notices,
                    &format!(
                        "{} · {} · {:?} · {reason}. Check after placement or edit the string.",
                        owner,
                        eda_model::captions::layer(p.face, false),
                        p.text
                    ),
                );
            }
        }
        details.captions = preview.board.primitives;
    }
    let result = Footprint {
        details,
        mask_artwork,
        paste_artwork,
        keepouts,
        holes,
        process_windows,
        id: id(owner, "footprint", fp.atom(1)?),
        name: fp.atom(1)?.into(),
        pads,
        legend,
    };
    crate::custom_land::validate(&result).map_err(|e| {
        anyhow::anyhow!(
            "{} · {e:#}",
            super::property(fp, "Reference").unwrap_or(&result.name)
        )
    })?;
    let links = result.details.connections();
    if !links.absent() {
        notices.push(format!(
            "{} · Pad Connections {links:?}. Preserved as internal package connections.",
            result.name
        ));
        for issue in links
            .resolve(result.pads.iter().map(|p| (p.number.as_str(), p.id)))
            .1
        {
            notices.push(format!("{} · Pad Connections · {issue}", result.name));
        }
    }
    for issue in result.unit_issues() {
        notices.push(format!(
            "{} · {issue}. Check source unit metadata. Pad connections unchanged.",
            result.name
        ));
    }
    Ok(result)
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
    ensure!(
        pad.frame.rotation.is_multiple_of(90_000_000),
        "oblique land with fixed polygon aperture"
    );
    let (w, h) = if pad.frame.rotation % 180_000_000 == 90_000_000 {
        (h, w)
    } else {
        (w, h)
    };
    *opening = Aperture::Window {
        width: w + stroke,
        height: h + stroke,
        radius: radius.round() as i64 + stroke / 2,
    };
    Ok(())
}

#[test]
fn thermal_direction_includes_local_land_rotation_and_board_side() {
    let read = |local, offset: &str, bottom| {
        let node = Node::parse(&format!(
            "(pad 1 smd circle (at 0 0 {local})(size 2 2)(layers F.Cu) {offset})"
        ))?;
        pad(&node, "test", &mut vec![], bottom).map(|land| land.thermal_angle)
    };
    // A 30 degree pad in a 90 degree package has local rotation 300 on
    // the front, 60 after unflipping the back. Reapply placement here.
    for (bottom, local) in [(false, 300), (true, 60)] {
        for (field, expected) in [
            ("", 75.),
            ("(thermal_bridge_angle 0)", 30.),
            ("(thermal_bridge_angle 20)", 50.),
        ] {
            let angle = read(local, field, bottom)
                .unwrap()
                .unwrap()
                .parse::<f64>()
                .unwrap();
            assert_eq!(
                (90. + if bottom { -angle } else { angle }).rem_euclid(360.),
                expected
            );
        }
    }
    assert_eq!(read(30, "", false).unwrap().as_deref(), Some("75"));
    for field in [
        "(thermal_bridge_angle nan)",
        "(thermal_bridge_angle 0 10)",
        "(thermal_bridge_angle 0)(thermal_bridge_angle 20)",
    ] {
        assert!(read(0, field, false).is_err());
    }
}

#[test]
#[ignore = "set COPPERFOLD_PIC_PCB to a disposable copy of the stock KiCad 10.0.6 PIC programmer board"]
fn stock_pic_footprint_units() -> Result<()> {
    let board = Node::parse(&std::fs::read_to_string(std::env::var(
        "COPPERFOLD_PIC_PCB",
    )?)?)?;
    let mut found = std::collections::BTreeMap::new();
    for fp in board.children("footprint") {
        assert_eq!(fp.scalar("duplicate_pad_numbers_are_jumpers")?, "no");
        let reference = fp
            .children("property")
            .find(|node| node.atom(1).ok() == Some("Reference"))
            .unwrap()
            .atom(2)?;
        let sets = units(fp.one("units")?)?
            .into_iter()
            .map(|u| format!("{} {}", u.name, u.pins.join(" ")))
            .collect::<Vec<_>>();
        assert!(!sets.is_empty());
        assert!(found.insert(reference, sets).is_none());
    }
    assert_eq!(found.len(), 63);
    assert_eq!(found["J1"], ["A 5 9 4 8 3 7 2 6 1"]);
    assert_eq!(
        found["U2"],
        [
            "A 2 14 7 1 3",
            "B 5 14 7 4 6",
            "C 9 14 7 10 8",
            "D 12 14 7 13 11"
        ]
    );
    Ok(())
}
