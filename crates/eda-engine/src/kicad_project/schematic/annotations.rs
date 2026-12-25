use super::*;
use art::{optional, rgba};
use eda_model::schematic::{
    DrawingKind, SheetGraphic, SheetText, SymbolText, TableCell, TextAnchor, TextFrame, TextTable,
    TextVariables,
};

fn mm(s: &str) -> Result<i64> {
    parse_length(s, Unit::Millimeter).map_err(anyhow::Error::msg)
}
fn switch(n: &Node, key: &str) -> Result<bool> {
    Ok(n.items()
        .iter()
        .skip(1)
        .any(|v| matches!(v,Node::Atom(a) if a==key))
        || flag(n, key, false)?)
}
fn outline(n: &Node, d: art::Defaults, size: Point) -> Result<SheetGraphic> {
    let mut g = art::appearance(n, d, false)?;
    g.kind = DrawingKind::Rectangle;
    g.end = size;
    Ok(g)
}

fn text(n: &Node, d: art::Defaults, notices: &mut BTreeSet<String>) -> Result<SymbolText> {
    let tag = n.atom(0)?;
    let mut data = SheetText {
        kicad: true,
        source_id: n.value("uuid").ok().map(String::from),
        excluded_from_sim: flag(n, "exclude_from_sim", false)?,
        ..Default::default()
    };
    let pos = if let Some(a) = optional(n, "at")? {
        a
    } else {
        n.one("start")?
    };
    let angle = if pos.items().len() == 4 {
        pos.atom(3)?.parse::<f64>()?
    } else {
        0.
    };
    ensure!(angle % 90. == 0., "Unsupported text angle {angle}");
    let mut t = SymbolText {
        value: n.atom(1)?.to_owned(),
        position: xy(pos)?,
        rotation: (-angle).rem_euclid(360.) as u16,
        height: 500000,
        horizontal: TextAnchor::Center,
        vertical: TextAnchor::Center,
        bold: false,
        italic: false,
        spans: vec![],
        sheet: None,
    };
    let diagnostic = |what: &str| {
        format!(
            "{tag} {} · {} · {what}",
            data.source_id.as_deref().unwrap_or(""),
            t.value.chars().take(60).collect::<String>()
        )
    };
    if let Some(e) = optional(n, "effects")? {
        data.hidden = switch(e, "hide")?;
        data.hyperlink = e
            .value("href")
            .or_else(|_| n.value("href"))
            .ok()
            .map(String::from);
        let mut ink = rgba(e)?.or(rgba(n)?);
        if let Some(f) = optional(e, "font")? {
            for field in &f.items()[1..] {
                if let Ok(key) = field.atom(0)
                    && !matches!(
                        key,
                        "face" | "size" | "thickness" | "color" | "bold" | "italic"
                    )
                {
                    notices.insert(diagnostic(&format!("Unsupported font setting {key}")));
                }
            }
            ink = rgba(f)?.or(ink);
            if let Some(size) = optional(f, "size")? {
                t.height = mm(size.atom(1)?)?;
                let w = mm(size.atom(2)?)?;
                data.width = (w != t.height).then_some(w);
            }
            t.bold = switch(f, "bold")?;
            t.italic = switch(f, "italic")?;
            if let Some(v) = optional(f, "thickness")? {
                data.thickness = mm(v.atom(1)?)?;
            }
            if let Some(v) = optional(f, "face")? {
                let face = v.atom(1)?;
                data.face = Some(face.into());
                notices.insert(diagnostic(&format!("Font {face} retained · using bundled Ubuntu for offline display and publication.")));
            }
        }
        if let Some((rgb, a)) = ink {
            data.color = Some(rgb);
            data.alpha = a
        }
        if let Some(j) = optional(e, "justify")? {
            for i in 1..j.items().len() {
                match j.atom(i)? {
                    "left" => t.horizontal = TextAnchor::Start,
                    "right" => t.horizontal = TextAnchor::End,
                    "top" => t.vertical = TextAnchor::Start,
                    "bottom" => t.vertical = TextAnchor::End,
                    key => {
                        notices.insert(diagnostic(&format!("Unsupported alignment {key}")));
                    }
                }
            }
        }
        for field in &e.items()[1..] {
            if let Ok(key) = field.atom(0)
                && !matches!(key, "font" | "color" | "justify" | "hide" | "href")
            {
                notices.insert(diagnostic(&format!("Unsupported text effect {key}")));
            }
        }
    }
    if tag != "text" {
        let size = if let Some(s) = optional(n, "size")? {
            xy(s)?
        } else {
            let end = xy(n.one("end")?)?;
            Point::new(
                end.x
                    .checked_sub(t.position.x)
                    .context("Frame width overflow")?,
                end.y
                    .checked_sub(t.position.y)
                    .context("Frame height overflow")?,
            )
        };
        // KiCad stores the signed end minus start. Cells live on the
        // unturned grid. A standalone frame instead normalizes both corners
        // in sheet axes, independent of the angle of its lettering.
        ensure!(
            size.x != i64::MIN && size.y != i64::MIN,
            "Frame size overflow"
        );
        let size = if tag == "table_cell" {
            crate::geometry::rotate(size, (360 - t.rotation) % 360, false)
        } else {
            t.position.x = t
                .position
                .x
                .checked_add(size.x.min(0))
                .context("Frame X overflow")?;
            t.position.y = t
                .position
                .y
                .checked_add(size.y.min(0))
                .context("Frame Y overflow")?;
            Point::new(size.x.abs(), size.y.abs())
        };
        let mut g = outline(n, d, size)?;
        if tag == "table_cell" && optional(n, "stroke")?.is_none() {
            g.style.border = false;
        }
        let margins = if let Some(m) = optional(n, "margins")? {
            ensure!(m.items().len() == 5, "Expected four margins");
            [
                mm(m.atom(1)?)?,
                mm(m.atom(2)?)?,
                mm(m.atom(3)?)?,
                mm(m.atom(4)?)?,
            ]
        } else {
            let width = optional(n, "stroke")?
                .and_then(|s| s.value("width").ok())
                .map(mm)
                .transpose()?
                .unwrap_or(0);
            [(width as f64 / 2. + t.height as f64 * 0.75).round() as i64; 4]
        };
        data.frame = Some(TextFrame {
            outline: g,
            margins,
            wrap: true,
            clip: false,
            spill_vertical: true,
            turn: 0,
            reflected: false,
        });
    }
    if !data.excluded_from_sim && t.value.lines().any(|s| s.trim_start().starts_with('.')) {
        notices.insert(diagnostic(
            "Review active source simulation directive · retained as inert text only.",
        ));
    }
    t.sheet = Some(Box::new(data));
    ensure!(
        t.valid_note(),
        "Invalid text content, font, position or frame dimensions"
    );
    Ok(t)
}

fn table(n: &Node, d: art::Defaults, notices: &mut BTreeSet<String>) -> Result<SymbolText> {
    let axis = |key: &str| -> Result<Vec<i64>> {
        let list = n.one(key)?;
        ensure!(
            (2..=TextTable::LIMIT + 1).contains(&list.items().len()),
            "Invalid {key} count"
        );
        (1..list.items().len()).map(|i| mm(list.atom(i)?)).collect()
    };
    let columns = axis("column_widths")?;
    let rows = axis("row_heights")?;
    let w = columns.len();
    let count = w.checked_mul(rows.len()).context("Cell count overflow")?;
    let list = n.one("cells")?;
    ensure!(
        n.scalar("column_count")?.parse::<usize>()? == w
            && count <= TextTable::LIMIT
            && list.items().len() == count + 1,
        "Inconsistent or excessive table dimensions"
    );
    ensure!(
        columns.iter().chain(&rows).all(|&n| n > 0),
        "Invalid table axis"
    );
    let (xs, ys) = (TextTable::offsets(&columns), TextTable::offsets(&rows));
    let size = Point::new(xs[w], ys[rows.len()]);
    ensure!(
        size.x <= 4_000_000_000 && size.y <= 4_000_000_000,
        "Excessive table extent"
    );
    let mut turn = 0;
    let mut cells = Vec::with_capacity(count);
    let mut origin = Point::default();
    for (i, c) in list.items()[1..].iter().enumerate() {
        ensure!(c.atom(0)? == "table_cell", "Expected table_cell #{i}");
        let mut t = text(c, d, notices).with_context(|| format!("table_cell #{i}"))?;
        let span = if let Some(s) = optional(c, "span")? {
            [s.atom(1)?.parse::<usize>()?, s.atom(2)?.parse::<usize>()?]
        } else {
            [1, 1]
        };
        if i == 0 {
            turn = t.rotation;
            origin = t.position
        }
        ensure!(turn == t.rotation, "Inconsistent table_cell #{i} rotation");
        let (a, b) = (i % w, i / w);
        // Convert the source grid only once. Independent decimal rounding
        // can leave a one-tick difference per column or row.
        let local = Point::new(t.position.x - origin.x, t.position.y - origin.y);
        let local = crate::geometry::rotate(local, (360 - turn) % 360, false);
        t.position = Point::new(xs[a], ys[b]);
        ensure!(
            t.position.x.abs_diff(local.x) <= w as u64
                && t.position.y.abs_diff(local.y) <= rows.len() as u64,
            "Inconsistent table_cell #{i} position"
        );
        if span != [0, 0] {
            ensure!(
                span[0] <= w - a && span[1] <= rows.len() - b,
                "Out-of-range span in table_cell #{i}"
            );
            let end = &mut t
                .sheet
                .as_mut()
                .unwrap()
                .frame
                .as_mut()
                .unwrap()
                .outline
                .end;
            let actual = Point::new(xs[a + span[0]] - xs[a], ys[b + span[1]] - ys[b]);
            ensure!(
                actual.x.abs_diff(end.x) <= span[0] as u64
                    && actual.y.abs_diff(end.y) <= span[1] as u64,
                "Inconsistent table_cell #{i} extent"
            );
            *end = actual;
        }
        cells.push(TableCell { span, text: t });
    }
    let b = optional(n, "border")?.unwrap_or(n);
    let s = optional(n, "separators")?.unwrap_or(n);
    let table = TextTable {
        columns,
        rows,
        cells,
        external: flag(b, "external", true)?,
        header: flag(b, "header", true)?,
        horizontal: flag(s, "rows", true)?,
        vertical: flag(s, "cols", true)?,
        separators: outline(s, d, size)?,
    };
    let frame = TextFrame {
        outline: outline(b, d, size)?,
        margins: [0; 4],
        wrap: false,
        clip: false,
        spill_vertical: false,
        turn,
        reflected: false,
    };
    let offset = frame.map(Point::default());
    origin.x -= offset.x;
    origin.y -= offset.y;
    let t = SymbolText {
        value: String::new(),
        spans: vec![],
        position: origin,
        height: 500000,
        rotation: 0,
        bold: false,
        italic: false,
        horizontal: TextAnchor::Start,
        vertical: TextAnchor::Start,
        sheet: Some(Box::new(SheetText {
            source_id: n.value("uuid").ok().map(String::from),
            kicad: true,
            frame: Some(frame),
            table: Some(table),
            ..Default::default()
        })),
    };
    ensure!(
        t.valid_note(),
        "Invalid table spans, covered cells, strokes or dimensions"
    );
    Ok(t)
}

pub(super) fn read(
    doc: &Node,
    d: art::Defaults,
    notices: &mut BTreeSet<String>,
) -> Result<Vec<SymbolText>> {
    let mut items = vec![];
    for n in doc.items() {
        let Ok(tag @ ("text" | "text_box" | "table")) = n.atom(0) else {
            continue;
        };
        let t = if tag == "table" {
            table(n, d, notices)
        } else {
            text(n, d, notices)
        }
        .with_context(|| {
            format!(
                "Schematic {tag} #{} {}",
                items.len() + 1,
                n.value("uuid").unwrap_or("")
            )
        })?;
        items.push(t);
    }
    items.sort_by_key(|t| t.frame().is_none());
    Ok(items)
}

pub(super) fn variables(
    doc: &Node,
    sheet: &SheetInstance,
    project: &str,
    mut vars: TextVariables,
    number: String,
    total: usize,
) -> Result<TextVariables> {
    let block = optional(doc, "title_block")?;
    for (key, tag) in [
        ("TITLE", "title"),
        ("REVISION", "rev"),
        ("ISSUE_DATE", "date"),
        ("COMPANY", "company"),
    ] {
        vars.insert(
            key.into(),
            block
                .and_then(|b| b.value(tag).ok())
                .unwrap_or_default()
                .into(),
        );
    }
    for i in 1..=9 {
        let value = block
            .and_then(|b| {
                b.children("comment")
                    .find(|n| n.atom(1).ok() == Some(&i.to_string()))
            })
            .and_then(|c| c.atom(2).ok());
        vars.insert(format!("COMMENT{i}"), value.unwrap_or_default().into());
    }
    vars.insert("PROJECTNAME".into(), project.into());
    vars.insert(
        "FILENAME".into(),
        sheet
            .file
            .file_name()
            .context("Missing source filename")?
            .to_string_lossy()
            .into_owned(),
    );
    vars.insert(
        "SHEETPATH".into(),
        format!("{}/", sheet.name.trim_end_matches('/')),
    );
    vars.insert(
        "SHEETNAME".into(),
        if sheet.name == "/" {
            "Root"
        } else {
            sheet
                .name
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default()
        }
        .into(),
    );
    vars.insert("#".into(), number);
    vars.insert("##".into(), total.to_string());
    Ok(vars)
}

fn page_at<'a>(n: &'a Node, path: &str) -> Option<&'a str> {
    n.children("path")
        .find(|p| p.atom(1).ok() == Some(path))?
        .scalar("page")
        .ok()
        .filter(|s| !s.is_empty())
}
pub(super) fn legacy_page<'a>(root: &'a Node, path: &str) -> Option<&'a str> {
    page_at(root.one("sheet_instances").ok()?, path)
}
/// The parent link owns the instance number. Reused child files have no
/// unique page number, and unrelated projects can annotate the same path.
pub(super) fn page_number<'a>(
    link: &'a Node,
    project: &str,
    parent: &str,
    prior: Prior<'_>,
) -> Option<&'a str> {
    let mut choices = BTreeMap::new();
    for p in link.one("instances").ok()?.children("project") {
        if let Some(number) = page_at(p, parent) {
            choices.insert(p.atom(1).ok()?, number);
        }
    }
    choices
        .get(project)
        .or_else(|| choices.get(""))
        .copied()
        .or_else(|| match prior {
            Prior::Named(name) | Prior::Reviewed(_, name) => choices.get(name).copied(),
            Prior::Automatic => {
                let first = *choices.values().next()?;
                choices.values().all(|&n| n == first).then_some(first)
            }
        })
}
