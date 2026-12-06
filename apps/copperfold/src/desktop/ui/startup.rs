//! Project-free desktop and shared local PCB project creation form.
use super::{DesktopApp, preferences::Preferences, sheet_page::PageFormat};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::path::{Path, PathBuf};

pub(super) struct NewProject {
    name: String,
    location: String,
}

impl Default for NewProject {
    fn default() -> Self {
        let location = directories::UserDirs::new()
            .map(|d| {
                d.document_dir()
                    .unwrap_or(d.home_dir())
                    .join("Copperfold Projects")
            })
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            name: "New PCB Project".into(),
            location: location.display().to_string(),
        }
    }
}

impl NewProject {
    pub(super) fn destination(&self) -> Result<PathBuf> {
        let name = self.name.trim();
        let filename = crate::manifest_filename(name)?;
        ensure!(
            !self.location.trim().is_empty(),
            "Choose a project location"
        );
        let folder = Path::new(self.location.trim()).join(name);
        ensure!(
            !folder.try_exists()?,
            "Folder already exists: {}",
            folder.display()
        );
        Ok(folder.join(filename))
    }

    pub(super) fn create(&self, format: &PageFormat) -> Result<PathBuf> {
        let path = self.destination()?;
        let folder = path.parent().context("missing project folder")?;
        std::fs::create_dir_all(folder.parent().context("missing parent folder")?)?;
        std::fs::create_dir(folder).with_context(|| format!("creating {}", folder.display()))?;
        let mut state = eda_engine::fixture::empty_project(self.name.trim());
        let sheet = &mut state.schematic.sheets[0];
        sheet.width = format.width;
        sheet.height = format.height;
        sheet.page = format.style.clone();
        eda_format::project_io::save_all(&path, &state)?;
        Ok(path)
    }

    pub(super) fn dialog(&mut self, ctx: &egui::Context, open: &mut bool) -> bool {
        let mut create = false;
        egui::Window::new("Create Project")
            .open(open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label("Local Projects · PCB");
                ui.label("Project name");
                ui.text_edit_singleline(&mut self.name);
                ui.label("Parent folder");
                let hint = "Copperfold creates a folder here with the project’s name and saves the project files inside it.";
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.location).on_hover_text(hint);
                    if ui.button("Browse…").on_hover_text(hint).clicked()
                        && let Some(p) = rfd::FileDialog::new().set_title("Choose parent folder").pick_folder()
                    {
                        self.location = p.display().to_string();
                    }
                });
                let path = self.destination();
                match &path {
                    Ok(p) => {
                        ui.label("Project file to create");
                        ui.label(p.display().to_string())
                    },
                    Err(e) => ui.colored_label(ui.visuals().warn_fg_color, e.to_string()),
                };
                create = ui
                    .add_enabled(path.is_ok(), egui::Button::new("Create"))
                    .clicked();
            });
        create
    }
}

#[derive(Default)]
pub(crate) struct Startup {
    editor: Option<Box<DesktopApp>>,
    new_project: NewProject,
    creating: bool,
    error: String,
}

impl eframe::App for Startup {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if let Some(editor) = &mut self.editor {
            editor.ui(ui, frame);
            return;
        }
        let mut open = false;
        egui::Panel::top("file").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    ui.menu_button("New", |ui| {
                        if ui.button("Project…").clicked() {
                            self.creating = true;
                            ui.close();
                        }
                    });
                    if ui.button("Open Project…").clicked() {
                        open = true;
                        ui.close();
                    }
                });
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Projects");
            ui.horizontal(|ui| {
                if ui.button("New Project…").clicked() {
                    self.creating = true;
                }
                open |= ui.button("Open Project…").clicked();
            });
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
        });
        let path = if self.creating && self.new_project.dialog(ui.ctx(), &mut self.creating) {
            match Preferences::load().and_then(|p| self.new_project.create(&p.new_sheet)) {
                Ok(p) => {
                    self.creating = false;
                    Some(p)
                }
                Err(e) => {
                    self.error = format!("{e:#}");
                    None
                }
            }
        } else if open {
            super::super::pick_project(None)
        } else {
            None
        };
        if let Some(p) = path {
            match super::super::open_visible(&p) {
                Ok(Some((client, host))) => {
                    self.editor = Some(Box::new(DesktopApp::new(client, host)))
                }
                Ok(None) => (),
                Err(e) => self.error = format!("Could not open {}: {e:#}", p.display()),
            }
        }
    }
}
