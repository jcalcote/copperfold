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
            for group in drills::groups(s)? {
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    group.program,
                    format!("{:.3}", group.width),
                    group
                        .length
                        .map_or_else(|| "Round".into(), |l| format!("Slot {l:.3}")),
                    group.hits.len().to_string(),
                ]);
            }
            vec!["Key", "Program", "Tool mm", "Shape / L mm", "Hits"]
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
    paginate(&rows, &[first])
}
fn paginate(rows: &Cells, limits: &[usize]) -> Vec<(usize, usize)> {
    let mut ranges = vec![];
    let mut start = 0;
    let mut used = 0;
    let mut capacity = limits[0];
    for (i, row) in rows.iter().enumerate() {
        let h = wrap(row).len();
        if used + h > capacity && i > start {
            ranges.push((start, i - start));
            start = i;
            used = 0;
            capacity = limits.get(ranges.len()).copied().unwrap_or(32);
        }
        used += h;
    }
    ranges.push((start, 0));
    ranges
}
// A standalone table must cover the source, unless its author explicitly
// labels it as an extract. Older paginated books have no ID, so use just
// their ranged objects as the implicit series for that kind.
fn complete(d: &Drawing, o: &Object, count: usize) -> bool {
    if o.table_id == 0 && o.start == 0 && o.rows == 0 {
        return true;
    }
    let mut ranges = Vec::new();
    for t in d.sheets.iter().flat_map(|sh| &sh.items).filter(|t| {
        t.kind == o.kind
            && t.table_id == o.table_id
            && !t.subset
            && (t.table_id != 0 || t.start != 0 || t.rows != 0)
            && (!matches!(o.kind, Kind::Custom | Kind::Revisions) || t.text == o.text)
    }) {
        ranges.push((
            t.start,
            if t.rows == 0 {
                count
            } else {
                t.start.saturating_add(t.rows).min(count)
            },
        ));
    }
    ranges.sort_unstable();
    let mut next = 0;
    for (start, end) in ranges {
        if start != next || end < start {
            return false;
        }
        next = end;
    }
    next == count
}
pub(super) fn draw(
    p: &mut Page,
    s: &ProjectState,
    o: &Object,
    text: &str,
    d: &Drawing,
    frames: &mut pdf::Frames,
) -> Result<()> {
    let (header, rows) = cells(s, o.kind, text)?;
    if !o.subset && !complete(d, o, rows.len()) {
        p.warnings.push(format!("{:?} table {} has missing or overlapping rows. Check ranges or mark an intentional subset.",o.kind,o.table_id));
    }
    let [x, y] = o.at;
    let [w, h] = o.size;
    let n = header.len();
    let table = rows
        .iter()
        .skip(o.start)
        .take(if o.rows == 0 { usize::MAX } else { o.rows });
    let mut body = vec![header.into_iter().map(str::to_owned).collect::<Vec<_>>()];
    if o.subset {
        body[0][0].push_str(" (subset)");
    }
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
            if let Some(t) = row.get(j).filter(|t| !t.trim().is_empty()) {
                let start = p.svg.len();
                p.text(
                    [left + font * 0.45, top + rh / 2. + font * 0.35],
                    t,
                    font,
                    if i == 0 { "white" } else { INK },
                );
                frames.add(
                    &p.svg[start..],
                    [left, top],
                    [width, rh],
                    format!("{:?} row {} column {}", o.kind, i + 1, j + 1),
                );
            }
            left += width;
        }
    }
    Ok(())
}

impl Drawing {
    /// Preserve user sheets and other objects when a schedule contracts.
    pub fn reflow(&mut self, source: &ProjectState, page: usize, index: usize) -> Result<()> {
        let o = self
            .sheets
            .get(page)
            .and_then(|s| s.items.get(index))
            .context("Select a schedule")?;
        ensure!(
            matches!(o.kind, Kind::Bom | Kind::DrillTable | Kind::Stack)
                && !o.subset
                && o.start == 0,
            "Choose the first table of a complete schedule"
        );
        let kind = o.kind;
        let id = o.table_id;
        let mut state = source.clone();
        state.output_job.variant_id = self.variant;
        let (_, rows) = cells(&state, kind, "")?;
        let mut spans = vec![];
        let mut next = 1;
        for (p, sheet) in self.sheets.iter().enumerate() {
            for (i, t) in sheet
                .items
                .iter()
                .enumerate()
                .filter(|(_, t)| t.kind == kind)
            {
                next = next.max(t.table_id.saturating_add(1));
                if t.table_id == id
                    && !t.subset
                    && (id != 0 || t.start != 0 || t.rows != 0 || (p, i) == (page, index))
                {
                    ensure!(
                        t.start != 0 || (p, i) == (page, index),
                        "Ambiguous table series. Assign separate table IDs first."
                    );
                    spans.push((t.start, p, i));
                }
            }
        }
        spans.sort_unstable();
        let capacities = spans
            .iter()
            .map(|&(_, p, i)| {
                ((self.sheets[p].items[i].size[1] / 4.5).floor() as usize)
                    .saturating_sub(1)
                    .max(1)
            })
            .collect::<Vec<_>>();
        let parts = paginate(&rows, &capacities);
        ensure!(id != 0 || next < u32::MAX, "No available table ID");
        ensure!(
            self.sheets.len() + parts.len().saturating_sub(spans.len()) <= 256,
            "Too many continuation sheets"
        );
        let series = if id == 0 { next } else { id };
        for (n, (start, rows)) in parts.iter().copied().enumerate() {
            let t = if let Some(&(_, p, i)) = spans.get(n) {
                &mut self.sheets[p].items[i]
            } else {
                let mut new = DrawingSheet::blank(&format!("{kind:?} · continued"));
                let mut table = Object::new(kind, [14., 25.]);
                table.size = [268., 150.];
                new.items.push(table);
                self.sheets.push(new);
                &mut self.sheets.last_mut().unwrap().items[0]
            };
            t.table_id = series;
            t.start = start;
            t.rows = rows;
        }
        let mut unused = spans
            .into_iter()
            .skip(parts.len())
            .map(|(_, p, i)| (p, i))
            .collect::<Vec<_>>();
        unused.sort_unstable();
        for (p, i) in unused.into_iter().rev() {
            self.sheets[p].items.remove(i);
        }
        Ok(())
    }
}
