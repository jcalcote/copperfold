use super::*;
use crate::desktop::surface;

struct Rename {
    tab: Tab,
    revision: ProjectRevision,
    stem: String,
    suffix: String,
    focus: bool,
    error: String,
}

struct DefaultRecovery {
    pcb: bool,
    job: bool,
    revision: ProjectRevision,
    child: Option<(Id, String, Point)>,
    error: String,
    standard: sheet_page::PageFormat,
}

pub(super) struct Documents {
    pub nav: navigation::Navigation,
    recovery: Option<DefaultRecovery>,
    job_review: Option<(ProjectRevision, templates::JobReview, bool)>,
    naming: Option<Naming>,
    pub coupled_job: Option<Id>,
    pub pending: std::collections::BTreeMap<Id, bool>,
    rename: Option<Rename>,
    pub full_schematic: Option<eda_model::Schematic>,
    pub hierarchy: super::hierarchy::HierarchyUi,
    pub tabs: Vec<Tab>,
    pub focus: Option<Tab>,
    pub selections: HashMap<Tab, Vec<Id>>,
    pub dirty: HashSet<Id>,
    pub(super) exiting: bool,

    pub project_closed: bool,
}

impl Default for Documents {
    fn default() -> Self {
        Self {
            nav: Default::default(),
            full_schematic: None,
            hierarchy: Default::default(),
            tabs: vec![Tab::Schematic],
            focus: Some(Tab::Schematic),
            selections: Default::default(),
            dirty: Default::default(),
            naming: None,
            recovery: None,
            job_review: None,
            coupled_job: None,
            pending: Default::default(),
            rename: None,
            exiting: false,

            project_closed: false,
        }
    }
}

impl DesktopApp {
    pub(super) fn document_id(&self, tab: Tab) -> Option<Id> {
        self.state
            .as_ref()
            .map(|s| match tab {
                Tab::Schematic => self
                    .documents
                    .full_schematic
                    .as_ref()
                    .map_or(s.schematic.id, |sch| sch.id),
                Tab::Child(id) => {
                    if s.manifest
                        .documents
                        .iter()
                        .any(|d| d.id == id && d.kind == DocumentKind::Schematic)
                    {
                        id
                    } else {
                        Id::nil()
                    }
                }
                Tab::Symbols => s.symbols.id,
                Tab::Footprints => s.footprints.id,
                Tab::Pcb => s.pcb.id,
                Tab::Bom => s.active_bom.as_ref().map_or(Id::nil(), |d| d.id),
                Tab::OutputJob => s.output_job.id,
                Tab::Drawing(id) => {
                    if s.drawings.contains_key(&id) {
                        id
                    } else if s.drawings.is_empty() && self.drawing_index(id).is_some() {
                        s.output_job.id
                    } else {
                        Id::nil()
                    }
                }
            })
            .filter(|id| !id.is_nil())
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
        if let Tab::Child(id) = tab
            && let Some(full) = &self.documents.full_schematic
            && let Some(sheet) = full.sheets.iter().find(|s| full.file_id(s) == id)
            && let Some(parent) = full
                .sheets
                .iter()
                .find(|s| s.symbols.iter().any(|sym| sym.child == sheet.id))
        {
            let parent_tab = parent.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
            label = format!("{label}  (from {})", self.document_name(parent_tab));
        }
        if let Some(d) = self.state.as_ref().and_then(|s| {
            s.manifest
                .documents
                .iter()
                .find(|d| Some(d.id) == self.document_id(tab))
        }) && let Some(badge) = self.git.badge(&d.path)
        {
            label.push_str(&format!("  [{badge}]"));
        }
        let row = self.member_row(ui, EditorView::Document(tab), label);
        membership::context(&row, |ui| {
            self.member_actions(ui, EditorView::Document(tab));
            if ui.button("Remove from Project…").clicked() {
                if let Some(id) = self.document_id(tab) {
                    self.review_remove(vec![id]);
                }
                ui.close();
            }

            if self.documents.tabs.contains(&tab) {
                self.snapshot_menu(ui, tab);
            }
            let mut rename = !self.unnamed(tab) && ui.button("Rename…").clicked();
            ui.menu_button("History & Version Control", |ui| {
                if !self.unnamed(tab) && !matches!(tab, Tab::Drawing(_)) {
                    rename |= ui.button("Rename…").clicked();
                }
                self.git.menu(ui);
            });
            if rename {
                ui.close();
                if self.flush_drawing()
                    && let Some(revision) = self.revision
                {
                    let name = self.document_name(tab);
                    let name = file_name(&name);
                    let (stem, suffix) = if let Some((stem, ext)) = name.rsplit_once('.') {
                        (stem.to_owned(), format!(".{ext}"))
                    } else {
                        return;
                    };
                    self.documents.rename = Some(Rename {
                        tab,
                        revision,
                        stem,
                        suffix,
                        focus: true,
                        error: String::new(),
                    });
                }
            }
        });
    }

    pub(super) fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.documents.rename.take() else {
            return;
        };
        let mut cancel = false;
        let mut ok = false;
        let response = surface::dialog(ctx, "rename document").show(ctx, |ui| {
            ui.heading("Rename");
            ui.label(self.document_name(edit.tab));
            ui.horizontal(|ui| {
                let field = ui.text_edit_singleline(&mut edit.stem);
                if edit.focus {
                    field.request_focus();
                    if let Some(mut state) = egui::TextEdit::load_state(ctx, field.id) {
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(edit.stem.chars().count()),
                            )));
                        state.store(ctx, field.id);
                    }
                    edit.focus = false;
                }
                ui.label(&edit.suffix);
            });
            ui.small("Renames the file on disk and updates the project immediately.");
            if !edit.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &edit.error);
            }
            ui.horizontal(|ui| {
                ok = ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || response.should_close() {
            return;
        }
        if ok {
            match self.apply_rename(&edit) {
                Ok(()) => return,
                Err(e) => edit.error = e.to_string(),
            }
        }
        self.documents.rename = Some(edit);
    }

    fn apply_rename(&mut self, edit: &Rename) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.revision == Some(edit.revision),
            "Project changed. Reopen Rename."
        );
        let name = format!("{}{}", edit.stem, edit.suffix);
        if file_name(&self.document_name(edit.tab)) == name {
            return Ok(());
        }
        anyhow::ensure!(!edit.stem.trim().is_empty(), "Enter a name");
        {
            if let Tab::Drawing(id) = edit.tab
                && let Some(i) = self.drawing_index(id)
                && let Some(s) = &self.state
                && s.drawings.is_empty()
            {
                let book = eda_engine::publishing::Book::read(s)?;
                anyhow::ensure!(
                    book.documents.get(i).is_some()
                        && self.execute_result(Command::SetDocumentation {
                            book: serde_json::json!(book)
                        }),
                    "{}",
                    self.status
                );
            }
            let document_id = self
                .document_id(edit.tab)
                .ok_or_else(|| anyhow::anyhow!("Document missing"))?;
            let expected_revision = self.revision.unwrap_or(edit.revision);
            let stem = edit.stem.clone();
            let response = self.client.request(Operation::RenameDocument {
                document_id,
                expected_revision,
                stem,
            })?;
            if let Some(message) = response.error_message {
                anyhow::bail!(message);
            }
            self.git.refresh = true;
            self.refresh();
            self.status = response
                .result
                .and_then(|r| r["warning"].as_str().map(String::from))
                .unwrap_or_else(|| format!("Renamed to {name}"));
        }
        Ok(())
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

    pub(super) fn close_project_documents_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("Close Project Documents").clicked() {
            self.close_project_documents(ui.ctx());
            ui.close();
        }
    }
    pub(super) fn close_project_documents(&mut self, _ctx: &egui::Context) {
        self.group.close = Some(group::Scope::Documents(Some(self.session())));
    }
    pub(super) fn project_close_menu(&mut self, ui: &mut egui::Ui) {
        self.close_project_documents_button(ui);
        if ui.button("Close Project").clicked() {
            self.group.close = Some(group::Scope::Project(self.session()));
            ui.close();
        }
    }
    pub(super) fn start_close(&mut self, _ctx: &egui::Context, target: Tab) {
        if !self.closing() && self.can_activate() && self.document_status().is_some() {
            if self
                .document_id(target)
                .is_some_and(|id| !self.documents.dirty.contains(&id))
            {
                self.finish_close(target)
            } else {
                self.review_selection(vec![EditorView::Document(target)], false);
            }
        }
    }

    pub(super) fn finish_close(&mut self, tab: Tab) {
        if tab == Tab::Bom {
            self.bom_editor = Default::default();
        }
        self.documents.selections.remove(&tab);
        self.documents.nav.cameras.remove(&tab);
        if let Tab::Drawing(id) = tab {
            self.documents.nav.drawing_views.remove(&id);
        }
        self.documents.tabs.retain(|&t| t != tab);
        self.closed_view(EditorView::Document(tab));
    }
    pub(super) fn document_keys(&mut self, ui: &mut egui::Ui) {
        if self.documents.tabs.is_empty() {
            return;
        }
        if free::exact_key(ui, egui::Key::S, |m| m.ctrl && !m.alt && !m.shift) {
            if self.variants.open
                && let Some(s) = &self.state
            {
                self.request(Operation::SaveDocument {
                    document_id: s.manifest.id,
                });
                return;
            }
            self.save_tab(self.tab);
        }
    }

    pub(super) fn closing(&self) -> bool {
        self.documents.naming.is_some()
    }

    pub(super) fn window_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.documents.exiting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.group.close = Some(group::Scope::Exit);
        }
    }
}

struct Naming {
    activate: Option<Tab>,
    revision: ProjectRevision,
    save: Vec<Id>,
    fields: Vec<(Id, String, String)>,
    error: String,
    focus: bool,
}

impl DesktopApp {
    pub(super) fn new_documents(&mut self, ui: &mut egui::Ui) {
        for (kind, label, tab) in [
            (DocumentKind::Schematic, "Schematic", Tab::Schematic),
            (DocumentKind::Pcb, "PCB", Tab::Pcb),
            (DocumentKind::OutputJob, "Output Job File", Tab::OutputJob),
        ] {
            if ui.button(label).clicked() {
                ui.close();
                if !self.flush_drawing() || !self.finish_label_name() {
                    return;
                }
                let Some(expected_revision) = self.revision else {
                    return;
                };
                if kind == DocumentKind::Schematic {
                    self.create_sheet(None);
                } else if kind == DocumentKind::Pcb {
                    match preferences::Preferences::load().and_then(|p| p.templates.new_board()) {
                        Ok(Some(board)) => self.request_root(
                            Operation::AddPcbDefault {
                                expected_revision,
                                board: Box::new(board),
                            },
                            tab,
                            label,
                        ),
                        Ok(None) => self.add_root(expected_revision, kind, tab, label, None),
                        Err(e) => {
                            self.documents.recovery = Some(DefaultRecovery {
                                pcb: true,
                                job: false,
                                revision: expected_revision,
                                child: None,
                                error: format!("{e:#}"),
                                standard: Default::default(),
                            })
                        }
                    }
                } else {
                    let review = preferences::Preferences::load()
                        .and_then(|p| p.templates.new_job())
                        .and_then(|review| {
                            if let Some(r) = &review {
                                eda_engine::job_default::validate(&r.job, self.state.as_ref())?;
                            }
                            Ok(review)
                        });
                    match review {
                        Ok(Some(r)) => {
                            self.documents.job_review = Some((expected_revision, r, false))
                        }
                        Ok(None) => self.add_root(expected_revision, kind, tab, label, None),
                        Err(e) => self.job_error(expected_revision, e),
                    }
                }
            }
        }
        if self.state.is_some() && ui.button("ActiveBOM Document…").clicked() {
            self.new_bom();
            ui.close();
        }
        if self.state.is_some() && ui.button("Draftsman Document…").clicked() {
            self.begin_draftsman();
            ui.close();
        }
    }

    pub(super) fn create_sheet(&mut self, child: Option<(Id, String, Point)>) {
        let Some(revision) = self.revision else {
            return;
        };
        let mut standard = self.preferences.new_sheet.clone();
        let result = preferences::Preferences::load().and_then(|saved| {
            standard = saved.new_sheet;
            saved.templates.new_schematic(&standard)
        });
        match result {
            Ok(page) => self.install_sheet(revision, child, page),
            Err(e) => {
                self.documents.recovery = Some(DefaultRecovery {
                    pcb: false,
                    job: false,
                    revision,
                    child,
                    error: format!("{e:#}"),
                    standard,
                })
            }
        }
    }

    fn job_error(&mut self, revision: ProjectRevision, e: anyhow::Error) {
        self.documents.recovery = Some(DefaultRecovery {
            job: true,
            pcb: false,
            revision,
            child: None,
            error: format!("{e:#}"),
            standard: Default::default(),
        });
    }
    fn review_job(&mut self, ctx: &egui::Context) {
        let Some((revision, mut review, mut confirmed)) = self.documents.job_review.take() else {
            return;
        };
        let Some(s) = &self.state else { return };
        if self.revision != Some(revision) {
            self.status =
                "Project changed. Add the Output Job File again to review the current stack."
                    .into();
            return;
        }
        let mut add = false;
        let mut cancel = false;
        let dialog = surface::dialog(ctx, "map job layers").show(ctx, |ui| {
            ui.set_width(540.);
            ui.heading("Add Output Job File");
            let ready = egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() * 0.68)
                .show(ui, |ui| review.map_layers(ui, s))
                .inner;
            ui.checkbox(
                &mut confirmed,
                "I confirm the layer mappings for every job and print",
            );
            ui.horizontal(|ui| {
                add = ui
                    .add_enabled(ready && confirmed, egui::Button::new("Add Output Job File"))
                    .clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || dialog.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if add {
            match review.verify() {
                Ok(()) => self.request_root(
                    Operation::AddJobDefault {
                        expected_revision: revision,
                        job: Box::new(review.job),
                    },
                    Tab::OutputJob,
                    "Output Job File",
                ),
                Err(e) => self.job_error(revision, e),
            }
        } else {
            self.documents.job_review = Some((revision, review, confirmed));
        }
    }
    pub(super) fn sheet_recovery(&mut self, ctx: &egui::Context) {
        self.review_job(ctx);
        let Some(r) = self.documents.recovery.as_ref() else {
            return;
        };
        let mut fallback = false;
        let mut preferences = false;
        let mut cancel = false;
        let dialog = surface::dialog(ctx, "document default").show(ctx, |ui| {
            ui.set_width(360.);
            ui.heading(if r.job {
                "Output Job default unavailable"
            } else if r.pcb {
                "PCB default unavailable"
            } else {
                "Schematic default unavailable"
            });
            ui.label(&r.error);
            ui.label(
                "Review the default in Preferences and retry, or use standard settings this time.",
            );
            ui.horizontal_wrapped(|ui| {
                preferences = ui.button("Preferences…").clicked();
                fallback = ui.button("Use standard settings").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if preferences
            || fallback
            || cancel
            || dialog.should_close()
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            let r = self.documents.recovery.take().unwrap();
            if preferences {
                self.open_template_preferences();
            } else if fallback && r.job {
                self.add_root(
                    r.revision,
                    DocumentKind::OutputJob,
                    Tab::OutputJob,
                    "Output Job File",
                    None,
                );
            } else if fallback && r.pcb {
                self.add_root(r.revision, DocumentKind::Pcb, Tab::Pcb, "PCB", None);
            } else if fallback {
                self.install_sheet(r.revision, r.child, r.standard.defaults());
            }
        }
    }

    fn install_sheet(
        &mut self,
        revision: ProjectRevision,
        child: Option<(Id, String, Point)>,
        page: eda_model::schematic::SheetDefaults,
    ) {
        if self.revision != Some(revision) {
            self.status = "Project changed. Retry schematic creation.".into();
            return;
        }
        if let Some((parent, name, position)) = child {
            if self.execute_result(Command::AddFormattedChildSheet {
                parent,
                name: name.clone(),
                position: coordinate(position),
                page: Box::new(page),
            }) && let Some((file, _)) = self
                .documents
                .full_schematic
                .as_ref()
                .and_then(|s| {
                    s.sheets
                        .iter()
                        .find(|p| p.name == name.trim() && p.file.is_some())
                })
                .and_then(|p| p.file)
            {
                self.select_tab(Tab::Child(file));
            }
        } else {
            self.add_root(
                revision,
                DocumentKind::Schematic,
                Tab::Schematic,
                "Schematic",
                Some(Box::new(page)),
            );
        }
    }
    fn add_root(
        &mut self,
        expected_revision: ProjectRevision,
        kind: DocumentKind,
        tab: Tab,
        label: &str,
        page: Option<Box<eda_model::schematic::SheetDefaults>>,
    ) {
        self.request_root(
            Operation::AddDocument {
                kind,
                expected_revision,
                name: None,
                page,
            },
            tab,
            label,
        );
    }
    fn request_root(&mut self, operation: Operation, tab: Tab, label: &str) {
        match self.client.request(operation) {
            Ok(r) if r.error_code.is_none() => {
                let previous = self.documents.pending.clone();
                self.refresh();
                let tab = if tab == Tab::Schematic {
                    self.members()
                        .into_iter()
                        .find_map(|m| match m.view {
                            EditorView::Document(t @ Tab::Child(id))
                                if self.documents.pending.contains_key(&id)
                                    && !previous.contains_key(&id) =>
                            {
                                Some(t)
                            }
                            _ => None,
                        })
                        .unwrap_or(tab)
                } else {
                    tab
                };
                self.select_tab(tab);
                if tab == Tab::OutputJob {
                    self.inspected_output = None;
                    self.output_result = None;
                    self.output_generated_dir = None;
                    self.output_ui = Default::default();
                }
                self.status = format!(
                    "Added {label}. Save As to name all new documents and save project settings together."
                );
            }
            Ok(r) => self.status = r.error_message.unwrap_or_default(),
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn unnamed(&self, tab: Tab) -> bool {
        self.document_id(tab)
            .is_some_and(|id| self.documents.pending.get(&id) == Some(&true))
    }
    pub(super) fn name_before_save(&mut self, deps: &[Id]) -> bool {
        let Some(revision) = self.revision else {
            return false;
        };
        if !deps
            .iter()
            .any(|id| self.documents.pending.contains_key(id))
        {
            return false;
        }
        let save = deps.to_vec();
        let Some(s) = &self.state else {
            return false;
        };
        let fields: Vec<_> = s
            .manifest
            .documents
            .iter()
            .filter(|d| self.documents.pending.get(&d.id) == Some(&true))
            .filter_map(|d| {
                let (name, ext) = d.path.rsplit_once('.')?;
                Some((d.id, name.to_string(), format!(".{ext}")))
            })
            .collect();
        if fields.is_empty() {
            return false;
        }
        self.documents.naming = Some(Naming {
            activate: None,
            revision,
            save,
            fields,
            error: String::new(),
            focus: true,
        });
        true
    }
    pub(super) fn naming_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.documents.naming.take() else {
            return;
        };
        let root = self.client.record.manifest_path.parent().unwrap();
        let mut save = false;
        let mut cancel = false;
        let r=surface::dialog(ctx,"first save").show(ctx,|ui|{
            ui.heading("Save As");
            ui.set_max_width(480.);
            if self.documents.coupled_job.is_some() && let Some(s)=&self.state {
                ui.label("Includes changes to the Output Job. Full selections expand to all copper layers. Check subsets before release.");
                let job=&s.output_job;
                egui::ScrollArea::vertical().max_height(84.).show(ui,|ui|{
                    for j in std::iter::once(job).chain(job.layout.iter().flat_map(|l|l.inactive.iter().map(|(_,j)|j))){
                        let layers=j.gerber_layers.iter().filter(|key|eda_model::Layer::from_plot(key).is_some()).cloned().collect::<Vec<_>>();
                        ui.small(format!("{} · {}",j.name,if layers.is_empty(){"No copper selected".into()}else{layers.join(", ")}));
                    }
                });
            }
            ui.label("All new documents, their libraries and project settings will be saved together. Choose names relative to the project folder.");
            ui.small(root.display().to_string());
            if let Some(s)=&self.state{
                for d in &s.manifest.documents{
                    if form.save.contains(&d.id) && !form.fields.iter().any(|f|f.0==d.id){ui.small(format!("Also saving {}",d.path));}
                }
            }
            for (id,name,suffix) in &mut form.fields {
                ui.push_id(*id,|ui|ui.horizontal(|ui|{
                    let field=ui.text_edit_singleline(name);
                    if form.focus {
                        field.request_focus();
                        if let Some(mut st)=egui::TextEdit::load_state(ctx,field.id){
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0),egui::text::CCursor::new(name.chars().count()))));
                            st.store(ctx,field.id);
                        }
                        form.focus=false;
                    }
                    ui.label(suffix.as_str());
                    if ui.button("Browse…").clicked() && let Some(p)=rfd::FileDialog::new().set_directory(root).set_file_name(format!("{name}{suffix}")).add_filter(suffix.as_str(),&[&suffix[1..]]).save_file(){
                        if let Some(relative)=p.strip_prefix(root).ok().and_then(|p|p.to_str()){
                            *name=relative.strip_suffix(suffix.as_str()).unwrap_or(relative).replace('\\',"/");
                            form.error.clear();
                        }else{form.error="Choose a file inside this project.".into();}
                    }
                }));
            }
            if !form.error.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&form.error);}
            ui.horizontal(|ui|{
                save=ui.button("Save").clicked()||ui.input(|i|i.key_pressed(egui::Key::Enter));
                cancel=ui.button("Cancel").clicked();
            });
        });
        if cancel || r.should_close() {
            return;
        }
        if save {
            let names = form
                .fields
                .iter()
                .map(|(id, stem, _)| (*id, stem.clone()))
                .collect();
            match self.client.request(Operation::SaveNamed {
                expected_revision: form.revision,
                save: form.save.clone(),
                discard: vec![],
                names,
            }) {
                Ok(r) if r.error_code.is_none() => {
                    self.git.refresh = true;
                    self.refresh();
                    if let Some(tab) = form.activate {
                        self.show_owner();
                        self.select_tab(tab);
                    }
                    let mut paths = vec![self.client.record.manifest_path.clone()];
                    if let Some(s) = &self.state {
                        paths.extend(
                            s.manifest
                                .documents
                                .iter()
                                .filter(|d| form.save.contains(&d.id))
                                .map(|d| self.client.record.manifest_path.with_file_name(&d.path)),
                        );
                    }
                    self.status = format!(
                        "Saved {}",
                        paths
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );

                    return;
                }
                Ok(r) => form.error = r.error_message.unwrap_or_default(),
                Err(e) => form.error = e.to_string(),
            }
        }
        self.documents.naming = Some(form);
    }
}

pub(super) fn confirm_copy(path: &std::path::Path, kind: usize, external: bool) -> bool {
    let needs = [
        "Matching symbol and footprint libraries, linked sheets and project settings",
        "Matching project rules, footprint library and linked models",
        "Companion footprint library and linked models",
        "Companion symbol library and linked models",
        "Inspection only. BOM reports need the source project and component data",
        "Inspection only. Drawing views need the linked board and project",
        "Inspection only. The whole job file includes all job definitions. Generation needs the project, source documents and job inputs",
    ];
    let title = if external {
        "Outside project · Save Copy As instead?"
    } else {
        "Save standalone file?"
    };
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(format!(
            "{}\n\nRequired for reuse\n{}.",
            path.display(),
            needs[kind]
        ))
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show()
        == rfd::MessageDialogResult::Ok
}

impl DesktopApp {
    pub(super) fn snapshot_menu(&mut self, ui: &mut egui::Ui, tab: Tab) {
        for (label, copy) in [("Save As…", false), ("Save Copy As…", true)] {
            if ui.button(label).clicked() {
                self.group.snapshot = Some((tab, copy));
                ui.close();
            }
        }
    }
    pub(super) fn snapshot_busy(&self) -> bool {
        self.tool != Tool::Select
            || self.dragging
            || self.free.gesture()
            || self.documents.hierarchy.gesture()
            || (matches!(self.tab, Tab::Drawing(_))
                && self.draftsman.as_ref().is_some_and(|e| e.gesture()))
    }
    pub(super) fn run_snapshot(&mut self, session: Id, tab: Tab, copy: bool) {
        self.status.clear();
        if self.snapshot_busy() {
            self.open_feedback("Finish or cancel the current command before saving.".into());
            return;
        }
        if !self.can_activate() {
            self.open_feedback(self.status.clone());
            return;
        }
        let Some(owner) = self.owner_mut(session) else {
            return;
        };
        owner.status.clear();
        if let Err(e) = owner.choose_snapshot(tab, copy) {
            self.status = format!("{e:#}");
            self.open_feedback(self.status.clone());
        }
    }
    fn choose_snapshot(&mut self, tab: Tab, copy: bool) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        ensure!(
            self.documents.tabs.contains(&tab),
            "Open the document first"
        );
        ensure!(
            !self.snapshot_busy() && self.can_activate(),
            "Finish or cancel the current command before saving."
        );
        if self.unnamed(tab) && !copy {
            self.save_tab(tab);
            if let Some(form) = &mut self.documents.naming {
                form.activate = Some(tab)
            }
            return Ok(());
        }
        let expected_revision = self.revision.context("Project unavailable")?;
        let document_id = self.document_id(tab).context("Missing document")?;
        let state = self.state.as_ref().context("Project unavailable")?;
        let doc = state
            .manifest
            .documents
            .iter()
            .find(|d| d.id == document_id)
            .context("Missing member")?;
        ensure!(
            !matches!(tab, Tab::Drawing(_)) || doc.kind == DocumentKind::Drawing,
            "Save the embedded drawing as a project drawing first"
        );
        let project = &self.client.record.manifest_path;
        let source = project.with_file_name(&doc.path);
        let kind = free::TYPES
            .iter()
            .position(|(ext, _)| {
                source
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case(ext))
            })
            .context("Unsupported native document")?;
        let (ext, description) = free::TYPES[kind];
        let Some(mut destination) = rfd::FileDialog::new()
            .set_title(if copy { "Save Copy As" } else { "Save As" })
            .set_directory(source.parent().unwrap())
            .add_filter(description, &[ext])
            .save_file()
        else {
            return Ok(());
        };
        if destination.extension().is_none() {
            destination.set_extension(ext);
        }
        ensure!(
            destination
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext)),
            "Choose a .{ext} filename"
        );
        if !copy && destination.as_os_str() == source.as_os_str() {
            ensure!(
                self.document_status() == Some(expected_revision),
                "Project changed. Reopen Save As."
            );
            self.save_tab(tab);
            return Ok(());
        }
        let external = !destination.starts_with(project.parent().unwrap());
        if copy || external {
            if !confirm_copy(&destination, kind, external && !copy) {
                return Ok(());
            }
        } else {
            let note = if tab == Tab::OutputJob {
                "All job definitions share this file.\n"
            } else {
                ""
            };
            let extra = if matches!(tab, Tab::Drawing(_)) {
                state
                    .manifest
                    .documents
                    .iter()
                    .filter(|d| {
                        d.kind == DocumentKind::Drawing
                            && d.id != document_id
                            && self.documents.dirty.contains(&d.id)
                    })
                    .map(|d| format!("\nOther new drawings save together if unnamed · {}", d.path))
                    .collect::<String>()
            } else {
                String::new()
            };
            let message = format!(
                "{note}Save {} as {} and immediately save its new link in {}? The original file stays on disk.{extra}",
                source.display(),
                destination.display(),
                project.display()
            );
            if rfd::MessageDialog::new()
                .set_title("Save As")
                .set_description(message)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                != rfd::MessageDialogResult::Ok
            {
                return Ok(());
            }
        }
        let copy = copy || external;
        let response = self.client.request(Operation::SaveSnapshot {
            document_id,
            destination: destination.clone(),
            copy,
            expected_revision,
        })?;
        if let Some(message) = response.error_message {
            anyhow::bail!(message)
        }
        if !copy {
            self.git.refresh = true;
            self.refresh();
            ensure!(
                self.state
                    .as_ref()
                    .is_some_and(|s| s.manifest.documents.iter().any(|d| d.id == document_id
                        && self.client.record.manifest_path.with_file_name(&d.path)
                            == destination)),
                "Saved {}. Reopen {} to refresh the editor.",
                destination.display(),
                self.client.record.manifest_path.display()
            );
            self.reserve_members()?;
            self.show_owner();
            self.select_tab(tab);
        }
        self.status = format!("Saved {}", destination.display());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_format::project_io::{load_project, save_all};
    use eda_session::owner::SessionMode;
    #[test]
    fn leaving_secondary_with_unnamed_documents_keeps_primary_dirty() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Secondary.edaproj");
        let initial = eda_engine::fixture::project_only("Secondary");
        save_all(&path, &initial).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let client = Client::attach_as(&path, eda_engine::undo::Origin::Desktop).unwrap();
        let mut view = DesktopApp::new(client, None);
        for kind in [DocumentKind::Schematic, DocumentKind::Pcb] {
            let r = view
                .client
                .request(Operation::AddDocument {
                    kind,
                    expected_revision: view.revision.unwrap(),
                    name: None,
                    page: None,
                })
                .unwrap();
            assert_eq!(r.error_message, None);
            view.refresh();
        }
        let drafts = view.client.snapshot().unwrap();
        let ctx = egui::Context::default();
        view.begin_group_review(&ctx, group::Scope::Project(view.session()));
        view.discard_review(&ctx);
        assert!(view.documents.project_closed);
        drop(view);
        let primary = Client::attach(&path).unwrap();
        assert_eq!(primary.snapshot().unwrap(), drafts);
        let state = host.engine.lock().unwrap();
        assert!(state.pending().values().any(|v| *v));
        assert!(state.dirty_documents().contains(&drafts.pcb.id));
        assert!(state.dirty_documents().contains(&drafts.schematic.id));
        assert_eq!(load_project(&path).unwrap(), initial);
    }

    #[test]
    fn first_save_cancel_then_discard_removes_all_draft_tabs() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Filter.edaproj");
        let initial = eda_engine::fixture::project_only("Filter");
        save_all(&path, &initial).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let client = Client::attach_as(&path, eda_engine::undo::Origin::Desktop).unwrap();
        let mut app = DesktopApp::new(client, Some(host));
        let ctx = egui::Context::default();
        assert!(app.documents.tabs.is_empty());
        for (kind, tab) in [
            (DocumentKind::Schematic, Tab::Schematic),
            (DocumentKind::Pcb, Tab::Pcb),
        ] {
            let r = app
                .client
                .request(Operation::AddDocument {
                    kind,
                    expected_revision: app.revision.unwrap(),
                    name: None,
                    page: None,
                })
                .unwrap();
            assert_eq!(r.error_message, None);
            app.refresh();
            app.select_tab(tab);
            assert!(app.unnamed(tab));
            assert!(app.document_label(tab).ends_with(" *"));
        }
        app.save_tab(Tab::Schematic);
        assert_eq!(app.documents.naming.as_ref().unwrap().fields.len(), 2);
        let before = app.documents.dirty.clone();
        for events in [
            vec![],
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |_| app.naming_dialog(&ctx),
            )
            .textures_delta
            .clear();
        }
        assert!(!app.closing());
        assert_eq!(app.documents.dirty, before);
        assert_eq!(load_project(&path).unwrap(), initial);
        app.start_close(&ctx, Tab::Pcb);
        app.dispatch_group(&ctx);
        app.discard_review(&ctx);
        assert!(app.documents.tabs.is_empty());
        assert!(app.documents.focus.is_none());
        assert!(app.documents.dirty.is_empty());
        assert_eq!(load_project(&path).unwrap(), initial);
    }
}
