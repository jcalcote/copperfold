use super::*;
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eda_engine::commands::rename::Source;
use eda_session::{host::Reviewed, lease::Lease};
use group::saved::{Saved, Workspace};
use std::path::{Path, PathBuf};

enum Target {
    Group,
    Project(Reviewed),
    Member(Id),
}
pub(super) struct Dialog {
    target: Target,
    revision: Option<ProjectRevision>,
    path: PathBuf,
    stem: String,
    suffix: String,
    title: String,
    focus: bool,
    error: String,
}

pub(super) fn buttons(ui: &mut egui::Ui, disabled: Option<&str>) -> bool {
    let button = |ui: &mut egui::Ui| {
        ui.add_enabled(disabled.is_none(), egui::Button::new("Rename…"))
            .on_disabled_hover_text(disabled.unwrap_or_default())
            .clicked()
    };
    let mut selected = button(ui);
    ui.menu_button("History & Version Control", |ui| selected |= button(ui));
    if selected {
        ui.close();
    }
    selected
}

impl Dialog {
    fn new(
        path: PathBuf,
        target: Target,
        revision: Option<ProjectRevision>,
        title: String,
    ) -> Self {
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let suffix = format!(
            ".{}",
            path.extension().unwrap_or_default().to_string_lossy()
        );
        Self {
            target,
            revision,
            path,
            stem,
            suffix,
            title,
            focus: true,
            error: String::new(),
        }
    }
    fn show(
        &mut self,
        ctx: &egui::Context,
        apply: impl FnOnce(&Self, &Path) -> Result<()>,
    ) -> bool {
        let mut ok = false;
        let mut cancel = false;
        let response = surface::dialog(ctx, "rename document").show(ctx, |ui| {
            ui.heading("Rename");
            ui.label(self.path.display().to_string());
            ui.label(&self.title);
            ui.horizontal(|ui| {
                let field = ui.text_edit_singleline(&mut self.stem);
                if self.focus {
                    field.request_focus();
                    if let Some(mut state) = egui::TextEdit::load_state(ctx, field.id) {
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(self.stem.chars().count()),
                            )));
                        state.store(ctx, field.id);
                    }
                    self.focus = false;
                }
                ui.label(&self.suffix);
            });
            ui.small("Renames the saved file immediately. Unsaved edits stay pending.");
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
            ui.horizontal(|ui| {
                ok = ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || response.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return false;
        }
        if ok {
            let path = self
                .path
                .with_file_name(format!("{}{}", self.stem, self.suffix));
            if path == self.path {
                return false;
            }
            match apply(self, &path) {
                Ok(()) => return false,
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        true
    }
}

impl DesktopApp {
    pub(super) fn rename_menu(&mut self, ui: &mut egui::Ui, tab: Option<Tab>) {
        let Some(state) = &self.state else { return };
        let id = tab.and_then(|t| self.document_id(t));
        let doc = state.manifest.documents.iter().find(|d| Some(d.id) == id);
        let disabled = if matches!(tab,Some(Tab::Drawing(id)) if !state.drawings.contains_key(&id))
        {
            Some("Embedded drawing. Save a separate drawing file before renaming.")
        } else if tab.is_some()
            && doc.is_none_or(|d| {
                self.documents.pending.contains_key(&d.id)
                    || !self
                        .client
                        .record
                        .manifest_path
                        .with_file_name(&d.path)
                        .is_file()
            })
        {
            Some("Save the document first or restore the missing file.")
        } else if self._host.is_none() {
            Some("Rename in the owning desktop window.")
        } else {
            None
        };
        let button = |ui: &mut egui::Ui| {
            ui.add_enabled(disabled.is_none(), egui::Button::new("Rename…"))
                .on_disabled_hover_text(disabled.unwrap_or_default())
                .clicked()
        };
        let mut selected = button(ui);
        let mut activate = false;
        ui.menu_button("History & Version Control", |ui| {
            selected |= button(ui);
            if let Some(doc) = doc
                && let Some(legacy) = history::entries(ui)
            {
                self.free.storage.request = Some((
                    self.client.record.manifest_path.with_file_name(&doc.path),
                    legacy,
                ));
            }
            self.git.menu(ui);
            activate = tab.is_none() && !selected && ui.should_close();
        });
        if activate {
            self.show_owner();
            return;
        }
        if !selected {
            return;
        }
        ui.close();
        let path = &self.client.record.manifest_path;
        let edit = if let Some(d) = doc {
            Dialog::new(
                path.with_file_name(&d.path),
                Target::Member(d.id),
                self.revision,
                "Only the filename changes. Document and job titles stay the same.".into(),
            )
        } else {
            match Reviewed::read(path) {
                Ok(r) => Dialog::new(
                    path.clone(),
                    Target::Project(r),
                    self.revision,
                    format!(
                        "Project title · {}\nTrack saved group link changes separately in Git. Reconnect attached clients.",
                        state.manifest.name
                    ),
                ),
                Err(e) => {
                    self.open_feedback(format!("{e:#}"));
                    return;
                }
            }
        };
        self.documents.rename = Some(edit);
    }
    pub(super) fn rename_child(&mut self, file: Id) {
        let Some(state) = &self.state else { return };
        let Some(doc) = state.manifest.documents.iter().find(|d| d.id == file) else {
            return;
        };
        let path = self.client.record.manifest_path.with_file_name(&doc.path);
        if self.documents.pending.contains_key(&file) || !path.is_file() {
            self.status = "Save the child first or restore its missing file.".into();
            return;
        }
        let Some(full) = &self.documents.full_schematic else {
            return;
        };
        let Some(child) = full
            .sheets
            .iter()
            .find(|p| p.file.is_some_and(|f| f.0 == file))
        else {
            return;
        };
        let refs = full
            .sheets
            .iter()
            .filter(|p| p.symbols.iter().any(|sym| sym.child == child.id))
            .map(|p| p.name.clone())
            .collect::<Vec<_>>();
        let mut dialog = Dialog::new(
            path,
            Target::Member(file),
            self.revision,
            format!(
                "Rename Child Sheet · {} · referenced by {}",
                state.manifest.name,
                refs.join(", ")
            ),
        );
        dialog.stem.push_str(&dialog.suffix);
        dialog.suffix.clear();
        self.documents.rename = Some(dialog);
    }
    pub(super) fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.documents.rename.take() else {
            return;
        };
        if edit.show(ctx, |d, path| self.apply_rename(d, path)) {
            self.documents.rename = Some(edit);
        }
    }
    fn apply_rename(&mut self, d: &Dialog, path: &Path) -> Result<()> {
        let rev = d.revision.context("Project unavailable")?;
        let mut group = self.free.workspace.saved.take();
        let result = (|| -> Result<_> {
            let a = self
                .owner_mut(rev.session_id)
                .context("Owner unavailable")?;
            ensure!(
                !a.stack_ui.editing(),
                "Save to PCB or close and discard Stackup before renaming."
            );
            ensure!(a.revision == Some(rev), "Project changed. Reopen Rename.");
            let warning = match &d.target {
                Target::Group => unreachable!(),
                Target::Member(document_id) => {
                    ensure!(
                        !a.snapshot_busy(),
                        "Finish or cancel the active command first."
                    );
                    let response = a.client.request(Operation::RenameDocument {
                        document_id: *document_id,
                        expected_revision: rev,
                        stem: if d.suffix.is_empty() {
                            ensure!(
                                eda_format::native::SHEET.accepts(&d.stem)
                                    && path.extension() == d.path.extension(),
                                "Keep the original .{} extension",
                                d.path.extension().unwrap_or_default().to_string_lossy()
                            );
                            eda_format::native::SHEET.stem(&d.stem).into()
                        } else {
                            d.stem.clone()
                        },
                    })?;
                    if let Some(e) = response.error_message {
                        anyhow::bail!(e)
                    }
                    a.refresh();
                    a.reserve_members()
                        .err()
                        .map(|e| e.to_string())
                        .or_else(|| {
                            response
                                .result
                                .and_then(|r| r["warning"].as_str().map(String::from))
                        })
                }
                Target::Project(reviewed) => {
                    a.copy_ready()?;
                    let host = a._host.as_mut().context("Rename in the owning desktop")?;
                    let group_path = group.as_ref().map(|g| g.path.clone());
                    let warning = host.rename_project(
                        rev,
                        reviewed.clone(),
                        &d.stem,
                        group_path.as_deref(),
                        |new| {
                            if let Some(g) = &mut group {
                                if let Some(index) = g.members.iter().position(|p| p == &d.path) {
                                    let mut members = g.members.clone();
                                    members[index] = new.into();
                                    *g = Saved::write(&g.path, &members, Some(g))?;
                                } else {
                                    ensure!(
                                        Saved::read(&g.path)?.unchanged(g),
                                        "Group changed · reopen it first"
                                    );
                                }
                            }
                            Ok(())
                        },
                    )?;
                    a.client.record = host.record.clone();
                    a.simulation.renamed_project(&d.path, path);
                    warning
                }
            };
            a.git.refresh = true;
            Ok(warning)
        })();
        self.free.workspace.saved = group;
        let warning = result?;
        self.free.workspace.renamed = Some((d.path.clone(), path.into()));
        if let Some(w) = warning {
            self.open_feedback(w);
        } else {
            self.status = format!("Renamed to {}", path.display());
        }
        Ok(())
    }
}

impl Workspace {
    pub(in crate::desktop::ui) fn rename_menu(&mut self, ui: &mut egui::Ui) {
        if buttons(
            ui,
            self.saved
                .is_none()
                .then_some("Save the group before renaming."),
        ) && let Some(path) = self.path()
        {
            self.rename = Some(Dialog::new(
                path,
                Target::Group,
                None,
                "Saved project references stay unchanged. Track this group separately in Git."
                    .into(),
            ));
        }
    }
    pub(in crate::desktop::ui) fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.rename.take() else {
            return;
        };
        if edit.show(ctx, |d, path| {
            let g = self.saved.as_mut().context("Group unavailable")?;
            let _guard = Lease::acquire(&d.path, true)?;
            let _next = Lease::destination(&d.path, path)?;
            ensure!(
                g.path == d.path && Saved::read(&g.path)?.unchanged(g),
                "Group changed · reopen it"
            );
            let movement = Source::read(&d.path)?.plan(&d.stem)?;
            let leaf = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
            eda_engine::vcs::Repo::new(&d.path).check_rename(&leaf(&d.path), &leaf(path))?;
            let marker = eda_engine::commands::rename::intent(
                &d.path,
                &format!("{} → {}", d.path.display(), path.display()),
            )?;
            if let Err(e) = movement.publish() {
                marker.clear()?;
                return Err(e);
            }
            if let Err(e) = movement.durable() {
                movement.retire(true).with_context(|| {
                    format!("Inspect both {} and {}", path.display(), d.path.display())
                })?;
                marker.clear()?;
                return Err(e);
            }
            g.path = path.into();
            self.renamed = Some((d.path.clone(), path.into()));
            if let Err(e) = movement.retire(false).and_then(|()| marker.clear()) {
                self.message = format!(
                    "Group renamed. Check {} and {} · {e}",
                    path.display(),
                    d.path.display()
                );
            }
            Ok(())
        }) {
            self.rename = Some(edit);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::fixture;
    use eda_format::project_io::{load_project, save_all};
    use eda_session::owner::SessionMode;
    use std::fs;

    fn open(path: &Path) -> Result<Box<DesktopApp>> {
        let host = Host::start(path, SessionMode::Visible)?;
        let mut a = Box::new(DesktopApp::new(
            Client::attach_as(path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        a.reserve_members()?;
        Ok(a)
    }
    fn project(a: &DesktopApp) -> Result<Dialog> {
        let path = &a.client.record.manifest_path;
        Ok(Dialog::new(
            path.clone(),
            Target::Project(Reviewed::read(path)?),
            a.revision,
            String::new(),
        ))
    }
    #[test]
    fn rename_absent_default_cannot_adopt_unavailable_setup() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let path = root.join("Original.edaproj");
        let mut state = fixture::empty_project("Title");
        state
            .manifest
            .attachments
            .insert(Id::new_v4(), "Notes.edasim".into());
        state.manifest.update_membership();
        let active = eda_engine::outputs::profile(&state);
        let mut other = active.clone();
        other.id = Id::new_v4();
        other.selected = Id::new_v4();
        other.folders[0].id = other.selected;
        other.copies = vec!["Inactive.edasim".into()];
        let mut job = state.output_job.clone();
        job.name = "Other".into();
        state.output_job.layout = Some(eda_model::outputs::Layout {
            active,
            inactive: vec![(other, job)],
        });
        save_all(&path, &state)?;
        let git = |args: &[&str]| -> Result<()> {
            let out = std::process::Command::new("git")
                .current_dir(root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()?;
            ensure!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            Ok(())
        };
        git(&["init"])?;
        fs::write(root.join("adopt.edasim"), "{}")?;
        git(&["add", "adopt.edasim"])?;
        git(&["commit", "-m", "setup"])?;
        fs::remove_file(root.join("adopt.edasim"))?;
        let mut a = open(&path)?;
        let mut d = project(&a)?;
        for (stem, reason) in [
            ("adopt", "Git"),
            ("Notes", "attachment"),
            ("Inactive", "Copy Files"),
        ] {
            d.stem = stem.into();
            let target = path.with_file_name(format!("{stem}.edaproj"));
            let err = a.apply_rename(&d, &target).unwrap_err();
            assert!(err.to_string().contains(reason), "{err:#}");
            assert!(path.exists() && !target.exists());
        }
        Ok(())
    }
    #[test]
    fn rename_parked_with_pending_group_and_stale_client() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let [p, b, c] = ["a", "b", "c"].map(|n| root.join(n).join("Original.edaproj"));
        for path in [&p, &b, &c] {
            save_all(path, &fixture::power_io())?;
        }
        let mut a = open(&p)?;
        let mut other = open(&b)?;
        let id = other.session();
        let stale = Client::attach(&b)?;
        let setup = b.with_extension("edasim");
        fs::write(&setup, b"setup")?;
        let label = other.state.as_ref().unwrap().schematic.labels[0].id;
        stale.execute(
            other.revision.unwrap(),
            Command::SetNetLabel {
                label_id: label,
                name: Some("Draft".into()),
                position: None,
            },
        )?;
        other.refresh();
        let mut edit = project(&other)?;
        a.add_owner(other);
        let group = root.join("test.edagroup");
        a.free.workspace.saved = Some(Saved::write(&group, &[p.clone(), b.clone()], None)?);
        a.add_owner(open(&c)?);
        let next = b.with_file_name("Renamed.edaproj");
        edit.stem = "Renamed".into();
        let writer = Lease::acquire(&group, true)?;
        assert!(a.apply_rename(&edit, &next).is_err());
        assert!(b.is_file() && setup.is_file() && !next.exists());
        assert!(stale.snapshot().is_ok());
        drop(writer);
        a.apply_rename(&edit, &next)?;
        assert!(!b.exists() && !setup.exists());
        assert_eq!(fs::read(next.with_extension("edasim"))?, b"setup");
        assert_eq!(a.ordered_paths(), [p.clone(), next.clone(), c]);
        assert_eq!(Saved::read(&group)?.members, [p, next.clone()]);
        assert!(a.free.workspace.dirty(&a.ordered_paths()));
        assert!(
            stale
                .request(Operation::SaveAll)?
                .error_message
                .unwrap()
                .contains("reconnect")
        );
        let current = Client::attach(&next)?;
        assert_eq!(current.record.session_id, id);
        assert_eq!(current.snapshot()?.schematic.labels[0].name, "Draft");
        assert_ne!(load_project(&next)?.schematic.labels[0].name, "Draft");
        assert!(current.request(Operation::SaveAll)?.error_message.is_none());
        assert_eq!(load_project(&next)?.schematic.labels[0].name, "Draft");
        Ok(())
    }

    #[test]
    fn rename_all_existing_member_files_and_project() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Original.edaproj");
        save_all(&path, &fixture::power_io())?;
        exercise(path)?;
        if let Some(fixtures) = std::env::var_os("COPPERFOLD_RENAME_FIXTURES") {
            for source in std::env::split_paths(&fixtures) {
                let root = tempfile::tempdir()?;
                let copy = root.path().join(source.file_name().unwrap());
                fs::copy(&source, &copy)?;
                let project = load_project(&source)?;
                for d in project.manifest.documents {
                    let to = copy.with_file_name(&d.path);
                    fs::create_dir_all(to.parent().unwrap())?;
                    fs::copy(source.with_file_name(d.path), to)?;
                }
                let setup = source.with_extension("edasim");
                if setup.is_file() {
                    fs::copy(setup, copy.with_extension("edasim"))?;
                }
                exercise(copy).with_context(|| source.display().to_string())?;
            }
        }
        Ok(())
    }
    fn exercise(path: PathBuf) -> Result<()> {
        let path = path.canonicalize()?;
        let mut a = open(&path)?;
        for (i, d) in load_project(&path)?.manifest.documents.iter().enumerate() {
            let old = path.with_file_name(&d.path);
            let data = fs::read(&old)?;
            let mut edit =
                Dialog::new(old.clone(), Target::Member(d.id), a.revision, String::new());
            edit.stem = format!("Changed{i}");
            let dest = old.with_file_name(format!("{}{}", edit.stem, edit.suffix));
            a.apply_rename(&edit, &dest)?;
            assert!(!old.exists());
            assert_eq!(fs::read(&dest)?, data);
            assert!(Lease::acquire(&dest, true).is_err());
            assert!(Lease::acquire(&old, true).is_ok());
            assert_eq!(a.client.snapshot()?, load_project(&path)?);
        }
        let mut edit = project(&a)?;
        edit.stem = "original".into();
        let new = path.with_file_name("original.edaproj");
        a.apply_rename(&edit, &new)?;
        assert_eq!(a.client.snapshot()?, load_project(&new)?);
        drop(a);
        open(&new)?;
        Ok(())
    }
}
