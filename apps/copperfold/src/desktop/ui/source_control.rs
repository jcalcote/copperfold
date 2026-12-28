use super::*;
use crate::desktop::surface;
use eda_engine::vcs::{Action, Report, Status, compare::Diff, conflict};
use std::thread::JoinHandle;

type Worker = JoinHandle<Result<(Report, ProjectRevision), String>>;
#[derive(Default)]
pub(super) struct Panel {
    status: Status,
    notified: Option<String>,
    prompt: bool,
    failed: bool,
    open: bool,
    tab: usize,
    last: Option<Instant>,
    pub(super) refresh: bool,
    worker: Option<(Action, Worker)>,
    reviewed: Option<ProjectRevision>,
    pulling: bool,
    confirmation: Option<(String, Action)>,
    message: String,
    comment: String,
    selected: String,
    comparison: Option<(String, bool, Diff)>,
    pairs: bool,
    stages: Option<history::compare::Comparison>,
    inspect: Option<String>,
    conflict_stamp: Option<String>,
    page: String,
    branch: String,
    remote: String,
    tag: String,
}
const TABS: [&str; 4] = ["Commit", "Show History", "Branches & Remotes", "Release"];
impl Panel {
    pub(super) fn dialog_open(&self) -> bool {
        self.open || self.prompt
    }
    pub(super) fn show(&mut self, index: usize) {
        self.tab = index;
        self.prompt = false;
        self.open = true;
        self.refresh = true;
        self.confirmation = None;
    }
    pub(super) fn menu(&mut self, ui: &mut egui::Ui) {
        for (i, title) in TABS.iter().enumerate() {
            if ui.button(format!("{title}…")).clicked() {
                self.show(i);
                ui.close();
            }
        }
        if ui.button("Refresh Status").clicked() {
            self.refresh = true;
            ui.close();
        }
        ui.separator();
    }
    pub(super) fn badge(&self, path: &str) -> &'static str {
        if self.last.is_none() || self.failed {
            return "Unknown";
        }
        if self.status.root.is_empty() {
            return "Standalone";
        }
        let normalized = path.replace('\\', "/");
        let Some(code) = self.status.files.get(&normalized) else {
            return if self.status.ignored.contains(&normalized) {
                "Ignored"
            } else if self.status.tracked.contains(&normalized) {
                "Clean"
            } else {
                "Unknown"
            };
        };
        if conflict(code) {
            "Conflict"
        } else if code == "??" {
            "Untracked"
        } else if code.starts_with(' ') {
            "Modified"
        } else if code.ends_with(' ') {
            "Staged"
        } else {
            "Staged + modified"
        }
    }
    pub(super) fn summary_text(&self) -> String {
        let s = &self.status;
        if s.changed_on_disk {
            return "Files changed · Reload…".into();
        }
        if s.root.is_empty() {
            return "Version Control…".into();
        }
        let branch = if s.branch.is_empty() {
            "Detached"
        } else {
            &s.branch
        };
        let state = if s.files.values().any(|code| conflict(code)) {
            "Conflict".into()
        } else if s.files.is_empty() {
            "Clean".into()
        } else {
            format!("{} changed", s.files.len())
        };
        format!("Git · {branch} · {state}")
    }
    pub(super) fn changed_on_disk(&self) -> bool {
        self.status.changed_on_disk
    }
    fn review(&mut self, ui: &mut egui::Ui, dirty: bool, blocker: Option<&str>) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            ui.strong(self.summary_text());
            if let Some(id) = self.status.head.get(..10) {
                ui.monospace(id);
            }
            if ui.button("Refresh").clicked() {
                self.conflict_stamp = None;
                self.refresh = true;
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if self.failed && self.reviewed.is_none() {
            return None;
        }
        if self.status.changed_on_disk {
            ui.colored_label(egui::Color32::ORANGE,"Files changed outside Copperfold. Save is blocked. Reload will preserve unsaved edits in .eda/recovery.");
            if let Some(reason) = blocker.or(self.status.reload.problem.as_deref()) {
                ui.colored_label(egui::Color32::ORANGE, reason);
            } else if ui
                .button(if self.status.reload.dirty {
                    "Back Up Edits & Reload…"
                } else {
                    "Reload Project…"
                })
                .clicked()
            {
                self.prompt = true;
            }
        }
        if self.status.root.is_empty() {
            ui.label("Create a local repository and add ignore and binary file rules. No remote required.");
            return ui
                .button("Add Project to Version Control")
                .clicked()
                .then_some(Action::Init);
        }
        ui.small(format!(
            "{} · Last known tracking status · {}",
            self.status.root, self.status.tracking
        ));
        ui.horizontal_wrapped(|ui| {
            for (i, t) in TABS.iter().enumerate() {
                ui.selectable_value(&mut self.tab, i, *t);
            }
        });
        ui.separator();
        if dirty {
            ui.label("Unsaved edits · Save All before committing or changing revisions.");
        }
        let s = &self.status;
        match self.tab {
            0 => {
                ui.label("Saved project files · index / working tree");
                for path in &s.ignored {
                    ui.small(format!("Ignored · {path}"));
                }
                egui::ScrollArea::vertical().max_height(260.).show(ui,|ui|{
                for (path,code) in &s.files{
                    ui.horizontal_wrapped(|ui|{
                        ui.monospace(format!("{code}  {path}"));
                        if conflict(code){
                            if ui.button("Compare Stages").clicked(){self.conflict_stamp=Some(s.stamp.clone());self.inspect=Some(path.clone());}
                            for (label,theirs) in [("Use ours",false),("Use theirs",true)]{
                                if ui.add_enabled(!dirty,egui::Button::new(label)).clicked(){
                                    let prompt=format!("{label} for all of {path}? Back up the working file, ours and theirs, then stage the resolution. Finish the merge separately in Git.");
                                    let resolve=Action::Resolve{path:path.clone(),theirs};
                                    self.confirmation=Some((prompt,resolve));
                                }
                            }
                        }
                    });
                }
                if s.files.is_empty(){ui.label("No pending project changes.");}
            });
                ui.add(
                    egui::TextEdit::multiline(&mut self.comment)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .hint_text("Describe the design change"),
                );
                ui.horizontal_wrapped(|ui|{
                let ready=!dirty && !s.changed_on_disk && !s.files.is_empty() && !self.comment.trim().is_empty() && !s.files.values().any(|c|conflict(c));
                if ui.add_enabled(ready,egui::Button::new("Commit")).on_hover_text("Commit all listed files locally").clicked(){
                    action=Some(Action::Commit(self.comment.clone()));
                }
                if ui.button("Cancel").clicked(){self.comment.clear(); self.open=false;}
                if ui.add_enabled(!s.head.is_empty(),egui::Button::new("Compare with HEAD")).clicked(){
                    self.selected=s.head.clone();self.tab=1;action=Some(Action::Compare(s.head.clone()));
                }
                let hint="Create missing .gitignore and .gitattributes files. Existing files stay unchanged.";
                if ui.button("Add missing Git rules").on_hover_text(hint).clicked(){action=Some(Action::Init);}
            });
            }
            1 => {
                if ui
                    .button("Compare two file revisions…  ·  Storage Manager")
                    .clicked()
                {
                    self.pairs = true;
                    self.open = false;
                }
                ui.label(
                    "Project history · all branches · select a revision to compare with the editor",
                );
                egui::ScrollArea::vertical()
                    .id_salt("commits")
                    .max_height(130.)
                    .show(ui, |ui| {
                        for (id, label) in &s.history {
                            if ui
                                .selectable_value(
                                    &mut self.selected,
                                    id.clone(),
                                    format!("{}  {label}", &id[..10]),
                                )
                                .clicked()
                            {
                                action = Some(Action::Compare(id.clone()));
                            }
                        }
                    });
                let id = &self.selected;
                if !id.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(&id[..10]);
                        if ui.button("Compare with editor").clicked() {
                            action = Some(Action::Compare(id.clone()));
                        }
                        if ui.button("Preview merge").clicked() {
                            action = Some(Action::MergePreview(id.clone()));
                        }
                    });
                    if let Some((rev, merge, d)) = &self.comparison
                        && id == rev
                    {
                        if *merge {
                            ui.label("Editor → proposed design · creates an undoable edit, preserving the current Git branch.");
                        } else {
                            ui.label("Selected revision → editor · restore replaces the design in memory.");
                        }
                        if ui
                            .add_enabled(
                                !dirty && !d.rows.is_empty(),
                                egui::Button::new(if *merge {
                                    "Apply merged design…"
                                } else {
                                    "Restore revision…"
                                }),
                            )
                            .clicked()
                        {
                            self.confirmation = Some((
                                format!(
                                    "Apply changes from {} to the editor? Review before saving.",
                                    &id[..10]
                                ),
                                if *merge {
                                    Action::ApplyMerge(id.clone())
                                } else {
                                    Action::Restore(id.clone())
                                },
                            ));
                        }
                        ui.small("The map shows positions and polylines. Other properties appear only in the list.");
                        draw_diff(ui, d, &mut self.page);
                    }
                }
            }
            2 => {
                ui.label("Local branches · switching reloads the project and clears undo history.");
                ui.horizontal_wrapped(|ui| {
                    for b in &s.branches {
                        if ui.selectable_label(*b == s.branch, b).clicked() && *b != s.branch {
                            self.confirmation = Some((
                                format!("Switch to {b} and reload?"),
                                Action::Switch(b.clone()),
                            ));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.branch).hint_text("New branch name"),
                    );
                    if ui.button("Create & Switch").clicked() {
                        action = Some(Action::Branch(self.branch.trim().into()));
                    }
                });
                ui.separator();
                if s.remotes.is_empty() {
                    ui.label("No remotes. Configure one with Git to synchronize.");
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Remote");
                        for r in &s.remotes {
                            ui.selectable_value(&mut self.remote, r.clone(), r);
                        }
                    });
                    if !s.upstream.is_empty() {
                        ui.label(format!("Tracking {}", s.upstream));
                    }
                    let r = &self.remote;
                    ui.label(format!(
                        "Synchronize branch {} with the same branch name on {r}.",
                        s.branch
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Fetch").clicked() {
                            action = Some(Action::Fetch(r.clone()));
                        }
                        if ui.button("Pull…").clicked() {
                            self.pulling=true;
                            action=Some(Action::Fetch(r.clone()));
                        }
                        let url = s.push_targets.get(r);
                        if ui.add_enabled(url.is_some(),egui::Button::new("Push…")).on_disabled_hover_text("Configure a single push destination").clicked() {
                            let prompt = format!(
                                "Push {} at {} to {r}/{} ({})? Includes all committed history, including changes outside this project.",
                                s.branch, s.head, s.branch, url.unwrap()
                            );
                            self.confirmation = Some((prompt, Action::Push(r.clone())));
                        }
                    });
                }
            }
            _ => {
                ui.label("Tag the current commit locally. Release uses the saved Output Job from that tag and requires a clean repository.");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.tag).hint_text("Tag name"));
                    if ui.button("Create Tag").clicked() {
                        action = Some(Action::Tag(self.tag.trim().into()));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for t in &s.tags {
                        ui.selectable_value(&mut self.tag, t.clone(), t);
                    }
                });
                ui.label(
                    "Includes native source, checks and SHA-256 hashes. Requires copper, outline, drill, BOM and pick and place in the Output Job.",
                );
                if ui
                    .add_enabled(
                        !dirty && !self.tag.is_empty() && s.tags.contains(&self.tag),
                        egui::Button::new("Release Project…"),
                    )
                    .clicked()
                    && let Some(parent) = rfd::FileDialog::new()
                        .set_title("Select parent folder for release")
                        .pick_folder()
                {
                    let destination =
                        parent.join(format!("Copperfold-{}", self.tag.replace(['/', '\\'], "-")));
                    self.confirmation = Some((
                        format!(
                            "Generate {} from {} at {}?",
                            destination.display(),
                            self.tag,
                            s.head
                        ),
                        Action::Release {
                            tag: self.tag.clone(),
                            destination,
                        },
                    ));
                }
            }
        }
        action
    }
}
fn draw_diff(ui: &mut egui::Ui, d: &Diff, page: &mut String) {
    let pages = d
        .shapes
        .iter()
        .map(|s| &s.page)
        .collect::<std::collections::BTreeSet<_>>();
    if let Some(first) = pages.first() {
        if !pages.contains(page) {
            *page = (*first).clone();
        }
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("map")
                .selected_text(page.as_str())
                .show_ui(ui, |ui| {
                    for p in pages {
                        ui.selectable_value(page, p.clone(), p);
                    }
                });
            ui.colored_label(egui::Color32::LIGHT_RED, "Before");
            ui.colored_label(egui::Color32::LIGHT_GREEN, "After");
        });
        let shapes = || d.shapes.iter().filter(|s| s.page == *page);
        let pos = |p: &Point| egui::pos2(p.x as f32, p.y as f32);
        let bounds = egui::Rect::from_points(
            &shapes()
                .flat_map(|s| s.points.iter().map(pos))
                .collect::<Vec<_>>(),
        );
        let (rect, painter) =
            ui.allocate_painter(egui::vec2(ui.available_width(), 200.), egui::Sense::hover());
        let area = rect.rect.shrink(12.);
        let scale =
            (area.width() / bounds.width().max(1.)).min(area.height() / bounds.height().max(1.));
        for kind in [0, -1, 1] {
            let color = match kind {
                -1 => egui::Color32::LIGHT_RED,
                1 => egui::Color32::LIGHT_GREEN,
                _ => egui::Color32::GRAY,
            };
            for s in shapes().filter(|s| s.kind == kind) {
                let points = s
                    .points
                    .iter()
                    .map(|p| area.center() + (pos(p) - bounds.center()) * scale)
                    .collect::<Vec<_>>();
                if points.len() == 1 {
                    painter.circle_filled(points[0], if kind == 0 { 2. } else { 4. }, color);
                    painter.text(
                        points[0],
                        egui::Align2::LEFT_BOTTOM,
                        &s.label,
                        egui::FontId::monospace(10.),
                        color,
                    );
                } else {
                    painter.add(egui::Shape::line(
                        points,
                        egui::Stroke::new(if kind == 0 { 1. } else { 2.5 }, color),
                    ));
                }
            }
        }
    }
    egui::ScrollArea::vertical()
        .id_salt("details")
        .max_height(145.)
        .show(ui, |ui| {
            for row in &d.rows {
                ui.label(row);
            }
        });
}
impl Panel {
    fn policy(&mut self, p: &preferences::Preferences) -> Option<Action> {
        use preferences::Reload;
        let r = &self.status.reload;
        if !self.status.changed_on_disk
            || self.failed
            || self.reviewed.is_none()
            || self.refresh
            || self.worker.is_some()
            || self.open
            || self.prompt
            || p.reload == Reload::Never
            || r.problem.is_some()
            || r.stamp.is_empty()
            || self.notified.as_ref() == Some(&r.stamp)
        {
            return None;
        }
        self.notified = Some(r.stamp.clone());
        if r.dirty || r.history || (p.reload == Reload::Ask && !p.modified_only) {
            self.prompt = true;
            None
        } else {
            Some(Action::ReviewedReload {
                automatic: true,
                review: r.clone(),
            })
        }
    }
}

impl DesktopApp {
    fn reload_blocker(&self) -> Option<String> {
        if self._host.is_none() {
            return Some("Reload in the owning project window.".into());
        }
        if self.inline_label.is_some()
            || self.list_pending()
            || self.label_draft.as_ref().is_some_and(|d| d.pending_edit())
            || self.caption_edit.pending_edit()
            || self.bom.as_ref().is_some_and(|b| b.pending_edit())
            || self.component_draft.as_ref().is_some_and(|d| d.conflicted)
            || self.preparing.is_some()
            || self.placement_paused
            || self.preferences_dialog.draft.is_some()
        {
            return Some("Finish or cancel the pending edit or dialog before reloading.".into());
        }
        self.finished_edits().err().map(|e| e.to_string())
    }

    pub(super) fn git_dialog(&mut self, ctx: &egui::Context) {
        self.poll_status(ctx, true);
    }

    pub(super) fn poll_status(&mut self, ctx: &egui::Context, active: bool) {
        let Some(expected_revision) = self.revision else {
            return;
        };
        if self.documents.project_closed {
            return;
        }
        if self
            .git
            .worker
            .as_ref()
            .is_some_and(|(_, w)| w.is_finished())
        {
            let (a, w) = self.git.worker.take().unwrap();
            self.git.last = Some(Instant::now());
            let pull = std::mem::take(&mut self.git.pulling);
            match w
                .join()
                .unwrap_or_else(|_| Err("Git task interrupted".into()))
            {
                Err(e) => {
                    self.git.failed = true;
                    self.git.reviewed = None;
                    self.git.refresh = !matches!(a, Action::Status);
                    self.git.message = e.clone();
                    self.git.comparison = None;
                    if !matches!(a, Action::Status) {
                        self.status = e;
                    }
                }
                Ok((r, revision)) => {
                    self.git.reviewed = Some(revision);
                    if r.reloaded {
                        self.reset_editor_interaction();
                        self.eco = None;
                        self.refresh();
                    }
                    let g = &mut self.git;
                    if !matches!(a, Action::Status) {
                        self.status = r.message.clone();
                        g.message = r.message;
                    }
                    if matches!(a, Action::Resolve { .. }) || r.reloaded {
                        g.conflict_stamp = None;
                    }
                    if matches!(a, Action::Commit(_)) {
                        g.comment.clear();
                    }
                    if g.status.stamp != r.status.stamp || r.reloaded {
                        g.stages = None;
                        g.comparison = None;
                    }
                    if let Some(d) = r.comparison
                        && !r.reloaded
                    {
                        g.page = d
                            .shapes
                            .iter()
                            .find(|s| s.kind != 0)
                            .map(|s| s.page.clone())
                            .unwrap_or_default();
                        g.comparison =
                            Some((g.selected.clone(), matches!(a, Action::MergePreview(_)), d));
                    }
                    g.failed = false;
                    g.status = r.status;
                    if !g.status.changed_on_disk {
                        g.notified = None;
                    } else if let Some(problem) = &g.status.reload.problem {
                        g.message = problem.clone();
                    }
                    if pull
                        && g.open
                        && let Action::Fetch(remote) = &a
                    {
                        if let Some(id) = g.status.remote_heads.get(remote) {
                            g.confirmation = Some((
                                format!(
                                    "Fast-forward {} from {} to {remote}/{} at {id} and reload? Undo history will be cleared.",
                                    g.status.branch, g.status.head, g.status.branch
                                ),
                                Action::FastForward(remote.clone()),
                            ));
                        } else {
                            g.message = format!("No fetched branch {remote}/{}", g.status.branch);
                        }
                    }
                    if !g.status.remotes.contains(&g.remote) {
                        g.remote = g.status.remotes.first().cloned().unwrap_or_default();
                    }
                }
            }
        }
        if std::mem::take(&mut self.git.pairs) {
            self.open_local_history(false);
        }
        if let Some(path) = self.git.inspect.take() {
            let repo = eda_engine::vcs::Repo::new(&self.client.record.manifest_path);
            let stages = repo.conflict_inputs(&path).and_then(|[ours, theirs]| {
                history::compare::Comparison::new(
                    vec![
                        (
                            path.clone().into(),
                            format!("Ours · stage 2 · {path}"),
                            ours,
                        ),
                        (
                            path.clone().into(),
                            format!("Theirs · stage 3 · {path}"),
                            theirs,
                        ),
                    ],
                    &history::compare::Options::default(),
                    self.preferences.navigation_dim,
                    &[None, None],
                )
            });
            match stages {
                Ok(result) => self.git.stages = Some(result),
                Err(e) => self.git.message = format!("Stages unavailable · {e:#}"),
            }
        }
        let blocker = (active && self.git.status.changed_on_disk)
            .then(|| self.reload_blocker())
            .flatten();
        let g = &mut self.git;
        let mut action = None;
        if g.reviewed.is_some_and(|rev| Some(rev) != self.revision) {
            g.comparison = None;
            g.prompt = false;
            if g.confirmation.take().is_some() {
                g.message = "Editor changed. Review again.".into();
            }
            g.refresh = true;
            g.reviewed = None;
        }
        if active
            && blocker.is_none()
            && !ctx.text_edit_focused()
            && !ctx.input(|i| i.pointer.any_down())
            && !egui::Popup::is_any_open(ctx)
            && ctx.memory(|m| m.top_modal_layer().is_none())
        {
            action = g.policy(&self.preferences);
        }
        if active && g.prompt {
            let r = &g.status.reload;
            g.notified = Some(r.stamp.clone());
            let modal = surface::dialog(ctx, "external project change").show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 54.).clamp(240., 470.));
                ui.horizontal(|ui|{
                    ui.strong("Project files changed outside Copperfold");
                    if ui.button("×").on_hover_text("Keep editor").clicked() {ui.close();}
                });
                ui.separator();
                ui.add(egui::Label::new(self.client.record.manifest_path.display().to_string()).wrap());
                ui.label("Reload replaces the whole project and clears all undo and redo history. Keeping the editor leaves saving blocked until you review the disk changes.");
                if r.dirty {ui.label("Unsaved edits will be backed up under .eda/recovery before reload.");}
                if let Some(reason) = &blocker {ui.colored_label(egui::Color32::ORANGE,reason);}
                ui.horizontal_wrapped(|ui| {
                    let text = if r.dirty {"Back Up Edits & Reload"} else {"Reload Project"};
                    if ui.add_enabled(blocker.is_none(),egui::Button::new(text)).clicked() {
                        action = Some(Action::ReviewedReload {automatic:false,review:r.clone()});
                        ui.close();
                    }
                    if ui.button("Keep Editor").clicked() || ui.button("Cancel").clicked() {ui.close();}
                });
            });
            if modal.should_close() {
                g.prompt = false;
            }
        } else if active && g.open {
            if g.confirmation.is_none()
                && !ctx.text_edit_focused()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5))
            {
                g.conflict_stamp = None;
                g.refresh = true;
            }
            let mut open = true;
            surface::tool("History & Version Control")
                .default_size([635., 680.])
                .open(&mut open)
                .vscroll(true)
                .show(ctx, |ui| {
                    if g.worker.is_some() || g.reviewed.is_none() && g.refresh {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Reading project status…");
                        });
                    } else if let Some((text, a)) = &g.confirmation {
                        ui.label(text);
                        let mut close = false;
                        ui.horizontal(|ui| {
                            if ui.button("Continue").clicked() {
                                action = Some(a.clone());
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                        if close {
                            g.confirmation = None;
                        }
                    } else if let Some(view) = &mut g.stages {
                        let close = ui.button("Back to conflicts").clicked();
                        view.ui(ui);
                        if close {
                            g.stages = None;
                        }
                    } else {
                        action = g.review(ui, !self.documents.dirty.is_empty(), blocker.as_deref());
                    }
                });
            g.open &= open;
            if !g.open {
                g.stages = None;
                g.confirmation = None;
            }
        }
        if g.worker.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        if action.is_none()
            && !g.prompt
            && g.confirmation.is_none()
            && (g.refresh
                || g.last.is_none()
                || g.last.is_some_and(|t| {
                    t.elapsed().as_secs() >= if g.status.root.is_empty() { 2 } else { 15 }
                }))
        {
            action = Some(Action::Status);
        }
        if let Some(a) = action {
            g.refresh = false;
            let client = self.client.clone();
            let stamp = if matches!(a, Action::Resolve { .. }) {
                if g.conflict_stamp
                    .as_ref()
                    .is_some_and(|stamp| stamp != &g.status.stamp)
                {
                    g.message =
                        "Conflict changed after review. Refresh and review the stages again."
                            .into();
                    return;
                }
                g.conflict_stamp
                    .clone()
                    .unwrap_or_else(|| g.status.stamp.clone())
            } else {
                g.status.stamp.clone()
            };
            let expected_revision = g.reviewed.unwrap_or(expected_revision);
            let op = Operation::VersionControl {
                action: a.clone(),
                stamp,
                expected_revision,
            };
            if matches!(a, Action::ReviewedReload { .. }) {
                // Execute at the editor boundary. No new local draft can begin
                // while the owner revalidates the review and adopts the files.
                let backed_up = g.status.reload.dirty;
                g.prompt = false;
                g.refresh = true;
                let result = client.request(op).map_err(|e| e.to_string()).and_then(|r| {
                    let v = r
                        .result
                        .ok_or_else(|| r.error_message.unwrap_or_else(|| "Reload failed".into()))?;
                    serde_json::from_value::<Report>(v).map_err(|e| e.to_string())
                });
                match result {
                    Ok(r) if r.reloaded => {
                        g.open = false;
                        g.reviewed = None;
                        g.comparison = None;
                        g.status = r.status;
                        g.notified = None;
                        g.message = r.message.clone();
                        self.reset_editor_interaction();
                        self.documents.selections.clear();
                        self.eco = None;
                        self.focused = None;
                        self.draftsman = None;
                        self.refresh();
                        self.status = r.message;
                        if let Err(error) = self.reserve_members() {
                            self.open_feedback(format!(
                                "{} · Refresh file reservations failed · {error:#}",
                                self.status
                            ));
                        } else if backed_up {
                            self.open_feedback(self.status.clone());
                        }
                    }
                    other => {
                        g.message = other
                            .err()
                            .unwrap_or_else(|| "Review disk changes and try again.".into());
                        self.status = g.message.clone();
                        self.open_feedback(self.status.clone());
                    }
                }
                ctx.request_repaint();
                return;
            }
            g.worker = Some((
                a,
                std::thread::spawn(move || {
                    let r = client.request(op).map_err(|e| e.to_string())?;
                    let v = r.result.ok_or_else(|| {
                        r.error_message
                            .unwrap_or_else(|| "Git operation failed".into())
                    })?;
                    serde_json::from_value(v)
                        .map(|report| (report, r.project_revision))
                        .map_err(|e| e.to_string())
                }),
            ));
            ctx.request_repaint();
        }
    }
}

#[test]
fn project_tree_disk_marks_require_positive_tracking_evidence() {
    let mut panel = Panel::default();
    let name = "Power.edasch";
    assert_eq!(panel.badge(name), "Unknown");
    panel.last = Some(Instant::now());
    assert_eq!(panel.badge(name), "Standalone");
    panel.status.root = "repo".into();
    assert_eq!(panel.badge(name), "Unknown");
    panel.status.ignored.insert(name.into());
    assert_eq!(panel.badge(name), "Ignored");
    panel.status.ignored.clear();
    panel.status.tracked.insert(name.into());
    assert_eq!(panel.badge(name), "Clean");
    for (code, expected) in [
        ("??", "Untracked"),
        (" M", "Modified"),
        ("M ", "Staged"),
        ("MM", "Staged + modified"),
        ("UU", "Conflict"),
    ] {
        panel.status.files.insert(name.into(), code.into());
        assert_eq!(panel.badge(name), expected);
    }
    panel.status.files.clear();
    panel.failed = true;
    assert_eq!(panel.badge(name), "Unknown");
}

#[test]
fn reload_notice_is_version_specific_and_respects_history() {
    use preferences::Reload;
    let mut p = preferences::Preferences::default();
    let mut panel = Panel {
        reviewed: Some(eda_engine::Engine::new(eda_engine::fixture::power_io()).revision()),
        ..Default::default()
    };
    panel.status.changed_on_disk = true;
    panel.status.reload.stamp = "one".into();
    p.reload = Reload::Never;
    assert!(panel.policy(&p).is_none() && !panel.prompt);
    p.reload = Reload::Ask;
    p.modified_only = false;
    assert!(panel.policy(&p).is_none() && panel.prompt);
    panel.prompt = false;
    p.reload = Reload::Always;
    assert!(panel.policy(&p).is_none() && !panel.prompt);
    panel.status.reload.stamp = "two".into();
    assert!(matches!(
        panel.policy(&p),
        Some(Action::ReviewedReload {
            automatic: true,
            ..
        })
    ));
    panel.status.reload.stamp = "three".into();
    panel.status.reload.history = true;
    assert!(panel.policy(&p).is_none() && panel.prompt);
    panel.prompt = false;
    panel.status.reload.stamp = "four".into();
    panel.status.reload.history = false;
    panel.status.reload.dirty = true;
    assert!(panel.policy(&p).is_none() && panel.prompt);
}

#[test]
fn reload_blocks_stackup_in_active_and_inactive_tabs() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("P.edaproj");
    eda_format::project_io::save_all(&path, &eda_engine::fixture::power_io())?;
    let host = Host::start(&path, eda_session::owner::SessionMode::Visible)?;
    let mut a = DesktopApp::new(
        Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
        Some(host),
    );
    a.select_tab(Tab::Pcb);
    assert_eq!(a.reload_blocker(), None);
    a.open_stack();
    a.stack_ui.change_thickness();
    assert!(a.reload_blocker().unwrap().contains("Stack"));
    a.select_tab(Tab::Schematic);
    assert_eq!(a.tab, Tab::Schematic);
    assert!(a.reload_blocker().unwrap().contains("Stack"));
    Ok(())
}
