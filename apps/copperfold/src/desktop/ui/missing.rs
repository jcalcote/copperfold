//! Repair view deliberately has no editor shortcuts or output commands.
//! It is owned by one session even when a group contains copies of a design.
use super::*;
use anyhow::{Context, Result, ensure};
use eda_session::host::missing::{Choice, Plan};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default)]
pub(super) struct Panel {
    revert: Option<(ProjectRevision, Choice)>,
    choices: BTreeMap<String, Choice>,
    replace: Option<Choice>,
    plan: Option<Plan>,
    message: String,
    pub(super) open: bool,
    selection: String,
    inspection: String,
    issue: Option<String>,
    checked: Option<Instant>,
}
impl Panel {
    pub(super) fn has_choices(&self) -> bool {
        self.open
    }
    fn add(&mut self, choice: Choice) {
        self.open = true;
        self.plan = None;
        self.message.clear();
        self.choices.insert(choice.name.clone(), choice);
    }
    pub(super) fn offer(&mut self, result: Result<Choice>) {
        self.plan = None;
        self.open = true;
        match result {
            Ok(c) => self.replace = Some(c),
            Err(e) => self.message = format!("{e:#}"),
        }
    }
    pub(super) fn row(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        name: &str,
        names: &BTreeSet<String>,
    ) {
        let full = path.with_file_name(name);
        let returned = full.exists();
        let response = ui
            .selectable_label(
                self.selection == name,
                egui::RichText::new(format!(
                    "!  {name} · {}",
                    if returned {
                        "Replacement pending"
                    } else {
                        "Missing"
                    }
                ))
                .weak(),
            )
            .on_hover_text(format!(
                "{}\nRight-click to locate, remove or restore this document.",
                full.display()
            ));
        if response.clicked() || response.secondary_clicked() {
            self.selection = name.into();
        }
        response.context_menu(|ui| {
            let mut visit = || -> Result<()> {
                if ui.button("Update File Path…").clicked() {
                    ui.close();
                    if let Some(p) = rfd::FileDialog::new()
                        .set_directory(path.parent().unwrap())
                        .pick_file()
                    {
                        if p == full {
                            self.offer(Choice::file(path, name, &p));
                        } else {
                            self.add(Choice::update(path, name, &p)?);
                        }
                    }
                }
                if ui
                    .add_enabled(!returned, egui::Button::new("Remove File from Project"))
                    .clicked()
                {
                    ui.close();
                    self.add(Choice::remove(path, name)?);
                }
                if ui.button("Remove All Missing Files").clicked() {
                    ui.close();
                    let all = names
                        .iter()
                        .map(|n| Choice::remove(path, n))
                        .collect::<Result<Vec<_>>>()?;
                    for c in all {
                        self.add(c);
                    }
                }
                if !returned && eda_engine::vcs::Repo::new(path).exists() {
                    for title in ["Revert Missing File", "Restore document from VCS"] {
                        if ui.button(title).clicked() {
                            ui.close();
                            self.add(Choice::git(path, name)?);
                        }
                    }
                }
                ui.add_enabled(false, egui::Button::new("Revert Local Modifications"))
                    .on_disabled_hover_text(
                        "After repair, right-click an existing document in Projects to revert its local modifications.",
                    );
                Ok(())
            };
            if let Err(e) = visit() {
                self.message = format!("{e:#}");
            }
        });
    }
    fn inspect(&mut self, path: &Path, state: &ProjectState, name: &str) -> Result<()> {
        let source = path.with_file_name(name);
        eda_format::recovery::safe(&source)?;
        eda_engine::commands::attachments::ordinary(&source)?;
        let bytes = std::fs::read(&source)?;
        let text = if let Some(d) = state.manifest.documents.iter().find(|d| d.path == name) {
            use DocumentKind::*;
            match d.kind {
                Pcb => serde_json::to_string_pretty(&state.pcb),
                Schematic => serde_json::to_string_pretty(&state.schematic.document(d.id)),
                OutputJob => serde_json::to_string_pretty(&state.job(d.id)),
                Drawing => serde_json::to_string_pretty(&state.drawings.get(&d.id)),
                ActiveBom => serde_json::to_string_pretty(&state.active_bom),
                SymbolLibrary => serde_json::to_string_pretty(&state.symbols),
                FootprintLibrary => serde_json::to_string_pretty(&state.footprints),
            }?
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };
        self.inspection = text;
        self.selection = name.into();
        Ok(())
    }
    fn extract(&self, path: &Path) -> Result<()> {
        use std::io::Write;
        let src = path.with_file_name(&self.selection);
        eda_engine::commands::attachments::ordinary(&src)?;
        let bytes = std::fs::read(&src)?;
        if let Some(target) = rfd::FileDialog::new()
            .set_file_name(src.file_name().unwrap().to_string_lossy())
            .save_file()
        {
            ensure!(
                !target.starts_with(path.parent().unwrap()),
                "Extract outside the project"
            );
            eda_engine::commands::attachments::fresh_destination(&target)?;
            let _lease = eda_session::lease::Lease::acquire(&target, true)?;
            let mut f = std::fs::File::create_new(target)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        Ok(())
    }
}
impl DesktopApp {
    pub(super) fn revert_menu(&mut self, ui: &mut egui::Ui, tab: Tab) {
        let path = &self.client.record.manifest_path;
        if eda_engine::vcs::Repo::new(path).exists()
            && ui.button("Revert Local Modifications…").clicked()
        {
            ui.close();
            if let Some(rev) = self.revision
                && let Some(d) = self.state.as_ref().and_then(|s| {
                    s.manifest
                        .documents
                        .iter()
                        .find(|d| Some(d.id) == self.document_id(tab))
                })
            {
                match Choice::git(path, &d.path) {
                    Ok(c) => self.missing.revert = Some((rev, c)),
                    Err(e) => self.status = format!("{e:#}"),
                }
                self.show_owner();
            }
        }
    }

    pub(super) fn matching_replacement(&mut self, source: &Path) -> bool {
        let path = &self.client.record.manifest_path;
        if manage_missing()
            && let Some(h) = &self._host
            && let Some(name) = h.replacement_name(source)
        {
            self.missing.offer(Choice::file(path, &name, source));
            return true;
        }
        false
    }
    pub(super) fn missing_panel(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some((rev, c)) = self.missing.revert.take() {
            let ctx = ui.ctx();
            let mut discard = false;
            let mut cancel = false;
            let response=crate::desktop::surface::dialog(ctx,"revert working bytes").show(ctx,|ui|{
                ui.heading("Revert Local Modifications");
                ui.label(format!("Replace {} and discard local modifications to this file? Undo history will be cleared.",c.name));
                ui.label(&c.summary);
                cancel=ui.button("Cancel").clicked();
                discard=ui.button("Revert Local Modifications").clicked();
            });
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                cancel = true;
            }
            if discard {
                self.status = match self
                    ._host
                    .as_ref()
                    .context("Use owning desktop")
                    .and_then(|h| h.revert_working(rev, &c))
                {
                    Ok(()) => {
                        self.refresh();
                        self.reserve_members().map_or_else(
                            |e| e.to_string(),
                            |_| "Reverted · Git staging unchanged".into(),
                        )
                    }
                    Err(e) => format!("{e:#}"),
                };
            } else if !cancel && !response.should_close() {
                self.missing.revert = Some((rev, c));
            }
            return true;
        }
        if !manage_missing()
            && !self
                .state
                .as_ref()
                .is_some_and(|s| s.manifest.job_ids().next().is_some())
        {
            return false;
        }
        let Some(host) = &self._host else {
            return false;
        };
        let refresh = self.documents.nav.insight.checked.is_none()
            || ui.input(|i| i.key_pressed(egui::Key::F5))
            || self
                .missing
                .checked
                .is_none_or(|t| t.elapsed() > Duration::from_millis(750));
        if refresh {
            self.missing.checked = Some(Instant::now());
            self.documents.nav.insight.checked = self.missing.checked;
            self.documents.nav.insight.missing = host.missing_files();
            let issue = host.source_issue();
            if issue.is_some() && issue != self.missing.issue {
                // Reuse the asynchronous status worker when the repair guard
                // first observes a replacement, even inside a large Git tree.
                self.git.refresh = true;
            }
            self.missing.issue = issue;
        }
        let mut names = self.documents.nav.insight.missing.clone();
        if !manage_missing() {
            names.retain(|name| {
                self.state.as_ref().is_some_and(|s| {
                    s.manifest
                        .documents
                        .iter()
                        .any(|d| d.kind == eda_model::DocumentKind::OutputJob && &d.path == name)
                })
            });
        }
        if names.is_empty() && !self.missing.open {
            if let Some(msg) = &self.missing.issue {
                egui::Panel::top("source problem").show(ui, |ui| {
                    ui.colored_label(Color32::LIGHT_RED, format!("Messages · {msg}"));
                });
            }
            return false;
        }
        if refresh
            || self
                ._host
                .as_ref()
                .is_some_and(|h| Some(h.engine.lock().unwrap().revision()) != self.revision)
        {
            let old = self.revision;
            self.refresh();
            if old != self.revision {
                self.missing.plan = None;
                self.missing.inspection.clear();
                self.missing.message = "Session updated. Review repairs again.".into();
            }
        }
        let Some(state) = &self.state else {
            return false;
        };
        let required = state
            .manifest
            .documents
            .iter()
            .any(|d| names.contains(&d.path) && d.kind != eda_model::DocumentKind::OutputJob);
        if !required && !self.missing.open {
            egui::Panel::top("missing attachments").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "Messages · Unavailable files · {}",
                        names.iter().cloned().collect::<Vec<_>>().join(", ")
                    ));
                    self.missing.open = ui.button("Repair…").clicked();
                });
            });
            return false;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let mut close = None;
        if ui.input(|i| i.viewport().close_requested()) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            close = Some(group::Scope::Exit);
        }
        if self.group_dialog(ui.ctx()) {
            return true;
        }
        let host = self._host.as_ref().unwrap();
        let state = self.state.as_ref().unwrap();
        let path = &self.client.record.manifest_path;
        let mut p = std::mem::take(&mut self.missing);
        let names = &names;
        let mut apply = false;
        let mut raise = None;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Projects");
                for a in self.editors() {
                    if ui
                        .selectable_label(
                            a.session() == self.session(),
                            a.client.record.manifest_path.display().to_string(),
                        )
                        .clicked()
                    {
                        raise = Some(a.session());
                    }
                }
                if ui.button("Close Project").clicked() {
                    close = Some(group::Scope::Project(self.session()));
                }
            });
            if required {
                ui.strong("Read-only · Restore required sources before editing or publishing.");
            }
            ui.label(
                "Messages · Right-click a missing document to repair it. F5 refreshes the list.",
            );
            if let Some(issue) = &p.issue {
                ui.colored_label(Color32::LIGHT_RED, issue);
            }
            for name in names {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    format!(
                        "Missing or replaced · {}",
                        path.with_file_name(name).display()
                    ),
                );
            }
            ui.separator();
            ui.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .id_salt("missing tree")
                    .show(&mut cols[0], |ui| {
                        ui.strong(&state.manifest.name);
                        for name in names {
                            p.row(ui, path, name, names);
                        }
                        if ui.button("Add Existing to Project…").clicked()
                            && let Some(file) = rfd::FileDialog::new()
                                .set_directory(path.parent().unwrap())
                                .pick_file()
                        {
                            p.offer(
                                names
                                    .iter()
                                    .find(|n| path.with_file_name(n) == file)
                                    .context(
                                        "Choose the original missing path or use Update File Path",
                                    )
                                    .and_then(|name| Choice::file(path, name, &file)),
                            );
                        }
                        ui.separator();
                        ui.strong("Available documents · Inspect");
                        for name in state
                            .manifest
                            .documents
                            .iter()
                            .map(|d| &d.path)
                            .chain(state.manifest.attachments.values())
                            .filter(|n| !names.contains(*n))
                        {
                            if ui.selectable_label(&p.selection == name, name).clicked()
                                && let Err(e) = p.inspect(path, state, name)
                            {
                                p.message = format!("{e:#}");
                            }
                        }
                    });
                cols[1].with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    egui::ScrollArea::vertical()
                        .id_salt("missing review")
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            if let Some(choice) = &p.replace {
                                ui.strong(format!(
                                    "Replace missing document with {}?",
                                    choice.name
                                ));
                                ui.label(&choice.summary);
                                if ui.button("Yes").clicked() {
                                    let c = p.replace.take().unwrap();
                                    p.add(c);
                                }
                                if ui.button("No").clicked() {
                                    p.replace = None;
                                }
                            }
                            ui.heading("Pending repairs");
                            let count = p.choices.len();
                            p.choices.retain(|name, c| {
                                ui.strong(name);
                                ui.label(&c.summary);
                                !ui.push_id(name, |ui| ui.button("Undo choice"))
                                    .inner
                                    .clicked()
                            });
                            if count != p.choices.len() {
                                p.plan = None;
                            }
                            if !p.message.is_empty() {
                                ui.colored_label(Color32::LIGHT_RED, &p.message);
                            }
                            if ui
                                .add_enabled(
                                    !p.choices.is_empty() && p.replace.is_none(),
                                    egui::Button::new("Review repairs"),
                                )
                                .clicked()
                            {
                                p.message.clear();
                                match self.revision.context("Unavailable revision").and_then(
                                    |rev| {
                                        host.review_missing(
                                            rev,
                                            p.choices.values().cloned().collect(),
                                        )
                                    },
                                ) {
                                    Ok(plan) => p.plan = Some(plan),
                                    Err(e) => {
                                        p.plan = None;
                                        p.message = format!("Cannot apply · {e:#}");
                                    }
                                }
                            }
                            if ui.button("Cancel repairs").clicked()
                                || ui.input(|i| i.key_pressed(egui::Key::Escape))
                            {
                                p = Panel::default();
                            }
                            if let Some(plan) = &p.plan {
                                for n in &plan.notes {
                                    ui.label(n);
                                }
                                apply = ui.button("Apply repairs").clicked();
                            }
                            if !p.inspection.is_empty() && !names.contains(&p.selection) {
                                ui.heading(format!("{} · session view", p.selection));
                                if ui.button("Extract saved copy…").clicked()
                                    && let Err(e) = p.extract(path)
                                {
                                    p.message = format!("{e:#}");
                                }
                                ui.add(
                                    egui::TextEdit::multiline(&mut p.inspection.as_str())
                                        .code_editor()
                                        .desired_width(f32::INFINITY),
                                );
                            }
                        });
                });
            });
        });
        if apply {
            match host.apply_missing(&p.plan.take().unwrap()) {
                Ok(()) => {
                    self.refresh();
                    self.status = self
                        .reserve_members()
                        .map_or_else(|e| e.to_string(), |_| "Repairs applied".into());
                    p = Panel::default();
                }
                Err(e) => {
                    p.message = format!("Repair stopped · check returned files and retry · {e:#}")
                }
            }
        }
        self.missing = p;
        if let Some(scope) = close {
            self.begin_group_review(ui.ctx(), scope);
        }
        if let Some(id) = raise {
            self.group.raise = Some(id);
            self.finish_activation();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::undo::Origin;
    use eda_format::project_io;
    #[test]
    fn missing_external_edit_before_loss_and_returning_attachment() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().canonicalize()?.join("Test.edaproj");
        let mut s = project_io::load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
        )?;
        let attachment = path.with_file_name("Drawing.pdf");
        s.manifest
            .attachments
            .insert(Id::new_v4(), "Drawing.pdf".into());
        s.manifest.sync_display_order();
        project_io::save_all(&path, &s)?;
        let host = Host::prepare_repairable(&path)?;
        host.activate();
        let mut app = DesktopApp::new(Client::attach_as(&path, Origin::Desktop)?, Some(host));
        let c = Client::attach_as(&path, Origin::Mcp)?;
        let rev = app.revision.unwrap();
        let r = c.execute(
            rev,
            eda_engine::Command::SetComponentValues {
                component_ids: vec![
                    s.schematic
                        .components
                        .iter()
                        .find(|c| c.designator == "J1")
                        .unwrap()
                        .id,
                ],
                value: "Draft".into(),
            },
        )?;
        assert_eq!(r.error_message, None);
        let f = path.with_file_name("IO.edasch");
        let bytes = std::fs::read(&f)?;
        std::fs::remove_file(&f)?;
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ui| {
            assert!(app.missing_panel(ui));
        })
        .textures_delta
        .clear();
        assert_eq!(app.revision, Some(r.project_revision));
        std::fs::write(&f, bytes)?;
        assert!(app.matching_replacement(&f));
        app.missing.replace = None; // No leaves the returned member pending.
        assert!(app.matching_replacement(&f));
        let choice = app.missing.replace.take().unwrap();
        let h = app._host.as_ref().unwrap();
        assert!(h.review_missing(rev, vec![choice.clone()]).is_err());
        h.apply_missing(&h.review_missing(app.revision.unwrap(), vec![choice])?)?;
        assert!(!h.engine.lock().unwrap().dirty_documents().is_empty());
        std::fs::write(&attachment, b"%PDF-1.7")?;
        assert!(app.matching_replacement(&attachment));
        assert!(app.missing.replace.is_some());
        assert_eq!(c.request(Operation::SaveAll)?.error_message, None);
        assert!(
            app._host
                .as_ref()
                .unwrap()
                .missing_files()
                .contains("Drawing.pdf")
        );
        let host = app._host.as_ref().unwrap();
        let rev = host.engine.lock().unwrap().revision();
        host.apply_missing(&host.review_missing(rev, vec![app.missing.replace.take().unwrap()])?)?;
        assert!(host.missing_files().is_empty());
        assert!(
            project_io::load_project(&path)?
                .schematic
                .components
                .iter()
                .any(|c| c.value == "Draft")
        );
        Ok(())
    }
}
