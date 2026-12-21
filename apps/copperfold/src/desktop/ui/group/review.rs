use super::*;
#[derive(Clone, Copy, PartialEq)]
pub(in crate::desktop::ui) enum Scope {
    Save,
    Exit,
    Replace,
    All,
    Project(Id),
    Documents(Option<Id>),
    Same(&'static str),
}
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
impl Scope {
    fn includes(self, id: Id) -> bool {
        match self {
            Self::Project(x) | Self::Documents(Some(x)) => id == x,
            _ => true,
        }
    }
    fn closes(self) -> bool {
        matches!(
            self,
            Self::Project(_) | Self::Exit | Self::All | Self::Replace
        )
    }
    fn view(self, app: &DesktopApp, v: EditorView) -> bool {
        match self {
            Self::Same(kind) => app.editor_kind(v) == kind,
            Self::Replace | Self::Documents(Some(_)) | Self::Project(_) => !matches!(v, Free(_)),
            _ => true,
        }
    }
}
struct Choice {
    id: Id,
    label: String,
    save: bool,
    name: Option<String>,
    draft: Option<usize>,
}
struct Owner {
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
}
impl Review {
    fn collect(a: &mut DesktopApp, scope: Scope) -> Result<Self> {
        let files: Vec<_> = a
            .free
            .views()
            .filter(|v| scope.view(a, *v))
            .filter_map(|v| if let Free(id) = v { Some(id) } else { None })
            .collect();
        let free = a
            .free
            .dirty_files()
            .into_iter()
            .filter(|(id, _)| files.contains(id))
            .map(|(id, label)| Choice {
                id,
                label,
                save: true,
                name: None,
                draft: None,
            })
            .collect();
        let mut owners = vec![];
        let mut disconnected = vec![];
        let sessions = a
            .editors()
            .map(DesktopApp::session)
            .filter(|id| scope.includes(*id))
            .collect::<Vec<_>>();
        for id in sessions {
            let app = a.owner_mut(id).unwrap();
            if app._host.is_none() && app.document_status().is_none() {
                // A detached secondary owns no model. Closing its view must
                // never retire a replacement owner or discard a local draft.
                if scope.closes() {
                    ensure!(
                        !app.closing()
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
        let mut group = vec![];
        if (last
            || matches!(
                scope,
                Scope::All | Scope::Exit | Scope::Replace | Scope::Save
            ))
            && a.free.workspace.dirty(&a.ordered_paths())
        {
            group.push(Choice {
                id: Id::nil(),
                label: format!(
                    "Membership · {}",
                    a.free.workspace.path().unwrap().display()
                ),
                save: true,
                name: None,
                draft: None,
            });
        }
        Ok(Self {
            group,
            scope,
            owners,
            disconnected,
            free,
            files,
        })
    }
    fn choices(&mut self) -> impl Iterator<Item = &mut Choice> {
        self.owners
            .iter_mut()
            .flat_map(|a| &mut a.rows)
            .chain(&mut self.free)
            .chain(&mut self.group)
    }
    fn apply(&mut self, a: &mut DesktopApp, ctx: &egui::Context) -> Result<()> {
        for owner in &self.owners {
            let app = a
                .owner_mut(owner.revision.session_id)
                .context("Project closed")?;
            ensure!(
                app.document_status() == Some(owner.revision),
                "{} changed. Review again.",
                owner.title
            );
        }
        if let Some(next) = &a.group.replacement {
            next.check(Some(a))?;
        }
        let saving_group = self.group.iter().any(|c| c.save);
        if saving_group {
            a.free.workspace.publish(&a.ordered_paths(), false)?;
            a.free.workspace.message.clear();
        }
        for row in &self.free {
            if row.save {
                ensure!(
                    a.free.execute(row.id, free::Action::Save),
                    "Save cancelled or failed for {}",
                    row.label
                );
            }
        }
        for owner in &mut self.owners {
            let app = a.owner_mut(owner.revision.session_id).unwrap();
            owner.prepare(app).with_context(|| owner.title.clone())?;
        }
        if self.scope == Scope::Save || self.scope.closes() {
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
                                && app.documents.pending.contains_key(id)
                                && owner
                                    .discard
                                    .iter()
                                    .any(|id| app.documents.pending.contains_key(id)))),
                    "Unreviewed changes remain in {}. Review again.",
                    owner.title
                );
            }
        }
        if self.scope == Scope::Save {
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
        a.refresh();
        let revision = a.document_status().context("Owner unavailable")?;
        ensure!(Some(revision) == a.revision, "Project changed. Retry.");
        let state = a.state.as_ref().context("Project unavailable")?;
        let views: Vec<_> = a
            .documents
            .nav
            .order
            .iter()
            .copied()
            .filter(|v| !matches!(v, Other(..) | Free(_)) && scope.view(a, *v))
            .collect();
        // First-save drafts share one publication and discard boundary,
        // even if the initiating editor kind matches only one of them.
        let in_scope = |id| {
            views
                .iter()
                .any(|v| matches!(v,Document(t) if a.document_id(*t)==Some(id)))
        };
        let pending =
            |id| a.documents.pending.contains_key(&id) || a.documents.coupled_job == Some(id);
        let include_pending = a
            .documents
            .dirty
            .iter()
            .any(|&id| pending(id) && in_scope(id));
        let mut rows = vec![];
        for &id in &a.documents.dirty {
            if !scope.closes()
                && scope != Scope::Save
                && !in_scope(id)
                && !(include_pending && (pending(id) || id == state.manifest.id))
            {
                continue;
            }
            let doc = state.manifest.documents.iter().find(|d| d.id == id);
            if a.documents.pending.contains_key(&id)
                && doc.is_some_and(|d| {
                    matches!(
                        d.kind,
                        DocumentKind::SymbolLibrary | DocumentKind::FootprintLibrary
                    )
                })
            {
                continue;
            }
            let label = doc.map_or_else(
                || "Project settings".into(),
                |d| format!("{:?} · {}", d.kind, d.path),
            );
            let name = doc
                .filter(|_| a.documents.pending.get(&id) == Some(&true))
                .and_then(|d| d.path.rsplit_once('.'))
                .map(|(n, _)| n.into());
            rows.push(Choice {
                id,
                label,
                save: true,
                name,
                draft: None,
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
                    label: a.view_label(Constraint(i)),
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
            revision,
            title,
            views,
            rows,
            discard: vec![],
        })
    }
    fn prepare(&mut self, a: &mut DesktopApp) -> Result<()> {
        ensure!(
            a.document_status() == Some(self.revision),
            "Project changed. Review again."
        );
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
            ensure!(
                a.save_requirement(row.draft.unwrap()),
                "Cannot save constraints. {}",
                a.status
            );
            self.revision = a.revision.context("Project unavailable")?;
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
        }
        Ok(())
    }
}
impl DesktopApp {
    #[cfg(test)]
    pub(in crate::desktop::ui) fn discard_review(&mut self, ctx: &egui::Context) {
        let mut r = self.group.review.take().unwrap();
        for row in r.choices() {
            row.save = false;
        }
        self.resolve_review(ctx, r);
    }
    pub(in crate::desktop::ui) fn begin_group_review(&mut self, ctx: &egui::Context, scope: Scope) {
        match Review::collect(self, scope) {
            Ok(mut review) => {
                let show = review
                    .choices()
                    .any(|r| scope != Scope::Save || r.name.is_some());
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
            self.cancel_replacement();
            if review.scope == Scope::Replace {
                self.free.pending.clear();
                self.free.cancelled = true;
            }
            let mut dirty = vec![];
            if self.free.workspace.dirty(&self.ordered_paths()) {
                dirty.push("Project group".into());
            }
            self.refresh();
            for a in self.group.parked.values_mut() {
                a.refresh();
            }
            for a in self.editors() {
                if !a.documents.dirty.is_empty() || a.flow.pending().is_some() {
                    dirty.push(a.client.record.manifest_path.display().to_string());
                }
            }
            dirty.extend(self.free.dirty_files().into_iter().map(|(_, name)| name));
            self.open_feedback(format!(
                "{e:#}. Completed saves retained. Remaining unsaved: {}. Retry after review.",
                dirty.join(", ")
            ));
        } else if !review.scope.closes() && !review.disconnected.is_empty() {
            self.open_feedback(format!("Skipped disconnected project views: {}. Close those projects and reopen to reconnect.",review.disconnected.iter().map(|(_,p)|p.as_str()).collect::<Vec<_>>().join(", ")));
        } else if review.scope == Scope::Save {
            self.status = "Saved all modified documents".into();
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
        let mut cancel = false;
        let mut apply = false;
        let saving = r.scope == Scope::Save;
        let response=surface::dialog(ctx,"group close").show(ctx,|ui|{
        ui.set_width((ctx.content_rect().width()-80.).clamp(260.,620.));
        if let Some(next)=&self.group.replacement{ui.label(format!("Opening {}",next.saved.path.display()));}
        ui.heading(if saving{"Save As"}else{"Confirm Save for Modified Documents"});
        if !saving {
            ui.label("Save checked items. Unchecked changes will be discarded. New documents and their libraries are grouped with project settings.");
            ui.horizontal(|ui|{
                if ui.button("Save All").clicked(){for row in r.choices(){row.save=true;}}
                if ui.button("Don't Save All").clicked(){for row in r.choices(){row.save=false;}}
            });
        }
        egui::ScrollArea::vertical().max_height((ctx.content_rect().height()-250.).max(120.)).show(ui,|ui|{
            for (title,rows) in r.owners.iter_mut().map(|o|(o.title.as_str(),&mut o.rows)).chain([("Free Documents",&mut r.free),("Project Group",&mut r.group)]){
                if !rows.is_empty(){ui.strong(title);}
                for row in rows{
                    if saving{ui.label(&row.label);}else{ui.checkbox(&mut row.save,&row.label);}
                    if row.save && let Some(name)=&mut row.name{ui.horizontal(|ui|{ui.label("File name");ui.text_edit_singleline(name);});}
                }
            }
        });
        ui.horizontal(|ui|{
            apply=ui.button(if saving{"Save"}else{"OK"}).clicked();
            cancel=ui.button("Cancel").clicked();
        });
    });
        if apply {
            self.resolve_review(ctx, r);
        } else if !cancel && !response.should_close() {
            self.group.review = Some(r);
        } else {
            self.cancel_replacement();
        }
        true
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
            assert_eq!(path.with_file_name("Custom.edasch").exists(), save);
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
}
