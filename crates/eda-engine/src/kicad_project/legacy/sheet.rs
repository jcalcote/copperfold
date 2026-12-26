use super::*;

fn shape(s: &str) -> Result<&'static str> {
    Ok(match s {
        "I" | "Input" => "input",
        "O" | "Output" => "output",
        "B" | "BiDi" => "bidirectional",
        "T" | "3State" => "tri_state",
        "U" | "UnSpc" | "Passive" => "passive",
        _ => bail!("Unknown port direction {s}"),
    })
}
pub(super) fn sheet<'a>(lines: &mut impl Iterator<Item = &'a str>) -> Result<Node> {
    let mut fields = vec![];
    loop {
        let line = lines.next().context("Missing $EndSheet")?;
        let t = tokens(line)?;
        match t[0].as_str() {
            "$EndSheet" => break,
            "S" if t.len() == 5 => {
                fields.push(point("at", &t[1], &t[2])?);
                fields.push(point("size", &t[3], &t[4])?)
            }
            "U" if t.len() == 2 => fields.push(field("uuid", timestamp(&t[1])?)),
            "F0" | "F1" if t.len() == 3 => fields.push(list(
                "property",
                [
                    atom(if t[0] == "F0" {
                        "Sheetname"
                    } else {
                        "Sheetfile"
                    }),
                    atom(&t[1]),
                ],
            )),
            f if f.starts_with('F') && t.len() == 7 => {
                ensure!(
                    f[1..].parse::<u16>()? > 1 && matches!(t[3].as_str(), "L" | "R" | "T" | "B"),
                    "Invalid sheet pin {line}"
                );
                fields.push(list(
                    "pin",
                    [atom(&t[1]), atom(shape(&t[2])?), point("at", &t[4], &t[5])?],
                ))
            }
            _ => bail!("Malformed sheet entry {line}"),
        }
    }
    let node = list("sheet", fields);
    node.one("size")?;
    node.one("at")?;
    Ok(node)
}
fn annotation(line: &str, id: Id) -> Result<Node> {
    let mut fields = BTreeMap::new();
    for pair in line.split_whitespace().skip(1) {
        let (k, v) = pair.split_once('=').context("Invalid AR record")?;
        let v = v
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .context("Bad AR quotes")?;
        ensure!(fields.insert(k, v).is_none(), "Duplicate AR field {k}");
    }
    let path = fields
        .get("Path")
        .and_then(|s| s.strip_prefix('/'))
        .context("Missing AR Path")?;
    let parts = path.split('/').map(timestamp).collect::<Result<Vec<_>>>()?;
    ensure!(
        parts.last() == Some(&id),
        "AR path does not match timestamp {line}"
    );
    let key = parts.iter().map(|id| format!("/{id}")).collect::<String>();
    Ok(list(
        "legacy_ar",
        [
            atom(key),
            atom(fields.get("Ref").context("Missing AR Ref")?),
            atom(
                fields
                    .get("Part")
                    .context("Missing AR Part")?
                    .parse::<u16>()?,
            ),
        ],
    ))
}

fn component<'a>(lines: &mut impl Iterator<Item = &'a str>) -> Result<Node> {
    let mut next = || {
        lines
            .next()
            .context("Missing component record")
            .and_then(tokens)
    };
    let l = next()?;
    let u = next()?;
    let p = next()?;
    ensure!(
        l.len() == 3 && l[0] == "L" && u.len() == 4 && u[0] == "U" && p.len() == 3 && p[0] == "P",
        "Malformed L, U or P record"
    );
    let id = timestamp(&u[3])?;
    let mut items = vec![
        field("lib_id", &l[1]),
        field("uuid", id),
        field("unit", u[1].parse::<u16>()?),
        field("convert", u[2].parse::<u16>()?),
        field("legacy_ref", &l[2]),
    ];
    loop {
        let line = lines.next().context("Missing component transform")?;
        if line.starts_with("AR ") {
            items.push(annotation(line, id)?);
            continue;
        }
        let t = tokens(line)?;
        if t[0] != "F" {
            ensure!(
                t.len() == 3 && t[0] == u[1] && t[1..] == p[1..],
                "Conflicting placement for {}: {line}",
                l[2]
            );
            break;
        }
        ensure!(
            matches!(t.len(), 10 | 11) && matches!(t[3].as_str(), "H" | "V"),
            "Malformed field {line}"
        );
        let key = prop(t[1].parse()?, t.get(10));
        items.push(list(
            "property",
            [
                atom(key),
                atom(&t[2]),
                at(&t[4], &t[5], if t[3] == "H" { 0 } else { 90 })?,
                effects(
                    &t[6],
                    u16::from_str_radix(&t[7], 16)? & 1 != 0,
                    &t[8],
                    &t[9],
                )?,
            ],
        ));
    }
    let m = lines
        .next()
        .context("Missing component transform")?
        .split_whitespace()
        .map(str::parse::<i8>)
        .collect::<Result<Vec<_>, _>>()?;
    // Library +Y is up. Native mirrors local X before clockwise rotation.
    let (angle, mirror) = match m.as_slice() {
        [1, 0, 0, -1] => (0, false),
        [0, -1, -1, 0] => (90, false),
        [-1, 0, 0, 1] => (180, false),
        [0, 1, 1, 0] => (270, false),
        [-1, 0, 0, -1] => (0, true),
        [0, 1, -1, 0] => (90, true),
        [1, 0, 0, 1] => (180, true),
        [0, -1, 1, 0] => (270, true),
        _ => bail!("Invalid transform for {}", l[2]),
    };
    items.push(at(&p[1], &p[2], angle)?);
    if mirror {
        items.push(field("mirror", "y"))
    }
    ensure!(
        lines.next() == Some("$EndComp"),
        "Missing $EndComp on {}",
        l[2]
    );
    let n = list("symbol", items);
    ensure!(
        n.children("legacy_ar").next().is_some() || property(&n, "Reference")? == l[2],
        "Reference conflict on {}",
        l[2]
    );
    Ok(n)
}

pub(super) fn header(data: &str) -> bool {
    matches!(
        data.trim_start_matches('\u{feff}')
            .lines()
            .next()
            .map(str::trim),
        Some(
            "EESchema Schematic File Version 2"
                | "EESchema Schematic File Version 3"
                | "EESchema Schematic File Version 4"
        )
    )
}
fn description(lines: &mut std::str::Lines<'_>, items: &mut Vec<Node>) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut title = vec![];
    loop {
        let record = lines.next().context("Missing $EndDescr")?.trim();
        if record == "$EndDescr" {
            break;
        }
        if record.is_empty() {
            continue;
        }
        let t = tokens(record)?;
        let key = t[0].as_str();
        ensure!(
            seen.insert(key.to_owned()),
            "Duplicate $Descr record {record}"
        );
        match key {
            "Sheet" if t.len() == 3 => {
                let page = t[1]
                    .parse::<u32>()
                    .with_context(|| format!("Invalid {record}"))?;
                let count = t[2]
                    .parse::<u32>()
                    .with_context(|| format!("Invalid {record}"))?;
                ensure!((1..=count).contains(&page), "Invalid {record}");
                items.push(list("legacy_sheet", [atom(page), atom(count)]));
            }
            "encoding" if t.len() == 2 && t[1].eq_ignore_ascii_case("utf-8") => (),
            _ if t.len() == 2 => {
                title.push(match key {
                    "Title" => field("title", &t[1]),
                    "Date" => field("date", &t[1]),
                    "Rev" => field("rev", &t[1]),
                    "Comp" => field("company", &t[1]),
                    _ => {
                        let index = key
                            .strip_prefix("Comment")
                            .and_then(|n| n.parse::<u8>().ok())
                            .filter(|i| (1..=9).contains(i) && key.len() == 8)
                            .with_context(|| format!("Unexpected $Descr record {record}"))?;
                        list("comment", [atom(index), atom(&t[1])])
                    }
                });
            }
            _ => bail!("Invalid $Descr record {record}"),
        }
    }
    ensure!(seen.contains("Sheet"), "Missing Sheet number and count");
    if !title.is_empty() {
        items.push(list("title_block", title));
    }
    Ok(())
}

fn text_node(t: &[String], text: &str, file: &Path, notes: &mut BTreeSet<String>) -> Result<Node> {
    let mut direction = t[4].parse::<i32>()?;
    ensure!((0..=3).contains(&direction), "Invalid text rotation");
    let tag = match t[1].as_str() {
        "Notes" => "text",
        "Label" => "label",
        "GLabel" => "global_label",
        "HLabel" => "hierarchical_label",
        other => bail!("Unsupported text kind {other}"),
    };
    let port = matches!(tag, "global_label" | "hierarchical_label");
    let mut fields = vec![atom(text.replace("\\n", "\n"))];
    if port {
        fields.push(field(
            "shape",
            shape(t.get(6).context("Missing label direction")?)?,
        ));
        // The horizontal directions use opposite codes on global and hierarchical labels.
        if direction % 2 == 0 {
            direction = 2 - direction;
        }
    }
    let style = &t[if port { 7 } else { 6 }..];
    ensure!(style.len() <= 2, "Too many text attributes");
    let italic = match style.first().map(String::as_str) {
        Some("Italic") => true,
        Some("~") | None => false,
        _ => bail!("Invalid italic flag"),
    };
    let width = style
        .get(1)
        .map(|n| n.parse::<u32>())
        .transpose()?
        .unwrap_or(0);
    let horizontal = if direction >= 2 { "R" } else { "L" };
    let mut v = if port { "C" } else { "B" }.to_string();
    v.push(if italic { 'I' } else { 'N' });
    v.push(if width != 0 { 'B' } else { 'N' });
    let mut appearance = effects(&t[5], false, horizontal, &v)?;
    if tag == "text" {
        // Notes remain upright and change their anchor instead of turning upside down.
        direction %= 2;
        if width != 0
            && let Node::List(e) = &mut appearance
            && let Node::List(font) = &mut e[1]
        {
            font.push(list("thickness", [mil(&width.to_string())?]));
        }
    } else if italic || width != 0 {
        notes.insert(format!("{} · {tag} {text:?} at {},{} mil · source italic {italic}, pen {width} mil. Native label style omits italic and pen weight.",file.display(), t[2], t[3]));
    }
    fields.push(at(&t[2], &t[3], direction * 90)?);
    fields.push(appearance);
    Ok(list(tag, fields))
}

pub(super) fn parse(files: &mut Files, data: &str, file: &Path) -> Result<Node> {
    let mut lines = data.lines();
    lines.next();
    ensure!(
        header(data),
        "Expected a KiCad EESchema Schematic File Version 2–4 header"
    );
    let mut items = vec![field("uuid", identity(&file.to_string_lossy()))];
    let mut defs = BTreeMap::new();
    let mut described = false;
    loop {
        let line = lines.next().context("Missing $EndSCHEMATC")?.trim();
        if line.is_empty() {
            continue;
        }
        if line == "$EndSCHEMATC" {
            break;
        }
        if line.starts_with("LIBS:") || line.starts_with("EELAYER ") {
            continue;
        }
        ensure!(
            described || line.starts_with("$Descr "),
            "Expected $Descr before {line}"
        );
        let t = tokens(line)?;
        match t[0].as_str() {
            "$Descr" if !described && matches!(t.len(), 4 | 5) => {
                described = true;
                ensure!(t.len() == 4 || t[4] == "portrait", "Invalid paper {line}");
                items.push(list("paper", [atom("User"), mil(&t[2])?, mil(&t[3])?]));
                description(&mut lines, &mut items)?;
            }
            "$Sheet" => items.push(sheet(
                &mut lines.by_ref().map(str::trim).filter(|s| !s.is_empty()),
            )?),
            "$Comp" => {
                let mut n =
                    component(&mut lines.by_ref().map(str::trim).filter(|s| !s.is_empty()))?;
                let name = n.value("lib_id")?.to_owned();
                let key = name.replace(':', "_");
                let mut candidates = BTreeSet::from([name.as_str(), key.as_str()]);
                if let Some((lib, id)) = name.split_once(':')
                    && let Some((path, _)) = files.defs.get(id)
                    && path.file_stem() == Some(std::ffi::OsStr::new(lib))
                {
                    candidates.insert(id);
                }
                let mut matches = candidates
                    .into_iter()
                    .filter_map(|id| files.defs.get_key_value(id));
                let (found, (_, def)) = matches.next().with_context(|| {
                    format!(
                        "Missing symbol {name} on {}. Restore the project -cache.lib or add its .lib in KiCad Library Files.",
                        n.value("legacy_ref").unwrap_or("?")
                    )
                })?;
                ensure!(
                    matches.next().is_none(),
                    "Ambiguous symbol {name}. Remove conflicting library definitions."
                );
                // Several distinct qualified names can have one underscore
                // spelling. Never let another sheet reuse that lossy mapping.
                let (first, source) = files
                    .resolved
                    .entry(found.clone())
                    .or_insert_with(|| (name.clone(), file.to_owned()));
                ensure!(
                    *first == name,
                    "Ambiguous cache symbol {found} for {first} in {} and {name} in {}. Supply distinct qualified library definitions and rescan.",
                    source.display(),
                    file.display()
                );
                if !defs.contains_key(found) {
                    files.used += def.items().len()
                        + def
                            .children("symbol")
                            .map(|b| b.items().len())
                            .sum::<usize>();
                    ensure!(files.used <= 250_000, "Too many embedded symbols");
                    defs.insert(found.clone(), def.clone());
                }
                if let Node::List(fields) = &mut n {
                    fields.push(field("lib_name", found))
                }
                items.push(n)
            }
            "Wire" | "Entry" if t.len() == 3 => {
                let coords = tokens(lines.next().context("Missing line coordinates")?)?;
                ensure!(coords.len() == 4, "Bad line coordinates");
                let [x, y, u, v] = std::array::from_fn(|i| coords[i].as_str());
                let a = point("xy", x, y)?;
                let b = point("xy", u, v)?;
                let pts = list("pts", [a, b]);
                items.push(match line {
                    "Wire Wire Line" => list("wire", [pts]),
                    "Wire Bus Line" | "Entry Bus Bus" => list("bus", [pts]),
                    "Wire Notes Line" => list("polyline", [pts]),
                    "Entry Wire Line" => {
                        let delta = |a: &str, b: &str| -> Result<String> {
                            Ok((a.parse::<i32>()? - b.parse::<i32>()?).to_string())
                        };
                        list(
                            "bus_entry",
                            [
                                point("at", x, y)?,
                                point("size", &delta(u, x)?, &delta(v, y)?)?,
                            ],
                        )
                    }
                    _ => bail!("Unsupported {line}"),
                })
            }
            "Connection" | "NoConn" if t.len() == 4 && t[1] == "~" => items.push(list(
                if t[0] == "Connection" {
                    "junction"
                } else {
                    "no_connect"
                },
                [point("at", &t[2], &t[3])?],
            )),
            "Text" if (6..=9).contains(&t.len()) => {
                // A payload is always the next physical line. Preserve whitespace
                // and never skip a blank line into a subsequent wire or label.
                let text = lines
                    .next()
                    .with_context(|| format!("Missing payload for {line}"))?;
                ensure!(!text.trim().is_empty(), "Empty payload for {line}");
                items.push(
                    text_node(&t, text, file, &mut files.notes)
                        .with_context(|| format!("Invalid {line}"))?,
                );
            }
            _ => bail!("Malformed or unsupported schematic record {line}"),
        }
    }
    ensure!(
        described && lines.all(|line| line.trim().is_empty()),
        "Missing $Descr or trailing schematic records"
    );
    items.push(list("lib_symbols", defs.into_values()));
    Ok(list("kicad_sch", items))
}
