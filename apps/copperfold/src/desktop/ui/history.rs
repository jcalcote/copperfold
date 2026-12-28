use super::*;
use anyhow::{Context, Result, bail, ensure};
use eda_engine::{
    commands::attachments,
    vcs::{FileRevision, Repo},
};
use eda_format::{
    project_io,
    recovery::{self, timeline::Review},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
pub(super) mod compare;
mod local;
mod reference;
use reference::{Revision, Source};

pub(super) fn entries(ui: &mut egui::Ui) -> Option<bool> {
    for (legacy, title) in [(false, "Storage Manager"), (true, "Local History (Legacy)")] {
        if ui.button(title).clicked() {
            ui.close();
            return Some(legacy);
        }
    }
    None
}
fn date(t: u64) -> String {
    project_picker::local_date(SystemTime::UNIX_EPOCH + Duration::from_nanos(t)).unwrap_or_default()
}
fn modified(p: &Path) -> u64 {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_nanos() as u64)
}
pub(super) fn identity(path: &Path) -> Result<Id> {
    Ok(
        match attachments::kind(path).context("Select a native document")? {
            DocumentKind::Drawing => {
                serde_json::from_slice::<eda_model::project::DrawingFile>(&fs::read(path)?)?.id
            }
            DocumentKind::OutputJob => {
                eda_format::manifest::parse_output_job(&fs::read_to_string(path)?)?.id
            }
            DocumentKind::ActiveBom => project_io::parse_bom(&fs::read(path)?)?.id,
            _ => eda_format::cfb::read(path)?.id,
        },
    )
}

#[derive(Clone, Debug, PartialEq)]
struct Doc {
    path: PathBuf,
    owner: Id,
    project: Option<PathBuf>,
    revision: Option<ProjectRevision>,
    id: Option<Id>,
    dirty: bool,
    open: bool,
    active: bool,
    cursor: usize,
}
enum Desk<'a> {
    Project(&'a mut DesktopApp),
    Free(&'a mut free::Files),
}
impl Desk<'_> {
    fn files(&self) -> &free::Files {
        match self {
            Self::Project(a) => &a.free,
            Self::Free(f) => f,
        }
    }
    fn files_mut(&mut self) -> &mut free::Files {
        match self {
            Self::Project(a) => &mut a.free,
            Self::Free(f) => f,
        }
    }
    fn owner(&self, id: Id) -> Result<&DesktopApp> {
        let Self::Project(app) = self else {
            bail!("Project closed")
        };
        app.editors()
            .find(|a| a.session() == id)
            .context("Project closed")
    }
    fn owner_mut(&mut self, id: Id) -> Result<&mut DesktopApp> {
        let Self::Project(app) = self else {
            bail!("Project closed")
        };
        app.owner_mut(id).context("Project closed")
    }
    fn docs(&self) -> Vec<Doc> {
        let free = self.files();
        let mut docs = free
            .storage_paths()
            .into_iter()
            .map(|(owner, path, dirty, cursor)| Doc {
                path,
                owner,
                id: None,
                revision: None,
                project: None,
                dirty,
                open: true,
                active: free.active == Some(owner),
                cursor,
            })
            .collect::<Vec<_>>();
        if let Self::Project(app) = self {
            for a in app.editors().filter(|a| !a.documents.project_closed) {
                let Some(state) = &a.state else { continue };
                let path = &a.client.record.manifest_path;
                let members = a.members();
                let base = Doc {
                    path: path.clone(),
                    owner: a.session(),
                    project: Some(path.clone()),
                    revision: a.revision,
                    id: Some(state.manifest.id),
                    dirty: a.documents.dirty.contains(&state.manifest.id),
                    open: false,
                    active: false,
                    cursor: 0,
                };
                for d in &state.manifest.documents {
                    let view = members.iter().find(|m| m.id == d.id).map(|m| m.view);
                    let local = app.session() == a.session();
                    let open = view.is_some_and(|v| {
                        app.documents.nav.order.contains(&if local {
                            v
                        } else {
                            v.owned(a.session())
                        })
                    });
                    docs.push(Doc {
                        path: path.with_file_name(&d.path),
                        id: Some(d.id),
                        dirty: a.documents.dirty.contains(&d.id),
                        open,
                        active: local && open && view == app.active_view(),
                        ..base.clone()
                    });
                }
                for p in state.manifest.attachments.values() {
                    docs.push(Doc {
                        path: path.with_file_name(p),
                        id: None,
                        ..base.clone()
                    });
                }
                docs.push(base);
            }
        }
        docs
    }
    fn check(&self, d: &Doc) -> Result<()> {
        let docs = self.docs();
        ensure!(
            docs.iter().filter(|x| x.path == d.path).count() == 1 && docs.contains(d),
            "File, focus or owner changed. Refresh and review."
        );
        if d.project.is_some() {
            let a = self.owner(d.owner)?;
            let host = a._host.as_ref().context("Use the owning desktop")?;
            host.storage_review(d.revision.context("Project unavailable")?, |_| Ok(()))?;
        }
        Ok(())
    }
    fn bytes(&self, d: &Doc) -> Result<Vec<u8>> {
        self.check(d)?;
        if let Some(project) = &d.project {
            let a = self.owner(d.owner)?;
            if !d.dirty {
                return Ok(fs::read(&d.path)?);
            }
            let state = a.state.as_ref().context("Project unavailable")?;
            if project == &d.path {
                return Ok(eda_format::manifest::write_project(&state.manifest)?.into_bytes());
            }
            let member = state
                .manifest
                .documents
                .iter()
                .find(|m| Some(m.id) == d.id)
                .context("Missing member")?;
            return a
                ._host
                .as_ref()
                .unwrap()
                .storage_review(d.revision.unwrap(), |e| {
                    Ok(project_io::snapshot_bytes(
                        project,
                        state,
                        member,
                        &e.saved_snapshot().manifest,
                    )?)
                });
        }
        self.files().storage_bytes(d.owner)
    }
    fn review(&self, d: &Doc) -> Result<Review> {
        let m = if d.project.is_some() {
            Some(
                &self
                    .owner(d.owner)?
                    .state
                    .as_ref()
                    .context("Missing project")?
                    .manifest,
            )
        } else {
            None
        };
        let id = identity(&d.path)?;
        ensure!(d.id.is_none_or(|v| v == id), "Document identity changed");
        let mut review = Review::browse(
            recovery::Source {
                project: d.project.clone(),
                path: d.path.clone(),
                id,
                revision: project_io::prior_revision(&d.path, attachments::kind(&d.path))?
                    .context("Save first")?,
            },
            m,
        )?;
        if attachments::kind(&d.path) == Some(DocumentKind::Drawing) {
            review.events.retain(|event| {
                if let Err(e) = event.bytes().and_then(|b| {
                    eda_session::local_history::validate_payload(&d.path, &b).map(|_| ())
                }) {
                    review
                        .warnings
                        .push(format!("{:?} · {e:#}", event.paths().next()));
                    false
                } else {
                    true
                }
            });
        }
        Ok(review)
    }
    fn open(&mut self, paths: &[PathBuf]) {
        self.files_mut().requests.extend_from_slice(paths);
    }
}

impl DesktopApp {
    pub(super) fn open_local_history(&mut self, legacy: bool) {
        if let Some(path) = self
            .document_id(self.tab)
            .and_then(|id| {
                self.state
                    .as_ref()?
                    .manifest
                    .documents
                    .iter()
                    .find(|d| d.id == id)
            })
            .map(|d| self.client.record.manifest_path.with_file_name(&d.path))
        {
            self.free.storage.request = Some((path, legacy));
        } else {
            self.reveal(PanelTab::Storage);
        }
    }
    pub(super) fn history_body(&mut self, ui: &mut egui::Ui, t: PanelTab, refresh: bool) {
        if self.free.active.is_some() {
            self.free.history_body(ui, t, refresh);
            return;
        }
        let mut m = std::mem::take(&mut self.free.storage);
        m.body(ui, t, refresh, &mut Desk::Project(self));
        self.free.storage = m
    }
    pub(super) fn history_dialog(&mut self, ctx: &egui::Context) {
        if self.free.active.is_some() {
            self.free
                .standalone_storage(ctx, self.preferences.navigation_dim);
            return;
        }
        let mut manager = std::mem::take(&mut self.free.storage);
        for a in self.group.parked.values_mut() {
            if let Some(req) = a.free.storage.request.take() {
                manager.request = Some(req);
            }
        }
        let dim = self.preferences.navigation_dim;
        manager.show(ctx, &mut Desk::Project(self), dim);
        self.free.storage = manager;
    }
}
impl free::Files {
    pub(super) fn history_body(&mut self, ui: &mut egui::Ui, t: PanelTab, refresh: bool) {
        let mut m = std::mem::take(&mut self.storage);
        m.body(ui, t, refresh, &mut Desk::Free(self));
        self.storage = m
    }
    pub(super) fn storage_project(&mut self, ui: &mut egui::Ui) {
        self.storage.physical(ui);
        ui.menu_button("History & Version Control", |ui| {
            if let Some(legacy) = entries(ui)
                && let Some(path) = self
                    .active
                    .and_then(|id| self.named(id))
                    .map(|l| l.path.clone())
            {
                self.storage.request = Some((path, legacy));
            }
        });
    }
    pub(super) fn storage_menus(&mut self, ui: &mut egui::Ui, mixed: bool) {
        if !mixed {
            ui.menu_button("Project", |ui| self.storage_project(ui));
        }
        ui.menu_button("View", |ui| {
            if ui.button("Full Screen    Alt+F5").clicked() {
                self.windows.toggle_full(ui.ctx(), Id::nil());
                ui.close()
            }
            ui.menu_button("Panels", |ui| {
                self.docks.entries(ui, panel_groups::Editor::Free)
            });
            ui.menu_button("Desktop Layouts", |ui| self.docks.layouts_menu(ui));
            ui.checkbox(&mut self.docks.layout.status, "Status Bar");
        });
    }
    pub(super) fn standalone_storage(&mut self, ctx: &egui::Context, dim: u8) {
        let mut manager = std::mem::take(&mut self.storage);
        manager.show(ctx, &mut Desk::Free(self), dim);
        self.storage = manager;
    }
}

enum Origin {
    Document,
    Saved,
    Local(usize),
    Git(FileRevision),
}
struct Row {
    native_revision: Option<u64>,
    disk: recovery::timeline::Artifact,
    title: String,
    time: u64,
    path: PathBuf,
    origin: Origin,
    doc: Option<Doc>,
}
struct Record {
    doc: Doc,
    review: Review,
}
#[derive(Default)]
pub(super) struct Manager {
    pub request: Option<(PathBuf, bool)>,
    legacy: bool,
    classic: bool,
    auto: bool,
    only: bool,
    tree: local::Tree,
    rows: Vec<Row>,
    records: Vec<Record>,
    selected: Vec<usize>,
    anchor: Option<usize>,
    error: String,
    dialog: Option<Dialog>,
    label: String,
    override_label: bool,
    days: u32,
    review_time: u64,
    cutoff: String,
    mode: u8,
    minimum: usize,
    differences: bool,
    storage: bool,
    loose: bool,
    result: Option<compare::Comparison>,
    opened: Vec<compare::Comparison>,
    active_open: Option<usize>,
    pending: Option<std::thread::JoinHandle<(Vec<Row>, Vec<String>)>>,
    reference: String,
    paste: bool,
    focus_row: Option<usize>,
    active_pane: usize,
    dragging: bool,
    subjects: Vec<Doc>,
    watched: Vec<recovery::timeline::Artifact>,
    inspected: Option<Instant>,
    choose: bool,
    advanced: bool,
    pair: [usize; 2],
    dim: u8,
}
#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Label,
    Revert,
    Delete,
    Purge,
}
impl Manager {
    pub(super) fn physical(&mut self, ui: &mut egui::Ui) {
        if ui.button("Show Physical Differences…").clicked() {
            self.choose = true;
            self.advanced = false;
            self.pair = [0, 1];
            self.error.clear();
            ui.close();
        }
    }
    fn load(&mut self, desk: &Desk) -> Result<()> {
        self.pending = None;
        self.focus_row = None;
        self.active_pane = 0;
        self.dragging = false;
        let mut git = Vec::new();
        self.rows.clear();
        self.records.clear();
        self.selected.clear();
        self.anchor = None;
        let docs = desk.docs();
        let mut paths = std::collections::BTreeSet::new();
        for selected in &self.tree.selected {
            if self.only && !self.legacy {
                paths.extend(
                    docs.iter()
                        .filter(|d| d.path.starts_with(selected))
                        .map(|d| d.path.clone()),
                );
            } else {
                local::collect_paths(selected, &mut paths)?;
            }
        }
        for path in paths.into_iter().filter(|p| p.is_file()) {
            recovery::safe(&path)?;
            let doc = docs.iter().find(|d| d.path == path).cloned();
            let disk = recovery::timeline::Artifact::read(&path)?.0;
            let mut row = |title: String, time: u64, origin, native_revision| {
                self.rows.push(Row {
                    native_revision,
                    path: path.clone(),
                    disk: disk.clone(),
                    doc: doc.clone(),
                    title,
                    time,
                    origin,
                })
            };
            let leaf = path.file_name().unwrap().to_string_lossy();
            if let Some(d) = &doc {
                row(
                    format!(
                        "{leaf} · Document{} · session {}",
                        if d.dirty { " * unsaved" } else { "" },
                        d.revision.map_or(d.cursor as u64, |r| r.sequence)
                    ),
                    recovery::now()?,
                    Origin::Document,
                    None,
                );
            }
            let revision = attachments::kind(&path)
                .and_then(|kind| project_io::prior_revision(&path, Some(kind)).ok().flatten());
            let label = revision.map_or_else(String::new, |v| format!(" · r{v}"));
            row(
                format!("{leaf} · Last Saved Contents{label}"),
                modified(&path),
                Origin::Saved,
                revision,
            );
            if let Some(d) = &doc
                && attachments::kind(&path).is_some()
            {
                let review = match desk.review(d) {
                    Ok(r) => r,
                    Err(e) => {
                        self.error = format!("{} · {e:#}", path.display());
                        if !self.legacy {
                            git.push((path, disk, doc));
                        }
                        continue;
                    }
                };
                if !review.warnings.is_empty() {
                    self.error = review.warnings.join("\n");
                }
                for (i, e) in review.events.iter().enumerate() {
                    if !e.auto || self.auto {
                        row(
                            format!("Local {} · {leaf}", e.name()),
                            e.time,
                            Origin::Local(i),
                            Some(e.revision),
                        );
                    }
                }
                self.records.push(Record {
                    doc: d.clone(),
                    review,
                });
            }
            if !self.legacy {
                git.push((path, disk, doc));
            }
        }
        self.order();
        if !git.is_empty() {
            let local_times = self
                .rows
                .iter()
                .map(|r| (r.path.clone(), r.time / 1_000_000_000))
                .collect::<HashSet<_>>();
            self.pending = Some(std::thread::spawn(move || {
                let mut rows = vec![];
                let mut errors = vec![];
                for (path, disk, doc) in git {
                    match Repo::new(&path).timeline(&path) {
                        Ok(revs) => {
                            for rev in revs {
                                let native_revision = if local_times
                                    .contains(&(path.clone(), rev.time))
                                {
                                    Repo::new(&path)
                                        .file_revision(&rev)
                                        .ok()
                                        .and_then(|bytes| eda_format::cfb::read_bytes(&bytes).ok())
                                        .map(|d| d.revision)
                                } else {
                                    None
                                };
                                let detail = native_revision
                                    .map_or_else(String::new, |r| format!(" · r{r}"));
                                rows.push(Row {
                                    native_revision,
                                    path: path.clone(),
                                    disk: disk.clone(),
                                    doc: doc.clone(),
                                    title: format!(
                                        "Git {}{detail} · {} · {} · {}",
                                        &rev.hash[..10],
                                        rev.author,
                                        rev.subject,
                                        rev.path
                                    ),
                                    time: rev.time.saturating_mul(1_000_000_000),
                                    origin: Origin::Git(rev),
                                });
                            }
                        }
                        Err(e) => errors.push(format!("Git · {e}")),
                    }
                }
                (rows, errors)
            }));
        }
        Ok(())
    }
    fn order(&mut self) {
        // Git has second precision. A local backup of an older revision
        // may have been written in the same second as the newer commit.
        let ties = self
            .rows
            .iter()
            .filter(|r| matches!(r.origin, Origin::Git(_)))
            .map(|r| (r.path.clone(), r.time / 1_000_000_000))
            .collect::<HashSet<_>>();
        self.rows.sort_by_key(|r| {
            let sec = r.time / 1_000_000_000;
            let rev = if ties.contains(&(r.path.clone(), sec)) {
                r.native_revision
            } else {
                None
            };
            std::cmp::Reverse((sec, matches!(r.origin, Origin::Document), rev, r.time))
        });
    }
    fn poll(&mut self, ui: &mut egui::Ui) -> Result<()> {
        if self.pending.as_ref().is_some_and(|w| w.is_finished()) {
            let (rows, errors) = self
                .pending
                .take()
                .unwrap()
                .join()
                .map_err(|_| anyhow::anyhow!("Git history interrupted. Refresh."))?;
            self.rows.extend(rows);
            self.order();
            self.selected.clear();
            self.anchor = None;
            self.focus_row = None;
            self.active_pane = 0;
            self.error.push_str(&errors.join("\n"));
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading Git history…");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }
        Ok(())
    }
    fn selected_local(&self) -> Result<(&Record, usize)> {
        ensure!(self.selected.len() == 1, "Select one historical version");
        let row = self.rows.get(self.selected[0]).context("Refresh history")?;
        let Origin::Local(index) = row.origin else {
            bail!("Choose a local historical version")
        };
        Ok((self.record(&row.path)?, index))
    }
    fn record(&self, path: &Path) -> Result<&Record> {
        self.records
            .iter()
            .find(|r| r.doc.path == path)
            .context("Refresh history")
    }
    fn view(&mut self, desk: &Desk, compare: bool) -> Result<()> {
        ensure!(
            self.selected.len() == if compare { 2 } else { 1 },
            "Select exactly {} versions",
            if compare { 2 } else { 1 }
        );
        if compare {
            self.result = None;
        }
        let mut sources = vec![];
        let mut contexts = vec![];
        let mut files = vec![];
        let mut subjects = vec![];
        let mut watched = vec![];
        self.selected.sort_unstable();
        for &i in &self.selected {
            let row = &self.rows[i];
            let disk_bytes = if matches!(row.origin, Origin::Git(_)) {
                // A commit and its own project context are immutable. The
                // working tree need not be clean to inspect those snapshots.
                if let Some(doc) = &row.doc {
                    subjects.push(doc.clone());
                }
                Vec::new()
            } else {
                let disk_bytes = row.disk.check()?;
                watched.push(row.disk.clone());
                if let Some(doc) = &row.doc {
                    desk.check(doc)?;
                    subjects.push(doc.clone());
                }
                if let Ok(r) = self.record(&row.path)
                    && r.review.warnings.is_empty()
                {
                    r.review.check()?;
                }
                disk_bytes
            };
            let bytes = match &row.origin {
                Origin::Document => desk.bytes(row.doc.as_ref().unwrap())?,
                Origin::Saved => {
                    ensure!(modified(&row.path) == row.time, "Disk changed. Refresh");
                    disk_bytes
                }
                Origin::Local(index) => {
                    let event = &self.record(&row.path)?.review.events[*index];
                    watched.extend(event.artifacts().iter().cloned());
                    event.bytes()?
                }
                Origin::Git(rev) => Repo::new(&row.path).file_revision(rev)?,
            };
            let mut source = None;
            let mut context = None;
            let mut title = format!(
                "{} · {} · {}",
                row.title,
                date(row.time),
                row.path.display()
            );
            if let Origin::Git(r) = &row.origin {
                title = format!("{} · {} · {}", row.title, date(row.time), r.hash);
            }
            if let Some(doc) = &row.doc
                && let Some(project) = &doc.project
                && let Some(id) = doc.id
                && let Some(state) = desk.owner(doc.owner)?.state.as_ref()
            {
                let revision = match &row.origin {
                    Origin::Git(rev) => {
                        if let Ok((path, data, snapshot)) =
                            Repo::new(project).review_member(&rev.hash, state, id)
                            && rev.path == path
                            && data == bytes
                        {
                            context = Some(snapshot);
                            Some(Revision::Git(rev.hash.clone()))
                        } else {
                            title.push_str(" · historical project context unavailable");
                            None
                        }
                    }
                    Origin::Local(index) => {
                        let e = &self.record(&row.path)?.review.events[*index];
                        Some(Revision::Local {
                            time: e.time,
                            sequence: e.sequence,
                        })
                    }
                    Origin::Document => {
                        context = Some(state.clone());
                        None
                    }
                    Origin::Saved => {
                        context = Some(
                            desk.owner(doc.owner)?
                                ._host
                                .as_ref()
                                .unwrap()
                                .storage_review(doc.revision.unwrap(), |e| {
                                    Ok(e.saved_snapshot().clone())
                                })?,
                        );
                        None
                    }
                };
                if let Ok(native) = eda_format::cfb::read_bytes(&bytes) {
                    ensure!(
                        native.id == id,
                        "Document replaced. Choose revisions with the same identity."
                    );
                    source = revision.map(|revision| Source {
                        project: state.manifest.id,
                        document: id,
                        digest: recovery::digest(&bytes),
                        revision,
                    });
                }
            }
            sources.push(source);
            contexts.push(context);
            files.push((row.path.clone(), title, bytes));
        }
        let options = subjects
            .iter()
            .find_map(|d| desk.owner(d.owner).ok())
            .map(|a| &a.comparator);
        let mut filters = options.map_or([false; 3], |o| o.0);
        filters.reverse();
        let mut result = compare::Comparison::new(
            files,
            &compare::Options(filters),
            self.dim,
            &contexts.iter().map(Option::as_ref).collect::<Vec<_>>(),
        )?;
        result.sources = sources;
        if compare {
            let [a, b] = [&self.rows[self.selected[0]], &self.rows[self.selected[1]]];
            if a.time / 1_000_000_000 == b.time / 1_000_000_000
                && (matches!(a.origin, Origin::Git(_)) || matches!(b.origin, Origin::Git(_)))
                && (a.native_revision.is_none()
                    || b.native_revision.is_none()
                    || a.native_revision == b.native_revision
                    || a.path != b.path)
            {
                result.notice =
                    "Same-second timestamps · order uncertain, left treated as After".into();
            }
            result.orient_newest();
            self.result = Some(result);
            self.active_open = None;
            self.subjects = subjects;
            self.watched = watched;
            self.inspected = None;
        } else {
            self.active_open = Some(self.opened.len());
            self.opened.push(result);
        }
        self.differences = true;
        Ok(())
    }
    fn compare(
        &mut self,
        desk: &Desk,
        subjects: Vec<Doc>,
        files: Vec<(PathBuf, String, Vec<u8>)>,
    ) -> Result<()> {
        self.result = None;
        self.subjects.clear();
        self.watched.clear();
        self.inspected = None;
        ensure!(
            files.len() == 1 || attachments::kind(&files[0].0) == attachments::kind(&files[1].0),
            "Choose matching document types"
        );
        let default = compare::Options::default();
        let options = subjects
            .iter()
            .find_map(|d| desk.owner(d.owner).ok())
            .map_or(&default, |a| &a.comparator);
        let owners = files
            .iter()
            .map(|f| {
                subjects
                    .iter()
                    .find(|d| d.path == f.0)
                    .and_then(|d| desk.owner(d.owner).ok())
                    .and_then(|a| a.state.as_ref())
            })
            .collect::<Vec<_>>();
        let diff = compare::Comparison::new(files, options, self.dim, &owners)?;
        self.result = Some(diff);
        self.active_open = None;
        self.differences = true;
        self.subjects = subjects;
        Ok(())
    }
    fn restore(&self, desk: &mut Desk) -> Result<()> {
        let (r, i) = self.selected_local()?;
        desk.check(&r.doc)?;
        r.review.check()?;
        let key = r.review.events[i]
            .native
            .as_ref()
            .and_then(|p| p.file_name())
            .context("Restore to Editor requires a native project backup")?
            .to_string_lossy()
            .into_owned();
        let a = desk.owner_mut(r.doc.owner)?;
        let response = a.client.request(Operation::RestoreLocalVersion {
            document_id: r.review.source.id,
            key,
            expected_revision: r.doc.revision.unwrap(),
        })?;
        if let Some(error) = response.error_message {
            bail!("{error}");
        }
        a.refresh();
        Ok(())
    }
    fn targets(&self, kind: Dialog) -> Result<Vec<(&Record, Vec<usize>)>> {
        if matches!(kind, Dialog::Label | Dialog::Revert) {
            let (r, i) = self.selected_local()?;
            return Ok(vec![(r, vec![i])]);
        }
        let mut targets = vec![];
        for record in &self.records {
            let mut indices = vec![];
            if kind == Dialog::Delete {
                for &i in &self.selected {
                    let row = &self.rows[i];
                    let Origin::Local(index) = row.origin else {
                        bail!("Only local historical versions can be deleted")
                    };
                    if row.path == record.doc.path {
                        indices.push(index);
                    }
                }
            } else {
                if self.mode == 2 {
                    self.cutoff
                        .parse::<jiff::civil::Date>()
                        .context("Use YYYY-MM-DD")?;
                }
                for (i, e) in record.review.events.iter().enumerate().skip(self.minimum) {
                    if e.label.is_some() && !self.override_label {
                        continue;
                    }
                    if match self.mode {
                        1 => {
                            self.review_time.saturating_sub(e.time)
                                > u64::from(self.days).saturating_mul(86_400_000_000_000)
                        }
                        2 => date(e.time)
                            .get(..10)
                            .is_some_and(|d| d < self.cutoff.as_str()),
                        _ => true,
                    } {
                        indices.push(i);
                    }
                }
            }
            if !indices.is_empty() {
                targets.push((record, indices));
            }
        }
        ensure!(!targets.is_empty(), "No eligible versions");
        Ok(targets)
    }
    fn apply(&self, desk: &mut Desk, kind: Dialog) -> Result<()> {
        let targets = self.targets(kind)?;
        for (r, _) in &targets {
            desk.check(&r.doc)?;
            r.review.check()?;
        }
        for (r, indices) in targets {
            let d = &r.doc;
            if let Some(rev) = d.revision {
                let a = desk.owner_mut(d.owner)?;
                ensure!(!a.snapshot_busy(), "Finish current command first");
                let host = a._host.as_ref().context("Use owning desktop")?;
                if kind == Dialog::Revert {
                    host.revert(rev, &r.review, indices[0])?;
                    a.refresh();
                    a.reserve_members()?;
                } else {
                    host.storage_review(rev, |_| {
                        r.review.apply(
                            &indices,
                            (kind == Dialog::Label).then_some(self.label.trim()),
                            self.override_label,
                        )
                    })?;
                }
            } else if kind == Dialog::Revert {
                desk.files_mut()
                    .storage_revert(d.owner, &r.review, indices[0])?;
            } else {
                r.review.apply(
                    &indices,
                    (kind == Dialog::Label).then_some(self.label.trim()),
                    self.override_label,
                )?;
            }
        }
        Ok(())
    }
    fn confirm(&mut self, ctx: &egui::Context, desk: &mut Desk) {
        let Some(kind) = self.dialog else { return };
        let mut ok = false;
        let dialog = surface::dialog(ctx, "storage review").show(ctx, |ui| {
            ui.heading(match kind {
                Dialog::Label => "Apply Label",
                Dialog::Revert => "Revert to",
                Dialog::Delete => "Delete Versions",
                Dialog::Purge => "Purge History",
            });
            if kind == Dialog::Label {
                ui.label("Label · up to 64 characters");
                ui.text_edit_singleline(&mut self.label);
            }
            if kind == Dialog::Revert {
                ui.label(
                    "Replace saved contents and clear Undo. Save or discard pending edits first.",
                );
            }
            if kind == Dialog::Purge {
                ui.radio_value(&mut self.mode, 0, "All versions");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.mode, 1, "Older than days");
                    ui.add(egui::DragValue::new(&mut self.days));
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.mode, 2, "Before date");
                    ui.text_edit_singleline(&mut self.cutoff);
                });
                ui.horizontal(|ui| {
                    ui.label("Minimum versions to keep per file");
                    ui.add(egui::DragValue::new(&mut self.minimum));
                });
                ui.small("Includes hidden AutoSave history. Recovery slots remain intact.");
            }
            if matches!(kind, Dialog::Delete | Dialog::Purge) {
                ui.checkbox(
                    &mut self.override_label,
                    "Also delete protected labeled versions",
                );
            }
            let mut valid = false;
            match self.targets(kind) {
                Err(e) => {
                    ui.label(e.to_string());
                }
                Ok(targets) => {
                    valid = true;
                    ui.label(format!(
                        "{} versions · {} documents",
                        targets.iter().map(|(_, v)| v.len()).sum::<usize>(),
                        targets.len()
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(230.)
                        .show(ui, |ui| {
                            for (r, indices) in targets {
                                ui.strong(r.doc.path.display().to_string());
                                for i in indices {
                                    let e = &r.review.events[i];
                                    ui.label(format!("{} · {}", e.name(), date(e.time)));
                                    for path in e.paths() {
                                        ui.small(path.display().to_string());
                                    }
                                    if kind == Dialog::Delete
                                        && e.label.is_some()
                                        && !self.override_label
                                    {
                                        valid = false;
                                    }
                                }
                            }
                        });
                }
            }
            if kind == Dialog::Label && !(1..=64).contains(&self.label.trim().chars().count()) {
                valid = false;
            }
            ui.horizontal(|ui| {
                ok = ui
                    .add_enabled(valid, egui::Button::new("Confirm"))
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if ok {
            self.dialog = None;
            self.error = match self.apply(desk, kind) {
                Ok(()) => "History updated".into(),
                Err(e) => format!("Check remaining versions · {e:#}"),
            };
            if let Err(e) = self.load(desk) {
                self.error.push_str(&format!(" · {e:#}"));
            }
            for warning in recovery::warnings() {
                self.error.push_str(&format!(" · {warning}"));
            }
        } else if dialog.should_close() {
            self.dialog = None;
        }
    }
}

fn select<T: Clone + PartialEq>(
    selected: &mut Vec<T>,
    items: &[T],
    anchor: &mut Option<usize>,
    index: usize,
    mods: egui::Modifiers,
    drag: bool,
) {
    let value = &items[index];
    if mods.shift || drag {
        let first = anchor.unwrap_or(index).min(items.len() - 1);
        *selected = items[first.min(index)..=first.max(index)].to_vec();
    } else {
        *anchor = Some(index);
        if mods.command || mods.ctrl {
            if selected.contains(value) {
                selected.retain(|s| s != value);
            } else {
                selected.push(value.clone());
            }
        } else {
            *selected = vec![value.clone()];
        }
    }
}
fn actions(ui: &mut egui::Ui, n: usize, one: bool, local: bool) -> Option<usize> {
    let mut action = None;
    for (i, (name, enabled)) in [
        ("Open", n == 1),
        ("Compare", n == 2),
        ("Apply Label", one),
        ("Revert to", one),
        ("Restore to Editor", one),
        ("Delete", local),
        ("Purge History", true),
        ("Extract Copy…", one),
    ]
    .into_iter()
    .enumerate()
    {
        if ui.add_enabled(enabled, egui::Button::new(name)).clicked() {
            action = Some(i);
        }
    }
    action
}
impl Manager {
    fn local_selection(&self) -> bool {
        !self.selected.is_empty()
            && self
                .selected
                .iter()
                .all(|&i| matches!(self.rows[i].origin, Origin::Local(_)))
    }
    fn content(&mut self, ui: &mut egui::Ui, desk: &mut Desk, mut reload: bool) -> Result<()> {
        ui.horizontal_wrapped(|ui| {
            if !self.legacy {
                reload |= ui.checkbox(&mut self.only, "Project files only").changed();
                reload |= ui.checkbox(&mut self.classic, "Classic View").changed();
                if ui.button("Open Review Reference").clicked() {
                    self.error.clear();
                    self.reference.clear();
                    self.paste = true;
                }
                if ui.button("Differences").clicked() {
                    self.differences = true;
                }
            }
            reload |= ui.checkbox(&mut self.auto, "Show Autobackups").changed();
            reload |= ui.button("Refresh  F5").clicked();
        });
        if let Some(p) = self.tree.selected.first() {
            ui.add(egui::Label::new(p.display().to_string()).truncate())
                .on_hover_text(p.display().to_string());
        }
        if !self.legacy {
            reload |= self.tree.ui(ui, desk, self.only, reload)?;
        }
        if reload {
            self.error.clear();
            self.load(desk)?;
        }
        ui.separator();
        self.poll(ui)?;
        if self.pending.is_some() {
            return Ok(());
        }
        let mut action = None;
        let classic = self.classic && !self.legacy;
        let height = if self.legacy {
            320.
        } else if classic {
            ((ui.available_height() - 73.) / 2.).clamp(64., 124.)
        } else {
            (ui.available_height() - 50.).clamp(94., 210.)
        };
        for pane in 0..=usize::from(classic) {
            let git = pane == 1;
            let title = if self.legacy {
                "Local History (Legacy) · Label · Time"
            } else if !classic {
                "Local History + Version Control"
            } else if git {
                "VCS Revisions"
            } else {
                "Local History"
            };
            let ids = (0..self.rows.len())
                .filter(|&i| {
                    !classic
                        || match self.rows[i].origin {
                            Origin::Git(_) => git,
                            Origin::Local(_) => !git,
                            Origin::Saved | Origin::Document => true,
                        }
                })
                .collect::<Vec<_>>();
            let mut toggle = false;
            let legacy = self.legacy;
            let mut switch = |ui: &mut egui::Ui| {
                if !legacy
                    && ui
                        .button(if classic {
                            "Combined View"
                        } else {
                            "Classic View"
                        })
                        .clicked()
                {
                    toggle = true;
                    ui.close();
                }
            };
            ui.strong(format!(
                "{title} ({})   ·   Time                         Version / Author / Comment",
                ids.len()
            ))
            .context_menu(&mut switch);
            let mut scroll = false;
            if self.active_pane == pane
                && let Some(pos) = ids.iter().position(|i| Some(*i) == self.focus_row)
                && !self.tree.keyboard
                && !ui.ctx().text_edit_focused()
                && ui.memory(|m| m.top_modal_layer().is_none())
                && !egui::Popup::is_any_open(ui.ctx())
            {
                let key = |k| ui.input(|i| i.key_pressed(k));
                if key(egui::Key::ArrowUp) || key(egui::Key::ArrowDown) {
                    let next = if key(egui::Key::ArrowUp) {
                        pos.saturating_sub(1)
                    } else {
                        (pos + 1).min(ids.len() - 1)
                    };
                    self.focus_row = Some(ids[next]);
                    if !ui.input(|i| i.modifiers.ctrl) {
                        select(
                            &mut self.selected,
                            &ids,
                            &mut self.anchor,
                            next,
                            ui.input(|i| i.modifiers),
                            false,
                        );
                    }
                    scroll = true;
                }
            }
            // A floating scrollbar intercepts clicks on the last revision.
            let previous = ui.spacing().scroll;
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            ui.spacing_mut().scroll.bar_width = 7.;
            egui::ScrollArea::both()
                .id_salt(("timeline", pane))
                .min_scrolled_height(32.)
                .max_height(height)
                .show(ui, |ui| {
                    if ids.is_empty() {
                        ui.label("No revisions available").context_menu(&mut switch);
                    }
                    for (pos, &i) in ids.iter().enumerate() {
                        let row = &self.rows[i];
                        let (symbol, tip) = match &row.origin {
                            Origin::Git(rev) => ("◆", format!("{} · {}", rev.hash, rev.path)),
                            Origin::Local(_) => ("●", row.path.display().to_string()),
                            Origin::Saved => ("■", row.path.display().to_string()),
                            Origin::Document => ("▶", row.path.display().to_string()),
                        };
                        let text = format!("{symbol}  {}    {}", date(row.time), row.title);
                        let r = ui
                            .add(
                                egui::Button::selectable(
                                    self.active_pane == pane && self.selected.contains(&i),
                                    egui::RichText::new(text).monospace(),
                                )
                                .sense(Sense::click_and_drag())
                                .wrap_mode(egui::TextWrapMode::Extend),
                            )
                            .on_hover_text(tip);
                        if self.active_pane == pane
                            && self.focus_row == Some(i)
                            && !self.tree.keyboard
                        {
                            if scroll {
                                r.scroll_to_me(None);
                            }
                            ui.painter().rect_stroke(
                                r.rect,
                                2.,
                                Stroke::new(1., Color32::LIGHT_BLUE),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if r.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
                            self.dragging = true;
                            if self.active_pane != pane
                                || self.focus_row.is_none_or(|old| !ids.contains(&old))
                            {
                                self.active_pane = pane;
                                self.selected.clear();
                                self.anchor = None;
                            }
                            if !ui.input(|i| i.modifiers.shift) {
                                self.anchor = Some(pos);
                            }
                            self.focus_row = Some(i);
                            self.tree.keyboard = false;
                        }
                        let drag = self.dragging
                            && self.active_pane == pane
                            && r.contains_pointer()
                            && ui.input(|i| {
                                i.pointer.primary_down() && i.pointer.is_decidedly_dragging()
                            })
                            && self.focus_row.is_some_and(|old| ids.contains(&old));
                        if r.clicked()
                            || r.secondary_clicked()
                                && (self.active_pane != pane || !self.selected.contains(&i))
                            || drag
                        {
                            self.active_pane = pane;
                            let mods = if r.secondary_clicked() {
                                egui::Modifiers::NONE
                            } else {
                                ui.input(|i| i.modifiers)
                            };
                            select(&mut self.selected, &ids, &mut self.anchor, pos, mods, drag);
                            self.focus_row = Some(i);
                            self.tree.keyboard = false;
                        }
                        if r.double_clicked() && self.selected.len() == 1 {
                            action = Some(0);
                        }
                        r.context_menu(|ui| {
                            if let Some(n) = actions(
                                ui,
                                self.selected.len(),
                                self.selected_local().is_ok(),
                                self.local_selection(),
                            ) {
                                action = Some(n);
                                ui.close();
                            }
                            switch(ui);
                        });
                    }
                });
            ui.spacing_mut().scroll = previous;
            if toggle {
                self.classic = !classic;
                self.selected.clear();
                self.focus_row = None;
                self.active_pane = 0;
                self.anchor = None;
                return Ok(());
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
        }
        ui.horizontal_wrapped(|ui| {
            action = actions(
                ui,
                self.selected.len(),
                self.selected_local().is_ok(),
                self.local_selection(),
            )
            .or(action);
        });
        if let Some(n) = action {
            self.error.clear();
            match n {
                0 | 1 => self.view(desk, n == 1)?,
                7 => {
                    let (record, i) = self.selected_local()?;
                    let source = &record.doc.path;
                    let Some(destination) = rfd::FileDialog::new()
                        .set_title("Extract Local History to a new file")
                        .set_file_name(source.file_name().unwrap().to_string_lossy())
                        .save_file()
                    else {
                        return Ok(());
                    };
                    ensure!(
                        eda_format::native::same_type(&destination, source),
                        "Keep the document extension"
                    );
                    attachments::fresh_destination(&destination)?;
                    desk.check(&record.doc)?;
                    let data = record.review.events[i].bytes()?;
                    let mut file = fs::File::create_new(&destination)?;
                    std::io::Write::write_all(&mut file, &data)?;
                    file.sync_all()?;
                    ensure!(fs::read(&destination)? == data, "Extracted copy changed");
                    self.error = format!("Extracted {}", destination.display());
                }
                4 => {
                    self.restore(desk)?;
                    self.load(desk)?;
                }
                _ => {
                    self.dialog = Some(match n {
                        2 => Dialog::Label,
                        3 => Dialog::Revert,
                        5 => Dialog::Delete,
                        _ => Dialog::Purge,
                    });
                    self.review_time = recovery::now()?;
                    self.override_label = false;
                    self.label.clear();
                    self.days = 7;
                }
            }
        }
        Ok(())
    }
    fn chooser(&mut self, ctx: &egui::Context, desk: &Desk) {
        let docs = desk
            .docs()
            .into_iter()
            .filter(|d| d.open && attachments::kind(&d.path).is_some())
            .collect::<Vec<_>>();
        let mut ok = false;
        let dialog=surface::dialog(ctx,"physical").show(ctx,|ui|{
            ui.heading("Choose Documents To Compare");
            ui.horizontal(|ui|{ui.selectable_value(&mut self.advanced,false,"Basic");ui.selectable_value(&mut self.advanced,true,"Advanced");});
            if !self.advanced{ui.label("Schematic hierarchy to selected document · logical comparison planned for R09. Choose Advanced for physical differences.");}
            for i in usize::from(!self.advanced)..2{
                ui.strong(["Left","Right"][i]);
                egui::ScrollArea::vertical().id_salt(i).max_height(150.).show(ui,|ui|{
                    for (index,d) in docs.iter().enumerate(){
                        ui.selectable_value(&mut self.pair[i],index,format!("{} · {}",if d.project.is_some(){"Project"}else{"Free Documents"},d.path.display()));
                    }
                });
            }
            ui.horizontal(|ui|{
                ok=ui.add_enabled(self.advanced && self.pair[0]!=self.pair[1] && self.pair.iter().all(|&n|n<docs.len()),egui::Button::new("Compare")).clicked();
                if ui.button("Cancel").clicked(){ui.close();}
            });
            ui.label(&self.error);
        });
        if ok {
            let subjects = self.pair.map(|i| docs[i].clone()).to_vec();
            let files = subjects
                .iter()
                .map(|d| {
                    Ok((
                        d.path.clone(),
                        format!(
                            "Document · {} · {} · {}",
                            d.path.display(),
                            date(recovery::now()?),
                            d.revision.map_or(d.cursor as u64, |r| r.sequence)
                        ),
                        desk.bytes(d)?,
                    ))
                })
                .collect::<Result<Vec<_>>>();
            match files.and_then(|v| self.compare(desk, subjects, v)) {
                Ok(()) => self.choose = false,
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        if dialog.should_close() {
            self.choose = false;
        }
    }
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk, dim: u8) {
        let loose = matches!(desk, Desk::Free(_));
        if self.loose != loose {
            *self = Self {
                loose,
                request: self.request.take(),
                choose: self.choose,
                ..Default::default()
            };
        }
        if self.request.is_some() {
            desk.files_mut().docks.reveal(PanelTab::Storage)
        }
        let open = desk.files().docks.opened(PanelTab::Storage);
        self.dim = dim.min(100);
        if self.choose {
            self.chooser(ctx, desk);
        }
        if self.request.is_some() || open && self.tree.selected.is_empty() {
            self.error.clear();
            let docs = desk.docs();
            if let Some((path, legacy)) = self.request.take().or_else(|| {
                docs.iter()
                    .find(|d| d.active)
                    .or(docs.first())
                    .map(|d| (d.path.clone(), false))
            }) {
                self.legacy = legacy;
                self.tree.focus(path);
                if let Err(e) = self.load(desk) {
                    self.error = format!("{e:#}");
                }
            } else {
                self.error = "Save a document first.".into();
            }
        }
        self.confirm(ctx, desk);
        self.reference_dialog(ctx, desk);
        if self.result.is_some() && !self.watched.is_empty() {
            let delay = Duration::from_millis(500);
            ctx.request_repaint_after(delay);
            if self.inspected.is_none_or(|t| t.elapsed() >= delay) {
                self.inspected = Some(Instant::now());
                if self.watched.iter().any(|a| a.check().is_err()) {
                    self.result = None;
                    self.error = "File changed. Refresh and compare again.".into();
                }
            }
        }
        if self.result.is_some() {
            let docs = desk.docs();
            if self.subjects.iter().any(|s| {
                !docs.iter().any(|d| {
                    d.path == s.path
                        && d.owner == s.owner
                        && d.revision == s.revision
                        && d.cursor == s.cursor
                        && d.dirty == s.dirty
                })
            }) {
                self.result = None;
            }
        }
        if std::mem::take(&mut self.storage) {
            let docks = &mut desk.files_mut().docks;
            docks.layout.set_open(PanelTab::Differences, false);
            docks.reveal(PanelTab::Storage);
            ctx.request_repaint();
        }
        if self.differences {
            // A closing modal still owns the foreground for one frame.
            if ctx.memory(|m| m.top_modal_layer().is_none()) {
                self.differences = false;
                desk.files_mut().docks.reveal(PanelTab::Differences);
            }
            ctx.request_repaint();
        }
    }
    fn body(&mut self, ui: &mut egui::Ui, t: PanelTab, refresh: bool, desk: &mut Desk) {
        if t == PanelTab::Storage {
            if self.legacy {
                ui.strong("Local History (Legacy)");
            }
            if let Err(e) = self.content(ui, desk, refresh) {
                self.error = format!("{e:#}")
            }
            if !self.error.is_empty() {
                ui.colored_label(Color32::GOLD, &self.error);
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.active_open, None, "Differences");
                for (i, open) in self.opened.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.active_open,
                        Some(i),
                        format!(
                            "{} · {}",
                            i + 1,
                            open.caption().chars().take(22).collect::<String>()
                        ),
                    )
                    .on_hover_text(open.caption());
                }
                if ui.button("Close View").clicked() {
                    if let Some(i) = self.active_open.take() {
                        self.opened.remove(i);
                    } else {
                        self.result = None;
                    }
                }
                if ui.button("Storage Manager").clicked() {
                    self.storage = true;
                }
            });
            if let Some(i) = self.active_open {
                ui.push_id(("open", i), |ui| self.opened[i].ui(ui));
            } else if let Some(result) = &mut self.result {
                result.ui(ui);
            } else {
                ui.label("No current comparison. Select two versions in Storage Manager.");
                ui.label(&self.error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_history_revert_and_purge() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fs::create_dir(root.join("Primary"))?;
        let project = root.join("Primary/Versions.edaproj");
        let mut state = eda_engine::fixture::power_io();
        project_io::save_all(&project, &state)?;
        let d = state
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == DocumentKind::Schematic)
            .unwrap();
        let path = project.with_file_name(&d.path);
        let id = d.id;
        let old = fs::read(&path)?;
        state.schematic.components[0].designator = "ZZ99".into();
        state.schematic.revision += 1;
        project_io::save_one(&project, &state, id)?;
        let next = fs::read(&path)?;
        assert_ne!(old, next);
        let host = Host::start(&project, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        app.reserve_members()?;
        let mut desk = Desk::Project(&mut app);
        let mut m = Manager::default();
        m.tree.focus(path.clone());
        m.load(&desk)?;
        let r = &m.records[0].review;
        assert_eq!(r.events.len(), 1);
        assert_eq!(r.events[0].bytes()?, old);
        assert_eq!(r.events[0].paths().count(), 2);
        let mut outer = state.manifest.clone();
        outer.id = Id::new_v4();
        for d in &mut outer.documents {
            d.path = format!("Primary/{}", d.path);
        }
        let ancestor = root.join("Outer.edaproj");
        fs::write(&ancestor, eda_format::manifest::write_project(&outer)?)?;
        assert!(
            r.apply(&[0], None, false)
                .unwrap_err()
                .to_string()
                .contains("shared")
        );
        fs::remove_file(ancestor)?;
        let archive = r.events[0]
            .paths()
            .find(|p| p.extension().is_some_and(|e| e == "bak"))
            .unwrap();
        let wrong = archive.with_file_name(format!(
            "1797875108642607003-999-{}.bak",
            &recovery::digest(&old)[..12]
        ));
        fs::copy(archive, &wrong)?;
        let partial = desk.review(&m.records[0].doc)?;
        assert!(
            partial
                .warnings
                .iter()
                .any(|w| w.contains(wrong.to_str().unwrap()))
        );
        assert_eq!(partial.events[0].bytes()?, old);
        assert!(partial.apply(&[0], None, false).is_err());
        assert!(eda_session::local_history::versions(&project, &state.manifest, id).is_err());
        fs::remove_file(wrong)?;
        r.check()?;
        assert!(r.apply(&[0], Some(&"a".repeat(65)), false).is_err());
        r.apply(&[0], Some(&"a".repeat(64)), false)?;
        assert!(r.check().is_err());
        m.load(&desk)?;
        assert!(m.rows.windows(2).all(|r| r[0].time >= r[1].time));
        m.selected = vec![
            m.rows
                .iter()
                .position(|r| matches!(r.origin, Origin::Local(0)))
                .unwrap(),
        ];
        m.apply(&mut desk, Dialog::Revert)?;
        assert_eq!(fs::read(&path)?, old);
        assert!(m.apply(&mut desk, Dialog::Revert).is_err());
        m.load(&desk)?;
        let r = &m.records[0].review;
        assert_eq!(r.events.len(), 2);
        assert_eq!(r.events[0].bytes()?, next);
        assert!(r.events[0].label.as_ref().unwrap().starts_with("Revert to"));
        assert!(r.apply(&[0, 1], None, false).is_err());
        m.minimum = 1;
        m.override_label = true;
        m.apply(&mut desk, Dialog::Purge)?;
        m.load(&desk)?;
        assert_eq!(m.records[0].review.events.len(), 1);
        assert_eq!(
            eda_session::local_history::versions(&project, &state.manifest, id)?.len(),
            1
        );
        Ok(())
    }

    #[test]
    fn invalid_drawing_content_cannot_replace_a_document() -> Result<()> {
        let id = Id::new_v4();
        let bytes = serde_json::to_vec(&eda_model::project::DrawingFile {
            id,
            revision: 0,
            content: serde_json::json!({"id":id}),
        })?;
        assert!(
            eda_session::local_history::validate_payload(Path::new("Sheet.edadwf"), &bytes)
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn folder_timeline_includes_nonmembers_and_refuses_same_time_replacement() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let project = root.join("Timeline.edaproj");
        project_io::save_all(&project, &eda_engine::fixture::power_io())?;
        let host = Host::start(&project, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        let desk = Desk::Project(&mut app);
        let mut m = Manager::default();
        for folder in ["First", "Second"] {
            let directory = root.join(folder);
            fs::create_dir(&directory)?;
            fs::write(directory.join("Details.txt"), "abc")?;
            m.tree.selected.push(directory);
        }
        m.load(&desk)?;
        assert_eq!(m.rows.len(), 2);
        let path = m.rows[0].path.clone();
        let modified = path.metadata()?.modified()?;
        fs::rename(&path, path.with_extension("old"))?;
        fs::write(&path, "xyz")?;
        fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(modified)?;
        m.selected.push(0);
        assert!(m.view(&desk, false).is_err());
        assert!(m.result.is_none());
        Ok(())
    }

    #[test]
    fn free_autosave_reverts_without_deleting_rotation() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let path = root.join("First.edasch");
        let mut state = eda_engine::fixture::empty_project("Sheet");
        let old = project_io::cfb_bytes(
            &eda_format::model_codec::encode_schematic(&state.schematic)?,
            &root,
        )?;
        state.schematic.sheets[0].name = "Later".into();
        let saved = project_io::cfb_bytes(
            &eda_format::model_codec::encode_schematic(&state.schematic)?,
            &root,
        )?;
        fs::write(&path, &saved)?;
        let mut files = free::Files::default();
        let errors = free::Batch::start(vec![path.clone()]).finish(
            None,
            &mut files,
            &mut navigation::Navigation::default(),
        );
        assert!(errors.is_empty(), "{errors}");
        let mut desk = Desk::Free(&mut files);
        let mut m = Manager {
            auto: true,
            ..Default::default()
        };
        m.tree.focus(path.clone());
        m.load(&desk)?;
        let source = &m.records[0].review.source;
        let mut policy = recovery::Policy::default();
        policy.history.autosaves = true;
        policy.backup.enabled = true;
        policy.backup.path = root.join("slots").display().to_string();
        let mut rotation = recovery::Rotation::default();
        let slot = rotation
            .backup(source, &old, vec![], &policy, recovery::now()?, || true)?
            .unwrap();
        rotation.retry(&policy)?;
        m.load(&desk)?;
        assert!(m.rows.windows(2).all(|r| r[0].time >= r[1].time));
        m.selected = vec![
            m.rows
                .iter()
                .position(|r| matches!(r.origin, Origin::Local(0)))
                .unwrap(),
        ];
        m.apply(&mut desk, Dialog::Revert)?;
        assert_eq!(fs::read(&path)?, old);
        m.load(&desk)?;
        assert_eq!(m.records[0].review.events[0].bytes()?, saved);
        m.override_label = true;
        m.apply(&mut desk, Dialog::Purge)?;
        assert_eq!(fs::read(slot)?, old);
        m.load(&desk)?;
        assert!(m.records[0].review.events.is_empty());
        Ok(())
    }
}
