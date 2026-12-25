//! Source measurement witnesses are free. Even footprint-owned dimensions
//! have absolute coordinates in board files. Subtract the board origin once.
use super::*;
use eda_model::{
    Point,
    marks::{Film, Form, Mark},
    primitive::{Axis, Face, Kind, Primitive, Units},
};
use layout::{mm, xy};

fn opt<'a>(n: &'a Node, key: &str) -> Result<Option<&'a str>> {
    n.children(key).next().map(|_| n.scalar(key)).transpose()
}
fn number(n: &Node, key: &str) -> Result<Option<i64>> {
    opt(n, key)?.map(|s| mm(s.parse()?)).transpose()
}
fn index(n: &Node, key: &str) -> Result<Option<u8>> {
    Ok(opt(n, key)?.map(str::parse).transpose()?)
}
fn flag(n: &Node, key: &str) -> Result<Option<bool>> {
    if n.items()
        .iter()
        .any(|v| matches!(v,Node::Atom(s) if s==key))
    {
        return Ok(Some(true));
    }
    match opt(n, key)? {
        Some("yes" | "true" | "1") => Ok(Some(true)),
        Some("no" | "false" | "0") => Ok(Some(false)),
        None => Ok(None),
        _ => bail!("Invalid {key}"),
    }
}
pub(crate) fn read(n: &Node) -> Result<Primitive> {
    let layer = n.scalar("layer")?;
    let mut p = Primitive {
        kind: Kind::Dimension,
        face: Face::Mechanical,
        locked: layout::copper_locked(n)?,
        ..Default::default()
    };
    let mut m = Mark {
        source_layer: layer.into(),
        ..Default::default()
    };
    p.ink.hidden = flag(n, "hide")?.unwrap_or(false);
    if n.atom(0)? == "target" {
        m.form = match n.atom(1)? {
            "plus" => Form::Plus,
            "x" => Form::Cross,
            t => bail!("Unknown alignment target {t}"),
        };
        p.points.push(xy(n.one("at")?)?);
        p.height = number(n, "size")?.unwrap_or(mm(5.)?);
        p.width = number(n, "width")?.unwrap_or(mm(0.2)?);
    } else {
        let legacy = n.children("feature1").next().is_some();
        let ty = opt(n, "type")?.unwrap_or(if legacy { "linear" } else { "" });
        m.form = match ty {
            "linear" | "aligned" | "orthogonal" => Form::Linear,
            "leader" => Form::Leader,
            "center" => Form::Center,
            "radial" => Form::Radial,
            _ => bail!("Invalid dimension type {ty}"),
        };
        if ty == "orthogonal" {
            p.axis = match index(n, "orientation")?.unwrap_or(0) {
                0 => Axis::Horizontal,
                1 => Axis::Vertical,
                _ => bail!("Invalid orientation"),
            }
        }
        if legacy {
            for key in ["feature1", "feature2", "crossbar"] {
                let pts = n.one(key)?.one("pts")?;
                ensure!(pts.items().len() == 3, "Missing legacy {key} endpoint");
                for v in &pts.items()[1..] {
                    ensure!(
                        v.atom(0)? == "xy" && v.items().len() == 3,
                        "Invalid legacy {key} point"
                    );
                    xy(v)?;
                }
                p.points
                    .push(xy(&pts.items()[if key == "crossbar" { 2 } else { 1 }])?);
            }
        } else {
            let pts = n.one("pts")?;
            ensure!(pts.items().len() == 3, "Expected two witnesses");
            for q in &pts.items()[1..] {
                ensure!(
                    q.atom(0)? == "xy" && q.items().len() == 3,
                    "Invalid witness"
                );
                p.points.push(xy(q)?)
            }
        }
        let empty = Node::List(vec![]);
        let child = |key: &str| -> Result<&Node> {
            if n.children(key).next().is_some() {
                n.one(key)
            } else {
                Ok(&empty)
            }
        };
        let f = child("format")?;
        let s = child("style")?;
        m.prefix = opt(f, "prefix")?.map(String::from);
        m.suffix = opt(f, "suffix")?.map(String::from);
        m.override_value = opt(f, "override_value")?.map(String::from);
        m.scale = opt(f, "scale")?.or(opt(n, "scale")?).map(String::from);
        m.suppress_zeroes = flag(f, "suppress_zeroes")?;
        m.units_format = index(f, "units_format")?;
        p.units = match index(f, "units")?.unwrap_or(if legacy { 3 } else { 0 }) {
            0 => Units::Inch,
            1 => Units::Mil,
            2 => Units::Mm,
            3 => Units::Auto,
            _ => bail!("Invalid units"),
        };
        p.precision = index(f, "precision")?;
        if p.precision.is_some_and(|n| n >= 6) {
            m.precision_mode = p.precision.take();
        }

        m.arrow_length = number(s, "arrow_length")?;
        m.extension_height = number(s, "extension_height")?;
        m.extension_offset = number(s, "extension_offset")?;
        m.text_frame = index(s, "text_frame")?;
        m.leader_length = number(n, "leader_length")?;
        m.text_position_mode = index(s, "text_position_mode")?;
        // KiCad resets alignment on entering a style block, even if the
        // block has no explicit keep_text_aligned setting.
        m.keep_text_aligned =
            flag(s, "keep_text_aligned")?.or_else(|| n.children("style").next().map(|_| false));
        m.outward = match opt(s, "arrow_direction")? {
            Some("inward") => Some(false),
            Some("outward") => Some(true),
            None => None,
            _ => bail!("Invalid arrow direction"),
        };
        p.width = number(s, "thickness")?
            .or(number(n, "width")?)
            .unwrap_or(mm(0.2)?);
        p.height = mm(1.27)?;
        if n.children("gr_text").next().is_some() {
            let t = n.one("gr_text")?;
            let d = kicad::drawing::read(n, t, layer)?;
            p.height = d.height;
            p.rotation = d.rotation;
            p.mirror_x = d.ink.mirror;
            let hidden = p.ink.hidden;
            p.ink = d.ink;
            p.ink.hidden |= hidden;
            if legacy && index(f, "units")?.is_none() {
                let label = t.atom(1)?.trim().to_ascii_lowercase();
                p.units = if label.ends_with("mm") {
                    Units::Mm
                } else if label.ends_with("mil") || label.ends_with("mils") {
                    Units::Mil
                } else if label.ends_with("in") || label.ends_with('"') {
                    Units::Inch
                } else {
                    Units::Auto
                };
            }
            m.text_stroke = Some(
                if number(t.one("effects")?.one("font")?, "thickness")?.unwrap_or(0) == 0 {
                    ((d.height.min(p.ink.font_width) + 4) / 8).max(1)
                } else {
                    d.width
                },
            );
            m.cached_anchor = Some(d.points[0]);
            if m.text_position_mode == Some(2) || matches!(m.form, Form::Radial | Form::Leader) {
                p.text_position = m.cached_anchor
            }
        }
        if m.text_stroke.is_none() {
            m.text_stroke = Some(62500);
        }
        let (u, v, _) = p.measurement().context("Collapsed dimension")?;
        if !legacy && m.form == Form::Linear {
            let a = p.points[0];
            let h = number(n, "height")?.unwrap_or_default();
            let (dx, dy) = match p.axis {
                Axis::Horizontal => (0, -h),
                Axis::Vertical => (h, 0),
                Axis::Aligned => (
                    (v * h as f64).round() as i64,
                    (-u * h as f64).round() as i64,
                ),
            };
            p.points.push(Point::new(a.x + dx, a.y + dy))
        } else if m.form == Form::Leader {
            p.points
                .push(p.text_position.take().context("Missing leader caption")?)
        }
    }
    p.mark = Some(Box::new(m));
    ensure!(p.valid(), "Invalid dimension geometry or format");
    Ok(p)
}

pub(super) fn import(
    board: &mut eda_model::pcb::Board,
    doc: &Node,
    origin: Point,
    owner: Option<Id>,
    report: &mut Conversion,
    objects: &mut BTreeMap<String, Vec<Id>>,
) -> Result<()> {
    for n in doc.children("dimension").chain(doc.children("target")) {
        let tag = n.atom(0)?;
        let layer = n.scalar("layer")?;
        let mut p = read(n).with_context(|| {
            format!("Invalid {tag} on {layer}. Review anchors, layer and style")
        })?;
        p.id = Id::new_v4();
        let m = p.mark.as_mut().unwrap();
        m.owner = owner;
        p.face = match layer {
            "F.SilkS" => Face::TopOverlay,
            "B.SilkS" => Face::BottomOverlay,
            "F.Mask" | "B.Mask" | "F.Paste" | "B.Paste" => {
                m.film = if layer.ends_with(".Mask") {
                    Film::Mask
                } else {
                    Film::Paste
                };
                if layer.starts_with('F') {
                    Face::Top
                } else {
                    Face::Bottom
                }
            }
            _ if copper_layer(layer).is_some() => zones::face(copper_layer(layer).unwrap()),
            _ if crate::drawings::supported(layer) || layer == "Edge.Cuts" => {
                let key = if layer == "Edge.Cuts" {
                    "Edge.Cuts marks"
                } else {
                    layer
                };
                crate::drawings::ensure_layer(&mut board.drawings, key, None);
                Face::Drawing(board.drawings.source(key).unwrap().side(key, false))
            }
            _ => bail!("Unsupported {tag} on {layer}. Move it to a drawing layer before importing"),
        };
        for q in p
            .points
            .iter_mut()
            .chain(&mut p.text_position)
            .chain(&mut m.cached_anchor)
        {
            q.x -= origin.x;
            q.y -= origin.y
        }
        if !m.target() && p.face.signal_layer().is_some() {
            m.source_record = Some(serde_json::to_string(n)?);
            let warning = if m.film == Film::Drawing {
                format!(
                    "Copper dimension on {layer} · independent lettering changes metal geometry. Review replacement copper in PCB Properties before plotting."
                )
            } else {
                format!(
                    "Dimension on {layer} · independent glyphs change process openings. Check mask and stencil coverage before releasing fabrication files."
                )
            };
            report.notices.insert(warning);
        }
        if let Some(row) = report.layers.rows.iter_mut().find(|r| r.name == layer) {
            row.drawing_count += 1;
            row.artwork = format!("{} drawing objects", row.drawing_count);
        }
        if tag == "target" {
            report.notices.insert(format!(
                "Alignment target {} on {layer} retained as drawing ink.",
                n.atom(1)?
            ));
        }
        if tag == "dimension" {
            report.notices.insert(format!("Dimensions on {layer} use native strokes and independent lettering. Auto units resolve to mm. Check film and text clearance."));
        }
        if layer == "Edge.Cuts" {
            report.notices.insert(
                "Edge.Cuts marks retained on a separate drawing layer, excluded from routing."
                    .into(),
            );
        }
        ensure!(
            p.valid(),
            "Unsafe {tag} on {layer}. Move to a drawing layer and review geometry"
        );
        if let Ok(uuid) = n.value("uuid") {
            objects.insert(uuid.into(), vec![p.id]);
        }
        board.primitives.push(p)
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dimension_defaults_and_caption_knockout() {
        let base = r#"(dimension(type aligned)(layer F.Cu)(pts(xy 45 44)(xy 65 44))(height 1)
        (gr_text "stale"(at 55 45)(layer F.Cu)(effects(font(size 1 1))))
        (format(precision 2))(style(text_position_mode 2)))"#;
        let parse = |s: &str| read(&Node::parse(s).unwrap()).unwrap();
        let p = parse(base);
        assert_eq!(p.value().as_deref(), Some("0.79 in"));
        assert_eq!(p.width, mm(0.2).unwrap());
        let m = p.mark.as_ref().unwrap();
        assert_eq!(m.keep_text_aligned, Some(false));
        assert_eq!(m.text_stroke, Some(mm(0.125).unwrap()));
        let automatic = base.replace("(format", "(format(units 3)");
        assert_eq!(parse(&automatic).value().as_deref(), Some("20.00 mm"));
        let target = parse("(target plus(at 55 45)(layer Dwgs.User))");
        assert_eq!((target.height, target.width), (mm(5.).unwrap(), p.width));
        let radial = parse("(dimension(type radial)(layer Dwgs.User)(pts(xy 45 44)(xy 65 44)))");
        assert_eq!(radial.value().as_deref(), Some("R 0.7874"));
        for (text, split) in [
            (automatic.clone(), true),
            (
                automatic.replace(
                    "text_position_mode 2",
                    "arrow_direction inward)(text_position_mode 1",
                ),
                true,
            ),
            (automatic.replace("55 45", "55 47"), false),
            (automatic.replace("55 45", "55 45 90"), true),
        ] {
            let mut p = parse(&text);
            p.face = Face::Top;
            let y = p.points[2].y as f64;
            let center = mm(55.).unwrap() as f64;
            let intervals = crate::legend::marks::ink(&p)
                .into_iter()
                .filter(|l| {
                    l.width == p.width as f64
                        && l.from.y == y
                        && l.to.y == y
                        && l.from.x < l.to.x
                        && l.to.x <= p.points[1].x as f64
                })
                .collect::<Vec<_>>();
            assert_eq!(intervals.len(), if split { 2 } else { 1 });
            assert_eq!(
                intervals
                    .iter()
                    .any(|l| l.from.x < center && l.to.x > center),
                !split
            );
            assert_eq!(
                crate::legend::marks::film(&p, Film::Drawing).count(),
                crate::legend::marks::ink(&p).len()
            );
        }
    }

    #[test]
    fn style_modes_and_geometry() {
        let dim = r#"(dimension(type radial)(layer Dwgs.User)(pts(xy 45 44)(xy 48 47))(leader_length 2)
 (gr_text "stale"(at 55 45)(layer Dwgs.User)(effects(font(size 1 1)(thickness 0.15))))
 (format(units 2)(units_format 1)(precision 2))(style(thickness 0.15)(arrow_length 1.27)(keep_text_aligned yes)))"#;
        let parse = |s: &str| read(&Node::parse(s).unwrap());
        let p = parse(dim).unwrap();
        assert_eq!(p.value().as_deref(), Some("R 4.24 mm"));
        let e = crate::legend::marks::elbow(&p).unwrap();
        assert!(e.x.abs_diff(mm(49.414214).unwrap()) < 2);
        let mut p = parse(
            &dim.replace("precision 2", "precision 9")
                .replace("units 2", "units 3"),
        )
        .unwrap();
        assert_eq!(p.value().as_deref(), Some("R 4.2426 mm"));
        p.units = Units::Mil;
        assert_eq!(p.value().as_deref(), Some("R 167.03 mil"));
        for bad in [
            dim.replace("48 47", "45 44"),
            dim.replace("leader_length 2", "leader_length -3"),
            dim.replace("precision 2", "precision 11"),
            dim.replace("arrow_length 1.27", "arrow_length NaN"),
        ] {
            assert!(parse(&bad).is_err())
        }
        let leader = parse(
            &dim.replace("type radial", "type leader")
                .replace("(leader_length 2)", "")
                .replace("(format", "(format(override_value TEST)"),
        )
        .unwrap();
        assert_eq!(leader.value().as_deref(), Some("TEST mm"));
        let legacy=parse("(dimension 1 (width 0.1)(layer Dwgs.User)(feature1(pts(xy 1 1)(xy 1 2)))(feature2(pts(xy 2 1)(xy 2 2)))(crossbar(pts(xy 1 2)(xy 2 2))))").unwrap();
        assert_eq!(legacy.points.len(), 3);
        let old = r#"(dimension 20(width 0.1)(layer Dwgs.User)(gr_text "0.7874 in"(at 55 43)(layer Dwgs.User)(effects(font(size 1 1)(thickness 0.15))))(feature1(pts(xy 45 44)(xy 45 45)))(feature2(pts(xy 65 44)(xy 65 45)))(crossbar(pts(xy 65 45)(xy 45 45))))"#;
        let p = parse(old).unwrap();
        assert_eq!(p.value().as_deref(), Some("0.7874 in"));
        assert!(p.text_position.is_none());
        assert!(parse(&old.replace("(xy 45 45)", "")).is_err());
    }
}
