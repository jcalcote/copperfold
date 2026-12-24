//! Shared local template browser for startup and editor.
mod defaults;
pub(super) use defaults::{BomReview, DrawingReview, JobReview};
pub(super) mod storage;
use super::{parameters::Grid, preferences::Preferences};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use storage::Preview;
use storage::{Catalog, Entry};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Visibility {
    #[default]
    Both,
    Local,
    Server,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Settings {
    #[serde(default)]
    registry: defaults::Registry,
    folder: String,
    visibility: Visibility,
}
impl Settings {
    fn load() -> Result<Self> {
        Ok(Preferences::load()?.templates)
    }
    fn require_current(&self, read: impl Fn() -> Result<Self>) -> Result<()> {
        ensure!(
            self.enabled()
                && &read().context("Cannot verify template settings. Reopen Preferences.")? == self,
            "Template settings changed. Cancel and reopen Preferences to review the current folder and visibility."
        );
        Ok(())
    }
    fn same_folder(&self, other: &Self) -> bool {
        self.folder == other.folder && self.visibility == other.visibility
    }
    fn enabled(&self) -> bool {
        !self.folder.is_empty() && self.visibility != Visibility::Server
    }
}
#[derive(Default)]
struct Browser {
    source: Option<Settings>,
    worker: Option<std::thread::JoinHandle<Catalog>>,
    catalog: Catalog,
}
impl Browser {
    fn refresh(&mut self, s: &Settings) {
        self.source = Some(s.clone());
        self.catalog = Default::default();
        self.worker = s.enabled().then(|| {
            let root = PathBuf::from(&s.folder);
            std::thread::spawn(move || storage::discover(&root))
        });
    }
    fn poll(&mut self, ui: &mut egui::Ui) {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.catalog = self
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Catalog {
                    messages: vec!["Discovery stopped".into()],
                    ..Default::default()
                });
        }
        if self.worker.is_some() {
            ui.spinner();
            ui.ctx().request_repaint();
        } else if self.catalog.entries.is_empty() {
            ui.weak("No local PCB projects found.");
        }
        for m in &self.catalog.messages {
            ui.colored_label(ui.visuals().warn_fg_color, m);
        }
    }
}
impl Preview {
    fn contents(&mut self, ui: &mut egui::Ui, name: Option<&str>) {
        ui.label(format!("Source · {}", self.entry.path.display()));
        ui.weak("Inspect project and attachment contents for confidential data before sharing.");
        egui::ScrollArea::vertical()
            .id_salt("copy inventory")
            .max_height(125.)
            .show(ui, |ui| {
                ui.strong("Files to copy");
                for (from, to) in self.targets(name) {
                    if !self.optional.contains(&from) {
                        ui.label(if from == to {
                            from
                        } else {
                            format!("{from} to {to}")
                        });
                    }
                }
                if !self.optional.is_empty() {
                    ui.strong("Supporting files · select to include");
                    for n in &self.optional {
                        let mut include = self.selected.contains(n);
                        if ui.checkbox(&mut include, n).changed() {
                            if include {
                                self.selected.insert(n.clone());
                            } else {
                                self.selected.remove(n);
                            }
                        }
                    }
                }
                if !self.omitted.is_empty() {
                    ui.collapsing("Excluded files and folders", |ui| {
                        for n in &self.omitted {
                            ui.weak(n);
                        }
                    });
                }
            });
    }
}

fn source_row(ui: &mut egui::Ui, selected: bool, text: &str) -> egui::Response {
    ui.add(
        egui::Button::selectable(selected, (text, egui::Atom::grow()))
            .wrap()
            .min_size(egui::vec2(ui.available_width(), 22.)),
    )
}

enum Choice {
    Empty,
    Starter,
    Local(Entry),
    Refresh,
}
#[derive(Default)]
pub(super) struct Picker {
    browser: Browser,
    preview: Option<Box<Preview>>,
    pending: Option<Choice>,
    load_error: Option<String>,
    settings: Settings,
}
impl Picker {
    pub fn start(&mut self, settings: Settings) {
        self.browser.refresh(&settings);
        self.settings = settings;
    }
    pub fn selection(&self) -> Option<PathBuf> {
        self.preview.as_ref().map(|p| p.entry.path.clone())
    }
    pub fn mode(&self) -> Option<bool> {
        self.preview.as_ref()?.state.manifest.managed()
    }
    pub fn has_preview(&self) -> bool {
        self.preview.is_some()
    }
    pub fn ready(&self) -> bool {
        self.pending.is_none() && self.load_error.is_none()
    }
    pub fn copy(
        &self,
        path: &Path,
        name: &str,
        parameters: &Grid,
        managed: bool,
        hook: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        let preview = self.preview.as_ref().context("Select a project template")?;
        ensure!(
            Preferences::load()?.templates == self.settings,
            "Template preferences changed. Reopen Create Project."
        );
        preview.copy_mode(
            path,
            Some((name, &parameters.rows)),
            Some(managed),
            |staged| {
                hook(staged)?;
                self.settings.require_current(Settings::load)
            },
        )?;
        Ok(())
    }
    pub fn controls(
        &mut self,
        ui: &mut egui::Ui,
        starter: &mut bool,
        params: &mut Grid,
        name: &str,
        error: &mut String,
    ) {
        let mut action = None;
        let mut discard = false;
        if self.pending.is_some() {
            ui.label("Discard edited parameters and attachment choices to change template?");
            ui.horizontal(|ui| {
                discard = ui.button("Discard changes").clicked();
                if ui.button("Stay").clicked() {
                    self.pending = None;
                }
            });
            if discard {
                action = self.pending.take();
            }
        } else {
            egui::CollapsingHeader::new(egui::RichText::new("PCB").strong())
                .default_open(true)
                .show(ui, |ui| {
                    let empty = self.ready() && !*starter && self.preview.is_none();
                    if source_row(ui, empty, "<Empty>").clicked() && !empty {
                        action = Some(Choice::Empty);
                    }
                    let selected = self.ready() && *starter;
                    if source_row(ui, selected, "Copperfold starter")
                        .on_hover_text(
                            "Schematic, PCB, symbol and footprint libraries and Output Job",
                        )
                        .clicked()
                        && !selected
                    {
                        action = Some(Choice::Starter);
                    }
                    if self.settings.enabled() {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Button::new((
                                    crate::desktop::surface::gutter("Local"),
                                    egui::RichText::new("Local").strong(),
                                ))
                                .sense(egui::Sense::hover())
                                .frame(false),
                            );
                            if ui.button("Refresh").clicked() {
                                action = Some(Choice::Refresh);
                            }
                        });
                        self.browser.poll(ui);
                        ui.indent("local templates", |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("pcb templates")
                                .max_height(130.)
                                .show(ui, |ui| {
                                    for e in &self.browser.catalog.entries {
                                        let selected = self.ready()
                                            && self
                                                .preview
                                                .as_ref()
                                                .is_some_and(|p| p.entry.path == e.path);
                                        let label = e.label(&self.settings.folder);
                                        if source_row(ui, selected, &label)
                                            .on_hover_text(e.path.display().to_string())
                                            .clicked()
                                            && !selected
                                        {
                                            action = Some(Choice::Local(e.clone()))
                                        }
                                    }
                                });
                        });
                    }
                });
        }
        if let Some(choice) = action {
            self.choose(choice, discard, starter, params, error);
        }
        if let Some(message) = &self.load_error {
            ui.colored_label(ui.visuals().error_fg_color, message);
            ui.strong(
                "Create disabled. Select a project template, starter or <Empty> to continue.",
            );
        } else if let Some(p) = &mut self.preview {
            p.contents(ui, Some(name.trim()));
        } else if *starter {
            ui.small("Copperfold starter bypasses document defaults.");
        }
    }

    fn choose(
        &mut self,
        choice: Choice,
        discard: bool,
        starter: &mut bool,
        params: &mut Grid,
        error: &mut String,
    ) {
        // A failed selection must never leave the previous project creatable.
        // Explicitly choosing the previous source can restore its edits if
        // the same reviewed files are still available and closed.
        error.clear();
        let same = match (&choice, &self.preview) {
            (Choice::Empty, None) => !*starter,
            (Choice::Starter, None) => *starter,
            (Choice::Local(entry), Some(previous)) => entry.path == previous.entry.path,
            _ => false,
        };
        if same {
            if let Some(previous) = &self.preview
                && let Err(e) = previous.recheck()
            {
                self.load_error = Some(format!("{e:#}"));
            } else {
                self.load_error = None;
            }
            return;
        }
        let dirty = if let Some(p) = &self.preview {
            !p.selected.is_empty() || p.parameters().as_ref().ok() != Some(&params.rows)
        } else {
            !params.rows.is_empty()
        };
        if dirty && !discard {
            self.pending = Some(choice);
            return;
        }
        let mut rows = vec![];
        let mut preview = None;
        let use_starter = matches!(choice, Choice::Starter);
        let refresh = matches!(choice, Choice::Refresh);
        match choice {
            Choice::Refresh => self.browser.refresh(&self.settings),
            Choice::Local(e) => match Preview::load(e).and_then(|p| Ok((p.parameters()?, p))) {
                Ok((r, p)) => {
                    rows = r;
                    preview = Some(Box::new(p));
                }
                Err(e) => {
                    self.load_error = Some(format!("{e:#}"));
                    return;
                }
            },
            _ => {}
        }
        *starter = use_starter;
        self.preview = preview;
        *params = Grid::default();
        params.rows = rows;
        if !refresh {
            self.load_error = None;
        }
    }
}

pub(super) struct EditRequest {
    preview: Preview,
    settings: Settings,
}
impl EditRequest {
    pub fn path(&self) -> &Path {
        &self.preview.entry.path
    }
    pub fn check(&self) -> Result<()> {
        self.preview.isolated()?;
        self.settings.require_current(Settings::load)
    }
}

#[derive(Default)]
pub(super) struct Manager {
    browser: Browser,
    selected: Vec<usize>,
    defaults: bool,
    sheets: defaults::Editor,
    add: Option<(Box<Preview>, String)>,
    delete: Vec<Entry>,
    message: String,
    pub edit: Option<Box<EditRequest>>,
}
#[derive(Clone, Copy)]
enum Action {
    Refresh,
    Add,
    Edit,
    Delete,
    CommitAdd,
    CommitDelete,
}
impl Manager {
    fn perform(
        &mut self,
        a: Action,
        s: &Settings,
        read: impl Fn() -> Result<Settings>,
    ) -> Result<()> {
        let check = || s.require_current(&read);
        check()?;
        let entries = || {
            self.selected
                .iter()
                .map(|&i| self.browser.catalog.entries[i].clone())
                .collect::<Vec<_>>()
        };
        match a {
            Action::Delete => {
                self.delete = entries();
                return Ok(());
            }
            Action::Edit => {
                let p = Preview::load(entries().remove(0))?;
                p.isolated()?;
                check()?;
                self.edit = Some(Box::new(EditRequest {
                    preview: p,
                    settings: s.clone(),
                }));
                return Ok(());
            }
            Action::Add => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PCB Project", &eda_format::native::PROJECT.0)
                    .pick_file()
                {
                    let entry = Entry::read(path, &mut (32 * 1024 * 1024))?;
                    let name = entry
                        .path
                        .file_stem()
                        .unwrap()
                        .to_str()
                        .context("Invalid name")?
                        .to_owned();
                    let preview = Preview::load(entry)?;
                    check()?;
                    self.add = Some((Box::new(preview), name));
                }
                return Ok(());
            }
            Action::CommitAdd => {
                let (preview, name) = self.add.as_ref().unwrap();
                ensure!(
                    !name.contains(['/', '\\']) && !name.starts_with('.'),
                    "Choose a single new folder name"
                );
                eda_engine::release::check_names(std::slice::from_ref(name))?;
                let root = Path::new(&s.folder);
                ensure!(root.is_dir(), "Choose an existing templates folder");
                let path = root
                    .join(name)
                    .join(preview.entry.path.file_name().unwrap());
                preview.copy(&path, None, |_| check())?;
                self.message = format!("Added {}", path.display());
            }
            Action::CommitDelete => {
                storage::delete(&self.delete, check)?;
                self.message = "Selected manifests deleted. Other files remain.".into();
            }
            Action::Refresh => {}
        }
        self.add = None;
        self.delete.clear();
        self.selected.clear();
        self.browser.refresh(s);
        Ok(())
    }
    fn actions(ui: &mut egui::Ui, count: usize, action: &mut Option<Action>) {
        if ui
            .add_enabled(count == 1, egui::Button::new("Edit"))
            .clicked()
        {
            *action = Some(Action::Edit)
        }
        if ui
            .add_enabled(count > 0, egui::Button::new("Delete…"))
            .clicked()
        {
            *action = Some(Action::Delete)
        }
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, s: &mut Settings, saved: &Settings) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.defaults, false, "Templates");
            ui.selectable_value(&mut self.defaults, true, "Defaults");
        });
        if self.defaults {
            if !s.same_folder(saved) {
                ui.label("Apply folder and visibility changes before reviewing defaults.");
            } else if s.visibility == Visibility::Server {
                ui.weak("Local defaults hidden · Server templates unavailable.");
            } else {
                self.sheets.controls(ui, s, saved, None);
            }
            return;
        }
        ui.label("Templates visibility");
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut s.visibility, Visibility::Both, "Server & Local");
            ui.radio_value(&mut s.visibility, Visibility::Local, "Local Only");
            ui.radio_value(&mut s.visibility, Visibility::Server, "Server Only");
        });
        if s.visibility != Visibility::Local {
            ui.weak("Server templates are unavailable.");
        }
        ui.label("Local Templates folder");
        ui.text_edit_singleline(&mut s.folder);
        ui.horizontal(|ui| {
            if ui.button("Browse…").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                if let Some(t) = p.to_str() {
                    s.folder = t.into();
                } else {
                    self.message = "Choose a UTF-8 path".into();
                }
            }
            if ui.button("Clear").clicked() {
                s.folder.clear();
            }
        });
        if self
            .browser
            .source
            .as_ref()
            .is_none_or(|old| !old.same_folder(s))
        {
            *self = Self::default();
            self.browser.source = Some(s.clone());
            if s.same_folder(saved) {
                self.browser.refresh(s);
            } else {
                self.browser.source = None;
            }
        }
        if !s.same_folder(saved) {
            ui.label("Apply changes before managing files.");
            return;
        }
        if s.visibility != Visibility::Server && self.add.is_none() && self.delete.is_empty() {
            self.sheets.controls(ui, s, saved, Some(&mut self.browser));
            if self.sheets.pending() {
                self.selected.clear();
                return;
            }
        }
        if s != saved {
            ui.label("Apply changes before managing project files.");
            return;
        }
        if !s.enabled() {
            return;
        }
        ui.weak("File operations take effect immediately. Cancel cannot undo them. Apply preference changes before Edit.");
        let mut a = None;
        if let Some((p, name)) = &mut self.add {
            ui.label("New template folder");
            ui.text_edit_singleline(name);
            ui.label(format!(
                "Destination · {}",
                Path::new(&s.folder)
                    .join(&*name)
                    .join(p.entry.path.file_name().unwrap())
                    .display()
            ));
            p.contents(ui, None);
            if ui.button("Confirm Add").clicked() {
                a = Some(Action::CommitAdd)
            }
            if ui.button("Cancel Add").clicked() {
                self.add = None;
            }
        } else if !self.delete.is_empty() {
            ui.strong("Delete only these project manifests? Other files and folders remain.");
            for e in &self.delete {
                ui.label(e.path.display().to_string());
            }
            if ui.button("Confirm Delete").clicked() {
                a = Some(Action::CommitDelete)
            }
            if ui.button("Cancel Delete").clicked() {
                self.delete.clear();
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Refresh").clicked() {
                    a = Some(Action::Refresh)
                }
                ui.menu_button("Add", |ui| {
                    if ui.button("Local PCB Project…").clicked() {
                        a = Some(Action::Add);
                        ui.close();
                    }
                });
                Self::actions(ui, self.selected.len(), &mut a);
            });
            ui.strong("Local · PCB Projects");
            self.browser.poll(ui);
            for (i, e) in self.browser.catalog.entries.iter().enumerate() {
                let selected = self.selected.contains(&i);
                let row = ui.selectable_label(selected, e.label(&s.folder));
                if row.clicked() || (row.secondary_clicked() && !selected) {
                    if !ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
                        self.selected.clear();
                    }
                    if self.selected.contains(&i) {
                        self.selected.retain(|&x| x != i)
                    } else {
                        self.selected.push(i)
                    }
                }
                row.context_menu(|ui| {
                    Self::actions(ui, self.selected.len(), &mut a);
                    if a.is_some() {
                        ui.close();
                    }
                });
            }
        }
        if let Some(action) = a {
            self.message.clear();
            if let Err(e) = self.perform(action, s, Settings::load) {
                self.message = format!("{e:#}");
            }
        }
        if !self.message.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.message);
        }
    }
}

#[test]
fn failed_selection_requires_explicit_successful_choice_and_preserves_prior_edits() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut picker = Picker::default();
    let mut starter = false;
    let mut params = Grid::default();
    let mut error = String::new();
    let saved = |name: &str| -> Result<Entry> {
        let root = temp.path().join(name);
        std::fs::create_dir(&root)?;
        let path = root.join("Source.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::project_only(name))?;
        Entry::read(path, &mut 100000)
    };
    let active = saved("Active")?;
    let previous = saved("Previous")?;
    let lock = eda_session::owner::lock_project(&active.path)?;
    let mut choose =
        |p: &mut Picker, c, grid: &mut Grid| p.choose(c, true, &mut starter, grid, &mut error);
    choose(&mut picker, Choice::Local(active.clone()), &mut params);
    assert!(!picker.ready());
    choose(&mut picker, Choice::Refresh, &mut params);
    assert!(!picker.ready());
    choose(&mut picker, Choice::Empty, &mut params);
    assert!(picker.ready());
    choose(&mut picker, Choice::Starter, &mut params);
    choose(&mut picker, Choice::Local(active.clone()), &mut params);
    assert!(!picker.ready());
    choose(&mut picker, Choice::Starter, &mut params);
    assert!(picker.ready());
    choose(&mut picker, Choice::Local(previous.clone()), &mut params);
    params.rows.push(eda_model::parameters::Parameter {
        name: "Title".into(),
        value: "Keep".into(),
    });
    choose(&mut picker, Choice::Local(active.clone()), &mut params);
    assert!(!picker.ready());
    choose(&mut picker, Choice::Local(previous), &mut params);
    assert!(picker.ready());
    assert_eq!(params.rows[0].value, "Keep");
    drop(lock);
    choose(&mut picker, Choice::Local(active), &mut params);
    assert!(picker.ready());
    assert!(params.rows.is_empty());
    Ok(())
}

#[test]
fn changed_preferences_block_pending_operations_and_mid_copy_changes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("A");
    let folder = tmp.path().join("B");
    std::fs::create_dir(&source)?;
    std::fs::create_dir(&folder)?;
    let path = source.join("Source.edaproj");
    eda_format::project_io::save_all(&path, &eda_engine::fixture::project_only("Source"))?;
    let settings = Settings {
        folder: source.display().to_string(),
        visibility: Visibility::Local,
        ..Default::default()
    };
    let stale = || {
        Ok(Settings {
            visibility: Visibility::Server,
            ..settings.clone()
        })
    };
    let mut manager = Manager::default();
    manager.browser.catalog = storage::discover(&source);
    manager.selected.push(0);
    manager.perform(Action::Delete, &settings, || Ok(settings.clone()))?;
    for action in [
        Action::CommitDelete,
        Action::Edit,
        Action::Delete,
        Action::Add,
    ] {
        assert!(
            manager
                .perform(action, &settings, stale)
                .unwrap_err()
                .to_string()
                .contains("reopen Preferences")
        );
    }
    let switch = std::cell::Cell::new(false);
    manager
        .perform(Action::CommitDelete, &settings, || {
            if switch.replace(true) {
                stale()
            } else {
                Ok(settings.clone())
            }
        })
        .unwrap_err();
    assert!(path.exists());
    let target = Settings {
        folder: folder.display().to_string(),
        ..settings.clone()
    };
    let p = Preview::load(Entry::read(path.clone(), &mut 100000)?)?;
    manager.add = Some((Box::new(p), "Sample".into()));
    switch.set(false);
    manager
        .perform(Action::CommitAdd, &target, || {
            if switch.replace(true) {
                Ok(settings.clone())
            } else {
                Ok(target.clone())
            }
        })
        .unwrap_err();
    assert_eq!(std::fs::read_dir(folder)?.count(), 0);
    assert!(path.exists());
    Ok(())
}

#[test]
fn same_mode_templates_are_distinct_selections() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut picker = Picker::default();
    let mut last = None;
    for name in ["First", "Second"] {
        let path = root.path().join(name).join("Source.edaproj");
        let mut state = eda_engine::fixture::project_only(name);
        state.manifest.set_workflow(false);
        eda_format::project_io::save_all(&path, &state)?;
        picker.choose(
            Choice::Local(Entry::read(path, &mut 100000)?),
            true,
            &mut false,
            &mut Grid::default(),
            &mut String::new(),
        );
        assert_ne!(last, picker.selection());
        assert_eq!(picker.mode(), Some(false));
        last = picker.selection();
    }
    Ok(())
}
