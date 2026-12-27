use super::*;
use std::collections::HashSet;

const LIMIT: usize = 4 * 1024 * 1024;
type Table = Vec<Vec<String>>;
fn parse(text: &str) -> Result<Table, String> {
    if text.len() > LIMIT {
        return Err("Clipboard exceeds 4 MiB".into());
    }
    let mut rows = Vec::new();
    let mut width = None;
    for line in text.lines() {
        if rows.len() >= 10001 {
            return Err("Clipboard exceeds 10,000 data rows".into());
        }
        let row: Vec<_> = line.split('\t').take(129).map(String::from).collect();
        if row.len() > 128 {
            return Err("Clipboard exceeds 128 columns".into());
        }
        if width.replace(row.len()).is_some_and(|n| n != row.len()) {
            return Err(
                "Clipboard is not rectangular. Check tabs and trailing empty cells.".into(),
            );
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err("Clipboard empty. Copy tab-separated text first.".into());
    }
    Ok(rows)
}
fn tsv(rows: &[&Row], cols: &[Col], header: bool) -> Result<String, String> {
    if rows.is_empty() || cols.is_empty() {
        return Err("Select a rectangle first".into());
    }
    if rows.len() > 10000 || cols.len() > 128 {
        return Err("Copy at most 10,000 rows and 128 columns".into());
    }
    let mut out = String::new();
    if header {
        out.push_str(&cols.join("\t"));
        out.push('\n');
    }
    for row in rows {
        for (i, key) in cols.iter().enumerate() {
            let value = row.text(key);
            if value.contains(['\r', '\n', '\t']) {
                return Err("A cell contains a tab or newline. Copy a different column.".into());
            }
            if i > 0 {
                out.push('\t');
            }
            out.push_str(&value);
            if out.len() >= LIMIT {
                return Err("Copy exceeds 4 MiB".into());
            }
        }
        out.push('\n');
    }
    Ok(out)
}
fn targets(
    v: &ViewRows<'_>,
    cells: Option<&HashSet<Cell>>,
    ordinary: bool,
) -> Result<Vec<Col>, String> {
    let Some(cells) = cells else {
        if ordinary {
            return Err("Select a cell rectangle or use Smart Grid Paste for rows".into());
        }
        return Ok(v.cols.clone());
    };
    let cols: Vec<_> = v
        .cols
        .iter()
        .copied()
        .filter(|&k| cells.iter().any(|c| c.1 == k))
        .collect();
    if cols.is_empty()
        || cells.len() != cols.len() * v.selected.len()
        || v.selected
            .iter()
            .any(|&id| cols.iter().any(|&k| !cells.contains(&Cell(id, k))))
    {
        return Err("Select the same columns on every row, without holes".into());
    }
    if ordinary {
        let contiguous = |indices: Vec<usize>| indices.windows(2).all(|w| w[1] == w[0] + 1);
        if !contiguous(
            v.rows
                .iter()
                .enumerate()
                .filter_map(|(i, r)| v.selected.contains(&r.id).then_some(i))
                .collect(),
        ) || !contiguous(
            v.cols
                .iter()
                .enumerate()
                .filter_map(|(i, k)| cols.contains(k).then_some(i))
                .collect(),
        ) {
            return Err("Ordinary Paste requires one contiguous rectangle".into());
        }
    }
    Ok(cols)
}
impl Grid {
    pub fn copy(&self, ui: &egui::Ui, v: &ViewRows<'_>, header: bool) -> Result<(), String> {
        let cols = targets(v, self.cells.as_ref(), false)?;
        ui.ctx().copy_text(tsv(&v.selection(), &cols, header)?);
        Ok(())
    }
    pub fn copy_table(&self, ui: &egui::Ui, v: &ViewRows<'_>) -> Result<(), String> {
        ui.ctx().copy_text(tsv(&v.rows, &v.cols, true)?);
        Ok(())
    }
    pub fn paste(
        &mut self,
        app: &mut DesktopApp,
        v: &ViewRows<'_>,
        text: &str,
        smart: bool,
    ) -> Result<(), String> {
        if !self.edit {
            return Err("Switch to Edit mode first".into());
        }
        let (_, smart, guard) = self
            .waiting
            .take()
            .unwrap_or_else(|| (Instant::now(), smart, self.guard(app, v)));
        self.check(app, v, &guard)?;
        let cols = targets(v, self.cells.as_ref(), !smart)?;
        let rows = v.selection();
        let candidates = if self.cells.is_none() {
            KEYS.iter()
                .copied()
                .filter(|&k| cols.contains(&k) || rows.iter().all(|r| r.has(k)))
                .collect()
        } else {
            cols.clone()
        };
        let data = parse(text)?;
        let mut paste = Paste {
            guard,
            smart,
            data,
            original: cols.clone(),
            cols,
            candidates,
            header: false,
            map: vec![],
            rename: false,
            source: None,
            choose: false,
            reset: None,
            error: String::new(),
        };
        paste.initialize(rows.len());
        self.dialog = Some(Dialog::Paste(paste));
        Ok(())
    }
}
pub(super) struct Paste {
    pub guard: Guard,
    smart: bool,
    data: Table,
    original: Vec<Col>,
    cols: Vec<Col>,
    candidates: Vec<Col>,
    header: bool,
    map: Vec<(usize, Col)>,
    rename: bool,
    source: Option<usize>,
    choose: bool,
    reset: Option<Instant>,
    error: String,
}
fn header_name(s: &str) -> String {
    s.trim().to_lowercase()
}
fn proposal(
    data: &[Vec<String>],
    rows: &[&Row],
    map: &[(usize, Col)],
    rename: bool,
) -> Result<Vec<Edit>, String> {
    if data.len() != rows.len() || data.len() > 10000 {
        return Err(format!(
            "{} clipboard rows for {} selected rows. Check header and order.",
            data.len(),
            rows.len()
        ));
    }
    if data.is_empty() || map.len() != data[0].len() {
        return Err("Pair every source column with a destination attribute".into());
    }
    let mut edits = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        for &(source, key) in map {
            let value = &data[i][source];
            let identity = key == "Designator" && !rename && map.iter().any(|p| p.1 == "Value");
            if let Some(field) = row.field(key)
                && !identity
            {
                let value = if field == Field::Width {
                    expression::width_literal(value)?
                } else {
                    value.clone()
                };
                edits.push(Edit {
                    id: row.id,
                    field,
                    value,
                });
            } else if *value != row.text(key) {
                return Err(format!(
                    "Row {} · {key} does not match {}. Check order and identity.",
                    i + 1,
                    row.name
                ));
            }
        }
    }
    if edits.is_empty() {
        return Err("Map a writable attribute. Identity columns only compare.".into());
    }
    Ok(edits)
}
impl Paste {
    fn initialize(&mut self, n: usize) {
        self.cols.clone_from(&self.original);
        self.rename = false;
        self.source = None;
        self.map.clear();
        self.error.clear();
        self.header = self.smart && self.data.len() == n + 1;
        if self.header {
            self.auto();
        } else if !self.smart && self.data[0].len() == self.cols.len() {
            self.map.extend(self.cols.iter().copied().enumerate());
        }
    }
    fn auto(&mut self) {
        self.map.clear();
        self.source = None;
        if !self.header {
            return;
        }
        for (i, name) in self.data[0].iter().enumerate() {
            if let Some(&k) = self
                .cols
                .iter()
                .find(|&&k| header_name(k) == header_name(name))
                && !self.map.iter().any(|p| p.1 == k)
            {
                self.map.push((i, k));
            }
        }
    }
    fn propose(&self, rows: &[&Row]) -> Result<Vec<Edit>, String> {
        if !self.error.is_empty() {
            return Err(self.error.clone());
        }
        if self.reset.is_some() {
            return Err("Reading clipboard…".into());
        }
        if self.header {
            let mut names = HashSet::new();
            if self.data[0]
                .iter()
                .any(|s| s.trim().is_empty() || !names.insert(header_name(s)))
            {
                return Err(
                    "Duplicate or empty header. Correct the clipboard and Reset All.".into(),
                );
            }
        }
        if !self.smart && self.data[0].len() != self.cols.len() {
            return Err("Clipboard dimensions must match the selected rectangle".into());
        }
        proposal(
            &self.data[usize::from(self.header)..],
            rows,
            &self.map,
            self.rename,
        )
    }
    pub fn show(&mut self, ui: &mut egui::Ui, rows: &[&Row]) -> Result<Vec<Edit>, String> {
        ui.heading(if self.smart {
            "Smart Grid Paste"
        } else {
            "Paste · review selected rectangle"
        });
        if let Some(started) = self.reset {
            let input = ui.input_mut(|i| {
                let idx = i
                    .events
                    .iter()
                    .position(|event| matches!(event, egui::Event::Paste(_)))?;
                if let egui::Event::Paste(text) = i.events.remove(idx) {
                    Some(text)
                } else {
                    None
                }
            });
            if let Some(text) = input {
                self.reset = None;
                match parse(&text) {
                    Ok(data) => {
                        self.data = data;
                        self.initialize(rows.len());
                    }
                    Err(e) => self.error = e,
                }
            } else if started.elapsed() > Duration::from_secs(2) {
                self.reset = None;
                self.error = "Clipboard unavailable. Copy plain text and Reset All.".into();
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Clipboard · {} rows", self.data.len()));
            if self.smart
                && (ui
                    .radio_value(&mut self.header, true, "Header Row")
                    .changed()
                    | ui.radio_value(&mut self.header, false, "No Header Row")
                        .changed())
            {
                self.rename = false;
                self.auto();
            }
        });
        let h = (ui.ctx().content_rect().height() * 0.20).clamp(72., 200.);
        let width = (ui.ctx().content_rect().width() - 96.).clamp(190., 788.);
        let n = self.data[0].len();
        egui::ScrollArea::both()
            .id_salt("source table")
            .max_height(h)
            .max_width(width)
            .show_rows(ui, 22., self.data.len() + 1, |ui, range| {
                for i in range {
                    ui.horizontal(|ui| {
                        ui.add_sized([30., 22.], egui::Label::new(i.to_string()));
                        for j in 0..n {
                            let name = if i == 0 {
                                if let Some((_, dest)) = self.map.iter().find(|p| p.0 == j) {
                                    format!("{} -> {dest}", j + 1)
                                } else {
                                    format!("Column {}", j + 1)
                                }
                            } else {
                                self.data[i - 1][j].clone()
                            };
                            if ui
                                .add_sized(
                                    [145., 22.],
                                    egui::Button::selectable(self.source == Some(j), &name)
                                        .truncate(),
                                )
                                .on_hover_text(&name)
                                .clicked()
                                && self.smart
                            {
                                self.source = Some(j);
                            }
                        }
                    });
                }
            });
        if self.smart {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.header,
                        egui::Button::new("Automatically Determine Paste"),
                    )
                    .clicked()
                {
                    self.auto();
                }
                if ui
                    .add_enabled(
                        !self.map.is_empty(),
                        egui::Button::new("Undo Paste to Attribute"),
                    )
                    .clicked()
                {
                    self.map.pop();
                    self.rename = false;
                }
                if ui.button("Reset All").clicked() {
                    self.reset = Some(Instant::now());
                    self.initialize(rows.len());
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                ui.toggle_value(&mut self.choose, "Choose Visible Columns");
            });
            if self.choose {
                ui.horizontal_wrapped(|ui| {
                    for &k in &self.candidates {
                        let mut visible = self.cols.contains(&k);
                        if ui.checkbox(&mut visible, k).changed() {
                            if visible {
                                self.cols.push(k);
                            } else {
                                self.cols.retain(|&key| key != k);
                                self.map.retain(|p| p.1 != k);
                            }
                            self.rename = false;
                        }
                    }
                });
            }
            ui.label("Select a clipboard column, then click a destination heading to pair.");
        }
        if ["Designator", "Value"]
            .iter()
            .all(|&key| self.map.iter().any(|p| p.1 == key))
        {
            ui.checkbox(
                &mut self.rename,
                "Rename designators (otherwise check identity)",
            );
        }
        ui.strong(format!(
            "List View · {} destination rows in displayed order",
            rows.len()
        ));
        let data = &self.data[usize::from(self.header)..];
        egui::ScrollArea::both()
            .id_salt("proposed table")
            .max_height(h)
            .max_width(width)
            .show_rows(ui, 22., rows.len() + 1, |ui, range| {
                for i in range {
                    ui.horizontal(|ui| {
                        if i == 0 {
                            ui.add_sized([275., 22.], egui::Label::new("Document / Object / ID"));
                            for &key in &self.cols {
                                let paired = self.map.iter().find(|p| p.1 == key);
                                let title = paired
                                    .map_or_else(|| key.into(), |p| format!("{} · {key}", p.0 + 1));
                                let can = self.smart
                                    && paired.is_none()
                                    && self
                                        .source
                                        .is_some_and(|n| !self.map.iter().any(|p| p.0 == n));
                                let destination = ui
                                    .add_enabled_ui(can, |ui| {
                                        ui.add_sized([158., 22.], egui::Button::new(title))
                                    })
                                    .inner;
                                if paired.is_some() {
                                    let corner = destination.rect.left_top();
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        vec![
                                            corner,
                                            corner + Vec2::new(11., 0.),
                                            corner + Vec2::new(0., 11.),
                                        ],
                                        Color32::from_rgb(65, 158, 244),
                                        Stroke::NONE,
                                    ));
                                }
                                if destination.clicked() {
                                    self.map.push((self.source.take().unwrap(), key));
                                    self.rename = false;
                                }
                            }
                        } else {
                            let row = rows[i - 1];
                            let identity = row.identity();
                            let title = format!(
                                "{i} · {} · {} · {}",
                                &row.id.to_string()[..8],
                                row.name,
                                row.file
                            );
                            ui.add_sized([275., 22.], egui::Label::new(title).truncate())
                                .on_hover_text(identity);
                            for &key in &self.cols {
                                let original = row.text(key);
                                let new = self
                                    .map
                                    .iter()
                                    .find(|p| p.1 == key)
                                    .and_then(|p| data.get(i - 1).map(|d| &d[p.0]));
                                if let Some(new) = new
                                    && *new != original
                                {
                                    proposal_label(ui, &format!("{original} -> {new}"), 158.);
                                } else {
                                    ui.add_sized(
                                        [158., 22.],
                                        egui::Label::new(&original).truncate(),
                                    )
                                    .on_hover_text(original);
                                }
                            }
                        }
                    });
                }
            });
        self.propose(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_bounds_and_trailing_empty_values() {
        assert_eq!(parse("X\tY\t\r\nA\tB\t\r\n").unwrap()[1], ["A", "B", ""]);
        assert!(parse("a\tb\nc\n").is_err());
        assert!(parse(&"\t".repeat(128)).is_err());
        assert!(parse(&"x\n".repeat(10002)).is_err());
        assert!(parse(&"x".repeat(LIMIT + 1)).is_err());
    }
    #[test]
    fn reverse_sort_and_sparse_mapping() {
        let s = eda_engine::fixture::power_io();
        let rows = sheet_objects(&s, &s.schematic);
        let a = rows.iter().find(|r| r.name == "C1").unwrap();
        let b = rows.iter().find(|r| r.name == "C3").unwrap();
        let data = parse("C1\t{old=new}\r\nC3\t! + 1\r\n").unwrap();
        let mapping = [(0, "Designator"), (1, "Value")];
        assert!(proposal(&data, &[b, a], &mapping, false).is_err());
        let edits = proposal(&data, &[a, b], &mapping, false).unwrap();
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].value, "{old=new}");
        assert_eq!(edits[1].value, "! + 1");
        assert_eq!(proposal(&data, &[b, a], &mapping, true).unwrap().len(), 4);
        let view = ViewRows {
            rows: vec![a, &rows[5], b],
            blocked: HashSet::new(),
            selected: HashSet::from([a.id, b.id]),
            cols: vec!["Designator", "Value"],
            attrs: Default::default(),
            total: 3,
        };
        let mut cells = HashSet::from([Cell(a.id, "Value"), Cell(b.id, "Value")]);
        assert!(targets(&view, Some(&cells), true).is_err());
        assert_eq!(targets(&view, Some(&cells), false).unwrap(), ["Value"]);
        cells.insert(Cell(b.id, "Designator"));
        assert!(targets(&view, Some(&cells), false).is_err());
        assert!(targets(&view, None, true).is_err());
    }
}
