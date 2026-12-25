//! Map source roles before reading artwork. Alias text is display data only.
use super::*;
use crate::drawings::{ensure_layer, primitive, supported};
use eda_model::{Point, pcb::Board, schematic::DrawingPath};

pub(super) fn map(board: &mut Board, map: &mut LayerMapping) -> Result<()> {
    let d = &mut board.drawings;
    for (i, r) in map.rows.iter().enumerate() {
        if !supported(&r.name) {
            continue;
        }
        let other = match r.kind.as_str() {
            "front" => {
                let next = map
                    .rows
                    .get(i + 1)
                    .filter(|n| n.kind == "back")
                    .context("User front layer requires adjacent back layer")?;
                Some(next.name.as_str())
            }
            "back" => {
                ensure!(d.source(&r.name).is_some(), "Unpaired user back layer");
                continue;
            }
            _ => None,
        };
        ensure_layer(d, &r.name, other);
    }
    for row in &mut map.rows {
        if let Some(m) = d.layers.iter_mut().find(|m| m.sources.contains(&row.name)) {
            let id = m.side(&row.name, false);
            let l = if id == m.id {
                &mut m.definition.first
            } else {
                m.definition.bottom.as_mut().unwrap()
            };
            if let Some(alias) = &row.alias {
                l.name.clone_from(alias)
            }
            let number = l.number;
            row.destination = format!("{} · Mechanical {number}", m.label(id));
            row.warning = None;
            row.artwork = "0 drawing objects".into();
        }
    }
    d.validate().map_err(anyhow::Error::msg)
}
fn paths(doc: &Node, prefix: &str, map: &mut LayerMapping) -> Result<Vec<DrawingPath>> {
    let mut paths = vec![];
    for n in doc.items() {
        let Ok(tag) = n.atom(0) else { continue };
        if !tag.starts_with(prefix)
            && !(tag == "property" && prefix == "fp_" && n.children("at").next().is_some())
        {
            continue;
        }
        let Ok(layer) = n.value("layer") else {
            continue;
        };
        if !supported(layer) {
            continue;
        }
        let row = map
            .rows
            .iter_mut()
            .find(|r| r.name == layer)
            .context("Missing drawing layer")?;
        row.drawing_count += 1;
        row.artwork = if row.drawing_count == 1 {
            "1 drawing object".into()
        } else {
            format!("{} drawing objects", row.drawing_count)
        };
        let mut d = kicad::drawing::read(doc, n, layer)
            .with_context(|| format!("Invalid {tag} on {layer}"))?;
        if d.ink.field.eq_ignore_ascii_case("reference") {
            d.text = Some("${REFERENCE}".into());
        }
        paths.push(d)
    }
    Ok(paths)
}

pub(super) fn free(
    board: &mut Board,
    doc: &Node,
    offset: Point,
    rotation: u16,
    local: bool,
    map: &mut LayerMapping,
) -> Result<()> {
    for d in paths(doc, if local { "fp_" } else { "gr_" }, map)? {
        let layer = board
            .drawings
            .source(&d.layer)
            .context("Missing mechanical layer")?;
        let mut p = primitive(&d, layer.side(&d.layer, false), Id::new_v4());
        for q in &mut p.points {
            let v = crate::geometry::rotate(*q, rotation, false);
            *q = Point::new(v.x + offset.x, v.y + offset.y);
        }
        if local && p.text == "${REFERENCE}" {
            p.text = property(doc, "Reference")?.into();
        }
        ensure!(p.valid(), "Invalid drawing on {}", d.layer);
        board.primitives.push(p);
    }
    Ok(())
}

pub(super) fn link(
    board: &mut Board,
    fp: &Node,
    c: &eda_model::BoardComponent,
    lib: &eda_model::Footprint,
    map: &mut LayerMapping,
) -> Result<()> {
    let mut local = paths(fp, "fp_", map)?;
    for p in &mut local {
        if c.bottom {
            for q in &mut p.points {
                q.x = -q.x
            }
            let m = board
                .drawings
                .source(&p.layer)
                .context("Missing paired layer")?;
            if m.sources.len() == 2 {
                p.layer
                    .clone_from(&m.sources[usize::from(p.layer == m.sources[0])]);
            }
            if p.text.is_some() {
                p.ink.mirror = !p.ink.mirror;
            }
        }
        if p.text.is_some() {
            let relative = (i32::from(p.rotation) - i32::from(c.rotation)) * 1000
                + i32::from(p.ink.millidegrees);
            let a = if c.bottom { -relative } else { relative }.rem_euclid(360000);
            p.rotation = (a / 1000) as u16;
            p.ink.millidegrees = (a % 1000) as u16;
        }
    }
    if local != lib.details.drawings {
        board.drawings.overrides.insert(c.id, local);
    }
    Ok(())
}
