//! Project-free desktop and shared local PCB project creation form.
use super::{DesktopApp, preferences::Preferences, sheet_page::PageFormat};
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::path::{Path, PathBuf};

pub(super) struct NewProject {
    name: String,
    location: String,
    git: bool,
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
            git: false,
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
        if self.git {
            eda_engine::vcs::Repo::new(&path).init().with_context(|| {
                format!(
                    "Created {} but Git setup failed. Open the project to retry",
                    path.display()
                )
            })?;
        }
        Ok(path)
    }

    pub(super) fn dialog(&mut self, ctx: &egui::Context, open: &mut bool) -> bool {
        let mut create = false;
        surface::tool("Create Project")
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
                ui.checkbox(&mut self.git,"Use Git version control").on_hover_text("Use an enclosing repository or create a local one. Review and commit from Projects.");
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

fn recent_file() -> Result<PathBuf> {
    Ok(Preferences::path()?.with_file_name("recent-projects.json"))
}

fn read_recent(path: &Path) -> Result<Vec<PathBuf>> {
    match std::fs::read(path) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn remember_project(manifest: &Path) -> Result<Vec<PathBuf>> {
    let path = recent_file()?;
    let dir = path.parent().context("Missing preferences directory")?;
    std::fs::create_dir_all(dir)?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    let mut recent = read_recent(&path)?;
    recent.retain(|p| p != manifest);
    recent.insert(0, manifest.to_owned());
    recent.truncate(12);
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(file.as_file_mut(), &recent)?;
    file.persist(&path)?;
    Ok(recent)
}

pub(super) fn recent_choices(ui: &mut egui::Ui, recent: &[PathBuf]) -> Option<PathBuf> {
    let mut chosen = None;
    for path in recent {
        if ui.button(path.display().to_string()).clicked() {
            chosen = Some(path.clone());
        }
    }
    chosen
}

#[derive(Default)]
pub(crate) struct Startup {
    editor: Option<Box<DesktopApp>>,
    opening: Option<Opening>,
    new_project: NewProject,
    import_wizard: super::import_wizard::ImportWizard,
    creating: bool,
    recent: Option<Vec<PathBuf>>,
    error: String,
}

type Session = (super::Client, Option<super::Host>);

struct Opening {
    path: PathBuf,
    recovery: std::sync::mpsc::Receiver<(String, std::sync::mpsc::Sender<bool>)>,
    worker: std::thread::JoinHandle<Result<Option<Session>>>,
}

impl Opening {
    fn start(path: PathBuf) -> Self {
        let (send, recovery) = std::sync::mpsc::channel();
        let source = path.clone();
        let worker = std::thread::spawn(move || {
            super::super::open_visible(&source, |message| {
                let (reply, answer) = std::sync::mpsc::channel();
                send.send((message, reply)).is_ok() && answer.recv().unwrap_or(false)
            })
        });
        Self {
            path,
            recovery,
            worker,
        }
    }
}

impl Startup {
    pub(crate) fn opening(path: PathBuf) -> Self {
        Self {
            opening: Some(Opening::start(path)),
            ..Default::default()
        }
    }

    fn loading(&mut self, ui: &mut egui::Ui) {
        let loading = self.opening.as_ref().unwrap();
        // Keep native prompts on the window thread, including on macOS.
        if let Ok((message, reply)) = loading.recovery.try_recv() {
            let answer = rfd::MessageDialog::new()
                .set_title("Interrupted Save All")
                .set_description(message)
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            let _ = reply.send(answer == rfd::MessageDialogResult::Yes);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.4);
                ui.spinner();
                ui.heading("Opening project…");
                ui.label(loading.path.display().to_string());
            });
        });
        ui.ctx().request_repaint();
        if !loading.worker.is_finished() {
            return;
        }
        let loading = self.opening.take().unwrap();
        let result = loading
            .worker
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Project loader stopped")));
        let message = match result {
            Ok(Some((client, host))) => {
                if let Some(editor) = &mut self.editor {
                    // An attached agent may have changed the old project while we waited.
                    if editor.revision.is_none() || editor.document_status() != editor.revision {
                        editor.status =
                            "Current project changed during open. Review it and try again.".into();
                        return;
                    }
                    editor.activate_project(client.record.manifest_path.clone(), client, host);
                } else {
                    let mut editor = DesktopApp::new(client, host);
                    editor.recent_projects =
                        remember_project(&editor.client.record.manifest_path).unwrap_or_default();
                    self.editor = Some(Box::new(editor));
                }
                self.error.clear();
                return;
            }
            Ok(None) => "Open cancelled".into(),
            Err(e) => format!("Could not open {}: {e:#}", loading.path.display()),
        };
        if let Some(editor) = &mut self.editor {
            editor.status = message;
        } else {
            self.error = message;
        }
    }
}

impl eframe::App for Startup {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.opening.is_some() {
            if ui.ctx().input(|i| i.viewport().close_requested()) && self.editor.is_some() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.opening = None;
                return;
            }
            self.loading(ui);
            return;
        }
        if let Some(editor) = &mut self.editor {
            editor.ui(ui, frame);
            if let Some(path) = editor.open_requested.take() {
                self.opening = Some(Opening::start(path));
                ui.ctx().request_repaint();
            }
            if editor.documents.project_closed {
                self.recent = Some(editor.recent_projects.clone());
                self.editor = None;
                ui.ctx().request_repaint();
            }
            return;
        }
        let mut open = false;
        let recent = self.recent.get_or_insert_with(|| {
            recent_file()
                .and_then(|p| read_recent(&p))
                .unwrap_or_default()
        });
        let mut selected = None;
        egui::Panel::top("file").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    ui.menu_button("New", |ui| {
                        if ui.button("Project…").clicked() {
                            self.creating = true;
                            ui.close();
                        }
                    });
                    self.import_wizard.menu(ui);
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
            if !recent.is_empty() {
                ui.separator();
                ui.heading("Recent Projects");
                selected = recent_choices(ui, recent);
            }
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
        });
        let path = if let Some(path) = self.import_wizard.show(ui.ctx()) {
            Some(path)
        } else if self.creating && self.new_project.dialog(ui.ctx(), &mut self.creating) {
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
            selected
        };
        if let Some(p) = path {
            self.opening = Some(Opening::start(p));
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Opening;

    #[test]
    fn loading_reuses_the_visible_session_and_releases_the_lock() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("test.edaproj");
        let start = || Opening::start(path.clone()).worker.join().unwrap();
        assert!(start().is_err());
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("test"))
            .unwrap();
        let (client, owner) = start().unwrap().unwrap();
        assert!(owner.is_some());
        let (attached, other) = start().unwrap().unwrap();
        assert!(other.is_none());
        assert_eq!(attached.record.session_id, client.record.session_id);
        drop(owner);
        assert!(start().unwrap().unwrap().1.is_some());
    }
}
