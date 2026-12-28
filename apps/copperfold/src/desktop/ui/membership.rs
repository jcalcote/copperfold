use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::commands::attachments::{self, Addition, Change, Removal};
use std::path::Path;

#[derive(Default)]
pub(super) struct Panel {
    pub(super) activated_design: bool,
    review: Option<Review>,
    pub free_drop: Option<Id>,
    drop: Option<Drag>,
    return_to: Option<DropOrigin>,
    pub attachment: Option<Id>,
    rows: Vec<Row>,
    previous: Vec<Id>,
    pub selected: HashSet<Id>,
    anchor: Option<Id>,
    focus: Option<egui::Id>,
    group: Option<egui::Id>,
    pub sheet_parent: Option<egui::Id>,
    reveal: bool,
    viewers: Vec<std::sync::mpsc::Receiver<String>>,
}
struct DropOrigin {
    owner: Id,
    travel: navigation::Travel,
    free_active: Option<Id>,
    free_focus: Option<Id>,
    project_focus: Option<Id>,
    workspace_focus: bool,
}
#[derive(Clone, Copy)]
struct Row {
    widget: egui::Id,
    disclosure: Option<egui::Id>,
    group: Option<egui::Id>,
    member: Option<(Id, Option<EditorView>)>,
}
impl Panel {
    pub(super) fn sheet_disclosure(&mut self, id: egui::Id) {
        if let Some(row) = self.rows.last_mut() {
            row.disclosure = Some(id);
        }
    }
}
struct Review {
    transfer: Option<Transfer>,
    revision: ProjectRevision,
    change: Change,
    notes: Option<Result<Vec<String>>>,
    error: String,
}
#[derive(Clone, Copy)]
struct Drag(Id, egui::Id, ProjectRevision);

fn file_kind(path: &Path) -> String {
    attachments::kind(path).map_or_else(|| "Attachment".into(), |k| format!("{k:?}"))
}
impl Panel {
    pub(super) fn set_focus(&mut self, on: bool) {
        if on {
            self.focus = self
                .focus
                .filter(|id| self.rows.iter().any(|r| r.widget == *id))
                .or_else(|| self.rows.first().map(|r| r.widget));
            self.reveal = true;
        } else {
            self.focus = None
        }
    }

    fn launch(&mut self, path: &Path) -> Result<()> {
        let program = if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(program)
            .arg(path)
            .spawn()
            .with_context(|| format!("No viewer available ({program})"))?;
        let name = path.display().to_string();
        let (send, recv) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Err(error) = child.wait().map_err(|e| e.to_string()).and_then(|status| {
                if status.success() || cfg!(windows) {
                    Ok(())
                } else {
                    Err(status.to_string())
                }
            }) {
                let _ = send.send(format!("Viewer failed · {name} · {error}"));
            }
        });
        self.viewers.push(recv);
        Ok(())
    }
}
impl DesktopApp {
    pub(super) fn explore_project(&mut self) {
        let folder = self.client.record.manifest_path.parent().unwrap();
        self.status = match self.documents.nav.panel.launch(folder) {
            Ok(()) => format!("Explore {}", folder.display()),
            Err(e) => format!("Could not explore {} · {e:#}", folder.display()),
        };
    }
    pub(super) fn membership_buttons(&mut self, ui: &mut egui::Ui) {
        if self.documents.project_closed {
            return;
        }
        if ui.button("Add Existing to Project…").clicked() {
            ui.close();
            let picked = rfd::FileDialog::new()
                .set_title("Add Existing to Project")
                .add_filter("All Files", &["*"])
                .add_filter(
                    "Supporting documents",
                    &["pdf", "txt", "md", "csv", "tsv", "ods", "xlsx"],
                )
                .add_filter(
                    "Copperfold design documents",
                    &free::TYPES[..7]
                        .iter()
                        .flat_map(|(suffix, _)| suffix.0)
                        .collect::<Vec<_>>(),
                )
                .pick_files();
            if let Some(files) = picked {
                if files.len() == 1 && self.matching_replacement(&files[0]) {
                    return;
                }
                let project = &self.client.record.manifest_path;
                let items = files
                    .into_iter()
                    .map(|p| {
                        let name = p.display().to_string();
                        Addition::review(project, p).context(name)
                    })
                    .collect::<Result<Vec<_>>>();
                self.review_membership(items.map(Change::Add));
            }
        }
        let focus = self.documents.nav.panel.attachment.or_else(|| {
            if self.free.focus.is_some() || self.documents.nav.constraint_focus {
                return None;
            }
            self.documents.focus.and_then(|t| match t {
                Tab::Drawing(id) => Some(id),
                _ => self.document_id(t),
            })
        });
        if ui
            .add_enabled(focus.is_some(), egui::Button::new("Exclude from Project…"))
            .clicked()
        {
            self.review_remove(focus.into_iter().collect());
            ui.close();
        }
    }
    pub(super) fn review_remove(&mut self, ids: Vec<Id>) {
        if self.bom_editor.pending_edit()
            && self
                .document_id(Tab::Bom)
                .is_some_and(|id| ids.contains(&id))
        {
            self.status = "Save or cancel the ActiveBOM edit before removal.".into();
            return;
        }
        if self.documents.tabs.contains(&Tab::Stackup)
            && self
                .document_id(Tab::Pcb)
                .is_some_and(|id| ids.contains(&id))
        {
            self.start_close(&egui::Context::default(), Tab::Stackup);
            self.status = "Finish closing Stackup and retry removal.".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let items = ids
            .into_iter()
            .map(|id| {
                ensure!(
                    !s.drawings.is_empty() || !navigation::drawings(s).contains(&id),
                    "Embedded drawing. Edit and save it as a separate document before removing it."
                );
                ensure!(
                    !self.documents.pending.contains_key(&id)
                        && !self.documents.dirty.contains(&id),
                    "Save or discard edits separately and retry"
                );
                Removal::review(&self.client.record.manifest_path, s, id).with_context(|| {
                    s.manifest
                        .attachments
                        .get(&id)
                        .or_else(|| {
                            s.manifest
                                .documents
                                .iter()
                                .find(|d| d.id == id)
                                .map(|d| &d.path)
                        })
                        .cloned()
                        .unwrap_or_else(|| id.to_string())
                })
            })
            .collect::<Result<Vec<_>>>();
        self.review_membership(items.map(|items| Change::Remove {
            items,
            delete: false,
        }));
    }
    pub(super) fn review_membership(&mut self, result: Result<Change>) {
        if let Some(revision) = self.revision {
            match result {
                Ok(change) => {
                    self.documents.nav.panel.review = Some(Review {
                        transfer: None,
                        revision,
                        change,
                        notes: None,
                        error: String::new(),
                    })
                }
                Err(e) => self.open_feedback(format!("No membership changes · {e:#}")),
            }
        }
    }
    fn save_membership(&mut self, revision: ProjectRevision, change: Change) -> Result<()> {
        ensure!(
            !self.membership_drawing_dirty()
                && !self.library_busy()
                && !self.show_project_options
                && !self.flow.dirty(0)
                && !self.flow.dirty(1),
            "Save or discard project drafts separately and retry"
        );
        let root = self
            .client
            .record
            .manifest_path
            .parent()
            .unwrap()
            .to_owned();
        let mut loans = vec![];
        let mut detached = vec![];
        let mut additions = vec![];
        let mut promoted = None;
        let active = self.active_view();
        match &change {
            Change::Add(items) => {
                for item in items {
                    if let Some(l) = self.free.source_lease(&item.source)? {
                        loans.push(l);
                    }
                    if attachments::kind(&item.source).is_some() {
                        let dest = root.join(&item.path);
                        ensure!(
                            dest == item.source || self.free.existing(&dest).is_none(),
                            "Destination already open"
                        );
                        additions.push((item.path.clone(), self.free.existing(&dest)));
                    }
                }
            }
            Change::Remove { items, delete } => {
                // A normal save replaces files atomically. Only after checking
                // the host baseline may a detached tab inherit the new handle.
                self.verify_owner(revision)?;
                self.reserve_members()?;
                for i in items {
                    if let Some(m) = self.members().into_iter().find(|m| m.id == i.id) {
                        if m.view == EditorView::Document(Tab::Schematic) {
                            promoted = self.documents.full_schematic.as_ref().and_then(|s| {
                                s.sheets
                                    .iter()
                                    .filter_map(|p| p.file.map(|(id, _)| id))
                                    .find(|id| !items.iter().any(|i| i.id == *id))
                            });
                        }
                        if !delete && self.documents.nav.order.contains(&m.view) {
                            let path = root.join(&i.path);
                            let held = self
                                .free
                                .members
                                .iter()
                                .find(|(id, l)| *id == i.id && l.matches(&path))
                                .map(|(_, l)| l.clone());
                            detached.push((m.view, free::Snapshot::read_reserved(&path, held)?));
                        }
                    }
                }
            }
            Change::Move { .. } => {}
        }
        let _handoff = free::Lease::lend(loans)?;
        let result = self.client.request(Operation::SaveMembership {
            expected_revision: revision,
            change,
        })?;
        if let Some(e) = result.error_message {
            anyhow::bail!("{e}")
        }
        self.refresh();
        self.reserve_members()?;
        let mut activate = None;
        for (view, file) in detached {
            let key = self.free.detached(file);
            let to = EditorView::Free(key);
            self.documents.nav.replace(view, to);
            let session = self.session();
            self.free.windows.rebase(|v| {
                if v == view.owned(session) {
                    to.owned(session)
                } else {
                    v
                }
            });
            if Some(view) == active {
                activate = Some(to);
            }
        }
        if let Some(id) = promoted
            && self.document_id(Tab::Schematic) == Some(id)
        {
            let from = EditorView::Document(Tab::Child(id));
            let to = EditorView::Document(Tab::Schematic);
            self.documents.nav.replace(from, to);
            let session = self.session();
            self.free.windows.rebase(|v| {
                if v == from.owned(session) {
                    to.owned(session)
                } else {
                    v
                }
            });
            if self.tab == Tab::Child(id) {
                self.tab = Tab::Schematic;
            }
            for t in &mut self.documents.tabs {
                if *t == Tab::Child(id) {
                    *t = Tab::Schematic;
                }
            }
            if Some(from) == active {
                activate = Some(to);
            }
        }
        for (path, free) in additions {
            if let Some(m) = self.members().into_iter().find(|m| {
                self.state.as_ref().is_some_and(|s| {
                    s.manifest
                        .documents
                        .iter()
                        .any(|d| d.id == m.id && d.path == path)
                })
            }) {
                if let Some(id) = free {
                    self.documents.nav.replace(EditorView::Free(id), m.view);
                    let session = self.session();
                    self.free.windows.rebase(|v| {
                        if v == EditorView::Free(id).owned(session) {
                            m.view.owned(session)
                        } else {
                            v
                        }
                    });
                    self.free.remove(id);
                }
                if let EditorView::Document(tab) = m.view
                    && !self.documents.tabs.contains(&tab)
                {
                    self.documents.tabs.push(tab);
                }
                activate = Some(m.view);
            }
        }
        if let Some(view) = activate {
            self.activate(view);
        }
        self.sync_navigation();
        self.documents.nav.panel.attachment = None;
        self.status = "Project membership saved".into();
        Ok(())
    }
    pub(super) fn remember_drop_origin(&mut self, origin: &DesktopApp) {
        let panel = &mut self.documents.nav.panel;
        if panel.drop.is_some() || panel.free_drop.is_some() {
            panel.return_to = Some(DropOrigin {
                owner: origin.session(),
                travel: origin.documents.nav.travel(),
                free_active: origin.free.active,
                free_focus: origin.free.focus,
                project_focus: origin.group.focus,
                workspace_focus: origin.free.workspace.focused,
            });
        }
    }
    fn cancel_drop(&mut self) {
        if let Some(origin) = self.documents.nav.panel.return_to.take() {
            let message = self.open_notice.take();
            self.group.raise = Some(origin.owner);
            self.finish_activation();
            if self.session() == origin.owner {
                self.documents.nav.restore_travel(origin.travel);
                self.free.active = origin
                    .free_active
                    .filter(|&key| self.free.views().any(|v| v == EditorView::Free(key)));
                self.free.focus = origin.free_focus;
                self.group.focus = origin.project_focus;
                self.free.workspace.focused = origin.workspace_focus;
                self.sync_navigation();
            }
            if message.is_some() {
                self.open_notice = message;
            }
        }
    }
    pub(super) fn membership_dialog(&mut self, ctx: &egui::Context) -> bool {
        self.documents
            .nav
            .panel
            .viewers
            .retain(|receiver| match receiver.try_recv() {
                Ok(message) => {
                    self.status = message;
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
            });
        if let Some(id) = self.documents.nav.panel.free_drop.take()
            && !self.group.inactive
        {
            self.transfer_free(id);
        }
        if let Some(d) = self.documents.nav.panel.drop.take()
            && !self.group.inactive
            && let Err(e) = self.review_transfer(d)
        {
            self.open_feedback(format!("No transfer · {e:#}"));
        }
        let Some(mut r) = self.documents.nav.panel.review.take() else {
            self.cancel_drop();
            return false;
        };
        let mut cancel = ctx.input(|i| i.viewport().close_requested());
        if cancel {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
        }
        let mut confirm = false;
        let root = self.client.record.manifest_path.parent().unwrap();
        let response=surface::dialog(ctx,"membership").show(ctx,|ui|{
            ui.set_width((ctx.content_rect().width()-60.).clamp(280.,620.));
            ui.heading(format!("Save project membership · {}",self.state.as_ref().map_or("",|s|&s.manifest.name)));
            let mut button="Save membership";
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height()-240.).max(100.)).show(ui,|ui|{
                if let Some(t)=&mut r.transfer {
                    ui.label(format!("Destination project · {}",self.client.record.manifest_path.display()));
                    ui.radio_value(&mut t.moving,false,"Copy · keep source membership");
                    ui.add_enabled_ui(t.effects.is_ok(),|ui|{
                        ui.radio_value(&mut t.moving,true,"Move · save copy first, then exclude source without deleting the original file");
                    });
                    match &t.effects {
                        Err(e)=>{ui.label(format!("Cannot move · {e:#}"));}
                        Ok(lines) if t.moving=>{
                            ui.label("Source exclusion effects");
                            for line in lines{ui.label(line);}
                            ui.label("Open originals become Free Documents. A failed exclusion leaves both copies.");
                        }
                        _=>{}
                    }
                    button=if t.moving{"Move"}else{"Copy"};
                }
                match &mut r.change{
                    Change::Add(items)=>{
                        ui.label("Copies are independent and will not track later source edits. Other formats join as attachments only.");
                        for item in items{
                            ui.separator();
                            ui.label(format!("{} · {}",file_kind(&item.source),item.source.display()));
                            if ui.text_edit_singleline(&mut item.path).changed(){r.notes=None;r.error.clear();}
                            let dest=root.join(&item.path);
                            ui.label(format!("{} · {}",if dest==item.source{"Join in place"}else{"Copy to"},dest.display()));
                        }
                    }
                    Change::Remove{items,delete}=>{
                        for i in items.iter(){
                            ui.label(format!("{} · {}{}",file_kind(Path::new(&i.path)),root.join(&i.path).display(),if i.missing(){" (missing)"}else{""}));
                        }
                        ui.separator();
                        ui.radio_value(delete,false,"Exclude from Project · keep files on disk");
                        ui.add_enabled_ui(!items.iter().any(Removal::missing),|ui|{
                            ui.radio_value(delete,true,"Delete File · permanently remove listed files from disk");
                        });
                        button=if *delete{"Confirm Delete File"}else{"Exclude from Project"};
                    }
                    Change::Move{..}=>unreachable!()
                }
                if r.notes.is_none() && let Some(s)=&self.state{
                    let mut full=s.clone();
                    if let Some(sch)=&self.documents.full_schematic{full.schematic=sch.clone();}
                    r.notes=Some(eda_engine::Engine::new(full).preview_membership(&self.client.record.manifest_path,r.change.clone()));
                }
                match &r.notes{
                    Some(Ok(lines))=>{
                        for line in lines{ui.label(line);}
                        let design=match &r.change {
                            Change::Add(items)=>items.iter().any(|i|attachments::kind(&i.source).is_some()),
                            Change::Remove{items,..}=>items.iter().any(|i|attachments::kind(Path::new(&i.path)).is_some()),
                            Change::Move{..}=>false
                        };
                        if design{ui.label("Saving design membership clears undo history.");}
                    }
                    Some(Err(e))=>{ui.colored_label(ui.visuals().error_fg_color,format!("{e:#}"));}
                    None=>{}
                }
            });
            if !r.error.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&r.error);}
            ui.horizontal(|ui|{
                cancel|=ui.button("Cancel").clicked();
                confirm=ui.add_enabled(matches!(r.notes,Some(Ok(_))),egui::Button::new(button)).clicked();
            });
        });
        if !cancel && !response.should_close() {
            if confirm {
                match self.confirm_membership(&r) {
                    Ok(()) => {
                        self.documents.nav.panel.return_to = None;
                        return true;
                    }
                    Err(e) => r.error = format!("{e:#}"),
                }
            }
            self.documents.nav.panel.review = Some(r);
        } else {
            self.cancel_drop();
        }
        true
    }
    fn open_attachment(&mut self, id: Id) {
        let Some(s) = &self.state else { return };
        self.status = match attachments::view(&self.client.record.manifest_path, s, id, |p| {
            self.documents.nav.panel.launch(p)
        }) {
            Ok(()) => format!("Opening {}", s.manifest.attachments[&id]),
            Err(e) => format!("Could not open attachment · {e:#}"),
        }
    }
    pub(super) fn attachment_entry(&mut self, ui: &mut egui::Ui, id: Id, path: &str) {
        let full = self
            .client
            .record
            .manifest_path
            .parent()
            .unwrap()
            .join(path);
        if manage_missing() && self.documents.nav.insight.missing.contains(path) {
            let names = &self.documents.nav.insight.missing;
            self.missing
                .row(ui, &self.client.record.manifest_path, path, names);
            if self.missing.has_choices() {
                self.show_owner();
            }
            return;
        }
        let mut label = path.to_owned();
        if self.documents.nav.insight.missing.contains(path) {
            label.push_str(" · Missing")
        }
        self.decorate(id, &mut label);
        let r = project_row::Row {
            kind: "Attachment",
            name: &label,
            selected: self.documents.nav.panel.attachment == Some(id),
            vcs: self.preferences.files.vcs.then(|| self.git.badge(path)),
            ..Default::default()
        }
        .show(ui, ui.make_persistent_id(id));
        let icon = insight::icon(&r);
        if self.preferences.previews[1] {
            insight::trigger(
                &r,
                icon,
                (self.session(), id),
                self.revision.map_or(0, |r| r.sequence),
                &full.display().to_string(),
                1,
                |_| insight::Tile {
                    name: path.into(),
                    file: Some(full.clone()),
                    message: if !self.documents.nav.insight.missing.contains(path) {
                        "Attachment · Preview unavailable"
                    } else {
                        "Missing · Repair project files"
                    }
                    .into(),
                    drawing: None,
                    view: None,
                },
            );
        }
        if self.preferences.files.paths
            && !ui.input(|i| i.pointer.hover_pos().is_some_and(|p| icon.contains(p)))
        {
            r.clone().on_hover_text(full.display().to_string());
        }
        self.panel_row(ui, &r, id, None);
        if r.double_clicked() {
            self.open_attachment(id)
        }
        context(&r, |ui| {
            if ui.button("Open").clicked() {
                self.open_attachment(id);
                ui.close();
            }
            if ui.button("Remove from Project…").clicked() {
                self.review_remove(vec![id]);
                ui.close();
            }
        });
    }
    pub(super) fn begin_group(
        &mut self,
        ui: &egui::Ui,
        name: &str,
        search: &str,
    ) -> Option<egui::Id> {
        let p = &mut self.documents.nav.panel;
        let widget = ui.make_persistent_id(egui::IdSalt::new((name, !search.is_empty())));
        let group = p.group.replace(widget);
        p.rows.push(Row {
            widget,
            disclosure: None,
            group,
            member: None,
        });
        group
    }
    pub(super) fn end_group(&mut self, r: &egui::Response, parent: Option<egui::Id>) {
        self.project_drop(r);
        let p = &mut self.documents.nav.panel;
        // The header allocates its response in a child UI. Resolve the
        // temporary group key only once the header has returned its real ID.
        let id = Some(r.id);
        for row in p.rows.iter_mut().rev() {
            if Some(row.widget) == p.group {
                row.widget = r.id;
                break;
            }
            if row.group == p.group {
                row.group = id;
            }
        }
        p.group = parent;
        if r.clicked() || r.secondary_clicked() {
            p.focus = id;
            p.attachment = None
        }
        if p.focus == id {
            outline(r);
            if p.reveal {
                r.scroll_to_me(None);
                p.reveal = false;
            }
        }
    }
    pub(super) fn panel_row(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        id: Id,
        v: Option<EditorView>,
    ) {
        let p = &mut self.documents.nav.panel;
        let group = p.group.unwrap_or_else(|| egui::Id::unique("flat files"));
        let widget = r.id;
        p.rows.push(Row {
            widget,
            disclosure: None,
            group: p.sheet_parent.or(Some(group)),
            member: Some((id, v)),
        });
        if r.clicked() || r.secondary_clicked() {
            let mods = ui.input(|i| i.modifiers);
            if mods.shift
                && let Some(first) = p.previous.iter().position(|x| Some(*x) == p.anchor)
                && let Some(last) = p.previous.iter().position(|x| *x == id)
            {
                p.selected = p.previous[first.min(last)..=first.max(last)]
                    .iter()
                    .copied()
                    .collect();
            } else {
                if !mods.ctrl && !(r.secondary_clicked() && p.selected.contains(&id)) {
                    p.selected.clear()
                }
                if !p.selected.insert(id) && mods.ctrl {
                    p.selected.remove(&id);
                }
                p.anchor = Some(id);
            }
            self.group.selected = true;
            p.focus = Some(widget);
            p.attachment = v.is_none().then_some(id);
            if v.is_none() {
                self.free.focus = None;
                self.documents.focus = None;
                self.documents.nav.constraint_focus = false;
            }
        }
        if p.selected.contains(&id) && p.selected.len() > 1 {
            outline(r)
        }
        if p.focus == Some(widget) {
            outline(r);
            if p.reveal {
                r.scroll_to_me(None);
                p.reveal = false;
            }
        }
        if let Some(revision) = self.revision {
            r.dnd_set_drag_payload(Drag(id, group, revision));
        }
        self.project_drop(r);
        if let Some(drag) = r.dnd_hover_payload::<Drag>()
            && drag.2.session_id == self.session()
            && drag.0 != id
        {
            let badges = &self.documents.nav.insight.numbers;
            let order = badges.get(&drag.0).copied().zip(badges.get(&id).copied());
            if self.preferences.files.sort != 0 || drag.1 != group && order.is_none() {
                self.status = "Reorder requires ascending project order in the same folder".into();
                return;
            }
            let after = ui.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| p.y > r.rect.center().y)
            });
            let y = if after { r.rect.bottom() } else { r.rect.top() };
            ui.painter().hline(
                r.rect.x_range(),
                y,
                (2., ui.visuals().selection.stroke.color),
            );
            if let Some((from, to)) = order {
                self.status = "Reorder automatic sheet numbers · Esc cancels".into();
                if r.dnd_release_payload::<Drag>().is_some()
                    && let Some(state) = &self.state
                {
                    if Some(drag.2) != self.revision {
                        self.status = "Sheet order has changed. Drag again.".into();
                        return;
                    }
                    let full = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&state.schematic);
                    match eda_engine::numbering::load(&state.manifest, full) {
                        Ok(mut settings) => {
                            let index = to - 1 + usize::from(after) - usize::from(from < to);
                            let moved = settings.order.remove(from - 1);
                            settings.order.insert(index, moved);
                            settings.refresh();
                            self.execute_result(Command::NumberSheets {
                                edit: Box::new(eda_engine::numbering::Edit {
                                    settings,
                                    ..Default::default()
                                }),
                            });
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
                return;
            }
            if r.dnd_release_payload::<Drag>().is_some()
                && let Err(e) = self.save_membership(
                    drag.2,
                    Change::Move {
                        from: drag.0,
                        to: id,
                        after,
                    },
                )
            {
                self.status = format!("{e:#}");
            }
        }
    }
    pub(super) fn panel_keys(&mut self, ui: &egui::Ui) {
        use egui::Key::*;
        let p = &mut self.documents.nav.panel;
        let rows = std::mem::take(&mut p.rows);
        p.previous = rows.iter().filter_map(|r| r.member.map(|m| m.0)).collect();
        p.selected.retain(|i| p.previous.contains(i));
        if ui.input(|i| i.pointer.any_pressed()) {
            p.focus = None;
        }
        if !ui.is_enabled() || ui.ctx().text_edit_focused() || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let Some(i) = rows.iter().position(|r| Some(r.widget) == p.focus) else {
            return;
        };
        let row = rows[i];
        if free::exact_key(ui, F10, |m| m.shift && !m.ctrl && !m.alt) {
            if let Some(r) = ui.ctx().read_response(row.widget) {
                let popup = egui::Popup::context_menu(&r);
                egui::Popup::open_id(ui.ctx(), popup.get_id());
            }
            return;
        }
        let key = |k| free::exact_key(ui, k, |m| m.is_none());
        let index = if key(Home) {
            0
        } else if key(End) {
            rows.len() - 1
        } else if key(ArrowDown) {
            (i + 1).min(rows.len() - 1)
        } else if key(ArrowUp) {
            i.saturating_sub(1)
        } else if key(ArrowLeft) {
            if self.documents.nav.search.trim().is_empty()
                && (row.member.is_none() || row.disclosure.is_some())
                && toggle(ui, row.disclosure.unwrap_or(row.widget), false)
            {
                return;
            }
            rows.iter()
                .position(|r| Some(r.widget) == row.group)
                .unwrap_or(i)
        } else if key(ArrowRight) {
            if row.member.is_some() && row.disclosure.is_none()
                || self.documents.nav.search.trim().is_empty()
                    && toggle(ui, row.disclosure.unwrap_or(row.widget), true)
            {
                return;
            }
            if rows.get(i + 1).is_some_and(|r| r.group == Some(row.widget)) {
                i + 1
            } else {
                i
            }
        } else if key(Enter) {
            match row.member {
                Some((_, Some(v))) => {
                    self.activate_row(v);
                }
                Some((id, None)) => self.open_attachment(id),
                None => {
                    if !toggle(ui, row.widget, true) {
                        toggle(ui, row.widget, false);
                    }
                }
            }
            return;
        } else {
            return;
        };
        let row = rows[index];
        p.focus = Some(row.widget);
        p.reveal = true;
        p.attachment = match row.member {
            Some((id, None)) => Some(id),
            _ => None,
        };
        self.free.focus = None;
        self.documents.focus = match row.member {
            Some((_, Some(EditorView::Document(t)))) => Some(t),
            _ => None,
        };
        self.documents.nav.constraint_focus =
            matches!(row.member, Some((_, Some(EditorView::Constraint(_)))));
    }
}
pub(super) fn context(r: &egui::Response, menu: impl FnOnce(&mut egui::Ui)) {
    let mut popup = egui::Popup::context_menu(r);
    if popup.is_open()
        && !r.secondary_clicked()
        && egui::Popup::position_of_id(&r.ctx, popup.get_id()).is_none()
    {
        popup = popup.at_position(r.rect.left_bottom());
    }
    popup.show(menu);
}
fn outline(r: &egui::Response) {
    r.ctx.layer_painter(r.layer_id).rect_stroke(
        r.rect,
        2.,
        (
            1.,
            r.ctx.style_of(r.ctx.theme()).visuals.strong_text_color(),
        ),
        egui::StrokeKind::Inside,
    );
}
fn toggle(ui: &egui::Ui, id: egui::Id, open: bool) -> bool {
    let mut h =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
    if h.is_open() == open {
        return false;
    }
    h.set_open(open);
    h.store(ui.ctx());
    true
}

struct Transfer {
    revision: ProjectRevision,
    exclude: Change,
    effects: Result<Vec<String>>,
    moving: bool,
}
impl DesktopApp {
    pub(super) fn project_drop(&mut self, r: &egui::Response) {
        if let Some(d) = r.dnd_hover_payload::<Drag>()
            && d.2.session_id != self.session()
        {
            outline(r);
            if let Some(d) = r.dnd_release_payload::<Drag>() {
                self.documents.nav.panel.drop = Some(*d);
                self.group.raise = Some(self.session());
            }
        }
    }
    fn transfer_source(&mut self, revision: ProjectRevision) -> Result<&mut DesktopApp> {
        let a = self
            .group
            .parked
            .get_mut(&revision.session_id)
            .context("Source closed")?;
        a.verify_owner(revision)?;
        ensure!(
            a.documents.dirty.is_empty()
                && a.documents.pending.is_empty()
                && !a.membership_drawing_dirty()
                && !a.library_busy()
                && !a.show_project_options
                && !a.flow.dirty(0)
                && !a.flow.dirty(1),
            "Save or discard source project edits separately and retry"
        );
        Ok(a)
    }
    fn review_transfer(&mut self, Drag(id, _, revision): Drag) -> Result<()> {
        let dest = self.client.record.manifest_path.clone();
        let a = self.transfer_source(revision)?;
        let p = &a.client.record.manifest_path;
        let mut full = a.state.clone().context("Source unavailable")?;
        if let Some(sch) = &a.documents.full_schematic {
            full.schematic = sch.clone();
        }
        let rm = Removal::review(p, &full, id)?;
        let path = p.parent().unwrap().join(&rm.path);
        let mut item =
            Addition::review(&dest, path.clone()).with_context(|| path.display().to_string())?;
        ensure!(
            dest.parent().unwrap().join(&item.path) != path,
            "Choose an independent destination"
        );
        item.owner = Some(p.clone());
        let exclude = Change::Remove {
            items: vec![rm],
            delete: false,
        };
        let effects = eda_engine::Engine::new(full).preview_membership(p, exclude.clone());
        self.review_membership(Ok(Change::Add(vec![item])));
        self.documents
            .nav
            .panel
            .review
            .as_mut()
            .context("Destination unavailable")?
            .transfer = Some(Transfer {
            revision,
            exclude,
            effects,
            moving: false,
        });
        Ok(())
    }
    fn confirm_membership(&mut self, r: &Review) -> Result<()> {
        if let Some(t) = &r.transfer {
            self.verify_owner(r.revision)?;
            self.transfer_source(t.revision)?;
            ensure!(
                !t.moving || t.effects.is_ok(),
                "Resolve source dependencies before moving"
            );
        }
        self.save_membership(r.revision, r.change.clone())?;
        if let Some(t) = &r.transfer
            && t.moving
        {
            self.finish_move(t);
        }
        Ok(())
    }
    // Rebase the global navigation before detaching an open source. At no
    // point can a same-ID destination tab become the detached free file.
    fn finish_move(&mut self, t: &Transfer) {
        let dest = self.session();
        let path = self.client.record.manifest_path.clone();
        let source = t.revision.session_id;
        let result = self.transfer_source(t.revision).map(|_| ()).and_then(|_| {
            self.group.raise = Some(source);
            self.finish_activation();
            let result = self.save_membership(t.revision, t.exclude.clone());
            self.group.raise = Some(dest);
            self.finish_activation();
            result
        });
        if let Err(e) = result {
            self.open_feedback(format!("Copy saved in {}. Source exclusion failed · {e:#}. Both projects retain their copies. Resolve the source problem and use Remove from Project → Exclude on the original. Do not copy again.",path.display()));
        } else {
            self.status = "Move saved · original file retained on disk".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::fixture;
    use eda_format::{cfb, model_codec, project_io};
    use eda_session::owner::SessionMode;
    #[test]
    fn handoff_preserves_open_tab_and_reservations_on_failure_and_exclusion() -> Result<()> {
        let root = tempfile::Builder::new().prefix("handoff").tempdir()?;
        let project = root.path().join("Demo.edaproj");
        project_io::save_all(&project, &fixture::project_only("Demo"))?;
        let host = Host::start(&project, SessionMode::Visible)?;
        let mut app = DesktopApp::new(
            Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        let file = root.path().join("Free.edasch");
        let sch = fixture::empty_project("Source").schematic;
        cfb::write(&file, &model_codec::encode_schematic(&sch)?)?;
        let id = app
            .free
            .detached(free::Snapshot::read_reserved(&file, None)?);
        app.activate_free(id);
        app.sync_navigation();
        let rev = app.revision.unwrap();
        // The file picker supplies an ordinary path, while the owner
        // supplies a canonical (verbatim on Windows) manifest.
        let project = app.client.record.manifest_path.clone();
        let add = Addition::review(&project, file.clone())?;
        assert_eq!(add.source, file.canonicalize()?);
        assert!(
            app.save_membership(rev.next(), Change::Add(vec![add.clone()]))
                .is_err()
        );
        assert_eq!(app.active_view(), Some(EditorView::Free(id)));
        assert!(free::Lease::acquire(&file, true).is_err());
        app.save_membership(rev, Change::Add(vec![add]))?;
        assert_eq!(app.free.existing(&file), None);
        assert_eq!(
            app.active_view(),
            Some(EditorView::Document(Tab::Schematic))
        );
        assert!(free::Lease::acquire(&file, true).is_err());
        let rm = Removal::review(&project, app.state.as_ref().unwrap(), sch.id)?;
        app.save_membership(
            app.revision.unwrap(),
            Change::Remove {
                items: vec![rm],
                delete: false,
            },
        )?;
        assert_eq!(
            app.active_view(),
            Some(EditorView::Free(app.free.existing(&file).unwrap()))
        );
        assert!(free::Lease::acquire(&file, true).is_err());
        assert!(project_io::load_project(&project)?.schematic.id.is_nil());
        Ok(())
    }
    fn editor(path: &Path, state: &ProjectState) -> Result<Box<DesktopApp>> {
        project_io::save_all(path, state)?;
        let host = Host::start(path, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        app.reserve_members()?;
        Ok(app)
    }
    #[test]
    fn transfer_copy_move_and_recover_stale_exclusion() -> Result<()> {
        for mode in ["copy", "move", "partial", "stale", "replaced"] {
            let root = tempfile::Builder::new().prefix("transfer").tempdir()?;
            let src = root.path().join("A/P.edaproj");
            let dst = root.path().join("B/P.edaproj");
            let s = fixture::empty_project("Demo");
            let mut a = editor(&src, &s)?;
            a.select_tab(Tab::Schematic);
            let rev = a.revision.unwrap();
            let mut target = fixture::project_only("Demo");
            target.manifest.id = s.manifest.id;
            let b = editor(&dst, &target)?;
            let owner = b.session();
            a.add_owner(b);
            a.group.raise = Some(owner);
            a.finish_activation();
            a.review_transfer(Drag(s.schematic.id, egui::Id::NULL, rev))?;
            let mut r = a.documents.nav.panel.review.take().unwrap();
            let t = r.transfer.as_mut().unwrap();
            assert!(!t.moving);
            assert!(t.effects.is_ok(), "{:?}", t.effects);
            t.moving = mode != "copy";
            let Change::Add(items) = &r.change else {
                unreachable!()
            };
            let path = &items[0].source;
            let change = |app: &mut DesktopApp| {
                let source = app.group.parked.get_mut(&rev.session_id).unwrap();
                let id = source.state.as_ref().unwrap().schematic.sheets[0].id;
                assert!(
                    source.execute_result(Command::PlaceJunction {
                        sheet_id: id,
                        position: coordinate(Point::new(1, 1))
                    }),
                    "{}",
                    source.status
                );
            };
            match mode {
                "partial" => {
                    a.save_membership(r.revision, r.change.clone())?;
                    change(&mut a);
                    a.finish_move(t);
                    assert!(
                        a.open_notice
                            .as_deref()
                            .is_some_and(|n| n.contains("Do not copy again")),
                        "{:?}",
                        a.open_notice
                    );
                }
                "replaced" | "stale" => {
                    if mode == "stale" {
                        change(&mut a);
                    } else {
                        std::fs::rename(path, path.with_extension("old"))?;
                        std::fs::copy(path.with_extension("old"), path)?;
                    }
                    assert!(a.confirm_membership(&r).is_err());
                    assert!(project_io::load_project(&dst)?.schematic.id.is_nil());
                    continue;
                }
                _ => a.confirm_membership(&r)?,
            }
            assert_eq!(a.session(), owner);
            assert_eq!(a.active_view(), Some(EditorView::Document(Tab::Schematic)));
            assert_eq!(a.free.existing(path).is_some(), mode == "move");
            assert!(path.exists());
            let layout = startup::Layout::exit(&a);
            drop(a);
            layout.check_transfer_restore(
                &root.path().join("Local.edagroup"),
                path,
                mode == "move",
            )?;
            assert_eq!(
                project_io::load_project(&src)?.schematic.id.is_nil(),
                mode == "move"
            );
            assert_eq!(project_io::load_project(&dst)?.schematic.id, s.schematic.id);
        }
        Ok(())
    }
    #[test]
    fn transfer_foreign_multipart_offline_and_cancel() -> Result<()> {
        let root = tempfile::Builder::new().prefix("transfer").tempdir()?;
        let src = root.path().join("A/P.edaproj");
        let dst = root.path().join("B/P.edaproj");
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/libraries/kicad-74hc02");
        let part =
            eda_engine::library::open_source("kicad", path.to_str().unwrap())?.resolve("74HC02")?;
        let id = part
            .other_units
            .iter()
            .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
            .unwrap()
            .id;
        let original = fixture::empty_project("Gates");
        let mut engine = eda_engine::Engine::new(original.clone());
        engine.execute(
            engine.revision(),
            Command::ImportLibraryPart {
                part: Box::new(part),
            },
        )?;
        let mut b = editor(&dst, &original)?;
        b.select_tab(Tab::Schematic);
        let target = b.session();
        let mut library = engine.snapshot().clone();
        library
            .manifest
            .documents
            .iter_mut()
            .find(|d| d.id == library.symbols.id)
            .unwrap()
            .path = "Gates.edaschlib".into();
        let a = editor(&src, &library)?;
        let source = a.session();
        b.add_owner(a);
        let start = |app: &mut DesktopApp| {
            app.activate(EditorView::Document(Tab::Schematic));
            assert!(app.foreign_activate(source, EditorView::Document(Tab::Symbols)));
            app.finish_activation();
            app.place_library(id);
            app.finish_activation();
            assert_eq!(
                app.session(),
                target,
                "{:?} {}",
                app.open_notice,
                app.status
            );
            assert!(app.foreign.is_some());
        };
        start(&mut b);
        b.cancel_foreign();
        assert!(b.documents.dirty.is_empty());
        assert_eq!(b.state.as_ref().unwrap().symbols, original.symbols);
        start(&mut b);
        b.select_tab(Tab::Pcb);
        assert!(b.foreign.is_none());
        start(&mut b);
        let click = |app: &mut DesktopApp, x| {
            let mut preview = app.state.clone().unwrap();
            preview
                .symbols
                .symbols
                .push(app.foreign.as_ref().unwrap().current().symbol.clone());
            app.place_component_at(&preview, Point::new(x, 10_000_000));
        };
        click(&mut b, 10_000_000);
        assert_eq!(
            b.state.as_ref().unwrap().schematic.components.len(),
            1,
            "{}",
            b.status
        );
        click(&mut b, 30_000_000);
        assert_eq!(
            b.state.as_ref().unwrap().schematic.components.len(),
            2,
            "{}",
            b.status
        );
        b.cancel_foreign();
        b.change_history(false);
        b.change_history(false);
        assert!(b.documents.dirty.is_empty(), "{:?}", b.documents.dirty);
        b.change_history(true);
        b.change_history(true);
        b.request(Operation::SaveDocument {
            document_id: original.schematic.id,
        });
        assert!(b.documents.dirty.contains(&original.schematic.id));
        b.confirm_linked_save();
        assert!(b.documents.dirty.is_empty(), "{:?}", b.open_notice);
        assert!(
            b.status.contains(".cfschlib") && b.status.contains(".edaproj"),
            "{}",
            b.status
        );
        start(&mut b);
        let a = b.group.parked.get_mut(&source).unwrap();
        let sheet_id = a.state.as_ref().unwrap().schematic.sheets[0].id;
        assert!(a.execute_result(Command::PlaceJunction {
            sheet_id,
            position: coordinate(Point::new(1, 1))
        }));
        click(&mut b, 50_000_000);
        assert!(b.foreign.is_none());
        assert_eq!(b.state.as_ref().unwrap().schematic.components.len(), 2);
        start(&mut b);
        let p = src.with_extension("old");
        std::fs::rename(&src, &p)?;
        std::fs::copy(p, &src)?;
        click(&mut b, 50_000_000);
        assert!(b.foreign.is_none());
        assert_eq!(b.state.as_ref().unwrap().schematic.components.len(), 2);
        let saved = project_io::load_project(&dst)?;
        let sheet_path = dst.parent().unwrap().join(b.document_name(Tab::Schematic));
        let saved_revision = b.revision.unwrap();
        let third = root.path().join("C/P.edaproj");
        let c = editor(&third, &fixture::project_only("Empty"))?;
        let session = c.session();
        b.add_owner(c);
        b.group.raise = Some(session);
        b.finish_activation();
        b.review_transfer(Drag(original.schematic.id, egui::Id::NULL, saved_revision))?;
        let mut review = b.documents.nav.panel.review.take().unwrap();
        review.transfer.as_mut().unwrap().moving = true;
        b.confirm_membership(&review)?;
        assert!(
            b.free.existing(&sheet_path).is_some(),
            "{:?}",
            b.open_notice
        );
        assert!(project_io::load_project(&dst)?.schematic.id.is_nil());
        drop(b);
        std::fs::rename(src.parent().unwrap(), root.path().join("Offline"))?;
        std::fs::rename(dst.parent().unwrap(), root.path().join("OfflineB"))?;
        let state = project_io::load_project(&third)?;
        assert_eq!(saved.schematic.components, state.schematic.components);
        assert_eq!(
            saved.manifest.extensions["extension.free_source"],
            state.manifest.extensions["extension.free_source"]
        );
        assert!(
            state.manifest.extensions["extension.free_source"][&id.to_string()]
                .contains("Gates.edaschlib")
        );
        let parts = &state.schematic.components;
        assert_eq!(parts[0].package_id, parts[1].package_id);
        assert!(
            parts
                .iter()
                .all(|c| c.footprint_id.is_none() && c.package_id.is_some())
        );
        assert!(
            state.manifest.extensions["extension.free_source"][&id.to_string()]
                .contains(&original.symbols.id.to_string())
        );
        let nets = eda_engine::connectivity::compile(&state);
        let pins = nets
            .iter()
            .flat_map(|n| &n.pins)
            .map(|p| p.number.as_str())
            .collect::<HashSet<_>>();
        assert_eq!(pins, HashSet::from(["4", "5", "6", "8", "9", "10"]));
        Ok(())
    }
    #[test]
    fn transfer_cancel_empty_target_and_choose_free_owner() -> Result<()> {
        let root = tempfile::Builder::new().prefix("transfer").tempdir()?;
        let left = root.path().join("A/P.edaproj");
        let right = root.path().join("B/P.edaproj");
        let s = fixture::empty_project("Demo");
        let mut a = editor(&left, &s)?;
        a.select_tab(Tab::Schematic);
        let rev = a.revision.unwrap();
        let b = editor(&right, &fixture::project_only("Demo"))?;
        let dest = b.session();
        a.add_owner(b);
        let b = a.group.parked.get_mut(&dest).unwrap();
        b.documents.nav.panel.drop = Some(Drag(s.schematic.id, egui::Id::NULL, rev));
        b.group.raise = Some(dest);
        let ctx = egui::Context::default();
        a.dispatch_group(&ctx);
        assert_eq!(a.session(), dest);
        a.documents.nav.panel.drop = None;
        a.cancel_drop();
        assert_eq!(a.session(), rev.session_id);
        assert_eq!(a.active_view(), Some(EditorView::Document(Tab::Schematic)));
        let free = root.path().join("Free.edasch");
        let sch = fixture::empty_project("New").schematic;
        cfb::write(&free, &model_codec::encode_schematic(&sch)?)?;
        let key = a.free.detached(free::Snapshot::read_reserved(&free, None)?);
        a.activate_free(key);
        a.transfer_free(key);
        assert_eq!(a.documents.nav.panel.review.take().unwrap().revision, rev);
        let b = a.group.parked.get_mut(&dest).unwrap();
        b.documents.nav.panel.free_drop = Some(key);
        b.group.raise = Some(dest);
        a.dispatch_group(&ctx);
        assert_eq!(a.session(), dest);
        a.transfer_free(key);
        let r = a.documents.nav.panel.review.take().unwrap();
        a.confirm_membership(&r)?;
        assert_eq!(a.free.existing(&free), Some(key));
        assert_eq!(project_io::load_project(&right)?.schematic.id, sch.id);
        assert_eq!(
            project_io::load_project(&left)?.schematic.id,
            s.schematic.id
        );
        Ok(())
    }
    #[test]
    fn transfer_rejects_divergent_same_id_pin_before_placement() -> Result<()> {
        let root = tempfile::Builder::new().prefix("transfer").tempdir()?;
        let s = fixture::empty_project("Demo");
        let mut a = editor(&root.path().join("A/P.edaproj"), &s)?;
        a.select_tab(Tab::Symbols);
        let mut other = s.clone();
        let part = other
            .symbols
            .symbols
            .iter_mut()
            .find(|s| !s.pins.is_empty() && eda_engine::generic::family_of(s).is_none())
            .unwrap();
        let id = part.id;
        part.pins[0].name.push_str("changed");
        let mut b = editor(&root.path().join("B/P.edaproj"), &other)?;
        b.select_tab(Tab::Schematic);
        let target = b.session();
        b.add_owner(a);
        let source = b.group.parked.keys().copied().next().unwrap();
        assert!(b.foreign_activate(source, EditorView::Document(Tab::Symbols)));
        b.finish_activation();
        b.place_library(id);
        b.finish_activation();
        assert_eq!(b.session(), source);
        assert!(
            b.open_notice
                .as_deref()
                .is_some_and(|s| s.contains("Divergent")),
            "{:?} {}",
            b.open_notice,
            b.status
        );
        let target = &b.group.parked[&target];
        assert!(target.foreign.is_none() && target.documents.dirty.is_empty());
        Ok(())
    }
    #[test]
    fn transfer_cancel_and_refusal_preserve_library_placement_target() -> Result<()> {
        let root = tempfile::Builder::new().prefix("transfer").tempdir()?;
        let s = fixture::power_io();
        let mut a = editor(&root.path().join("Logic/P.edaproj"), &s)?;
        a.select_tab(Tab::Schematic);
        let rev = a.revision.unwrap();
        let mut b = editor(
            &root.path().join("Other/P.edaproj"),
            &fixture::empty_project("Bare"),
        )?;
        b.select_tab(Tab::Schematic);
        let dest = b.session();
        a.add_owner(b);
        assert!(a.foreign_activate(dest, EditorView::Document(Tab::Schematic)));
        a.finish_activation();
        assert!(a.foreign_activate(rev.session_id, EditorView::Document(Tab::Schematic)));
        a.finish_activation();
        a.select_tab(Tab::Symbols);
        let expected = a.documents.nav.travel();
        let focus = a.group.focus;
        let ctx = egui::Context::default();
        for refused in [false, true] {
            let b = a.group.parked.get_mut(&dest).unwrap();
            b.documents.nav.panel.drop = Some(Drag(
                s.output_job.id,
                egui::Id::NULL,
                if refused { rev.next() } else { rev },
            ));
            b.group.raise = Some(dest);
            a.dispatch_group(&ctx);
            assert_eq!(a.session(), dest);
            if refused {
                assert!(!a.membership_dialog(&ctx));
                assert!(a.open_notice.take().unwrap().contains("No transfer"));
            } else {
                let d = a.documents.nav.panel.drop.take().unwrap();
                a.review_transfer(d)?;
                a.documents.nav.panel.review.take().unwrap();
                a.cancel_drop();
            }
            a.dispatch_group(&ctx);
            assert_eq!(a.session(), rev.session_id);
            assert_eq!(a.active_view(), Some(EditorView::Document(Tab::Symbols)));
            assert_eq!(a.group.focus, focus);
            assert_eq!(a.documents.nav.travel(), expected);
            assert_eq!(
                a.free.target(&a.documents.nav),
                Some(EditorView::Document(Tab::Schematic))
            );
        }
        a.place_library(s.schematic.components[0].symbol_id);
        a.finish_activation();
        assert_eq!(a.session(), rev.session_id);
        assert_eq!(a.active_view(), Some(EditorView::Document(Tab::Schematic)));
        assert!(a.foreign.is_none());
        Ok(())
    }
}
