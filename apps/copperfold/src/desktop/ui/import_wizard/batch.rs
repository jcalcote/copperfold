//! Keep a complete per-design editor behind the shared navigation strip.
//! A row has its own identity through exclusion and regrouping.
use super::{publication::*, *};
use eda_engine::kicad_project::batch::{Group, groups};

#[derive(Default)]
struct Row {
    path: PathBuf,
    selected: bool,
    include: bool,
    standalone: bool,
    form: ImportWizard,
    draft: Option<Draft>,
    reviewed: bool,
    outcome: String,
}
// Keep per-design edits while leaving Analysis. A fresh scan is still
// mandatory. Only identical evidence and inputs can revive a mapped preview.
struct Draft {
    preview: Arc<Preview>,
    analysis: Option<Arc<Preview>>,
    mapping: mapping::Editor,
    choice: Option<String>,
    libraries: Vec<PathBuf>,
    accept_micro: bool,
    repair: bool,
}
impl Row {
    fn back(&mut self) {
        self.reviewed = false;
        let f = &mut self.form;
        if f.page == Page::Analysis && f.multi {
            if let Some(preview) = f.preview.take() {
                self.draft = Some(Draft {
                    preview,
                    analysis: f.analysis.take(),
                    mapping: std::mem::take(&mut f.mapping),
                    choice: f.choice.clone(),
                    libraries: f.libraries.clone(),
                    accept_micro: f.accept_micro,
                    repair: f.repair,
                });
            }
            let destination = std::mem::take(&mut f.destination);
            let pcb = std::mem::take(&mut f.pcb);
            f.back();
            f.destination = destination;
            f.pcb = pcb;
        } else {
            f.back();
        }
    }
    fn restore(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let f = &mut self.form;
        if f.choice == draft.choice
            && f.libraries == draft.libraries
            && let Ok(old) = draft.preview.report.source_digest()
            && f.preview
                .as_ref()
                .is_some_and(|p| p.report.source_digest().is_ok_and(|new| new == old))
        {
            f.preview = Some(draft.preview);
            f.analysis = draft.analysis;
            f.mapping = draft.mapping;
            f.accept_micro = draft.accept_micro;
            f.repair = draft.repair;
        } else {
            f.error="Inputs changed. Review fresh schematic settings, layer mapping and source acknowledgments. Your output, log and PCB options are retained.".into();
        }
    }
}
#[derive(Default)]
pub(super) struct Batch {
    rows: Vec<Row>,
    active: usize,
    roots: Vec<usize>,
    scanning: Option<JoinHandle<Result<Vec<Group>>>>,
    parent: String,
    preflight: Option<JoinHandle<Result<Vec<Plan>>>>,
    queue: std::collections::VecDeque<Plan>,
    writing: Option<(usize, JoinHandle<Result<Destination>>)>,
    stopping: bool,
    message: String,
}
impl Batch {
    fn sources(&self) -> Vec<(PathBuf, bool)> {
        self.rows
            .iter()
            .filter(|r| r.include)
            .map(|r| (r.path.clone(), r.standalone))
            .collect()
    }
    fn add(&mut self, paths: Vec<PathBuf>, only: bool) -> Result<()> {
        let mut pending = vec![];
        for path in paths {
            Input::detect(&path)?;
            ensure!(
                path.is_file() && !path.is_symlink(),
                "Choose a regular file at {}",
                path.display()
            );
            ensure!(
                !self
                    .rows
                    .iter()
                    .map(|r| &r.path)
                    .chain(&pending)
                    .any(|p| same_file::is_same_file(p, &path).unwrap_or(false)),
                "Already listed · {}",
                path.display()
            );
            pending.push(path);
        }
        for row in &mut self.rows {
            row.selected = false
        }
        for path in pending {
            let source = path.to_str().context("Select a UTF-8 path")?.to_owned();
            self.rows.push(Row {
                path,
                selected: true,
                include: true,
                form: ImportWizard {
                    session: uuid::Uuid::new_v4(),
                    source,
                    schematic_only: only,
                    page: Page::Libraries,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        self.message.clear();
        Ok(())
    }
    fn ready(&mut self, groups: Vec<Group>) {
        let indices = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.include.then_some(i))
            .collect::<Vec<_>>();
        self.roots.clear();
        for group in groups {
            let index = indices[group.index];
            self.roots.push(index);
            let multi = indices.len() > 1;
            let row = &mut self.rows[index];
            let f = &mut row.form;
            if f.pair != group.board || (!f.multi && multi) || f.files != group.files {
                row.reviewed = false;
                row.draft = None;
                f.reset_scan();
                f.page = Page::Libraries;
            }
            f.pair = group.board;
            f.files = group.files;
            f.multi = multi;
        }
        if !self.roots.contains(&self.active) {
            self.active = self.roots[0]
        }
        if self.parent.is_empty() {
            self.parent = self.rows[self.active]
                .path
                .parent()
                .unwrap_or(Path::new(""))
                .display()
                .to_string()
        }
    }
    fn row(&self) -> &Row {
        &self.rows[self.active]
    }
    fn current(&mut self) -> &mut Row {
        &mut self.rows[self.active]
    }
    fn unreviewed(&self) -> Option<usize> {
        self.roots
            .iter()
            .copied()
            .find(|&i| self.rows[i].form.saved.is_none() && !self.rows[i].reviewed)
    }
    pub(super) fn result_action(&self) -> &'static str {
        if self.unreviewed().is_some() {
            "Review"
        } else {
            "Retry"
        }
    }
    fn plans(&self) -> Result<Vec<Plan>> {
        self.roots
            .iter()
            .copied()
            .filter(|&i| self.rows[i].form.saved.is_none())
            .map(|index| {
                let row = &self.rows[index];
                let f = &row.form;
                ensure!(
                    row.reviewed,
                    "Review {} again, starting at {}.",
                    row.path.display(),
                    f.page.title()
                );
                let target = Target::new(Path::new(f.destination.trim()))?;
                ensure!(
                    Some(&target) == f.target.as_ref(),
                    "Destination changed at {}. Review the output folder again.",
                    f.destination
                );
                Ok(Plan {
                    index,
                    target,
                    preview: f.preview.clone().context("Missing preview")?,
                    repair: f.repair,
                    options: f.options.clone(),
                })
            })
            .collect()
    }
    fn choose(&mut self, ui: &mut egui::Ui) -> bool {
        let previous = self.active;
        let position = self
            .roots
            .iter()
            .position(|i| *i == previous)
            .unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Design {} of {}", position + 1, self.roots.len()));
            egui::ComboBox::from_id_salt("batch-current")
                .width(ui.available_width().clamp(115., 400.))
                .selected_text(self.row().path.file_name().unwrap().to_string_lossy())
                .show_ui(ui, |ui| {
                    for &i in &self.roots {
                        let row = &self.rows[i];
                        if row.form.saved.is_none() {
                            ui.selectable_value(
                                &mut self.active,
                                i,
                                format!(
                                    "{} · {}",
                                    row.path.display(),
                                    if row.reviewed {
                                        "Reviewed"
                                    } else {
                                        row.form.page.title()
                                    }
                                ),
                            );
                        }
                    }
                });
        });
        if previous != self.active {
            self.current().form.focused = false;
            self.current().reviewed = false;
            return true;
        }
        false
    }
    fn outcomes(&mut self, ui: &mut egui::Ui) {
        for &i in &self.roots {
            let row = &self.rows[i];
            ui.separator();
            ui.label(format!("{} · {}", row.outcome, row.path.display()));
            if let Some(dest) = &row.form.saved {
                let report = dest.path.with_file_name(&row.form.options.name);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(self.active == i, "Open on Finish")
                        .clicked()
                    {
                        self.active = i
                    }
                    if ui.button("Copy project path").clicked() {
                        ui.ctx().copy_text(dest.path.display().to_string())
                    }
                    if ui.button("Copy report path").clicked() {
                        ui.ctx().copy_text(report.display().to_string())
                    }
                });
                ui.label(dest.path.display().to_string());
                ui.label(report.display().to_string());
            } else {
                ui.label(row.form.destination.trim());
            }
        }
    }
    fn launch(&mut self) -> Result<()> {
        let plans = self.plans()?;
        let sources = self.sources();
        let membership = self
            .roots
            .iter()
            .map(|&i| self.rows[i].form.files.clone())
            .collect::<Vec<_>>();
        let retry = self.has_results();
        ensure!(!plans.is_empty(), "All designs have been published");
        self.stopping = false;
        self.message.clear();
        for p in &plans {
            self.rows[p.index].outcome = "Pending".into()
        }
        self.preflight = Some(std::thread::spawn(move || {
            separate(&plans)?;
            if !retry {
                ensure!(
                    groups(&sources)?
                        .iter()
                        .map(|g| &g.files)
                        .eq(membership.iter()),
                    "Design membership changed. Return to source files and regroup."
                );
            }
            for p in &plans {
                p.preflight()
                    .with_context(|| format!("Check {}", p.target.folder.display()))?
            }
            Ok(plans)
        }));
        Ok(())
    }
    fn select_result(&mut self) {
        if let Some(i) = self
            .roots
            .iter()
            .copied()
            .find(|&i| self.rows[i].form.saved.is_some())
        {
            self.active = i
        }
    }
    fn boundary(&mut self) -> Page {
        if self.stopping {
            for p in self.queue.drain(..) {
                self.rows[p.index].outcome = "Canceled".into()
            }
        }
        if let Some(plan) = self.queue.pop_front() {
            let i = plan.index;
            self.rows[i].outcome = "Writing".into();
            self.writing = Some((i, std::thread::spawn(move || plan.publish())));
            Page::BatchSaving
        } else {
            self.select_result();
            Page::BatchResult
        }
    }
    pub(super) fn saving(&self) -> bool {
        self.writing.is_some() || self.rows.iter().any(|r| r.form.saving.is_some())
    }
    pub(super) fn stop(&mut self) {
        self.stopping = true
    }
    pub(super) fn has_results(&self) -> bool {
        self.rows.iter().any(|r| r.form.saved.is_some())
    }
    pub(super) fn selected(&mut self) -> Option<Destination> {
        self.current().form.saved.take()
    }
}

impl ImportWizard {
    fn reset_scan(&mut self) {
        self.page = Page::Analysis;
        self.back();
        self.target = None;
    }
    pub(super) fn begin_batch(&mut self) {
        if !self.source.trim().is_empty() && !self.append_designs(vec![self.source.trim().into()]) {
            return;
        }
        let sources = self.batch.sources();
        if sources.is_empty() {
            self.error =
                "Include at least one design or remove all rows for libraries only.".into();
            return;
        }
        self.batch.scanning = Some(std::thread::spawn(move || groups(&sources)));
        self.page = Page::Grouping;
    }
    pub(super) fn append_designs(&mut self, paths: Vec<PathBuf>) -> bool {
        match self.batch.add(paths, self.schematic_only) {
            Ok(()) => {
                self.source.clear();
                self.schematic_only = false;
                self.selected = false;
                self.source_preview = None;
                self.error.clear();
                true
            }
            Err(e) => {
                self.error = format!("{e:#}");
                false
            }
        }
    }
    pub(super) fn has_rows(&self) -> bool {
        !self.batch.rows.is_empty()
    }
    pub(super) fn browse_designs(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            match self.batch.add(paths, false) {
                Ok(()) => {
                    self.selected = false;
                    self.error.clear();
                }
                Err(e) => self.error = format!("{e:#}"),
            }
        }
    }
    pub(super) fn highlight(&mut self, index: Option<usize>, toggle: bool) {
        let select =
            |matched: bool, selected: bool| if toggle { matched != selected } else { matched };
        self.selected = select(index.is_none(), self.selected);
        for (i, row) in self.batch.rows.iter_mut().enumerate() {
            row.selected = select(index == Some(i), row.selected);
        }
    }
    pub(super) fn dismiss_chooser(&mut self, ctx: &egui::Context) {
        let form = if self.page == Page::Configuring {
            &mut self.batch.current().form
        } else {
            self
        };
        if form.mapping.choosing
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            form.mapping.choosing = false;
            form.mapping.refocus = true;
        }
    }
    pub(super) fn design_rows(&mut self, ui: &mut egui::Ui) {
        let rows = &mut self.batch.rows;
        let mut selected = None;
        let single = rows.iter().filter(|r| r.include).count() == 1;
        for (i, row) in rows.iter_mut().enumerate() {
            ui.push_id(row.form.session, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut row.include, "")
                        .on_hover_text("Include in this run");
                    let label = format!(
                        "{} · {}",
                        match Input::detect(&row.path) {
                            Ok(Input::Project) => "Project",
                            Ok(Input::Schematic) => "Schematic",
                            Ok(Input::Board) => "PCB",
                            _ => "Unavailable",
                        },
                        row.path.display()
                    );
                    if ui
                        .add(
                            egui::Button::selectable(row.selected, label)
                                .wrap()
                                .min_size(egui::vec2(0., 22.)),
                        )
                        .clicked()
                    {
                        selected = Some(i)
                    }
                });
                if row.selected || (single && row.include) {
                    if Input::detect(&row.path).ok() == Some(Input::Project) {
                        ui.label("Both project modes compare source PCB connectivity and need linked footprints for placed parts.");
                        match row.form.source_preview.get_or_insert_with(|| SourcePreview::probe(&row.path)) {
                            Ok(preview) => preview.show(ui),
                            Err(e) => { ui.colored_label(ui.visuals().error_fg_color,format!("Check {} · {e:#}",row.path.display())); }
                        }
                        if ui.button("Recheck file").clicked() { row.form.source_preview=None; }
                        if ui
                            .checkbox(
                                &mut row.form.schematic_only,
                                "Schematics only (start with an empty PCB)",
                            )
                            .changed()
                        {
                            row.draft=None;
                            row.form.reset_scan();
                            row.form.page = Page::Libraries;
                            row.reviewed = false;
                        }
                    } else {
                        ui.checkbox(&mut row.standalone, "Standalone · import separately");
                    }
                }
            });
        }
        if let Some(i) = selected {
            self.highlight(Some(i), ui.input(|i| i.modifiers.command));
        }
    }
    pub(super) fn remove_selected(&mut self) {
        if self.selected {
            self.source.clear();
            self.source_preview = None;
            self.selected = false;
            self.schematic_only = false;
        }
        let path = self
            .batch
            .rows
            .get(self.batch.active)
            .map(|r| r.path.clone());
        self.batch.rows.retain(|r| !r.selected);
        self.batch.active = self
            .batch
            .rows
            .iter()
            .position(|r| Some(&r.path) == path.as_ref())
            .unwrap_or_default();
        self.error.clear();
    }
    pub(super) fn has_selected(&self) -> bool {
        self.batch.rows.iter().any(|r| r.selected)
    }
    pub(super) fn source_counts(&self, ui: &mut egui::Ui) -> bool {
        let n = self.batch.rows.iter().filter(|r| r.include).count();
        ui.label(format!("{n} included · {} listed. Check to include, select to remove. Ctrl-click selects multiple rows.",self.batch.rows.len()));
        ui.label("Next groups project companions, shared child sheets and same-folder schematic/PCB pairs. Loose inputs ignore nearby project settings. Mark a loose file Standalone to keep it separate.");
        if n == 0 {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Include a design, or remove all rows for a library-only import.",
            );
        }
        n > 0
    }
    pub(super) fn poll_batch(&mut self, ctx: &egui::Context) {
        let b = &mut self.batch;
        if b.scanning.as_ref().is_some_and(JoinHandle::is_finished) {
            match result(b.scanning.take().unwrap()) {
                Ok(groups) => {
                    b.ready(groups);
                    self.page = if b.row().form.multi {
                        Page::Grouped
                    } else {
                        Page::Configuring
                    };
                }
                Err(e) => {
                    self.error = format!("{e:#}. Check the listed paths and try again.");
                    self.page = Page::Source;
                }
            }
            self.scroll_to_top = true;
            ctx.request_repaint();
        }
        if self.page == Page::Configuring {
            let row = b.current();
            let analyzing = row.form.pending.is_some();
            let destination = analyzing.then(|| row.form.destination.clone());
            row.form.poll(ctx);
            if row.form.page == Page::Complete {
                let mut saved = std::mem::take(&mut row.form);
                saved.open = true;
                *self = saved;
                return;
            }
            if row.form.scroll_to_top {
                self.scroll_to_top = true;
                row.form.scroll_to_top = false
            }
            if analyzing
                && row.form.page == Page::Analysis
                && row.form.preview.is_some()
                && row.form.multi
            {
                if let Some(edited) = destination.filter(|d| !d.is_empty()) {
                    row.form.destination = edited;
                } else if b.roots.len() > 1
                    && !b.parent.is_empty()
                    && let Some(name) = Path::new(&b.row().form.destination).file_name()
                {
                    let path = Path::new(&b.parent).join(name);
                    b.current().form.destination = path.display().to_string();
                }
                b.current().restore();
            }
        }
        if b.preflight.as_ref().is_some_and(JoinHandle::is_finished) {
            match result(b.preflight.take().unwrap()) {
                Ok(plans) => {
                    b.queue = plans.into();
                    self.page = b.boundary();
                }
                Err(e) => {
                    self.error = format!(
                        "Cannot publish · {e:#}. Check outputs or go Back to General Options to rescan."
                    );
                    self.page = Page::BatchReview;
                }
            }
            ctx.request_repaint();
        }
        if b.writing.as_ref().is_some_and(|(_, h)| h.is_finished()) {
            let (i, h) = b.writing.take().unwrap();
            let row = &mut b.rows[i];
            match result(h) {
                Ok(saved) => {
                    row.form.saved = Some(saved);
                    row.form.page = Page::Complete;
                    row.outcome = "Completed".into();
                    self.page = b.boundary();
                }
                Err(e) => {
                    row.outcome = format!("Failed · {e:#}");
                    if b.stopping {
                        for next in b.queue.drain(..) {
                            b.rows[next.index].outcome = "Canceled".into()
                        }
                    }
                    b.select_result();
                    self.page = Page::BatchResult;
                    b.queue.clear();
                }
            }
            self.scroll_to_top = true;
            ctx.request_repaint();
        }
        if b.scanning.is_some() || b.preflight.is_some() || b.writing.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50))
        }
    }
    pub(super) fn advance_batch(&mut self) {
        let b = &mut self.batch;
        match self.page {
            Page::Grouped => self.page = Page::Configuring,
            Page::Configuring => {
                let row = b.current();
                let f = &mut row.form;
                if f.page == Page::Output {
                    match Target::new(Path::new(f.destination.trim())) {
                        Ok(target) => f.target = Some(target),
                        Err(e) => {
                            f.error = format!("{e:#}");
                            return;
                        }
                    }
                }
                if f.page == Page::Review && f.multi {
                    row.reviewed = true;
                    if let Some(i) = b.roots.iter().copied().find(|&i| !b.rows[i].reviewed) {
                        b.active = i;
                    } else {
                        self.page = Page::BatchReview
                    }
                } else {
                    f.next()
                }
            }
            Page::BatchResult if b.unreviewed().is_some() => self.page = self.back_batch(),
            Page::BatchReview | Page::BatchResult => match b.launch() {
                Ok(()) => self.page = Page::BatchPreflight,
                Err(e) => self.error = format!("{e:#}"),
            },
            _ => (),
        }
    }
    pub(super) fn back_batch(&mut self) -> Page {
        let b = &mut self.batch;
        match self.page {
            Page::Grouping | Page::Grouped => {
                b.scanning = None;
                self.focused = false;
                Page::Source
            }
            Page::Configuring => {
                if b.row().form.page == Page::Libraries {
                    if b.has_results() {
                        b.select_result();
                        Page::BatchResult
                    } else if !b.row().form.multi {
                        Page::Source
                    } else {
                        Page::Grouped
                    }
                } else {
                    b.current().back();
                    Page::Configuring
                }
            }
            Page::BatchPreflight => {
                b.preflight = None;
                Page::BatchReview
            }
            Page::BatchReview | Page::BatchResult => {
                if let Some(i) = b.unreviewed().or_else(|| {
                    b.roots
                        .iter()
                        .copied()
                        .find(|&i| b.rows[i].form.saved.is_none())
                }) {
                    b.active = i;
                    b.current().reviewed = false;
                    Page::Configuring
                } else {
                    Page::BatchResult
                }
            }
            page => page,
        }
    }
    pub(super) fn batch_title(&self) -> &'static str {
        if self.page == Page::Configuring {
            self.batch.row().form.page.title()
        } else {
            self.page.title()
        }
    }
    pub(super) fn batch_details(&mut self, ui: &mut egui::Ui) -> bool {
        let b = &mut self.batch;
        match self.page {
            Page::Grouping | Page::BatchPreflight => {
                ui.spinner();
                ui.label(
                    "Checking selected files and project folders. Cancel stops before publication.",
                );
                false
            }
            Page::Grouped => {
                ui.strong(format!(
                    "{} designs · {} included files",
                    b.roots.len(),
                    b.sources().len()
                ));
                ui.label("Configure each design in order. Libraries and conversion options apply only to the active design.");
                if b.roots.len() > 1 {
                    ui.label("Shared output directory · choose an existing parent");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut b.parent)
                                .desired_width((ui.available_width() - 100.).max(40.)),
                        );
                        if ui.button("Browse…").clicked()
                            && let Some(folder) = rfd::FileDialog::new().pick_folder()
                        {
                            b.parent = folder.display().to_string()
                        }
                    });
                    if ui.button("Apply parent to existing choices").clicked() {
                        for &i in &b.roots {
                            let row = &mut b.rows[i];
                            let f = &mut row.form;
                            if let Some(name) = Path::new(f.destination.trim()).file_name() {
                                f.destination =
                                    Path::new(&b.parent).join(name).display().to_string();
                                f.target = None;
                                row.reviewed = false;
                                while !matches!(
                                    f.page,
                                    Page::Output | Page::Analysis | Page::Libraries | Page::General
                                ) {
                                    f.back()
                                }
                            }
                        }
                    }
                }
                for &i in &b.roots {
                    let f = &b.rows[i].form;
                    ui.separator();
                    ui.strong(&f.source);
                    if f.pair.is_some() {
                        ui.label("Paired schematic and PCB · project settings and custom rules unavailable.");
                    } else if let Some(note) = Input::detect(Path::new(&f.source))
                        .ok()
                        .and_then(Input::limitation)
                    {
                        ui.label(note);
                    }
                    for p in &f.files {
                        ui.label(format!(
                            "{} · {}",
                            if p.is_file() { "Member" } else { "Unavailable" },
                            p.display()
                        ));
                    }
                }
                b.roots.len() == 1 || Path::new(b.parent.trim()).is_dir()
            }
            Page::Configuring => {
                if b.roots.len() > 1 && b.choose(ui) {
                    self.scroll_to_top = true;
                    ui.ctx().request_repaint();
                    return false;
                }
                let f = &mut b.current().form;
                if f.multi {
                    ui.strong(&f.source);
                }
                if f.multi && !f.destination.is_empty() {
                    ui.label(format!("Target · {}", f.destination));
                }
                if f.page == Page::Review {
                    f.review_issue = f
                        .target
                        .as_ref()
                        .and_then(|t| t.available().err())
                        .map(|e| format!("{e:#}. Go Back to Output Directory."));
                }
                ui.separator();
                ui.push_id((f.session, f.page.title()), |ui| f.details(ui))
                    .inner
            }
            Page::BatchReview => {
                ui.strong("Next checks all selected designs, then writes each project in order.");
                ui.label("Batch source files are checked again before writing. Back revises individual designs.");
                let mut edit = None;
                for &i in &b.roots {
                    let r = &b.rows[i];
                    let f = &r.form;
                    ui.separator();
                    ui.strong(&f.source);
                    if f.saved.is_some() {
                        ui.label("Completed");
                        continue;
                    }
                    ui.label(format!("{} · {}", f.destination, f.options.name));
                    if ui.button(format!("Review design {}", i + 1)).clicked() {
                        edit = Some(i)
                    }
                }
                if let Some(i) = edit {
                    self.error.clear();
                    self.scroll_to_top = true;
                    b.active = i;
                    b.current().reviewed = false;
                    self.page = Page::Configuring;
                    return false;
                }
                if let Err(e) = b.plans().and_then(|p| separate(&p)) {
                    ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                    return false;
                }
                b.unreviewed().is_none()
            }
            Page::BatchSaving => {
                ui.spinner();
                if b.stopping {
                    ui.strong("Stop requested. Waiting for the current project to finish.");
                } else if ui.button("Stop after current").clicked() {
                    b.stop()
                }
                b.outcomes(ui);
                false
            }
            Page::BatchResult => {
                let pending = b.roots.iter().any(|&i| b.rows[i].form.saved.is_none());
                if let Some(i) = b.unreviewed() {
                    let row = &b.rows[i];
                    ui.strong(format!(
                        "Review {} again from {} before retrying.",
                        row.path.display(),
                        row.form.page.title()
                    ));
                } else if pending {
                    ui.label(
                        "Back edits an unpublished design. Retry checks only unpublished projects.",
                    );
                }
                if b.has_results() {
                    ui.label("Finish opens the selected project. Find the other projects under Recent in Open Project.");
                }
                if !b.message.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &b.message);
                }
                b.outcomes(ui);
                if b.has_results() {
                    let f = &b.row().form;
                    if let Some(p) = &f.preview {
                        log(ui, p, &f.options);
                    }
                }
                pending
            }
            _ => false,
        }
    }
    pub(super) fn finish_batch(&mut self) -> Option<Destination> {
        let b = &mut self.batch;
        for row in &b.rows {
            if let Some(saved) = &row.form.saved
                && let Err(e) = saved
                    .check()
                    .and_then(|()| super::super::startup::remember_project(&saved.path, false))
            {
                b.message = format!(
                    "Cannot remember {} · {e:#}. Copy the saved paths before closing.",
                    saved.path.display()
                );
                return None;
            }
        }
        b.selected()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc};
    fn wait(ctx: &egui::Context, w: &mut ImportWizard) {
        while w.batch.scanning.is_some()
            || w.batch.preflight.is_some()
            || w.batch.writing.is_some()
            || w.batch.rows.iter().any(|r| r.form.pending.is_some())
        {
            std::thread::yield_now();
            w.poll(ctx)
        }
    }
    fn prepared(root: &Path) -> Result<ImportWizard> {
        let ctx = egui::Context::default();
        let mut w = ImportWizard {
            open: true,
            ..Default::default()
        };
        for i in 0..3 {
            let dir = root.join(format!("{i}"));
            fs::create_dir(&dir)?;
            let file = super::super::tests::fixture(&dir);
            assert!(w.append_designs(vec![file]));
        }
        w.next();
        wait(&ctx, &mut w);
        assert_eq!(w.page, Page::Grouped, "{}", w.error);
        w.batch.parent = root.display().to_string();
        w.next();
        for i in 0..3 {
            assert_eq!(w.batch.active, i);
            w.next();
            w.next();
            wait(&ctx, &mut w);
            assert!(
                w.batch.row().form.preview.is_some(),
                "{}",
                w.batch.row().form.error
            );
            w.next();
            let f = &mut w.batch.current().form;
            f.destination = root.join(format!("target{i}")).display().to_string();
            f.options.name = format!("report{i}.txt");
            w.next();
            w.next();
            w.next();
            w.next();
            assert_eq!(w.batch.row().form.page, Page::Review);
            w.next();
        }
        assert_eq!(w.page, Page::BatchReview);
        Ok(w)
    }
    #[test]
    fn stop_during_second_project_and_retry_only_remaining() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut w = prepared(dir.path())?;
        let ctx = egui::Context::default();
        w.next();
        w.back();
        assert_eq!(w.page, Page::BatchReview);
        let mut plans = w.batch.plans()?.into_iter();
        let first = plans.next().unwrap().publish()?;
        let id = first.imported;
        w.batch.rows[0].form.saved = Some(first);
        let second = plans.next().unwrap();
        let (start, started) = mpsc::sync_channel(0);
        let (finish, gate) = mpsc::sync_channel(0);
        w.batch.writing = Some((
            1,
            std::thread::spawn(move || {
                start.send(())?;
                gate.recv()?;
                second.publish()
            }),
        ));
        w.batch.queue = plans.collect();
        w.page = Page::BatchSaving;
        started.recv()?;
        ctx.run_pass(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ctx| {
                w.show(ctx);
            },
        )
        .textures_delta
        .clear();
        assert!(w.batch.stopping && w.open);
        finish.send(())?;
        wait(&ctx, &mut w);
        assert_eq!(w.page, Page::BatchResult);
        assert_eq!(w.batch.rows[2].outcome, "Canceled");
        assert!(dir.path().join("target1/report1.txt").exists());
        assert!(!dir.path().join("target2").exists());
        w.next();
        wait(&ctx, &mut w);
        assert_eq!(w.page, Page::BatchResult, "{}", w.error);
        assert_eq!(w.batch.active, 0);
        assert_eq!(w.batch.selected().unwrap().imported, id);
        assert!(dir.path().join("target2/report2.txt").exists());
        Ok(())
    }
    #[test]
    fn review_partial_again_and_retain_per_design_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut w = prepared(dir.path())?;
        let ctx = egui::Context::default();
        w.batch.rows[0].form.saved = Some(w.batch.plans()?[0].publish()?);
        w.batch.select_result();
        w.page = Page::BatchResult;
        assert_eq!(w.batch.result_action(), "Retry");
        w.back();
        assert_eq!(w.batch.active, 1);
        let f = &mut w.batch.current().form;
        f.pcb.condensed = true;
        f.mapping.accepted = true;
        for _ in 0..10 {
            if w.page == Page::BatchResult {
                break;
            }
            w.back();
        }
        assert_eq!(w.page, Page::BatchResult);
        assert_eq!(w.batch.result_action(), "Review");
        assert!(
            w.batch
                .plans()
                .err()
                .unwrap()
                .to_string()
                .contains(&w.batch.rows[1].form.source)
        );
        w.next();
        assert_eq!(w.batch.active, 1);
        assert_eq!(w.batch.row().form.page, Page::Libraries);
        w.next();
        w.next();
        wait(&ctx, &mut w);
        let f = &w.batch.row().form;
        assert_eq!(f.page, Page::Analysis);
        assert!(f.pcb.condensed && f.mapping.accepted, "{}", f.error);
        assert_eq!(f.options.name, "report1.txt");
        assert_eq!(Path::new(&f.destination), dir.path().join("target1"));
        w.back();
        let child = dir.path().join("1/Channel.kicad_sch");
        fs::write(&child, [fs::read(&child)?, vec![b'\n']].concat())?;
        w.next();
        wait(&ctx, &mut w);
        let f = &w.batch.row().form;
        assert!(f.error.contains("Inputs changed"), "{}", f.error);
        assert!(f.pcb.condensed && !f.mapping.accepted);
        assert_eq!(Path::new(&f.destination), dir.path().join("target1"));
        for _ in 0..6 {
            w.next();
        }
        assert_eq!(w.page, Page::BatchReview);
        assert_eq!(w.batch.plans()?.len(), 2);
        w.next();
        wait(&ctx, &mut w);
        assert_eq!(w.page, Page::BatchResult, "{}", w.error);
        assert!(dir.path().join("target1/report1.txt").exists());
        assert!(dir.path().join("target2/report2.txt").exists());
        Ok(())
    }
    #[test]
    fn browse_and_remove_respect_pending_row() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = super::super::tests::fixture(dir.path());
        let path = project.display().to_string();
        let mut w = ImportWizard {
            source: path.clone(),
            selected: true,
            schematic_only: true,
            ..Default::default()
        };
        let board = project.with_extension("kicad_pcb");
        w.browse_designs(vec![board.clone()]);
        assert_eq!(w.source, path);
        assert!(w.schematic_only && !w.selected && w.has_selected());
        assert!(!w.batch.rows[0].form.schematic_only);
        w.highlight(None, false);
        assert!(w.selected && !w.has_selected());
        w.highlight(Some(0), false);
        w.remove_selected();
        assert!(!w.has_rows());
        assert_eq!(w.source, path);
        w.browse_designs(vec![board]);
        w.highlight(None, true);
        assert!(w.selected && w.has_selected());
        w.remove_selected();
        assert!(!w.has_rows() && w.source.is_empty());
        Ok(())
    }
    #[test]
    fn removed_middle_row_does_not_move_options() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut w = prepared(dir.path())?;
        w.batch.rows[2].selected = false;
        w.batch.rows[1].selected = true;
        w.page = Page::Source;
        w.remove_selected();
        w.next();
        wait(&egui::Context::default(), &mut w);
        assert_eq!(w.batch.roots, [0, 1]);
        assert_eq!(w.batch.rows[0].form.options.name, "report0.txt");
        assert_eq!(w.batch.rows[1].form.options.name, "report2.txt");
        assert_eq!(w.batch.active, 1);
        Ok(())
    }
}
