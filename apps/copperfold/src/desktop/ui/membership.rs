use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::commands::attachments::{self, Addition, Change, Removal};
use std::path::Path;

#[derive(Default)]
pub(super) struct Panel {
    review: Option<Review>,
    pub attachment: Option<Id>,
    rows: Vec<Row>,
    focus: Option<egui::Id>,
    group: Option<egui::Id>,
    reveal: bool,
    viewers: Vec<std::sync::mpsc::Receiver<String>>,
}
#[derive(Clone, Copy)]
struct Row {
    widget: egui::Id,
    group: Option<egui::Id>,
    member: Option<(Id, Option<EditorView>)>,
}
struct Review {
    revision: ProjectRevision,
    change: Change,
    error: String,
}
#[derive(Clone, Copy)]
struct Drag(Id, egui::Id, ProjectRevision);

impl Panel {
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
                    &[
                        "edasch",
                        "edapcb",
                        "edaschlib",
                        "edapcblib",
                        "edaoutjob",
                        "edadwf",
                        "edabom",
                    ],
                )
                .pick_files();
            if let Some(files) = picked {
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
        let focus = self.documents.nav.panel.attachment;
        if ui
            .add_enabled(focus.is_some(), egui::Button::new("Exclude from Project…"))
            .clicked()
        {
            self.review_remove(focus.into_iter().collect());
            ui.close();
        }
    }
    fn review_remove(&mut self, ids: Vec<Id>) {
        let Some(s) = &self.state else { return };
        let items = ids
            .into_iter()
            .map(|id| {
                Removal::review(&self.client.record.manifest_path, s, id)
                    .with_context(|| s.manifest.attachments.get(&id).cloned().unwrap_or_default())
            })
            .collect::<Result<Vec<_>>>();
        self.review_membership(items.map(|items| Change::Remove {
            items,
            delete: false,
        }));
    }
    fn review_membership(&mut self, result: Result<Change>) {
        if let Some(revision) = self.revision {
            match result {
                Ok(change) => {
                    self.documents.nav.panel.review = Some(Review {
                        revision,
                        change,
                        error: String::new(),
                    })
                }
                Err(e) => self.status = format!("No membership changes · {e:#}"),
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
        let result = self.client.request(Operation::SaveMembership {
            expected_revision: revision,
            change,
        })?;
        if let Some(e) = result.error_message {
            anyhow::bail!("{e}")
        }
        self.refresh();
        self.documents.nav.panel.attachment = None;
        self.status = "Project membership saved".into();
        Ok(())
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
        let Some(mut r) = self.documents.nav.panel.review.take() else {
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
                match &mut r.change{
                    Change::Add(items)=>{
                        ui.label("Attachments only. Design formats stay as files without import. Copies are independent and will not track later source edits.");
                        for item in items{
                            ui.separator();
                            ui.label(format!("Attachment · {}",item.source.display()));
                            ui.text_edit_singleline(&mut item.path);
                            let dest=root.join(&item.path);
                            ui.label(format!("{} · {}",if dest==item.source{"Join in place"}else{"Copy to"},dest.display()));
                        }
                    }
                    Change::Remove{items,delete}=>{
                        for i in items.iter(){
                            ui.label(format!("Attachment · {}{}",root.join(&i.path).display(),if i.missing(){" (missing)"}else{""}));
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
            });
            if !r.error.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&r.error);}
            ui.horizontal(|ui|{
                cancel|=ui.button("Cancel").clicked();
                confirm=ui.button(button).clicked();
            });
        });
        if !cancel && !response.should_close() {
            if confirm {
                match self.save_membership(r.revision, r.change.clone()) {
                    Ok(()) => return true,
                    Err(e) => r.error = format!("{e:#}"),
                }
            }
            self.documents.nav.panel.review = Some(r);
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
    pub(super) fn attachment_tree(&mut self, ui: &mut egui::Ui, search: &str) {
        let Some(s) = &self.state else { return };
        let mut all: Vec<_> = s
            .manifest
            .attachments
            .iter()
            .map(|(&id, n)| (id, n.clone()))
            .collect();
        all.sort_by_key(|(id, _)| {
            s.manifest
                .display_order
                .iter()
                .position(|i| i == id)
                .unwrap_or(usize::MAX)
        });
        let visible: Vec<_> = all
            .iter()
            .filter(|(_, n)| format!("attachment {n}").to_lowercase().contains(search))
            .collect();
        if visible.is_empty() {
            return;
        }
        let parent = self.begin_group(ui, "Attachments", search);
        let row = navigation::header("Attachments", search)
            .show(ui, |ui| {
                for &(id, ref path) in visible {
                    let full = self
                        .client
                        .record
                        .manifest_path
                        .parent()
                        .unwrap()
                        .join(path);
                    let mut label = path.clone();
                    if !full.is_file() {
                        label.push_str(" · Missing")
                    }
                    if let Some(badge) = self.git.badge(path) {
                        label.push_str(&format!("  [{badge}]"))
                    }
                    let r = ui
                        .push_id(id, |ui| {
                            ui.add(
                                egui::Button::selectable(
                                    self.documents.nav.panel.attachment == Some(id),
                                    label,
                                )
                                .sense(egui::Sense::click_and_drag()),
                            )
                        })
                        .inner
                        .on_hover_text(full.display().to_string());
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
            })
            .header_response;
        self.end_group(&row, parent);
        context(&row, |ui| {
            if ui.button("Remove All…").clicked() {
                self.review_remove(all.iter().map(|(id, _)| *id).collect());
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
            group,
            member: None,
        });
        group
    }
    pub(super) fn end_group(&mut self, r: &egui::Response, parent: Option<egui::Id>) {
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
        let Some(group) = p.group else { return };
        let widget = r.id;
        p.rows.push(Row {
            widget,
            group: Some(group),
            member: Some((id, v)),
        });
        if r.clicked() || r.secondary_clicked() {
            p.focus = Some(widget);
            p.attachment = v.is_none().then_some(id);
            if v.is_none() {
                self.free.focus = None;
                self.documents.focus = None;
                self.documents.nav.constraint_focus = false;
            }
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
        if let Some(drag) = r.dnd_hover_payload::<Drag>()
            && drag.1 == group
            && drag.0 != id
        {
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
            if row.member.is_none() && toggle(ui, row.widget, false) {
                return;
            }
            rows.iter()
                .position(|r| Some(r.widget) == row.group)
                .unwrap_or(i)
        } else if key(ArrowRight) {
            if row.member.is_some() || toggle(ui, row.widget, true) {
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
                    self.activate(v);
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
