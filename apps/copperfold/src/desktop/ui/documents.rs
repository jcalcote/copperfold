use super::*;
use crate::desktop::surface;
use std::path::PathBuf;

pub(super) enum CloseTarget {
    Tab(Tab),
    Window,
    Project,
    Open(PathBuf),
    New,
}

struct CloseReview {
    target: CloseTarget,
    revision: ProjectRevision,
    choices: Vec<(Id, bool)>,
    error: Option<String>,
}

pub(super) struct Documents {
    pub full_schematic: Option<eda_model::Schematic>,
    pub hierarchy: super::hierarchy::HierarchyUi,
    pub tabs: Vec<Tab>,
    pub focus: Option<Tab>,
    pub selections: HashMap<Tab, Vec<Id>>,
    pub dirty: HashSet<Id>,
    review: Option<CloseReview>,
    exiting: bool,
    pub project_closed: bool,
}

impl Default for Documents {
    fn default() -> Self {
        Self {
            full_schematic: None,
            hierarchy: Default::default(),
            tabs: vec![Tab::Schematic],
            focus: Some(Tab::Schematic),
            selections: Default::default(),
            dirty: Default::default(),
            review: None,
            exiting: false,
            project_closed: false,
        }
    }
}

impl DesktopApp {
    pub(super) fn document_id(&self, tab: Tab) -> Option<Id> {
        self.state.as_ref().map(|s| match tab {
            Tab::Schematic => self
                .documents
                .full_schematic
                .as_ref()
                .map_or(s.schematic.id, |sch| sch.id),
            Tab::Child(id) => id,
            Tab::Pcb => s.pcb.id,
            Tab::OutputJob | Tab::Drawing(_) => s.output_job.id,
        })
    }

    pub(super) fn document_label(&self, tab: Tab) -> String {
        let mut label = self.document_name(tab);
        if self
            .document_id(tab)
            .is_some_and(|id| self.documents.dirty.contains(&id))
        {
            label.push_str(" *");
        }
        label
    }

    pub(super) fn document_entry(&mut self, ui: &mut egui::Ui, tab: Tab) {
        let mut label = self.document_label(tab);
        if let Some(d) = self.state.as_ref().and_then(|s| {
            s.manifest
                .documents
                .iter()
                .find(|d| Some(d.id) == self.document_id(tab))
        }) && let Some(badge) = self.git.badge(&d.path)
        {
            label.push_str(&format!("  [{badge}]"));
        }
        let row = ui.selectable_label(self.documents.focus == Some(tab), label);
        if row.clicked() || row.secondary_clicked() {
            self.documents.focus = Some(tab);
        }
        if row.double_clicked() {
            self.select_tab(tab);
        }
        row.context_menu(|ui| {
            if let Tab::Drawing(i) = tab
                && ui.button("Remove from Project").clicked()
            {
                self.remove_drawing(i);
                ui.close();
            }
            ui.menu_button("History & Version Control", |ui| self.git.menu(ui));
            if ui.button("Open").clicked() {
                self.select_tab(tab);
                ui.close();
            }
            if ui
                .add_enabled(
                    self.documents.tabs.contains(&tab),
                    egui::Button::new("Save"),
                )
                .clicked()
            {
                self.save_tab(tab);
                ui.close();
            }
        });
    }

    pub(super) fn save_tab(&mut self, tab: Tab) {
        if self.documents.tabs.contains(&tab)
            && (!tab.is_schematic() || self.finish_label_name())
            && let Some(document_id) = self.document_id(tab)
        {
            self.request(Operation::SaveDocument { document_id });
        }
    }

    pub(super) fn document_status(&mut self) -> Option<ProjectRevision> {
        match self.client.request(Operation::DocumentStatus) {
            Ok(response) => {
                if let Some(ids) = response.result.and_then(|v| serde_json::from_value(v).ok()) {
                    self.documents.dirty = ids;
                    return Some(response.project_revision);
                }
                self.status = response
                    .error_message
                    .unwrap_or_else(|| "Could not read modified document status".into());
            }
            Err(error) => self.status = error.to_string(),
        }
        None
    }

    pub(super) fn start_close(&mut self, ctx: &egui::Context, target: CloseTarget) {
        if !self.flush_drawing() {
            return;
        }
        if !matches!(target, CloseTarget::Tab(_)) && !self.can_leave_publication() {
            return;
        }
        if self.documents.review.is_some() || !self.finish_label_name() {
            return;
        }
        let Some(revision) = self.document_status() else {
            return;
        };
        let scope = match target {
            CloseTarget::Tab(tab) => self.document_id(tab),
            _ => None,
        };
        let mut choices: Vec<_> = self
            .documents
            .dirty
            .iter()
            .filter(|id| scope.is_none_or(|target| target == **id))
            .map(|&id| (id, true))
            .collect();
        choices.sort_by_key(|(id, _)| *id);
        if choices.is_empty() {
            self.finish_close(ctx, target);
        } else {
            self.documents.review = Some(CloseReview {
                target,
                revision,
                choices,
                error: None,
            });
        }
    }

    fn finish_close(&mut self, ctx: &egui::Context, target: CloseTarget) {
        match target {
            CloseTarget::Tab(tab) => {
                let index = self
                    .documents
                    .tabs
                    .iter()
                    .position(|&t| t == tab)
                    .unwrap_or_default();
                self.documents.selections.remove(&tab);
                self.documents.tabs.retain(|&t| t != tab);
                if tab == self.tab {
                    if let Some(&tab) = self
                        .documents
                        .tabs
                        .get(index.min(self.documents.tabs.len().saturating_sub(1)))
                    {
                        self.select_tab(tab);
                    } else {
                        self.reset_editor_interaction();
                    }
                }
            }
            CloseTarget::Project => self.documents.project_closed = true,
            CloseTarget::Window => {
                self.documents.exiting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            CloseTarget::Open(path) => self.open_path(&path),
            CloseTarget::New => self.create_project_files(),
        }
    }

    pub(super) fn document_keys(&mut self, ui: &mut egui::Ui) {
        if self.documents.tabs.is_empty() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_tab(self.tab);
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F4)) {
            self.start_close(ui.ctx(), CloseTarget::Tab(self.tab));
        }
    }

    pub(super) fn closing(&self) -> bool {
        self.documents.review.is_some()
    }

    pub(super) fn window_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.documents.exiting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.start_close(ctx, CloseTarget::Window);
        }
    }

    pub(super) fn close_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut review) = self.documents.review.take() else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;
        let response = surface::dialog(ctx, "close modified documents").show(ctx, |ui| {
            ui.heading("Save changes before closing?");
            let single = review.choices.len() == 1;
            for (id, save) in &mut review.choices {
                let name = self
                    .state
                    .as_ref()
                    .and_then(|s| s.manifest.documents.iter().find(|r| r.id == *id))
                    .map_or_else(
                        || {
                            file_name(
                                self.client
                                    .record
                                    .manifest_path
                                    .to_str()
                                    .unwrap_or("Project"),
                            )
                        },
                        |r| file_name(&r.path),
                    );
                if single {
                    ui.label(name);
                } else {
                    ui.checkbox(save, name);
                }
            }
            if let Some(error) = &review.error {
                ui.colored_label(Color32::LIGHT_RED, error);
            }
            ui.horizontal(|ui| {
                let single = review.choices.len() == 1;
                if ui
                    .button(if single {
                        "Save"
                    } else {
                        "Save selected and discard others"
                    })
                    .clicked()
                {
                    if single {
                        review.choices[0].1 = true;
                    }
                    apply = true;
                }
                if ui
                    .button(if single { "Discard" } else { "Discard all" })
                    .clicked()
                {
                    for (_, save) in &mut review.choices {
                        *save = false;
                    }
                    apply = true;
                }
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || response.should_close() {
            return;
        }
        if apply {
            let (save, discard) = review
                .choices
                .iter()
                .partition::<Vec<_>, _>(|(_, save)| *save);
            let result = self.client.request(Operation::ResolveDocuments {
                expected_revision: review.revision,
                save: save.into_iter().map(|(id, _)| id).collect(),
                discard: discard.into_iter().map(|(id, _)| id).collect(),
            });
            match result {
                Ok(r) if r.error_code.is_none() => {
                    self.page_draft = None;
                    self.component_draft = None;
                    self.refresh();
                    self.finish_close(ctx, review.target);
                    return;
                }
                Ok(r) if r.error_code.as_deref() == Some("StaleRevision") => {
                    self.status =
                        "Documents changed during review. Review current changes before closing."
                            .into();
                    self.refresh();
                    self.start_close(ctx, review.target);
                    return;
                }
                Ok(r) => review.error = r.error_message,
                Err(e) => review.error = Some(e.to_string()),
            }
        }
        self.documents.review = Some(review);
    }
}
