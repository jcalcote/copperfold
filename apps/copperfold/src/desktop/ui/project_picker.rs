//! Project locations and lookups. Each lookup owns its reply handle. Navigation
//! and cancellation detach it so a late result cannot replace a newer list.
use super::{preferences::Preferences, startup};
use crate::desktop::surface;
use anyhow::{Context, Result};
use eframe::egui;
use std::{
    fs,
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::SystemTime,
};

pub(super) fn manifest(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| eda_format::native::PROJECT.matches(x))
}

pub(super) struct Destination {
    pub path: PathBuf,
    pub file: same_file::Handle,
    pub imported: Option<eda_model::Id>,
}
impl Destination {
    pub(super) fn check(&self) -> Result<()> {
        let unchanged = self.path.canonicalize().is_ok_and(|path| path == self.path)
            && same_file::Handle::from_path(&self.path).is_ok_and(|file| file == self.file);
        if let Some(id) = self.imported {
            anyhow::ensure!(
                unchanged
                    && fs::read_to_string(&self.path)
                        .is_ok_and(|text| eda_format::manifest::parse_project(&text)
                            .is_ok_and(|m| m.id == id)),
                "Saved import moved or changed at {}. Locate the original project and use File > Open Project.",
                self.path.display()
            );
        } else {
            anyhow::ensure!(unchanged, "Selected project changed. Select it again.");
        }
        Ok(())
    }
}

pub(super) struct Resolve(JoinHandle<Result<Destination, String>>);
impl Resolve {
    pub(super) fn new(path: PathBuf) -> Self {
        Self(std::thread::spawn(move || {
            path.canonicalize()
                .and_then(|path| {
                    let file = same_file::Handle::from_path(&path)?;
                    Ok(Destination {
                        path,
                        file,
                        imported: None,
                    })
                })
                .map_err(|e| format!("Cannot open {} · {e}", path.display()))
        }))
    }
}

pub(super) fn resolve(
    ctx: &egui::Context,
    slot: &mut Option<Resolve>,
) -> Option<Result<Destination, String>> {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *slot = None;
        return None;
    }
    let job = slot.as_ref()?;
    if job.0.is_finished() {
        return Some(
            slot.take()?
                .0
                .join()
                .unwrap_or_else(|_| Err("Project lookup stopped".into())),
        );
    }
    let response = surface::dialog(ctx, "project lookup").show(ctx, |ui| {
        ui.spinner();
        ui.label("Locating project…");
        ui.button("Cancel").clicked()
    });
    if response.inner || response.should_close() {
        *slot = None;
    }
    ctx.request_repaint();
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Location {
    Recent,
    Local,
    Closed,
}
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Name,
    Modified,
}

struct Row {
    path: PathBuf,
    folder: bool,
    modified: Option<SystemTime>,
    date: String,
    name: String,
    display: String,
    search: String,
}

#[cfg(not(windows))]
pub(super) fn local_date(t: SystemTime) -> Option<String> {
    let stamp = jiff::Timestamp::try_from(t).ok()?;
    let local = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(local.strftime("%Y-%m-%d %H:%M:%S").to_string())
}

#[cfg(windows)]
pub(super) fn local_date(t: SystemTime) -> Option<String> {
    use winsafe::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let epoch = SystemTime::UNIX_EPOCH.checked_sub(std::time::Duration::from_secs(11644473600))?;
    let ticks = u64::try_from(t.duration_since(epoch).ok()?.as_nanos() / 100).ok()?;
    let utc = FileTimeToSystemTime(&ticks.into()).ok()?;
    let d = SystemTimeToTzSpecificLocalTime(None, &utc).ok()?;
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        d.wYear, d.wMonth, d.wDay, d.wHour, d.wMinute, d.wSecond
    ))
}

impl Row {
    fn new(path: PathBuf, folder: bool, modified: Option<SystemTime>) -> Self {
        let display = path.display().to_string();
        Self {
            folder,
            modified,
            date: modified
                .and_then(local_date)
                .unwrap_or_else(|| "Unavailable".into()),
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            search: display.to_lowercase(),
            display,
            path,
        }
    }
    fn kind(&self) -> &'static str {
        if self.folder { "Folder" } else { "Project" }
    }
}

fn list(location: Location, dir: &Path, current: Option<&Path>) -> Result<Vec<Row>> {
    let mut rows = vec![];
    if location == Location::Local {
        for item in fs::read_dir(dir).with_context(|| dir.display().to_string())? {
            let item = item?;
            let path = item.path();
            let kind = item.file_type()?;
            if kind.is_dir() && matches!(item.file_name().to_str(), Some(".eda" | ".git")) {
                continue;
            }
            if kind.is_dir() || (kind.is_file() && manifest(&path)) {
                rows.push(Row::new(
                    path,
                    kind.is_dir(),
                    item.metadata().and_then(|m| m.modified()).ok(),
                ));
            }
        }
    } else {
        for path in startup::history(location == Location::Closed)? {
            if location == Location::Closed && Some(path.as_path()) == current {
                continue;
            }
            let modified = path
                .symlink_metadata()
                .ok()
                .filter(|m| m.is_file())
                .and_then(|m| m.modified().ok());
            rows.push(Row::new(path, false, modified));
        }
    }
    Ok(rows)
}

pub(super) struct Picker {
    pub exclude: Vec<PathBuf>,
    dir: PathBuf,
    current: Option<PathBuf>,
    location: Location,
    search: String,
    info: bool,
    rows: Vec<Row>,
    selected: Option<PathBuf>,
    sort: Option<(Sort, bool)>,
    error: Option<String>,
    job: Option<JoinHandle<Result<Vec<Row>>>>,
}

impl Picker {
    pub(super) fn recent(current: Option<&Path>) -> Self {
        Self::new(Location::Recent, current)
    }
    fn new(location: Location, current: Option<&Path>) -> Self {
        let folder = Preferences::load().unwrap_or_default().document_path;
        let dir = if folder.is_empty() {
            startup::default_parent()
        } else {
            folder.into()
        };
        let mut picker = Self {
            exclude: vec![],
            location,
            dir,
            current: current.map(Path::to_owned),
            search: String::new(),
            info: true,
            rows: vec![],
            selected: None,
            sort: None,
            error: None,
            job: None,
        };
        picker.load(location);
        picker
    }
    fn load(&mut self, location: Location) {
        self.rows.clear();
        self.location = location;
        self.search.clear();
        self.selected = None;
        self.sort = (location == Location::Local).then_some((Sort::Name, true));
        self.error = None;
        let dir = self.dir.clone();
        let current = self.current.clone();
        self.job = Some(std::thread::spawn(move || {
            list(location, &dir, current.as_deref())
        }));
    }
    fn sort(&mut self) {
        if let Some((by, asc)) = self.sort {
            self.rows.sort_by(|a, b| {
                let order = match by {
                    Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    Sort::Modified => a.modified.cmp(&b.modified),
                }
                .then(a.path.cmp(&b.path));
                if asc { order } else { order.reverse() }
            });
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(job) = self.job.take() {
            if job.is_finished() {
                match job
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("Lookup stopped")))
                {
                    Ok(rows) => {
                        self.rows = rows;
                        if self.location != Location::Local {
                            self.rows.retain(|r| {
                                !self.exclude.iter().any(|p| {
                                    p == &r.path
                                        || same_file::is_same_file(p, &r.path).unwrap_or(false)
                                })
                            });
                        }
                        self.sort();
                    }
                    Err(e) => self.error = Some(format!("Unavailable · {e:#}")),
                }
            } else {
                self.job = Some(job);
                ctx.request_repaint();
            }
        }
    }
    fn navigate(&mut self, dir: PathBuf) {
        self.dir = dir;
        self.load(Location::Local);
    }
    fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (location, title) in [
                (Location::Recent, "Recent"),
                (Location::Local, "Local Projects"),
                (Location::Closed, "Recently Closed"),
            ] {
                if ui
                    .selectable_label(self.location == location, title)
                    .clicked()
                {
                    self.load(location);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.toggle_value(&mut self.info, "Project Info");
            });
        });
        if self.location == Location::Local {
            ui.horizontal(|ui| {
                let up = ui
                    .add_enabled(self.dir.parent().is_some(), egui::Button::new("Up"))
                    .on_hover_text("Alt+Up")
                    .clicked()
                    || ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp));
                let mut next = if up {
                    self.dir.parent().map(Path::to_owned)
                } else {
                    None
                };
                egui::ScrollArea::horizontal()
                    .id_salt("breadcrumb")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for path in self.dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
                                if ui
                                    .button(
                                        path.file_name()
                                            .unwrap_or(path.as_os_str())
                                            .to_string_lossy()
                                            .as_ref(),
                                    )
                                    .on_hover_text(path.display().to_string())
                                    .clicked()
                                {
                                    next = Some(path.into());
                                }
                            }
                        });
                    });
                if let Some(dir) = next {
                    self.navigate(dir);
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Search");
            ui.text_edit_singleline(&mut self.search);
            if ui.button("Refresh").clicked() {
                self.load(self.location);
            }
        });
    }
    fn filtered(&mut self) -> Vec<usize> {
        let needle = self.search.to_lowercase();
        let indexes: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.search.contains(&needle).then_some(i))
            .collect();
        if !indexes
            .iter()
            .any(|&i| Some(&self.rows[i].path) == self.selected.as_ref())
        {
            self.selected = None;
        }
        indexes
    }
    fn table(&mut self, ui: &mut egui::Ui, height: f32) -> bool {
        let mut open = false;
        let name_width = ui.available_width() - 192.;
        ui.horizontal(|ui| {
            for (key, title) in [(Sort::Name, "Name"), (Sort::Modified, "Last Modified")] {
                let arrow = match self.sort {
                    Some((s, asc)) if s == key => {
                        if asc {
                            " (asc)"
                        } else {
                            " (desc)"
                        }
                    }
                    _ => "",
                };
                let width = if key == Sort::Name { name_width } else { 170. };
                if ui
                    .add_sized([width, 22.], egui::Button::new(format!("{title}{arrow}")))
                    .clicked()
                {
                    self.sort = Some((key, self.sort != Some((key, true))));
                    self.sort();
                }
            }
        });
        let rows = self.filtered();
        if self.job.is_some() {
            ui.spinner();
            ui.label("Loading…");
        } else if let Some(e) = &self.error {
            ui.add(egui::Label::new(e).wrap());
            if ui.button("Retry").clicked() {
                self.load(self.location);
            }
        } else if rows.is_empty() {
            ui.label(if self.rows.is_empty() {
                "No projects or folders here."
            } else {
                "No matches."
            });
        } else {
            egui::ScrollArea::vertical()
                .id_salt("projects")
                .max_height(height - 40.)
                .show_rows(ui, 44., rows.len(), |ui, range| {
                    for i in range {
                        let r = &self.rows[rows[i]];
                        let selected = self.selected.as_ref() == Some(&r.path);
                        let (rect, response) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 44.),
                            egui::Sense::click(),
                        );
                        let visuals = ui.style().interact_selectable(&response, selected);
                        ui.painter().rect_filled(rect, 4., visuals.weak_bg_fill);
                        let label = |ui: &mut egui::Ui,
                                     x: f32,
                                     y: f32,
                                     width: f32,
                                     text: egui::RichText| {
                            let cell = egui::Rect::from_min_size(
                                rect.min + egui::vec2(x, y),
                                egui::vec2(width, 19.),
                            );
                            ui.place(
                                cell,
                                egui::Label::new(text)
                                    .halign(egui::Align::Min)
                                    .selectable(false)
                                    .truncate(),
                            );
                        };
                        label(
                            ui,
                            7.,
                            2.,
                            name_width - 10.,
                            egui::RichText::new(format!("{}  ·  {}", r.kind(), r.name)).strong(),
                        );
                        label(ui, name_width + 8., 2., 170., egui::RichText::new(&r.date));
                        label(
                            ui,
                            7.,
                            22.,
                            rect.width() - 14.,
                            egui::RichText::new(&r.display),
                        );
                        let response = response.on_hover_text(&r.display);
                        if response.clicked() {
                            self.selected = Some(r.path.clone());
                            open |= response.double_clicked();
                        }
                    }
                });
        }
        open
    }
    fn selection(&self) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| self.selected.as_ref() == Some(&r.path))
    }
    fn dialog(&mut self, ctx: &egui::Context) -> (bool, Option<PathBuf>) {
        self.poll(ctx);
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut open = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let mut result = None;
        let dialog = surface::dialog(ctx, "open project").show(ctx, |ui| {
            let width = (ctx.content_rect().width() - 60.).min(970.);
            let height = (ctx.content_rect().height() - 280.).clamp(145., 410.);
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.heading("Open Project");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel |= ui.button("×").on_hover_text("Close").clicked();
                });
            });
            self.navigation(ui);
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    let w = if self.info { width - 270. } else { width };
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(w);
                            ui.set_min_height(height);
                            open |= self.table(ui, height);
                        },
                    );
                    if self.info {
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("info")
                            .max_height(height)
                            .show(ui, |ui| {
                                ui.set_width(230.);
                                ui.vertical(|ui| {
                                    ui.heading("Project Info");
                                    if let Some(row) = self.selection() {
                                        ui.label(row.kind());
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&row.name).strong(),
                                            )
                                            .wrap(),
                                        );
                                        ui.add(egui::Label::new(&row.display).wrap());
                                        ui.label("Last Modified (local)");
                                        ui.label(&row.date);
                                    } else {
                                        ui.label("Select a folder or project.");
                                    }
                                });
                            });
                    }
                },
            );
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Browse…").clicked() {
                    result = super::super::pick_project(
                        (self.location == Location::Local).then_some(self.dir.as_path()),
                    );
                    open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel |= ui.button("Cancel").clicked();
                    open |= ui
                        .add_enabled(self.selected.is_some(), egui::Button::new("Open"))
                        .clicked();
                });
            });
        });
        if cancel || dialog.should_close() {
            return (true, None);
        }
        if open && let Some(row) = self.selection() {
            if row.folder {
                self.navigate(row.path.clone());
            } else {
                result = Some(row.path.clone());
            }
        }
        (result.is_some(), result)
    }
}

pub(super) fn show(ctx: &egui::Context, slot: &mut Option<Picker>) -> Option<PathBuf> {
    let (close, path) = slot.as_mut()?.dialog(ctx);
    if close {
        *slot = None;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_lookup_navigation_and_filter_never_reuse_a_hidden_choice() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let nested = dir.join("rev.β.edaproj");
        fs::create_dir(&nested).unwrap();
        let name = "Démo.edaproj";
        let path = dir.join(name);
        fs::write(&path, b"not parsed").unwrap();
        fs::write(nested.join(name), b"hidden").unwrap();
        fs::write(dir.join("notes.txt"), b"ignore").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&nested, dir.join("alias.edaproj")).unwrap();
        let mut picker = Picker::recent(None);
        picker.navigate(nested.clone());
        picker.navigate(dir.into());
        let ctx = egui::Context::default();
        while picker.job.is_some() {
            picker.poll(&ctx);
        }
        assert_eq!(picker.rows.len(), 2);
        picker.selected = Some(path.clone());
        picker.sort = Some((Sort::Modified, false));
        picker.sort();
        picker.search = "DÉMO".into();
        assert_eq!(picker.filtered().len(), 1);
        assert_eq!(picker.selection().unwrap().path, path);
        assert_ne!(picker.selection().unwrap().date, "Unavailable");
        picker.search = "β".into();
        assert_eq!(picker.filtered().len(), 1);
        assert!(picker.selected.is_none());
        picker.selected = Some(nested.clone());
        assert!(picker.selection().unwrap().folder);
        picker.navigate(nested);
        assert!(picker.selection().is_none());
        assert!(picker.search.is_empty());
    }
}
