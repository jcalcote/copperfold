//! Closed entities share a single, ordered, local list. Opened-project
//! history remains independent for the project picker.
use super::super::{EditorView::*, group::saved::*, navigation::Navigation};
use super::*;
use eda_model::Id;
use serde::{Deserialize, Serialize};
use std::mem::take;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Tab {
    #[serde(default)]
    stackup: bool,
    path: PathBuf,
    owner: Option<(PathBuf, Id, Id)>,
    identity: Option<u64>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(in crate::desktop::ui) struct Layout {
    group: Option<PathBuf>,
    #[serde(default)]
    group_identity: Option<u64>,
    #[serde(default)]
    group_members: Vec<PathBuf>,
    projects: Vec<PathBuf>,
    #[serde(default)]
    manifests: Vec<(PathBuf, u64)>,
    #[serde(default)]
    templates: Vec<PathBuf>,
    tabs: Vec<Tab>,
    active: Option<usize>,
}

fn identity(path: &Path) -> Option<u64> {
    Some(eda_session::ipc::file_identity(
        &same_file::Handle::from_path(path).ok()?,
    ))
}
impl Layout {
    pub(in crate::desktop::ui) fn capture(
        app: Option<&DesktopApp>,
        files: &free::Files,
        nav: &Navigation,
    ) -> Self {
        let mut out = Self {
            group: files.workspace.path(),
            group_identity: files.workspace.saved.as_ref().map(Saved::identity),
            group_members: files
                .workspace
                .saved
                .as_ref()
                .map_or_else(Vec::new, |g| g.members.clone()),
            projects: app.map_or_else(Vec::new, DesktopApp::ordered_paths),
            templates: app.map_or_else(Vec::new, |a| {
                a.editors()
                    .filter(|a| a.group.template)
                    .map(|a| a.client.record.manifest_path.clone())
                    .collect()
            }),
            ..Default::default()
        };
        let active = app.map_or_else(|| files.active.map(Free), DesktopApp::active_view);
        for &v in &nav.order {
            let (path, owner, identity) = match v {
                Free(id) => {
                    let Some(p) = files.named(id) else { continue };
                    (
                        p.path.clone(),
                        None,
                        p.identity.as_deref().map(eda_session::ipc::file_identity),
                    )
                }
                _ => {
                    let Some(a) = app else { continue };
                    let a = if let Other(id, _) = v {
                        let Some(other) = a.group.parked.get(&id) else {
                            continue;
                        };
                        other.as_ref()
                    } else {
                        a
                    };
                    if a.group.template {
                        continue;
                    }
                    let Document(t) = v.local() else { continue };
                    let Some(id) = a.document_id(if t == super::super::Tab::Stackup {
                        super::super::Tab::Pcb
                    } else {
                        t
                    }) else {
                        continue;
                    };
                    if a.documents.pending.contains_key(&id) {
                        continue;
                    }
                    let Some(d) = a
                        .state
                        .as_ref()
                        .and_then(|s| s.manifest.documents.iter().find(|d| d.id == id))
                    else {
                        continue;
                    };
                    let r = &a.client.record;
                    (
                        r.manifest_path.parent().unwrap().join(&d.path),
                        Some((r.manifest_path.clone(), r.project_id, id)),
                        None,
                    )
                }
            };
            if active == Some(v) {
                out.active = Some(out.tabs.len())
            }
            out.tabs.push(Tab {
                stackup: matches!(v.local(), Document(super::super::Tab::Stackup)),
                path,
                owner,
                identity,
            });
        }
        out
    }
    fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.tabs
            .iter()
            .filter(|t| !t.stackup)
            .map(|t| &t.path)
            .chain(&self.projects)
            .chain(&self.group)
    }
    pub(in crate::desktop::ui) fn exit(app: &DesktopApp) -> Self {
        let mut layout = Self::capture(Some(app), &app.free, &app.documents.nav);
        for project in &layout.projects {
            let Some(owner) = app
                .editors()
                .find(|a| a.client.record.manifest_path == *project)
            else {
                continue;
            };
            let Ok(disk) = owner.desktop_files() else {
                continue;
            };
            if let Some(id) = disk.manifest {
                layout.manifests.push((project.clone(), id));
            }
            for t in &mut layout.tabs {
                if t.owner.as_ref().is_some_and(|(p, ..)| p == project) {
                    t.identity = disk
                        .members
                        .iter()
                        .find_map(|(p, id)| (p == &t.path).then_some(*id));
                }
            }
        }
        layout
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn check_transfer_restore(
        mut self,
        group: &Path,
        path: &Path,
        detached: bool,
    ) -> Result<()> {
        fs::write(
            group,
            serde_json::to_vec(&serde_json::json!({"version":1,"projects":&self.projects}))?,
        )?;
        self.group = Some(group.into());
        self.group_members = self.projects.clone();
        self.group_identity = identity(group);
        let mut startup = Startup::default();
        startup.restore_layout(self.clone(), true, true, false)?;
        let restored = startup.layout();
        assert_eq!(restored.active, self.active);
        assert_eq!(restored.tabs.len(), self.tabs.len());
        for (new, old) in restored.tabs.iter().zip(&self.tabs) {
            assert_eq!(new.path, old.path);
            assert_eq!(new.owner, old.owner);
        }
        assert_eq!(
            restored
                .tabs
                .iter()
                .find(|t| t.path == path)
                .unwrap()
                .owner
                .is_none(),
            detached
        );
        Ok(())
    }
    fn write(self) -> Result<()> {
        let path = Preferences::path()?.with_file_name("last-desktop.json");
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(tmp.as_file_mut(), &self)?;
        tmp.persist(path)?;
        Ok(())
    }
    fn closed(&self, after: &Self, renamed: Option<&Path>) -> Result<()> {
        let closed = self
            .paths()
            .filter(|p| Some(p.as_path()) != renamed && !after.paths().any(|q| q == *p) && local(p))
            .collect::<Vec<_>>();
        if closed.is_empty() {
            return Ok(());
        }
        let path = Preferences::path()?.with_file_name("closed-items.json");
        for p in closed {
            remember_at(&path, p)?;
            if project_picker::manifest(p) {
                remember_project(p, true)?;
            }
        }
        Ok(())
    }
}
fn list(current: &Layout) -> Result<Vec<PathBuf>> {
    let mut rows = read_recent(&Preferences::path()?.with_file_name("closed-items.json"))?;
    for p in history(true)? {
        if !rows.contains(&p) {
            rows.push(p)
        }
    }
    rows.retain(|p| {
        local(p)
            && !current
                .paths()
                .any(|q| q == p || same_file::is_same_file(q, p).unwrap_or(false))
    });
    Ok(rows)
}
fn kind(p: &Path) -> usize {
    if group_path(p) {
        2
    } else if project_picker::manifest(p) {
        1
    } else {
        0
    }
}
fn menus(ui: &mut egui::Ui, files: &mut free::Files, current: &Layout) {
    files.workspace.menu(ui, &mut files.requests);
    for (index, label) in [
        "Recent Documents",
        "Recent Projects",
        "Recent Project Groups",
    ]
    .iter()
    .enumerate()
    {
        ui.menu_button((surface::gutter(""), *label), |ui| {
            match list(current) {
                Ok(paths) => {
                    let mut count = 0;
                    for p in paths.into_iter().filter(|p| kind(p) == index).take(9) {
                        count += 1;
                        if ui
                            .add(egui::Button::new(format!("{count}  {}", p.display())).truncate())
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            files.requests.push(p);
                            ui.close();
                        }
                    }
                    if count == 0 {
                        ui.label("No recently closed items");
                    }
                }
                Err(e) => {
                    ui.label(format!("History unavailable: {e}"));
                }
            }
            ui.separator();
            if ui.button("All Recent Documents and Projects…").clicked() {
                files.workspace.recent = true;
                ui.close();
            }
        });
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn saved_menu(&mut self, ui: &mut egui::Ui) {
        let current = Layout::capture(Some(self), &self.free, &self.documents.nav);
        menus(ui, &mut self.free, &current)
    }
}
impl free::Files {
    pub(in crate::desktop::ui) fn standalone_menu(&mut self, ui: &mut egui::Ui) {
        let mut nav = Navigation::default();
        nav.order = self.views().collect();
        let current = Layout::capture(None, self, &nav);
        menus(ui, self, &current)
    }
}

#[derive(Default)]
pub(super) struct Dialog {
    selected: Vec<PathBuf>,
    anchor: Option<PathBuf>,
    focus: Option<PathBuf>,
}
impl Dialog {
    fn select(&mut self, rows: &[PathBuf], i: usize, m: egui::Modifiers) {
        let p = &rows[i];
        self.focus = Some(p.clone());
        if !m.ctrl && !m.command {
            self.selected.clear();
        }
        if m.shift
            && let Some(n) = rows.iter().position(|q| Some(q) == self.anchor.as_ref())
        {
            for k in 0..=i.abs_diff(n) {
                let q = &rows[if i >= n { n + k } else { n - k }];
                if !self.selected.contains(q) {
                    self.selected.push(q.clone())
                }
            }
        } else {
            self.anchor = Some(p.clone());
            if self.selected.contains(p) {
                self.selected.retain(|q| q != p)
            } else {
                self.selected.push(p.clone());
            }
        }
    }
    fn targets(&self) -> Vec<PathBuf> {
        let groups = self.selected.iter().any(|p| group_path(p));
        self.selected
            .iter()
            .filter(|p| !groups || group_path(p))
            .cloned()
            .collect()
    }
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        current: &Layout,
        files: &mut free::Files,
        error: &str,
    ) {
        let mut ok = false;
        let mut open = false;
        let response = surface::dialog(ctx, "all recent").show(ctx, |ui| {
            ui.heading("All Recent Documents and Projects");
            ui.set_width((ctx.content_rect().width() - 100.).clamp(500., 880.));
            let rows = match list(current) {
                Ok(r) => r,
                Err(e) => {
                    ui.label(format!("History unavailable: {e}"));
                    vec![]
                }
            };
            self.selected.retain(|p| rows.contains(p));
            let mut scroll = false;
            if !rows.is_empty() {
                use egui::Key::*;
                let m = ui.input(|i| i.modifiers);
                let key = |k| ui.input(|i| i.key_pressed(k));
                let index = self
                    .focus
                    .as_ref()
                    .and_then(|p| rows.iter().position(|q| p == q));
                let last = rows.len() - 1;
                let n = if key(ArrowDown) {
                    Some(index.map_or(0, |i| (i + 1).min(last)))
                } else if key(ArrowUp) {
                    Some(index.unwrap_or(1).saturating_sub(1))
                } else if key(Home) {
                    Some(0)
                } else if key(End) {
                    Some(last)
                } else {
                    None
                };
                if let Some(i) = n {
                    scroll = true;
                    if m.ctrl && !m.shift {
                        self.focus = Some(rows[i].clone())
                    } else {
                        self.select(&rows, i, m)
                    }
                } else if key(Space)
                    && let Some(i) = index
                {
                    self.select(&rows, i, m)
                }
                ok = key(Enter) && !self.selected.is_empty();
            } else {
                ui.label("No recently closed items");
            }
            egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() * 0.48)
                .show(ui, |ui| {
                    for (i, p) in rows.iter().enumerate() {
                        let modified = p
                            .metadata()
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(project_picker::local_date)
                            .unwrap_or_else(|| "Unavailable".into());
                        let label = match kind(p) {
                            1 => "Project",
                            2 => "Project Group",
                            _ => free::TYPES
                                .iter()
                                .find(|(ext, _)| p.extension().is_some_and(|x| ext.matches(x)))
                                .map_or("Document", |(_, name)| *name),
                        };
                        let r = ui
                            .push_id(p, |ui| {
                                ui.selectable_label(
                                    self.selected.contains(p),
                                    format!(
                                        "{} · {} · {}\n{}",
                                        p.file_name().unwrap_or_default().to_string_lossy(),
                                        label,
                                        modified,
                                        p.parent().unwrap_or(p).display()
                                    ),
                                )
                            })
                            .inner;
                        if self.focus.as_ref() == Some(p) {
                            if scroll {
                                r.scroll_to_me(None);
                            }
                            ui.painter().rect_stroke(
                                r.rect,
                                1.,
                                ui.visuals().selection.stroke,
                                egui::StrokeKind::Inside,
                            );
                        }
                        if r.double_clicked() {
                            self.selected = vec![p.clone()];
                            ok = true;
                        } else if r.clicked() {
                            self.select(&rows, i, ui.input(|i| i.modifiers));
                        }
                    }
                });
            if let Some(last) = self.targets().last().filter(|p| group_path(p)) {
                ui.label(format!(
                    "Open groups in selection order. Other items ignored. Final group: {}",
                    last.display()
                ));
            }
            if !error.is_empty() {
                notice(ui, error);
            }
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.selected.is_empty(), |ui| {
                    open = ui.button("Open Selected Documents").clicked();
                    ok |= ui.button("OK").clicked();
                });
                if ui.button("Cancel").clicked() {
                    files.workspace.recent = false;
                }
            });
        });
        if ok || open {
            files.requests = self.targets();
            files.workspace.recent = open;
            ctx.request_repaint();
        }
        if response.should_close() {
            files.workspace.recent = false;
        }
    }
}
impl Startup {
    fn layout(&self) -> Layout {
        if let Some(a) = &self.editor {
            Layout::capture(Some(a), &a.free, &a.documents.nav)
        } else {
            Layout::capture(None, &self.files, &self.nav)
        }
    }
    pub(super) fn restore(&mut self, ctrl: bool) -> Result<()> {
        let prefs = Preferences::load()?;
        if !prefs.reopen_group && (!prefs.restore_documents || ctrl) {
            return Ok(());
        }
        let path = Preferences::path()?.with_file_name("last-desktop.json");
        if !path.try_exists()? {
            return Ok(());
        }
        let layout: Layout = serde_json::from_slice(&fs::read(path)?)?;
        self.restore_layout(
            layout,
            prefs.reopen_group,
            prefs.restore_documents && !ctrl && !control_down(),
            true,
        )
    }
    pub(super) fn reopen_after_update(&mut self) -> Result<()> {
        let path = Preferences::path()?.with_file_name("last-desktop.json");
        let mut layout: Layout = serde_json::from_slice(&fs::read(path)?)?;
        let mut warnings = Vec::new();
        if layout.group.is_none() {
            for path in &layout.projects {
                let open = || -> Result<Box<DesktopApp>> {
                    ensure!(
                        layout
                            .manifests
                            .iter()
                            .any(|(p, id)| p == path && identity(p) == Some(*id)),
                        "Project missing or replaced"
                    );
                    let (client, host) = crate::desktop::open_visible(path, |_, _| None)?
                        .context("Project needs recovery")?;
                    let mut next = Box::new(DesktopApp::new(client, host));
                    ensure!(next.state.is_some(), "Project unavailable");
                    next.reserve_members()?;
                    next.group.template = layout.templates.contains(path);
                    if let Some(host) = &next._host {
                        host.activate()
                    }
                    Ok(next)
                };
                match open() {
                    Ok(next) => {
                        if let Some(a) = &mut self.editor {
                            a.add_owner(next)
                        } else {
                            self.editor = Some(next)
                        }
                    }
                    Err(e) => warnings.push(format!("{} · {e:#}", path.display())),
                }
            }
            layout.tabs.retain(|t| {
                t.owner.as_ref().is_none_or(|(path, ..)| {
                    self.editor.as_ref().is_some_and(|a| {
                        a.editors().any(|a| a.client.record.manifest_path == *path)
                    })
                })
            });
        }
        if let Err(e) = self.restore_layout(layout, true, true, true) {
            warnings.push(format!("{e:#}"));
        }
        ensure!(warnings.is_empty(), "{}", warnings.join("\n"));
        Ok(())
    }
    fn restore_layout(
        &mut self,
        layout: Layout,
        group: bool,
        tabs: bool,
        record: bool,
    ) -> Result<()> {
        let mut warnings = vec![];
        if group && let Some(p) = &layout.group {
            let prepare = || -> Result<Replacement> {
                let saved = Saved::read(p)?;
                ensure!(
                    layout.group_identity == Some(saved.identity())
                        && layout.group_members == saved.members,
                    "Replaced group or changed membership in {}. Open explicitly to review",
                    p.display()
                );
                for member in &saved.members {
                    ensure!(
                        !layout.templates.contains(member),
                        "Skipped template editor {}",
                        member.display()
                    );
                    if layout.projects.contains(member)
                        && !layout.manifests.iter().any(|(p, _)| p == member)
                    {
                        anyhow::bail!(
                            "Unknown project identity: {}. Open explicitly to review",
                            member.display()
                        )
                    }
                    if let Some((_, id)) = layout
                        .manifests
                        .iter()
                        .find(|(project, _)| project == member)
                    {
                        ensure!(
                            identity(member) == Some(*id),
                            "Replaced project {}. Open explicitly to review",
                            member.display()
                        );
                    }
                }
                let next = Replacement::prepare(p, None, &self.files)?;
                ensure!(
                    saved.unchanged(&next.saved),
                    "Group changed. Open explicitly."
                );
                Ok(next)
            };
            match prepare() {
                Ok(next) => {
                    if record {
                        self.install(next);
                    } else {
                        self.editor = next.install(&mut self.files, &mut self.nav);
                    }
                    if let Some(a) = &mut self.editor {
                        for app in a.group.parked.values_mut() {
                            app.documents.tabs.clear();
                            app.documents.focus = None;
                            app.sync_navigation();
                        }
                        a.documents.tabs.clear();
                        a.documents.focus = None;
                        a.sync_navigation();
                    }
                }
                Err(e) => warnings.push(format!("Could not restore group {}: {e:#}", p.display())),
            }
        }
        if tabs {
            let mut stacks = vec![];
            let mut paths = vec![];
            let mut active = None;
            for (i, t) in layout.tabs.iter().enumerate() {
                let p = &t.path;
                if !p.is_absolute()
                    || !local(p)
                    || t.identity.is_none()
                    || identity(p) != t.identity
                {
                    warnings.push(format!("Missing or replaced file: {}", p.display()));
                    continue;
                }
                if let Some(a) = &self.editor {
                    let owned = a.editors().find_map(|a| a.owner(p).map(|v| (a, v)));
                    let valid = match (owned, &t.owner) {
                        (Some((owner, Document(tab))), Some((project, pid, id))) => {
                            owner.client.record.manifest_path == *project
                                && owner.client.record.project_id == *pid
                                && owner.document_id(tab) == Some(*id)
                        }
                        (None, Some((project, ..))) => !a
                            .editors()
                            .any(|a| a.client.record.manifest_path == *project),
                        (None, None) => true,
                        _ => false,
                    };
                    if !valid {
                        warnings.push(format!("Owner or member changed: {}", p.display()));
                        continue;
                    }
                }
                if t.stackup {
                    if let Some((project, pid, id)) = &t.owner
                        && let Some(a) = &self.editor
                        && let Some(owner) = a.editors().find(|o| {
                            o.client.record.manifest_path == *project
                                && o.client.record.project_id == *pid
                                && o.document_id(super::super::Tab::Pcb) == Some(*id)
                        })
                    {
                        stacks.push((owner.session(), layout.active == Some(i)));
                    }
                    continue;
                }
                paths.push(p.clone());
                if layout.active == Some(i) {
                    active = Some(p.clone());
                }
            }
            paths.extend(active);
            if !paths.is_empty() {
                let error = free::Batch::start(paths).finish(
                    self.editor.as_deref_mut(),
                    &mut self.files,
                    &mut self.nav,
                );
                if !error.is_empty() {
                    warnings.push(error)
                }
            }
            if let Some(a) = &mut self.editor {
                for (session, active) in stacks {
                    let Some(owner) = a.owner_mut(session) else {
                        continue;
                    };
                    if !owner.documents.tabs.contains(&super::super::Tab::Pcb) {
                        continue;
                    }
                    owner.documents.tabs.push(super::super::Tab::Stackup);
                    owner.sync_stack();
                    owner.sync_navigation();
                    if active {
                        if a.session() == session {
                            a.select_tab(super::super::Tab::Stackup);
                        } else {
                            a.foreign_activate(session, Document(super::super::Tab::Stackup));
                            a.finish_activation();
                        }
                    }
                }
                a.sync_navigation();
            }
        }
        ensure!(warnings.is_empty(), "{}", warnings.join("\n"));
        Ok(())
    }
    pub(super) fn install(&mut self, next: Replacement) {
        let mut warnings = vec![];
        for p in &next.saved.members {
            if let Err(e) = remember_project(p, false) {
                warnings.push(format!("Opened history unavailable: {e}"));
            }
        }
        self.editor = next.install(&mut self.files, &mut self.nav);
        self.recent = None;
        self.error.clear();
        if !warnings.is_empty() {
            self.feedback(warnings.join("\n"))
        }
    }
    pub(super) fn feedback(&mut self, s: String) {
        if let Some(a) = &mut self.editor {
            a.open_feedback(s)
        } else {
            self.error = s
        }
    }
    fn files(&mut self) -> &mut free::Files {
        self.editor
            .as_deref_mut()
            .map_or(&mut self.files, |a| &mut a.free)
    }
    pub(super) fn recent_dialog(&mut self, ctx: &egui::Context) -> bool {
        if !self.files().workspace.recent {
            self.dialog = Default::default();
            return false;
        }
        if !self.files().requests.is_empty() || self.editor.as_ref().is_some_and(|a| a.group.ready)
        {
            return false;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.files().workspace.recent = false;
            return true;
        }
        let layout = self.layout();
        let (files, error) = if let Some(a) = &mut self.editor {
            (&mut a.free, a.open_notice.as_deref().unwrap_or_default())
        } else {
            (&mut self.files, self.error.as_str())
        };
        self.dialog.show(ctx, &layout, files, error);
        ctx.request_repaint_after(std::time::Duration::from_millis(750));
        true
    }
}
// A modifier already held when the window was created need not generate
// any key event. Query only the modifier state, never character input.
fn control_down() -> bool {
    #[cfg(target_os = "linux")]
    {
        use x11rb::{
            connection::Connection,
            protocol::xproto::{ConnectionExt, KeyButMask},
        };
        if std::env::var_os("DISPLAY").is_some()
            && let Ok((conn, screen)) = x11rb::connect(None)
            && let Ok(cookie) = conn.query_pointer(conn.setup().roots[screen].root)
            && let Ok(reply) = cookie.reply()
        {
            return u16::from(reply.mask) & u16::from(KeyButMask::CONTROL) != 0;
        }
    }
    #[cfg(windows)]
    if winsafe::GetAsyncKeyState(winsafe::co::VK::CONTROL) {
        return true;
    }
    #[cfg(target_os = "macos")]
    if objc2_app_kit::NSEvent::modifierFlags_class()
        .contains(objc2_app_kit::NSEventModifierFlags::Control)
    {
        return true;
    }
    false
}

impl eframe::App for Startup {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        crate::desktop::ui::gestures::ordered_input(ctx, input);
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // eframe may deliver another close frame after our explicit Close.
        // Never replace a confirmed exit snapshot with the cleared desktop.
        if self.exited {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.update_frame(ui) {
            return;
        }
        if !self.initialized {
            self.initialized = true;
            if self.opening.is_none()
                && let Err(e) = self.restore(ui.input(|i| i.modifiers.ctrl))
            {
                self.feedback(format!("{e:#}"))
            }
        }
        let before = self.layout();
        self.files().windows.drawn = false;
        let dialog = rfd::FileDialog::new().set_parent(frame);
        crate::desktop::PICKER.set(&dialog, || self.draw(ui, frame));
        self.files().windows.keep_open(ui.ctx());
        self.backups(ui.ctx());
        let paths = self
            .editor
            .as_ref()
            .map_or_else(Vec::new, |a| a.ordered_paths());
        let files = self.files();
        files.workspace.rename_dialog(ui.ctx());
        if let Some(as_new) = files.workspace.save.take()
            && let Err(e) =
                crate::desktop::PICKER.set(&dialog, || files.workspace.publish(&paths, as_new))
        {
            files.workspace.message = format!("{e:#}");
        }
        let message = take(&mut files.workspace.message);
        if !message.is_empty() {
            self.feedback(message)
        }
        if take(&mut self.files().cancelled) {
            let reason = self
                .editor
                .as_mut()
                .and_then(|a| a.open_notice.take())
                .unwrap_or_else(|| "Opening cancelled".into());
            self.stop_open(format!("{reason}. Remaining items skipped."));
        }
        if self.editor.is_none()
            && self.files.active.is_none()
            && (self.files.workspace.reset || self.was_free)
        {
            self.files.workspace.saved = None;
            self.files.workspace.focused = false;
            self.files.workspace.reset = false;
        }
        self.was_free = self.editor.is_none() && self.files.active.is_some();
        let exit = self.files().exit_layout.take();
        self.exited = exit.is_some();
        if self.exited
            && let Err(e) = self.files().docks.autosave()
        {
            rfd::MessageDialog::new()
                .set_title("Desktop layout not saved")
                .set_description(format!("{e:#}"))
                .show();
        }
        let after = if exit.is_some() {
            Layout::default()
        } else {
            self.layout()
        };
        let renamed = self.files().workspace.renamed.take();
        if let Some((old, new)) = &renamed
            && let Err(e) = (|| -> Result<()> {
                for file in [
                    recent_file(false)?,
                    recent_file(true)?,
                    Preferences::path()?.with_file_name("closed-items.json"),
                ] {
                    update_recent(&file, new, Some(old))?;
                }
                Ok(())
            })()
        {
            self.feedback(format!("Renamed but unable to update recent items · {e:#}"));
        }
        if let Err(e) = exit
            .as_ref()
            .unwrap_or(&before)
            .closed(&after, renamed.as_ref().map(|(old, _)| old.as_path()))
        {
            let error = format!("Could not record closed items: {e}");
            if exit.is_some() {
                rfd::MessageDialog::new()
                    .set_title("Recent items")
                    .set_description(error)
                    .show();
            } else {
                self.feedback(error)
            }
        }
        if let Some(saved) = exit {
            match saved.write() {
                Ok(()) => {
                    if let Some(restart) = self.restart.take() {
                        restart.confirm()
                    }
                }
                Err(e) => {
                    rfd::MessageDialog::new()
                        .set_title("Cannot save desktop layout")
                        .set_description(e.to_string())
                        .show();
                }
            }
        } else if self.restart.is_some()
            && self.files.review.is_none()
            && self
                .editor
                .as_ref()
                .is_none_or(|a| a.group.review.is_none())
        {
            // Ordinary review was cancelled or another editor blocked exit.
            self.restart = None;
        }
        if !self.files().requests.is_empty() {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recent_targets_follow_selection_not_list_order() {
        let rows = ["a.edagroup", "b.edasch", "c.edaproj", "d.edagroup"].map(PathBuf::from);
        let mut dialog = Dialog::default();
        dialog.select(&rows, 3, Default::default());
        dialog.select(&rows, 0, egui::Modifiers::SHIFT);
        assert_eq!(dialog.targets(), vec![rows[3].clone(), rows[0].clone()]);
        dialog.select(&rows, 3, egui::Modifiers::CTRL);
        assert_eq!(dialog.targets(), vec![rows[0].clone()]);
        dialog.select(&rows, 0, egui::Modifiers::CTRL);
        assert_eq!(dialog.targets(), vec![rows[2].clone(), rows[1].clone()]);
    }
    #[test]
    fn restore_identical_ids_in_tab_order_with_the_correct_active_owner() -> Result<()> {
        use eda_format::project_io::save_all;
        let root = tempfile::tempdir()?;
        let state = eda_engine::fixture::power_io();
        let mut projects = vec![];
        for side in ["a", "b", "free"] {
            let p = root.path().join(side).join("Test.edaproj");
            save_all(&p, &state)?;
            projects.push(p.canonicalize()?);
        }
        let group = root.path().join("test.edagroup");
        fs::write(
            &group,
            serde_json::to_vec(&serde_json::json!({"version":1,"projects":&projects[..2]}))?,
        )?;
        let mut layout = Layout {
            group_identity: identity(&group),
            group_members: projects[..2].to_vec(),
            group: Some(group),
            active: Some(0),
            ..Default::default()
        };
        let d = state
            .manifest
            .documents
            .iter()
            .find(|d| d.id == state.schematic.id)
            .unwrap();
        for n in [1, 2, 0] {
            let owner = &projects[n];
            let path = owner.parent().unwrap().join(&d.path);
            layout.tabs.push(Tab {
                stackup: false,
                identity: identity(&path),
                path,
                owner: (n != 2).then_some((owner.clone(), state.manifest.id, d.id)),
            });
        }
        for (group, tabs) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut startup = Startup::default();
            startup.restore_layout(layout.clone(), group, tabs, false)?;
            let capture = startup.layout();
            assert_eq!(capture.projects.len(), if group { 2 } else { 0 });
            assert_eq!(capture.tabs.len(), if tabs { 3 } else { 0 });
            if group && tabs {
                // A real exit reviews and removes free tabs. Persist the
                // reviewed set before those removals, including activation.
                let a = startup.editor.as_mut().unwrap();
                a.begin_group_review(&egui::Context::default(), Scope::Exit);
                let exit = a.free.exit_layout.as_ref().unwrap();
                assert!(a.free.views().next().is_none());
                assert_eq!(exit.tabs, layout.tabs);
                assert_eq!(exit.active, Some(0));
                assert_eq!(exit.projects, projects[..2]);
            }
            if tabs {
                assert_eq!(capture.active, Some(0));
                for (t, old) in capture.tabs.iter().zip(&layout.tabs) {
                    assert_eq!(t.path, old.path);
                    assert_eq!(t.owner, if group { old.owner.clone() } else { None });
                }
            }
        }
        Ok(())
    }
    #[test]
    fn exit_uses_live_owner_and_free_handles_even_after_replacements() -> Result<()> {
        use eda_format::project_io::save_all;
        let root = tempfile::tempdir()?;
        let mut state = eda_engine::fixture::power_io();
        let project = root.path().join("Owned/Test.edaproj");
        save_all(&project, &state)?;
        let project = project.canonicalize()?;
        let group = root.path().join("set.edagroup");
        let bytes = br#"{"version":1,"projects":["Owned/Test.edaproj"]}"#;
        fs::write(&group, bytes)?;
        let mut startup = Startup::default();
        let next = Replacement::prepare(&group, None, &startup.files)?;
        startup.editor = next.install(&mut startup.files, &mut startup.nav);
        let member = startup.layout().tabs[0].path.clone();
        let free = root.path().join("free.edasch");
        fs::copy(&member, &free)?;
        assert_eq!(
            free::Batch::start(vec![free.clone()]).finish(
                startup.editor.as_deref_mut(),
                &mut startup.files,
                &mut startup.nav
            ),
            ""
        );
        let app = startup.editor.as_ref().unwrap();
        let before = Layout::exit(app);
        state.schematic.labels[0].name = "CHANGED".into();
        let replacement = root.path().join("Other/Test.edaproj");
        save_all(&replacement, &state)?;
        let changed = replacement.with_file_name(member.file_name().unwrap());
        fs::rename(&changed, &member)?;
        fs::copy(&member, &changed)?;
        fs::rename(&changed, &free)?;
        let exit = Layout::exit(app);
        assert_eq!(exit.tabs, before.tabs);
        assert_eq!(exit.tabs.len(), 2);
        fs::copy(&project, &changed)?;
        fs::rename(&changed, &project)?;
        let changed_manifest = Layout::exit(app);
        assert_eq!(changed_manifest.manifests, exit.manifests);
        assert_ne!(Some(exit.manifests[0].1), identity(&project));
        drop(startup);
        let mut restored = Startup::default();
        let warning = restored
            .restore_layout(exit.clone(), true, true, false)
            .unwrap_err()
            .to_string();
        assert!(
            warning.contains("Replaced project")
                && warning.contains("free.edasch")
                && warning.contains(member.file_name().unwrap().to_str().unwrap())
        );
        assert!(restored.layout().tabs.is_empty());
        fs::write(&group, br#"{"version":1,"projects":[]}"#)?;
        let warning = restored
            .restore_layout(exit, true, false, false)
            .unwrap_err()
            .to_string();
        assert!(warning.contains("changed membership"));
        Ok(())
    }
}
