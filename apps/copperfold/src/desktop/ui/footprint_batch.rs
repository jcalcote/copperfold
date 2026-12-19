use super::*;
use crate::desktop::surface;
use eda_engine::generic::batch;
use std::io::Read;

#[derive(Default)]
pub(super) struct Dialog {
    names: Vec<String>,
    tables: Vec<String>,
    selected: usize,
    row: usize,
    raw: bool,
    report: Option<(ProjectRevision, batch::Preview)>,
    message: String,
}
impl Dialog {
    fn add(&mut self, name: String, text: String) {
        self.report = None;
        self.message.clear();
        self.row = 0;
        self.selected = self.tables.len();
        self.names.push(name);
        self.tables.push(text);
    }
    fn fields(&mut self, ui: &mut egui::Ui) -> bool {
        let text = &self.tables[self.selected];
        if text.len() > batch::MAX_BYTES {
            return false;
        }
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let Ok(headers) = reader.headers().cloned() else {
            return false;
        };
        if headers.len() > 100 {
            return false;
        }
        let Ok(mut rows) = reader
            .records()
            .take(batch::LIMIT + 1)
            .collect::<Result<Vec<_>, _>>()
        else {
            return false;
        };
        if rows.is_empty() || rows.len() > batch::LIMIT {
            return false;
        }
        self.row = self.row.min(rows.len() - 1);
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
                            format!("{} · {}", i + 2, r.get(name).unwrap_or_default()),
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
        let mut cells = rows[self.row].iter().map(String::from).collect::<Vec<_>>();
        egui::ScrollArea::vertical()
            .id_salt(("fields", self.selected, self.row))
            .max_height(185.)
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
            self.tables[self.selected] = String::from_utf8(out.into_inner().unwrap()).unwrap();
            self.report = None;
            self.message.clear();
        }
        true
    }
    fn open(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        let mut text = String::new();
        std::fs::File::open(path)?
            .take(batch::MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)?;
        if self.tables.iter().map(String::len).sum::<usize>() + text.len() > batch::MAX_BYTES
            || self.tables.len() >= batch::LIMIT
        {
            return Err(std::io::Error::other("Limit input to 256 tables and 2 MB"));
        }
        self.add(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            text,
        );
        Ok(())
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
                    "Generated {n} project footprints · Configure Generic → Project variants"
                );
                return;
            }
            d.message = self.status.clone();
        }
        if !close && !modal.should_close() {
            self.footprint_batch = Some(d);
        }
    }
}

impl Dialog {
    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        state: &eda_model::ProjectState,
        rev: ProjectRevision,
    ) -> (bool, bool) {
        let mut close = false;
        let mut apply = false;
        ui.set_width(760.);
        ui.heading("Footprints Batch Generator");
        ui.label("Project footprint library  ·  CSV in µm  ·  Check examples against the package drawing.");
        ui.horizontal(|ui| {
            if ui.button("Add Files…").clicked()
                && let Some(paths) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .pick_files()
            {
                for path in paths {
                    if let Err(e) = self.open(&path) {
                        self.message = format!("{} · {e}", path.display());
                        break;
                    }
                }
            }
            ui.menu_button("Add template", |ui| {
                for (name, text) in batch::templates() {
                    if ui.button(name.replace("_calc", " · calculated")).clicked() {
                        self.add(format!("{name}.csv"), text);
                        ui.close();
                    }
                }
            });
            if !self.tables.is_empty() {
                if ui.button("Save CSV…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("CSV", &["csv"])
                        .set_file_name(&self.names[self.selected])
                        .save_file()
                {
                    self.message = match std::fs::write(path, &self.tables[self.selected]) {
                        Ok(()) => "Saved CSV".into(),
                        Err(e) => e.to_string(),
                    };
                }
                if ui.button("Remove").clicked() {
                    self.names.remove(self.selected);
                    self.tables.remove(self.selected);
                    self.selected = self.selected.saturating_sub(1);
                    self.report = None;
                    self.message.clear();
                }
            }
        });
        if self.tables.is_empty() {
            ui.add_space(16.);
            ui.label("Start with a template or add CSV files. Use one package type per table.");
            ui.label("For three density levels choose chip calc or soic calc.");
        } else {
            egui::ComboBox::from_id_salt("batch_files")
                .selected_text(format!(
                    "{} · {}",
                    self.selected + 1,
                    self.names[self.selected]
                ))
                .show_ui(ui, |ui| {
                    for (i, name) in self.names.iter().enumerate() {
                        ui.selectable_value(&mut self.selected, i, format!("{} · {name}", i + 1));
                    }
                });
            ui.checkbox(&mut self.raw, "Edit raw CSV");
            if self.raw || !self.fields(ui) {
                egui::ScrollArea::both()
                    .id_salt("csv")
                    .max_height(112.)
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut self.tables[self.selected])
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(4),
                            )
                            .changed()
                        {
                            self.report = None;
                            self.message.clear();
                        }
                    });
            }
            ui.small("Below face (µm)  ·  blank = envelope only, 0 = surface model, 3000 = 3 mm through-hole leads");
            ui.small("Density  ·  all, most, nominal or least. Change designation or revision for a new variant.");
            if ui.button("Preview").clicked() {
                self.message.clear();
                self.report = match batch::preview(state, &self.tables) {
                    Ok(p) => Some((rev, p)),
                    Err(e) => {
                        self.message = e.to_string();
                        None
                    }
                };
            }
        }
        if let Some((_, p)) = &self.report {
            ui.separator();
            ui.strong(format!(
                "{} new   ·   {} existing or repeated   ·   {} errors",
                p.created,
                p.rows.len() - p.created - p.errors,
                p.errors
            ));
            egui::ScrollArea::vertical()
                .max_height(170.)
                .show(ui, |ui| {
                    for r in &p.rows {
                        let color = if r.status == "error" {
                            Color32::ORANGE
                        } else {
                            ui.visuals().text_color()
                        };
                        if ui
                            .selectable_label(
                                false,
                                egui::RichText::new(format!(
                                    "CSV {}   row {}    {}    {}",
                                    r.table, r.row, r.status, r.message
                                ))
                                .color(color),
                            )
                            .clicked()
                        {
                            self.selected = r.table - 1;
                            self.row = r.row.saturating_sub(2);
                        }
                    }
                });
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        ui.separator();
        ui.horizontal(|ui| {
            apply = ui
                .add_enabled(
                    self.report
                        .as_ref()
                        .is_some_and(|(_, p)| p.errors == 0 && p.created > 0),
                    egui::Button::new("Generate"),
                )
                .clicked();
            close = ui.button("Cancel").clicked();
        });

        (apply, close)
    }
}
