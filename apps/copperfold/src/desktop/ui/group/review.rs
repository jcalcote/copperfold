use super::*;
#[derive(Clone, Copy, PartialEq)]
pub(in crate::desktop::ui) enum Scope {
    Save,
    BeforeCopy(Id),
    Selection(Id, bool),
    Linked(Id, Id),
    Exit,
    Replace,
    All,
    Project(Id),
    Documents(Option<Id>),
    Same(&'static str),
    Window,
}
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
impl Scope {
    fn includes(self, id: Id) -> bool {
        match self {
            Self::BeforeCopy(x)
            | Self::Selection(x, _)
            | Self::Linked(x, _)
            | Self::Project(x)
            | Self::Documents(Some(x)) => id == x,
            _ => true,
        }
    }
    fn saving(self) -> bool {
        matches!(
            self,
            Self::Save | Self::BeforeCopy(_) | Self::Selection(_, true) | Self::Linked(..)
        )
    }
    fn closes(self) -> bool {
        matches!(
            self,
            Self::Project(_) | Self::Exit | Self::All | Self::Replace
        )
    }
    fn view(self, app: &DesktopApp, v: EditorView) -> bool {
        match self {
            Self::Selection(..) => !matches!(v, Free(_)) && app.group.targets.contains(&v),
            Self::Linked(..) | Self::BeforeCopy(_) => false,
            Self::Window => app.group.window_targets.contains(&v.owned(app.session())),
            Self::Same(kind) => app.editor_kind(v) == kind,
            Self::Replace | Self::Documents(Some(_)) | Self::Project(_) => !matches!(v, Free(_)),
            _ => true,
        }
    }
}
struct Choice {
    id: Id,
    label: String,
    kind: String,
    owner: Id,
    save: bool,
    name: Option<String>,
    draft: Option<usize>,
}
const STACK: usize = 2;
struct Owner {
    stack_disk: bool,
    revision: ProjectRevision,
    title: String,
    rows: Vec<Choice>,
    views: Vec<EditorView>,
    discard: Vec<Id>,
}
pub(in crate::desktop::ui) struct Review {
    scope: Scope,
    owners: Vec<Owner>,
    disconnected: Vec<(Id, String)>,
    group: Vec<Choice>,
    free: Vec<Choice>,
    files: Vec<Id>,
    selection: Selection,
    error: String,
}
impl Review {
    fn collect(a: &mut DesktopApp, scope: Scope) -> Result<Self> {
        let files: Vec<_> = a
            .free
            .views()
            .filter(|v| scope.view(a, *v))
            .filter_map(|v| if let Free(id) = v { Some(id) } else { None })
            .collect();
        let mut owners = vec![];
        let mut disconnected = vec![];
        let sessions = a
            .editors()
            .map(DesktopApp::session)
            .filter(|id| scope.includes(*id))
            .collect::<Vec<_>>();
        for id in sessions {
            if scope == Scope::Window
                && !a
                    .group
                    .window_targets
                    .iter()
                    .any(|v| matches!(v,Other(owner,_) if *owner==id))
            {
                continue;
            }
            let app = a.owner_mut(id).unwrap();
            if scope.closes() || (!scope.saving() && scope.view(app, Document(Tab::Bom))) {
                ensure!(
                    !app.bom_editor.pending_edit()
                        && !app
                            .bom
                            .as_ref()
                            .is_some_and(active_bom::Dialog::pending_edit),
                    "Save or cancel the ActiveBOM edit in {} before closing.",
                    app.client.record.manifest_path.display()
                );
            }
            if app._host.is_none() && app.document_status().is_none() {
                // A detached secondary owns no model. Closing its view must
                // never retire a replacement owner or discard a local draft.
                if scope.closes() {
                    ensure!(
                        !app.stack_ui.editing()
                            && !app.closing()
                            && app.flow.pending().is_none()
                            && !app.membership_drawing_dirty()
                            && app.can_activate()
                            && app.can_leave_publication(),
                        "Resolve local drafts in {} before leaving the disconnected view.",
                        app.client.record.manifest_path.display()
                    );
                }
                disconnected.push((id, app.client.record.manifest_path.display().to_string()));
            } else {
                owners.push(Owner::collect(app, scope)?);
            }
        }
        let last = matches!(scope, Scope::Project(_))
            && a.group.parked.is_empty()
            && a.free.views().next().is_none();
        let include_group = (last
            || matches!(
                scope,
                Scope::All | Scope::Exit | Scope::Replace | Scope::Save
            ))
            && a.free.workspace.dirty(&a.ordered_paths());
        let mut review = Self::loose(&a.free, files, include_group, scope);
        review.owners = owners;
        review.disconnected = disconnected;
        Ok(review)
    }
    pub(in crate::desktop::ui) fn loose(
        source: &free::Files,
        files: Vec<Id>,
        include_group: bool,
        scope: Scope,
    ) -> Self {
        let free = source
            .dirty_files()
            .into_iter()
            .filter(|(id, _)| files.contains(id))
            .map(|(id, label)| Choice {
                id,
                kind: category(&label).into(),
                label,
                owner: Id::nil(),
                save: true,
                name: None,
                draft: None,
            })
            .collect();
        let mut group = vec![];
        if include_group {
            group.push(Choice {
                id: Id::nil(),
                kind: "Project Groups".into(),
                owner: Id::nil(),
                label: source.workspace.path().unwrap().display().to_string(),
                save: true,
                name: None,
                draft: None,
            });
        }
        Self {
            group,
            scope,
            owners: vec![],
            disconnected: vec![],
            free,
            files,
            selection: Default::default(),
            error: String::new(),
        }
    }
    pub(in crate::desktop::ui) fn loose_decision(
        mut self: Box<Self>,
        source: &mut free::Files,
        ctx: &egui::Context,
    ) -> Result<Option<(Vec<Id>, bool)>, Box<Self>> {
        match self.dialog(ctx, None) {
            None => return Err(self),
            Some(false) => return Ok(None),
            Some(true) => {}
        }
        if let Err(e) = self.publish_loose(source, &[]) {
            self.error = format!("{e:#}. Completed saves retained. Retry or cancel.");
            self.free
                .retain(|r| !r.save || source.dirty_files().iter().any(|(id, _)| *id == r.id));
            return Err(self);
        }
        Ok(Some((self.files, self.scope == Scope::Exit)))
    }
    fn publish_loose(&self, source: &mut free::Files, paths: &[std::path::PathBuf]) -> Result<()> {
        for row in &self.free {
            if row.save {
                ensure!(
                    source.execute(row.id, free::Action::Save),
                    "Save cancelled or failed for {}",
                    row.label
                );
            }
        }
        if self.group.iter().any(|c| c.save) {
            source.workspace.publish(paths, false)?;
            source.workspace.message.clear();
        }
        Ok(())
    }
    fn choices(&mut self) -> impl Iterator<Item = &mut Choice> {
        self.owners
            .iter_mut()
            .flat_map(|a| &mut a.rows)
            .chain(&mut self.free)
            .chain(&mut self.group)
    }
    pub(super) fn apply(&mut self, a: &mut DesktopApp, ctx: &egui::Context) -> Result<()> {
        for owner in &self.owners {
            let app = a
                .owner_mut(owner.revision.session_id)
                .context("Project closed")?;
            ensure!(
                app.document_status() == Some(owner.revision),
                "{} changed. Review again.",
                owner.title
            );
            owner.validate(app).with_context(|| owner.title.clone())?;
        }
        if let Some(next) = &a.group.replacement {
            next.check(Some(a))?;
        }
        let saving_group = self.group.iter().any(|c| c.save);
        let paths = a.ordered_paths();
        self.publish_loose(&mut a.free, &paths)?;
        for owner in &mut self.owners {
            let app = a.owner_mut(owner.revision.session_id).unwrap();
            owner.prepare(app).with_context(|| owner.title.clone())?;
        }
        if matches!(self.scope, Scope::Save | Scope::BeforeCopy(_)) || self.scope.closes() {
            for owner in &self.owners {
                let app = a.owner_mut(owner.revision.session_id).unwrap();
                ensure!(
                    app.document_status() == Some(owner.revision),
                    "{} changed during save. Review again.",
                    owner.title
                );
                ensure!(
                    app.documents
                        .dirty
                        .iter()
                        .all(|id| owner.discard.contains(id)
                            || (self.scope.closes()
                                && (app.documents.pending.contains_key(id)
                                    || app.state.as_ref().is_some_and(|s| *id == s.manifest.id))
                                && owner
                                    .discard
                                    .iter()
                                    .any(|id| app.documents.pending.contains_key(id)))),
                    "Unreviewed changes remain in {}. Review again.",
                    owner.title
                );
            }
        }
        if self.scope.saving() {
            return Ok(());
        }
        let mut replacement = a.group.replacement.take();
        if self.scope == Scope::Replace {
            let original = replacement.take().context("Missing group preflight")?;
            let path = original.saved.path.clone();
            let same = saving_group && a.free.workspace.path().as_ref() == Some(&path);
            let next = original.revalidate(a, same)?;
            replacement = Some(next);
        }
        // Retire only after every save succeeded. A late edit reopens all gates.
        if self.scope.closes() {
            let mut gates = vec![];
            for owner in &self.owners {
                let app = a
                    .editors()
                    .find(|app| app.session() == owner.revision.session_id)
                    .unwrap();
                let ok = if let Some(h) = &app._host {
                    if h.retire(owner.revision) {
                        gates.push(app.session());
                        true
                    } else {
                        false
                    }
                } else {
                    app.client
                        .request(Operation::DocumentStatus)
                        .is_ok_and(|r| {
                            r.error_code.is_none() && r.project_revision == owner.revision
                        })
                };
                if !ok {
                    for gate in gates {
                        a.owner_mut(gate)
                            .unwrap()
                            ._host
                            .as_ref()
                            .unwrap()
                            .activate();
                    }
                    anyhow::bail!("{} changed during close. Review again.", owner.title)
                }
            }
            if let Some(mut next) = replacement {
                if let Err(e) = next.commit(a) {
                    for gate in gates {
                        a.owner_mut(gate)
                            .unwrap()
                            ._host
                            .as_ref()
                            .unwrap()
                            .activate();
                    }
                    return Err(e);
                }
                a.group.replacement = Some(next);
                a.group.ready = true;
            }
        } else {
            self.commit_discards(a)?;
        }
        for owner in &self.owners {
            let app = a.owner_mut(owner.revision.session_id).unwrap();
            if self.scope.closes() {
                app.documents.project_closed = true;
                continue;
            }
            app.refresh();
            for &v in &owner.views {
                match v {
                    Document(t) => app.finish_close(t),
                    Constraint(i) => app.end_requirement(i, true),
                    _ => {}
                }
            }
        }
        if self.scope.closes() {
            for (id, _) in &self.disconnected {
                a.owner_mut(*id).unwrap().documents.project_closed = true;
            }
        }
        if self.scope == Scope::Exit {
            a.free.exit_layout = Some(startup::Layout::exit(a));
        }
        if matches!(self.scope, Scope::All | Scope::Exit) {
            a.free.workspace.reset = true;
        }
        for &id in &self.files {
            a.remove_free(id);
        }
        if self.scope == Scope::Exit {
            a.documents.exiting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        Ok(())
    }
    fn commit_discards(&self, a: &DesktopApp) -> Result<()> {
        // Keep the complete set locked through validation and commit. Secondary
        // windows leave unchecked work in the primary owner's session.
        let mut staged = vec![];
        for owner in &self.owners {
            let app = a
                .editors()
                .find(|app| app.session() == owner.revision.session_id)
                .unwrap();
            let Some(host) = &app._host else {
                let r = app.client.request(Operation::DocumentStatus)?;
                ensure!(
                    r.error_code.is_none() && r.project_revision == owner.revision,
                    "Shared session changed"
                );
                continue;
            };
            let engine = host
                .engine
                .lock()
                .map_err(|_| anyhow::anyhow!("Owner unavailable"))?;
            ensure!(
                engine.revision() == owner.revision,
                "{} changed. Review again.",
                owner.title
            );
            host.check_close(&[]).map_err(anyhow::Error::msg)?;
            let ids = &owner.discard;
            let mut replacement = None;
            let mut prepared = None;
            if ids.iter().any(|id| engine.pending().contains_key(id)) {
                replacement =
                    Some(engine.stage_pending_discard(&app.client.record.manifest_path, ids)?);
            } else if !ids.is_empty() {
                ensure!(
                    engine
                        .related_documents(ids)
                        .iter()
                        .all(|id| ids.contains(id)),
                    "Discard related documents together"
                );
                prepared = Some(engine.prepare_discard(ids).map_err(anyhow::Error::msg)?);
            }
            staged.push((engine, replacement, prepared));
        }
        for (mut engine, replacement, prepared) in staged {
            if let Some(next) = replacement {
                *engine = next;
            }
            if let Some(next) = prepared {
                engine.commit_discard_as(next, eda_engine::undo::Origin::Desktop)?;
            }
        }
        Ok(())
    }
}
impl Owner {
    fn collect(a: &mut DesktopApp, scope: Scope) -> Result<Self> {
        ensure!(
            !a.closing() && a.can_activate() && a.can_leave_publication(),
            "Finish pending edits in {}. {}",
            a.client.record.manifest_path.display(),
            a.status
        );
        // A previous application can succeed before its guard synchronization
        // loses a race. Synchronize before capturing any new decisions.
        a.sync_guard();
        a.refresh();
        let revision = a.document_status().context("Owner unavailable")?;
        ensure!(Some(revision) == a.revision, "Project changed. Retry.");
        let state = a.state.as_ref().context("Project unavailable")?;
        let mut views: Vec<_> = a
            .documents
            .nav
            .order
            .iter()
            .copied()
            .filter(|v| !matches!(v, Other(..) | Free(_)) && scope.view(a, *v))
            .collect();
        let parent = !scope.saving() && views.contains(&Document(Tab::Pcb));
        if parent
            && a.documents.tabs.contains(&Tab::Stackup)
            && !views.contains(&Document(Tab::Stackup))
        {
            views.insert(0, Document(Tab::Stackup));
        }
        let stack_disk = scope.closes() || scope == Scope::Save || parent;
        let stack = a.stack_ui.editing() && (stack_disk || views.contains(&Document(Tab::Stackup)));
        let mut targets = if let Scope::Linked(_, id) = scope {
            vec![id]
        } else {
            views
                .iter()
                .filter_map(|v| match v {
                    Document(t) => a.document_id(*t),
                    _ => None,
                })
                .filter(|id| a.documents.dirty.contains(id))
                .collect()
        };
        if stack
            && parent
            && a.documents.dirty.contains(&state.output_job.id)
            && a.stack_changes_job()
        {
            targets.push(state.output_job.id);
        }
        let selected = if scope.closes() || matches!(scope, Scope::Save | Scope::BeforeCopy(_)) {
            a.documents.dirty.iter().copied().collect()
        } else {
            a.dependencies(targets, revision)?
        };
        let mut rows = vec![];
        let path = &a.client.record.manifest_path;
        for id in selected {
            let doc = state.manifest.documents.iter().find(|d| d.id == id);
            let label = doc
                .map_or_else(|| path.clone(), |d| path.with_file_name(&d.path))
                .display()
                .to_string();
            let kind = category(&label).into();
            let name = doc
                .filter(|_| a.documents.pending.get(&id) == Some(&true))
                .and_then(|d| d.path.rsplit_once('.'))
                .map(|(n, _)| n.into());
            rows.push(Choice {
                id,
                label,
                kind,
                owner: a.session(),
                save: true,
                name,
                draft: None,
            });
        }
        if stack {
            rows.push(Choice {
                id: state.pcb.id,
                label: path
                    .with_file_name(a.document_name(Tab::Stackup))
                    .display()
                    .to_string(),
                kind: if stack_disk {
                    "Stackup · transfer and save PCB and affected job"
                } else {
                    "Stackup · transfer to PCB only"
                }
                .into(),
                owner: a.session(),
                save: true,
                name: None,
                draft: Some(STACK),
            });
        }
        for i in 0..2 {
            if a.flow.dirty(i)
                && (scope.closes() || scope == Scope::Save || views.contains(&Constraint(i)))
            {
                rows.push(Choice {
                    id: if i == 0 {
                        state.manifest.id
                    } else {
                        state.pcb.id
                    },
                    kind: "Constraints".into(),
                    owner: a.session(),
                    label: format!("{} · {}", a.view_label(Constraint(i)), path.display()),
                    save: true,
                    name: None,
                    draft: Some(i),
                });
            }
        }
        rows.sort_by_key(|r| r.label.clone());
        let mut title = a.client.record.manifest_path.display().to_string();
        if a._host.is_none() {
            title.push_str(" · unchecked edits remain in the owning window");
        }
        Ok(Self {
            stack_disk,
            revision,
            title,
            views,
            rows,
            discard: vec![],
        })
    }
    fn validate(&self, a: &DesktopApp) -> Result<()> {
        if let Some(host) = &a._host {
            let save = self
                .rows
                .iter()
                .filter(|r| r.save && r.draft.is_none())
                .map(|r| r.id)
                .collect::<Vec<_>>();
            host.check_close(&save).map_err(anyhow::Error::msg)?;
        }
        // Project options can survive discarding every draft. The owner
        // renders that manifest without the abandoned additions.
        let root = a.state.as_ref().context("Missing project")?.manifest.id;
        let keep_settings = !a.documents.pending.is_empty()
            && self
                .rows
                .iter()
                .any(|r| r.id == root && r.draft.is_none() && r.save)
            && a.documents
                .pending
                .keys()
                .all(|id| self.rows.iter().any(|r| r.id == *id && !r.save));
        for decision in [true, false] {
            let ids: Vec<_> = self
                .rows
                .iter()
                .filter(|r| r.save == decision && r.draft.is_none())
                .map(|r| r.id)
                .collect();
            if ids.is_empty() {
                continue;
            }
            ensure!(
                ids.iter().all(|id| a.documents.dirty.contains(id)),
                "Selection changed. Review again."
            );
            let linked = a.dependencies(ids.clone(), self.revision)?;
            ensure!(
                linked.iter().all(|id| ids.contains(id)
                    || keep_settings
                        && (*id == root
                            || a.documents.pending.contains_key(id)
                            || a.documents.coupled_job == Some(*id))),
                "Save or discard linked documents, paired libraries, placements and new project membership together."
            );
        }
        ensure!(
            !self.rows.iter().any(|r| r.save
                && r.draft.is_some()
                && self.rows.iter().any(|d| !d.save && d.id == r.id)),
            "Save the associated document with its constraints"
        );
        Ok(())
    }
    fn prepare(&mut self, a: &mut DesktopApp) -> Result<()> {
        ensure!(
            a.document_status() == Some(self.revision),
            "Project changed. Review again."
        );
        let transfer = self.rows.iter().any(|r| r.draft == Some(STACK) && r.save);
        if transfer {
            let s = a.state.as_ref().context("Missing board")?;
            let mut ids = vec![s.pcb.id];
            if a.stack_changes_job() {
                ids.push(s.output_job.id)
            }
            if self.stack_disk {
                for id in ids {
                    if let Some(d) = self.rows.iter().find(|d| d.id == id && d.draft.is_none()) {
                        ensure!(
                            d.save,
                            "Save the PCB and affected job together with Stackup, or discard the draft."
                        );
                    } else if let Some(d) = s.manifest.documents.iter().find(|d| d.id == id) {
                        self.rows.push(Choice {
                            id,
                            label: a
                                .client
                                .record
                                .manifest_path
                                .with_file_name(&d.path)
                                .display()
                                .to_string(),
                            kind: category(&d.path).into(),
                            owner: a.session(),
                            save: true,
                            name: None,
                            draft: None,
                        });
                    }
                }
            }
            ensure!(
                Some(self.revision) == a.revision,
                "Project changed. Review again."
            );
            self.revision = a.publish_stack()?;
            self.rows.retain(|r| r.draft != Some(STACK));
        }
        self.discard.clear();
        let mut save = vec![];
        let mut names = BTreeMap::new();
        for row in self.rows.iter().filter(|r| r.draft.is_none()) {
            if row.save {
                save.push(row.id);
                if let Some(n) = &row.name {
                    names.insert(row.id, n.clone());
                }
            } else {
                self.discard.push(row.id);
            }
        }
        let pending =
            |id: &Id| a.documents.pending.contains_key(id) || a.documents.coupled_job == Some(*id);
        ensure!(
            !save.iter().any(pending) || !self.discard.iter().any(pending),
            "Save or discard all new documents together. No draft was discarded."
        );
        for row in self.rows.iter().filter(|r| r.save && r.draft.is_some()) {
            ensure!(
                !self.discard.contains(&row.id),
                "Save the associated document with its constraints"
            );
            self.revision = a.apply_requirement(row.draft.unwrap(), self.revision)?;
            if !save.contains(&row.id) {
                save.push(row.id);
            }
        }
        save.retain(|id| a.documents.dirty.contains(id));
        if !save.is_empty() {
            let r = a.client.request(Operation::PrepareClose {
                expected_revision: self.revision,
                save,
                discard: self.discard.clone(),
                names,
            })?;
            ensure!(
                r.error_code.is_none(),
                "{}",
                r.error_message.unwrap_or_default()
            );
            self.revision = r.project_revision;
            a.refresh();
            if let Some(s) = &a.state {
                for row in &mut self.rows {
                    if let Some(doc) = s.manifest.documents.iter().find(|d| d.id == row.id) {
                        row.label = a
                            .client
                            .record
                            .manifest_path
                            .with_file_name(&doc.path)
                            .display()
                            .to_string();
                    }
                }
            }
        }
        Ok(())
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn dependencies(
        &self,
        documents: Vec<Id>,
        revision: ProjectRevision,
    ) -> Result<Vec<Id>> {
        let r = self
            .client
            .request(Operation::SaveDependencies { documents })?;
        ensure!(
            r.project_revision == revision && r.error_code.is_none(),
            "Project changed. Review again."
        );
        Ok(serde_json::from_value(
            r.result.context("Dependencies unavailable")?,
        )?)
    }
    pub(in crate::desktop::ui) fn review_selection(
        &mut self,
        targets: Vec<EditorView>,
        save: bool,
    ) {
        self.group.targets = targets;
        self.group.close = Some(Scope::Selection(self.session(), save));
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn confirm_linked_save(&mut self) {
        let ctx = egui::Context::default();
        self.dispatch_group(&ctx);
        let mut review = self
            .group
            .review
            .take()
            .expect("Expected linked save confirmation");
        assert!(matches!(review.scope, Scope::Linked(..)));
        assert!(review.choices().count() > 1);
        self.resolve_review(&ctx, review);
        if let Some(r) = &self.group.review {
            panic!("{}", r.error);
        }
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn discard_review(&mut self, ctx: &egui::Context) {
        let mut r = self.group.review.take().unwrap();
        for row in r.choices() {
            row.save = false;
        }
        self.resolve_review(ctx, r);
    }
    pub(in crate::desktop::ui) fn begin_group_review(&mut self, ctx: &egui::Context, scope: Scope) {
        if self.group.review.is_some() {
            return;
        }
        // Sidecars are per project owner. Parking an editor preserves its draft.
        // Never route ordinary document saves or tab closes through this prompt.
        if scope.closes() {
            let ids = self
                .editors()
                .map(Self::session)
                .filter(|id| scope.includes(*id))
                .collect::<Vec<_>>();
            for id in ids {
                if !self.owner_mut(id).unwrap().simulation.confirm_leave() {
                    self.cancel_replacement();
                    return;
                }
            }
        }
        match Review::collect(self, scope) {
            Ok(mut review) => {
                let show = review
                    .choices()
                    .any(|r| scope != Scope::Save || r.name.is_some() || r.draft == Some(STACK));
                if show {
                    self.group.review = Some(review);
                    ctx.request_repaint();
                } else {
                    self.resolve_review(ctx, review);
                }
            }
            Err(e) => {
                self.cancel_replacement();
                self.open_feedback(format!("{e:#}"))
            }
        }
    }
    fn cancel_replacement(&mut self) {
        if self.group.replacement.take().is_some() {
            self.free.pending.clear();
            self.free.cancelled = true;
        }
    }
    fn resolve_review(&mut self, ctx: &egui::Context, mut review: Review) {
        if let Err(e) = review.apply(self, ctx) {
            let interactive = review.scope != Scope::Save
                || review
                    .owners
                    .iter()
                    .any(|o| o.stack_disk && o.views.contains(&Document(Tab::Stackup)))
                || review.choices().any(|r| r.name.is_some());
            let mut completed = vec![];
            let mut dirty = vec![];
            let loose = self.free.dirty_files();
            review.free.retain(|r| {
                if loose.iter().any(|(id, _)| *id == r.id) {
                    true
                } else {
                    completed.push(r.label.clone());
                    false
                }
            });
            dirty.extend(loose.into_iter().map(|(_, label)| label));
            if self.free.workspace.dirty(&self.ordered_paths()) {
                if let Some(p) = self.free.workspace.path() {
                    dirty.push(p.display().to_string());
                }
            } else {
                completed.extend(review.group.drain(..).map(|r| r.label));
            }
            let mut stale = false;
            for owner in &mut review.owners {
                let Some(app) = self.owner_mut(owner.revision.session_id) else {
                    stale = true;
                    continue;
                };
                app.refresh();
                stale |= app.revision != Some(owner.revision);
                owner.rows.retain(|r| {
                    if r.draft.map_or_else(
                        || app.documents.dirty.contains(&r.id),
                        |i| {
                            if i == STACK {
                                app.stack_ui.editing()
                            } else {
                                app.flow.dirty(i)
                            }
                        },
                    ) {
                        dirty.push(r.label.clone());
                        true
                    } else {
                        if r.save && r.draft.is_none() {
                            completed.push(r.label.clone());
                        }
                        false
                    }
                });
            }
            let mut msg = format!("{e:#}");
            if !completed.is_empty() {
                msg.push_str(&format!(
                    " Completed saves retained: {}.",
                    completed.join(", ")
                ));
            }
            if !dirty.is_empty() {
                msg.push_str(&format!(
                    " Still marked modified in the editor pending retry: {}.",
                    dirty.join(", ")
                ));
            }
            msg.push_str(" Retry after review.");
            if interactive && review.scope != Scope::Replace && !stale {
                review.error = msg;
                self.group.review = Some(review);
            } else if interactive
                && stale
                && review.scope != Scope::Replace
                && let Ok(mut next) = Review::collect(self, review.scope)
            {
                // A stale discard must never be replayed on a new generation.
                // Keep names and choices for unchanged owners only.
                let previous: HashMap<_, _> = review
                    .choices()
                    .map(|r| (r.key(), (r.save, r.name.clone())))
                    .collect();
                let changed: Vec<_> = next
                    .owners
                    .iter()
                    .filter(|owner| !review.owners.iter().any(|o| o.revision == owner.revision))
                    .map(|o| o.revision.session_id)
                    .collect();
                for r in next.choices() {
                    if let Some((save, name)) = previous.get(&r.key()) {
                        if !changed.contains(&r.owner) {
                            r.save = *save;
                        }
                        r.name.clone_from(name);
                    }
                }
                next.error = format!(
                    "Changes arrived during review. Confirm decisions again for changed projects. {msg}"
                );
                self.group.review = Some(next);
            } else {
                self.cancel_replacement();
                self.open_feedback(msg);
            }
        } else if !review.scope.closes() && !review.disconnected.is_empty() {
            self.open_feedback(format!("Skipped disconnected project views: {}. Close those projects and reopen to reconnect.",review.disconnected.iter().map(|(_,p)|p.as_str()).collect::<Vec<_>>().join(", ")));
        } else if let Scope::BeforeCopy(id) = review.scope {
            self.preview_copy(id, review.owners[0].revision);
        } else if review.scope.saving() {
            self.status = format!(
                "Saved {}",
                review
                    .choices()
                    .map(|r| r.label.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for a in self.group.parked.values_mut() {
                if a.status.contains("Save All") {
                    a.status.clone_from(&self.status);
                }
            }
            self.open_feedback(self.status.clone());
        }
        ctx.request_repaint();
    }
    pub(in crate::desktop::ui) fn group_dialog(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut r) = self.group.review.take() else {
            return false;
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            self.cancel_replacement();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return true;
        }
        match r.dialog(
            ctx,
            self.group
                .replacement
                .as_ref()
                .map(|next| next.saved.path.as_path()),
        ) {
            Some(true) => self.resolve_review(ctx, r),
            Some(false) => self.cancel_replacement(),
            None => self.group.review = Some(r),
        }
        true
    }
}

type Key = (Id, Id, Option<usize>);
#[derive(Default)]
struct Selection {
    kind: String,
    anchor: Option<Key>,
    keys: Vec<Key>,
}
impl Selection {
    fn select(&mut self, kind: &str, keys: &[Key], index: usize, ctrl: bool, shift: bool) {
        let key = keys[index];
        if self.kind != kind {
            if (ctrl || shift) && !self.keys.is_empty() {
                return;
            }
            self.kind = kind.into();
            self.keys.clear();
            self.anchor = None;
        }
        if shift && let Some(start) = keys.iter().position(|k| Some(*k) == self.anchor) {
            self.keys = keys[start.min(index)..=start.max(index)].to_vec();
        } else {
            if !ctrl {
                self.keys.clear();
            }
            if self.keys.contains(&key) {
                self.keys.retain(|k| *k != key);
            } else {
                self.keys.push(key);
            }
            self.anchor = Some(key);
        }
    }
}
fn category(path: &str) -> &'static str {
    use eda_format::native::*;
    match suffix(path) {
        Some(PROJECT) => "PCB Projects",
        Some(BOARD) => "PCB Documents",
        Some(SHEET) => "Schematic Documents",
        Some(SYMBOLS) => "Schematic Libraries",
        Some(FOOTPRINTS) => "PCB Libraries",
        Some(JOB) => "Output Job Files",
        Some(BOM) => "BOM Documents",
        Some(DRAWING) => "Draftsman Documents",
        _ => "Documents",
    }
}

fn columns(ui: &mut egui::Ui, path: Option<&str>, selected: bool, saving: bool) -> egui::Response {
    let width = (ui.available_width() - if saving { 8. } else { 124. }).max(76.);
    let compact = width < 330.;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, if compact { 40. } else { 24. }),
        if path.is_some() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let (name, folder) = if let Some(p) = path {
        let p = Path::new(p);
        (
            p.file_name().unwrap_or_default().to_string_lossy(),
            p.parent().unwrap_or(p).to_string_lossy(),
        )
    } else {
        ("Document Name".into(), "Document Path".into())
    };
    if selected || response.hovered() && path.is_some() {
        ui.painter().rect_filled(
            rect,
            2.,
            if selected {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().widgets.hovered.bg_fill
            },
        );
    }
    let (left, right) = if compact {
        rect.split_top_bottom_at_fraction(0.5)
    } else {
        rect.split_left_right_at_fraction(0.33)
    };
    for (cell, text) in [(left, name), (right, folder)] {
        let mut text = egui::RichText::new(text);
        if path.is_none() {
            text = text.strong();
        }
        if selected {
            text = text.color(ui.visuals().selection.stroke.color);
        }
        // The entire row must own pointer events, including over text.
        let galley = egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            cell.width() - 8.,
            egui::TextStyle::Body,
        );
        let origin = cell.left_center() + egui::vec2(4., -0.5 * galley.size().y);
        ui.painter()
            .galley(origin, galley, ui.visuals().text_color());
    }
    if let Some(path) = path {
        response.on_hover_text(path)
    } else {
        response
    }
}
impl Choice {
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        selection: &mut Selection,
        saving: bool,
        keys: &[Key],
        index: usize,
    ) -> Option<bool> {
        let mut decision = None;
        let stack = self.draft == Some(STACK);
        let yes = if stack { "Transfer" } else { "Save" };
        let no = if stack { "Discard" } else { "Don't Save" };
        let key = self.key();
        ui.push_id(key, |ui| {
            ui.horizontal(|ui| {
                let response =
                    columns(ui, Some(&self.label), selection.keys.contains(&key), saving);
                if !saving {
                    if response.clicked() {
                        let m = ui.input(|i| {
                            i.events
                                .iter()
                                .find_map(|e| match e {
                                    egui::Event::PointerButton {
                                        pressed: false,
                                        button: egui::PointerButton::Primary,
                                        modifiers,
                                        ..
                                    } => Some(*modifiers),
                                    _ => None,
                                })
                                .unwrap_or(i.modifiers)
                        });
                        selection.select(&self.kind, keys, index, m.ctrl, m.shift);
                    }
                    if response.secondary_clicked() && !selection.keys.contains(&key) {
                        selection.select(&self.kind, keys, index, false, false);
                    }
                    response.context_menu(|ui| {
                        for (name, value) in [(yes, true), (no, false)] {
                            if ui.button(name).clicked() {
                                decision = Some(value);
                                ui.close();
                            }
                        }
                    });
                    egui::ComboBox::from_id_salt("decision")
                        .selected_text(if self.save { yes } else { no })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.save, true, yes);
                            ui.selectable_value(&mut self.save, false, no);
                        });
                }
            });
            if self.save
                && let Some(name) = &mut self.name
            {
                ui.horizontal(|ui| {
                    ui.label("File name");
                    ui.add(
                        egui::TextEdit::singleline(name)
                            .desired_width((ui.available_width() - 90.).max(42.)),
                    );
                    if eda_format::native::suffix(&*name).is_none()
                        && let Some(ext) = Path::new(&self.label).extension()
                    {
                        ui.label(format!(".{}", ext.to_string_lossy()));
                    }
                });
            }
        });

        decision
    }
    fn key(&self) -> Key {
        (self.owner, self.id, self.draft)
    }
}
impl Review {
    fn rows(&mut self, ui: &mut egui::Ui, saving: bool) {
        let mut selection = std::mem::take(&mut self.selection);
        let mut categories: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in self.choices() {
            categories.entry(row.kind.clone()).or_default().push(row);
        }
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 310.).max(126.))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(ui.spacing().indent);
                    columns(ui, None, false, saving);
                    if !saving {
                        ui.strong("Decision");
                    }
                });
                for (kind, mut rows) in categories {
                    rows.sort_by(|a, b| a.label.cmp(&b.label));
                    let keys = rows.iter().map(|r| r.key()).collect::<Vec<_>>();
                    let mut decision = None;
                    egui::CollapsingHeader::new(format!("{} ({})", kind, rows.len()))
                        .id_salt(&kind)
                        .default_open(true)
                        .show(ui, |ui| {
                            for (index, row) in rows.iter_mut().enumerate() {
                                if let Some(value) =
                                    row.show(ui, &mut selection, saving, &keys, index)
                                {
                                    decision = Some(value);
                                }
                            }
                            if let Some(value) = decision {
                                for row in rows {
                                    if selection.keys.contains(&row.key()) {
                                        row.save = value;
                                    }
                                }
                            }
                        });
                }
            });
        self.selection = selection;
    }
    fn heading(&mut self, ui: &mut egui::Ui, opening: Option<&Path>, saving: bool) {
        ui.set_width((ui.ctx().content_rect().width() - 80.).clamp(260., 800.));
        if let Some(next) = opening {
            ui.label(format!("Opening {}", next.display()));
        }
        if self.choices().any(|r| r.draft == Some(STACK)) {
            ui.label(if saving{"Save transfers each Stackup and writes its PCB and affected job. Cancel keeps the drafts."}else{"Choose Transfer or Discard for each Stackup. Cancel keeps all drafts."});
        }
        let total = self.choices().count();
        let yes = self.choices().filter(|r| r.save).count();
        if saving {
            ui.heading(if self.choices().any(|r| r.name.is_some()) {
                "Save As"
            } else {
                "Confirm Save"
            });
        } else {
            ui.heading(format!(
                "Confirm Save ({yes}) · Don't Save ({})",
                total - yes
            ));
            ui.label("Use Ctrl or Shift to select rows of one type. Right-click to change them together.");
            for o in &self.owners {
                if o.title.contains("owning window") {
                    ui.strong(&o.title);
                }
            }
        }
        if !self.error.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("error")
                .max_height(68.)
                .show(ui, |ui| {
                    ui.colored_label(ui.visuals().error_fg_color, &self.error);
                });
        }
        if matches!(self.scope, Scope::BeforeCopy(_)) {
            ui.label("Save Project As requires saving these changes to the original. Cancelling the copy later keeps these saves.");
        }
        ui.label("Linked files outside the selection are included.");
        if self.choices().any(|r| r.name.is_some()) {
            ui.label("Save new files with libraries and project settings. To keep settings alone, discard all new files.");
        }
    }
    fn dialog(&mut self, ctx: &egui::Context, opening: Option<&Path>) -> Option<bool> {
        let mut result = None;
        let saving = self.scope.saving();
        let response = surface::dialog(ctx, "group close").show(ctx, |ui| {
            self.heading(ui, opening, saving);
            self.rows(ui, saving);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if !saving {
                    if ui.button("Save All").clicked() {
                        for row in self.choices() {
                            row.save = true;
                        }
                    }
                    if ui.button("Save None").clicked() {
                        for row in self.choices() {
                            row.save = false;
                        }
                    }
                }
                if ui.button(if saving { "Save" } else { "OK" }).clicked() {
                    result = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    result = Some(false);
                }
            });
        });
        if response.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            Some(false)
        } else {
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_format::project_io::{load_project, save_all};
    use eda_session::owner::SessionMode;
    fn pair() -> Result<(tempfile::TempDir, Box<DesktopApp>, Id)> {
        let root = tempfile::tempdir()?;
        let state = eda_engine::fixture::power_io();
        let open = |side: &str| -> Result<Box<DesktopApp>> {
            let path = root.path().join(side).join("Power/Power.edaproj");
            save_all(&path, &state)?;
            let h = Host::start(&path, SessionMode::Visible)?;
            Ok(Box::new(DesktopApp::new(
                Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
                Some(h),
            )))
        };
        let mut app = open("Left")?;
        let right = open("Right")?;
        let id = right.session();
        app.add_owner(right);
        Ok((root, app, id))
    }
    #[test]
    fn add_to_parked_project_respects_gesture_then_names_on_that_owner() -> Result<()> {
        let (root, mut app, _) = pair()?;
        let path = root.path().join("Blank/Blank.edaproj");
        let initial = eda_engine::fixture::project_only("Blank");
        save_all(&path, &initial)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let next = Box::new(DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        let blank = next.session();
        let original = app.session();
        let before = app.client.snapshot()?;
        app.add_owner(next);
        let ctx = egui::Context::default();
        app.dragging = true;
        app.owner_mut(blank).unwrap().group.add = Some(DocumentKind::Schematic);
        app.dispatch_group(&ctx);
        assert_eq!(app.session(), original);
        assert_eq!(app.group.parked[&blank].client.snapshot()?, initial);
        app.dragging = false;
        app.open_notice = None;
        app.owner_mut(blank).unwrap().group.add = Some(DocumentKind::Schematic);
        app.dispatch_group(&ctx);
        assert_eq!(app.session(), blank);
        assert_eq!(app.active_view(), Some(Document(Tab::Schematic)));
        assert!(app.unnamed(Tab::Schematic));
        app.run_snapshot(blank, Tab::Schematic, false);
        assert!(app.closing());
        assert_eq!(app.group.parked[&original].client.snapshot()?, before);
        assert!(app.group.parked[&original].documents.dirty.is_empty());
        assert_eq!(load_project(&path)?, initial);
        Ok(())
    }

    #[test]
    fn add_sheet_to_twin_selects_its_new_sheet() -> Result<()> {
        let (_root, mut app, right) = pair()?;
        let original = app.session();
        let before = app.client.snapshot()?;
        app.owner_mut(right).unwrap().group.add = Some(DocumentKind::Schematic);
        app.dispatch_group(&egui::Context::default());
        assert_eq!(app.session(), right);
        assert!(
            matches!(app.active_view(), Some(Document(Tab::Child(_)))),
            "{}",
            app.status
        );
        assert!(app.unnamed(app.tab));
        assert_eq!(app.group.parked[&original].client.snapshot()?, before);
        Ok(())
    }
    #[test]
    fn new_drawing_on_parked_twin_opens_on_that_owner() -> Result<()> {
        let (_root, mut app, right) = pair()?;
        let left = app.session();
        assert_ne!(left, right);
        app.owner_mut(right).unwrap().begin_draftsman();
        app.dispatch_group(&egui::Context::default());
        assert_eq!(app.session(), right);
        assert!(app.new_drawing.is_some());
        assert!(app.owner_mut(left).unwrap().new_drawing.is_none());
        Ok(())
    }
    #[test]
    fn stackup_picker_blocks_save_close_and_activation() -> Result<()> {
        let (_root, mut a, _) = pair()?;
        a.select_tab(Tab::Pcb);
        a.open_stack();
        a.stack_ui.change_thickness();
        let rev = a.revision;
        a.stack_ui.begin_picker();
        a.save_tab(Tab::Stackup);
        a.start_close(&egui::Context::default(), Tab::Stackup);
        a.select_tab(Tab::Pcb);
        assert_eq!(a.tab, Tab::Stackup);
        assert!(a.group.close.is_none() && a.stack_ui.deciding() && a.stack_ui.editing());
        assert_eq!(a.revision, rev);
        Ok(())
    }
    #[test]
    fn stackup_close_transfer_and_save_all_use_frozen_owners() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        let peer = a.owner_mut(b).unwrap();
        peer.select_tab(Tab::Pcb);
        peer.open_stack();
        peer.stack_ui.four();
        let path = peer.client.record.manifest_path.clone();
        let revision = peer.revision;
        peer.open_stack();
        assert_eq!(
            peer.documents
                .tabs
                .iter()
                .filter(|t| **t == Tab::Stackup)
                .count(),
            1
        );
        let r = Review::collect(&mut a, Scope::Project(b))?;
        assert_eq!(r.owners[0].rows.len(), 1);
        drop(r);
        let peer = a.owner_mut(b).unwrap();
        assert_eq!(peer.revision, revision);
        assert!(peer.stack_ui.editing());
        peer.group.targets = vec![Document(Tab::Stackup)];
        let mut r = Review::collect(&mut a, Scope::Selection(b, false))?;
        r.apply(&mut a, &ctx)?;
        let peer = a.owner_mut(b).unwrap();
        assert!(!peer.documents.tabs.contains(&Tab::Stackup));
        assert!(peer.documents.tabs.contains(&Tab::Pcb));
        assert_eq!(peer.state.as_ref().unwrap().pcb.board.layers().len(), 4);
        assert_eq!(load_project(&path)?.pcb.board.layers().len(), 2);
        assert_eq!(a.state.as_ref().unwrap().pcb.board.layers().len(), 2);
        let mut r = Review::collect(&mut a, Scope::Save)?;
        r.apply(&mut a, &ctx)?;
        assert_eq!(load_project(&path)?.pcb.board.layers().len(), 4);
        Ok(())
    }
    #[test]
    fn stackup_dirty_parent_cancel_stale_and_discard() -> Result<()> {
        let (_root, mut a, _) = pair()?;
        let ctx = egui::Context::default();
        a.select_tab(Tab::Pcb);
        a.open_stack();
        a.stack_ui.change_thickness();
        let scope = Scope::Selection(a.session(), false);
        a.group.targets = vec![Document(Tab::Pcb)];
        let mut review = Review::collect(&mut a, scope)?;
        assert!(review.owners[0].views.contains(&Document(Tab::Stackup)));
        assert!(a.execute_result(change(&a, "Changed")));
        assert!(review.apply(&mut a, &ctx).is_err());
        assert!(a.stack_ui.editing());
        let mut retry = Review::collect(&mut a, scope)?;
        assert!(retry.apply(&mut a, &ctx).is_err());
        assert!(a.stack_ui.editing());
        let mut retry = Review::collect(&mut a, scope)?;
        retry.choices().for_each(|r| r.save = false);
        retry.apply(&mut a, &ctx)?;
        assert!(!a.documents.tabs.contains(&Tab::Pcb));
        assert!(!a.documents.tabs.contains(&Tab::Stackup));
        Ok(())
    }
    #[test]
    fn stackup_retry_after_partial_job_publish_does_not_transfer_twice() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Retry.edaproj");
        let mut state = eda_engine::fixture::power_io();
        // Native manifest sections reopen in UUID order. Force PCB before job.
        for doc in &mut state.manifest.documents {
            if doc.id == state.pcb.id {
                doc.id = Id::from_u128(1);
                state.pcb.id = doc.id;
            }
            if doc.id == state.output_job.id {
                doc.id = Id::from_u128(u128::MAX);
                state.output_job.id = doc.id;
            }
        }
        state.manifest.documents.sort_by_key(|d| d.id);
        state.manifest.sync_display_order();
        let doc = state
            .manifest
            .documents
            .iter_mut()
            .find(|d| d.id == state.pcb.id)
            .unwrap();
        doc.path = format!("Boards/{}", doc.path);
        std::fs::create_dir(root.path().join("Boards"))?;
        save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut a = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        a.select_tab(Tab::Pcb);
        a.open_stack();
        a.stack_ui.four();
        let blocked = root.path().join(".eda/history");
        std::fs::write(&blocked, "block")?;
        let ctx = egui::Context::default();
        let r = Review::collect(&mut a, Scope::Save)?;
        a.resolve_review(&ctx, r);
        let mut retry = a.group.review.take().context("Expected job retry")?;
        assert!(!a.stack_ui.editing());
        assert!(retry.choices().all(|c| c.draft.is_none()));
        let items = eda_format::project_io::inspect_save_intent(&path)?.unwrap();
        assert_eq!(
            items.iter().map(|i| i.state).collect::<Vec<_>>(),
            ["target", "prior"]
        );
        let revision = a.revision;
        std::fs::remove_file(blocked)?;
        retry.apply(&mut a, &ctx)?;
        assert_eq!(a.revision, revision);
        assert_eq!(load_project(&path)?, a.client.snapshot()?);
        Ok(())
    }
    #[test]
    fn stackup_save_all_includes_new_job_change() -> Result<()> {
        let (_root, mut a, _) = pair()?;
        a.select_tab(Tab::Pcb);
        a.open_stack();
        a.stack_ui.four();
        let mut r = Review::collect(&mut a, Scope::Save)?;
        r.apply(&mut a, &egui::Context::default())?;
        let saved = load_project(&a.client.record.manifest_path)?;
        assert_eq!(saved.pcb.board.layers().len(), 4);
        assert!(
            saved
                .output_job
                .gerber_layers
                .contains(&Layer::Inner(1).gerber())
        );
        assert!(!a.stack_ui.editing());
        assert!(a.documents.dirty.is_empty());
        Ok(())
    }
    fn change(a: &DesktopApp, name: &str) -> Command {
        Command::SetNetLabel {
            label_id: a.state.as_ref().unwrap().schematic.labels[0].id,
            name: Some(name.into()),
            position: None,
        }
    }
    #[test]
    fn copied_ids_keep_history_and_client_edits_separate() -> Result<()> {
        let (root, mut a, b) = pair()?;
        let left = a.session();
        let sheet = Document(Tab::Schematic);
        let alias = root.path().join("alias.edaproj");
        let right = &a.group.parked[&b];
        assert_eq!(
            a.owner_suffix(right),
            Path::new("Right").join("Power").display().to_string()
        );
        std::fs::hard_link(&right.client.record.manifest_path, &alias)?;
        assert_eq!(a.already_open(&alias), Some(b));
        assert_eq!(a.group.focus, Some(b));
        assert_eq!(a.active_view(), Some(sheet));
        assert_eq!(a.documents.nav.order, vec![sheet, sheet.owned(b)]);
        let remote = Client::attach(&right.client.record.manifest_path)?;
        assert!(
            remote
                .execute(a.revision.unwrap(), change(right, "WRONG"))?
                .error_code
                .is_some()
        );
        assert!(
            remote
                .execute(right.revision.unwrap(), change(right, "RIGHT"))?
                .error_code
                .is_none()
        );
        assert!(a.execute_result(change(&a, "LEFT")));
        for i in 0..12 {
            let target = if i % 2 == 0 { b } else { left };
            assert!(a.activate(sheet.owned(target)));
            a.finish_activation();
            assert_eq!(a.session(), target);
            assert_eq!(a.documents.nav.order.len(), 2);
        }
        assert!(a.documents.nav.history.len() > 10);
        assert_eq!(a.client.snapshot()?.schematic.labels[0].name, "LEFT");
        assert_eq!(remote.snapshot()?.schematic.labels[0].name, "RIGHT");
        let ctx = egui::Context::default();
        let mut review = Review::collect(&mut a, Scope::Project(b))?;
        review.apply(&mut a, &ctx)?;
        assert_eq!(a.remove_closed().len(), 1);
        assert_eq!(a.documents.nav.history, vec![sheet]);
        assert!(!a.documents.dirty.is_empty());
        assert_eq!(
            load_project(&remote.record.manifest_path)?.schematic.labels[0].name,
            "RIGHT"
        );
        Ok(())
    }
    #[test]
    fn windows_mixed_cancel_then_selective_close_preserves_dirty_main() -> Result<()> {
        let (root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        let left = a.session();
        let path = a.client.record.manifest_path.clone();
        let right_path = a.group.parked[&b].client.record.manifest_path.clone();
        let original = load_project(&right_path)?.schematic.labels[0].name.clone();
        let loose_path = root.path().join("Loose.edasch");
        let free = a.free.dirty_window_fixture(&loose_path)?;
        let old = std::fs::read(&loose_path)?;
        a.select_tab(Tab::Pcb);
        let mut points = a.state.as_ref().unwrap().pcb.board.outline.clone();
        for p in &mut points {
            p.x += 10_000
        }
        assert!(
            a.execute_result(Command::SetBoardOutline {
                vertices: points.into_iter().map(coordinate).collect()
            }),
            "{}",
            a.status
        );
        let board = a.document_id(Tab::Pcb).unwrap();
        a.select_tab(Tab::Schematic);
        assert!(a.execute_result(change(&a, "SAVE")));
        let right = a.owner_mut(b).unwrap();
        assert!(right.execute_result(change(right, "DISCARD")));
        let sheet = Document(Tab::Schematic);
        let targets = vec![sheet.owned(left), sheet.owned(b), Free(free)];
        right.group.window_targets = targets.clone();
        a.group.window_targets = targets;
        a.sync_navigation();
        let before = a.documents.nav.order.clone();
        assert_eq!(before.len(), 4);
        a.begin_group_review(&ctx, Scope::Window);
        let review = a.group.review.as_mut().unwrap();
        assert_eq!(review.choices().count(), 3);
        for row in review.choices() {
            row.save = row.owner != b;
        }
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
                a.group_dialog(&ctx);
            },
        )
        .textures_delta
        .clear();
        assert!(a.group.review.is_none());
        assert_eq!(a.documents.nav.order, before);
        assert_eq!(a.active_view(), Some(sheet));
        assert_eq!(std::fs::read(&loose_path)?, old);
        assert!(a.free.has_dirty() && a.documents.dirty.contains(&board));
        let mut review = Review::collect(&mut a, Scope::Window)?;
        for row in review.choices() {
            row.save = row.owner != b;
        }
        review.apply(&mut a, &ctx)?;
        a.finish_activation();
        a.sync_navigation();
        assert_eq!(a.documents.nav.order.len(), 1);
        let owner = a.owner_mut(left).unwrap();
        assert_eq!(owner.documents.tabs, vec![Tab::Pcb]);
        assert!(owner.documents.dirty.contains(&board));
        assert!(a.free.views().next().is_none());
        assert_ne!(std::fs::read(&loose_path)?, old);
        assert_eq!(load_project(&path)?.schematic.labels[0].name, "SAVE");
        assert_eq!(
            load_project(&right_path)?.schematic.labels[0].name,
            original
        );
        Ok(())
    }
    #[test]
    fn windows_close_only_frozen_members_after_stale_and_write_failure() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let context = egui::Context::default();
        assert!(a.execute_result(change(&a, "KEEP")));
        a.select_tab(Tab::Pcb);
        let targets = vec![
            Document(Tab::Pcb).owned(a.session()),
            Document(Tab::Schematic).owned(b),
        ];
        a.group.window_targets = targets.clone();
        let right = a.owner_mut(b).unwrap();
        right.group.window_targets = targets;
        assert!(right.execute_result(change(right, "RIGHT")));
        let client = Client::attach(&right.client.record.manifest_path)?;
        let mut review = Review::collect(&mut a, Scope::Window)?;
        assert_eq!(review.choices().count(), 1);
        let right = &a.group.parked[&b];
        assert!(
            client
                .execute(right.revision.unwrap(), change(right, "LATE"))?
                .error_code
                .is_none()
        );
        assert!(review.apply(&mut a, &context).is_err());
        let intent = client
            .record
            .manifest_path
            .with_file_name(".eda")
            .join("save-all.intent");
        let mut retry = Review::collect(&mut a, Scope::Window)?;
        std::fs::write(&intent, "broken")?;
        assert!(retry.apply(&mut a, &context).is_err());
        assert_eq!(a.documents.nav.order.len(), 3);
        std::fs::remove_file(intent)?;
        Review::collect(&mut a, Scope::Window)?.apply(&mut a, &context)?;
        a.finish_activation();
        a.sync_navigation();
        assert_eq!(a.documents.nav.order.len(), 1);
        let left = a.editors().find(|o| o.session() != b).unwrap();
        assert_eq!(left.documents.tabs, vec![Tab::Schematic]);
        assert!(!left.documents.dirty.is_empty());
        assert_eq!(
            load_project(&client.record.manifest_path)?.schematic.labels[0].name,
            "LATE"
        );
        Ok(())
    }
    #[test]
    fn stale_failed_and_selective_document_closes() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        assert!(a.execute_result(change(&a, "LEFT")));
        let right = a.owner_mut(b).unwrap();
        assert!(right.execute_result(change(right, "RIGHT")));
        let remote = Client::attach(&right.client.record.manifest_path)?;
        let mut stale = Review::collect(&mut a, Scope::All)?;
        stale.choices().for_each(|r| r.save = false);
        let right = &a.group.parked[&b];
        assert!(
            remote
                .execute(right.revision.unwrap(), change(right, "LATE"))?
                .error_code
                .is_none()
        );
        assert!(stale.apply(&mut a, &ctx).is_err());
        let scope = Scope::Same("Schematic");
        let mut review = Review::collect(&mut a, scope)?;
        review.owners[0].rows[0].save = false;
        let intent = remote
            .record
            .manifest_path
            .with_file_name(".eda")
            .join("save-all.intent");
        std::fs::write(&intent, "broken")?;
        assert!(review.apply(&mut a, &ctx).is_err());
        assert_eq!(a.client.snapshot()?.schematic.labels[0].name, "LEFT");
        assert_eq!(a.documents.nav.order.len(), 2);
        std::fs::remove_file(intent)?;
        let mut review = Review::collect(&mut a, scope)?;
        review.owners[0].rows[0].save = false;
        review.apply(&mut a, &ctx)?;
        a.dispatch_group(&ctx);
        assert!(a.documents.nav.order.is_empty());
        assert_eq!(a.editors().count(), 2);
        assert!(a.editors().all(|a| a.documents.dirty.is_empty()));
        assert_ne!(a.client.snapshot()?.schematic.labels[0].name, "LEFT");
        assert_eq!(
            load_project(&remote.record.manifest_path)?.schematic.labels[0].name,
            "LATE"
        );
        Ok(())
    }

    #[test]
    fn first_save_and_discard_stay_with_their_session() -> Result<()> {
        let (root, mut a, _) = pair()?;
        let path = root.path().join("New/New.edaproj");
        let initial = eda_engine::fixture::project_only("New");
        save_all(&path, &initial)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let new = Box::new(DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        let id = new.session();
        a.add_owner(new);
        let ctx = egui::Context::default();
        for save in [false, true] {
            let app = a.owner_mut(id).unwrap();
            let r = app.client.request(Operation::AddDocument {
                kind: DocumentKind::Schematic,
                expected_revision: app.revision.unwrap(),
                name: None,
                page: None,
            })?;
            assert_eq!(r.error_message, None);
            app.refresh();
            app.select_tab(Tab::Schematic);
            let mut review = Review::collect(&mut a, Scope::Documents(Some(id)))?;
            for c in review.choices() {
                c.save = save;
                if c.name.is_some() {
                    c.name = Some("Custom".into());
                }
            }
            review.apply(&mut a, &ctx)?;
            a.dispatch_group(&ctx);
            assert!(a.group.parked[&id].documents.tabs.is_empty());
            assert_eq!(a.active_view(), Some(Document(Tab::Schematic)));
            assert_eq!(path.with_file_name("Custom.cfsch").exists(), save);
            assert_eq!(
                load_project(&path)?.manifest.has(DocumentKind::Schematic),
                save
            );
        }
        Ok(())
    }
    #[test]
    fn same_editor_close_must_review_all_first_save_drafts() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Bare.edaproj");
        let state = eda_engine::fixture::project_only("Bare");
        save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut a = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        for (kind, tab) in [
            (DocumentKind::Schematic, Tab::Schematic),
            (DocumentKind::Pcb, Tab::Pcb),
        ] {
            let r = a.client.request(Operation::AddDocument {
                kind,
                expected_revision: a.revision.unwrap(),
                name: None,
                page: None,
            })?;
            assert_eq!(r.error_message, None);
            a.refresh();
            a.select_tab(tab);
        }
        let ctx = egui::Context::default();
        let initial = a.client.snapshot()?;
        let mut review = Review::collect(&mut a, Scope::Same("Schematic"))?;
        assert!(review.choices().any(|c| c.id == initial.pcb.id));
        review
            .choices()
            .find(|c| c.id == initial.schematic.id)
            .unwrap()
            .save = false;
        assert!(review.apply(&mut a, &ctx).is_err());
        assert_eq!(a.client.snapshot()?, initial);
        assert_eq!(a.documents.tabs.len(), 2);
        assert!(
            a._host
                .as_ref()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .stage_pending_discard(&path, &[initial.schematic.id])
                .is_err()
        );
        assert_eq!(load_project(&path)?, state);
        Ok(())
    }
    #[test]
    fn parked_current_view_restores_panel_save_and_reports_failures() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        let right = a.owner_mut(b).unwrap();
        assert!(right.execute_result(change(right, "SHEET")));
        right.documents.focus = None;
        let intent = right
            .client
            .record
            .manifest_path
            .with_file_name(".eda")
            .join("save-all.intent");
        std::fs::write(&intent, "broken")?;
        right.save_tab(Tab::Schematic);
        let failure = right.status.clone();
        a.dispatch_group(&ctx);
        let notice = a.open_notice.take().unwrap();
        assert!(notice.contains("Right") && notice.contains(&failure));
        std::fs::remove_file(intent)?;
        assert!(a.activate(Document(Tab::Schematic).owned(b)));
        a.dispatch_group(&ctx);
        assert_eq!(a.documents.focus, Some(Tab::Schematic));
        a.save_focused();
        assert!(a.documents.dirty.is_empty());
        assert_eq!(
            load_project(&a.client.record.manifest_path)?
                .schematic
                .labels[0]
                .name,
            "SHEET"
        );
        Ok(())
    }
    #[test]
    fn disconnected_secondary_does_not_block_saved_owner_or_exit() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        let path = a.client.record.manifest_path.clone();
        assert!(a.execute_result(change(&a, "LIVE")));
        drop(a.owner_mut(b).unwrap()._host.take());
        a.begin_group_review(&ctx, Scope::Save);
        assert_eq!(load_project(&path)?.schematic.labels[0].name, "LIVE");
        assert!(a.open_notice.as_ref().unwrap().contains("disconnected"));
        a.begin_group_review(&ctx, Scope::Project(b));
        assert_eq!(a.remove_closed().len(), 1);
        assert!(!a.documents.project_closed);
        let (_other, mut second, _) = pair()?;
        drop(second._host.take());
        second.begin_group_review(&ctx, Scope::Exit);
        assert!(second.documents.exiting);
        assert!(second.editors().all(|a| a.documents.project_closed));
        Ok(())
    }
    #[test]
    fn right_click_keeps_member_popup_across_owner_change() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        for target in [b, a.session()] {
            let mut pos = egui::Pos2::ZERO;
            let mut opened = false;
            for step in 0..4 {
                let events = if step == 1 || step == 2 {
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Secondary,
                            pressed: step == 1,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                } else {
                    vec![]
                };
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let owner = a.owner_mut(target).unwrap();
                        if !owner.group.inactive {
                            ui.label("Project controls");
                        }
                        let r = owner.member_row(ui, Document(Tab::Schematic), "Sheet".into());
                        pos = r.rect.center();
                        opened = false;
                        membership::context(&r, |ui| {
                            opened = true;
                            owner.member_actions(ui, Document(Tab::Schematic));
                        });
                    },
                )
                .textures_delta
                .clear();
                a.dispatch_group(&ctx);
            }
            assert_eq!(a.session(), target);
            assert!(opened);
            egui::Popup::close_all(&ctx);
        }
        Ok(())
    }
    #[test]
    fn reopen_current_group_rereads_after_save_and_rolls_back_on_stale_disk() -> Result<()> {
        let (root, mut a, b) = pair()?;
        let paths = a.ordered_paths();
        let path = root.path().join("test.edagroup");
        a.free.workspace.saved = Some(saved::Saved::write(&path, &paths[..1], None)?);
        let ctx = egui::Context::default();
        assert!(a.execute_result(change(&a, "SAVE")));
        a.group.replacement = Some(saved::Replacement::prepare(&path, Some(&a), &a.free)?);
        a.begin_group_review(&ctx, Scope::Replace);
        assert_eq!(a.group.review.as_ref().unwrap().group.len(), 1);
        a.group.review = None;
        a.cancel_replacement();
        assert!(a.free.workspace.dirty(&paths));
        assert!(!a.documents.dirty.is_empty());
        let old = a.revision.unwrap();
        a.group.replacement = Some(saved::Replacement::prepare(&path, Some(&a), &a.free)?);
        Review::collect(&mut a, Scope::Replace)?.apply(&mut a, &ctx)?;
        let next = a.group.replacement.take().unwrap();
        assert!(a.documents.project_closed);
        let mut a = next.install(&mut a.free, &mut Default::default()).unwrap();
        assert_eq!(a.ordered_paths(), paths);
        assert_eq!(a.group.parked[&b].client.record.manifest_path, paths[1]);
        assert_eq!(load_project(&paths[0])?.schematic.labels[0].name, "SAVE");
        assert_eq!(a.client.snapshot()?.schematic.labels[0].name, "SAVE");
        assert!(
            a.client
                .execute(old, change(&a, "STALE"))?
                .error_code
                .is_some()
        );
        assert!(a.execute_result(change(&a, "DISCARD")));
        a.group.replacement = Some(saved::Replacement::prepare(&path, Some(&a), &a.free)?);
        let mut review = Review::collect(&mut a, Scope::Replace)?;
        review.choices().for_each(|r| r.save = false);
        review.apply(&mut a, &ctx)?;
        let next = a.group.replacement.take().unwrap();
        let mut a = next.install(&mut a.free, &mut Default::default()).unwrap();
        assert_eq!(a.client.snapshot()?.schematic.labels[0].name, "SAVE");
        assert!(a.execute_result(change(&a, "KEEP")));
        a.group.replacement = Some(saved::Replacement::prepare(&path, Some(&a), &a.free)?);
        let mut review = Review::collect(&mut a, Scope::Replace)?;
        review.choices().for_each(|r| r.save = false);
        std::fs::write(&path, b"invalid")?;
        assert!(review.apply(&mut a, &ctx).is_err());
        assert!(!a.documents.project_closed);
        assert_eq!(a.client.snapshot()?.schematic.labels[0].name, "KEEP");
        Ok(())
    }
    #[test]
    fn external_disk_replacement_invalidates_preflight_before_discard() -> Result<()> {
        let (root, mut app, _) = pair()?;
        let foreign = root.path().join("External/project.edaproj");
        let mut state = eda_engine::fixture::power_io();
        save_all(&foreign, &state)?;
        let _host = Host::start(&foreign, SessionMode::Visible)?;
        let group = root.path().join("external.edagroup");
        saved::Saved::write(&group, &[foreign.canonicalize()?], None)?;
        assert!(app.execute_result(change(&app, "KEEP")));
        app.group.replacement = Some(saved::Replacement::prepare(&group, Some(&app), &app.free)?);
        let mut review = Review::collect(&mut app, Scope::Replace)?;
        review.choices().for_each(|r| r.save = false);
        let path = foreign.parent().unwrap().join(
            &state
                .manifest
                .documents
                .iter()
                .find(|d| d.id == state.schematic.id)
                .unwrap()
                .path,
        );
        state.schematic.labels[0].name = "CHANGED".into();
        let other = root.path().join("Other/project.edaproj");
        save_all(&other, &state)?;
        std::fs::rename(other.with_file_name(path.file_name().unwrap()), &path)?;
        assert!(
            review
                .apply(&mut app, &egui::Context::default())
                .unwrap_err()
                .to_string()
                .contains("changed on disk")
        );
        assert!(!app.documents.project_closed);
        assert_eq!(app.client.snapshot()?.schematic.labels[0].name, "KEEP");
        assert!(saved::Replacement::prepare(&group, Some(&app), &app.free).is_err());
        Ok(())
    }
    #[test]
    fn category_discard_stages_pair_and_placement_without_closing_peer_views() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let initial = a.client.snapshot()?;
        let other = a.owner_mut(b).unwrap();
        assert!(other.execute_result(change(other, "RIGHT")));
        let part = eda_engine::library::authoring::blank();
        assert!(
            a.execute_result(Command::SaveCustomPart {
                part: Box::new(part.clone()),
                previous: None
            }),
            "{}",
            a.status
        );
        assert!(
            a.execute_result(Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: None,
                sheet_id: initial.schematic.sheets[0].id,
                symbol_id: part.symbol.id,
                position: eda_engine::Coordinate {
                    x: "30".into(),
                    y: "30".into(),
                    unit: eda_model::Unit::Millimeter
                },
                rotation: 0,
                designator: "U999".into(),
                value: "Custom".into(),
            }),
            "{}",
            a.status
        );
        a.select_tab(Tab::Symbols);
        a.sync_navigation();
        let ctx = egui::Context::default();
        a.review_selection(vec![Document(Tab::Symbols)], false);
        a.dispatch_group(&ctx);
        let mut review = a.group.review.take().unwrap();
        assert_eq!(review.owners.len(), 1);
        assert_eq!(review.choices().count(), 3);
        review
            .choices()
            .find(|r| r.id == initial.symbols.id)
            .unwrap()
            .save = false;
        assert!(review.apply(&mut a, &ctx).is_err());
        assert_eq!(load_project(&a.client.record.manifest_path)?, initial);
        review.choices().for_each(|r| r.save = false);
        review.apply(&mut a, &ctx)?;
        assert!(a.documents.tabs.contains(&Tab::Schematic));
        assert!(!a.documents.tabs.contains(&Tab::Symbols));
        assert!(a.documents.dirty.is_empty());
        assert!(!a.group.parked[&b].documents.dirty.is_empty());
        assert_eq!(
            a.client.snapshot()?.symbols.symbols,
            initial.symbols.symbols
        );
        assert_eq!(
            a.client.snapshot()?.schematic.components,
            initial.schematic.components
        );
        Ok(())
    }

    #[test]
    fn selection_preserves_owner_and_rejects_cross_type_ranges() {
        let doc = Id::new_v4();
        let keys = (0..4)
            .map(|_| (Id::new_v4(), doc, None))
            .collect::<Vec<_>>();
        let mut s = Selection::default();
        s.select("PCB", &keys, 0, false, false);
        s.select("PCB", &keys, 3, true, false);
        assert_eq!(s.keys, [keys[0], keys[3]]);
        s.select("Other", &keys, 1, false, true);
        assert_eq!(s.keys, [keys[0], keys[3]]);
        s.select("PCB", &keys, 1, false, true);
        assert_eq!(s.keys, keys[1..]);
    }
    #[test]
    fn late_edit_requires_new_consent_and_failed_save_keeps_peer_decision() -> Result<()> {
        let (_root, mut a, b) = pair()?;
        let ctx = egui::Context::default();
        assert!(a.execute_result(change(&a, "LEFT")));
        let right = a.owner_mut(b).unwrap();
        assert!(right.execute_result(change(right, "RIGHT")));
        let mut review = Review::collect(&mut a, Scope::Documents(None))?;
        review.choices().for_each(|r| r.save = false);
        let right = a.owner_mut(b).unwrap();
        assert!(right.execute_result(change(right, "LATE")));
        let intent = right
            .client
            .record
            .manifest_path
            .with_file_name(".eda/save-all.intent");
        a.resolve_review(&ctx, review);
        let mut review = a.group.review.take().unwrap();
        assert!(review.choices().all(|r| r.save == (r.owner == b)));
        std::fs::write(&intent, "broken")?;
        a.resolve_review(&ctx, review);
        let mut retry = a.group.review.take().unwrap();
        assert!(retry.error.contains("Still marked modified"));
        assert!(retry.choices().all(|r| r.save == (r.owner == b)));
        assert_eq!(a.client.snapshot()?.schematic.labels[0].name, "LEFT");
        std::fs::remove_file(intent)?;
        retry.apply(&mut a, &ctx)?;
        assert!(a.editors().all(|a| a.documents.tabs.is_empty()));
        assert_eq!(
            load_project(&a.group.parked[&b].client.record.manifest_path)?
                .schematic
                .labels[0]
                .name,
            "LATE"
        );
        Ok(())
    }
    #[test]
    fn selection_retry_after_partial_publish_checks_the_prior_fingerprint() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Retry.edaproj");
        let mut state = eda_engine::fixture::power_io();
        let doc = state
            .manifest
            .documents
            .iter_mut()
            .find(|d| d.id == state.schematic.id)
            .unwrap();
        doc.path = format!("Sheets/{}", doc.path);
        std::fs::create_dir(root.path().join("Sheets"))?;
        save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut a = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        assert!(a.execute_result(change(&a, "RETRY")));
        assert!(a.execute_result(Command::SetProjectParameters {
            parameters: vec![eda_model::parameters::Parameter {
                name: "Author".into(),
                value: "After".into()
            }]
        }));
        let blocked = root.path().join(".eda/history");
        std::fs::write(&blocked, "block")?;
        let ctx = egui::Context::default();
        a.begin_group_review(&ctx, Scope::Save);
        let items = eda_format::project_io::inspect_save_intent(&path)?.unwrap();
        assert_eq!(
            items.iter().map(|i| i.state).collect::<Vec<_>>(),
            ["target", "prior"]
        );
        let message = a.open_notice.as_ref().unwrap();
        let (disk, pending) = message
            .split_once("Still marked modified in the editor pending retry: ")
            .unwrap();
        // Native display paths may use backslashes for nested documents.
        let disk = disk.replace('\\', "/");
        let pending = pending.replace('\\', "/");
        assert!(disk.contains(&format!("{} (saved)", items[0].path)));
        assert!(disk.contains(&format!("{} (unsaved)", items[1].path)));
        assert!(items.iter().all(|item| pending.contains(&item.path)));
        assert!(!message.contains("Completed saves retained"));
        assert!(!message.contains("Remaining unsaved"));
        assert_eq!(a.documents.dirty.len(), 2);
        let reviewed = a.revision.unwrap();
        let before = a.client.snapshot()?;
        let journal = path.with_file_name(".eda/save-all.intent");
        let original = std::fs::read(&journal)?;
        for bytes in [&original[..], b"malformed", &original[..]] {
            std::fs::write(&journal, bytes)?;
            for scope in [
                Scope::Exit,
                Scope::Documents(None),
                Scope::Project(a.session()),
            ] {
                let mut review = Review::collect(&mut a, scope)?;
                review.choices().for_each(|r| r.save = false);
                assert!(review.apply(&mut a, &ctx).is_err());
                assert!(!a.documents.exiting && !a.documents.project_closed);
                assert_eq!(a.client.snapshot()?, before);
                assert_eq!(a.document_status(), Some(reviewed));
                // Reproduce an interrupted attached save *after* preflight.
                review.owners[0].discard = vec![state.schematic.id];
                assert!(review.commit_discards(&a).is_err());
                assert!(!a._host.as_ref().unwrap().retire(reviewed));
            }
        }
        std::fs::remove_file(blocked)?;
        a.begin_group_review(&ctx, Scope::Save);
        assert!(a.documents.dirty.is_empty(), "{}", a.status);
        assert_eq!(load_project(&path)?, a.client.snapshot()?);
        Ok(())
    }

    #[test]
    fn dialog_selects_over_name_and_path_and_opens_bulk_menu() -> Result<()> {
        let (_root, mut app, b) = pair()?;
        assert!(app.execute_result(change(&app, "LEFT")));
        let right = app.owner_mut(b).unwrap();
        assert!(right.execute_result(change(right, "RIGHT")));
        let mut review = Review::collect(&mut app, Scope::All)?;
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| s.animation_time = 0.);
        let frame = |review: &mut Review, events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |_| {
                    review.dialog(&ctx, None);
                },
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|shape| {
                    if let egui::Shape::Text(t) = shape.shape {
                        Some((t.galley.text().to_string(), t.pos + egui::vec2(7., 6.)))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        for _ in 0..3 {
            frame(&mut review, vec![]);
        }
        let labels = frame(&mut review, vec![]);
        let name = labels
            .iter()
            .find(|(s, _)| eda_format::native::SHEET.accepts(s))
            .unwrap()
            .1;
        let path = labels
            .iter()
            .find(|(s, _)| s.contains("Right") && s.ends_with("Power"))
            .unwrap()
            .1;
        let click = |review: &mut Review, pos, button, modifiers| {
            for pressed in [true, false] {
                frame(
                    review,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers,
                        },
                    ],
                );
            }
        };
        click(
            &mut review,
            name,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        assert_eq!(review.selection.keys.len(), 1);
        click(
            &mut review,
            path,
            egui::PointerButton::Primary,
            egui::Modifiers::SHIFT,
        );
        assert_eq!(review.selection.keys.len(), 2);
        click(
            &mut review,
            path,
            egui::PointerButton::Secondary,
            egui::Modifiers::NONE,
        );
        let labels = frame(&mut review, vec![]);
        let discard = labels.iter().find(|(s, _)| s == "Don't Save").unwrap().1;
        click(
            &mut review,
            discard,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        assert!(review.choices().all(|r| !r.save));
        Ok(())
    }

    #[test]
    fn constraint_application_cannot_adopt_an_attached_revision() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Constraints.edaproj");
        let mut state = eda_engine::fixture::power_io();
        state.manifest.set_workflow(true);
        save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        assert!(app.execute_result(change(&app, "FIRST")));
        app.draft_board_rule();
        let mut review = Review::collect(&mut app, Scope::Exit)?;
        review.choices().for_each(|r| r.save = r.draft.is_some());
        let reviewed = review.owners[0].revision;
        let agent = Client::attach(&path)?;
        let result = agent.execute(reviewed, change(&app, "LATE"))?;
        assert_eq!(result.error_message, None);
        assert!(app.apply_requirement(1, reviewed).is_err());
        let status = app.client.request(Operation::GuardReviewedRequirements {
            expected_revision: reviewed,
            drafts: [false; 2],
        })?;
        assert_eq!(status.error_code.as_deref(), Some("StaleRevision"));
        assert!(app.flow.dirty(1));
        assert_eq!(app.client.snapshot()?.schematic.labels[0].name, "LATE");
        assert!(review.apply(&mut app, &egui::Context::default()).is_err());
        assert!(!app.documents.exiting);
        let mut retry = Review::collect(&mut app, Scope::Exit)?;
        retry.apply(&mut app, &egui::Context::default())?;
        let saved = load_project(&path)?;
        assert_eq!(saved.schematic.labels[0].name, "LATE");
        assert_eq!(saved.pcb.board.routing.rules.last().unwrap().name, "Board");
        Ok(())
    }

    #[test]
    fn fresh_review_saves_applied_rule_and_edit_arriving_before_refresh() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Late.edaproj");
        let mut state = eda_engine::fixture::power_io();
        state.manifest.set_workflow(true);
        save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        assert!(app.execute_result(change(&app, "FIRST")));
        app.draft_board_rule();
        let mut review = Review::collect(&mut app, Scope::Exit)?;
        review
            .choices()
            .for_each(|row| row.save = row.draft.is_some());
        app.flow.after_apply = Some(|client, revision| {
            let agent = Client::attach(&client.record.manifest_path).unwrap();
            let result = agent
                .execute(
                    revision,
                    Command::SetNetLabel {
                        label_id: agent.snapshot().unwrap().schematic.labels[0].id,
                        name: Some("LATE".into()),
                        position: None,
                    },
                )
                .unwrap();
            assert_eq!(result.error_message, None);
        });
        let ctx = egui::Context::default();
        app.resolve_review(&ctx, review);
        assert!(!app.documents.project_closed && !app.documents.exiting);
        assert!(!app.flow.dirty(1));
        assert_eq!(load_project(&path)?, state);
        let mut retry = app.group.review.take().unwrap();
        assert!(
            retry
                .error
                .contains("Project changed after applying constraints")
        );
        assert!(!retry.error.contains("Completed saves retained"));
        assert!(retry.choices().all(|r| r.save && r.draft.is_none()));
        assert!(retry.choices().any(|r| r.id == state.pcb.id));
        assert!(retry.choices().any(|r| r.id == state.schematic.id));
        retry.apply(&mut app, &ctx)?;
        let saved = load_project(&path)?;
        assert_eq!(saved.schematic.labels[0].name, "LATE");
        assert_eq!(saved.pcb.board.routing.rules.last().unwrap().name, "Board");
        Ok(())
    }
}
