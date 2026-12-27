//! One desktop, one editor per live session. Only the foreground editor owns
//! the group and free views. Never use copied design UUIDs as session keys.
use super::*;
use navigation::{EditorView::*, ProjectView};
use std::mem::{swap, take};
use std::path::Path;

mod project_copy;
mod review;
pub(super) mod saved;

pub(super) use review::{Review, Scope};
#[derive(Default)]
pub(super) struct Group {
    pub add: Option<DocumentKind>,
    pub copy_requested: bool,
    copy: Option<Box<project_copy::Chooser>>,
    pub snapshot: Option<(Tab, bool)>,
    pub replacement: Option<saved::Replacement>,
    pub ready: bool,
    pub template: bool,
    pub parked: HashMap<Id, Box<DesktopApp>>,
    pub order: Vec<Id>,
    pub focus: Option<Id>,
    pub inactive: bool,
    pub selected: bool,
    pub raise: Option<Id>,
    pub review: Option<review::Review>,
    pub close: Option<Scope>,
    pub targets: Vec<EditorView>,
    pub window_targets: Vec<EditorView>,
}
impl EditorView {
    pub(super) fn owned(self, id: Id) -> Self {
        match self {
            Document(t) => Other(id, ProjectView::Tab(t)),
            Constraint(i) => Other(id, ProjectView::Constraint(i)),
            _ => self,
        }
    }
    pub(super) fn local(self) -> Self {
        match self {
            Other(_, ProjectView::Tab(t)) => Document(t),
            Other(_, ProjectView::Constraint(i)) => Constraint(i),
            _ => self,
        }
    }
    fn rebase(self, from: Id, to: Id) -> Self {
        match self {
            Other(id, _) if id == to => self.local(),
            _ => self.owned(from),
        }
    }
}
impl DesktopApp {
    pub(super) fn show_owner(&mut self) {
        if self.group.inactive {
            self.group.raise = Some(self.session());
        }
        self.free.active = None;
    }
    pub(super) fn session(&self) -> Id {
        self.client.record.session_id
    }
    pub(super) fn editors(&self) -> impl Iterator<Item = &DesktopApp> {
        std::iter::once(self).chain(self.group.parked.values().map(Box::as_ref))
    }
    pub(super) fn owner_mut(&mut self, id: Id) -> Option<&mut DesktopApp> {
        if self.session() == id {
            Some(self)
        } else {
            self.group.parked.get_mut(&id).map(Box::as_mut)
        }
    }
    pub(super) fn already_open(&self, path: &Path) -> Option<Id> {
        self.editors()
            .find(|a| {
                let p = &a.client.record.manifest_path;
                p == path || same_file::is_same_file(p, path).unwrap_or(false)
            })
            .map(Self::session)
    }
    pub(super) fn focus_owner(&mut self, id: Id) {
        self.free.workspace.focused = false;
        self.group.focus = Some(id);
        self.free.focus = None;
        if !self
            .documents
            .nav
            .order
            .iter()
            .any(|v| !matches!(v, Free(_)))
        {
            self.group.raise = Some(id);
        }
    }
    pub(super) fn add_owner(&mut self, mut next: Box<Self>) {
        let id = next.session();
        self.new_project_open = false;
        if self.group.order.is_empty() {
            self.group.order.push(self.session());
        }
        self.group.order.push(id);
        next.group.inactive = true;
        let mut files = take(&mut self.free);
        let members = take(&mut files.members);
        let active = files.active;
        next.adopt(files);
        swap(&mut self.free, &mut next.free);
        next.free.members = std::mem::replace(&mut self.free.members, members);
        self.free.active = active.filter(|k| self.free.views().any(|v| v == Free(*k)));
        next.group.raise = None;
        next.sync_navigation();
        self.group.parked.insert(id, next);
        self.focus_owner(id);
        if self.free.active.is_none() && self.active_view().is_none() {
            self.group.raise = Some(id);
        }
        self.sync_navigation();
        self.finish_activation();
    }
    pub(super) fn finish_activation(&mut self) {
        let Some(id) = self.group.raise.take() else {
            return;
        };
        let Some(mut next) = self.group.parked.remove(&id) else {
            return;
        };
        if self.drawing.busy()
            || self.drawing.selected()
            || self
                .page_draft
                .as_ref()
                .is_some_and(sheet_page::PageDraft::dirty)
        {
            self.drawing = Default::default();
            self.page_draft = None;
            self.status = "Drawing or page edit canceled · switched projects".into();
        }
        self.suspend_online();
        next.remember_drop_origin(self);
        next.testpoints.clear_targets();
        self.object_list.cancel_transaction();
        self.cancel_foreign();
        let old = self.session();
        let keep_free = next.active_view().is_none() || self.documents.project_closed;
        swap(&mut self.free.members, &mut next.free.members);
        swap(&mut self.free, &mut next.free);
        if !keep_free {
            next.free.active = None;
            next.free.focus = None;
        }
        next.preferences = self.preferences.clone();

        self.documents
            .nav
            .transfer(&mut next.documents.nav, |v| v.rebase(old, id));
        swap(&mut self.group.template, &mut next.group.template);
        swap(&mut self.group, &mut next.group);
        swap(self, &mut *next);
        next.group.raise = None;
        next.group.selected = false;
        next.sync_navigation();
        self.free.workspace.focused = false;
        self.group.focus = Some(id);
        self.group.parked.insert(old, next);
        self.sync_navigation();
    }
    pub(super) fn foreign_activate(&mut self, id: Id, v: EditorView) -> bool {
        if !self.can_activate() {
            self.open_feedback(self.status.clone());
            return false;
        }
        let Some(app) = self.group.parked.get_mut(&id) else {
            return false;
        };
        if !app.activate(v) {
            self.open_notice = Some(app.status.clone());
            return false;
        }
        app.group.raise = None;
        self.group.raise = Some(id);
        true
    }
    pub(super) fn poll_others(&mut self, ui: &egui::Ui) {
        for app in self.group.parked.values_mut() {
            if app.refreshed.elapsed() > Duration::from_millis(500) {
                app.refresh();
            }
            app.poll_board();
            if self.preferences.files.vcs && !app.git.dialog_open() {
                app.git_dialog(ui.ctx());
            }
            app.preferences = self.preferences.clone();
            app.panel_keys(ui);
        }
        self.sync_navigation();
    }
    pub(super) fn owner_suffix(&self, app: &Self) -> String {
        let path = &app.client.record.manifest_path;
        let folder = path.parent().unwrap_or(path);
        for ancestor in folder.ancestors().skip(1) {
            let suffix = folder.strip_prefix(ancestor).unwrap();
            if !self.editors().any(|a| {
                a.session() != app.session()
                    && a.client
                        .record
                        .manifest_path
                        .parent()
                        .is_some_and(|p| p.ends_with(suffix))
            }) {
                return suffix.display().to_string();
            }
        }
        path.display().to_string()
    }
    pub(super) fn short_group_label(&self, v: EditorView) -> String {
        let app = if let Other(id, _) = v {
            self.group.parked.get(&id).map_or(self, Box::as_ref)
        } else {
            self
        };
        let label = app.view_label(v.local());
        if self.group.parked.is_empty() {
            label
        } else {
            format!("{label} · {}", self.owner_suffix(app))
        }
    }
    pub(super) fn group_label(&self, v: EditorView) -> String {
        let app = if let Other(id, _) = v {
            self.group.parked.get(&id).map_or(self, Box::as_ref)
        } else {
            self
        };
        let label = app.view_label(v.local());
        if matches!(v, Free(_)) || self.group.parked.is_empty() {
            return label;
        }
        format!("{label} · {}", app.client.record.manifest_path.display())
    }
}
impl DesktopApp {
    pub(super) fn save_focused(&mut self) {
        let focus = self.group.focus.unwrap_or(self.session());
        let Some(a) = self.owner_mut(focus) else {
            return;
        };
        if a.documents.nav.constraint_focus {
            a.save_requirement(0);
        } else if a.documents.focus == Some(Tab::Stackup) {
            a.save_tab(Tab::Stackup);
        } else if let Some(t) = a.documents.focus {
            if let Some(document_id) = a.document_id(t) {
                a.request(Operation::SaveDocument { document_id });
            }
        } else if let Some(s) = &a.state {
            a.request(Operation::SaveDocument {
                document_id: s.manifest.id,
            });
        }
    }
    pub(super) fn projects(&mut self, ui: &mut egui::Ui) {
        let paths = self.ordered_paths();
        let active = self.session();
        if self.group.order.is_empty() {
            self.group.order.push(active);
        }
        let focus = self.group.focus.unwrap_or(active);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if self.free.workspace.focused && self.free.focus.is_none() {
                if project_row::action(ui, "Save", "Save Project Group") {
                    self.free.workspace.save = Some(false);
                }
            } else if self.free.focus.is_some() {
                self.free.project_button(ui);
            } else if project_row::action(ui, "Save", "Save focused document or project") {
                self.save_focused();
            }
            if project_row::action(ui, "Save All", "Save All") {
                self.group.close = Some(Scope::Save);
            }
            if let Some(a) = self.owner_mut(focus) {
                if project_row::action(ui, "Open Project", "Explore project folder") {
                    a.explore_project();
                }
                if project_row::action(ui, "Validate", "Validate PCB Project") {
                    a.check(Operation::ErcRun);
                    a.show_owner();
                }
                if project_row::action(
                    ui,
                    "Git",
                    &format!("Version Control · {}", a.git.summary_text()),
                ) {
                    a.git.show(0);
                    a.show_owner();
                }
                if project_row::action(ui, "Options", "Project Options…") {
                    a.show_project_options = true;
                    a.show_owner();
                }
            }
        });
        panel_tools::search(ui, &mut self.documents.nav.search);
        ui.spacing_mut().item_spacing.y = 0.;
        let row = self.free.workspace.row(ui, &paths);
        if row.clicked() || row.secondary_clicked() {
            self.free.focus = None;
        }
        row.context_menu(|ui| {
            if ui.button("Add Existing Project…").clicked() {
                self.picker = Some(project_picker::Picker::recent(Some(
                    &self.client.record.manifest_path,
                )));
                ui.close();
            }
            self.free.workspace.rename_menu(ui);
            self.free.workspace.menu(ui, &mut self.free.requests);
            self.group_save_button(ui);
        });
        let search = self.documents.nav.search.clone();
        let group_focus = self.free.workspace.focused;

        for (index, id) in self.group.order.clone().into_iter().enumerate() {
            let prefix = self
                .editors()
                .find(|a| a.session() == id)
                .filter(|a| {
                    self.editors().any(|b| {
                        b.session() != id
                            && b.client.record.manifest_path.file_name()
                                == a.client.record.manifest_path.file_name()
                    })
                })
                .map(|a| format!("{} · {} / ", index + 1, self.owner_suffix(a)))
                .unwrap_or_default();
            let Some(a) = self.owner_mut(id) else {
                continue;
            };

            a.group.selected = focus == id && !group_focus;
            a.documents.nav.search.clone_from(&search);
            ui.push_id(id, |ui| a.project_rows(ui, &prefix));
            if a.group.selected && (focus != id || self.free.workspace.focused) {
                self.focus_owner(id);
            }
        }
        self.free_tree(ui, &search.trim().to_lowercase());
    }

    pub(super) fn dispatch_group(&mut self, ctx: &egui::Context) {
        // A nested menu may close without closing its parent this frame.
        // Validate the outgoing editor before mutating the target session.
        let mut add = self.group.add.take().map(|kind| (self.session(), kind));
        let mut snapshot = self
            .group
            .snapshot
            .take()
            .map(|(tab, copy)| (self.session(), tab, copy));
        let mut close = self.group.close.take();
        let mut copy = take(&mut self.group.copy_requested).then(|| self.session());
        for (&id, a) in &mut self.group.parked {
            if let Some(kind) = a.group.add.take() {
                add = Some((id, kind));
            }
            if take(&mut a.group.copy_requested) {
                copy = Some(id);
            }
            if let Some((tab, copy)) = a.group.snapshot.take() {
                snapshot = Some((id, tab, copy));
            }
            if a.group.raise.take().is_some() {
                self.group.raise = Some(id);
            }
            if let Some(scope) = a.group.close.take() {
                close = Some(scope);
            }
            if let Some(message) = a.open_notice.take() {
                self.open_notice = Some(message);
            }

            a.naming_dialog(ctx);
            a.requirement_prompts(ctx);
            if a.documents.rename.is_some() {
                self.documents.rename = a.documents.rename.take();
            }
            if self.group.raise != Some(id) {
                a.membership_dialog(ctx);
            }
            if a.documents.nav.has_progress() {
                self.documents.nav.take_progress(&mut a.documents.nav, id);
            }
        }
        if let Some((id, tab, copy)) = snapshot {
            self.run_snapshot(id, tab, copy);
        }
        if let Some(id) = copy {
            self.begin_copy(ctx, id);
        }
        if let Some(scope) = close {
            self.begin_group_review(ctx, scope);
        }
        if let Some((id, _)) = add {
            if self.snapshot_busy() || self.closing() || self.group.review.is_some() {
                self.open_feedback(
                    "Finish or cancel the current command before adding a document.".into(),
                );
                return;
            }
            self.group.raise = Some(id);
        }
        if let Some(id) = self.group.raise
            && !self.can_activate()
        {
            if let Some(owner) = self.group.parked.get_mut(&id) {
                owner.new_drawing = None;
            }
            self.group.raise = None;
            self.open_feedback(self.status.clone());
            add = None;
        }
        self.finish_activation();
        if let Some((id, kind)) = add
            && id == self.session()
        {
            self.add_document(kind);
        }
        self.sync_navigation();
    }
    pub(super) fn group_save_button(&mut self, ui: &mut egui::Ui) {
        if ui.button((surface::gutter(""), "Save All")).clicked() {
            self.group.close = Some(Scope::Save);
            ui.close();
        }
    }
}
impl DesktopApp {
    pub(super) fn remove_closed(&mut self) -> Vec<std::path::PathBuf> {
        if self.documents.project_closed {
            let surviving = |id: &Id| {
                self.group
                    .parked
                    .get(id)
                    .is_some_and(|a| !a.documents.project_closed)
            };
            let previous = self
                .documents
                .nav
                .history
                .iter()
                .rev()
                .find_map(|v| match v {
                    Other(id, _) if surviving(id) => Some(*id),
                    _ => None,
                });
            self.group.raise =
                previous.or_else(|| self.group.order.iter().copied().find(surviving));
            self.finish_activation();
        }
        let mut paths = vec![];
        self.group.parked.retain(|_, a| {
            if a.documents.project_closed {
                paths.push(a.client.record.manifest_path.clone());
                false
            } else {
                true
            }
        });
        let active = self.session();
        self.group
            .order
            .retain(|id| *id == active || self.group.parked.contains_key(id));
        self.group.focus = self.group.focus.filter(|id| self.group.order.contains(id));
        self.sync_navigation();
        paths
    }
    pub(super) fn editor_kind(&self, v: EditorView) -> &'static str {
        if let Free(id) = v {
            self.free.kind(id)
        } else {
            v.kind()
        }
    }
    pub(super) fn new_group_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .button((surface::gutter("Group"), "Design Project Group"))
            .clicked()
        {
            self.group.close = Some(Scope::All);
            ui.close();
        }
    }
    pub(super) fn ordered_paths(&self) -> Vec<std::path::PathBuf> {
        if self.group.order.is_empty() {
            return self.open_paths();
        }
        self.group
            .order
            .iter()
            .filter_map(|id| {
                self.editors()
                    .find(|a| a.session() == *id)
                    .map(|a| a.client.record.manifest_path.clone())
            })
            .collect()
    }
    pub(super) fn open_paths(&self) -> Vec<std::path::PathBuf> {
        self.editors()
            .map(|a| a.client.record.manifest_path.clone())
            .collect()
    }
    pub(super) fn group_file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button((surface::gutter(""), "New"), |ui| {
            if ui.button((surface::gutter(""), "Project…")).clicked() {
                self.new_project
                    .begin(&mut self.new_project_open, &self.preferences.document_path);
                ui.close();
            }
            ui.separator();
            self.new_group_button(ui);
        });
        self.saved_menu(ui);
        self.copy_button(ui, false);
    }
}
