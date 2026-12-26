//! Both hosts activate only after exclusive publication and explicit Finish.
use super::project_picker::Destination;
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eda_engine::kicad_project::{
    Conversion, Input, Prior, PriorProjects, convert_selection_with_prior, library_kind,
    suggested_link,
};
use eda_model::{ProjectState, Track};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread::JoinHandle,
};

mod batch;
mod mapping;
pub(crate) mod migration;
mod pcb;
mod publication;
pub(super) mod record;
mod schematic;

const LOG: &str = "KiCad import.txt";
#[derive(Clone)]
struct Preview {
    state: ProjectState,
    report: Conversion,
    link: Option<(String, Track)>,
}

fn destination(folder: &Path) -> Result<()> {
    ensure!(
        folder.file_name().is_some() && !folder.as_os_str().as_encoded_bytes().contains(&0),
        "Enter a new project folder"
    );
    match folder.symlink_metadata() {
        Ok(_) => anyhow::bail!("Choose a new folder. Existing destinations are never overwritten."),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e).context("Check the destination path"),
    }
    ensure!(
        std::path::absolute(folder)?
            .parent()
            .is_some_and(Path::is_dir),
        "Choose an existing parent directory"
    );
    Ok(())
}

/// Preserve the routed project's native document layout and validate the
/// complete overlay before the exclusive directory rename.
pub(crate) fn publish_overlay(folder: &Path, state: &ProjectState) -> Result<PathBuf> {
    destination(folder)?;
    let name = crate::imported_manifest_filename(&state.manifest.name)?;
    let folder = std::path::absolute(folder)?;
    let stage = tempfile::tempdir_in(folder.parent().context("Missing project parent")?)?;
    let manifest = stage.path().join(&name);
    eda_format::project_io::save_all(&manifest, state)?;
    eda_format::project_io::load_project(&manifest)?;
    super::startup::publish(stage.path(), &folder)?;
    // The staging name is free for reuse after publication.
    let _ = stage.keep();
    Ok(folder.join(name))
}

pub(crate) fn publish(folder: &Path, state: &ProjectState, report: &Conversion) -> Result<()> {
    stage_import(folder, state, report, None, &Default::default()).map(drop)
}

fn stage_import(
    folder: &Path,
    state: &ProjectState,
    report: &Conversion,
    repair: Option<&str>,
    options: &record::Options,
) -> Result<Destination> {
    report.verify_sources()?;
    let reviewed_target = publication::Target::new(folder)?;
    reviewed_target.available()?;
    let filename = crate::imported_manifest_filename(&state.manifest.name)?;
    let folder = std::path::absolute(folder)?;
    let path = folder
        .parent()
        .context("Missing project parent")?
        .canonicalize()?
        .join(folder.file_name().context("Missing project directory")?)
        .join(&filename);
    let mut output = state.clone();
    let log = record::attach(&mut output, report, options, repair)?;
    let mut file = None;
    super::startup::stage_files(
        &path,
        |manifest| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(
                    manifest.parent().context("Missing staging directory")?,
                    std::fs::Permissions::from_mode(0o700),
                )?;
            }
            let mut files = eda_format::project_io::render_starter(manifest, &output)?;
            files.push((
                manifest
                    .parent()
                    .context("Missing staging folder")?
                    .join(&options.name),
                log,
            ));
            Ok(files)
        },
        |manifest| {
            let reopened = eda_format::project_io::load_project(manifest)?;
            record::read(manifest, &reopened.manifest)?;
            if report.board_summary.is_some() {
                ensure!(
                    reopened.pcb == output.pcb,
                    "PCB changed during native serialization. Check the source and retry."
                );
                report.check_geometry(&reopened, repair.and_then(|_| output.pcb.tracks.last()))?;
            }
            if report.schematic.is_some() {
                // Multi-sheet documents can be loaded in a different order.
                let bindings = |p: &ProjectState| {
                    let mut v = p.schematic.bindings.clone();
                    v.sort_by_key(|b| b.id);
                    v
                };
                let unresolved = |p: &ProjectState| {
                    let mut v = eda_engine::eco::unplaced_terminals(p);
                    v.sort();
                    v
                };
                ensure!(
                    bindings(&reopened) == bindings(&output)
                        && unresolved(&reopened) == unresolved(&output),
                    "Pin bindings changed during native serialization"
                );
            }
            report.verify_sources()?;
            reviewed_target.available()?;
            let handle = same_file::Handle::from_path(manifest)?;
            // An open child prevents Windows from publishing the directory.
            #[cfg(windows)]
            {
                file = Some((
                    eda_session::ipc::file_identity(&handle),
                    std::fs::read(manifest)?,
                ));
            }
            #[cfg(not(windows))]
            {
                file = Some(handle);
            }
            Ok(())
        },
    )?;
    let file = file.context("Missing staged manifest")?;
    #[cfg(windows)]
    let file = {
        let handle = same_file::Handle::from_path(&path)?;
        ensure!(
            eda_session::ipc::file_identity(&handle) == file.0 && std::fs::read(&path)? == file.1,
            "Imported manifest changed during publication. Inspect the destination before opening."
        );
        handle
    };
    Ok(Destination {
        path,
        file,
        imported: Some(state.manifest.id),
    })
}

fn summary(r: &Conversion, repair: Option<&str>) -> String {
    let mut lines = Vec::new();
    if let Some(limit) = r.input.limitation() {
        lines.push(limit.into());
    }
    if r.input == Input::Libraries {
        return lines.join("\n");
    }
    if r.input == Input::Board {
        lines.push(format!(
            "PCB components · {}  |  Nets · {}",
            r.components, r.pcb_groups
        ));
    } else {
        lines.push(format!(
            "{} sheets · {} instances · {} components · {} for PCB",
            r.documents, r.occurrences, r.components, r.board_components
        ));
    }
    if r.comparison_available {
        lines.push(format!(
            "Connected groups · {} exact matches · {} schematic · {} PCB",
            r.matching_groups, r.schematic_groups, r.pcb_groups
        ));
    }
    if r.comparison_available {
        lines.push("Compared linked multi-contact groups. Singletons, unlinked sites and proven missing pads are listed separately.".into());
        if !r.disagreements.is_empty() {
            lines.push(r.disagreements.clone());
        }
    } else {
        lines.push("Schematic to PCB comparison unavailable".into());
    }
    lines.extend(r.geometry.iter().cloned());
    if let Some(board) = &r.board_summary {
        lines.push(format!(
            "{} · {board}",
            if repair.is_some() {
                "After repair"
            } else {
                "Before optional repair"
            }
        ));
        lines.push(format!(
            "Copper, top to bottom · {}",
            r.copper_mapping.join(" · ")
        ));
        lines.push(repair.map_or_else(
            || "No tracks added".into(),
            |label| format!("One additional track · {label}"),
        ));
    } else if r.input == Input::Project {
        lines.push(
            "Schematics only · empty PCB · comparison uses the source board when present".into(),
        );
    }
    if r.input != Input::Schematic {
        lines.push("Check manufacturing requirements separately, even with clean DRC.".into());
    }
    lines.join("\n")
}

fn context_lines(r: &Conversion) -> Vec<String> {
    let mut lines = vec!["Source files".to_owned()];
    lines.extend(r.library_summary.iter().cloned());
    for (file, description) in &r.inputs {
        let role = match file
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("kicad_sch" | "sch") => "Schematic · ",
            Some("kicad_pcb") => "PCB · ",
            Some("kicad_sym" | "lib") => "Symbol library · ",
            Some("kicad_mod") => "Footprint · ",
            _ => "",
        };
        lines.push(format!("{role}{} · {description}", file.display()));
    }
    if let Some(review) = &r.schematic {
        lines.push(Page::Schematic.title().into());
        lines.extend(review.effects.iter().cloned());
    }
    if !r.pcb_effects.is_empty() {
        lines.push(Page::Pcb.title().into());
        lines.extend(r.pcb_effects.iter().cloned());
    }
    mapping::append_log(&mut lines, &r.layers);
    lines
}
fn messages(r: &Conversion) -> String {
    let mut lines = context_lines(r);
    // Default conservatively to review. Never demote a new loss notice by omission.
    let advisory = |n: &str| {
        n.starts_with("Check source grid origin")
            || n.starts_with("Review custom rules,")
            || n.starts_with("Schematic only.")
            || n.starts_with("Review core/prepreg")
    };
    for (heading, info) in [("Manual review", false), ("Advisories", true)] {
        let notes: Vec<_> = r.notices.iter().filter(|n| advisory(n) == info).collect();
        lines.push(format!("{heading} ({})", notes.len()));
        for note in notes {
            let source = r.notice_sources.get(note).map_or_else(
                || "Project".into(),
                |files| {
                    files
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            );
            lines.push(format!("{source} · {}", record::classified(r, note)));
        }
    }
    lines.join("\n")
}

impl Preview {
    #[cfg(test)]
    fn analyze(project: &Path, only: bool) -> Result<Self> {
        Self::selection(Some(project), only, &[], Prior::Automatic)
    }
    fn selection(
        design: Option<&Path>,
        only: bool,
        files: &[PathBuf],
        prior: Prior<'_>,
    ) -> Result<Self> {
        let (state, report) = convert_selection_with_prior(design, only, files, prior)?;
        crate::imported_manifest_filename(&state.manifest.name)?;
        let link = if !only && report.drc_count == 1 {
            suggested_link(&state)
        } else {
            None
        };
        Ok(Self {
            state,
            report,
            link,
        })
    }
    #[cfg(test)]
    fn save(&self, folder: &Path, repair: bool) -> Result<Destination> {
        self.save_with(folder, repair, &Default::default())
    }
    fn save_with(
        &self,
        folder: &Path,
        repair: bool,
        options: &record::Options,
    ) -> Result<Destination> {
        if repair && let Some((label, track)) = &self.link {
            let mut output = self.state.clone();
            output.pcb.tracks.push(track.clone());
            output.pcb.revision += 1;
            let mut report = self.report.clone();
            report.refresh_geometry(&output, Some(track))?;

            stage_import(folder, &output, &report, Some(label), options)
        } else {
            stage_import(folder, &self.state, &self.report, None, options)
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    #[default]
    Source,
    Grouping,
    Grouped,
    Configuring,
    BatchReview,
    BatchPreflight,
    BatchSaving,
    BatchResult,
    Libraries,
    General,
    Analysis,
    Output,
    Schematic,
    Pcb,
    Mapping,
    Review,
    Publishing,
    Complete,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Grouping => "Checking design files",
            Self::Grouped => "Selected designs",
            Self::Configuring => "Configure design",
            Self::BatchReview => "Review projects",
            Self::BatchPreflight => "Check projects",
            Self::BatchSaving => "Saving projects",
            Self::BatchResult => "Import results",
            Self::Source => "Importing KiCad Designs",
            Self::Libraries => "KiCad Library Files",
            Self::General => "General Options",
            Self::Analysis => "Log of Analyzing",
            Self::Output => "General Import Options",
            Self::Schematic => "Schematic Import Options",
            Self::Pcb => "PCB Import Options",
            Self::Mapping => "Current Board Layer Mapping",
            Self::Review => "Review Conversion",
            Self::Publishing => "Saving Project",
            Self::Complete => "Import Complete",
        }
    }
}

struct SourcePreview {
    kind: Input,
    files: Vec<(PathBuf, bool)>,
}

impl SourcePreview {
    fn show(&self, ui: &mut egui::Ui) {
        for (file, found) in &self.files {
            let role = match file
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("kicad_sch" | "sch") => "Root schematic",
                Some("kicad_pcb") => "PCB",
                _ => "Project",
            };
            if *found {
                ui.label(format!("{role} · Found · {}", file.display()));
            } else {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("{role} · Unavailable · {}", file.display()),
                );
            }
        }
    }

    fn probe(path: &Path) -> Result<Self> {
        let kind = Input::detect(path)?;
        let files = eda_engine::kicad_project::companions(path)?
            .into_iter()
            .map(|path| {
                let found = path.is_file();
                (path, found)
            })
            .collect();
        Ok(Self { kind, files })
    }
}

#[derive(Default)]
pub(super) struct ImportWizard {
    pub open: bool,
    batch: batch::Batch,
    multi: bool,
    pair: Option<PathBuf>,
    target: Option<publication::Target>,
    files: std::collections::BTreeSet<PathBuf>,
    options: record::Options,
    page: Page,
    session: uuid::Uuid,
    focused: bool,
    scroll_to_top: bool,
    review_issue: Option<String>,
    selected: bool,
    edited: Option<f64>,
    source_preview: Option<Result<SourcePreview>>,
    library_preview: Option<Result<eda_model::DocumentKind>>,
    schematic_only: bool,
    mapping: mapping::Editor,
    pcb: eda_engine::kicad_project::PcbOptions,
    before_probes: Option<Arc<Preview>>,
    analysis: Option<Arc<Preview>>,
    prior: Option<PriorProjects>,
    choice: Option<String>,
    selection: Option<(String, bool, Vec<PathBuf>)>,
    repair: bool,
    accept_micro: bool,
    pending: Option<JoinHandle<Result<Preview>>>,
    saving: Option<JoinHandle<Result<Destination>>>,
    saved: Option<Destination>,
    source: String,
    library_path: String,
    libraries: Vec<PathBuf>,
    selected_libraries: std::collections::BTreeSet<PathBuf>,
    destination: String,
    preview: Option<Arc<Preview>>,
    error: String,
}

fn result<T>(job: JoinHandle<Result<T>>) -> Result<T> {
    job.join().unwrap_or_else(|_| {
        Err(anyhow::anyhow!(
            "Import worker stopped. Check your files and retry."
        ))
    })
}

fn log(ui: &mut egui::Ui, p: &Preview, options: &record::Options) {
    let report = &p.report;
    ui.strong("Messages");
    ui.separator();

    record::optional(ui, report, options);
    if !report.membership.terminals.is_empty() || !report.membership.sites.is_empty() {
        egui::CollapsingHeader::new("Logical terminals and physical sites").show(ui, |ui| {
            for line in report
                .membership
                .terminals
                .iter()
                .chain(&report.membership.sites)
            {
                ui.label(line);
            }
        });
    }
    for line in messages(report).lines() {
        if line.starts_with("Manual review") {
            ui.colored_label(ui.visuals().warn_fg_color, line);
        } else if line.starts_with("Advisories") || line == "Source files" {
            ui.strong(line);
        } else {
            ui.label(line);
        }
    }
}

fn project_path(source: &str) -> Option<&Path> {
    let path = Path::new(source.trim());
    Input::detect(path).ok().map(|_| path)
}

impl ImportWizard {
    pub fn menu(&mut self, ui: &mut egui::Ui) {
        if ui.button((surface::gutter(""), "Import Wizard…")).clicked() {
            self.open = true;
            self.session = uuid::Uuid::new_v4();
            ui.close();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_batch(ctx);
        self.poll_mapping(ctx);
        if self.pending.as_ref().is_some_and(JoinHandle::is_finished) {
            ctx.request_repaint();
            match result(self.pending.take().unwrap()) {
                Ok(p) => {
                    if !p
                        .report
                        .notices
                        .iter()
                        .any(|n| n.starts_with("Using prior project "))
                    {
                        self.prior = None;
                        self.choice = None;
                    }
                    self.destination = project_path(&self.source)
                        .or_else(|| {
                            self.libraries.first().map(|file| {
                                file.parent()
                                    .filter(|p| p.extension().is_some_and(|ext| ext == "pretty"))
                                    .unwrap_or(file.as_path())
                            })
                        })
                        .unwrap_or(Path::new(""))
                        .with_file_name(format!("{}-Copperfold", p.state.manifest.name))
                        .display()
                        .to_string();
                    self.preview = Some(Arc::new(p));
                }
                Err(e) => {
                    if let Some(review) = e.downcast_ref::<PriorProjects>() {
                        self.prior = Some(review.clone());
                        self.choice = None;
                        self.scroll_to_top = true;
                    } else {
                        self.error = format!(
                            "Error · {} · Cannot convert · {e:#}. Repair the source and retry. For a project, try Schematics only or choose the standalone root sheet. No output written.",
                            self.source
                        );
                        if self.options.errors {
                            self.error.push_str(&format!(
                                "\nDiagnostic detail · {} causes · {}",
                                e.chain().count(),
                                e.root_cause()
                            ));
                        }
                    }
                }
            }
        }
        if self.saving.as_ref().is_some_and(JoinHandle::is_finished) {
            ctx.request_repaint();
            match result(self.saving.take().unwrap()) {
                Ok(path) => {
                    self.saved = Some(path);
                    self.page = Page::Complete;
                }
                Err(e) => {
                    self.error = format!(
                        "Cannot publish · {e:#}. Retry or use Back to change Output Directory."
                    );
                    self.scroll_to_top = true;
                    self.page = Page::Review;
                }
            }
        }
    }

    fn next(&mut self) {
        self.scroll_to_top = true;
        self.error.clear();
        match self.page {
            Page::Source if self.has_rows() => self.begin_batch(),
            Page::Source => {
                if !self.source.trim().is_empty() && project_path(&self.source).is_none() {
                    self.source_preview = None;
                    return;
                }
                self.focused = false;
                self.page = Page::Libraries;
            }
            Page::Libraries => {
                if !self.library_path.trim().is_empty() && !self.add_typed() {
                    return;
                }
                if self.source.trim().is_empty() && self.libraries.is_empty() {
                    return;
                }
                self.focused = false;
                self.page = Page::General;
            }
            Page::General => {
                let design =
                    (!self.source.trim().is_empty()).then(|| PathBuf::from(self.source.trim()));
                if design.is_none() && self.libraries.is_empty() {
                    return;
                }
                let only = self.schematic_only
                    && design.as_deref().and_then(|p| Input::detect(p).ok())
                        == Some(Input::Project);
                let files = self.libraries.clone();
                let selection = (self.source.clone(), only, files.clone());
                if self.selection.as_ref() != Some(&selection) {
                    self.prior = None;
                    self.choice = None;
                }
                self.selection = Some(selection);
                let prior = self.prior.clone().zip(self.choice.clone());
                let pair = self.pair.clone();
                let multi = self.multi;
                self.pending = Some(std::thread::spawn(move || {
                    let prior = prior
                        .as_ref()
                        .map_or(Prior::Automatic, |(r, n)| Prior::Reviewed(r, n));
                    if multi {
                        Preview::group(design.as_deref(), pair.as_deref(), only, &files, prior)
                    } else {
                        Preview::selection(design.as_deref(), only, &files, prior)
                    }
                }));
                self.page = Page::Analysis;
            }
            Page::Analysis if self.preview.is_some() => self.page = Page::Output,
            Page::Output
                if self
                    .preview
                    .as_ref()
                    .is_some_and(|p| p.report.schematic.is_some()) =>
            {
                self.analysis
                    .get_or_insert_with(|| self.preview.clone().unwrap());
                self.page = Page::Schematic;
            }
            Page::Output | Page::Schematic if self.has_board() => self.page = Page::Pcb,
            Page::Pcb => {
                self.mapping
                    .source
                    .get_or_insert_with(|| self.preview.clone().unwrap());
                self.page = Page::Mapping;
            }
            Page::Output | Page::Schematic => self.page = Page::Review,
            Page::Mapping if self.mapping.pending.is_none() && !self.mapping.choosing => {
                let original = self.preview.as_ref().unwrap().clone();
                let preview = Arc::make_mut(self.preview.as_mut().unwrap());
                if let Err(e) = self.pcb.configure(&mut preview.state, &mut preview.report) {
                    self.error = format!("Cannot apply PCB options · {e:#}");
                    self.preview = Some(original);
                    return;
                }
                if !self.pcb.names.trim().is_empty() {
                    preview.link = if preview.report.drc_count == 1 {
                        suggested_link(&preview.state)
                    } else {
                        None
                    };
                }
                self.before_probes = Some(original);
                self.page = Page::Review
            }
            Page::Review => {
                let preview = self.preview.clone().unwrap();
                let folder = PathBuf::from(self.destination.trim());
                let repair = self.repair;
                let options = self.options.clone();
                self.saving = Some(std::thread::spawn(move || {
                    preview.save_with(&folder, repair, &options)
                }));
                self.page = Page::Publishing;
            }
            _ => self.advance_batch(),
        }
    }

    fn back(&mut self) {
        self.source_preview = None;
        self.library_preview = None;
        self.scroll_to_top = true;
        self.error.clear();
        self.page = match self.page {
            Page::Review if self.has_board() => {
                if let Some(original) = self.before_probes.take() {
                    self.preview = Some(original);
                }
                Page::Mapping
            }
            Page::Mapping => {
                self.mapping.pending = None;
                self.mapping.choosing = false;
                Page::Pcb
            }
            Page::Pcb => {
                if self.analysis.is_some() {
                    Page::Schematic
                } else {
                    Page::Output
                }
            }
            Page::Review if self.analysis.is_some() => Page::Schematic,
            Page::Review | Page::Schematic => Page::Output,
            Page::Output => Page::Analysis,
            Page::Analysis => {
                // A rescan also starts a fresh scroll, tree and text undo history.
                self.session = uuid::Uuid::new_v4();
                self.focused = false;
                self.preview = None;
                self.mapping = Default::default();
                self.pcb = Default::default();
                self.before_probes = None;
                self.analysis = None;
                self.target = None;
                self.destination.clear();
                self.repair = false;
                self.accept_micro = false;
                self.source_preview = None;
                self.edited = None;
                // Dropping the handle detaches a read-only worker. Only this
                // wizard's current handle can ever supply a review snapshot.
                self.pending = None;
                Page::General
            }
            Page::General => {
                self.focused = false;
                Page::Libraries
            }
            Page::Libraries => {
                self.focused = false;
                Page::Source
            }
            _ => self.back_batch(),
        };
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<Destination> {
        let publishing = self.saving.is_some() || self.batch.saving();
        let close = ctx.input(|i| i.viewport().close_requested());
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        // A held activation key cannot approve the next page.
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Enter | egui::Key::Space,
                        repeat: true,
                        ..
                    }
                )
            })
        });
        self.dismiss_chooser(ctx);
        let escape =
            !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if close || escape {
            if self.batch.saving() {
                self.batch.stop()
            }
            if self.page == Page::BatchPreflight {
                self.back();
                return None;
            }
        }
        // Process Cancel and Stop before crossing a publication boundary.
        let boundary = matches!(self.page, Page::BatchPreflight | Page::BatchSaving);
        if !boundary {
            self.poll(ctx);
        }
        let title = self.batch_title();
        let mut finish = false;
        let page = self.page;
        if page == Page::Review {
            let issue = publication::Target::new(Path::new(self.destination.trim()))
                .and_then(|t| t.available())
                .err()
                .map(|e| format!("{e} Use Back to change Output Directory."));
            if self.review_issue != issue {
                self.review_issue = issue;
                self.scroll_to_top = true;
            }
        }
        let dialog = surface::dialog(ctx, "KiCad Import Wizard").show(ctx, |ui| {
            let size = ui.ctx().content_rect().size();
            // Don’t let the centered area’s previous content limit this page.
            ui.set_max_height((size.y - 52.).max(100.));
            ui.set_width((size.x - 52.).clamp(200., 1080.));
            ui.horizontal(|ui| {
                ui.heading("KiCad Import Wizard");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !publishing || page == Page::BatchSaving,
                            egui::Button::new("×"),
                        )
                        .on_hover_text("Close (Esc)")
                        .clicked()
                    {
                        ui.close_kind(egui::UiKind::Modal);
                    }
                });
            });
            ui.separator();
            ui.strong(self.batch_title());
            ui.add_space(4.);
            let enabled = egui::Frame::group(ui.style())
                .fill(
                    if matches!(
                        page,
                        Page::Source
                            | Page::Libraries
                            | Page::General
                            | Page::Output
                            | Page::Schematic
                            | Page::Pcb
                    ) {
                        ui.visuals().panel_fill
                    } else {
                        ui.visuals().extreme_bg_color
                    },
                )
                .show(ui, |ui| {
                    let mut area = egui::ScrollArea::vertical();
                    if std::mem::take(&mut self.scroll_to_top) {
                        area = area.vertical_scroll_offset(0.);
                    }
                    area.id_salt((self.session, self.batch_title(), self.preview.is_some()))
                        .auto_shrink([false, false])
                        .max_height((size.y - 176.).clamp(50., 536.))
                        .show(ui, |ui| {
                            ui.push_id((self.session, page.title()), |ui| self.details(ui))
                                .inner
                        })
                        .inner
                })
                .inner;
            ui.separator();
            let complete = page == Page::Complete;
            let batch_result = page == Page::BatchResult;
            let active = !publishing && !complete;
            let finishable = complete || batch_result && self.batch.has_results();
            let width = ((ui.available_width() - 3. * ui.spacing().item_spacing.x) / 4.).min(82.);
            let space =
                (ui.available_width() - 4. * width - 3. * ui.spacing().item_spacing.x).max(0.);
            ui.horizontal(|ui| {
                ui.add_space(space);
                let button = |ui: &mut egui::Ui, enabled, text: &str| {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(text).min_size(egui::vec2(width, 24.)),
                    )
                    .clicked()
                };
                if button(
                    ui,
                    active,
                    if self.batch.has_results() {
                        "Close"
                    } else {
                        "Cancel"
                    },
                ) {
                    ui.close_kind(egui::UiKind::Modal);
                }
                if button(
                    ui,
                    active && page != Page::Source && (!batch_result || enabled),
                    "< Back",
                ) {
                    self.back();
                }
                if button(
                    ui,
                    active && enabled,
                    if batch_result {
                        self.batch.result_action()
                    } else {
                        "Next >"
                    },
                ) && !close
                    && !escape
                    && self.page == page
                {
                    self.next();
                }
                finish = button(ui, finishable && !publishing, "Finish");
            });
        });
        if publishing && dialog.should_close() {
            self.batch.stop();
        }
        if finish
            || (!publishing
                && !self.batch.saving()
                && self.saving.is_none()
                && (close || escape || dialog.should_close()))
        {
            let path = if finish && self.page == Page::BatchResult {
                Some(self.finish_batch()?)
            } else {
                self.saved.take().filter(|_| finish)
            };
            *self = Self::default();
            ctx.request_repaint();
            return path;
        }
        if boundary && self.page == page && !ctx.input(|i| i.pointer.any_down()) {
            self.poll(ctx);
        }
        if page != self.page
            || title != self.batch_title()
            || publishing != (self.saving.is_some() || self.batch.saving())
        {
            // Some backends send separate press/release pairs on auto-repeat.
            // The next page must require fresh keyboard focus or a click.
            ctx.memory_mut(|m| m.stop_text_input());
            ctx.request_repaint();
        }
        None
    }

    fn details(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        match self.page {
            Page::Grouping
            | Page::Grouped
            | Page::Configuring
            | Page::BatchReview
            | Page::BatchPreflight
            | Page::BatchSaving
            | Page::BatchResult => self.batch_details(ui),
            Page::Source => self.source_page(ui),
            Page::Libraries => self.library_page(ui),
            Page::General => {
                ui.strong("General Settings");
                ui.separator();
                ui.indent("logging", |ui| {
                    let first = ui.checkbox(&mut self.options.errors, "Log All Errors");
                    if !self.focused {
                        first.request_focus();
                        self.focused = true;
                    }
                    ui.checkbox(&mut self.options.warnings, "Log All Warnings");
                    ui.checkbox(&mut self.options.events, "Log All Events");
                });
                ui.add_space(8.);
                ui.label("Optional detail only. Errors add dependency and validation details, warnings add context for affected objects, events show file progress.");
                ui.label("Blockers, losses, source differences and partial checks are always reported. These choices never change rules or the conversion.");
                true
            }
            Page::Analysis if self.pending.is_some() => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading selected files and checking definitions…");
                });
                ui.label(&self.source);
                false
            }
            Page::Analysis => {
                ui.label(&self.source);
                if let Some(p) = &self.preview {
                    ui.label("Analysis complete. Use Back and then Next to rescan changed files.");
                    if let Some(name) = &self.choice {
                        ui.label(format!("Physical annotations from prior project {name}"));
                        if ui.button("Change prior project…").clicked() {
                            self.back();
                            self.choice = None;
                            self.next();
                            return false;
                        }
                    }
                    ui.label(summary(&p.report, None));
                    log(ui, p, &self.options);
                    true
                } else {
                    if let Some(review) = &self.prior {
                        ui.colored_label(ui.visuals().warn_fg_color,"Unresolved prior project. Choose one interpretation for all affected paths.");
                        ui.label(&review.details);
                        for candidate in &review.candidates {
                            ui.radio_value(&mut self.choice, Some(candidate.clone()), candidate);
                        }
                        if ui
                            .add_enabled(self.choice.is_some(), egui::Button::new("Reanalyze"))
                            .clicked()
                        {
                            self.page = Page::General;
                            self.next();
                        }
                    } else {
                        ui.label("Use Back to correct the file selection or retry after repairing the source files.");
                    }
                    false
                }
            }
            Page::Output => self.output_page(ui),
            // A rejection adds an error row above the controls. Keep
            // keyboard focus on the same option when that row appears.
            Page::Schematic => {
                ui.scope_builder(
                    egui::UiBuilder::new().scope_id(ui.make_persistent_id("schematic-options")),
                    |ui| self.schematic_page(ui),
                )
                .inner
            }
            Page::Pcb => self.pcb_page(ui),
            Page::Mapping => self.mapping_page(ui),
            Page::Review | Page::Complete => self.review(ui),
            Page::Publishing => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Writing native documents and import report, then publishing the project folder…");
                });
                ui.label(&self.destination);
                false
            }
        }
    }

    fn source_page(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label(
            "Add KiCad projects (.kicad_pro, .pro), schematics (.kicad_sch, .sch) or boards (.kicad_pcb). Paste a path and press Enter to add it. Next includes any typed path. Leave empty for libraries only.",
        );
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.source)
                .desired_width(f32::INFINITY)
                .hint_text("Design file path"),
        );
        if !self.focused {
            field.request_focus();
            self.focused = true;
        }
        if field.changed() {
            self.edited = Some(ui.input(|i| i.time));
            self.source_preview = None;
            self.error.clear();
            self.highlight(None, false);
        }
        egui::Frame::group(ui.style())
            .fill(ui.visuals().extreme_bg_color)
            .inner_margin(4.)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height((ui.ctx().content_rect().height() - 560.).clamp(65., 205.));
                ui.strong("KiCad Design Files");
                ui.separator();
                self.design_rows(ui);
                if !self.source.trim().is_empty() {
                    if ui
                        .add(
                            egui::Button::selectable(self.selected, &self.source)
                                .wrap()
                                .min_size(egui::vec2(0., 22.)),
                        )
                        .clicked()
                    {
                        self.highlight(None, ui.input(|i| i.modifiers.command));
                    }
                } else if !self.has_rows() {
                    ui.weak("No design selected");
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add…").clicked()
                && let Some(files) = crate::desktop::file_dialog()
                    .add_filter(
                        "KiCad design files",
                        &[
                            "kicad_pro",
                            "kicad_sch",
                            "kicad_pcb",
                            "pro",
                            "sch",
                            "PRO",
                            "SCH",
                            "KICAD_PRO",
                            "KICAD_SCH",
                            "KICAD_PCB",
                        ],
                    )
                    .add_filter("Legacy KiCad files", &["sch", "pro", "SCH", "PRO"])
                    .pick_files()
            {
                self.browse_designs(files);
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !self.source.trim().is_empty()
                && (ui.button("Add Path").clicked() || enter)
                && self.append_designs(vec![self.source.trim().into()])
            {
                field.request_focus();
            }
            if ui
                .add_enabled(
                    self.has_selected() || self.selected && !self.source.is_empty(),
                    egui::Button::new("Remove"),
                )
                .clicked()
            {
                self.remove_selected();
                field.request_focus();
            }
        });
        ui.separator();
        if self.has_rows() && self.source.trim().is_empty() {
            return self.source_counts(ui);
        }
        let project = Path::new(self.source.trim());
        if !self.source.trim().is_empty()
            && self
                .edited
                .is_some_and(|edited| ui.input(|i| i.time) - edited < 0.25)
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(260));
            return false;
        }
        let input = if self.source.trim().is_empty() {
            Input::Project
        } else {
            match self
                .source_preview
                .get_or_insert_with(|| SourcePreview::probe(project))
            {
                Ok(preview) => preview.kind,
                Err(e) => {
                    self.schematic_only = false;
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("Check {} and retry. {e:#}", project.display()),
                    );
                    if ui.button("Recheck file").clicked() {
                        self.source_preview = None;
                        field.request_focus();
                    }
                    return false;
                }
            }
        };
        if input == Input::Project {
            ui.label("By default, import project schematics and PCB with the source layout.");
            ui.checkbox(
                &mut self.schematic_only,
                "Schematics only (start with an empty PCB)",
            );
            ui.label("Both project modes compare source PCB connectivity and need linked footprints for placed parts.");
            if self.source.trim().is_empty() {
                return true;
            }
        } else if let Some(limit) = input.limitation() {
            self.schematic_only = false;
            ui.strong(limit);
            if self.has_rows() {
                ui.label("Next checks this loose file against listed projects, sheets and boards.");
            } else {
                ui.label("Only the selected design and its dependencies are read. Same-name projects and companion designs are ignored.");
            }
        }
        let Some(Ok(preview)) = &self.source_preview else {
            return false;
        };
        preview.show(ui);
        true
    }

    fn add_files(&mut self, files: Vec<PathBuf>) -> bool {
        // A cancelled native picker can also return an empty selection.
        if files.is_empty() {
            return false;
        }
        let mut added = std::collections::BTreeSet::new();
        for path in &files {
            if let Err(e) = library_kind(path) {
                self.error = format!("{} · {e}", path.display());
                return false;
            }
            if self.libraries.contains(path) || !added.insert(path.clone()) {
                self.error = format!("Already selected · {}", path.display());
                return false;
            }
        }
        self.error.clear();
        self.selected_libraries = added;
        self.libraries.extend(files);
        true
    }

    fn add_typed(&mut self) -> bool {
        if self.add_files(vec![PathBuf::from(self.library_path.trim())]) {
            self.library_path.clear();
            self.library_preview = None;
            true
        } else {
            false
        }
    }

    fn remove_libraries(&mut self) {
        self.libraries
            .retain(|file| !self.selected_libraries.contains(file));
        self.selected_libraries.clear();
        self.error.clear();
    }
    fn library_page(&mut self, ui: &mut egui::Ui) -> bool {
        if self.source.trim().is_empty() {
            ui.strong("Add at least one library file, or use Back to choose a design.");
        } else {
            ui.label(format!("Optional libraries for {}", self.source.trim()));
        }
        ui.label("Select .kicad_sym or .lib symbols and individual .kicad_mod files inside .pretty folders. Selected definitions share one pair of project libraries.");
        ui.label("Paste one path and press Enter or Add Path. Next includes the typed path.");
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.library_path)
                .desired_width(f32::INFINITY)
                .hint_text("Library file path"),
        );
        if !self.focused {
            field.request_focus();
            self.focused = true;
        }
        if field.changed() {
            self.error.clear();
            self.library_preview = None;
        }
        let valid = if self.library_path.trim().is_empty() {
            false
        } else {
            match self
                .library_preview
                .get_or_insert_with(|| library_kind(Path::new(self.library_path.trim())))
            {
                Ok(kind) => {
                    ui.label(if *kind == eda_model::DocumentKind::SymbolLibrary {
                        "Symbol library"
                    } else {
                        "Footprint"
                    });
                    true
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e.to_string());
                    if ui.button("Recheck file").clicked() {
                        self.library_preview = None;
                        field.request_focus();
                    }
                    false
                }
            }
        };
        ui.horizontal_wrapped(|ui| {
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui
                .add_enabled(valid, egui::Button::new("Add Path"))
                .clicked()
                || valid && enter
            {
                self.add_typed();
                field.request_focus();
            }
        });
        ui.separator();
        egui::Frame::group(ui.style())
            .fill(ui.visuals().extreme_bg_color)
            .inner_margin(4.)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height((ui.ctx().content_rect().height() - 560.).clamp(65., 205.));
                ui.strong("KiCad Symbol and Footprint Library Files");
                ui.separator();
                if self.libraries.is_empty() {
                    ui.weak("No library files selected");
                }
                for file in &self.libraries {
                    let selected = self.selected_libraries.contains(file);
                    if ui
                        .add(
                            egui::Button::selectable(selected, file.display().to_string())
                                .wrap()
                                .min_size(egui::vec2(ui.available_width(), 22.)),
                        )
                        .clicked()
                    {
                        let multi = ui.input(|i| i.modifiers.command);
                        if !multi {
                            self.selected_libraries.clear();
                        }
                        if selected && multi {
                            self.selected_libraries.remove(file);
                        } else {
                            self.selected_libraries.insert(file.clone());
                        }
                    }
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add…").clicked()
                && let Some(files) = crate::desktop::file_dialog()
                    .add_filter(
                        "KiCad library files",
                        &[
                            "kicad_sym",
                            "kicad_mod",
                            "lib",
                            "LIB",
                            "KICAD_SYM",
                            "KICAD_MOD",
                        ],
                    )
                    .add_filter("Legacy KiCad libraries", &["lib", "LIB"])
                    .pick_files()
            {
                self.add_files(files);
            }
            if ui
                .add_enabled(
                    !self.selected_libraries.is_empty(),
                    egui::Button::new("Remove"),
                )
                .clicked()
            {
                self.remove_libraries();
            }
        });
        if self.library_path.trim().is_empty() {
            !self.source.trim().is_empty() || !self.libraries.is_empty()
        } else {
            valid
        }
    }

    fn output_page(&mut self, ui: &mut egui::Ui) -> bool {
        let p = self.preview.as_ref().unwrap();
        ui.strong("Output Directory");
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.destination)
                        .desired_width((ui.available_width() - 126.).max(60.)),
                )
                .changed()
            {
                self.edited = Some(ui.input(|i| i.time));
            }
            if ui.button((surface::gutter("Folder"), "Browse…")).clicked()
                && let Some(dir) = crate::desktop::file_dialog()
                    .set_title("Choose parent folder")
                    .pick_folder()
            {
                let name = Path::new(self.destination.trim())
                    .file_name()
                    .unwrap_or(p.state.manifest.name.as_ref());
                self.destination = dir.join(name).display().to_string();
            }
        });
        ui.label("Enter a new folder. Browse chooses its parent. Existing folders are never overwritten.");
        let folder = Path::new(self.destination.trim());
        let valid = if self
            .edited
            .is_some_and(|edited| ui.input(|i| i.time) - edited < 0.25)
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(260));
            false
        } else {
            match publication::Target::new(folder).and_then(|t| t.available()) {
                Ok(()) => true,
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e.to_string());
                    false
                }
            }
        };
        ui.separator();
        ui.label("Report name (project relative)");
        ui.text_edit_singleline(&mut self.options.name);
        let valid = match record::check_name(&self.options.name, &p.state.manifest) {
            Ok(()) => {
                ui.label(folder.join(&self.options.name).display().to_string());
                valid
            }
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e.to_string());
                false
            }
        };
        ui.strong("Proposed project structure");
        ui.label(self.destination.trim());
        egui::CollapsingHeader::new(format!(
            "Project · {}",
            crate::imported_manifest_filename(&p.state.manifest.name).unwrap()
        ))
        .default_open(true)
        .show(ui, |ui| {
            egui::CollapsingHeader::new("Documents")
                .default_open(true)
                .show(ui, |ui| {
                    for doc in &p.state.manifest.documents {
                        ui.label(&doc.path);
                        for source in p.report.inputs.keys().filter(|file| {
                            if file
                                .extension()
                                .is_some_and(|e| e.eq_ignore_ascii_case("lib"))
                            {
                                doc.kind == eda_model::DocumentKind::SymbolLibrary
                            } else {
                                library_kind(file).ok() == Some(doc.kind)
                            }
                        }) {
                            ui.label(format!("    From {}", source.display()));
                        }
                    }
                });
            ui.label(format!("Report · {}", self.options.name));
        });
        valid
    }

    fn review(&mut self, ui: &mut egui::Ui) -> bool {
        let p = self.preview.as_ref().unwrap();
        let mut enabled = true;
        if let Some(path) = &self.saved {
            ui.strong(format!("Saved {}", path.path.display()));
            ui.label(format!("Finish opens this project. If opening fails or is cancelled, the files and {} remain saved.",self.options.name));
        } else {
            if let Some(issue) = &self.review_issue {
                ui.colored_label(ui.visuals().error_fg_color, issue);
                enabled = false;
            }
            ui.strong(format!(
                "Next {} the reviewed snapshot in {}",
                if self.multi { "confirms" } else { "saves" },
                self.destination.trim()
            ));
            ui.label(if self.multi{"All batch sources are checked again before saving. Go Back to General Options to rescan."}else{"Modern inputs use the frozen analysis. Legacy input changes block saving. Return to General Options to rescan changed files. Local package evidence is rechecked at save."});
            if let Some((label, _)) = &p.link {
                ui.checkbox(&mut self.repair, label);
            }
            if p.report.layers.changed {
                mapping::changes(ui, &p.report.layers);
                let review=ui.checkbox(&mut self.mapping.accepted, "I reviewed the changed artwork against the fixed stack, including impedance, return paths and current capacity");
                if review.gained_focus() {
                    review.scroll_to_me(None);
                }
                enabled &= self.mapping.accepted;
            }
            if p.report.microvias > 0 {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("{} microvias · separate drill program", p.report.microvias),
                );
                ui.checkbox(
                    &mut self.accept_micro,
                    "I will review microvia stack and drill dimensions before fabrication",
                );
                enabled &= self.accept_micro;
            }
        }
        ui.separator();
        ui.label(summary(
            &p.report,
            p.link
                .as_ref()
                .filter(|_| self.repair)
                .map(|l| l.0.as_str()),
        ));
        if p.report.comparison_available
            && (p.report.matching_groups != p.report.schematic_groups
                || p.report.matching_groups != p.report.pcb_groups)
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Group memberships differ. Review connectivity before updating the PCB.",
            );
        }
        if matches!(p.report.input, Input::Project | Input::Schematic) {
            egui::CollapsingHeader::new("Schematic pin groups").show(ui, |ui| {
                for group in &p.report.nets {
                    ui.label(
                        group
                            .iter()
                            .map(|(reference, pin)| format!("{reference}.{pin}"))
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                }
            });
        }
        ui.separator();
        log(ui, p, &self.options);
        enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_format::project_io::load_project;
    use std::fs;

    pub(super) fn fixture(dir: &Path) -> PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
        for file in fs::read_dir(source).unwrap() {
            let f = file.unwrap();
            fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
        dir.join("Dual.kicad_pro")
    }

    #[test]
    fn changed_legacy_sheet_requires_rescan_before_publication() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Header.sch");
        let data = "EESchema Schematic File Version 4\n$Descr A4 11693 8268\nSheet 1 1\n$EndDescr\n$EndSCHEMATC\n";
        fs::write(&path, data)?;
        let preview = Preview::analyze(&path, false)?;
        let dest = dir.path().join("New");
        fs::write(&path, data.replace("11693", "11694"))?;
        let err = publish(&dest, &preview.state, &preview.report).unwrap_err();
        assert!(err.to_string().contains("rescan") && !dest.exists());
        let preview = Preview::analyze(&path, false)?;
        publish(&dest, &preview.state, &preview.report)?;
        assert!(dest.join("Header.cfproj").is_file());
        Ok(())
    }

    #[test]
    fn prior_choice_survives_retry_but_not_changed_evidence() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = fixture(dir.path());
        let file = dir.path().join("Channel.kicad_sch");
        let original = fs::read_to_string(&file)?;
        let start = original.find("(project Dual").unwrap();
        let end = original.find("(project \"\"").unwrap();
        let path = &original[start..end];
        let input = original.replace(
            path,
            &format!(
                "{}{}",
                path.replace("Dual", "Old").replace("D1", "D9"),
                path.replace("Dual", "Other")
            ),
        );
        fs::write(&file, &input)?;
        let mut wizard = ImportWizard {
            page: Page::Libraries,
            source: project.display().to_string(),
            ..Default::default()
        };
        let run = |wizard: &mut ImportWizard| {
            if wizard.page == Page::Libraries {
                wizard.next();
            }
            wizard.next();
            while !wizard.pending.as_ref().unwrap().is_finished() {
                std::thread::yield_now()
            }
            wizard.poll(&egui::Context::default());
            assert_eq!(wizard.page, Page::Analysis);
        };
        run(&mut wizard);
        assert!(wizard.preview.is_none());
        assert!(
            wizard
                .prior
                .as_ref()
                .unwrap()
                .details
                .contains("Suggested \"Other\"")
        );
        wizard.next();
        assert_eq!(wizard.page, Page::Analysis);
        wizard.choice = Some("Other".into());
        for _ in 0..2 {
            wizard.back();
            run(&mut wizard);
            assert!(
                messages(&wizard.preview.as_ref().unwrap().report)
                    .contains("Using prior project \"Other\"")
            );
        }
        fs::write(file, input.replace("LED", "Changed"))?;
        wizard.back();
        run(&mut wizard);
        assert!(wizard.preview.is_none() && wizard.choice.is_none() && wizard.prior.is_some());
        assert!(!dir.path().join("Dual-Copperfold").exists());
        Ok(())
    }

    #[test]
    fn library_list_snapshot_and_recovery() {
        let mut w = ImportWizard::default();
        w.next();
        w.next();
        assert_eq!(w.page, Page::Libraries);
        w.library_path = "Legacy.lib".into();
        w.next();
        assert!(w.error.contains("modern KiCad") && w.pending.is_none());
        let src = tempfile::tempdir().unwrap();
        let symbols = src.path().join("My parts.kicad_sym");
        let footprints = src.path().join("CF-AXIAL.kicad_mod");
        let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/libraries/copperfold-kicad-sample");
        fs::copy(sample.join("CF-D2.kicad_sym"), &symbols).unwrap();
        fs::copy(sample.join("CF-AXIAL.kicad_mod"), &footprints).unwrap();
        assert!(w.add_files(vec![symbols.clone(), footprints.clone()]));
        let selection = w.selected_libraries.clone();
        assert_eq!(selection.len(), 2);
        assert!(!w.add_files(vec![]));
        assert_eq!(w.selected_libraries, selection);
        assert!(!w.add_files(vec![symbols.clone()]));
        assert_eq!(w.libraries.len(), 2);
        w.remove_libraries();
        assert!(w.libraries.is_empty());
        w.library_path = symbols.display().to_string();
        assert!(w.add_typed());
        w.library_path = footprints.display().to_string();
        let ctx = egui::Context::default();
        let scan = |w: &mut ImportWizard| {
            if w.page == Page::Libraries {
                w.next();
            }
            w.next();
            while !w.pending.as_ref().unwrap().is_finished() {
                std::thread::yield_now();
            }
            w.poll(&ctx);
        };
        scan(&mut w);
        let snapshot = w.preview.clone().unwrap();
        assert!(w.destination.ends_with("My parts-Copperfold"));
        w.accept_micro = true;
        w.repair = true;
        w.back();
        assert!(w.preview.is_none() && !w.accept_micro && !w.repair && w.destination.is_empty());
        assert_eq!(w.libraries.len(), 2);
        fs::write(&footprints, "broken").unwrap();
        scan(&mut w);
        assert!(w.preview.is_none() && w.error.contains("CF-AXIAL"));
        w.back();
        w.remove_libraries();
        scan(&mut w);
        assert!(w.preview.unwrap().state.footprints.footprints.is_empty());
        drop(src);
        let out = tempfile::tempdir().unwrap();
        let folder = out.path().join("Library copy");
        let saved = snapshot.save(&folder, false).unwrap();
        let state = load_project(&saved.path).unwrap();
        assert_eq!(state.manifest.documents.len(), 2);
        assert_eq!(state.footprints.footprints.len(), 1);
        let log = fs::read_to_string(folder.join(LOG)).unwrap();
        assert!(
            log.contains("My parts.kicad_sym")
                && log.contains("CF-AXIAL.kicad_mod")
                && log.contains("Copperfold:CF-AXIAL")
        );
        assert!(log.contains("1 symbol · 0 linked · 1 footprint\n"));
        assert!(
            log.contains("Output symbols.cfschlib") && log.contains("Output footprints.cfpcblib")
        );
        assert!(!log.contains(['→', '←']));
        assert!(
            !log.contains("Connected groups")
                && !log.contains("sheets ·")
                && !log.contains("empty PCB")
        );
    }

    #[test]
    fn replacing_project_with_standalone_files_publishes_only_reviewed_members() {
        let dir = tempfile::tempdir().unwrap();
        let project = fixture(dir.path());
        let ctx = egui::Context::default();
        let mut wizard = ImportWizard {
            schematic_only: true,
            ..Default::default()
        };
        for (ext, kind) in [("kicad_sch", Input::Schematic), ("kicad_pcb", Input::Board)] {
            wizard.source = project.with_extension(ext).display().to_string();
            wizard.next();
            if wizard.page == Page::Libraries {
                wizard.next();
            }
            wizard.next();
            while !wizard.pending.as_ref().unwrap().is_finished() {
                std::thread::yield_now();
            }
            wizard.poll(&ctx);
            let preview = wizard.preview.as_ref().unwrap();
            assert!(preview.report.input == kind);
            let folder = dir.path().join(ext);
            let published = preview.save(&folder, false).unwrap();
            assert!(preview.save(&folder, false).is_err());
            let reopened = load_project(&published.path).unwrap();
            assert_eq!(
                reopened.manifest.documents.len(),
                preview.report.generated.len()
            );
            assert_eq!(
                fs::read_dir(&folder).unwrap().count(),
                preview.report.generated.len() + 2
            );
            let log = fs::read_to_string(folder.join(LOG)).unwrap();
            assert!(log.contains(kind.limitation().unwrap()));
            assert!(!log.contains("exact matches") && !log.contains("empty PCB"));
            wizard.back();
            wizard.back();
            assert!(wizard.preview.is_none() && wizard.destination.is_empty());
        }
    }

    #[test]
    fn navigation_preserves_output_until_rescan_and_discards_stale_analysis() {
        let dir = tempfile::tempdir().unwrap();
        let project = fixture(dir.path());
        let ctx = egui::Context::default();
        let mut wizard = ImportWizard {
            source: project.display().to_string(),
            schematic_only: true,
            ..Default::default()
        };
        for loose in ["Dual.sch", "Dual.lib", "Dual.pro", "file"] {
            assert!(project_path(loose).is_none());
        }
        wizard.next();
        assert_eq!(wizard.page, Page::Libraries);
        wizard.next();
        assert_eq!(wizard.page, Page::General);
        wizard.next();
        while !wizard.pending.as_ref().unwrap().is_finished() {
            std::thread::yield_now();
        }
        wizard.poll(&ctx);
        assert_eq!(wizard.page, Page::Analysis);
        let report = &wizard.preview.as_ref().unwrap().report;
        assert!(report.board_summary.is_none());
        assert_eq!(
            (report.documents, report.occurrences, report.components),
            (2, 3, 2)
        );
        wizard.next();
        let edited = dir.path().join("my project");
        wizard.destination = edited.display().to_string();
        wizard.next();
        assert_eq!(wizard.page, Page::Schematic);
        wizard.next();
        assert_eq!(wizard.page, Page::Review);
        wizard.back();
        assert_eq!(wizard.page, Page::Schematic);
        wizard.back();
        assert_eq!(wizard.page, Page::Output);
        wizard.back();
        wizard.next();
        assert_eq!(wizard.destination, edited.display().to_string());
        assert!(!edited.exists());
        wizard.back();
        wizard.back();
        assert_eq!(wizard.page, Page::General);
        wizard.back();
        assert_eq!(wizard.page, Page::Libraries);
        wizard.back();
        assert_eq!(wizard.page, Page::Source);
        assert!(wizard.destination.is_empty() && wizard.schematic_only);
        let (tx, rx) = std::sync::mpsc::channel();
        wizard.page = Page::Analysis;
        wizard.pending = Some(std::thread::spawn(move || rx.recv().unwrap()));
        wizard.back();
        wizard.source = dir.path().join("missing.kicad_pro").display().to_string();
        wizard.next();
        tx.send(Preview::analyze(&project, true)).unwrap();
        while !wizard.pending.as_ref().unwrap().is_finished() {
            std::thread::yield_now();
        }
        wizard.poll(&ctx);
        assert!(wizard.preview.is_none() && wizard.error.contains("missing.kicad_pro"));
    }

    #[test]
    fn narrow_keyboard_review_does_not_publish_on_repeat() {
        let dir = tempfile::tempdir().unwrap();
        let project = fixture(dir.path());
        let ctx = egui::Context::default();
        let mut wizard = ImportWizard {
            open: true,
            source: project.display().to_string(),
            ..Default::default()
        };
        let render = |wizard: &mut ImportWizard, key| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(430., 340.),
                )),
                ..Default::default()
            };
            if let Some((key, pressed)) = key {
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                });
            }
            ctx.run_pass(input, |ctx| {
                wizard.show(ctx);
            })
            .textures_delta
            .clear();
            let area = ctx
                .memory(|m| m.area_rect(egui::Id::unique("KiCad Import Wizard")))
                .unwrap();
            assert!(area.width() <= 430. && area.height() <= 340., "{area:?}");
        };
        render(&mut wizard, None);
        render(&mut wizard, None);
        assert!(ctx.memory(|m| m.focused().is_some()));
        wizard.preview = Some(Arc::new(Preview::analyze(&project, false).unwrap()));
        wizard.page = Page::Output;
        wizard.destination = dir
            .path()
            .join("long folder ".repeat(12))
            .display()
            .to_string();
        render(&mut wizard, None);
        render(&mut wizard, None);
        let mut found = false;
        for _ in 0..16 {
            render(&mut wizard, Some((egui::Key::Tab, true)));
            render(&mut wizard, Some((egui::Key::Tab, false)));
            if let Some(id) = ctx.memory(|m| m.focused())
                && let Some(button) = ctx.read_response(id)
                && button.rect.center().x > 250.
                && button.rect.center().y > 260.
            {
                found = true;
                break;
            }
        }
        assert!(found);
        render(&mut wizard, Some((egui::Key::Enter, true)));
        assert_eq!(wizard.page, Page::Schematic);
        render(&mut wizard, Some((egui::Key::Enter, true)));
        assert_eq!(wizard.page, Page::Schematic);
        wizard.next();
        assert_eq!(wizard.page, Page::Pcb);
        render(&mut wizard, None);
        wizard.next();
        assert_eq!(wizard.page, Page::Mapping);
        render(&mut wizard, Some((egui::Key::Enter, true)));
        assert_eq!(wizard.page, Page::Mapping);
        wizard.next();
        assert_eq!(wizard.page, Page::Review);
        render(&mut wizard, Some((egui::Key::Enter, true)));
        assert!(ctx.memory(|m| m.focused().is_none()));
        // A held key on Wayland may also arrive as fresh presses.
        for _ in 0..3 {
            render(&mut wizard, Some((egui::Key::Enter, false)));
            render(&mut wizard, Some((egui::Key::Enter, true)));
        }
        assert!(wizard.saving.is_none());
        assert_eq!(wizard.page, Page::Review);
        render(&mut wizard, Some((egui::Key::Escape, true)));
        assert!(!wizard.open);
    }

    #[test]
    fn scrolled_review_reveals_save_failure_changed_path_and_collision() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut wizard = ImportWizard {
            open: true,
            page: Page::Review,
            preview: Some(Arc::new(
                Preview::analyze(&fixture(dir.path()), false).unwrap(),
            )),
            destination: dir.path().join("first").display().to_string(),
            ..Default::default()
        };
        let visible = |wizard: &mut ImportWizard, scroll: bool, prefix: &str| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900., 600.),
                )),
                events: vec![egui::Event::PointerMoved(egui::pos2(450., 300.))],
                ..Default::default()
            };
            let mut out = ctx.run_pass(input, |ctx| {
                if scroll {
                    ctx.input_mut(|i| i.smooth_scroll_delta.y = -1000.);
                }
                wizard.show(ctx);
            });
            out.textures_delta.clear();
            out.shapes.iter().any(|shape| {
                matches!(&shape.shape,
                egui::Shape::Text(t) if t.galley.text().starts_with(prefix)
                    && shape.clip_rect.contains(t.visual_bounding_rect().center()))
            })
        };
        let scroll_down = |wizard: &mut ImportWizard| {
            assert!(visible(wizard, true, "Next saves"));
            assert!(!visible(wizard, false, "Next saves"));
        };
        visible(&mut wizard, false, "");
        visible(&mut wizard, false, "");
        scroll_down(&mut wizard);
        wizard.page = Page::Publishing;
        wizard.saving = Some(std::thread::spawn(|| anyhow::bail!("permission denied")));
        while !wizard.saving.as_ref().unwrap().is_finished() {
            std::thread::yield_now();
        }
        assert!(visible(&mut wizard, false, "Cannot publish"));
        scroll_down(&mut wizard);
        wizard.back();
        let changed = dir.path().join("second");
        wizard.destination = changed.display().to_string();
        wizard.next();
        assert!(visible(
            &mut wizard,
            false,
            &format!("Next saves the reviewed snapshot in {}", changed.display())
        ));
        scroll_down(&mut wizard);
        fs::create_dir(changed).unwrap();
        assert!(visible(&mut wizard, false, "Choose a new folder"));
    }

    #[test]
    fn import_retains_native_looking_source_stems() -> Result<()> {
        for stem in ["Rev.A.EDAPROJ", "Rev.A.cfpcb"] {
            let dir = tempfile::tempdir()?;
            let root = dir.path();
            fixture(root);
            for entry in fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()? {
                let name = entry.file_name();
                if let Some(ext) = name.to_string_lossy().strip_prefix("Dual.") {
                    fs::rename(entry.path(), root.join(format!("{stem}.{ext}")))?;
                }
            }
            let channel = root.join("Channel.kicad_sch");
            let text = fs::read_to_string(&channel)?;
            fs::write(
                channel,
                text.replace("(project Dual ", &format!("(project {stem} ")),
            )?;
            let preview = Preview::analyze(&root.join(format!("{stem}.kicad_pro")), false)?;
            let expected = format!("{stem}.cfproj");
            let published = preview.save(&root.join("desktop"), false)?;
            let cli = crate::save_import(&root.join("cli"), &preview.state)?;
            for path in [published.path, cli] {
                assert_eq!(path.file_name().unwrap(), expected.as_str());
                assert_eq!(load_project(&path)?.manifest.id, preview.state.manifest.id);
            }
        }
        Ok(())
    }

    #[test]
    fn worker_results_schedule_layout_without_pointer_input() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let project = fixture(dir.path());
        let mut wizard = ImportWizard {
            source: project.display().to_string(),
            ..Default::default()
        };
        fn ready<T: Send + 'static>(value: T) -> JoinHandle<T> {
            let handle = std::thread::spawn(move || value);
            while !handle.is_finished() {
                std::thread::yield_now();
            }
            handle
        }
        let poll = |wizard: &mut ImportWizard| {
            for _ in 0..4 {
                ctx.run_pass(Default::default(), |_| {})
                    .textures_delta
                    .clear();
            }
            ctx.run_pass(Default::default(), |ctx| {
                assert!(!ctx.has_requested_repaint());
                wizard.poll(ctx);
                assert!(ctx.has_requested_repaint());
            })
            .textures_delta
            .clear();
        };
        wizard.pending = Some(ready(Err(anyhow::anyhow!("analysis failed"))));
        poll(&mut wizard);
        wizard.pending = Some(ready(Preview::analyze(&project, false)));
        poll(&mut wizard);
        wizard.saving = Some(ready(Err(anyhow::anyhow!("save failed"))));
        poll(&mut wizard);
        wizard.saving = Some(ready(
            wizard
                .preview
                .as_ref()
                .unwrap()
                .save(&dir.path().join("new"), false),
        ));
        poll(&mut wizard);
        assert!(wizard.saved.is_some());
    }

    #[test]
    fn wizard_page_starts_below_header() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut wizard = ImportWizard {
            open: true,
            ..Default::default()
        };
        for label in ["KiCad Design Files", "Output Directory", "Saved "] {
            let render = |wizard: &mut ImportWizard| {
                let mut out = ctx.run_pass(Default::default(), |ctx| {
                    wizard.show(ctx);
                });
                out.textures_delta.clear();
                out.shapes
            };
            render(&mut wizard);
            let shapes = render(&mut wizard);
            let rect = |prefix: &str| {
                shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                            Some(t.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing {prefix}"))
            };
            let title = rect("KiCad Import Wizard");
            let first = rect(label);
            assert!(
                first.top() > title.bottom(),
                "{label}: {first:?} overlaps {title:?}"
            );
            if let Some(preview) = &wizard.preview {
                if wizard.saved.is_none() {
                    wizard.page = Page::Complete;
                    wizard.saved = Some(preview.save(&dir.path().join("new"), false).unwrap());
                }
            } else {
                wizard.page = Page::Output;
                wizard.preview = Some(Arc::new(
                    Preview::analyze(&fixture(dir.path()), false).unwrap(),
                ));
            }
        }
    }

    #[test]
    fn repeated_import_keeps_completion_stable_after_spinner() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let project = fixture(dir.path());
        let preview = Arc::new(Preview::analyze(&project, false).unwrap());
        let frame = |wizard: &mut ImportWizard, moved: bool| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280., 960.),
                )),
                ..Default::default()
            };
            if moved {
                input
                    .events
                    .push(egui::Event::PointerMoved(egui::pos2(610., 700.)));
            }
            ctx.run_pass(input, |ctx| {
                wizard.show(ctx);
            })
            .textures_delta
            .clear();
            ctx.memory(|m| m.area_rect(egui::Id::unique("KiCad Import Wizard")))
                .unwrap()
        };
        for name in ["first", "q"] {
            let mut wizard = ImportWizard {
                open: true,
                ..Default::default()
            };
            frame(&mut wizard, false);
            wizard.preview = Some(preview.clone());
            frame(&mut wizard, false);
            let (tx, rx) = std::sync::mpsc::channel();
            wizard.page = Page::Publishing;
            wizard.saving = Some(std::thread::spawn(move || rx.recv().unwrap()));
            for _ in 0..3 {
                frame(&mut wizard, false);
            }
            tx.send(preview.save(&dir.path().join(name), false))
                .unwrap();
            while !wizard.saving.as_ref().unwrap().is_finished() {
                std::thread::yield_now();
            }
            frame(&mut wizard, false);
            let idle = frame(&mut wizard, false);
            assert!(idle.height() > 600., "{idle:?}");
            assert_eq!(idle, frame(&mut wizard, true));
        }
    }

    #[test]
    fn reviewed_snapshot_survives_source_changes_and_relocation() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let project = fixture(dir);
        let full = Preview::analyze(&project, false).unwrap();
        let sheets = Preview::analyze(&project, true).unwrap();
        fs::remove_file(project.with_extension("kicad_pcb")).unwrap();
        assert!(
            eda_engine::kicad_project::inspect(&project)
                .unwrap()
                .board
                .is_none()
        );
        for mode in [false, true] {
            assert!(Preview::analyze(&project, mode).is_err());
        }
        fs::write(dir.join("Channel.kicad_sch"), "invalid").unwrap();
        for (name, p) in [("combined", &full), ("schematics", &sheets)] {
            let target = dir.join("new project");
            let path = p.save(&target, false).unwrap().path;
            let moved = dir.join(name);
            fs::rename(&target, &moved).unwrap();
            let reopened = load_project(&moved.join(path.file_name().unwrap())).unwrap();
            assert_eq!(reopened.manifest.id, p.state.manifest.id);
            assert_eq!(reopened.pcb.tracks, p.state.pcb.tracks);
            assert_eq!(reopened.schematic.sheets.len(), 2);
            let log = fs::read_to_string(moved.join(LOG)).unwrap();
            assert!(!log.contains(dir.to_str().unwrap()));
            assert!(log.contains("Channel.kicad_sch · 2 sheet instances"));
            if name == "combined" {
                for note in [
                    "Dual.kicad_pcb · Hatched copper",
                    "Dual.kicad_pcb · Saved KiCad teardrops",
                    "Dual.kicad_pro · Minimum via annular ring",
                ] {
                    assert!(log.contains(note), "{log}");
                }
                assert!(log.contains("In1.Cu to Mid-Layer 1 · In2.Cu to Mid-Layer 2"));
                assert!(
                    log.contains("Dual.kicad_dru · Review custom rule Unsupported pair"),
                    "{log}"
                );
            } else {
                assert!(reopened.pcb.components.is_empty());
            }
        }
    }

    #[test]
    fn finish_rejects_replaced_import_and_in_place_manifest_change() {
        let dir = tempfile::tempdir().unwrap();
        let project = fixture(dir.path());
        let original = Preview::analyze(&project, false).unwrap();
        let other = Preview::analyze(&project, false).unwrap();
        assert_ne!(original.state.manifest.id, other.state.manifest.id);
        let folder = dir.path().join("saved");
        let saved = original.save(&folder, false).unwrap();
        saved.check().unwrap();
        // Windows forbids moving a folder with an open child. Keep
        // the original file handle live while replacing its old path.
        let prior = dir.path().join("original.cfproj");
        fs::rename(&saved.path, &prior).unwrap();
        fs::rename(&folder, dir.path().join("moved")).unwrap();
        let replacement = other.save(&folder, false).unwrap();
        assert!(saved.check().is_err());
        replacement.check().unwrap();
        let bytes = fs::read(prior).unwrap();
        fs::write(&replacement.path, bytes).unwrap();
        assert_eq!(
            same_file::Handle::from_path(&replacement.path).unwrap(),
            replacement.file
        );
        assert!(replacement.check().is_err());
    }

    #[test]
    fn late_failure_cleans_only_staging_and_allows_retry() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let p = Preview::analyze(&fixture(dir), false).unwrap();
        let target = dir.join("new");
        let path = target.join("Dual.cfproj");
        let count = || fs::read_dir(dir).unwrap().count();
        let before = count();
        // Duplicate the first staged path. The second create_new must fail.
        let failure = super::super::startup::stage_files(
            &path,
            |manifest| {
                let mut files = eda_format::project_io::render_starter(manifest, &p.state)?;
                files.insert(1, files[0].clone());
                Ok(files)
            },
            |_| panic!("published partial project"),
        );
        assert!(failure.is_err());
        assert_eq!(count(), before);
        assert!(!target.exists());
        let race = super::super::startup::stage_files(
            &path,
            |manifest| Ok(eda_format::project_io::render_starter(manifest, &p.state)?),
            |_| {
                fs::create_dir(&target)?;
                fs::write(target.join("other"), "keep")?;
                Ok(())
            },
        );
        assert!(race.is_err());
        assert!(p.save(&target, false).is_err());
        assert_eq!(count(), before + 1);
        assert_eq!(fs::read_to_string(target.join("other")).unwrap(), "keep");
        assert!(!path.exists());
        fs::rename(&target, dir.join("competitor")).unwrap();
        assert_eq!(
            p.save(&target, false).unwrap().path,
            path.canonicalize().unwrap()
        );
    }

    #[test]
    fn equal_counts_do_not_match_different_pad_memberships() {
        let d = tempfile::tempdir().unwrap();
        let project = fixture(d.path());
        let board = project.with_extension("kicad_pcb");
        // Move only D1's VCC assignment from K to A. The shared footprint
        // stays identical while one of the two physical members differs.
        let text = fs::read_to_string(&board)
            .unwrap()
            .replacen("(size 3 1)(net 1 VCC)", "(size 3 1)", 1)
            .replacen("(size 2 1)", "(size 2 1)(net 1 VCC)", 1);
        fs::write(board, text).unwrap();
        let p = Preview::analyze(&project, true).unwrap();
        assert_eq!(
            (
                p.report.schematic_groups,
                p.report.pcb_groups,
                p.report.matching_groups
            ),
            (1, 1, 0)
        );
        assert!(messages(&p.report).contains("no exact match"));
        assert!(Preview::analyze(&project, false).is_err());
        let mut wizard = ImportWizard {
            page: Page::Analysis,
            preview: Some(Arc::new(p)),
            accept_micro: true,
            repair: true,
            ..Default::default()
        };
        wizard.back();
        assert!(!wizard.accept_micro && !wizard.repair && wizard.preview.is_none());
    }
}
