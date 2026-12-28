use super::*;
mod file;
use eda_format::{FormatError, history, manifest as codec};
pub use file::*;
use same_file::Handle;
use std::cell::RefCell;

use anyhow::{Context, Result, ensure};
use std::path::Path;

pub fn valid_stem(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !base.is_empty()
        && s.trim() == s
        && !s.ends_with('.')
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
        && !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix)
                .is_some_and(|n| n.chars().count() == 1 && n.chars().all(char::is_numeric))
        })
}

impl Engine {
    pub fn check_rename_dependencies(&self, old: &str, new: &str) -> Result<()> {
        let matches = |p: &str| {
            [old, new]
                .iter()
                .any(|n| attachments::key(n) == attachments::key(p))
        };
        let check = |manifest: &eda_model::Manifest, job: &eda_model::OutputJob| -> Result<()> {
            ensure!(
                !manifest.attachments.values().any(|p| matches(p)),
                "Remove the matching attachment before renaming · {old} or {new}"
            );
            // The implicit profile has no copies or named output subfolder.
            let Some(layout) = &job.layout else {
                return Ok(());
            };
            for (profile, title) in std::iter::once((&layout.active, &job.name))
                .chain(layout.inactive.iter().map(|(p, j)| (p, &j.name)))
            {
                ensure!(
                    !profile.copies.iter().any(|p| matches(p)),
                    "Remove the Copy Files reference in {title} before renaming · {old} or {new}"
                );
                ensure!(
                    !profile.folders.iter().any(|f| !f.child.is_empty()
                        && [old, new]
                            .iter()
                            .any(|path| attachments::key(path) == attachments::key(&f.child)
                                || attachments::key(path)
                                    .starts_with(&format!("{}/", attachments::key(&f.child))))),
                    "Planned output folder in {title}"
                );
            }
            Ok(())
        };
        for j in self.state.jobs() {
            check(&self.state.manifest, j)?;
        }
        for j in self.saved.jobs() {
            check(&self.saved.manifest, j)?;
        }
        for item in self.undo.iter().chain(&self.redo) {
            check(&item.state.manifest, &item.state.output_job)?;
            for j in item.state.other_jobs.values() {
                check(&item.state.manifest, j)?;
            }
        }
        Ok(())
    }
    pub(super) fn next_membership_revision(&self) -> Result<u64> {
        self.state
            .manifest
            .revision
            .max(self.saved.manifest.revision)
            .checked_add(1)
            .context("Manifest revision overflow")
    }
    /// Immediate file operation. Keep document identity and unsaved content,
    /// including in history snapshots that may later become the active state.
    pub fn rename_document(
        &mut self,
        manifest: &Path,
        id: Id,
        stem: &str,
    ) -> Result<Option<String>> {
        self.rename_checked(manifest, id, stem, || Ok(()), || Ok(()))
            .map(|(warning, _)| warning)
    }
    pub fn rename_checked(
        &mut self,
        manifest: &Path,
        id: Id,
        stem: &str,
        current: impl Fn() -> Result<()>,
        owner: impl Fn() -> Result<()>,
    ) -> Result<(Option<String>, Option<attachments::Publication>)> {
        ensure!(
            valid_stem(stem),
            "Enter a valid file name without a directory or extension"
        );
        let doc = self
            .saved
            .manifest
            .documents
            .iter()
            .find(|d| d.id == id)
            .context("Save the new document before renaming it")?;
        ensure!(
            self.state
                .manifest
                .documents
                .iter()
                .any(|d| d.id == id && d.path == doc.path),
            "The source document changed"
        );
        let (dir, name) = doc
            .path
            .rsplit_once('/')
            .map_or(("", doc.path.as_str()), |(dir, name)| (dir, name));
        let (_, ext) = name
            .rsplit_once('.')
            .context("Missing document extension")?;
        let file = format!("{stem}.{ext}");
        let path = if dir.is_empty() {
            file.clone()
        } else {
            format!("{dir}/{file}")
        };
        if path == doc.path {
            return Ok((None, None));
        }
        for m in [&self.state.manifest, &self.saved.manifest]
            .into_iter()
            .chain(
                self.undo
                    .iter()
                    .chain(&self.redo)
                    .map(|h| &h.state.manifest),
            )
        {
            ensure!(
                !m.documents
                    .iter()
                    .any(|d| d.id != id && attachments::member_conflict(&d.path, &path)),
                "Another project document uses that name"
            );
        }
        let repo = crate::vcs::Repo::new(manifest);
        repo.check_lineage(&self.saved)?;
        repo.check_rename(&doc.path, &path)?;
        self.check_rename_dependencies(&doc.path, &path)?;
        let parent = Source::read(manifest)?;
        let movement =
            Source::read(&manifest.with_file_name(&doc.path))?.plan_member(stem, Some(manifest))?;
        let root = manifest.parent().unwrap();
        ensure!(
            !attachments::pending(manifest)
                && eda_format::project_io::inspect_save_intent(manifest)?.is_none(),
            "Recover the interrupted save first"
        );
        current()?;
        let revision = self
            .saved
            .manifest
            .revision
            .checked_add(1)
            .context("Manifest revision overflow")?;
        let update = |manifest: &mut eda_model::Manifest| {
            if let Some(d) = manifest.documents.iter_mut().find(|d| d.id == id) {
                d.path.clone_from(&path);
                manifest.revision = manifest.revision.max(revision);
            }
        };
        let mut saved = self.saved.clone();
        update(&mut saved.manifest);
        let bytes = codec::write_project(&saved.manifest)?;
        let leaf = manifest
            .file_name()
            .and_then(|s| s.to_str())
            .context("Missing manifest name")?;
        let replacements = std::collections::BTreeMap::from([(leaf, bytes.as_bytes())]);
        let dir = history::member_dir(root, &saved.manifest, saved.manifest.id)?;
        let details = format!(
            "{} → {} · {}",
            movement.old().display(),
            movement.new_path().display(),
            manifest.display()
        );
        let marker = intent(manifest, &details)?;
        if let Err(e) = movement.publish() {
            marker.clear()?;
            return Err(e);
        }
        let staged = RefCell::new(None);
        let stamp = RefCell::new(String::new());
        let outcome = movement.durable().and_then(|()| {
            history::save_checked(
                manifest,
                &dir,
                self.saved.manifest.revision,
                bytes.as_bytes(),
                |tmp| {
                    *staged.borrow_mut() = Some(Handle::from_path(tmp)?);
                    *stamp.borrow_mut() = crate::vcs::files(&saved, manifest)
                        .and_then(|names| crate::vcs::reviewed_digest(root, names, &replacements))
                        .map_err(|e| FormatError::Invalid(e.to_string()))?;
                    Ok(())
                },
                || {
                    current()
                        .and_then(|()| parent.verify(manifest))
                        .and_then(|()| movement.verify())
                        .map_err(|e| FormatError::Invalid(e.to_string()))
                },
            )?;
            Ok(())
        });
        let installed = staged.into_inner();
        let authoritative = || -> Result<()> {
            ensure!(
                installed.as_ref() == Some(&Handle::from_path(manifest)?)
                    && std::fs::read(manifest)? == bytes.as_bytes(),
                "Published manifest changed"
            );
            Ok(())
        };
        if authoritative().is_err() {
            owner()
                .and_then(|()| parent.verify(manifest))
                .and_then(|()| movement.retire(true))
                .and_then(|()| marker.clear())
                .with_context(|| {
                    format!("Interrupted rename · inspect {details} and .eda/rename.intent")
                })?;
            return Err(outcome
                .err()
                .unwrap_or_else(|| anyhow::anyhow!("Manifest changed during rename")));
        }
        let stamp = stamp.into_inner();
        let warning=outcome.and_then(|()|{
            owner()?;
            ensure!(crate::vcs::fingerprint(manifest,&saved)?==stamp,"Files changed during rename");
            authoritative()?;
            movement.retire(false)?;
            marker.clear()
        }).err().map(|e|format!("Manifest published. Verify {details} and resolve .eda/rename.intent before continuing · {e}"));
        let publication = installed.map(|parent| attachments::Publication { parent, stamp });
        self.saves.forget(id);
        self.saved = saved;
        update(&mut self.state.manifest);
        for item in self.undo.iter_mut().chain(&mut self.redo) {
            update(&mut item.state.manifest);
        }
        self.revision = self.revision.next();
        Ok((warning, publication))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_format::project_io::{load_project, save_all};
    use std::fs;

    #[test]
    fn rename_preserves_late_manifest_changes_and_both_names_for_repair() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("Initial.edaproj");
        save_all(&project, &crate::fixture::power_io())?;
        let mut e = Engine::new(load_project(&project)?);
        let id = e.snapshot().pcb.id;
        let next = dir.path().join("Next.cfpcb");
        let old = project.with_file_name(
            &e.snapshot()
                .manifest
                .documents
                .iter()
                .find(|d| d.id == id)
                .unwrap()
                .path,
        );
        let mut changed = e.snapshot().manifest.clone();
        changed.name = "Late update".into();
        let revision = e.revision();
        let result = e.rename_checked(
            &project,
            id,
            "Next",
            || {
                if next.exists() {
                    fs::write(&project, codec::write_project(&changed)?)?;
                }
                Ok(())
            },
            || Ok(()),
        );
        assert!(result.is_err());
        assert_eq!(e.revision(), revision);
        assert_eq!(load_project(&project)?.manifest.name, "Late update");
        assert_eq!(fs::read(next)?, fs::read(old)?);
        assert!(check_intent(&project).is_err());
        Ok(())
    }
    #[test]
    fn rename_never_retires_a_changed_link_or_parent() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = temp.path().join("active");
        fs::create_dir(&folder)?;
        let old = folder.join("source.edapcb");
        fs::write(&old, b"initial")?;
        let plan = Source::read(&old)?.plan("next")?;
        plan.publish()?;
        fs::write(plan.new_path(), b"foreign")?;
        assert!(plan.retire(true).is_err() && plan.retire(false).is_err());
        assert_eq!(fs::read(&old)?, b"foreign");
        fs::write(&old, b"initial")?;
        let away = temp.path().join("away");
        // Move the pinned file out first. Windows only permits the
        // parent move once there are no open children.
        let held = temp.path().join("held");
        fs::rename(&old, &held)?;
        let other = temp.path().join("other");
        fs::rename(plan.new_path(), &other)?;
        fs::rename(&folder, &away)?;
        fs::rename(&held, away.join(old.file_name().unwrap()))?;
        fs::rename(&other, away.join(plan.new_path().file_name().unwrap()))?;
        fs::create_dir(&folder)?;
        for p in [&old, plan.new_path()] {
            fs::hard_link(away.join(p.file_name().unwrap()), p)?;
        }
        assert!(plan.retire(true).is_err() && plan.retire(false).is_err());
        assert!(old.exists() && plan.new_path().exists());
        Ok(())
    }
}

#[test]
fn rename_rejects_shared_source_in_another_manifest() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path().join("This.edaproj");
    let mut state = crate::fixture::power_io();
    eda_format::project_io::save_all(&p, &state)?;
    let mut engine = Engine::new(state.clone());
    let id = state.pcb.id;
    let board = state
        .manifest
        .documents
        .iter()
        .find(|d| d.id == id)
        .unwrap();
    let original = p.with_file_name(&board.path);
    let case = original
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
        .to_uppercase();
    state.manifest.id = Id::new_v4();
    let other = p.with_file_name("shared.edaproj");
    std::fs::write(&other, codec::write_project(&state.manifest)?)?;
    for stem in ["next", &case] {
        let err = engine.rename_document(&p, id, stem).unwrap_err();
        assert!(err.to_string().contains("shared.edaproj"), "{err:#}");
        assert!(original.is_file());
        assert!(!p.with_file_name("next.cfpcb").exists());
        eda_format::project_io::load_project(&other)?;
    }
    Ok(())
}
