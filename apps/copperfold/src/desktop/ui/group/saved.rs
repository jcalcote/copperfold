//! A group owns references only. Writer reservations cover both the physical
//! file and the destination name across atomic replacement.
use super::*;
use anyhow::{Context, Result, ensure};
use std::{fs, io::Write, path::PathBuf};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    version: u32,
    projects: Vec<PathBuf>,
}

pub(in crate::desktop::ui) fn group_path(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| eda_format::native::GROUP.matches(e))
}
pub(in crate::desktop::ui) fn local(p: &Path) -> bool {
    p.to_str().is_some_and(|s| {
        let s = s.strip_prefix(r"\\?\").unwrap_or(s);
        !s.starts_with("UNC\\")
            && !s.starts_with("//")
            && !s.starts_with(r"\\")
            && !s.contains("://")
            && !s.contains(char::is_control)
    })
}

fn relative(base: &Path, path: &Path) -> PathBuf {
    for (n, dir) in base.ancestors().enumerate() {
        if let Ok(rest) = path.strip_prefix(dir) {
            return std::iter::repeat_n("..", n).collect::<PathBuf>().join(rest);
        }
    }
    path.to_owned()
}

#[derive(Debug, PartialEq)]
struct Stamp(same_file::Handle, Vec<u8>);
impl Stamp {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            path.symlink_metadata()?.is_file() && fs::metadata(path)?.len() <= 4 * 1024 * 1024,
            "Expected a local group file up to 4 MiB"
        );
        Ok(Self(same_file::Handle::from_path(path)?, fs::read(path)?))
    }
}

pub(in crate::desktop::ui) struct Saved {
    pub path: PathBuf,
    pub members: Vec<PathBuf>,
    stamp: Stamp,
}

impl Saved {
    pub(in crate::desktop::ui) fn identity(&self) -> u64 {
        eda_session::ipc::file_identity(&self.stamp.0)
    }
    pub(in crate::desktop::ui) fn unchanged(&self, other: &Self) -> bool {
        self.stamp == other.stamp && self.members == other.members
    }
    pub(in crate::desktop::ui) fn read(path: &Path) -> Result<Self> {
        ensure!(
            local(path) && group_path(path),
            "Choose a local .cfgroup file"
        );
        let path = path.canonicalize()?;
        eda_engine::commands::rename::check_group(&path)?;
        let stamp = Stamp::read(&path)?;
        let list: List = serde_json::from_slice(&stamp.1).context("Invalid project group")?;
        ensure!(
            list.version == 1,
            "Unsupported project group version {}",
            list.version
        );
        let parent = path.parent().unwrap();
        let mut members = vec![];
        let mut identities = std::collections::HashSet::new();
        for p in list.projects {
            ensure!(
                local(&p) && project_picker::manifest(&p),
                "Expected a local .cfproj reference"
            );
            let source = parent.join(p);
            let member = source.canonicalize().with_context(|| {
                format!(
                    "Missing project {}. Restore its folder or update the group reference",
                    source.display()
                )
            })?;
            ensure!(
                member.is_file()
                    && local(&member)
                    && identities.insert(same_file::Handle::from_path(&member)?),
                "Invalid or duplicate project {}",
                source.display()
            );
            members.push(member);
        }
        Ok(Self {
            path,
            members,
            stamp,
        })
    }

    pub(in crate::desktop::ui) fn write(
        path: &Path,
        members: &[PathBuf],
        previous: Option<&Self>,
    ) -> Result<Self> {
        ensure!(
            local(path) && group_path(path) && !path.is_symlink(),
            "Choose a local .cfgroup file"
        );
        let parent = path.parent().context("Missing parent")?.canonicalize()?;
        let path = parent.join(path.file_name().context("Missing filename")?);
        ensure!(
            !parent.metadata()?.permissions().readonly(),
            "Read-only folder"
        );
        eda_engine::commands::rename::check_group(&path)?;
        let _writer = free::Lease::acquire(&path, true)?;
        let check = || -> Result<()> {
            if let Some(old) = previous {
                ensure!(
                    path == old.path
                        && !path.metadata()?.permissions().readonly()
                        && Stamp::read(&path)? == old.stamp,
                    "Group changed or read-only. Reopen it or use Save Project Group As."
                );
            } else {
                ensure!(
                    !path.try_exists()?,
                    "Choose a new group name. Destination already exists."
                );
            }
            Ok(())
        };
        check()?;
        let mut projects = vec![];
        let mut seen = std::collections::HashSet::new();
        for p in members {
            ensure!(
                local(p)
                    && project_picker::manifest(p)
                    && p.canonicalize()? == *p
                    && seen.insert(same_file::Handle::from_path(p)?),
                "Invalid or duplicate project {}",
                p.display()
            );
            projects.push(relative(&parent, p));
        }
        let bytes = serde_json::to_vec_pretty(&List {
            version: 1,
            projects,
        })?;
        ensure!(bytes.len() <= 4 * 1024 * 1024, "Group exceeds 4 MiB");
        let mut temp = tempfile::NamedTempFile::new_in(&parent)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        let identity = same_file::Handle::from_path(temp.path())?;
        check()?;
        if previous.is_some() {
            free::replace_saved(temp, &path)?;
        } else {
            temp.persist_noclobber(&path)?;
        }
        let next = Self::read(&path)?;
        ensure!(
            next.stamp == Stamp(identity, bytes) && next.members == members,
            "Published group changed. Inspect and reopen."
        );
        Ok(next)
    }
}

#[derive(Default)]
pub(in crate::desktop::ui) struct Workspace {
    pub rename: Option<rename::Dialog>,
    pub renamed: Option<(PathBuf, PathBuf)>,
    pub saved: Option<Saved>,
    pub focused: bool,
    pub recent: bool,
    pub save: Option<bool>,
    pub reset: bool,
    pub message: String,
}
impl Workspace {
    pub(in crate::desktop::ui) fn path(&self) -> Option<PathBuf> {
        self.saved.as_ref().map(|s| s.path.clone())
    }
    pub(in crate::desktop::ui) fn dirty(&self, paths: &[PathBuf]) -> bool {
        self.saved.as_ref().is_some_and(|s| s.members != paths)
    }
    pub(in crate::desktop::ui) fn row(
        &mut self,
        ui: &mut egui::Ui,
        paths: &[PathBuf],
    ) -> egui::Response {
        let mut title = self.path().map_or_else(
            || "Project Group 1".to_string(),
            |p| p.file_name().unwrap().to_string_lossy().into_owned(),
        );
        if self.dirty(paths) {
            title.push_str(" *")
        }
        let mut row = if ui.layout().main_dir.is_horizontal() {
            ui.selectable_label(self.focused, (surface::gutter("Group"), title))
        } else {
            project_row::Row {
                kind: "Group",
                name: title.strip_suffix(" *").unwrap_or(&title),
                dirty: self.dirty(paths),
                selected: self.focused,
                ..Default::default()
            }
            .show(ui, ui.make_persistent_id("workspace"))
        };
        if let Some(path) = self.path() {
            row = row.on_hover_text(path.display().to_string())
        }
        if row.clicked() || row.secondary_clicked() {
            self.focused = true;
        }
        row
    }
    pub(in crate::desktop::ui) fn menu(&mut self, ui: &mut egui::Ui, requests: &mut Vec<PathBuf>) {
        if ui
            .button((surface::gutter(""), "Open Project Group…"))
            .clicked()
        {
            if let Some(p) = crate::desktop::file_dialog()
                .set_title("Open Project Group")
                .add_filter("Project group", &eda_format::native::GROUP.0)
                .pick_file()
            {
                requests.push(p)
            }
            ui.close()
        }
        for (label, as_new) in [
            ("Save Project Group", false),
            ("Save Project Group As…", true),
        ] {
            let button=ui.button((surface::gutter(""),label)).on_hover_text("Saves project references only. Keep relative folders together when moving the group. Save As requires a new filename.");
            if button.clicked() {
                self.save = Some(as_new);
                ui.close()
            }
        }
    }
    pub(in crate::desktop::ui) fn publish(
        &mut self,
        paths: &[PathBuf],
        as_new: bool,
    ) -> Result<()> {
        let next = if !as_new && let Some(old) = &self.saved {
            Saved::write(&old.path, paths, Some(old))?
        } else {
            let mut path = crate::desktop::file_dialog()
                .set_title("Save Project Group As · choose a new filename")
                .set_file_name("Project Group 1.cfgroup")
                .add_filter("Project group", &eda_format::native::GROUP.0)
                .save_file()
                .context("Save cancelled")?;
            if path.extension().is_none() {
                path.set_extension(eda_format::native::GROUP.primary());
            }
            Saved::write(&path, paths, None)?
        };
        self.message = format!(
            "Saved {} · keep relative project folders together",
            next.path.display()
        );
        self.saved = Some(next);
        Ok(())
    }
    pub(in crate::desktop::ui) fn confirm(&mut self) -> bool {
        if !self.dirty(&[]) {
            return true;
        }
        match rfd::MessageDialog::new()
            .set_title("Project Group")
            .set_description(format!(
                "Save the empty project list to {}?",
                self.path().unwrap().display()
            ))
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => match self.publish(&[], false) {
                Ok(()) => true,
                Err(e) => {
                    self.message = format!("{e:#}");
                    false
                }
            },
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn desktop_files(&self) -> Result<eda_session::ipc::DesktopFiles> {
        if let Some(host) = &self._host {
            return Ok(host.desktop_files());
        }
        let response = self.client.request(Operation::DesktopFiles)?;
        ensure!(
            response.error_code.is_none() && Some(response.project_revision) == self.revision,
            "Shared project changed: {}",
            self.client.record.manifest_path.display()
        );
        Ok(serde_json::from_value(
            response.result.context("Owner unavailable")?,
        )?)
    }
}

struct Candidate {
    app: Box<DesktopApp>,
    manifest: same_file::Handle,
    shared: bool,
}
pub(in crate::desktop::ui) struct Replacement {
    pub saved: Saved,
    projects: Vec<Candidate>,
}
impl Replacement {
    pub(in crate::desktop::ui) fn prepare(
        path: &Path,
        current: Option<&DesktopApp>,
        files: &free::Files,
    ) -> Result<Self> {
        Self::stage(Saved::read(path)?, current, files, vec![])
    }
    pub(super) fn revalidate(self, current: &DesktopApp, same_saved: bool) -> Result<Self> {
        let disk = Saved::read(&self.saved.path)?;
        let expected = if same_saved {
            current
                .free
                .workspace
                .saved
                .as_ref()
                .context("Missing saved group")?
        } else {
            &self.saved
        };
        ensure!(expected.unchanged(&disk), "Group changed. Review again.");
        Self::stage(disk, Some(current), &current.free, self.projects)
    }
    fn stage(
        saved: Saved,
        current: Option<&DesktopApp>,
        files: &free::Files,
        mut held: Vec<Candidate>,
    ) -> Result<Self> {
        let mut projects = vec![];
        for p in &saved.members {
            // New owners stay reserved for the entire review. Rebuild
            // overlapping views against the post-save revision instead.
            if let Some(i) = held
                .iter()
                .position(|c| !c.shared && c.app.client.record.manifest_path == *p)
            {
                projects.push(held.swap_remove(i));
                continue;
            }
            let candidate = (|| -> Result<Candidate> {
                let manifest = same_file::Handle::from_path(p)?;
                let shared = current.and_then(|a| {
                    a.editors()
                        .find(|owner| owner.client.record.manifest_path == *p)
                });
                ensure!(
                    !shared.is_some_and(|a| a.group.template),
                    "Close the template editor before opening this group"
                );
                let (client, host) = if let Some(a) = shared {
                    (a.client.clone(), None)
                } else {
                    crate::desktop::open_visible(p, |_, _| None)?
                        .context("Resolve interrupted save with Open Project first")?
                };
                let mut app = Box::new(DesktopApp::new(client, host));
                ensure!(app.state.is_some(), "Project unavailable");
                app.reserve_members()?;
                ensure!(
                    !app.conflicting_draft(files),
                    "Save As or close conflicting free document first"
                );
                Ok(Candidate {
                    app,
                    manifest,
                    shared: shared.is_some(),
                })
            })()
            .with_context(|| {
                format!(
                    "Cannot open {}. Check the project and its owner",
                    p.display()
                )
            })?;
            projects.push(candidate)
        }
        let next = Self { saved, projects };
        next.check(current)?;
        Ok(next)
    }
    pub(in crate::desktop::ui) fn check(&self, current: Option<&DesktopApp>) -> Result<()> {
        let disk = Saved::read(&self.saved.path)?;
        ensure!(
            self.saved.stamp == disk.stamp && self.saved.members == disk.members,
            "Group changed. Reopen and review."
        );
        for (p, c) in disk.members.iter().zip(&self.projects) {
            let owner = if c.shared {
                current
                    .and_then(|a| a.editors().find(|a| a.session() == c.app.session()))
                    .context("Owner changed")?
            } else {
                &c.app
            };
            ensure!(
                owner.client.record.manifest_path == *p
                    && same_file::Handle::from_path(p)? == c.manifest,
                "Project replaced: {}",
                p.display()
            );
            let disk = if let Some(h) = &owner._host {
                h.desktop_files()
            } else {
                c.app.desktop_files()?
            };
            ensure!(
                disk.current,
                "Project changed on disk: {}. Review changes and retry.",
                p.display()
            );
        }
        Ok(())
    }

    // All local hosts are retired at reviewed revisions. Stage every reload
    // before changing any live model. The same host keeps its writer lock.
    pub(super) fn commit(&mut self, current: &mut DesktopApp) -> Result<()> {
        self.check(Some(current))?;
        let mut states = vec![];
        for c in &self.projects {
            if c.shared
                && let Some(h) = current.owner_mut(c.app.session()).unwrap()._host.as_ref()
            {
                let state = eda_format::project_io::load_project(&h.record.manifest_path)?;
                ensure!(
                    state.manifest.id == h.record.project_id,
                    "Project identity changed"
                );
                states.push((c.app.session(), state));
            }
        }
        self.check(Some(current))?;
        for (session, state) in states {
            let h = current.owner_mut(session).unwrap()._host.take().unwrap();
            h.engine.lock().unwrap().reopen_project(state);
            let c = self
                .projects
                .iter_mut()
                .find(|c| c.app.session() == session)
                .unwrap();
            c.app._host = Some(h);
            c.app.documents = Default::default();
            c.app.state = None;
            c.app.revision = None;
            c.app.refresh();
            c.app.free.members.retain(|(id, _)| {
                c.app
                    .state
                    .as_ref()
                    .is_some_and(|s| s.manifest.documents.iter().any(|d| d.id == *id))
            });
        }
        Ok(())
    }
    pub(in crate::desktop::ui) fn install(
        self,
        files: &mut free::Files,
        nav: &mut navigation::Navigation,
    ) -> Option<Box<DesktopApp>> {
        files.workspace.saved = Some(self.saved);
        files.workspace.focused = false;
        let mut editor: Option<Box<DesktopApp>> = None;
        for c in self.projects {
            let mut next = c.app;
            if let Some(host) = &next._host {
                host.activate();
            }
            if let Some(a) = &mut editor {
                a.add_owner(next)
            } else {
                nav.transfer(&mut next.documents.nav, |v| v);
                next.adopt(take(files));
                editor = Some(next);
            }
        }
        editor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_group_preserves_explicit_names() -> Result<()> {
        let root = tempfile::tempdir()?;
        let group = root.path().join("Design.A.CfGroup");
        let mut members = Vec::new();
        for name in ["Old.A.eDaPROJ", "New.B.cfproj"] {
            let path = root.path().join(name);
            eda_format::project_io::save_all(&path, &eda_engine::fixture::project_only(name))?;
            members.push(path.canonicalize()?);
        }
        Saved::write(&group, &members, None)?;
        assert_eq!(Saved::read(&group)?.members, members);
        Ok(())
    }

    #[test]
    fn empty_portable_group_and_writer_conflicts() -> Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("set");
        fs::create_dir_all(folder.join("groups"))?;
        let path = folder.join("groups/set.edagroup");
        let old = Saved::write(&path, &[], None)?;
        assert!(Saved::read(&path)?.members.is_empty());
        assert!(Saved::write(&path, &[], None).is_err());
        let writer = free::Lease::acquire(&path, true)?;
        assert!(Saved::write(&path, &[], Some(&old)).is_err());
        drop(writer);
        let project = folder.join("Board.edaproj");
        fs::write(&project, b"not a project")?;
        let member = project.canonicalize()?;
        let saved = Saved::write(&path, std::slice::from_ref(&member), Some(&old))?;
        assert!(Saved::write(&path, &[], Some(&old)).is_err());
        assert_eq!(saved.members, vec![member]);
        assert!(!fs::read_to_string(&path)?.contains(root.path().to_str().unwrap()));
        assert!(Replacement::prepare(&path, None, &Default::default()).is_err());
        drop(saved);
        drop(old);
        let moved = root.path().join("moved");
        fs::rename(&folder, &moved)?;
        let path = moved.join("groups/set.edagroup");
        assert_eq!(
            Saved::read(&path)?.members,
            vec![moved.join("Board.edaproj").canonicalize()?]
        );
        for invalid in [
            "",
            "{}",
            r#"{"version":2,"projects":[]}"#,
            r#"{"version":1,"projects":["missing.edaproj"]}"#,
            r#"{"version":1,"projects":["//remote/share/a.edaproj"]}"#,
            r#"{"version":1,"projects":["../Board.edaproj","../Board.edaproj"]}"#,
        ] {
            fs::write(&path, invalid)?;
            assert!(Saved::read(&path).is_err());
        }
        Ok(())
    }
}
