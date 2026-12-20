//! Prepare the proposed output in memory. Only Finish creates files.
use crate::desktop::surface;
use eda_engine::kicad_project::{Conversion, convert_schematic};
use eda_model::ProjectState;
use eframe::egui;
use std::path::{Path, PathBuf};

struct Preview {
    state: ProjectState,
    report: Conversion,
    link: Option<(String, eda_model::Track)>,
}
#[derive(Default)]
pub(super) struct ImportWizard {
    pub open: bool,
    schematic_only: bool,
    link: Option<(String, eda_model::Track)>,
    repair: bool,
    accept_micro: bool,
    pending: Option<std::thread::JoinHandle<anyhow::Result<Preview>>>,
    source: String,
    destination: String,
    preview: Option<(ProjectState, Conversion)>,
    error: String,
}

fn needs_review(notice: &str) -> bool {
    [
        "Review custom rule ",
        "Rule area ",
        "Skipped a rule area",
        "Review unsupported class pattern",
        "Incomplete fabrication minima",
        "Review individual blind",
        "Class ",
    ]
    .iter()
    .any(|prefix| notice.starts_with(prefix))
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
        let dialog = surface::dialog(ctx, "KiCad import wizard").show(ctx, |ui| {
            self.contents(ui, &mut finished);
        });
        if dialog.should_close() || finished.is_some() {
            *self = Self::default();
        }
        finished
    }
    fn contents(&mut self, ui: &mut egui::Ui, finished: &mut Option<PathBuf>) {
        surface::title(ui, "Import Wizard", surface::Size::Review);
        ui.strong("KiCad Design Files");
        ui.label("Import schematics and linked library parts into a new project. Review board changes before finishing.");
        ui.separator();
        if self.pending.as_ref().is_some_and(|p| p.is_finished()) {
            match self
                .pending
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Import worker stopped")))
            {
                Ok(Preview {
                    state,
                    report,
                    link,
                }) => {
                    self.destination = Path::new(self.source.trim())
                        .with_file_name(format!("{}-Copperfold", state.manifest.name))
                        .display()
                        .to_string();
                    self.link = link;
                    self.repair = false;
                    self.accept_micro = false;
                    self.preview = Some((state, report));
                }
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        if self.pending.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading design and checking connectivity…");
            });
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        } else if let Some((state, report)) = &self.preview {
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
            if let Some(summary) = &report.board_summary {
                ui.strong(summary);
                let review = report.notices.iter().filter(|s| needs_review(s)).count();
                if review > 0 {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("Constraint messages requiring manual review · {review}"),
                    );
                }
                if let Some((label, _)) = &self.link {
                    ui.checkbox(&mut self.repair, label);
                }
                if report.microvias > 0 {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("{} microvias · separate drill program", report.microvias),
                    );
                    ui.checkbox(
                        &mut self.accept_micro,
                        "Review microvia stack and dimensions before fabrication",
                    );
                }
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
                    let mut notices: Vec<_> = report.notices.iter().collect();
                    notices.sort_by_key(|n| !needs_review(n));
                    for notice in notices {
                        if needs_review(notice) {
                            ui.colored_label(ui.visuals().warn_fg_color, notice);
                        } else {
                            ui.label(notice);
                        }
                    }
                });
            let mut back = false;
            ui.horizontal(|ui| {
                back = ui.button("Back").clicked();
                if ui
                    .add_enabled(
                        available && (report.microvias == 0 || self.accept_micro),
                        egui::Button::new("Finish"),
                    )
                    .clicked()
                {
                    let mut output = state.clone();
                    if self.repair
                        && let Some((_, track)) = &self.link
                    {
                        output.pcb.tracks.push(track.clone());
                        output.pcb.revision += 1;
                    }
                    match crate::save_import(folder, &output) {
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
            ui.checkbox(
                &mut self.schematic_only,
                "Schematics only (start with an empty PCB)",
            );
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
                    let project = PathBuf::from(self.source.trim());
                    let only = self.schematic_only;
                    self.error.clear();
                    self.pending = Some(std::thread::spawn(move || {
                        let convert = if only {
                            convert_schematic
                        } else {
                            eda_engine::kicad_project::convert_project
                        };
                        let (state, report) = convert(&project)?;
                        let link = if only || report.drc_count != 1 {
                            None
                        } else {
                            eda_engine::kicad_project::suggested_link(&state)
                        };
                        Ok(Preview {
                            state,
                            report,
                            link,
                        })
                    }));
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
