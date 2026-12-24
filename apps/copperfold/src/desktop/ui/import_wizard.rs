//! Both hosts activate only after exclusive publication and explicit Finish.
use super::project_picker::Destination;
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eda_engine::kicad_project::{Conversion, convert_project, convert_schematic, suggested_link};
use eda_model::{ProjectState, Track};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread::JoinHandle,
};

const LOG: &str = "KiCad import.txt";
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
    stage_import(folder, state, report, None).map(drop)
}

fn stage_import(
    folder: &Path,
    state: &ProjectState,
    report: &Conversion,
    repair: Option<&str>,
) -> Result<Destination> {
    destination(folder)?;
    let filename = crate::imported_manifest_filename(&state.manifest.name)?;
    let folder = std::path::absolute(folder)?;
    let path = folder
        .parent()
        .context("Missing project parent")?
        .canonicalize()?
        .join(folder.file_name().context("Missing project directory")?)
        .join(&filename);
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
            let mut files = eda_format::project_io::render_starter(manifest, state)?;
            let log = format!(
                "KiCad import · {}\n{}\n{}\n",
                filename,
                summary(report, repair),
                messages(report)
            );
            files.push((manifest.with_file_name(LOG), log.into_bytes()));
            Ok(files)
        },
        |manifest| {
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
    let mut lines = vec![
        format!(
            "{} sheets · {} instances · {} physical components",
            r.documents, r.occurrences, r.components
        ),
        format!(
            "Connected groups · {} exact matches · {} schematic · {} PCB",
            r.matching_groups, r.schematic_groups, r.pcb_groups
        ),
    ];
    if let Some(board) = &r.board_summary {
        lines.push(format!("Before optional repair · {board}"));
        lines.push(format!(
            "Copper, top to bottom · {}",
            r.copper_mapping.join(" · ")
        ));
        lines.push(repair.map_or_else(
            || "No tracks added".into(),
            |label| format!("One additional track · {label}"),
        ));
    } else {
        lines.push(
            "Schematics only · empty PCB · comparison uses the source board when present".into(),
        );
    }
    lines.push("Check manufacturing requirements separately, even with clean DRC.".into());
    lines.join("\n")
}

fn messages(r: &Conversion) -> String {
    let mut lines = vec!["Source files".to_owned()];
    for (file, description) in &r.inputs {
        lines.push(format!("{} · {description}", file.display()));
    }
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
            lines.push(format!("{source} · {note}"));
        }
    }
    lines.join("\n")
}

impl Preview {
    fn analyze(project: &Path, only: bool) -> Result<Self> {
        let (state, report) = if only {
            convert_schematic(project)?
        } else {
            convert_project(project)?
        };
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
    fn save(&self, folder: &Path, repair: bool) -> Result<Destination> {
        if repair && let Some((label, track)) = &self.link {
            let mut output = self.state.clone();
            output.pcb.tracks.push(track.clone());
            output.pcb.revision += 1;
            stage_import(folder, &output, &self.report, Some(label))
        } else {
            stage_import(folder, &self.state, &self.report, None)
        }
    }
}

#[derive(Default)]
pub(super) struct ImportWizard {
    pub open: bool,
    schematic_only: bool,
    repair: bool,
    accept_micro: bool,
    pending: Option<JoinHandle<Result<Preview>>>,
    saving: Option<JoinHandle<Result<Destination>>>,
    saved: Option<Destination>,
    source: String,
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

fn path_field(ui: &mut egui::Ui, value: &mut String, folder: Option<&str>) {
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(value).desired_width((ui.available_width() - 150.).max(80.)),
        );
        if ui.button("Browse…").clicked() {
            let dialog = rfd::FileDialog::new();
            let selected = if let Some(name) = folder {
                dialog
                    .set_title("Choose parent folder")
                    .pick_folder()
                    .map(|dir| dir.join(name))
            } else {
                dialog
                    .add_filter("KiCad project", &["kicad_pro"])
                    .pick_file()
            };
            if let Some(file) = selected {
                *value = file.display().to_string();
            }
        }
        if ui.button("Clear").clicked() {
            value.clear();
        }
    });
}

impl ImportWizard {
    pub fn menu(&mut self, ui: &mut egui::Ui) {
        if ui.button((surface::gutter(""), "Import Wizard…")).clicked() {
            self.open = true;
            ui.close();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        // The centered modal positions itself using the previous frame's size.
        // Give each result page a second layout even when the mouse is idle.
        if self.pending.as_ref().is_some_and(JoinHandle::is_finished) {
            ctx.request_repaint();
            match result(self.pending.take().unwrap()) {
                Ok(p) => {
                    self.destination = Path::new(self.source.trim())
                        .with_file_name(format!("{}-Copperfold", p.state.manifest.name))
                        .display()
                        .to_string();
                    self.preview = Some(Arc::new(p));
                }
                Err(e) => self.error = format!("Cannot convert · {e:#}"),
            }
        }
        if self.saving.as_ref().is_some_and(JoinHandle::is_finished) {
            ctx.request_repaint();
            match result(self.saving.take().unwrap()) {
                Ok(path) => self.saved = Some(path),
                Err(e) => self.error = format!("Cannot publish · {e:#}"),
            }
        }
    }

    // Each centered area caches its own previous size. A progress indicator
    // must never supply the available height for the next scrollable page.
    fn page(&self) -> &'static str {
        if self.pending.is_some() {
            "KiCad analysis"
        } else if self.saving.is_some() {
            "KiCad publication"
        } else if self.saved.is_some() {
            "KiCad completion"
        } else if self.preview.is_some() {
            "KiCad review"
        } else {
            "KiCad source"
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<Destination> {
        let publishing = self.saving.is_some();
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
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        self.poll(ctx);
        let mut finish = false;
        let dialog = surface::dialog(ctx, self.page()).show(ctx, |ui| {
            if self.pending.is_some() || self.saving.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                ui.horizontal(|ui| {
                    ui.spinner();
                    if self.saving.is_some() {
                        ui.label("Saving and checking project…");
                    } else {
                        ui.label("Reading design and checking connectivity…");
                        if ui.button("Cancel").clicked() {
                            ui.close_kind(egui::UiKind::Modal);
                        }
                    }
                });
                return;
            }
            // Changing the parent's height resets the layout cursor in egui.
            // Size it before allocating the heading and separator.
            const MAX_HEIGHT: f32 = 680.;
            ui.set_max_height(MAX_HEIGHT);
            let bounds = surface::title(ui, "Import Wizard", surface::Size::Review);
            let height = bounds.y.min(MAX_HEIGHT);
            let enabled = egui::ScrollArea::vertical()
                .auto_shrink([false, self.preview.is_none()])
                .max_height((height - 80.).max(50.))
                .show(ui, |ui| self.details(ui))
                .inner;
            ui.separator();
            ui.horizontal(|ui| {
                if self.saved.is_some() {
                    finish = ui.button("Finish").clicked() && !publishing;
                    return;
                }
                if self.preview.is_some() && ui.button("Back").clicked() {
                    self.back();
                    return;
                }
                if ui.add_enabled(enabled, egui::Button::new("Next")).clicked() && !close && !escape
                {
                    self.error.clear();
                    if let Some(preview) = self.preview.clone() {
                        let folder = PathBuf::from(self.destination.trim());
                        let repair = self.repair;
                        self.saving =
                            Some(std::thread::spawn(move || preview.save(&folder, repair)));
                    } else {
                        let project = PathBuf::from(self.source.trim());
                        let only = self.schematic_only;
                        self.pending =
                            Some(std::thread::spawn(move || Preview::analyze(&project, only)));
                    }
                    ctx.request_repaint();
                }
                if ui.button("Cancel").clicked() {
                    ui.close_kind(egui::UiKind::Modal);
                }
            });
        });
        if finish
            || (!publishing && self.saving.is_none() && (close || escape || dialog.should_close()))
        {
            let path = self.saved.take().filter(|_| finish);
            *self = Self::default();
            ctx.request_repaint();
            return path;
        }
        None
    }

    fn details(&mut self, ui: &mut egui::Ui) -> bool {
        let mut enabled = true;
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        if let Some(p) = &self.preview {
            if let Some(path) = &self.saved {
                ui.strong(format!("Saved {}", path.path.display()));
                ui.label(format!("Finish opens this project. If opening fails or is cancelled, the files and {LOG} remain saved."));
            } else {
                ui.strong("New project folder");
                path_field(ui, &mut self.destination, Some(&p.state.manifest.name));
                if let Err(e) = destination(Path::new(self.destination.trim())) {
                    ui.colored_label(ui.visuals().warn_fg_color, e.to_string());
                    enabled = false;
                }
                ui.label(concat!(
                    "Next saves the reviewed snapshot. Later source changes are ignored. ",
                    "Use Back to analyze again."
                ));
                if let Some((label, _)) = &p.link {
                    ui.checkbox(&mut self.repair, label);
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
            if p.report.matching_groups != p.report.schematic_groups
                || p.report.matching_groups != p.report.pcb_groups
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Group memberships differ. Review connectivity before updating the PCB.",
                );
            }
            if self.saved.is_none() {
                ui.strong("Proposed project structure");
                let folder = Path::new(self.destination.trim());
                ui.label(
                    folder
                        .join(crate::imported_manifest_filename(&p.state.manifest.name).unwrap())
                        .display()
                        .to_string(),
                );
                for doc in &p.state.manifest.documents {
                    ui.label(&doc.path);
                }
                ui.label(LOG);
            }
            ui.separator();
            for line in messages(&p.report).lines() {
                if line.starts_with("Manual review") {
                    ui.colored_label(ui.visuals().warn_fg_color, line);
                } else {
                    ui.label(line);
                }
            }
        } else {
            ui.strong("KiCad Design Files");
            ui.label("KiCad project (.kicad_pro) with matching schematic and PCB");
            path_field(ui, &mut self.source, None);
            ui.checkbox(
                &mut self.schematic_only,
                "Schematics only (start with an empty PCB)",
            );
            ui.label("Both modes need linked footprints for placed parts and compare source PCB connectivity.");
            enabled = !self.source.trim().is_empty();
        }

        enabled
    }

    fn back(&mut self) {
        self.preview = None;
        self.repair = false;
        self.accept_micro = false;
        self.error.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_format::project_io::load_project;
    use std::fs;

    fn fixture(dir: &Path) -> PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
        for file in fs::read_dir(source).unwrap() {
            let f = file.unwrap();
            fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
        dir.join("Dual.kicad_pro")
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
        for label in ["KiCad Design Files", "New project folder", "Saved "] {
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
            let title = rect("Import Wizard");
            let first = rect(label);
            assert!(
                first.top() > title.bottom(),
                "{label}: {first:?} overlaps {title:?}"
            );
            if let Some(preview) = &wizard.preview {
                if wizard.saved.is_none() {
                    wizard.saved = Some(preview.save(&dir.path().join("new"), false).unwrap());
                }
            } else {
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
            ctx.memory(|m| m.area_rect(egui::Id::unique(wizard.page())))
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
            preview: Some(Arc::new(p)),
            accept_micro: true,
            repair: true,
            ..Default::default()
        };
        wizard.back();
        assert!(!wizard.accept_micro && !wizard.repair && wizard.preview.is_none());
    }
}
