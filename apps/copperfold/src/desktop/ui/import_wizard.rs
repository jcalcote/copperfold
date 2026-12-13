//! Prepare the proposed output in memory. Only Finish creates files.
use eda_engine::kicad_project::{Conversion, convert_schematic};
use eda_model::ProjectState;
use eframe::egui;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct ImportWizard {
    pub open: bool,
    source: String,
    destination: String,
    preview: Option<(ProjectState, Conversion)>,
    error: String,
}

impl ImportWizard {
    pub fn menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Import Wizard…").clicked() {
            self.open = true;
            ui.close();
        }
    }
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        let mut finished = None;
        let dialog = egui::Modal::new(egui::Id::unique("KiCad import wizard")).show(ctx, |ui| {
            self.contents(ui, &mut finished);
        });
        if dialog.should_close() || finished.is_some() {
            *self = Self::default();
        }
        finished
    }
    fn contents(&mut self, ui: &mut egui::Ui, finished: &mut Option<PathBuf>) {
        ui.set_width(540.);
        ui.heading("Import Wizard");
        ui.strong("KiCad Design Files");
        ui.label("Convert schematics and linked library parts. The new PCB starts empty. Use Update PCB Document to transfer the design.");
        ui.separator();
        if let Some((state, report)) = &self.preview {
            ui.strong("Proposed project structure");
            ui.label(format!(
                "{} sheets · {} instances · {} physical components",
                report.documents, report.occurrences, report.components
            ));
            let comparison = format!(
                "Connected groups · {} matched · {} schematic · {} PCB",
                report.matching_groups, report.schematic_groups, report.pcb_groups
            );
            if report.matching_groups == report.schematic_groups
                && report.matching_groups == report.pcb_groups
            {
                ui.label(comparison);
            } else {
                ui.colored_label(ui.visuals().warn_fg_color, comparison);
            }
            ui.label("New project folder");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.destination).desired_width(425.));
                if ui
                    .button("Browse…")
                    .on_hover_text("Choose the parent of the new project folder")
                    .clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.destination = folder.join(&state.manifest.name).display().to_string();
                }
            });
            let folder = Path::new(self.destination.trim());
            let available = !self.destination.trim().is_empty() && !folder.exists();
            if !available {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Choose a new folder. Existing projects are never overwritten.",
                );
            }
            egui::ScrollArea::vertical()
                .max_height(260.)
                .show(ui, |ui| {
                    ui.strong(format!("{}.edaproj", state.manifest.name));
                    for document in &state.manifest.documents {
                        ui.label(&document.path);
                    }
                    ui.separator();
                    ui.strong(format!("Import messages ({})", report.notices.len()));
                    for notice in &report.notices {
                        ui.label(notice);
                    }
                });
            let mut back = false;
            ui.horizontal(|ui| {
                back = ui.button("Back").clicked();
                if ui
                    .add_enabled(available, egui::Button::new("Finish"))
                    .clicked()
                {
                    match crate::save_import(folder, state) {
                        Ok(path) => {
                            *finished = Some(path);
                            ui.close();
                        }
                        Err(err) => self.error = format!("{err:#}"),
                    }
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
            if back {
                self.preview = None;
                self.error.clear();
            }
        } else {
            ui.label("KiCad project (.kicad_pro) with matching schematic and PCB");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.source).desired_width(425.));
                if ui.button("Browse…").clicked()
                    && let Some(file) = rfd::FileDialog::new()
                        .add_filter("KiCad project", &["kicad_pro"])
                        .pick_file()
                {
                    self.source = file.display().to_string();
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.source.trim().is_empty(), egui::Button::new("Next"))
                    .clicked()
                {
                    let project = Path::new(self.source.trim());
                    match convert_schematic(project) {
                        Ok((state, report)) => {
                            self.error.clear();
                            self.destination = project
                                .with_file_name(format!("{}-Copperfold", state.manifest.name))
                                .display()
                                .to_string();
                            self.preview = Some((state, report));
                        }
                        Err(err) => self.error = format!("{err:#}"),
                    }
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
    }
}
