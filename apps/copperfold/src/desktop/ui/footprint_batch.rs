use super::*;
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eda_engine::generic::batch;
use std::{
    io::{Read, Write},
    ops::Range,
    path::{Path, PathBuf},
};

const PAGE: usize = 32_768;
const LIMIT_MESSAGE: &str = "Limit input to 256 CSV tables and 2 MB total.";

fn count_label(n: usize, noun: &str) -> String {
    let suffix = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{suffix}")
}

#[derive(Default)]
pub(super) struct Dialog {
    #[cfg(target_os = "linux")]
    pub(super) native_drop: Option<(egui::Pos2, Vec<PathBuf>, Vec<String>)>,
    inputs: Vec<Input>,
    tables: Vec<String>,
    selected: usize,
    row: usize,
    reveal: bool,
    target: Option<usize>,
    raw: bool,
    start: usize,
    report: Option<(ProjectRevision, batch::Preview)>,
    message: String,
}

struct Input {
    path: PathBuf,
    family: &'static str,
    id: uuid::Uuid,
}

fn family(text: &str) -> &'static str {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let Some(i) = reader
        .headers()
        .ok()
        .and_then(|h| h.iter().position(|k| k == "package_v1"))
    else {
        return "Unknown";
    };
    let mut kind = None;
    for record in reader.records().take(batch::LIMIT + 1) {
        let Ok(record) = record else { return "Unknown" };
        let key = record.get(i).unwrap_or_default();
        if *kind.get_or_insert_with(|| key.to_owned()) != key {
            return "Mixed";
        }
    }
    [
        "radial",
        "axial",
        "diode",
        "film",
        "terminal",
        "chip",
        "dip",
        "soic",
        "qfn",
        "chip_calc",
        "soic_calc",
    ]
    .into_iter()
    .find(|&k| Some(k) == kind.as_deref())
    .unwrap_or("Unknown")
}

// CSV positions count bytes. Skip physical blank lines and the LF left
// by a CRLF terminator without splitting quoted multiline records.
fn record_range(text: &str, number: usize) -> Range<usize> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut record = csv::StringRecord::new();
    for _ in 0..number {
        if !matches!(reader.read_record(&mut record), Ok(true)) {
            return 0..0;
        }
    }
    let offset = record.position().unwrap().byte() as usize;
    let end = reader.position().byte() as usize;
    let part = &text[offset..end];
    let start = end - part.trim_start_matches(['\r', '\n']).len();
    start..start + text[start..end].trim_end_matches(['\r', '\n']).len()
}

fn save_csv(path: &Path, text: &str) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("csv")),
        "Choose a new .csv file."
    );
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("Choose a folder")?)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .context("Choose a new, unused CSV filename")?;
    Ok(())
}

impl Dialog {
    fn size(&self) -> usize {
        self.tables.iter().map(String::len).sum()
    }

    fn select(&mut self, index: usize) {
        self.selected = index;
        self.row = 0;
        self.target = None;
        self.start = 0;
        self.reveal = true;
    }

    fn add(&mut self, path: PathBuf, text: String) {
        self.report = None;
        self.message.clear();
        if self.size() + text.len() > batch::MAX_BYTES || self.tables.len() >= batch::LIMIT {
            self.message = LIMIT_MESSAGE.into();
            return;
        }
        self.select(self.tables.len());
        self.inputs.push(Input {
            path,
            family: family(&text),
            id: uuid::Uuid::new_v4(),
        });
        self.tables.push(text);
    }

    fn open(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        self.report = None;
        ensure!(
            self.tables.len() + paths.len() <= batch::LIMIT,
            LIMIT_MESSAGE
        );
        let mut remaining = batch::MAX_BYTES - self.size();
        let mut pending = Vec::new();
        for path in paths {
            ensure!(
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("csv")),
                "Choose CSV files only · {}",
                path.display()
            );
            ensure!(path.is_file(), "Choose a regular file · {}", path.display());
            let mut bytes = Vec::new();
            std::fs::File::open(&path)
                .and_then(|file| file.take(remaining as u64 + 1).read_to_end(&mut bytes))
                .with_context(|| format!("Cannot read {}", path.display()))?;
            ensure!(
                bytes.len() <= remaining,
                "{LIMIT_MESSAGE} · {}",
                path.display()
            );
            remaining -= bytes.len();
            let text = String::from_utf8(bytes)
                .with_context(|| format!("Expected UTF-8 CSV · {}", path.display()))?;
            pending.push((path, text));
        }
        for (path, text) in pending {
            self.add(path, text);
        }
        Ok(())
    }

    fn intake(&mut self, paths: Vec<PathBuf>) {
        if let Err(e) = self.open(paths) {
            self.message = format!("No files added · {e:#}");
        }
    }

    fn replace(&mut self, text: String) {
        self.report = None;
        if self.size() - self.tables[self.selected].len() + text.len() > batch::MAX_BYTES {
            self.message = format!("Edit rejected · {LIMIT_MESSAGE}");
            return;
        }
        self.message.clear();
        self.inputs[self.selected].family = family(&text);
        self.tables[self.selected] = text;
    }

    fn fields(&mut self, ui: &mut egui::Ui) -> bool {
        let text = &self.tables[self.selected];
        if text.len() > PAGE * 8 {
            return false;
        }
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let Ok(headers) = reader.headers().cloned() else {
            return false;
        };
        if headers.len() > 100
            || headers
                .iter()
                .any(|h| h.len() > 80 || h.contains(['\n', '\r']))
        {
            return false;
        }
        let Ok(mut rows) = reader
            .records()
            .take(batch::LIMIT + 1)
            .collect::<Result<Vec<_>, _>>()
        else {
            return false;
        };
        if rows.is_empty()
            || rows.len() > batch::LIMIT
            || rows.iter().any(|r| r.iter().any(|v| v.len() > 512))
        {
            return false;
        }
        self.row = self.row.min(rows.len() - 1);
        let previous = self.row;
        let mut changed = false;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("row")
                .selected_text(format!("Row {} of {}", self.row + 2, rows.len() + 1))
                .show_ui(ui, |ui| {
                    let name = headers.iter().position(|k| k == "designation").unwrap_or(1);
                    for (i, r) in rows.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.row,
                            i,
                            format!(
                                "{} · {}",
                                i + 2,
                                r.get(name)
                                    .unwrap_or_default()
                                    .replace(['\r', '\n'], " ")
                                    .chars()
                                    .take(54)
                                    .collect::<String>()
                            ),
                        );
                    }
                });
            if ui
                .add_enabled(
                    rows.len() < batch::LIMIT,
                    egui::Button::new("Duplicate row"),
                )
                .clicked()
            {
                rows.insert(self.row + 1, rows[self.row].clone());
                self.row += 1;
                changed = true;
            }
            if ui
                .add_enabled(rows.len() > 1, egui::Button::new("Delete row"))
                .clicked()
            {
                rows.remove(self.row);
                self.row = self.row.min(rows.len() - 1);
                changed = true;
            }
        });
        if previous != self.row {
            self.start = 0;
        }
        let mut cells = rows[self.row].iter().map(String::from).collect::<Vec<_>>();
        egui::ScrollArea::both()
            .id_salt(("fields", self.selected, self.row))
            .max_height(155.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new(("dimensions", self.selected, self.row))
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        for (i, (key, val)) in headers.iter().zip(&mut cells).enumerate() {
                            let label = match key {
                                "package_v1" => "Package".into(),
                                "below_face_um" => "Below face".into(),
                                "calculation.density" => "Density".into(),
                                _ => {
                                    let mut label = key
                                        .trim_start_matches("calculation.")
                                        .trim_end_matches("_um")
                                        .replace(['.', '_'], " ");
                                    if let Some(first) = label.get_mut(..1) {
                                        first.make_ascii_uppercase();
                                    }
                                    label
                                }
                            };
                            ui.label(label).on_hover_text(key);
                            if key == "package_v1" {
                                ui.label(val.as_str());
                            } else if key == "calculation.density" {
                                egui::ComboBox::from_id_salt("density")
                                    .selected_text(val.as_str())
                                    .show_ui(ui, |ui| {
                                        for option in ["all", "most", "nominal", "least"] {
                                            changed |= ui
                                                .selectable_value(val, option.into(), option)
                                                .changed();
                                        }
                                    });
                            } else {
                                changed |= ui
                                    .add(egui::TextEdit::singleline(val).desired_width(112.))
                                    .changed();
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });
        if changed {
            rows[self.row] = csv::StringRecord::from(cells);
            let mut out = csv::Writer::from_writer(Vec::new());
            out.write_record(&headers).unwrap();
            for r in &rows {
                out.write_record(r).unwrap();
            }
            self.replace(String::from_utf8(out.into_inner().unwrap()).unwrap());
        }
        true
    }
}
impl DesktopApp {
    pub(super) fn footprint_batch_dialog(&mut self, ctx: &egui::Context) {
        let (Some(mut d), Some(state), Some(rev)) = (
            self.footprint_batch.take(),
            self.state.as_ref(),
            self.revision,
        ) else {
            return;
        };
        if d.report.as_ref().is_some_and(|(v, _)| *v != rev) {
            d.report = None;
            d.message = "Project changed. Preview again.".into();
        }
        let mut close = false;
        let mut apply = false;
        let modal = surface::dialog(ctx, "footprint_batch").show(ctx, |ui| {
            (apply, close) = d.contents(ui, state, rev);
        });
        if apply {
            let n = d.report.as_ref().unwrap().1.created;
            if self.execute_result(Command::GenerateFootprints {
                tables: d.tables.clone(),
            }) {
                self.status = format!(
                    "Generated {} · Configure Generic > Package from dimensions > Project variants",
                    count_label(n, "project footprint")
                );
                return;
            }
            d.report = None;
            d.message = self.status.clone();
        }
        if !close && !modal.should_close() {
            self.footprint_batch = Some(d);
        }
    }
}

impl Dialog {
    fn raw_editor(&mut self, ui: &mut egui::Ui, target: Option<usize>) {
        use egui::text::{CCursor, CCursorRange};
        let text = &self.tables[self.selected];
        let range = target.map(|row| record_range(text, row));
        if let Some(r) = &range {
            self.start = r.start / PAGE * PAGE;
            if r.end > self.start + PAGE {
                self.start = r.start;
            }
        }
        self.start = text.floor_char_boundary(self.start.min(text.len()));
        ui.horizontal(|ui| {
            ui.label("Raw CSV · Paste or edit records");
            if self.start > 0 || text.len() > PAGE {
                if ui
                    .add_enabled(self.start > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.start = text.ceil_char_boundary(self.start.saturating_sub(PAGE));
                }
                if ui
                    .add_enabled(self.start + PAGE < text.len(), egui::Button::new("Next"))
                    .clicked()
                {
                    self.start = text.floor_char_boundary(self.start + PAGE);
                }
                ui.label(format!(
                    "Bytes {}–{} of {}",
                    self.start + 1,
                    (self.start + PAGE).min(text.len()),
                    text.len()
                ));
            }
        });
        let end = text.floor_char_boundary((self.start + PAGE).min(text.len()));
        let mut page = text[self.start..end].to_owned();
        let id = ui.make_persistent_id(("raw", self.start));
        if let Some(r) = range {
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            let cursor = |i| CCursor::new(text[self.start..end.min(i)].chars().count());
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(cursor(r.end), cursor(r.start))));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        egui::ScrollArea::vertical()
            .id_salt("csv")
            .max_height(155.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut page)
                    .id(id)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(8)
                    .show(ui);
                if target.is_some()
                    && let Some(c) = edit.cursor_range
                {
                    let rect = edit
                        .galley
                        .pos_from_cursor(c.primary)
                        .translate(edit.galley_pos.to_vec2());
                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                }
                if edit.response.changed() {
                    let mut next = self.tables[self.selected].clone();
                    next.replace_range(self.start..end, &page);
                    self.replace(next);
                }
            });
    }

    fn input_list(&mut self, ui: &mut egui::Ui) {
        let area = egui::Frame::group(ui.style())
            .fill(ui.visuals().extreme_bg_color)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Package Type");
                    ui.add_space(42.);
                    ui.strong("File Name");
                });
                self.file_rows(ui);
            })
            .response
            .rect;
        self.drop_files(ui, area);
    }
    fn file_rows(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("files")
            .max_height(76.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.tables.is_empty() {
                    ui.label(
                        "Add CSV files or choose Add template. Use Edit raw CSV to paste a table.",
                    );
                }
                for i in 0..self.inputs.len() {
                    let input = &self.inputs[i];
                    let name = input.path.file_name().unwrap_or_default().to_string_lossy();
                    let path = input.path.display().to_string();
                    let source = if path == name { "Template" } else { &path };
                    let label =
                        format!("{:>3}   {:<10}  {name}   ·   {source}", i + 1, input.family);
                    let label = egui::RichText::new(label.replace(['\r', '\n'], " ")).monospace();
                    let button = egui::Button::selectable(i == self.selected, label)
                        .right_text("")
                        .truncate();
                    let response = ui
                        .add_sized([ui.available_width(), 18.], button)
                        .on_hover_text(path);
                    if self.reveal && self.selected == i {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        self.select(i);
                    }
                }
            });
    }
    fn drop_paths(&mut self, mut paths: Vec<PathBuf>) {
        let mut seen = std::collections::HashSet::new();
        paths.retain(|p| {
            seen.insert(p.clone()) && !self.inputs.iter().any(|input| input.path == *p)
        });
        if paths.is_empty() {
            self.message = "Files already in input list.".into();
        } else {
            self.intake(paths);
        }
    }

    fn drop_files(&mut self, ui: &mut egui::Ui, area: egui::Rect) {
        #[cfg(target_os = "linux")]
        if let Some((point, paths, errors)) = self.native_drop.take() {
            if !errors.is_empty() {
                self.report = None;
                self.message = format!("No files added · {}", errors.join("\n"));
            } else if area.contains(point) && !egui::Popup::is_any_open(ui.ctx()) {
                self.drop_paths(paths);
            } else {
                self.message =
                    "No files added · Drop CSV files over the input list or use Add Files.".into();
            }
            return;
        }
        let dropped = ui.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .collect::<Vec<_>>()
        });
        if !dropped.is_empty() {
            let point = ui.input(|i| i.pointer.hover_pos());
            #[cfg(target_os = "linux")]
            let point = match ui.input(|i| i.viewport().inner_rect) {
                Some(rect) => windows::release_position(ui.ctx().pixels_per_point())
                    .map(|p| p - rect.min.to_vec2()),
                None => point,
            };
            if point.is_some_and(|p| area.contains(p)) && !egui::Popup::is_any_open(ui.ctx()) {
                self.drop_paths(dropped);
            } else {
                self.message =
                    "No files added · Drop CSV files over the input list or use Add Files.".into();
            }
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("Add template", |ui| {
                for (name, text) in batch::templates() {
                    if ui.button(name.replace("_calc", " · calculated")).clicked() {
                        self.add(format!("{name}.csv").into(), text);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Template help", Self::template_help);
            self.file_buttons(ui);
        });
    }
    fn template_help(ui: &mut egui::Ui) {
        ui.set_width(410.);
        ui.strong("One package_v1 type per UTF-8 CSV");
        ui.label("Keep all template headers once, in any order. Use a distinct designation or revision for each variant. The header is record 1.");
        ui.label("Dimensions use unsigned integer µm. Leave unknown optional limits blank. Use true or false for polarity. Enter drawing references in source fields.");
        ui.label("Below face · blank keeps the envelope, 0 generates a surface model. For through-hole leads enter the tail including the board thickness.");
        ui.label("Density · chip_calc and soic_calc support most, nominal, least or all three. Limit the batch to 256 outputs after expansion.");
        ui.label("Save CSV writes a new file. Generate updates the project library. Use Save All to persist it.");
    }
    fn file_buttons(&mut self, ui: &mut egui::Ui) {
        if ui.button("Add Files…").clicked()
            && let Some(paths) = crate::desktop::file_dialog()
                .add_filter("CSV", &["csv"])
                .pick_files()
        {
            self.intake(paths);
        }
        ui.add_enabled_ui(!self.tables.is_empty(), |ui| {
            if ui.button("Save CSV…").clicked()
                && let Some(path) = crate::desktop::file_dialog()
                    .add_filter("CSV", &["csv"])
                    .set_file_name(format!(
                        "{}-draft.csv",
                        self.inputs[self.selected]
                            .path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                    ))
                    .save_file()
            {
                self.message = match save_csv(&path, &self.tables[self.selected]) {
                    Ok(()) => format!("Saved CSV · {}", path.display()),
                    Err(e) => format!("CSV save failed · {e:#}"),
                };
            }
            if ui.button("Remove").clicked() {
                self.tables.remove(self.selected);
                self.inputs.remove(self.selected);
                self.select(self.selected.saturating_sub(1));
                self.report = None;
                self.message.clear();
            }
        });
    }
    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        state: &eda_model::ProjectState,
        rev: ProjectRevision,
    ) -> (bool, bool) {
        ui.set_width(760.);
        ui.heading("Footprints Batch Generator");
        ui.label("Project footprint library  ·  CSV in µm  ·  Check template dimensions against the package drawing.");
        if ui.input(|i| i.viewport().inner_rect.is_some()) {
            ui.label(
                "Drop CSV files into the list or use Add Files. Use one package type per file.",
            );
        } else {
            ui.label("Use Add Files or paste into Edit raw CSV. Use one package type per file.");
        }
        self.input_list(ui);
        self.reveal = false;
        self.controls(ui);

        let target = self.target.take();
        egui::ScrollArea::vertical()
            .id_salt("detail")
            .auto_shrink([false, false])
            .max_height(212.)
            .show(ui, |ui| {
                self.detail(ui, target);
            });
        self.review(ui, state, rev)
    }
    fn detail(&mut self, ui: &mut egui::Ui, target: Option<usize>) {
        if self.tables.is_empty() {
            ui.label("For three density levels choose chip calculated or soic calculated.");
            return;
        }
        let input = &self.inputs[self.selected];
        let id = input.id;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.raw, "Edit raw CSV").changed() {
                self.start = 0;
            }
            ui.strong(format!("CSV {} · {}", self.selected + 1, input.family));
            let path = input.path.display().to_string();
            ui.add(egui::Label::new(path.replace(['\r', '\n'], " ")).truncate())
                .on_hover_text(path);
        });
        // Bound a single paste before egui attempts to lay out its glyphs.
        if ui.input_mut(|i| {
            let before = i.events.len();
            i.events
                .retain(|event| !matches!(event,egui::Event::Paste(s) if s.len()>PAGE));
            i.events.len() != before
        }) {
            self.report = None;
            self.message = "Paste exceeds 32 KiB · Use Add Files for large tables.".into();
        }
        ui.push_id(id, |ui| {
            if self.raw || !self.fields(ui) {
                self.raw = true;
                self.raw_editor(ui, target);
            }
        });
        ui.small("Below face (µm) · blank = envelope only, 0 = surface model, 3000 = 3 mm through-hole leads");
    }
    fn review(
        &mut self,
        ui: &mut egui::Ui,
        state: &eda_model::ProjectState,
        rev: ProjectRevision,
    ) -> (bool, bool) {
        ui.separator();
        let mut target = None;
        let mut ready = false;
        if let Some((_, p)) = &self.report {
            ready = p.errors == 0 && p.created > 0;
            let hint = if p.errors > 0 {
                "Select an error to correct it."
            } else if ready {
                "Ready to generate."
            } else {
                "All footprints already exist."
            };
            ui.strong(format!(
                "{} new  ·  {} existing or repeated  ·  {}     {hint}",
                p.created,
                p.rows.len() - p.created - p.errors,
                count_label(p.errors, "error")
            ));
        } else {
            ui.strong("Preview all tables to enable Generate.");
        }
        egui::ScrollArea::vertical()
            .id_salt("report")
            .auto_shrink([false, false])
            .max_height(96.)
            .show(ui, |ui| {
                if let Some((_, p)) = &self.report {
                    for r in &p.rows {
                        let color = if r.status == "error" {
                            Color32::ORANGE
                        } else {
                            ui.visuals().text_color()
                        };
                        let message = r.message.chars().take(500).collect::<String>();
                        let label = format!(
                            "CSV {}   row {}    {}    {}",
                            r.table,
                            r.row,
                            r.status,
                            message.replace(['\r', '\n'], " ")
                        );
                        if ui
                            .add(
                                egui::Button::selectable(
                                    r.table == self.selected + 1
                                        && r.row == self.row + 2
                                        && !self.raw,
                                    egui::RichText::new(label).color(color),
                                )
                                .truncate(),
                            )
                            .on_hover_text(message)
                            .clicked()
                        {
                            target = Some((r.table - 1, r.row));
                        }
                    }
                }
            });
        if let Some((index, row)) = target {
            self.select(index);
            self.row = row.saturating_sub(2);
            self.target = Some(row);
            if row == 1 {
                self.raw = true;
            }
        }
        ui.separator();
        let status = if self.message.is_empty() {
            format!(
                "{}  ·  {} of 2,000,000 bytes  ·  Up to 256 results",
                count_label(self.tables.len(), "table"),
                self.size()
            )
        } else {
            self.message.clone()
        };
        ui.add(egui::Label::new(status.replace(['\r', '\n'], " ")).truncate())
            .on_hover_text(status);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.tables.is_empty(), egui::Button::new("Preview"))
                .clicked()
            {
                self.message.clear();
                self.report = match batch::preview(state, &self.tables) {
                    Ok(p) => Some((rev, p)),
                    Err(e) => {
                        self.message = e.to_string();
                        None
                    }
                };
            }
            let apply = ui
                .add_enabled(ready, egui::Button::new("Generate"))
                .clicked();
            let close = ui.button("Cancel").clicked();
            (apply, close)
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn intake_is_atomic_and_export_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = |s: &str| dir.path().join(s);
        let first = path("a.csv");
        let second = path("b.csv");
        let mut d = Dialog::default();
        d.add("original.csv".into(), "original".into());
        fs::write(&first, "package_v1\nchip\n").unwrap();
        for (bytes, problem) in [
            (vec![0xff], "UTF-8"),
            (vec![b'a'; batch::MAX_BYTES], "2 MB"),
        ] {
            fs::write(&second, bytes).unwrap();
            d.report = Some((ProjectRevision::new_session(), Default::default()));
            d.intake(vec![first.clone(), second.clone()]);
            assert!(d.message.contains(problem));
            assert!(d.report.is_none());
            assert_eq!(d.tables, ["original"]);
            assert_eq!(d.selected, 0);
        }
        fs::write(&second, "sample").unwrap();
        d.open(vec![first.clone(), second.clone()]).unwrap();
        assert_eq!(d.selected, 2);
        assert_eq!(d.inputs[1].family, "chip");
        assert_eq!(d.inputs[2].family, "Unknown");
        assert!(save_csv(&first, "other").is_err());
        assert_eq!(fs::read_to_string(&first).unwrap(), d.tables[1]);
        assert!(save_csv(&path("project.edaproj"), "other").is_err());
        save_csv(&path("new.csv"), &d.tables[d.selected]).unwrap();
        assert_eq!(fs::read_to_string(path("new.csv")).unwrap(), "sample");
        assert!(save_csv(&path("new.csv"), "second").is_err());
        assert_eq!(fs::read_to_string(path("new.csv")).unwrap(), "sample");
    }

    #[test]
    fn drop_retry_keeps_drafts_and_same_named_distinct_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("A µ/parts.csv");
        let b = dir.path().join("B/parts.csv");
        for p in [&a, &b] {
            fs::create_dir(p.parent().unwrap()).unwrap();
        }
        fs::write(&a, "first").unwrap();
        let mut d = Dialog::default();
        d.drop_paths(vec![a.clone(), b.clone()]);
        assert!(d.message.contains("parts.csv"));
        assert!(d.inputs.is_empty());
        fs::write(&b, "second").unwrap();
        d.drop_paths(vec![a.clone(), b.clone(), a.clone()]);
        assert_eq!(d.tables, ["first", "second"]);
        d.replace("edited".into());
        d.drop_paths(vec![a, b]);
        assert_eq!(d.tables, ["first", "edited"]);
    }

    #[test]
    fn quoted_record_locations_follow_csv_and_trim_only_terminators() {
        let text = "label,package_v1\r\n\"é\r\npart\",chip\r\n\r\n  \"x\",dip\r\n";
        assert_eq!(family(text), "Mixed");
        assert_eq!(&text[record_range(text, 1)], "label,package_v1");
        assert_eq!(&text[record_range(text, 2)], "\"é\r\npart\",chip");
        assert_eq!(&text[record_range(text, 3)], "  \"x\",dip");
        for (name, text) in batch::templates() {
            assert_eq!(family(&text), name);
        }
    }

    #[test]
    fn narrow_dialog_keeps_controls_and_focuses_report_record() {
        let ctx = egui::Context::default();
        let state = eda_engine::fixture::empty_project("size");
        let rev = ProjectRevision::new_session();
        let mut d = Dialog::default();
        d.add("first.csv".into(), batch::templates()["chip"].clone());
        let text = "package_v1,designation\nchip,\"test\npart\"\ndip,fix this\n";
        d.add(
            format!("/tmp/{}/first.csv", "long/".repeat(150)).into(),
            text.into(),
        );
        d.raw = true;
        d.report = Some((rev, batch::preview(&state, &d.tables).unwrap()));
        let size = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(950., 700.));
        let frame = |d: &mut Dialog, events| {
            let mut bounds = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(size),
                    events,
                    ..Default::default()
                },
                |ui| {
                    bounds = surface::dialog(ui.ctx(), "footprint_batch")
                        .show(ui.ctx(), |ui| d.contents(ui, &state, rev))
                        .response
                        .rect;
                },
            );
            out.textures_delta.clear();
            bounds
        };
        frame(&mut d, vec![]);
        d.target = Some(3);
        let bounds = frame(&mut d, vec![]);
        assert!(size.contains_rect(bounds), "{bounds:?}");
        frame(&mut d, vec![egui::Event::Paste("chip,corrected".into())]);
        assert_eq!(d.tables[1], text.replace("dip,fix this", "chip,corrected"));
        assert!(d.report.is_none());
    }
}
