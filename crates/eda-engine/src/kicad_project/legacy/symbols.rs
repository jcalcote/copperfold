use super::*;

pub(crate) fn library(data: &str) -> Result<Node> {
    let mut lines = data
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty());
    ensure!(
        matches!(
            lines.next(),
            Some("EESchema-LIBRARY Version 2.3" | "EESchema-LIBRARY Version 2.4")
        ),
        "Expected an EESchema-LIBRARY Version 2.3 or 2.4 header. Check the .lib file, or save in modern KiCad."
    );
    let mut symbols = vec![];
    let mut seen = BTreeSet::new();
    let mut budget = 0usize;
    let mut bytes = 0usize;
    loop {
        let line = lines.next().context("Missing #End Library")?;
        if line == "#End Library" {
            break;
        }
        if line.starts_with('#') {
            continue;
        }
        let mut size = line.len();
        let def = tokens(line)?;
        ensure!(def.len() == 10 && def[0] == "DEF", "Invalid DEF {line}");
        let name = def[1].strip_prefix('~').unwrap_or(&def[1]);
        let count = def[7].parse::<u16>()?;
        ensure!(
            (1..=256).contains(&count) && !name.is_empty(),
            "Invalid {name} unit count"
        );
        let mut body = vec![];
        let mut aliases = vec![name.to_owned()];
        for (key, i) in [("pin_names", 6), ("pin_numbers", 5)] {
            let mut prop = vec![];
            if i == 6 {
                prop.push(list("offset", [mil(&def[4])?]))
            }
            match def[i].as_str() {
                "N" => prop.push(field("hide", "yes")),
                "Y" => (),
                _ => bail!("Invalid {key} on {name}"),
            }
            body.push(list(key, prop));
        }
        match def[9].as_str() {
            "P" => body.push(list("power", [])),
            "N" => (),
            _ => bail!("Invalid power flag on {name}"),
        }
        let mut fields = BTreeSet::new();
        loop {
            let line = lines.next().context("Missing DRAW")?;
            if line == "DRAW" {
                break;
            }
            if line == "$FPLIST" {
                ensure!(
                    lines.any(|l| l == "$ENDFPLIST"),
                    "Missing $ENDFPLIST on {name}"
                );
                continue;
            }
            size += line.len();
            let t = tokens(line)?;
            if t[0] == "ALIAS" {
                ensure!(t.len() > 1, "Empty ALIAS");
                aliases.extend_from_slice(&t[1..]);
                continue;
            }
            ensure!((9..=10).contains(&t.len()), "Bad library field {line}");
            let idx = t[0]
                .strip_prefix('F')
                .context("Expected library field")?
                .parse()?;
            let key = prop(idx, t.get(9));
            ensure!(fields.insert(key.clone()), "Duplicate {key} on {name}");
            ensure!(
                matches!(t[5].as_str(), "H" | "V") && matches!(t[6].as_str(), "V" | "I"),
                "Bad field {line}"
            );
            body.push(list(
                "property",
                [
                    atom(key),
                    atom(&t[1]),
                    at(&t[2], &t[3], if t[5] == "V" { 90 } else { 0 })?,
                    effects(
                        &t[4],
                        t[6] == "I" || idx == 1 && def[1].starts_with('~'),
                        &t[7],
                        &t[8],
                    )?,
                ],
            ));
        }
        ensure!(
            fields.contains("Reference") && fields.contains("Value"),
            "Missing Reference or Value for {name}"
        );
        if !fields.contains("Footprint") {
            body.push(list(
                "property",
                [atom("Footprint"), atom(""), field("hide", "yes")],
            ))
        }
        let mut blocks = BTreeMap::<(u16, u16), Vec<Node>>::new();
        for u in 1..=count {
            blocks.insert((u, 1), vec![]);
        }
        loop {
            let line = lines.next().context("Missing ENDDRAW")?;
            if line == "ENDDRAW" {
                break;
            }
            size += line.len();
            let t = tokens(line)?;
            let (i, node) = drawing(&t).with_context(|| format!("{name} · {line}"))?;
            let unit = t[i].parse::<u16>()?;
            let style = t[i + 1].parse::<u16>()?;
            ensure!(
                unit <= count && style <= 2,
                "Invalid drawing selection {line}"
            );
            blocks.entry((unit, style)).or_default().push(node);
        }
        ensure!(lines.next() == Some("ENDDEF"), "Missing ENDDEF on {name}");
        bytes += size.saturating_mul(aliases.len());
        ensure!(bytes <= 32 << 20, "Expanded legacy library exceeds 32 MiB");
        budget +=
            aliases.len() * (body.len() + blocks.values().map(|b| 1 + b.len()).sum::<usize>());
        ensure!(
            budget <= 250_000,
            "Too many library objects including aliases"
        );
        for alias in aliases {
            ensure!(
                seen.insert(alias.clone()),
                "Duplicate symbol or alias {alias}. Resolve the conflicting definitions."
            );
            let mut items = vec![atom(&alias)];
            items.extend(body.clone());
            if alias != name {
                for item in &mut items {
                    if item.atom(0).ok() == Some("property")
                        && item.atom(1)? == "Value"
                        && item.atom(2)? == name
                        && let Node::List(fields) = item
                    {
                        fields[2] = atom(&alias)
                    }
                }
            }
            for ((u, s), objects) in &blocks {
                items.push(list(
                    "symbol",
                    std::iter::once(atom(format!("{alias}_{u}_{s}")))
                        .chain(objects.iter().cloned()),
                ));
            }
            symbols.push(list("symbol", items));
        }
    }
    ensure!(
        lines.next().is_none() && !symbols.is_empty(),
        "Empty or malformed legacy library"
    );
    Ok(list("kicad_symbol_lib", symbols))
}

fn drawing(t: &[String]) -> Result<(usize, Node)> {
    let (index, tag, mut data, fill) = match t[0].as_str() {
        "X" if matches!(t.len(), 12 | 13) => {
            let direction = match t[6].as_str() {
                "R" => 0,
                "U" => 90,
                "L" => 180,
                "D" => 270,
                _ => bail!("Invalid pin direction"),
            };
            let role = match t[11].as_str() {
                "I" => "input",
                "O" => "output",
                "B" => "bidirectional",
                "T" => "tri_state",
                "P" => "passive",
                "U" => "unspecified",
                "W" => "power_in",
                "w" => "power_out",
                "C" => "open_collector",
                "E" => "open_emitter",
                "N" => "no_connect",
                _ => bail!("Unknown electrical type"),
            };
            let flags = t.get(12).map_or("", String::as_str);
            let style = match flags.strip_prefix('N').unwrap_or(flags) {
                "" => "line",
                "I" => "inverted",
                "C" => "clock",
                "CI" | "IC" => "inverted_clock",
                "L" => "input_low",
                "CL" | "LC" => "clock_low",
                "V" => "output_low",
                "F" => "edge_clock_high",
                "X" => "non_logic",
                _ => bail!("Unsupported pin decoration {flags}"),
            };
            ensure!(t[5].parse::<i32>()? >= 0 && !t[2].is_empty(), "Invalid pin");
            let mut data = vec![
                atom(role),
                atom(style),
                at(&t[3], &t[4], direction)?,
                list("length", [mil(&t[5])?]),
                list("name", [atom(&t[1]), effects(&t[8], false, "C", "C")?]),
                list("number", [atom(&t[2]), effects(&t[7], false, "C", "C")?]),
            ];
            if flags.starts_with('N') {
                data.push(atom("hide"))
            }
            return Ok((9, list("pin", data)));
        }
        "T" if (9..=13).contains(&t.len()) => {
            let a = t[1].parse::<i32>()?;
            ensure!(a % 900 == 0, "Unsupported text angle");
            let h = t.get(11).map_or("C", String::as_str);
            let v = t.get(12).map_or("C", String::as_str);
            return Ok((
                6,
                list(
                    "text",
                    [
                        atom(t[8].replace('~', " ")),
                        at(&t[2], &t[3], a / 10)?,
                        effects(&t[4], t[5] != "0", h, v)?,
                    ],
                ),
            ));
        }
        "S" if t.len() == 9 => (
            5,
            "rectangle",
            vec![point("start", &t[1], &t[2])?, point("end", &t[3], &t[4])?],
            8,
        ),
        "C" if t.len() == 8 => (
            4,
            "circle",
            vec![
                point("center", &t[1], &t[2])?,
                list("radius", [mil(&t[3])?]),
            ],
            7,
        ),
        "P" if t.len() >= 10 => {
            let n = t[1].parse::<u16>()?;
            ensure!(
                t.len() == 6 + 2 * usize::from(n),
                "Wrong polyline point count"
            );
            let pts = t[5..t.len() - 1]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| point("xy", &p[0], &p[1]))
                .collect::<Result<Vec<_>>>()?;
            (2, "polyline", vec![list("pts", pts)], t.len() - 1)
        }
        "A" if matches!(t.len(), 10 | 14) => {
            let (x, y, r) = (
                t[1].parse::<i32>()?,
                t[2].parse::<i32>()?,
                t[3].parse::<i32>()?,
            );
            let (a, b) = (t[4].parse::<i16>()?, t[5].parse::<i16>()?);
            ensure!(
                x.unsigned_abs() <= 1_000_000
                    && y.unsigned_abs() <= 1_000_000
                    && r > 0
                    && r <= 1_000_000,
                "Invalid arc center or radius"
            );
            let pos = |tag: &str, angle: f64| {
                let (s, c) = (angle / 10.).to_radians().sin_cos();
                list(
                    tag,
                    [
                        atom((x as f64 + c * r as f64) * 0.0254),
                        atom((y as f64 + s * r as f64) * 0.0254),
                    ],
                )
            };
            let mid = pos(
                "mid",
                f64::from(a) + (f64::from(b) - f64::from(a)).rem_euclid(3600.) / 2.,
            );
            let (start, end) = if t.len() == 14 {
                (
                    point("start", &t[10], &t[11])?,
                    point("end", &t[12], &t[13])?,
                )
            } else {
                (pos("start", a.into()), pos("end", b.into()))
            };
            (6, "arc", vec![start, mid, end], 9)
        }
        _ => bail!("Unsupported or malformed library drawing"),
    };
    let mode = match t[fill].as_str() {
        "N" => "none",
        "F" => "outline",
        "f" => "background",
        _ => bail!("Invalid fill"),
    };
    data.push(list("stroke", [list("width", [mil(&t[index + 2])?])]));
    data.push(list("fill", [field("type", mode)]));
    Ok((index, list(tag, data)))
}
