//! Project-free desktop and shared local PCB project creation form.
use super::free;
use super::group::{
    Scope,
    saved::{Replacement, group_path},
};
mod backup;
mod history;
#[cfg(target_os = "linux")]
mod linux_drop;
pub(super) mod updates;
use super::project_picker::{self, Picker};
use super::{DesktopApp, preferences::Preferences, sheet_page::PageFormat};
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eframe::App as _;
use eframe::egui;
pub(super) use history::Layout;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) struct NewProject {
    focus_name: bool,
    edit_session: egui::Id,
    name: String,
    location: String,
    git: bool,
    managed: bool,
    starter: bool,
    picker: super::templates::Picker,
    parameters: super::parameters::Grid,
    pub(super) error: String,
}

pub(super) fn default_parent() -> PathBuf {
    directories::UserDirs::new()
        .map(|d| {
            d.document_dir()
                .unwrap_or(d.home_dir())
                .join("Copperfold Projects")
        })
        .unwrap_or_else(|| PathBuf::from("."))
}
impl Default for NewProject {
    fn default() -> Self {
        let location = default_parent();
        Self {
            focus_name: true,
            edit_session: egui::Id::unique(eda_model::Id::new_v4()),
            name: "New PCB Project".into(),
            git: false,
            managed: Preferences::load().unwrap_or_default().manager,
            starter: false,
            picker: Default::default(),
            parameters: Default::default(),
            error: String::new(),
            location: location.display().to_string(),
        }
    }
}

pub(crate) fn publish(staging: &Path, folder: &Path) -> Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, staging, CWD, folder, RenameFlags::NOREPLACE)?;
    }
    #[cfg(windows)]
    winsafe::MoveFile(
        staging.to_str().context("Invalid staging path")?,
        folder.to_str().context("Invalid destination")?,
    )?;
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    anyhow::bail!("Exclusive project folder creation is unavailable on this platform");
    Ok(())
}

struct StagedFile {
    path: PathBuf,
    handle: same_file::Handle,
    bytes: Vec<u8>,
}

impl StagedFile {
    fn unchanged(&self) -> bool {
        self.path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == self.bytes.len() as u64)
            && same_file::Handle::from_path(&self.path).is_ok_and(|h| h == self.handle)
            && fs::read(&self.path).is_ok_and(|b| b == self.bytes)
    }
}

// Retain open handles until publication or cleanup. A filename alone cannot
// distinguish our files from someone else's replacements after a failed save.
fn stage_project(
    path: &Path,
    state: &eda_model::ProjectState,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    stage_files(
        path,
        |manifest| Ok(eda_format::project_io::render_starter(manifest, state)?),
        before_publish,
    )
}

pub(super) fn stage_files(
    path: &Path,
    render: impl FnOnce(&Path) -> Result<Vec<(PathBuf, Vec<u8>)>>,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    use std::io::Write;
    let folder = path.parent().context("missing project folder")?;
    let parent = folder.parent().context("missing parent folder")?;
    fs::create_dir_all(parent).context("Choose a writable parent folder")?;
    let staging = tempfile::tempdir_in(parent)
        .context("Choose a writable parent folder")?
        .keep();
    let directory = same_file::Handle::from_path(&staging)?;
    let intact = || {
        !staging.is_symlink()
            && same_file::Handle::from_path(&staging).is_ok_and(|h| h == directory)
    };
    let manifest = staging.join(path.file_name().unwrap());
    let mut directories = Vec::<(PathBuf, same_file::Handle)>::new();
    let mut files = Vec::new();
    let result = (|| -> Result<()> {
        let rendered = render(&manifest);
        ensure!(intact(), "Staging directory changed");
        // The native encoder uses a scratch folder for CFB serialization.
        let local = staging.join(".eda");
        if !local.is_symlink() {
            let _ = fs::remove_dir(local.join("tmp"));
            let _ = fs::remove_dir(local);
        }
        for (path, bytes) in rendered? {
            ensure!(intact(), "Staging directory changed");
            let mut parent = staging.clone();
            for component in path.strip_prefix(&staging)?.parent().unwrap().components() {
                ensure!(
                    matches!(component, std::path::Component::Normal(_)),
                    "Invalid staged path"
                );
                parent.push(component);
                if let Some((_, handle)) = directories.iter().find(|(p, _)| p == &parent) {
                    ensure!(
                        !parent.is_symlink() && &same_file::Handle::from_path(&parent)? == handle,
                        "Directory changed"
                    );
                } else {
                    fs::create_dir(&parent)?;
                    directories.push((parent.clone(), same_file::Handle::from_path(&parent)?));
                }
            }
            let mut file = fs::File::create_new(&path)?;
            let handle = same_file::Handle::from_file(file.try_clone()?)?;
            let mut written = 0;
            let write = (|| -> std::io::Result<()> {
                while written < bytes.len() {
                    let n = file.write(&bytes[written..])?;
                    if n == 0 {
                        return Err(std::io::ErrorKind::WriteZero.into());
                    }
                    written += n;
                }
                file.sync_all()
            })();
            let mut bytes = bytes;
            bytes.truncate(written);
            files.push(StagedFile {
                path,
                handle,
                bytes,
            });
            write?;
        }
        eda_format::project_io::load_project(&manifest)?;
        before_publish(&manifest)?;
        ensure!(intact(), "Staging directory changed");
        ensure!(
            folder.symlink_metadata().is_err(),
            "Destination already exists"
        );
        ensure!(
            directories
                .iter()
                .all(|(p, h)| !p.is_symlink()
                    && same_file::Handle::from_path(p).is_ok_and(|a| &a == h))
                && directories
                    .iter()
                    .map(|(p, _)| p)
                    .chain([&staging])
                    .try_fold(0usize, |n, p| fs::read_dir(p).map(|d| n + d.count()))?
                    == files.len() + directories.len()
                && files.iter().all(StagedFile::unchanged),
            "Staged files changed"
        );
        ensure!(intact(), "Staging directory changed");
        #[cfg(unix)]
        directory.as_file().sync_all()?;
        #[cfg(not(windows))]
        {
            publish(&staging, folder)
        }
        #[cfg(windows)]
        Ok(())
    })();
    if let Err(error) = result {
        for file in files {
            if intact()
                && eda_engine::export::reject_links(file.path.parent().unwrap()).is_ok()
                && file.unchanged()
            {
                let _ = fs::remove_file(&file.path);
            }
        }
        for (p, h) in directories.into_iter().rev() {
            if intact()
                && eda_engine::export::reject_links(&p).is_ok()
                && same_file::Handle::from_path(&p).is_ok_and(|a| a == h)
            {
                let _ = fs::remove_dir(p);
            }
        }
        if !intact() || fs::remove_dir(&staging).is_err() {
            return Err(error).with_context(|| {
                format!(
                    "Inspect remaining files in {} before retrying",
                    staging.display()
                )
            });
        }
        if !error.chain().any(|cause| cause.is::<std::io::Error>()) {
            return Err(error);
        }
        return Err(error)
            .context("Check free space and folder permissions or choose a different destination");
    }
    #[cfg(windows)]
    {
        // Windows may deny a directory move while child files are open.
        // Once handles are closed we cannot prove ownership for cleanup.
        drop(files);
        drop(directories);
        drop(directory);
        publish(&staging, folder).with_context(|| {
            format!(
                "Could not publish the project. Inspect {} before retrying",
                staging.display()
            )
        })?;
    }
    Ok(())
}

impl NewProject {
    // Only explicit New Project actions start a fresh form. Recovery and
    // close review keep the user's request intact.
    pub(super) fn begin(&mut self, open: &mut bool, parent: &str) {
        *self = Self::default();
        if !parent.is_empty() {
            self.location = parent.into();
        }
        self.picker
            .start(Preferences::load().unwrap_or_default().templates);
        self.choose_available_name();
        *open = true;
    }

    fn choose_available_name(&mut self) {
        let base = self.name.clone();
        let parent = Path::new(&self.location);
        for number in 2.. {
            if parent.join(&self.name).symlink_metadata().is_err() {
                break;
            }
            self.name = format!("{base} {number}");
        }
    }

    pub(super) fn destination(&self) -> Result<PathBuf> {
        let name = self.name.trim();
        let filename = crate::manifest_filename(name)?;
        ensure!(
            !self.name.contains(char::is_control)
                && !name.contains(['<', '>', '"', '|', '?', '*'])
                && !name.ends_with('.'),
            "Remove control characters, trailing dots and < > \" | ? * from the project name"
        );
        let base = name
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        let device = matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || base
            .strip_prefix("COM")
            .or_else(|| base.strip_prefix("LPT"))
            .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n));
        ensure!(
            !device,
            "Choose a name other than the reserved device {base}"
        );
        ensure!(
            filename.len() <= 255,
            "Shorten the project filename to 255 UTF-8 bytes or fewer, including the extension"
        );
        ensure!(!self.location.trim().is_empty(), "Choose a parent folder");
        let folder = Path::new(&self.location).join(name);
        match folder.symlink_metadata() {
            Ok(_) => anyhow::bail!(
                "Folder already exists. Choose another name or parent: {}",
                folder.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => anyhow::bail!("Choose an accessible parent folder: {e}"),
        }
        Ok(folder.join(filename))
    }

    pub(super) fn create(&self, format: &PageFormat) -> Result<PathBuf> {
        self.create_with(format, |_| Ok(()))
    }

    fn create_with(
        &self,
        format: &PageFormat,
        before_publish: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<PathBuf> {
        ensure!(
            self.picker.ready(),
            "Select a project template, starter or <Empty> before creating"
        );
        let path = self.destination()?;
        if self.picker.has_preview() {
            self.picker.copy(
                &path,
                self.name.trim(),
                &self.parameters,
                self.managed,
                before_publish,
            )?;
            self.setup_git(&path)?;
            return Ok(path);
        }
        let mut state = if self.starter {
            eda_engine::fixture::empty_project(self.name.trim())
        } else {
            eda_engine::fixture::project_only(self.name.trim())
        };
        state.manifest.set_workflow(self.managed);
        state
            .manifest
            .set_parameters(&self.parameters.rows)
            .map_err(anyhow::Error::msg)?;
        if let Some(sheet) = state.schematic.sheets.first_mut() {
            sheet.width = format.width;
            sheet.height = format.height;
            sheet.page = format.style.clone();
        }

        stage_project(&path, &state, before_publish)?;
        self.setup_git(&path)?;
        Ok(path)
    }

    fn setup_git(&self, path: &Path) -> Result<()> {
        if self.git {
            eda_engine::vcs::Repo::new(path).init().with_context(|| {
                format!("Saved {} but Git setup failed. Use File > Open Project to open it and retry Git setup", path.display())
            })?;
        }
        Ok(())
    }

    fn location(ui: &mut egui::Ui) {
        ui.weak("LOCATIONS");
        ui.add_space(6.);
        egui::Frame::NONE
            .fill(ui.visuals().widgets.hovered.bg_fill)
            .inner_margin(7)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Button::new((surface::gutter("Local"), "Local Projects"))
                        .sense(egui::Sense::hover())
                        .frame(false),
                );
            });
    }

    fn sources(&mut self, ui: &mut egui::Ui) {
        ui.label("Project Type");
        ui.separator();
        let prior = self.picker.selection();
        self.picker.controls(
            ui,
            &mut self.starter,
            &mut self.parameters,
            &self.name,
            &mut self.error,
        );
        if prior != self.picker.selection() {
            self.managed = self
                .picker
                .mode()
                .unwrap_or_else(|| Preferences::load().unwrap_or_default().manager);
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui) {
        ui.label("Project Name");
        let mut name = egui::TextEdit::singleline(&mut self.name)
            .desired_width(f32::INFINITY)
            .id(self.edit_session.with("name"))
            .show(ui);
        if self.focus_name {
            name.response.request_focus();
            name.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(self.name.chars().count()),
                )));
            name.state.store(ui.ctx(), name.response.id);
            name.response.scroll_to_me(None);
            self.focus_name = false;
        }
        if name.response.changed() {
            self.error.clear();
        }

        ui.add_space(6.);
        let hint =
            "Choose the parent folder. Copperfold creates a subfolder with the project name.";
        ui.label("Folder").on_hover_text(hint);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 40.).max(60.);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.location)
                        .desired_width(width)
                        .id(self.edit_session.with("location")),
                )
                .on_hover_text(hint)
                .changed()
            {
                self.error.clear();
            }
            if ui
                .add_sized([26., 20.], egui::Button::new("…"))
                .on_hover_text(hint)
                .clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .set_title("Choose parent folder")
                    .pick_folder()
            {
                if let Some(parent) = p.to_str() {
                    self.location = parent.into();
                    self.error.clear();
                } else {
                    self.error = "Choose a folder with a UTF-8 path".into();
                }
            }
        });
        ui.small("Project file to create under this parent folder");
        match self.destination() {
            Ok(p) => ui.label(p.display().to_string()),
            Err(e) => ui.colored_label(ui.visuals().warn_fg_color, e.to_string()),
        };
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        ui.add_space(8.);
        if self.picker.has_preview() {
            ui.label(match self.picker.mode() {
                Some(true) => "Template · Constraint Manager",
                Some(false) => "Template · Rules",
                None => "Legacy template · user default",
            });
        }
        ui.checkbox(&mut self.managed, "Constraint Management");
        ui.small(if self.managed {
            "Use Constraint Manager on schematic and PCB."
        } else {
            "Use PCB Rules and separate schematic Source Rules."
        });
        ui.checkbox(&mut self.git, "Use Git version control")
                .on_hover_text("Use an enclosing repository or create a local one. Review and commit from Projects.");
        ui.add_space(8.);
        egui::CollapsingHeader::new(egui::RichText::new("Parameters").strong())
            .id_salt(self.edit_session.with("parameters"))
            .show(ui, |ui| {
                if self.parameters.create_ui(ui) {
                    self.error.clear();
                }
            });
        if let Err(e) = eda_model::parameters::Parameter::validate(&self.parameters.rows) {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let wide = rect.width() >= 740.;
        let mut pane = |index, left: f32, right: f32| {
            let mut bounds = rect;
            bounds.min.x += rect.width() * left;
            bounds.max.x = rect.left() + rect.width() * right;
            if right < 1. {
                bounds.max.x -= 7.;
            }
            let bg = if index == 1 {
                ui.visuals().extreme_bg_color
            } else {
                ui.visuals().faint_bg_color
            };
            ui.painter().rect(
                bounds,
                2.,
                bg,
                ui.visuals().widgets.noninteractive.bg_stroke,
                egui::StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt((self.edit_session, index))
                    .max_rect(bounds.shrink(9.)),
            );
            child.set_clip_rect(bounds.intersect(ui.clip_rect()));
            child.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            child.visuals_mut().collapsing_header_frame = true;
            egui::ScrollArea::vertical()
                .animated(false)
                .auto_shrink([false, false])
                .min_scrolled_height(1.)
                .show(&mut child, |ui| {
                    if !wide || index == 0 {
                        Self::location(ui);
                    }
                    if !wide {
                        ui.separator();
                    }
                    if !wide || index == 1 {
                        self.sources(ui);
                    }
                    if !wide {
                        ui.separator();
                    }
                    if !wide || index == 2 {
                        self.fields(ui);
                    }
                    // Tab can focus clipped controls. Follow focus only when it
                    // changes so users can still scroll away to inspect a source.
                    // read_response processes pointer events again, which would
                    // surrender the focus requested after the opening click.
                    if !ui.input(|i| i.pointer.any_click() || i.pointer.any_pressed())
                        && let Some(id) = ui.memory(|m| m.focused())
                        && let Some(r) = ui.ctx().read_response(id)
                        && r.layer_id == ui.layer_id()
                        && r.gained_focus()
                        && bounds.x_range().contains(r.rect.center().x)
                        && !r.interact_rect.contains_rect(r.rect)
                    {
                        r.scroll_to_me(None);
                    }
                });
        };
        if wide {
            pane(0, 0., 0.21);
            pane(1, 0.21, 0.57);
            pane(2, 0.57, 1.);
        } else {
            pane(0, 0., 1.);
        }
    }

    pub(super) fn dialog(&mut self, ctx: &egui::Context, open: &mut bool) -> bool {
        let mut create = false;
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        surface::dialog(ctx, "create project").show(ctx, |ui| {
            let size = ctx.content_rect().size();
            let width = (size.x - 42.).clamp(180., 940.);
            ui.set_width(width);
            let (title, _) = ui.allocate_exact_size(egui::vec2(width, 24.), egui::Sense::hover());
            ui.painter().text(
                title.center(),
                egui::Align2::CENTER_CENTER,
                "Create Project",
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            );
            let close = egui::Rect::from_min_size(
                title.right_top() - egui::vec2(32., 0.),
                egui::vec2(32., 22.),
            );
            cancel |= ui
                .place(close, egui::Button::new("×"))
                .on_hover_text("Close")
                .clicked();
            let (body, _) = ui.allocate_exact_size(
                egui::vec2(width, (size.y - 122.).clamp(35., 450.)),
                egui::Sense::hover(),
            );
            self.body(ui, body);
            ui.add_space(5.);
            ui.allocate_ui_with_layout(
                egui::vec2(width, 26.),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let size = egui::vec2(82., 26.);
                    cancel |= ui.add(egui::Button::new("Cancel").min_size(size)).clicked();
                    create = ui
                        .add_enabled(
                            self.destination().is_ok()
                                && eda_model::parameters::Parameter::validate(
                                    &self.parameters.rows,
                                )
                                .is_ok()
                                && self.picker.ready(),
                            egui::Button::new("Create").min_size(size),
                        )
                        .clicked();
                },
            );
        });
        if cancel || create {
            self.error.clear();
            *open = false;
        }
        create && !cancel
    }
}

pub(super) fn history(closed: bool) -> Result<Vec<PathBuf>> {
    read_recent(&recent_file(closed)?)
}

fn recent_file(closed: bool) -> Result<PathBuf> {
    Ok(Preferences::path()?.with_file_name(if closed {
        "closed-projects.json"
    } else {
        "recent-projects.json"
    }))
}

fn read_recent(path: &Path) -> Result<Vec<PathBuf>> {
    match std::fs::read(path) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn remember_project(manifest: &Path, closed: bool) -> Result<()> {
    remember_at(&recent_file(closed)?, manifest)
}
fn remember_at(path: &Path, manifest: &Path) -> Result<()> {
    update_recent(path, manifest, None)
}
fn update_recent(path: &Path, manifest: &Path, previous: Option<&Path>) -> Result<()> {
    let dir = path.parent().context("Missing preferences directory")?;
    std::fs::create_dir_all(dir)?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    let mut recent = read_recent(path)?;
    if let Some(old) = previous {
        if !recent.iter().any(|p| p == old) {
            return Ok(());
        }
        recent.retain(|p| p != old);
    }
    recent.retain(|p| p != manifest);
    recent.insert(0, manifest.to_owned());
    recent.truncate(512);
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(file.as_file_mut(), &recent)?;
    file.persist(path)?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct Startup {
    #[cfg(target_os = "linux")]
    drops: linux_drop::Drops,
    backup: backup::Timer,
    initialized: bool,
    updates: updates::Controller,
    restart: Option<crate::update::Restart>,
    bound: bool,
    exited: bool,
    was_free: bool,
    dialog: history::Dialog,
    results: Vec<String>,
    files: free::Files,
    nav: super::navigation::Navigation,
    prefs: Option<Preferences>,
    batch: Option<free::Batch>,
    editor: Option<Box<DesktopApp>>,
    opening: Option<Opening>,
    new_project: NewProject,
    import_wizard: super::import_wizard::ImportWizard,
    creating: bool,
    preferences: Option<super::preferences::StartupPreferences>,
    recent: Option<Vec<PathBuf>>,
    picker: Option<Picker>,
    error: String,
}

type Session = (super::Client, Option<super::Host>);

struct Offer {
    report: super::salvage::Report,
    path: PathBuf,
    reply: std::sync::mpsc::Sender<String>,
}
struct Opening {
    expected: Option<std::sync::Arc<project_picker::Destination>>,
    template: bool,
    path: PathBuf,
    recovery: std::sync::mpsc::Receiver<Offer>,
    offer: Option<Offer>,
    publishing: Option<PathBuf>,
    worker: std::thread::JoinHandle<Result<Option<Session>>>,
}

impl Opening {
    fn edit(p: Box<super::templates::EditRequest>) -> Self {
        let path = p.path().to_owned();
        let (_, recovery) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            p.check()?;
            let source = p.path();
            let host =
                super::Host::prepare_visible(source).context("Edit needs a closed template")?;
            p.check()?;
            let client = super::Client::attach_as(source, eda_engine::undo::Origin::Desktop)?;
            Ok(Some((client, Some(host))))
        });
        Self {
            expected: None,
            template: true,
            path,
            recovery,
            offer: None,
            publishing: None,
            worker,
        }
    }

    fn start(path: PathBuf) -> Self {
        let path = path.canonicalize().unwrap_or(path);
        let expected =
            same_file::Handle::from_path(&path)
                .ok()
                .map(|file| project_picker::Destination {
                    path: path.clone(),
                    file,
                    imported: None,
                });
        Self::load(path, expected)
    }

    fn selected(dest: project_picker::Destination) -> Self {
        Self::load(dest.path.clone(), Some(dest))
    }

    fn load(path: PathBuf, selected: Option<project_picker::Destination>) -> Self {
        let selected = selected.map(std::sync::Arc::new);
        let expected = selected.clone();
        let (send, recovery) = std::sync::mpsc::channel();
        let source = path.clone();
        let worker = std::thread::spawn(move || {
            let check = || -> Result<()> {
                if let Some(expected) = &expected {
                    expected.check()?;
                }
                Ok(())
            };
            check()?;
            let session = super::super::open_visible(&source, |report, path| {
                let (reply, answer) = std::sync::mpsc::channel();
                send.send(Offer {
                    report,
                    path: path.into(),
                    reply,
                })
                .ok()?;
                answer.recv().ok()
            })?;
            check()?;
            if let Some(id) = expected.as_ref().and_then(|e| e.imported)
                && let Some((client, _)) = &session
            {
                ensure!(
                    client.record.project_id == id && client.record.manifest_path == source,
                    "Saved import at {} has a different session. Locate and reopen the original project.",
                    source.display()
                );
            }
            Ok(session)
        });
        Self {
            template: false,
            expected: selected,
            path,
            recovery,
            offer: None,
            publishing: None,
            worker,
        }
    }
}

impl Startup {
    pub(crate) fn bound(client: super::Client, host: Option<super::Host>) -> Self {
        let path = client.record.manifest_path.clone();
        let (_, recovery) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || Ok(Some((client, host))));
        Self {
            bound: true,
            opening: Some(Opening {
                expected: None,
                template: false,
                path,
                recovery,
                offer: None,
                publishing: None,
                worker,
            }),
            ..Default::default()
        }
    }

    pub(crate) fn opening(path: PathBuf) -> Self {
        if group_path(&path) {
            return Self {
                initialized: true,
                files: free::Files::with_request(path),
                ..Default::default()
            };
        }
        Self {
            opening: Some(Opening::start(path)),
            ..Default::default()
        }
    }

    fn loading(&mut self, ui: &mut egui::Ui) {
        let loading = self.opening.as_mut().unwrap();
        if let Ok(offer) = loading.recovery.try_recv() {
            loading.offer = Some(offer);
        }
        let mut cancel =
            loading.publishing.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut selected = None;
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(path) = &loading.publishing {
                ui.spinner();
                ui.heading("Recovering and opening project…");
                ui.label(path.display().to_string());
            } else if let Some(offer) = &loading.offer {
                ui.heading("Project Recovery");
                ui.label(loading.path.display().to_string());
                ui.label(concat!(
                    "The original will remain unchanged. Salvage files can come from ",
                    "another project copy or a different save. Check the revision and dependencies."
                ));
                ui.label(format!("Open a new project at {}", offer.path.display()));
                cancel |= ui.button("Cancel").clicked();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for diagnostic in &offer.report.diagnostics {
                        ui.label(diagnostic);
                    }
                    for choice in &offer.report.candidates {
                        ui.separator();
                        ui.strong(&choice.title);
                        ui.push_id(&choice.token, |ui| {
                            ui.collapsing("Files and hash evidence", |ui| {
                                for file in &choice.files {
                                    ui.label(file);
                                }
                            });
                            if ui.button("Recover and Open Copy").clicked() && !cancel {
                                selected = Some(choice.token.clone());
                            }
                        });
                    }
                });
            } else {
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.heading("Opening project…");
                    ui.add(egui::Label::new(loading.path.display().to_string()).truncate());
                    cancel |= ui.button("Cancel").clicked();
                });
            }
        });
        if let Some(token) = selected
            && let Some(offer) = loading.offer.take()
        {
            loading.publishing = Some(offer.path);
            let _ = offer.reply.send(token);
        }
        ui.ctx().request_repaint();
        if cancel {
            self.opening = None;
            self.stop_open("Opening cancelled".into());
            return;
        }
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
                if let Some(path) = &loading.publishing {
                    self.results
                        .push(format!("Recovered project at {}", path.display()));
                }
                let mut next = Box::new(DesktopApp::new(client, host));
                next.group.template = loading.template;
                if next.state.is_none() {
                    self.open_failed(format!(
                        "Could not read {}: {}",
                        loading.path.display(),
                        next.status
                    ));
                    return;
                }
                if let Err(e) = next.reserve_members() {
                    self.open_failed(format!("{e:#}"));
                    return;
                }
                if next.conflicting_draft(self.editor.as_ref().map_or(&self.files, |app| &app.free))
                {
                    self.open_failed("Save As or discard and close the conflicting free document before switching projects.".into());
                    return;
                }
                let path = &next.client.record.manifest_path;
                let mut warnings = Vec::new();
                if let Some(editor) = &mut self.editor {
                    if editor.client.record.session_id == next.client.record.session_id
                        || editor.client.record.manifest_path == *path
                    {
                        self.open_failed(
                            "Destination is the current project. Select another project.".into(),
                        );
                        return;
                    }
                    if next._host.is_none()
                        && !next
                            .client
                            .request(eda_session::ipc::Operation::ProjectGet)
                            .is_ok_and(|r| r.error_code.is_none() && r.result.is_some())
                    {
                        self.open_failed(format!(
                            "Project owner unavailable for {}. Retry opening the project.",
                            path.display()
                        ));
                        return;
                    }
                    if !editor.can_activate() {
                        let message = editor.status.clone();
                        self.open_failed(message);
                        return;
                    }
                }
                if let Some(expected) = loading.expected.as_ref().filter(|d| d.imported.is_some())
                    && let Err(error) = expected.check()
                {
                    self.open_failed(format!("{error:#}"));
                    return;
                }
                if let Some(host) = &next._host {
                    host.activate();
                }
                if let Err(e) = remember_project(path, false) {
                    warnings.push(format!("Could not record opened project: {e}"));
                }
                if !warnings.is_empty() {
                    next.open_notice = Some(warnings.join(" · "));
                }
                self.results.push(format!("Opened {}", path.display()));
                if let Some(app) = &mut self.editor {
                    app.add_owner(next);
                } else {
                    self.nav.transfer(&mut next.documents.nav, |v| v);
                    next.adopt(std::mem::take(&mut self.files));
                    self.editor = Some(next);
                }
                if loading
                    .expected
                    .as_ref()
                    .is_some_and(|d| d.imported.is_some())
                    && let Some(app) = &mut self.editor
                {
                    app.show_import_results();
                }
                self.continue_open();
                ui.ctx().request_repaint();
                return;
            }
            Ok(None) => return self.stop_open("Open cancelled".into()),
            Err(e) => format!(
                "Could not open {}. Retry with File > Open Project: {e}",
                loading.path.display()
            ),
        };
        self.open_failed(message);
    }

    fn continue_open(&mut self) {
        let files = self
            .editor
            .as_deref_mut()
            .map_or(&mut self.files, |app| &mut app.free);
        files.requests = std::mem::take(&mut files.pending);
        if files.requests.is_empty() {
            if self.results.len() > 1
                || self
                    .results
                    .first()
                    .is_some_and(|e| !e.starts_with("Opened "))
            {
                let report = self.results.join("\n");
                if let Some(a) = &mut self.editor {
                    a.open_feedback(report)
                } else {
                    self.error = report
                }
            }
            self.results.clear();
        }
    }
    fn open_failed(&mut self, message: String) {
        if self
            .editor
            .as_ref()
            .map_or(!self.files.pending.is_empty(), |a| {
                !a.free.pending.is_empty()
            })
        {
            self.results.push(message);
            self.continue_open();
            return;
        }
        self.stop_open(message);
    }
    fn stop_open(&mut self, mut message: String) {
        if !self.results.is_empty() {
            self.results.push(message);
            message = self.results.join("\n");
            self.results.clear();
        }
        self.files.pending.clear();
        if let Some(app) = &mut self.editor {
            app.free.pending.clear();
        }
        if let Some(editor) = &mut self.editor {
            if editor.new_project_open {
                editor.new_project.error = message;
            } else {
                editor.open_feedback(message);
            }
        } else {
            self.error = message;
        }
    }
}

pub(super) fn notice(ui: &mut egui::Ui, message: &str) {
    egui::ScrollArea::vertical()
        .id_salt(("open_notice", message))
        .min_scrolled_height(90.)
        .max_height(90.)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add(egui::Label::new(message).wrap());
            });
        });
}

impl Startup {
    fn open_group(&mut self, ctx: &egui::Context, path: &Path) -> Result<()> {
        let files = self.editor.as_ref().map_or(&self.files, |a| &a.free);
        let mut next = Replacement::prepare(path, self.editor.as_deref(), files)?;
        if let Some(a) = &mut self.editor {
            a.open_notice = None;
            a.group.replacement = Some(next);
            a.begin_group_review(ctx, Scope::Replace);
            return Ok(());
        }
        // A saved group with only free tabs can still have an unsaved
        // removal. Saving that change must affect a same-group reopen.
        let same_dirty = self.files.workspace.dirty(&[])
            && self.files.workspace.path().as_ref() == Some(&next.saved.path);
        if !self.files.workspace.confirm() {
            self.stop_open("Opening cancelled".into());
            return Ok(());
        }
        if same_dirty && !self.files.workspace.dirty(&[]) {
            drop(next);
            next = Replacement::prepare(path, None, &self.files)?;
            ensure!(
                self.files
                    .workspace
                    .saved
                    .as_ref()
                    .is_some_and(|s| s.unchanged(&next.saved)),
                "Group changed after save. Retry."
            );
        }
        next.check(None)?;
        self.results.push(format!("Opened {}", path.display()));
        self.install(next);
        self.continue_open();
        Ok(())
    }

    fn draw(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(target_os = "linux")]
        self.receive_drop(ui, frame);
        if self.editor.is_none()
            && let Some(review) = self.files.review.take()
        {
            if ui.input(|i| i.viewport().close_requested()) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else {
                match review.loose_decision(&mut self.files, ui.ctx()) {
                    Ok(Some((_, true))) => {
                        self.files.exit_layout =
                            Some(Layout::capture(None, &self.files, &self.nav));
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Ok(Some((ids, false))) => self.files.finish_tabs(
                        &mut self.nav,
                        self.prefs
                            .get_or_insert_with(|| Preferences::load().unwrap_or_default()),
                        ids,
                    ),
                    Ok(None) => {}
                    Err(review) => self.files.review = Some(review),
                }
            }
            return;
        }
        let importing = self.import_wizard.open;
        if importing {
            if let Some(dest) = self.import_wizard.show(ui.ctx()) {
                self.opening = Some(Opening::selected(dest));
                ui.ctx().request_repaint();
                return;
            }
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
            ui.disable();
        }
        if !importing && self.editor.is_none() && ui.input(|i| i.viewport().close_requested()) {
            if self.opening.is_some()
                || self.batch.is_some()
                || self.picker.is_some()
                || self.files.workspace.recent
                || (self.files.exit_layout.is_none() && {
                    let ids = self
                        .files
                        .views()
                        .filter_map(|v| {
                            if let super::EditorView::Free(id) = v {
                                Some(id)
                            } else {
                                None
                            }
                        })
                        .collect();
                    self.files.close_selection(ids, true)
                })
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.files.workspace.recent = false;
            } else {
                self.files.exit_layout = Some(Layout::capture(None, &self.files, &self.nav));
            }
            return;
        }
        if self.opening.is_some() {
            if ui.ctx().input(|i| i.viewport().close_requested()) && self.editor.is_some() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self
                    .opening
                    .as_ref()
                    .is_some_and(|o| o.publishing.is_some())
                {
                    self.loading(ui);
                    return;
                }
                let opening = self.opening.take().unwrap();
                self.stop_open(format!(
                    "Opening cancelled. Use File > Open Project to retry {}",
                    opening.path.display()
                ));
                return;
            }
            self.loading(ui);
            return;
        }
        // A second drop replaces an unfinished standalone batch. Dropping
        // its join handle discards every completion, including late errors.
        if self.batch.is_some() && ui.input(|i| !i.raw.dropped_files.is_empty()) {
            self.batch = None;
        }
        if let Some(job) = &self.batch {
            let mut cancel =
                ui.input(|i| i.key_pressed(egui::Key::Escape) || i.viewport().close_requested());
            if cancel && self.editor.is_some() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            egui::CentralPanel::default().show(ui, |ui| {
                ui.spinner();
                ui.heading("Opening files…");
                cancel |= ui.button("Cancel").clicked();
            });
            if cancel {
                self.batch = None;
                self.stop_open("Opening cancelled".into());
            } else if job.ready() {
                let errors = self.batch.take().unwrap().finish(
                    self.editor.as_deref_mut(),
                    &mut self.files,
                    &mut self.nav,
                );
                let errors =
                    if errors.is_empty() && self.results.iter().all(|s| s.starts_with("Opened ")) {
                        self.results.clear();
                        errors
                    } else {
                        if !errors.is_empty() {
                            self.results.push(errors);
                        }
                        std::mem::take(&mut self.results).join("\n")
                    };
                if let Some(app) = &mut self.editor {
                    app.open_notice = (!errors.is_empty()).then_some(errors);
                } else {
                    self.error = errors;
                }
            }
            ui.ctx().request_repaint();
            return;
        }
        if let Some(editor) = &mut self.editor
            && (editor.copy_dialog(ui.ctx()) || editor.group_dialog(ui.ctx()))
        {
            return;
        }
        let recent_modal = self.recent_dialog(ui.ctx());
        if recent_modal {
            if ui.input(|i| i.viewport().close_requested()) {
                return;
            }
            // Give the modal exclusive input but retain the desktop beneath it.
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
            ui.disable();
        }
        let allowed = self.editor.as_ref().map_or_else(
            || {
                self.picker.is_none()
                    && !self.creating
                    && self.preferences.is_none()
                    && !self.import_wizard.open
                    && ui.memory(|m| m.top_modal_layer().is_none())
            },
            |app| app.can_open_files(ui),
        );
        // The batch dialog owns the entire drop, including misses.
        let batch_open = self
            .editor
            .as_ref()
            .is_some_and(|app| app.footprint_batch.is_some());
        let files = self
            .editor
            .as_deref_mut()
            .map_or(&mut self.files, |app| &mut app.free);
        if !recent_modal && !importing && !batch_open {
            let queued = !files.requests.is_empty();
            let mut paths = std::mem::take(&mut files.requests);
            paths.extend(ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_owned())
                    .collect::<Vec<_>>()
            }));
            if allowed && !ui.ctx().text_edit_focused() && free::shortcut(ui) {
                paths = free::pick();
                if paths.is_empty() {
                    return;
                }
            }
            if !paths.is_empty() {
                files.cancel_drag();
                if !allowed && !queued {
                    self.open_failed(
                        "Finish or cancel the current command or dialog, then retry Open.".into(),
                    );
                } else {
                    // Validate all routes before an identity probe, including
                    // group and project openers that bypass the free batch.
                    free::reject_special_files(&mut paths, &mut self.results);
                    if paths.is_empty() {
                        self.continue_open();
                        ui.ctx().request_repaint();
                        return;
                    }
                    if let Some(i) = paths.iter().position(|p| group_path(p)) {
                        let path = paths.remove(i);
                        files.pending = paths;
                        if let Err(e) = self.open_group(ui.ctx(), &path) {
                            self.open_failed(format!("Cannot open {}: {e:#}", path.display()));
                        }
                        ui.ctx().request_repaint();
                        return;
                    }
                    match free::split(&mut paths) {
                        Err(e) => self.open_failed(e.to_string()),
                        Ok(None) => self.batch = Some(free::Batch::start(paths)),
                        Ok(Some(path)) => {
                            files.pending = paths;
                            if let Some(app) = &mut self.editor {
                                if let Some(id) = app.already_open(&path) {
                                    app.focus_owner(id);
                                    self.results
                                        .push(format!("Already open: {}", path.display()));
                                    self.continue_open();
                                } else {
                                    self.opening = Some(Opening::start(path));
                                }
                            } else {
                                self.opening = Some(Opening::start(path));
                            }
                        }
                    }
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }
        if let Some(editor) = &mut self.editor {
            if !editor.editors().any(|a| a.documents.project_closed) {
                editor.poll_others(ui);
                editor.ui(ui, frame);
                editor.dispatch_group(ui.ctx());
            }
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Title(format!(
                    "Copperfold — {}",
                    editor.client.record.manifest_path.display()
                )));
            editor.remove_closed();
            if let Some(p) = editor.template_edit.take() {
                self.opening = Some(Opening::edit(p));
                ui.ctx().request_repaint();
            } else if let Some(dest) = editor.switch_requested.take() {
                if dest.imported.is_none()
                    && let Some(id) = editor.already_open(&dest.path)
                {
                    editor.focus_owner(id);
                    editor.open_feedback(format!("Already open: {}", dest.path.display()));
                } else {
                    self.opening = Some(Opening::selected(dest));
                }
                ui.ctx().request_repaint();
            } else if let Some(path) = editor.open_requested.take() {
                self.opening = Some(Opening::start(path));
                ui.ctx().request_repaint();
            }
            if editor.documents.project_closed || editor.documents.exiting {
                self.error.clear();
                let replacement = editor.group.replacement.take();
                if replacement.is_none() && editor.free.views().next().is_none() {
                    editor.free.workspace.reset = true;
                }
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Title("Copperfold".into()));
                self.recent = None;
                self.files = std::mem::take(&mut editor.free);
                self.files.members.clear();
                self.nav =
                    std::mem::take(&mut editor.documents.nav).into_standalone(&mut self.files);
                self.prefs = None;
                self.editor = None;
                if let Some(next) = replacement {
                    self.results
                        .push(format!("Opened {}", next.saved.path.display()));
                    self.install(next);
                    self.continue_open();
                }
                ui.ctx().request_repaint();
            }
            if let Some(app) = &mut self.editor {
                if self.opening.is_none()
                    && app.resolve.is_none()
                    && !app.closing()
                    && app.group.replacement.is_none()
                {
                    app.free.pending.clear();
                }
                if !app.free.requests.is_empty() {
                    ui.ctx().request_repaint();
                }
            }
            return;
        }
        let mut open = false;
        let recent = self.recent.get_or_insert_with(|| {
            history(false).unwrap_or_else(|e| {
                self.error = format!("Recent projects unavailable: {e}");
                vec![]
            })
        });
        let mut selected = project_picker::show(ui.ctx(), &mut self.picker);
        if self.files.active.is_some() {
            if self.picker.is_some() || selected.is_some() {
                ui.disable();
            }
            if self.creating {
                if self.new_project.dialog(ui.ctx(), &mut self.creating) {
                    match Preferences::load().and_then(|p| self.new_project.create(&p.new_sheet)) {
                        Ok(path) => self.opening = Some(Opening::start(path)),
                        Err(e) => {
                            self.creating = true;
                            self.new_project.error = format!("{e:#}");
                        }
                    }
                }
                return;
            }
            self.files.standalone(
                ui,
                &mut self.nav,
                self.prefs
                    .get_or_insert_with(|| Preferences::load().unwrap_or_default()),
                &mut open,
                &self.error,
                &mut self.import_wizard,
            );
            if self.files.new_project {
                self.files.new_project = false;
                self.new_project.begin(
                    &mut self.creating,
                    &Preferences::load().unwrap_or_default().document_path,
                );
                ui.ctx().request_repaint();
            }
            if open {
                self.picker = Some(Picker::recent(None));
            }
            if let Some(p) = selected {
                self.opening = Some(Opening::start(p));
            }
            if self.files.active.is_none()
                || self.opening.is_some()
                || !self.files.requests.is_empty()
                || open
            {
                ui.ctx().request_repaint();
            }
            return;
        }
        egui::Panel::top("file").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    ui.menu_button((surface::gutter(""), "New"), |ui| {
                        if ui.button((surface::gutter(""), "Project…")).clicked() {
                            self.error.clear();
                            self.new_project.begin(
                                &mut self.creating,
                                &Preferences::load().unwrap_or_default().document_path,
                            );
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button((surface::gutter("Group"), "Design Project Group"))
                            .clicked()
                        {
                            self.files.workspace.reset = true;
                            self.error.clear();
                            ui.close();
                        }
                    });
                    if free::menu(ui) {
                        self.files.requests = free::pick();
                    }
                    ui.separator();
                    if ui
                        .button((surface::gutter("Open Project"), "Open Project…"))
                        .clicked()
                    {
                        open = true;
                        ui.close();
                    }
                    self.import_wizard.menu(ui);
                    self.files.standalone_menu(ui);
                    ui.add_enabled(
                        false,
                        egui::Button::new((surface::gutter(""), "Save Project As…")),
                    )
                    .on_disabled_hover_text("Open a project first.");
                });
                updates::help(ui);
                if self.updates.portable && ui.button("Install Copperfold…").clicked() {
                    updates::install(ui);
                }
            });
        });
        if self
            .preferences
            .as_mut()
            .is_some_and(|p| p.closed(ui.ctx()))
        {
            if let Some(edit) = self
                .preferences
                .as_mut()
                .and_then(|p| p.templates.edit.take())
            {
                self.opening = Some(Opening::edit(edit));
                ui.ctx().request_repaint();
            }
            self.preferences = None;
        }
        let wide = ui.available_width() >= 620.;
        let projects = |ui: &mut egui::Ui| {
            let fill = egui::Color32::from_gray(if ui.visuals().dark_mode { 77 } else { 218 });
            egui::Frame::NONE.fill(fill).inner_margin(4).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("Projects");
            });
            let group = self.files.workspace.row(ui, &[]);
            group.context_menu(|ui| {
                self.files.workspace.rename_menu(ui);
                self.files.workspace.menu(ui, &mut self.files.requests);
                if ui.button("Save All").clicked() {
                    if self.files.workspace.dirty(&[]) {
                        self.files.workspace.save = Some(false);
                    }
                    ui.close();
                }
                if ui.button("Add Existing Project…").clicked() {
                    open = true;
                    ui.close();
                }
            });
            if self.files.workspace.focused && ui.small_button("Save").clicked() {
                self.files.workspace.save = Some(false);
            }
        };
        if wide {
            egui::Panel::left("startup projects")
                .exact_size(268.)
                .show(ui, projects);
        } else {
            egui::Panel::top("startup group").show(ui, projects);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                if free::quick(ui) {
                    self.files.requests = free::pick();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if super::preferences::preferences_button(ui).clicked() {
                        match super::preferences::StartupPreferences::load() {
                            Ok(p) => self.preferences = Some(p),
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                });
            });
            ui.add_space(10.);
            ui.horizontal_wrapped(|ui| {
                if ui.button("New Project…").clicked() {
                    self.error.clear();
                    self.new_project.begin(
                        &mut self.creating,
                        &Preferences::load().unwrap_or_default().document_path,
                    );
                }
                open |= ui.button("Open Project…").clicked();
            });
            if !recent.is_empty() {
                ui.separator();
                ui.heading("Recent Projects");
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 110.).max(60.))
                    .show(ui, |ui| {
                        for path in recent.iter().take(12) {
                            if ui.button(path.display().to_string()).clicked() {
                                selected = Some(path.clone());
                            }
                        }
                    });
            }
            if !self.error.is_empty() {
                notice(ui, &self.error);
            }
        });
        if !self.files.requests.is_empty() {
            ui.ctx().request_repaint();
        }
        let path = if self.creating && self.new_project.dialog(ui.ctx(), &mut self.creating) {
            match Preferences::load().and_then(|p| self.new_project.create(&p.new_sheet)) {
                Ok(p) => {
                    self.creating = false;
                    Some(p)
                }
                Err(e) => {
                    self.creating = true;
                    self.new_project.error = format!("{e:#}");
                    None
                }
            }
        } else if open {
            self.picker = Some(Picker::recent(None));
            ui.ctx().request_repaint();
            None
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
    use super::*;
    use eda_format::project_io::{load_project, save_all};
    use std::fs;

    #[test]
    fn escape_during_recovery_waits_for_publication() {
        let (finish, done) = std::sync::mpsc::channel();
        let mut app = Startup {
            opening: Some(Opening {
                expected: None,
                path: "source.edaproj".into(),
                template: false,
                recovery: std::sync::mpsc::channel().1,
                offer: None,
                publishing: Some("copy.edaproj".into()),
                worker: std::thread::spawn(move || {
                    done.recv()?;
                    anyhow::bail!("Publication failed")
                }),
            }),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        ctx.run_ui(input, |ui| app.loading(ui))
            .textures_delta
            .clear();
        assert!(app.opening.is_some());
        finish.send(()).unwrap();
        while app.opening.is_some() {
            ctx.run_ui(Default::default(), |ui| app.loading(ui))
                .textures_delta
                .clear();
        }
        assert!(app.error.contains("Publication failed"));
    }

    #[test]
    fn concurrent_history_preserves_legacy_entries_and_rejects_invalid_json() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("recent-projects.json");
        let legacy: Vec<_> = (0..12)
            .map(|i| root.path().join(format!("{i}/same.edaproj")))
            .collect();
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        std::thread::scope(|scope| {
            for i in 12..44 {
                let file = &path;
                let name = root.path().join(format!("{i}/same.edaproj"));
                scope.spawn(move || remember_at(file, &name).unwrap());
            }
        });
        let all = read_recent(&path).unwrap();
        assert_eq!(all.len(), 44);
        assert_eq!(&all[32..], &legacy);
        remember_at(&path, &legacy[3]).unwrap();
        let all = read_recent(&path).unwrap();
        assert_eq!(all.len(), 44);
        assert_eq!(all[0], legacy[3]);
        fs::write(&path, b"broken").unwrap();
        assert!(remember_at(&path, &legacy[1]).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"broken");
    }

    fn form(parent: &Path, name: &str) -> NewProject {
        NewProject {
            location: parent.display().to_string(),
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn startup_click_leaves_name_selected_for_immediate_typing() {
        let root = tempfile::tempdir().unwrap();
        for size in [egui::vec2(420., 320.), egui::vec2(1180., 750.)] {
            let mut project = form(root.path(), "New PCB Project");
            let ctx = egui::Context::default();
            let mut open = false;
            let mut pos = egui::Pos2::ZERO;
            for step in 0..5 {
                let events = match step {
                    1 | 2 => vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: step == 1,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    4 => vec![egui::Event::Text("Blink".into())],
                    _ => vec![],
                };
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.add_space(105.);
                        let new = ui.button("New Project…");
                        pos = new.rect.center();
                        open |= new.clicked();
                        if open {
                            assert!(!project.dialog(&ctx, &mut open));
                        }
                    },
                )
                .textures_delta
                .clear();
            }
            assert!(open);
            assert_eq!(project.name, "Blink");
        }
    }

    #[test]
    fn narrow_create_follows_tab_through_folder_browse_and_options() {
        let root = tempfile::tempdir().unwrap();
        let mut project = form(root.path(), "New PCB Project");
        let folder = project.edit_session.with("location");
        let ctx = egui::Context::default();
        let mut open = true;
        let mut frame = |tab: bool| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(420., 320.),
                )),
                events: if tab {
                    vec![egui::Event::Key {
                        key: egui::Key::Tab,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            ctx.run_ui(input, |_| {
                assert!(!project.dialog(&ctx, &mut open));
            })
            .textures_delta
            .clear();
        };
        frame(false);
        frame(false);
        for i in 0..5 {
            frame(true);
            // Outside run_ui, read_response reports the preceding pass.
            frame(false);
            frame(false);
            let id = ctx.memory(|m| m.focused()).unwrap();
            if i == 0 {
                assert_eq!(id, folder);
            }
            let r = ctx.read_response(id).unwrap();
            assert!(
                r.interact_rect.contains_rect(r.rect),
                "step {i}: {:?} vs {:?}",
                r.rect,
                r.interact_rect
            );
        }
    }

    #[test]
    fn create_modal_selects_name_and_keeps_actions_visible() {
        let root = tempfile::tempdir().unwrap();
        for size in [egui::vec2(1280., 800.), egui::vec2(400., 310.)] {
            let mut project = form(root.path(), "New PCB Project");
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let mut open = true;
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |_| {
                        assert!(!project.dialog(&ctx, &mut open));
                    },
                );
                output.textures_delta.clear();
                let mut labels = std::collections::HashMap::new();
                for shape in output.shapes {
                    if let egui::Shape::Text(t) = shape.shape {
                        labels.insert(t.galley.text().to_owned(), t.pos);
                    }
                }
                labels
            };
            frame(vec![]);
            let labels = frame(vec![]);
            assert!(screen.contains(labels["Cancel"]));
            assert!(labels["Create"].x < labels["Cancel"].x);
            if size.x > 1000. {
                assert!(labels["LOCATIONS"].x < labels["Project Type"].x);
                assert!(labels["Project Type"].x < labels["Project Name"].x);
            }
            let edited = frame(vec![egui::Event::Text("Multivibrator".into())]);
            assert_eq!(edited["Create"], labels["Create"]);
            frame(vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            assert!(!open);
            assert_eq!(project.name, "Multivibrator");
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn parameter_creation_uses_preference_once_and_discards_old_rows() {
        use eda_model::parameters::Parameter;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().to_str().unwrap();
        let mut form = NewProject::default();
        let mut open = false;
        form.begin(&mut open, path);
        assert_eq!(form.location, path);
        form.name = "Multivibrator".into();
        form.parameters.rows = vec![
            Parameter {
                name: "Designer".into(),
                value: "Me".into(),
            },
            Parameter {
                name: "Revision".into(),
                value: "B".into(),
            },
        ];
        let saved = form.create(&Default::default()).unwrap();
        assert_eq!(
            load_project(&saved).unwrap().manifest.parameters().unwrap(),
            form.parameters.rows
        );
        form.begin(&mut open, "");
        assert!(form.parameters.rows.is_empty());
        assert_eq!(form.location, NewProject::default().location);
    }

    #[test]
    fn fresh_request_resets_input_and_suggests_an_unused_name_without_writing() {
        let root = tempfile::tempdir().unwrap();
        let mut project = form(root.path(), "NUL");
        project.error = "previous failure".into();
        project.git = true;
        let mut open = false;
        project.begin(&mut open, "");
        assert!(open && !project.git && project.error.is_empty());
        assert_eq!(project.location, NewProject::default().location);
        assert!(project.name.starts_with("New PCB Project"));

        let mut project = form(root.path(), "New PCB Project");
        fs::create_dir(root.path().join("New PCB Project")).unwrap();
        fs::write(root.path().join("New PCB Project 2"), "occupied").unwrap();
        project.choose_available_name();
        assert_eq!(project.name, "New PCB Project 3");
        assert!(!project.destination().unwrap().parent().unwrap().exists());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }

    #[test]
    fn local_names_are_portable_and_rechecked_at_submit() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path();
        for bad in [
            "",
            " ",
            ".",
            "..",
            "x.",
            "a/b",
            "a\\b",
            "A:",
            "foo\t",
            "a\0b",
            "?",
            "<",
            ">",
            "|",
            "*",
            "\"",
            "nuL.rev",
            "CoN",
            "COM¹",
            "lPt9.txt",
            "prn .txt",
            "aUx",
            &"é".repeat(125),
        ] {
            assert!(form(parent, bad).destination().is_err(), "{bad:?}");
        }
        assert!(form(Path::new(" "), "a").destination().is_err());
        let project = form(parent, "  Rev.A 50% β  ");
        assert_eq!(
            project.destination().unwrap(),
            parent.join("Rev.A 50% β/Rev.A 50% β.cfproj")
        );
        let dest = parent.join("Rev.A 50% β");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("keep"), "original").unwrap();
        assert!(project.create(&PageFormat::default()).is_err());
        assert_eq!(fs::read(dest.join("keep")).unwrap(), b"original");
        assert!(
            form(&dest.join("keep"), "nested")
                .create(&PageFormat::default())
                .is_err()
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("missing", parent.join("link")).unwrap();
            assert!(form(parent, "link").destination().is_err());
        }
    }

    #[test]
    fn first_save_preserves_foreign_files_and_never_replaces_a_racing_folder() {
        let root = tempfile::tempdir().unwrap();
        let project = form(root.path(), "Retry");
        let folder = root.path().join("Retry");
        let format = PageFormat::default();
        let mut sentinel = PathBuf::new();
        assert!(
            project
                .create_with(&format, |path| {
                    sentinel = path.with_file_name("PCB1.cfpcb");
                    fs::write(&sentinel, b"foreign")?;
                    anyhow::bail!("failed save")
                })
                .is_err()
        );
        assert!(!folder.exists());
        assert_eq!(fs::read(&sentinel).unwrap(), b"foreign");
        assert_eq!(fs::read_dir(sentinel.parent().unwrap()).unwrap().count(), 1);
        assert!(
            project
                .create_with(&format, |_| {
                    fs::create_dir(&folder)?;
                    Ok(())
                })
                .is_err()
        );
        fs::remove_dir(&folder).unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        assert!(project.create(&format).unwrap().exists());
    }

    #[test]
    fn staging_replacement_and_foreign_additions_block_publication() {
        let root = tempfile::tempdir().unwrap();
        let project = form(root.path(), "Safe");
        for swap in [false, true] {
            if swap && cfg!(windows) {
                // The filesystem may reject moving an open directory.
                continue;
            }
            let mut sentinel = PathBuf::new();
            let error = project
                .create_with(&PageFormat::default(), |path| {
                    let staging = path.parent().unwrap();
                    if swap {
                        fs::rename(staging, root.path().join("moved"))?;
                        fs::create_dir(staging)?;
                        sentinel = staging.join("PCB1.cfpcb");
                    } else {
                        sentinel = staging.join("foreign");
                    }
                    fs::write(&sentinel, "preserve")?;
                    Ok(())
                })
                .unwrap_err();
            assert!(error.to_string().contains("Inspect"), "{error:#}");
            assert_eq!(fs::read(&sentinel).unwrap(), b"preserve");
            assert!(!root.path().join("Safe").exists());
        }
    }

    #[test]
    fn starter_keeps_format_identity_and_optional_git() {
        let root = tempfile::tempdir().unwrap();
        let mut project = form(root.path(), "Multivibrator");
        assert!(!project.git);
        project.starter = true;
        project.git = true;
        let format = PageFormat {
            width: 333_000_000,
            ..Default::default()
        };
        let path = project.create(&format).unwrap();
        assert!(eda_engine::vcs::Repo::new(&path).exists());
        let state = load_project(&path).unwrap();
        assert_eq!(state.manifest.name, "Multivibrator");
        assert_eq!(state.schematic.sheets[0].width, format.width);
        assert!(state.pcb.components.is_empty() && state.schematic.components.is_empty());
        assert!(path.with_file_name("Sheet1.cfsch").exists());
        assert!(path.with_file_name("PCB1.cfpcb").exists());
        assert!(path.with_file_name("fabrication.cfoutjob").exists());
        let (client, _host) = Opening::start(path)
            .worker
            .join()
            .unwrap()
            .unwrap()
            .unwrap();
        let reopened = client.snapshot().unwrap();
        assert_eq!(reopened.manifest.id, state.manifest.id);
        assert_eq!(reopened.schematic.id, state.schematic.id);
        assert_eq!(reopened.pcb.id, state.pcb.id);
        assert_eq!(reopened.output_job.id, state.output_job.id);
    }

    #[test]
    fn git_failure_reports_the_saved_manifest() {
        let root = tempfile::tempdir().unwrap();
        let mut project = form(root.path(), "Local");
        let dest = project.create(&PageFormat::default()).unwrap();
        project.git = true;
        fs::write(dest.with_file_name(".git"), "invalid gitdir").unwrap();
        let error = project.setup_git(&dest).unwrap_err().to_string();
        assert!(error.contains(&dest.display().to_string()) && error.contains("Open Project"));
        assert_eq!(load_project(&dest).unwrap().manifest.name, "Local");
    }

    #[cfg(unix)]
    #[test]
    fn maximum_manifest_leaf_saves_and_opens() {
        let root = tempfile::tempdir().unwrap();
        let name = "a".repeat(248);
        let path = form(root.path(), &name)
            .create(&PageFormat::default())
            .unwrap();
        let (client, _host) = Opening::start(path)
            .worker
            .join()
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(client.snapshot().unwrap().manifest.name, name);
    }

    #[test]
    fn corrupt_cancel_named_manifest_does_not_stop_mixed_opens() {
        let root = tempfile::tempdir().unwrap();
        let bad = root.path().join("Cancel.edaproj");
        fs::write(&bad, "broken").unwrap();
        let mut startup = Startup::opening(bad);
        let pending = vec![
            root.path().join("Valid.edaproj"),
            root.path().join("Free.edasch"),
        ];
        startup.files.pending = pending.clone();
        let ctx = egui::Context::default();
        while startup.opening.is_some() {
            ctx.run_ui(Default::default(), |ui| startup.loading(ui))
                .textures_delta
                .clear();
        }
        assert_eq!(startup.files.requests, pending);
        assert!(startup.results[0].contains("Cancel.edaproj"));
        startup.files.pending = pending;
        startup.stop_open("Opening cancelled".into());
        assert!(startup.files.pending.is_empty());
        assert!(startup.error.contains("Cancel.edaproj"));
    }
    #[test]
    fn dirty_power_io_review_cancel_failed_save_and_retry() {
        use super::super::{Command, group::Scope};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("power_io.edaproj");
        let state = eda_engine::fixture::power_io();
        save_all(&path, &state).unwrap();
        let (client, host) = Opening::start(path.clone())
            .worker
            .join()
            .unwrap()
            .unwrap()
            .unwrap();
        host.as_ref().unwrap().activate();
        let mut app = DesktopApp::new(client, host);
        app.new_project = form(root.path(), "Next");
        app.new_project.starter = true;
        let next = app.new_project.destination().unwrap();
        let ctx = egui::Context::default();
        assert!(app.execute_result(Command::SetNetLabel {
            label_id: state.schematic.labels[0].id,
            name: Some("SENSE".into()),
            position: None,
        }));
        app.begin_group_review(&ctx, Scope::Exit);
        assert!(app.group.review.is_some());
        ctx.run_ui(Default::default(), |_| {
            app.group_dialog(&ctx);
        })
        .textures_delta
        .clear();
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |_| {
                app.group_dialog(&ctx);
            },
        )
        .textures_delta
        .clear();
        assert!(app.group.review.is_none() && !next.exists());
        assert!(app.documents.dirty.contains(&state.schematic.id));

        let intent = root.path().join(".eda/save-all.intent");
        fs::write(&intent, "broken").unwrap();
        app.begin_group_review(&ctx, Scope::Save);
        assert!(!app.documents.dirty.is_empty() && !next.exists());
        assert_eq!(
            app.client.snapshot().unwrap().schematic.labels[0].name,
            "SENSE"
        );
        fs::remove_file(intent).unwrap();
        app.begin_group_review(&ctx, Scope::Save);
        app.create_project_files(app.revision.unwrap());
        assert_eq!(
            app.open_requested,
            Some(next.clone()),
            "{}",
            app.new_project.error
        );
        assert!(app.documents.dirty.is_empty());
        // Force host startup to fail after the new manifest has been saved.
        let sheet = next.with_file_name("Sheet1.cfsch");
        let original = fs::read(&sheet).unwrap();
        fs::write(&sheet, b"invalid schematic").unwrap();
        let mut startup = Startup::opening(app.open_requested.take().unwrap());
        startup.editor = Some(Box::new(app));
        while startup.opening.is_some() {
            ctx.run_ui(Default::default(), |ui| startup.loading(ui))
                .textures_delta
                .clear();
        }
        let editor = startup.editor.unwrap();
        assert_eq!(
            editor.client.record.manifest_path,
            path.canonicalize().unwrap()
        );
        assert!(editor.new_project_open);
        assert!(
            editor
                .new_project
                .error
                .contains(&next.display().to_string())
        );
        fs::write(&sheet, original).unwrap();
        drop(editor);
        assert_eq!(
            load_project(&path).unwrap().schematic.labels[0].name,
            "SENSE"
        );
        assert_eq!(load_project(&next).unwrap().manifest.name, "Next");
    }

    #[cfg(unix)]
    #[test]
    fn replaced_manifest_cannot_switch_back_to_the_retiring_owner() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a/test.edaproj");
        let b = root.path().join("b/test.edaproj");
        for path in [&a, &b] {
            save_all(path, &eda_engine::fixture::power_io()).unwrap();
        }
        let b = b.canonicalize().unwrap();
        let (client, owner) = Opening::start(a.clone())
            .worker
            .join()
            .unwrap()
            .unwrap()
            .unwrap();
        owner.as_ref().unwrap().activate();
        let selected = same_file::Handle::from_path(&b).unwrap();
        fs::rename(&b, b.with_extension("old")).unwrap();
        std::os::unix::fs::symlink(a, &b).unwrap();
        let error = Opening::selected(project_picker::Destination {
            path: b,
            file: selected,
            imported: None,
        })
        .worker
        .join()
        .unwrap()
        .err()
        .unwrap();
        assert!(error.to_string().contains("changed"));
        assert!(
            client
                .request(eda_session::ipc::Operation::ProjectGet)
                .unwrap()
                .error_code
                .is_none()
        );
    }

    #[test]
    fn retired_target_rejected_before_handoff_with_status_bar_hidden() {
        use super::super::{Client, Host};
        use eda_session::owner::SessionMode;
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a/test.edaproj");
        let b = root.path().join("b/test.edaproj");
        for path in [&a, &b] {
            save_all(path, &eda_engine::fixture::project_only("Demo")).unwrap();
        }
        let primary = Host::start(&a, SessionMode::Visible).unwrap();
        let other = Host::start(&b, SessionMode::Visible).unwrap();
        let mut view = DesktopApp::new(Client::attach(&a).unwrap(), Some(primary));
        view.free.docks.layout.status = false;
        let ctx = egui::Context::default();
        let destination = project_picker::Destination {
            imported: None,
            path: b.canonicalize().unwrap(),
            file: same_file::Handle::from_path(&b).unwrap(),
        };
        view.switch_requested = Some(destination);
        let dest = view.switch_requested.take().unwrap();
        let job = Opening::selected(dest);
        while !job.worker.is_finished() {
            std::thread::yield_now();
        }
        let revision = other.engine.lock().unwrap().revision();
        assert!(other.retire(revision));
        let mut startup = Startup {
            editor: Some(Box::new(view)),
            opening: Some(job),
            ..Default::default()
        };
        ctx.run_ui(Default::default(), |ui| startup.loading(ui))
            .textures_delta
            .clear();
        let editor = startup.editor.unwrap();
        assert!(
            editor
                .open_notice
                .as_ref()
                .unwrap()
                .contains("owner unavailable")
        );
        assert!(
            editor
                .client
                .request(eda_session::ipc::Operation::ProjectGet)
                .unwrap()
                .error_code
                .is_none()
        );
    }

    #[test]
    fn disconnected_secondary_can_exit_without_saving() {
        use super::super::{Client, Host};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("test.edaproj");
        let state = eda_engine::fixture::project_only("Demo");
        save_all(&path, &state).unwrap();
        let owner = Host::start(&path, eda_session::owner::SessionMode::Visible).unwrap();
        let mut view = DesktopApp::new(Client::attach(&path).unwrap(), None);
        drop(owner);
        view.begin_group_review(&egui::Context::default(), super::super::group::Scope::Exit);
        assert!(view.documents.exiting);
        assert_eq!(load_project(&path).unwrap(), state);
    }

    #[test]
    fn missing_child_and_background_owner_report_the_problem_and_allow_retry() {
        let root = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
        let state = load_project(&source).unwrap();
        let path = root.path().join("power_io.edaproj");
        save_all(&path, &state).unwrap();
        let start = || Opening::start(path.clone()).worker.join().unwrap();
        let child = root.path().join("IO.edasch");
        fs::rename(&child, child.with_extension("backup")).unwrap();
        // Strict open (management off) still identifies the exact missing member.
        let err = super::super::Host::prepare_visible(&path).err().unwrap();
        assert_eq!(err.to_string().matches("IO.edasch").count(), 1);
        let (_, managed) = start().unwrap().unwrap();
        let managed = managed.unwrap();
        assert_eq!(
            managed.missing_files().into_iter().collect::<Vec<_>>(),
            ["IO.edasch"]
        );
        drop(managed);
        fs::rename(child.with_extension("backup"), &child).unwrap();
        let host =
            super::super::Host::start(&path, eda_session::owner::SessionMode::Background).unwrap();
        let err = start().err().unwrap();
        assert!(format!("{err:#}").contains("background"));
        drop(host);
        let (client, host) = start().unwrap().unwrap();
        assert!(host.is_some());
        assert_eq!(client.snapshot().unwrap().manifest.id, state.manifest.id);
    }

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
        owner.as_ref().unwrap().activate();
        let (attached, other) = start().unwrap().unwrap();
        assert!(other.is_none());
        assert_eq!(attached.record.session_id, client.record.session_id);
        drop(owner);
        assert!(start().unwrap().unwrap().1.is_some());
    }
}
