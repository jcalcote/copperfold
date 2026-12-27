//! Save Project As uses the selected live owner and a fresh, unopened destination.
//! The original writer stays reserved until the replacement editor is ready.
use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::{export::reject_links, release};
use same_file::Handle;
use std::{collections::BTreeMap, fs, path::PathBuf};
use templates::storage::{Preview, Snapshot};

pub(super) struct Chooser {
    source: Preview,
    expected: ProjectRevision,
    lock: Handle,
    name: String,
    parent: String,
    reviewed: Result<Handle>,
    error: String,
}

fn parent_id(parent: &str) -> Result<Handle> {
    let p = Path::new(parent);
    ensure!(
        saved::local(p)
            && p.is_absolute()
            && !p
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Choose an absolute local parent folder without .."
    );
    reject_links(p)?;
    for dir in p.ancestors() {
        for entry in fs::read_dir(dir)
            .with_context(|| format!("Choose an accessible parent folder · {}", dir.display()))?
        {
            ensure!(
                !entry?
                    .path()
                    .extension()
                    .is_some_and(|s| eda_format::native::PROJECT.matches(s)),
                "Choose a destination outside project folders · {}",
                dir.display()
            );
        }
    }
    Ok(Handle::from_path(p)?)
}

// Track the *rendered* bytes and identities through the directory rename.
// Don't hold open child files across publication on Windows.
#[derive(PartialEq)]
struct Installed(BTreeMap<PathBuf, String>);
impl Installed {
    fn read(root: &Path, opened: bool) -> Result<Self> {
        fn walk(
            root: &Path,
            dir: &Path,
            opened: bool,
            result: &mut Installed,
            budget: &mut u64,
        ) -> Result<()> {
            reject_links(dir)?;
            let key = dir.strip_prefix(root)?;
            ensure!(
                key.components().count() <= 24,
                "Unexpected nested directory"
            );
            result.0.insert(
                key.into(),
                eda_session::ipc::file_identity(&Handle::from_path(dir)?).to_string(),
            );
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let p = entry.path();
                if opened && dir == root && entry.file_name() == ".eda" {
                    reject_links(&p)?;
                    continue;
                }
                ensure!(result.0.len() < 4098, "Unexpected staged files");
                if entry.file_type()?.is_dir() {
                    walk(root, &p, opened, result, budget)?;
                } else {
                    result.0.insert(
                        p.strip_prefix(root)?.into(),
                        Snapshot::read(&p, budget)?.fingerprint()?,
                    );
                }
            }
            Ok(())
        }
        let mut tree = Self(BTreeMap::new());
        walk(root, root, opened, &mut tree, &mut { 512 * 1024 * 1024 })?;
        Ok(tree)
    }
}

impl Chooser {
    fn new(a: &DesktopApp, expected: ProjectRevision) -> Result<Self> {
        let path = &a.client.record.manifest_path;
        let source = Preview::live(path)?;
        let name = format!("{} Copy", source.entry.name);
        let parent = path
            .parent()
            .and_then(Path::parent)
            .context("Missing parent folder")?
            .display()
            .to_string();
        let c = Self {
            source,
            expected,
            lock: Handle::from_path(path.with_file_name(".eda/owner.lock"))?,
            name,
            reviewed: parent_id(&parent),
            parent,
            error: String::new(),
        };
        c.check(a)?;
        Ok(c)
    }
    fn check(&self, a: &DesktopApp) -> Result<()> {
        a.copy_ready()?;
        let host = a._host.as_ref().context("Source owner unavailable")?;
        let path = &host.record.manifest_path;
        ensure!(
            !eda_engine::commands::attachments::pending(path),
            "Interrupted membership change. Recover the source first."
        );
        ensure!(
            self.lock == Handle::from_path(path.with_file_name(".eda/owner.lock"))?
                && eda_session::owner::read_record(path)?.session_id == self.expected.session_id,
            "Source ownership changed. Reopen the original."
        );
        host.check_close(&[]).map_err(anyhow::Error::msg)?;
        self.source.verify()?;
        ensure!(
            host.desktop_files().current,
            "Disk files changed. Reopen the project."
        );
        let engine = host
            .engine
            .lock()
            .map_err(|_| anyhow::anyhow!("Source session unavailable"))?;
        ensure!(
            engine.revision() == self.expected
                && engine.pending().is_empty()
                && engine.dirty_documents().is_empty()
                && engine.snapshot() == &self.source.state,
            "Project changed or unsaved. Cancel and review again."
        );
        Ok(())
    }
    fn destination(&self) -> Result<PathBuf> {
        let name = &self.name;
        ensure!(
            name.trim() == name && !name.starts_with('.'),
            "Enter a visible project name without surrounding spaces"
        );
        let filename = crate::manifest_filename(name)?;
        release::check_names(&[filename.clone(), name.clone()])?;
        let parent = self
            .reviewed
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e:#}"))?;
        ensure!(
            parent == &parent_id(&self.parent)?,
            "Parent changed. Choose it again."
        );
        let folder = Path::new(&self.parent).join(name);
        release::available(&folder)?;
        Ok(folder.join(filename))
    }
    fn publish(&self, app: &DesktopApp, hook: impl FnOnce(&Path)) -> Result<Box<DesktopApp>> {
        let path = self.destination()?;
        self.check(app)?;
        let host = app._host.as_ref().unwrap();
        ensure!(
            host.retire(self.expected),
            "Project changed before publication. Review again."
        );
        let mut staged = None;
        let result = (|| {
            self.source.publish_live(&path, &self.name, |manifest| {
                staged = Some(Installed::read(manifest.parent().unwrap(), false)?);
                self.check(app)?;
                self.destination()?;
                Ok(())
            })?;
            let folder = path.parent().unwrap();
            let adopt = || -> Result<_> {
                hook(&path);
                let verify = |opened| {
                    ensure!(
                        self.reviewed.as_ref().unwrap() == &parent_id(&self.parent)?
                            && staged.as_ref() == Some(&Installed::read(folder, opened)?),
                        "Published folder changed. Inspect it before opening."
                    );
                    Ok::<(), anyhow::Error>(())
                };
                verify(false)?;
                let candidate = Host::prepare_visible(&path)?;
                let client = Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?;
                ensure!(
                    client.record.session_id == candidate.record.session_id,
                    "Writer changed"
                );
                let mut next = Box::new(DesktopApp::new(client, Some(candidate)));
                ensure!(next.state.is_some(), "Cannot reopen · {}", next.status);
                next.reserve_members()?;
                if !app.documents.tabs.is_empty() {
                    for &tab in &app.documents.tabs {
                        if tab == Tab::Stackup {
                            continue;
                        }
                        ensure!(
                            next.document_id(tab).is_some()
                                && next.document_id(tab) == app.document_id(tab),
                            "Cannot restore open document"
                        );
                    }
                    next.documents.tabs.clone_from(&app.documents.tabs);
                    next.documents.tabs.retain(|t| *t != Tab::Stackup);
                    next.select_tab(if app.tab == Tab::Stackup {
                        Tab::Pcb
                    } else {
                        app.tab
                    });
                }
                for i in 0..2 {
                    if app.flow.open[i] {
                        next.open_requirement(i);
                    }
                }
                if let Some(i) = app.flow.active {
                    next.open_requirement(i);
                } else if !app.documents.tabs.is_empty() {
                    next.select_tab(if app.tab == Tab::Stackup {
                        Tab::Pcb
                    } else {
                        app.tab
                    });
                }
                let owner = next._host.as_ref().unwrap();
                ensure!(owner.desktop_files().current, "Copy changed during open");
                owner.check_close(&[]).map_err(anyhow::Error::msg)?;
                self.check(app)?;
                verify(true)?;
                Ok(next)
            };
            adopt().with_context(||format!("Published {} but could not switch. Original retained. Inspect the copy and use Open Project to open it independently.",path.display()))
        })();
        if result.is_err() {
            host.activate();
        }
        result
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn copy_button(&mut self, ui: &mut egui::Ui, context: bool) {
        if ui
            .add_enabled(
                context || self.free.active.is_none(),
                egui::Button::new((surface::gutter(""), "Save Project As…")),
            )
            .on_disabled_hover_text("Use Save Project As on the project in the Projects panel.")
            .clicked()
        {
            self.group.copy_requested = true;
            ui.close();
        }
    }
    pub(in crate::desktop::ui) fn copy_ready(&self) -> Result<()> {
        ensure!(
            self._host.is_some(),
            "Use Save Project As in the owning window."
        );
        self.finished_edits()
    }
    pub(in crate::desktop::ui) fn finished_edits(&self) -> Result<()> {
        ensure!(
            !self.stack_ui.editing(),
            "Save to PCB or close and discard the Layer Stack Manager draft before continuing."
        );
        ensure!(
            self.simulation.copy_ready(),
            "Save simulation setup changes and finish or cancel probe placement first."
        );
        ensure!(
            !self.membership_drawing_dirty()
                && self.new_drawing.is_none()
                && self.publisher.is_none(),
            "Save or discard drawing edits and finish publishing first."
        );
        ensure!(
            !self.flow.dirty(0) && !self.flow.dirty(1) && !self.show_constraints,
            "Apply or discard constraint edits and close the Constraint Manager first."
        );
        ensure!(
            !self.output_ui.pending_edit()
                && self.plot_setup.is_none()
                && self.report_setup.is_none()
                && self.exchange.is_none()
                && !self.bom_editor.pending_edit(),
            "Finish or cancel pending output or ActiveBOM edits first."
        );
        let component_changed = self.component_draft.as_ref().is_some_and(|d| {
            self.state
                .as_ref()
                .and_then(|s| {
                    self.documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&s.schematic)
                        .components
                        .iter()
                        .find(|c| c.id == d.id)
                })
                .is_some_and(|c| {
                    d.designator != c.designator
                        || d.value != c.value
                        || d.footprint_id != c.footprint_id
                })
        });
        ensure!(
            !component_changed
                && !self.directive.pending()
                && !self.selection.pending_edit()
                && !self
                    .position_draft
                    .as_ref()
                    .is_some_and(placement::PositionDraft::pending_edit)
                && !self
                    .via_draft
                    .as_ref()
                    .is_some_and(placement::ViaDraft::pending_edit)
                && !self
                    .pad_masks
                    .as_ref()
                    .is_some_and(pad_masks::PadMasks::pending_edit),
            "Apply or discard pending Properties edits before continuing."
        );
        ensure!(
            !self.snapshot_busy()
                && !self.graphics.busy()
                && !self.drawing.busy()
                && !self.polygon_active()
                && !self.fixed.pending_edit()
                && !self.primitive.pending_edit()
                && !self.mechanical.pending_edit()
                && self.component_editor.is_none()
                && self.designator_editor.is_none()
                && self.wire_vertices.is_none()
                && self.arrangement.is_none()
                && self.unit_editor.is_none()
                && self.package_wizard.is_none()
                && self.footprint_batch.is_none()
                && self.styles.is_none()
                && !self.variants.open
                && self.bus.is_none()
                && self.harness.is_none()
                && self.harness_dialog.is_none()
                && self.copper_edit.is_none()
                && self.foreign.is_none()
                && self.caption_drag.is_none()
                && self.label_drag.is_none()
                && !self.block_editor.busy()
                && !self.library_busy()
                && !self.show_project_options
                && !self.closing()
                && !self
                    .page_draft
                    .as_ref()
                    .is_some_and(sheet_page::PageDraft::dirty)
                && !self.pcb_ui.click_to_place
                && self.pcb_ui.picker.is_none(),
            "Finish or cancel the active edit before continuing."
        );
        Ok(())
    }
    pub(super) fn begin_copy(&mut self, ctx: &egui::Context, id: Id) {
        if self.snapshot_busy() || self.foreign.is_some() {
            self.open_feedback("Finish or cancel the active command first.".into());
            return;
        }
        let Some(a) = self.owner_mut(id) else { return };
        match a.copy_ready() {
            Ok(()) => self.begin_group_review(ctx, Scope::BeforeCopy(id)),
            Err(e) => self.open_feedback(format!("{e:#}")),
        }
    }
    pub(super) fn preview_copy(&mut self, id: Id, expected: ProjectRevision) {
        let Some(a) = self.owner_mut(id) else { return };
        match Chooser::new(a, expected) {
            Ok(c) => self.group.copy = Some(Box::new(c)),
            Err(e) => self.open_feedback(format!("Cannot copy project · {e:#}")),
        }
    }
    fn install_copy(&mut self, id: Id, mut next: Box<Self>) {
        if id != self.session() {
            self.group.raise = Some(id);
            self.finish_activation();
        }
        debug_assert_eq!(self.session(), id);
        let new = next.session();
        self.free.windows.rebase(|v| {
            if matches!(v,EditorView::Other(owner,_) if owner==id) {
                v.local().owned(new)
            } else {
                v
            }
        });
        for owner in &mut self.group.order {
            if *owner == id {
                *owner = new;
            }
        }
        self.group.focus = Some(new);
        self.group.template = false;
        swap(&mut self.group, &mut next.group);
        self.free.active = None;
        self.free.focus = None;
        self.free.workspace.focused = false;
        swap(&mut self.free.members, &mut next.free.members);
        swap(&mut self.free, &mut next.free);
        self.documents.nav.transfer(&mut next.documents.nav, |v| v);
        next.preferences = self.preferences.clone();
        next.sync_navigation();
        next._host.as_ref().unwrap().activate();
        swap(self, &mut next);
    }
    pub(in crate::desktop::ui) fn copy_dialog(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut c) = self.group.copy.take() else {
            return false;
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return true;
        }
        let mut cancel = false;
        let mut save = false;
        let response = surface::dialog(ctx, "project copy").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.).clamp(260., 700.));
            ui.heading("Save Project As");
            ui.label(format!("Original · {}", c.source.entry.path.display()));
            ui.label(concat!(
                "Opens a new independent project in this group. Save the group to keep the change. ",
                "Original files stay in place. Attached clients must reopen. ",
                "Undo, local history and Git state start fresh."
            ));
            ui.horizontal(|ui| {
                ui.label("Parent folder");
                let mut changed = ui.text_edit_singleline(&mut c.parent).changed();
                if ui.button("Browse…").clicked() {
                    let mut dialog = rfd::FileDialog::new();
                    if saved::local(Path::new(&c.parent)) {
                        dialog = dialog.set_directory(&c.parent);
                    }
                    if let Some(p) = dialog.pick_folder() {
                        c.parent = p.display().to_string();
                        changed = true;
                    }
                }
                if changed {
                    c.reviewed = parent_id(&c.parent);
                    c.error.clear();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Project name");
                if ui.text_edit_singleline(&mut c.name).changed() {
                    c.error.clear();
                }
            });
            let folder = Path::new(&c.parent).join(&c.name);
            let manifest = folder.join(eda_format::native::PROJECT.filename(c.name.trim()));
            ui.label(format!(
                "Folder · {}\nManifest · {}",
                folder.display(),
                manifest.display()
            ));
            let names = c.source.live_names(&c.name);
            let error = names.as_ref().err().map(ToString::to_string).or_else(|| {
                (c.reviewed.is_ok() && crate::manifest_filename(&c.name).is_ok()
                    && folder.symlink_metadata().is_ok())
                    .then(|| "Destination already exists · choose a new name".to_owned())
            });
            let list = names.unwrap_or_else(|_| c.source.targets(None));
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(ctx.content_rect().height() * 0.32)
                .show(ui, |ui| {
                    ui.strong("Included");
                    for (from, to) in list {
                        if from == to {
                            ui.label(from);
                        } else {
                            ui.label(format!("{from} to {to}"));
                        }
                    }
                    ui.strong("Excluded · external simulation setups and unlisted files");
                    for n in &c.source.omitted {
                        ui.label(n);
                    }
                });
            ui.colored_label(
                ui.visuals().error_fg_color,
                error.as_deref().unwrap_or(&c.error),
            );
            ui.horizontal(|ui| {
                save = ui.add_enabled(error.is_none(), egui::Button::new("Save")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || response.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return true;
        }
        if save {
            let id = c.expected.session_id;
            let Some(a) = self.owner_mut(id) else {
                return true;
            };
            match c.publish(a, |_| {}) {
                Ok(next) => {
                    self.install_copy(id, next);
                    let path = &self.client.record.manifest_path;
                    self.status = format!(
                        "Opened {} · reconnect clients by reopening the project",
                        path.display()
                    );
                    for p in [&c.source.entry.path, path] {
                        if let Err(e) = startup::remember_project(p, false) {
                            self.open_notice =
                                Some(format!("Could not update recent projects · {e}"));
                        }
                    }
                    return true;
                }
                Err(e) => {
                    c.error = format!("{e:#}").replace(
                        "Refresh and review again.",
                        "Cancel and reopen Save Project As to review changes.",
                    )
                }
            }
        }
        self.group.copy = Some(c);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::fixture;
    use eda_format::project_io::{load_project, save_all};
    use eda_session::owner::SessionMode;

    fn open(path: &Path) -> Result<Box<DesktopApp>> {
        let host = Host::start(path, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        app.reserve_members()?;
        Ok(app)
    }
    fn chooser(a: &DesktopApp) -> Result<Chooser> {
        Chooser::new(a, a.revision.unwrap())
    }
    fn edit(a: &DesktopApp) -> Result<()> {
        let response = a.client.execute(
            a.revision.unwrap(),
            Command::SetNetLabel {
                label_id: a.state.as_ref().unwrap().schematic.labels[0].id,
                name: Some("Changed".into()),
                position: None,
            },
        )?;
        ensure!(
            response.error_code.is_none(),
            "{:?}",
            response.error_message
        );
        Ok(())
    }
    #[test]
    fn scoped_save_then_replace_parked_owner_keeps_unsaved_group_and_peer() -> Result<()> {
        let root = tempfile::tempdir()?;
        let base = root.path().canonicalize()?;
        let paths = ["a", "b", "c"].map(|n| base.join(n).join("Original.edaproj"));
        for path in &paths {
            save_all(path, &fixture::power_io())?;
        }
        let mut a = open(&paths[0])?;
        let left = a.session();
        let mut b = open(&paths[1])?;
        let old = b.session();
        b.select_tab(Tab::Pcb);
        a.add_owner(b);
        let group = root.path().join("pair.edagroup");
        a.free.workspace.saved = Some(saved::Saved::write(&group, &paths[..2], None)?);
        a.add_owner(open(&paths[2])?);
        edit(&a)?;
        edit(&a.group.parked[&old])?;
        let ctx = egui::Context::default();
        a.begin_copy(&ctx, old);
        assert!(a.group.review.is_some(), "{:?}", a.open_notice);
        let mut review = a.group.review.take().unwrap();
        review.apply(&mut a, &ctx)?;
        let first = load_project(&paths[1])?;
        assert_eq!(first.schematic.labels[0].name, "Changed");
        assert_ne!(load_project(&paths[0])?.schematic.labels[0].name, "Changed");
        let b = &a.group.parked[&old];
        let c = chooser(b)?;
        let path = c.destination()?;
        let next = c.publish(b, |_| {
            assert!(Host::start(&paths[1], SessionMode::Visible).is_err());
            assert!(
                b.client
                    .request(Operation::SaveAll)
                    .unwrap()
                    .error_code
                    .is_some()
            );
        })?;
        assert_ne!(next.session(), old);
        a.install_copy(old, next);
        assert_eq!(a.active_view(), Some(Document(Tab::Pcb)));
        assert!(a.documents.tabs.contains(&Tab::Schematic));
        assert_eq!(
            a.ordered_paths(),
            vec![paths[0].clone(), path.clone(), paths[2].clone()]
        );
        assert!(a.free.workspace.dirty(&a.ordered_paths()));
        assert_eq!(saved::Saved::read(&group)?.members, paths[..2]);
        assert!(
            !a.group.parked[&left]
                ._host
                .as_ref()
                .unwrap()
                .engine
                .lock()
                .unwrap()
                .dirty_documents()
                .is_empty()
        );
        let reopened = open(&paths[1])?;
        assert_ne!(reopened.session(), old);
        assert_ne!(first.manifest.id, load_project(&path)?.manifest.id);
        Ok(())
    }
    #[test]
    fn changed_input_late_edit_and_failed_adoption_retain_original() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("source/Original.edaproj");
        save_all(&path, &fixture::power_io())?;
        let a = open(&path)?;
        let c = chooser(&a)?;
        let journal = path.with_file_name(".eda/membership");
        fs::create_dir(&journal)?;
        assert!(c.publish(&a, |_| {}).is_err());
        fs::remove_dir(journal)?;
        let setup = path.with_extension("edasim");
        fs::write(&setup, "{}")?;
        assert!(c.publish(&a, |_| {}).is_err());
        let c = chooser(&a)?;
        fs::write(&setup, "{ }")?;
        assert!(c.publish(&a, |_| {}).is_err());
        let c = chooser(&a)?;
        fs::remove_file(&setup)?;
        fs::write(&setup, "{ }")?;
        assert!(c.publish(&a, |_| {}).is_err());
        let c = chooser(&a)?;
        let result = c.publish(&a, |p| fs::write(p.with_extension("edasim"), "{}").unwrap());
        assert!(result.err().unwrap().to_string().contains("Published"));
        let mut c = chooser(&a)?;
        c.name = "Another".into();
        edit(&a)?;
        assert!(c.publish(&a, |_| {}).is_err());
        assert!(!c.destination()?.exists());
        Ok(())
    }
    #[test]
    fn remap_default_setup_in_inactive_job_keep_literal_names_and_exclude_ancillary_files()
    -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("source/Original.edaproj");
        let mut state = fixture::empty_project("Full");
        state.manifest.documents[0]
            .path
            .insert_str(0, "[ProjectName]");
        state
            .manifest
            .attachments
            .insert(Id::new_v4(), "Notes.txt".into());
        state.manifest.update_membership();
        let p = eda_engine::outputs::profile(&state);
        let mut inactive = p.clone();
        inactive.id = Id::new_v4();
        inactive.selected = Id::new_v4();
        inactive.folders[0].id = inactive.selected;
        inactive.copies = vec![
            "Original.edasim".into(),
            "Local.dat".into(),
            "Original.edaproj".into(),
        ];
        let mut job = state.output_job.clone();
        job.name = "Other".into();
        state.output_job.layout = Some(eda_model::outputs::Layout {
            active: p,
            inactive: vec![(inactive, job)],
        });
        save_all(&path, &state)?;
        for n in ["Original.edasim", "Test.edasim", "private.txt"] {
            fs::write(path.with_file_name(n), "{}")?;
        }
        let a = open(&path)?;
        assert!(chooser(&a).is_err());
        fs::write(path.with_file_name("Notes.txt"), "hello")?;
        assert!(chooser(&a).is_err());
        fs::write(path.with_file_name("Local.dat"), "hello")?;
        for leaf in ["Notes.txt", "Local.dat"] {
            let file = path.with_file_name(leaf);
            let c = chooser(&a)?;
            fs::write(&file, "changed")?;
            assert!(c.publish(&a, |_| {}).is_err());
            fs::remove_file(&file)?;
            fs::write(&file, "hello")?;
            assert!(c.publish(&a, |_| {}).is_err());
        }
        let mut c = chooser(&a)?;
        c.name = "Test".into();
        assert!(c.publish(&a, |_| {}).is_err());
        c.name = "Demo".into();
        let dest = c.destination()?;
        let next = c.publish(&a, |_| {})?;
        drop((a, c, next));
        fs::rename(path.parent().unwrap(), root.path().join("Offline"))?;
        let copy = load_project(&dest)?;
        assert_eq!(
            copy.manifest.documents,
            load_project(&root.path().join("Offline/Original.edaproj"))?
                .manifest
                .documents
        );
        assert_eq!(
            copy.output_job.layout.unwrap().inactive[0].0.copies,
            ["Demo.edasim", "Local.dat", "Demo.cfproj"]
        );
        assert!(dest.with_extension("edasim").exists());
        assert!(!dest.with_file_name("private.txt").exists());
        assert_eq!(fs::read(dest.with_file_name("Local.dat"))?, b"hello");
        Ok(())
    }
    #[test]
    fn empty_project_rejects_changed_parent_invalid_names_and_borrowed_writer() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Source/Original.edaproj");
        save_all(&path, &fixture::project_only("Original"))?;
        let mut a = open(&path)?;
        let borrowed = DesktopApp::new(Client::attach(&path)?, None);
        assert!(chooser(&borrowed).is_err());
        let mut c = chooser(&a)?;
        for name in ["CON", "Name.", "..", "dir/name", "name ", "source"] {
            c.name = name.into();
            assert!(c.destination().is_err(), "{name}");
        }
        assert!(parent_id(path.parent().unwrap().to_str().unwrap()).is_err());
        let parent = root.path().join("Other");
        fs::create_dir(&parent)?;
        c.parent = parent.display().to_string();
        c.reviewed = parent_id(&c.parent);
        c.name = "Original".into();
        fs::rename(&parent, root.path().join("Moved"))?;
        fs::create_dir(&parent)?;
        assert!(c.publish(&a, |_| {}).is_err());
        c.reviewed = parent_id(&c.parent);
        let next = c.publish(&a, |_| {})?;
        let old = a.session();
        a.install_copy(old, next);
        assert_ne!(old, a.session());
        assert!(a.state.as_ref().unwrap().manifest.documents.is_empty());
        Ok(())
    }
    #[test]
    fn refuses_credential_paths_from_attachments_and_jobs() -> Result<()> {
        for job in [true, false] {
            let root = tempfile::tempdir()?;
            let path = root.path().join("Board/Board.edaproj");
            let mut state = fixture::empty_project("Board");
            let credential = "Credentials.json";
            if job {
                let mut active = eda_engine::outputs::profile(&state);
                active.copies = vec![credential.into()];
                state.output_job.layout = Some(eda_model::outputs::Layout {
                    active,
                    inactive: vec![],
                });
            } else {
                state
                    .manifest
                    .attachments
                    .insert(Id::new_v4(), credential.into());
                state.manifest.update_membership();
            }
            save_all(&path, &state)?;
            fs::write(path.with_file_name(credential), "{}")?;
            let a = open(&path)?;
            let error = chooser(&a).err().unwrap().to_string();
            assert!(
                error.contains(credential) && error.contains("Remove"),
                "{error}"
            );
        }
        Ok(())
    }
    #[test]
    fn open_layer_stack_draft_blocks_preview_and_publication() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Board/Original.edaproj");
        save_all(&path, &fixture::power_io())?;
        let mut a = open(&path)?;
        a.select_tab(Tab::Pcb);
        let c = chooser(&a)?;
        a.open_stack();
        a.stack_ui.change_thickness();
        assert!(chooser(&a).is_err());
        assert!(c.publish(&a, |_| {}).is_err());
        assert!(!c.destination()?.exists());
        Ok(())
    }
    #[test]
    fn fixture_copies_reopen_independently() -> Result<()> {
        let mut sources =
            vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_routed")];
        if let Some(paths) = std::env::var_os("COPPERFOLD_PROJECT_COPY_FIXTURES") {
            sources.extend(std::env::split_paths(&paths));
        }
        for source in sources {
            let root = tempfile::tempdir()?;
            let dir = root.path().join("source");
            fs::create_dir(&dir)?;
            let mut path = None;
            fn copy_tree(from: &Path, to: &Path, path: &mut Option<PathBuf>) -> Result<()> {
                for entry in fs::read_dir(from)? {
                    let entry = entry?;
                    let dest = to.join(entry.file_name());
                    if entry.file_type()?.is_file() {
                        fs::copy(entry.path(), &dest)?;
                        if dest
                            .extension()
                            .is_some_and(|e| eda_format::native::PROJECT.matches(e))
                        {
                            *path = Some(dest);
                        }
                    } else if entry.file_type()?.is_dir()
                        && !entry.file_name().to_string_lossy().starts_with('.')
                    {
                        fs::create_dir(&dest)?;
                        copy_tree(&entry.path(), &dest, path)?;
                    }
                }
                Ok(())
            }
            copy_tree(&source, &dir, &mut path)?;
            let path = path.unwrap();
            let a = open(&path)?;
            let c = chooser(&a).with_context(|| source.display().to_string())?;
            let dest = c.destination()?;
            let next = c
                .publish(&a, |_| {})
                .with_context(|| source.display().to_string())?;
            let before = c.source.state.clone();
            // Release the preview's pinned child files before moving the source folder.
            drop((c, a, next));
            fs::rename(dir, root.path().join("offline"))?;
            let copy = load_project(&dest)?;
            assert_eq!(copy.schematic, before.schematic);
            assert_eq!(copy.pcb.tracks, before.pcb.tracks);
            assert_eq!(copy.pcb.nets, before.pcb.nets);
            assert_eq!(copy.manifest.documents, before.manifest.documents);
            assert_eq!(copy.manifest.managed(), before.manifest.managed());
            assert_eq!(
                eda_engine::eco::propose(&copy, ProjectRevision::new_session())
                    .rows
                    .len(),
                eda_engine::eco::propose(&before, ProjectRevision::new_session())
                    .rows
                    .len()
            );
        }
        Ok(())
    }
}
