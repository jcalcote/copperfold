//! Materialize the schematic ECO before associating source artwork with native nets.
use super::*;
use crate::{eco, geometry::rotate};
use eda_model::{Layer, Point, ProjectState, Track, Via, pcb::MountingHole};

fn copper_locked(n: &Node) -> Result<bool> {
    if n.items()
        .iter()
        .any(|item| matches!(item,Node::Atom(v) if v=="locked"))
    {
        return Ok(true);
    }
    if n.children("locked").next().is_none() {
        return Ok(false);
    }
    match n.value("locked")? {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        _ => bail!("Unsupported copper lock state"),
    }
}

fn mm(v: f64) -> Result<i64> {
    ensure!(
        v.is_finite() && v.abs() < 100_000.,
        "Out of range PCB coordinate"
    );
    Ok((v / 0.00000254).round() as i64)
}
fn length(n: &Node, tag: &str) -> Result<i64> {
    let v = mm(n.value(tag)?.parse()?)?;
    ensure!(v > 0, "Invalid {tag}");
    Ok(v)
}
fn xy(n: &Node) -> Result<Point> {
    Ok(Point::new(
        mm(n.atom(1)?.parse()?)?,
        -mm(n.atom(2)?.parse()?)?,
    ))
}
fn angle(raw: &str) -> Result<u16> {
    let a = raw.parse::<f64>()?.rem_euclid(360.);
    ensure!(a % 90. == 0., "Unsupported rotation {raw}°");
    Ok(a as u16)
}
fn outline(doc: &Node) -> Result<(Point, Vec<Point>)> {
    let mut edges = Vec::new();
    for n in doc
        .items()
        .iter()
        .filter(|n| n.value("layer").ok() == Some("Edge.Cuts"))
    {
        let a = xy(n.one("start")?)?;
        let b = xy(n.one("end")?)?;
        match n.atom(0)? {
            "gr_line" => edges.push((a, b)),
            "gr_rect" => {
                let c = Point::new(a.x, b.y);
                let d = Point::new(b.x, a.y);
                edges.extend([(a, c), (c, b), (b, d), (d, a)]);
            }
            other => bail!("Review unsupported board edge {other}"),
        }
    }
    let (first, mut end) = edges.pop().context("No board outline")?;
    let mut points = vec![first];
    while end != first {
        points.push(end);
        let i = edges
            .iter()
            .position(|&(a, b)| a == end || b == end)
            .context("Open board outline")?;
        let (a, b) = edges.swap_remove(i);
        end = if a == end { b } else { a };
    }
    ensure!(
        edges.is_empty() && crate::board_shape::valid_outline(&points),
        "Multiple contours or invalid board outline"
    );
    let origin = points
        .iter()
        .fold(first, |p, q| Point::new(p.x.min(q.x), p.y.min(q.y)));
    for p in &mut points {
        p.x -= origin.x;
        p.y -= origin.y;
    }
    Ok((origin, points))
}

pub fn convert_project(path: &Path) -> Result<(ProjectState, Conversion)> {
    let (mut state, mut report) = convert_schematic(path)?;
    let doc = document(&path.with_extension("kicad_pcb"), "kicad_pcb")?;
    ensure!(
        doc.children("arc").next().is_none(),
        "Curved copper tracks require review"
    );
    ensure!(
        !doc.one("layers")?.items().iter().any(|l| l
            .atom(1)
            .is_ok_and(|s| s.ends_with(".Cu") && !matches!(s, "F.Cu" | "B.Cu"))),
        "Only two-layer boards are supported"
    );
    let (origin, outline) = outline(&doc)?;
    let world = |n: &Node| -> Result<Point> {
        let p = xy(n)?;
        Ok(Point::new(p.x - origin.x, p.y - origin.y))
    };
    let rev = eda_model::ProjectRevision::new_session();
    let proposal = eco::propose(&state, rev);
    let ids = proposal.rows.iter().map(|r| r.id).collect::<Vec<_>>();
    ensure!(
        eco::execute(&mut state, &proposal, &ids).pending.is_empty(),
        "Unresolved schematic ECO"
    );
    let board = &mut state.pcb;
    board.board.outline = outline;
    board.board.legend = artwork(&doc, origin, &mut report.notices)?;
    graphic_polygons(
        &mut board.board,
        &doc,
        "gr_poly",
        Point::new(-origin.x, -origin.y),
        0,
    )?;
    let mut nets = BTreeMap::new();
    let mut placed = BTreeSet::new();
    let mut mapped = BTreeSet::new();
    for fp in doc.children("footprint") {
        let name = property(fp, "Reference")?;
        let at = fp.one("at")?;
        let position = world(at)?;
        if fp.children("path").next().is_none() {
            if let Ok(pad) = fp.one("pad")
                && pad.atom(2)? == "np_thru_hole"
                && pad.atom(3)? == "circle"
                && xy(pad.one("at")?)? == Point::default()
            {
                board.board.mounting_holes.push(MountingHole {
                    id: Id::new_v4(),
                    position,
                    diameter: length(pad, "drill")?,
                    mask_open: [false; 2],
                });
            } else {
                ensure!(
                    fp.children("pad").next().is_none(),
                    "Unlinked electrical footprint {name}"
                );
                let start = board.board.graphics.len();
                let count = if fp.children("fp_poly").next().is_some() {
                    graphic_polygons(
                        &mut board.board,
                        fp,
                        "fp_poly",
                        position,
                        angle(at.atom(3).unwrap_or("0"))?,
                    )?
                } else {
                    0
                };
                // Independent islands in a padless logo move as one per face.
                let mut grouped: Vec<eda_model::pcb::BoardGraphic> = vec![];
                for g in board.board.graphics.drain(start..) {
                    if let Some(existing) = grouped
                        .iter_mut()
                        .find(|q| q.bottom == g.bottom && q.material == g.material)
                    {
                        existing.triangles.extend(g.triangles);
                    } else {
                        grouped.push(g);
                    }
                }
                board.board.graphics.extend(grouped);
                report.notices.insert(format!("Review unlinked graphic footprint {} ({count} graphic polygons retained, other primitives omitted)",fp.atom(1)?));
            }
            continue;
        }
        let c = board
            .components
            .iter_mut()
            .find(|c| c.designator == name)
            .with_context(|| format!("Missing PCB component {name}"))?;
        ensure!(placed.insert(c.id), "Duplicate placement {name}");
        c.position = position;
        c.rotation = angle(at.atom(3).unwrap_or("0"))?;
        c.bottom = fp.value("layer")? == "B.Cu";
        let lib = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .context("Unknown footprint")?;
        for pad in fp.children("pad") {
            let number = pad.atom(1)?;
            if number.is_empty() {
                continue;
            }
            let local = xy(pad.one("at")?)?;
            let p = board
                .pads
                .iter()
                .find(|p| {
                    p.component_id == c.id
                        && p.number == number
                        && !mapped.contains(&p.id)
                        && lib.pads.iter().any(|land| {
                            land.id == p.footprint_pad_id && {
                                let offset = rotate(land.position, 0, c.bottom);
                                offset.x.abs_diff(local.x) <= 2 && offset.y.abs_diff(local.y) <= 2
                            }
                        })
                })
                .with_context(|| format!("Pad geometry mismatch {name}.{number}"))?;
            mapped.insert(p.id);
            if let Ok(key) = pad.value("net")
                && let Some(id) = p.net_id
            {
                ensure!(
                    nets.insert(key, id).is_none_or(|old| old == id),
                    "PCB net {key} maps to multiple schematic nets at {name}.{number}"
                );
            }
        }
        c.legend = reference_style(fp, c)?;
    }
    ensure!(
        placed.len() == board.components.len(),
        "Incomplete placement"
    );
    ensure!(
        nets.values().collect::<BTreeSet<_>>().len() == nets.len(),
        "Multiple PCB nets would merge. Check wiring first."
    );
    let net = |n: &Node| -> Result<Id> {
        let key = n.value("net")?;
        nets.get(key)
            .copied()
            .with_context(|| format!("Copper net {key} has no assigned schematic pad"))
    };
    for n in doc.children("segment") {
        let layer = match n.value("layer")? {
            "F.Cu" => Layer::TopCopper,
            "B.Cu" => Layer::BottomCopper,
            _ => bail!("Unsupported track layer"),
        };
        board.tracks.push(Track {
            locked: copper_locked(n)?,
            id: Id::new_v4(),
            layer,
            net_id: net(n)?,
            width: length(n, "width")?,
            vertices: vec![world(n.one("start")?)?, world(n.one("end")?)?],
        });
    }
    for n in doc.children("via") {
        let span = n.one("layers")?;
        ensure!(
            span.atom(1)? == "F.Cu" && span.atom(2)? == "B.Cu",
            "Unsupported via span"
        );
        for item in n.items().iter().skip(1) {
            if let Node::Atom(token) = item {
                match token.as_str() {
                    "micro" => report.microvias += 1,
                    "locked" => (),
                    _ => bail!("Unsupported via type"),
                }
            }
        }
        board.vias.push(Via {
            locked: copper_locked(n)?,
            id: Id::new_v4(),
            net_id: net(n)?,
            position: world(n.one("at")?)?,
            diameter: length(n, "size")?,
            drill: length(n, "drill")?,
            layer_mask: 3,
            tented: [false; 2],
            testpoints: [false; 4],
        });
    }

    if report.microvias > 0 {
        report.notices.insert(format!("{} microvias retain their hole and land sizes. Native vias have no laser drilling metadata. Review fabrication before export.",report.microvias));
    }
    read_pours(&mut state, path, &doc, false)?;
    read_masks(&mut state, &doc)?;
    state.output_job.gerber_layers = [
        "top_copper",
        "bottom_copper",
        "top_mask",
        "bottom_mask",
        "top_silkscreen",
        "bottom_silkscreen",
        "top_paste",
        "bottom_paste",
        "board_outline",
    ]
    .map(String::from)
    .to_vec();
    report.notices.retain(|s| !s.starts_with("Schematic only."));
    report.notices.insert("Review custom rules, net classes, keepouts and regenerated thermal reliefs. Output uses Copperfold two-layer fabrication defaults.".into());
    eda_format::project_io::validate_project(&state)?;
    ensure!(
        eco::propose(&state, rev).rows.is_empty(),
        "Imported board still requires synchronization"
    );
    let b = &state.pcb;
    let findings = crate::checks::drc(&state);
    for f in &findings {
        report
            .notices
            .insert(format!("{} · {}", f.rule_id, f.explanation));
    }
    report.board_summary = Some(format!(
        "{} tracks · {} vias · {} polygons · {} mounting holes · DRC findings · {}",
        b.tracks.len(),
        b.vias.len(),
        b.board.pours.polygons.len(),
        b.board.mounting_holes.len(),
        findings.len()
    ));
    Ok((state, report))
}

use eda_model::{BoardComponent, pcb::DesignatorStyle, schematic::LegendLine};
fn font(n: &Node) -> Result<(i64, i64)> {
    let f = n.one("effects")?.one("font")?;
    let h = mm(f.one("size")?.atom(2)?.parse()?)?;
    let w = length(f, "thickness")?;
    ensure!(h > w, "Invalid silk font size");
    Ok((h, w))
}
fn reference_style(fp: &Node, c: &BoardComponent) -> Result<Option<DesignatorStyle>> {
    let Some(n) = fp
        .children("property")
        .find(|v| v.atom(1).ok() == Some("Reference"))
    else {
        return Ok(None);
    };
    if n.value("hide").ok() == Some("yes") || !matches!(n.value("layer"), Ok("F.SilkS" | "B.SilkS"))
    {
        return Ok(Some(DesignatorStyle {
            visible: false,
            ..Default::default()
        }));
    }
    let Ok(at) = n.one("at") else { return Ok(None) };
    let (height, stroke) = font(n)?;
    let mut offset = xy(at)?;
    if c.bottom {
        offset.x = -offset.x;
    }
    // KiCad's stored angle can differ from the angle it actually plots.
    // "unlocked" opts out of Keep Upright, including the legacy inline form.
    let raw = at.atom(3).unwrap_or("0");
    let stored = angle(if raw == "unlocked" { "0" } else { raw })?;
    let unlocked = matches!(n.value("unlocked"), Ok("yes" | "true" | "1"))
        || raw == "unlocked"
        || at.atom(4).ok() == Some("unlocked");
    // Resolve in board coordinates before calculating the local baseline and
    // anchor so a half-turn leaves the reference centered at the source point.
    let absolute = if unlocked { stored } else { stored % 180 };
    let rotation = if c.bottom {
        (360 + c.rotation - absolute) % 360
    } else {
        (360 + absolute - c.rotation) % 360
    };
    let delta = rotate(
        Point::new(
            -((c.designator.len() * 6 - 1) as i64) * (height - stroke) / 12,
            -(height - stroke) / 2,
        ),
        rotation,
        false,
    );
    offset.x += delta.x;
    offset.y += delta.y;
    Ok(Some(DesignatorStyle {
        offset,
        rotation,
        stroke,
        height,
        visible: true,
    }))
}
// KiCad bitmap-derived polygons join holes to the exterior by walking
// the same edge twice. Resolve these bridges before plotting positive ink.
fn triangulate(points: &[Point]) -> Result<Vec<[Point; 3]>> {
    use i_overlay::{
        core::{fill_rule::FillRule, overlay_rule::OverlayRule},
        float::single::SingleFloatOverlay,
    };
    let ring: Vec<_> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    let mut triangles = vec![];
    for shape in ring.overlay(&ring, OverlayRule::Union, FillRule::EvenOdd) {
        let mut xy = vec![];
        let mut holes = vec![];
        for contour in shape {
            if !xy.is_empty() {
                holes.push(xy.len() / 2);
            }
            xy.extend(contour.into_iter().flatten());
        }
        let indices = earcutr::earcut(&xy, &holes, 2).context("triangulating graphic polygon")?;
        ensure!(
            earcutr::deviation(&xy, &holes, 2, &indices) < 1e-8,
            "incomplete graphic polygon"
        );
        let point = |i: usize| Point::new(xy[2 * i].round() as i64, xy[2 * i + 1].round() as i64);
        for t in indices.as_chunks::<3>().0 {
            triangles.push([point(t[0]), point(t[1]), point(t[2])]);
        }
    }
    ensure!(!triangles.is_empty(), "empty graphic polygon");
    Ok(triangles)
}

fn graphic_polygons(
    board: &mut eda_model::pcb::Board,
    parent: &Node,
    tag: &str,
    offset: Point,
    rotation: u16,
) -> Result<usize> {
    let mut count = 0;
    for poly in parent.children(tag) {
        use eda_model::pcb::GraphicMaterial::*;
        let (bottom, material) = match poly.value("layer")? {
            "F.SilkS" => (false, Overlay),
            "B.SilkS" => (true, Overlay),
            "F.Cu" => (false, Copper),
            "B.Cu" => (true, Copper),
            "F.Mask" => (false, SolderMask),
            "B.Mask" => (true, SolderMask),
            _ => continue,
        };
        ensure!(
            material != Copper || poly.children("net").all(|n| n.atom(1).ok() == Some("0")),
            "Review net-assigned graphic copper"
        );
        let mut vertices = vec![];
        for p in poly.one("pts")?.items().iter().skip(1) {
            ensure!(p.atom(0)? == "xy", "unsupported graphic polygon vertex");
            let d = rotate(xy(p)?, rotation, false);
            vertices.push(Point::new(offset.x + d.x, offset.y + d.y));
        }
        ensure!(vertices.len() >= 3, "invalid graphic polygon");
        let width = mm(poly.one("stroke")?.value("width")?.parse()?)?;
        let filled = match poly.value("fill")? {
            "yes" | "solid" => true,
            "no" | "none" => false,
            v => bail!("unsupported silk fill {v}"),
        };
        ensure!(
            width >= 0 && (filled || width > 0),
            "invalid graphic polygon stroke"
        );
        ensure!(
            material == Overlay || width == 0,
            "Review stroked copper or mask graphic polygon"
        );
        if filled {
            board.graphics.push(eda_model::pcb::BoardGraphic {
                material,
                id: Id::new_v4(),
                bottom,
                triangles: triangulate(&vertices)?,
            });
        }
        if width > 0 {
            if vertices.last() != vertices.first() {
                vertices.push(vertices[0]);
            }
            board.legend.push(LegendLine {
                id: Id::new_v4(),
                bottom,
                width,
                vertices,
            });
        }
        count += 1;
    }
    Ok(count)
}

fn artwork(doc: &Node, origin: Point, notes: &mut BTreeSet<String>) -> Result<Vec<LegendLine>> {
    let mut out = vec![];
    for n in doc.items() {
        let bottom = match n.value("layer") {
            Ok("B.SilkS") => true,
            Ok("F.SilkS") => false,
            _ => continue,
        };
        let mut line = |a: Point, b: Point, width| {
            out.push(LegendLine {
                bottom,
                id: Id::new_v4(),
                width,
                vertices: vec![a, b]
                    .into_iter()
                    .map(|p| Point::new(p.x - origin.x, p.y - origin.y))
                    .collect(),
            })
        };
        match n.atom(0)? {
            "gr_poly" => continue,
            "gr_line" => line(
                xy(n.one("start")?)?,
                xy(n.one("end")?)?,
                length(n.one("stroke")?, "width")?,
            ),
            "gr_text" | "gr_text_box" => {
                let boxed = n.atom(0)? == "gr_text_box";
                let at = n.one(if boxed { "start" } else { "at" })?;
                let base = xy(at)?;
                let text = n.atom(1)?;
                let (h, w) = font(n)?;
                let step = (h - w) as f64 / 6.;
                let rot = angle(at.atom(3).unwrap_or("0"))?;
                let justify = n.one("effects")?.children("justify").next();
                let has = |key: &str| {
                    justify.is_some_and(|j| {
                        j.items()
                            .iter()
                            .any(|v| matches!(v,Node::Atom(s) if s==key))
                    })
                };
                let rows = text.lines().count() as f64;
                let y = if boxed || has("top") {
                    -6.
                } else if has("bottom") {
                    (rows - 1.) * 9.
                } else {
                    (rows - 1.) * 4.5 - 3.
                };
                for (row, s) in text.lines().enumerate() {
                    let len = s.chars().count() as f64 * 6.;
                    let x = if boxed || has("left") {
                        0.
                    } else if has("right") {
                        -len
                    } else {
                        -len / 2.
                    };
                    let pos = |dx: f64, dy: f64| {
                        let p = rotate(
                            Point::new(
                                ((x + dx) * step).round() as i64,
                                ((y + dy - row as f64 * 9.) * step).round() as i64,
                            ),
                            rot,
                            has("mirror"),
                        );
                        Point::new(base.x + p.x, base.y + p.y)
                    };
                    for (i, ch) in s.chars().enumerate().filter(|(_, c)| *c != ' ') {
                        for (j, bits) in crate::legend::glyph(ch).iter().enumerate() {
                            for k in 0..5 {
                                if bits & (16 >> k) != 0 {
                                    let u = (i * 6 + k) as f64;
                                    let v = (6 - j) as f64;
                                    line(pos(u, v), pos(u + 0.75, v), w);
                                }
                            }
                        }
                    }
                }
                notes.insert("Silk text uses Copperfold uppercase glyphs and approximate spacing. Check substitutions, justification and text box borders.".into());
            }
            kind => {
                notes.insert(format!("Unsupported board silk {kind} omitted"));
            }
        }
    }
    Ok(out)
}

/// Offer only a short link between two pads of a single part, and only if
/// the resulting board passes a full repour and all DRC rules.
pub fn suggested_link(s: &ProjectState) -> Option<(String, Track)> {
    let findings = crate::checks::drc(s);
    let [f] = findings.as_slice() else {
        return None;
    };
    if f.rule_id != "DRC_UNROUTED" || f.measured? > mm(0.5).ok()? {
        return None;
    }
    let copper = crate::geometry::copper(s);
    let pad = |id| s.pcb.pads.iter().find(|p| p.id == id);
    let land = |id| copper.iter().find(|p| p.object_id == id);
    let [a, b] = f.object_ids.as_slice() else {
        return None;
    };
    let (pa, pb) = (pad(*a)?, pad(*b)?);
    if pa.component_id != pb.component_id || pa.net_id != pb.net_id {
        return None;
    }
    let net_id = pa.net_id?;
    let part = s.pcb.components.iter().find(|c| c.id == pa.component_id)?;
    let (a, b) = (land(*a)?, land(*b)?);
    let (start, end) = (a.shape.center(), b.shape.center());
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    if dx.abs().max(dy.abs()) > mm(3.).ok()? {
        return None;
    }
    let m = dx.abs().min(dy.abs());
    let layer = match a.layers & b.layers {
        1 | 3 => Layer::TopCopper,
        2 => Layer::BottomCopper,
        _ => return None,
    };
    let width =
        crate::checks::route_width(s, net_id, &crate::checks::constraints(s)).max(mm(0.2).ok()?);
    for mid in [
        Point::new(start.x + dx.signum() * m, start.y + dy.signum() * m),
        Point::new(end.x - dx.signum() * m, end.y - dy.signum() * m),
    ] {
        let mut vertices = vec![start, mid, end];
        vertices.dedup();
        let t = Track {
            locked: false,
            id: Id::new_v4(),
            net_id,
            layer,
            width,
            vertices,
        };
        let mut trial = s.clone();
        trial.pcb.tracks.push(t.clone());
        if crate::checks::drc(&trial).is_empty() {
            return Some((
                format!(
                    "Add {:.3} mm {:?} link on {} between pads {} and {} (rechecked DRC clean)",
                    width as f64 * 0.00000254,
                    layer,
                    part.designator,
                    pa.number,
                    pb.number
                ),
                t,
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_uses_plotted_angle_and_preserves_center_on_both_sides() {
        let mut component = BoardComponent {
            pending_gate_swap: None,
            id: Id::new_v4(),
            legend: None,
            source_component_id: Id::new_v4(),
            footprint_id: Id::new_v4(),
            position: Point::default(),
            rotation: 0,
            bottom: false,
            designator: "R50".into(),
        };
        for bottom in [false, true] {
            component.bottom = bottom;
            let layer = if bottom { "B.SilkS" } else { "F.SilkS" };
            for rotation in [0, 90, 180, 270] {
                component.rotation = rotation;
                let style = |angle: &str, extra: &str| {
                    let fp=Node::parse(&format!(r#"(footprint "test" (property "Reference" "R50" (at -2.5 0.1 {angle}) {extra} (layer "{layer}") (effects (font (size 1 1) (thickness 0.15)))))"#)).unwrap();
                    reference_style(&fp, &component).unwrap().unwrap()
                };
                for (stored, visible) in [("180", "0"), ("270", "90"), ("-90", "90")] {
                    let upright = style(visible, "(unlocked yes)");
                    assert_eq!(style(stored, ""), upright);
                    assert_eq!(style(stored, "(unlocked no)"), upright);
                    let literal = style(stored, "(unlocked yes)");
                    assert_eq!(literal, style(&format!("{stored} unlocked"), ""));
                    assert_eq!((literal.rotation + 180) % 360, upright.rotation);
                    assert_eq!(
                        literal.offset.x + upright.offset.x,
                        2 * mm(if bottom { 2.5 } else { -2.5 }).unwrap()
                    );
                    assert_eq!(literal.offset.y + upright.offset.y, -2 * mm(0.1).unwrap());
                }
            }
        }
    }
}
