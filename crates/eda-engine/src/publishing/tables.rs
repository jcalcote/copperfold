use super::*;
type Cells = Vec<Vec<String>>;
fn cells<'a>(s: &ProjectState, kind: Kind, text: &'a str) -> Result<(Vec<&'a str>, Cells)> {
    let mut rows = Vec::<Vec<String>>::new();
    let header = match kind {
        Kind::Stack => {
            for l in s.pcb.board.stackup() {
                rows.push(vec![
                    l.name,
                    format!("{} µm", l.copper_um),
                    l.material,
                    format!("{} µm", l.dielectric_um),
                ]);
            }
            vec!["Layer", "Copper", "Material", "Below"]
        }
        Kind::DrillTable => {
            for (program, tools) in crate::export::board_drills(s)? {
                for (dia, points) in tools {
                    rows.push(vec![
                        (rows.len() + 1).to_string(),
                        program.clone(),
                        format!("{:.3}", dia as f64 / 1000.),
                        points.len().to_string(),
                    ]);
                }
            }
            vec!["Key", "Program", "Ø mm", "Hits"]
        }
        Kind::Bom => {
            for (i, line) in crate::assembly::bom_for(s, crate::assembly::job_variant(s), true)
                .iter()
                .enumerate()
            {
                rows.push(vec![
                    (i + 1).to_string(),
                    if line.fitted {
                        line.designators.len().to_string()
                    } else {
                        "DNP".into()
                    },
                    line.value.into(),
                    line.footprint.into(),
                    line.designators.join(", "),
                ]);
            }
            vec!["Item", "Qty", "Value", "Footprint", "References"]
        }
        Kind::Variants => {
            for v in s.manifest.variants.values() {
                let n = crate::assembly::bom_for(s, Some(v), false)
                    .iter()
                    .map(|r| r.designators.len())
                    .sum::<usize>();
                rows.push(vec![v.name.clone(), n.to_string(), v.description.clone()]);
            }
            vec!["Variant", "Fitted", "Description"]
        }
        _ => {
            let mut lines = text.lines();
            let header = if kind == Kind::Revisions {
                vec!["Rev", "Author", "Change"]
            } else {
                lines.next().unwrap_or("Table").split('|').collect()
            };
            for line in lines {
                rows.push(line.split('|').map(|t| t.trim().to_owned()).collect());
            }
            header
        }
    };
    Ok((header, rows))
}
fn wrap(row: &[String]) -> Cells {
    let mut lines: Cells = vec![vec![String::new(); row.len()]];
    for (i, v) in row.iter().enumerate() {
        for (j, c) in v.chars().enumerate() {
            if j / 52 >= lines.len() {
                lines.push(vec![String::new(); row.len()]);
            }
            lines[j / 52][i].push(c);
        }
    }
    lines
}
pub(super) fn ranges(s: &ProjectState, kind: Kind, first: usize) -> Vec<(usize, usize)> {
    let Ok((_, rows)) = cells(s, kind, "") else {
        return vec![(0, 0)];
    };
    let mut ranges = vec![];
    let mut start = 0;
    let mut used = 0;
    let mut capacity = first;
    for (i, row) in rows.iter().enumerate() {
        let h = wrap(row).len();
        if used + h > capacity && i > start {
            ranges.push((start, i - start));
            start = i;
            used = 0;
            capacity = 32;
        }
        used += h;
    }
    ranges.push((start, 0));
    ranges
}
pub(super) fn draw(p: &mut Page, s: &ProjectState, o: &Object, text: &str) -> Result<()> {
    let (header, rows) = cells(s, o.kind, text)?;
    let [x, y] = o.at;
    let [w, h] = o.size;
    let n = header.len();
    let table = rows
        .iter()
        .skip(o.start)
        .take(if o.rows == 0 { usize::MAX } else { o.rows });
    let mut body = vec![header.into_iter().map(str::to_owned).collect::<Vec<_>>()];
    body.extend(table.flat_map(|row| wrap(row)));
    if body.iter().any(|r| r.len() != n) {
        p.warnings.push("Table column count mismatch".into());
    }
    let (x, w) = if o.kind == Kind::Stack {
        let rh = (h / body.len() as f64).min(6.5);
        for i in 1..body.len() {
            let yy = y + i as f64 * rh;
            p.rect([x, yy], [w * 0.09, rh * 0.23], INK, "#cf803f");
            if o.start + i < rows.len() {
                p.rect([x, yy + rh * 0.23], [w * 0.09, rh * 0.77], INK, "#b2d5cc");
            }
        }
        (x + w * 0.1, w * 0.9)
    } else {
        (x, w)
    };
    let mut widths = vec![4.; n];
    for r in &body {
        for (length, t) in widths.iter_mut().zip(r) {
            *length = f64::max(*length, t.chars().count() as f64 + 2.);
        }
    }
    let total = widths.iter().sum::<f64>();
    let rh = (h / body.len() as f64).min(6.5);
    let font = (rh * 0.53).min(1.48 * w / total).min(2.8);
    if font < 1.4 {
        p.warnings
            .push(format!("{:?} too dense — widen or split the table", o.kind));
    }
    if o.start > 0 && body.len() == 1 {
        p.warnings.push("Table range is empty".into());
    }
    for (i, row) in body.iter().enumerate() {
        let mut left = x;
        let top = y + i as f64 * rh;
        for (j, chars) in widths.iter().enumerate() {
            let width = w * chars / total;
            let fill = if i == 0 {
                INK
            } else if o.kind == Kind::Stack && j == 1 {
                "#ffddb1"
            } else if i % 2 == 0 {
                "#edf3f7"
            } else {
                "white"
            };
            p.rect([left, top], [width, rh], "#a4b6c3", fill);
            if let Some(t) = row.get(j) {
                p.text(
                    [left + font * 0.45, top + rh / 2. + font * 0.35],
                    t,
                    font,
                    if i == 0 { "white" } else { INK },
                );
            }
            left += width;
        }
    }
    Ok(())
}
