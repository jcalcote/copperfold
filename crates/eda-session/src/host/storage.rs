use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::commands::{attachments, rename};
use eda_format::{project_io, recovery::timeline::Review};
use std::fs;

impl Host {
    fn storage_check(&self, saved: &eda_model::ProjectState) -> Result<()> {
        let project = &self.record.manifest_path;
        self.owner.lock().unwrap().verify()?;
        ensure!(
            self.accepting.load(Ordering::Acquire)
                && !self.disk.incomplete(project, saved)
                && self.disk.current(project, saved),
            "Project changed. Reopen and review."
        );
        ensure!(
            !attachments::pending(project) && project_io::inspect_save_intent(project)?.is_none(),
            "Resolve interrupted save first"
        );
        rename::check_intent(project)
    }
    pub fn storage_review<T>(
        &self,
        rev: ProjectRevision,
        action: impl FnOnce(&eda_engine::Engine) -> Result<T>,
    ) -> Result<T> {
        let engine = self.engine.lock().unwrap();
        ensure!(
            engine.revision() == rev,
            "Session changed. Refresh and choose again"
        );
        self.storage_check(engine.saved_snapshot())?;
        action(&engine)
    }
    pub fn revert(&self, rev: ProjectRevision, review: &Review, index: usize) -> Result<()> {
        let mut engine = self.engine.lock().unwrap();
        let project = &self.record.manifest_path;
        let saved = engine.saved_snapshot();
        let s = &review.source;
        ensure!(
            rev == engine.revision() && s.project.as_ref() == Some(project),
            "Session changed"
        );
        ensure!(
            engine.dirty_documents().is_empty(),
            "Save or discard unsaved work first"
        );
        self.storage_check(saved)?;
        let doc = saved
            .manifest
            .documents
            .iter()
            .find(|d| d.id == s.id && project.with_file_name(&d.path) == s.path)
            .context("Missing member")?;
        attachments::ordinary(&s.path)?;
        attachments::check_claims(&s.path, Some(project))?;
        let bytes = review
            .events
            .get(index)
            .context("Missing version")?
            .bytes()?;
        crate::local_history::validate_payload(&s.path, &bytes)?;
        let next = project_io::preview_member(project, Some((s.id, &bytes)))?;
        eda_model::requirements::native(&next).map_err(anyhow::Error::msg)?;
        eda_engine::publishing::Book::read(&next)?;
        eda_engine::release::check_source_assets(&next, std::iter::empty())?;
        if doc.kind == eda_model::DocumentKind::OutputJob {
            let job = next.job(s.id).context("Output Job unavailable")?;
            ensure!(
                job.revision >= saved.manifest.job_revision_floor(s.id),
                "Earlier than registered revision. Use Restore to Editor, then Save."
            );
            eda_engine::outputs::validate_file(&next, s.id)?;
            for (profile, job) in eda_engine::release::jobs(&next) {
                for copy in profile.copies {
                    let path = project.with_file_name(&copy);
                    ensure!(
                        path.starts_with(project.parent().unwrap()),
                        "External Copy Files source"
                    );
                    eda_format::recovery::safe(&path)?;
                    attachments::ordinary(&path).with_context(|| format!("{job} needs {copy}"))?;
                }
            }
        }
        let stamp = vcs::reviewed_digest(
            project.parent().unwrap(),
            vcs::files(&next, project)?,
            &std::collections::BTreeMap::from([(doc.path.as_str(), bytes.as_slice())]),
        )?;
        review.revert(index, || self.storage_check(saved))?;
        self.disk.stamp.lock().unwrap().clear();
        ensure!(
            vcs::fingerprint(project, &next)? == stamp,
            "Reverted but project changed. Reopen for review"
        );
        engine.reopen_project(next);
        self.disk.published(project, &engine);
        ensure!(
            *self.disk.stamp.lock().unwrap() == stamp,
            "Reverted. Reopen and verify files."
        );
        Ok(())
    }

    /// The desktop has staged a second reviewed tree at a fresh path.
    /// Keep the old names until all changed links are durable.
    pub fn relink_folder(
        &self,
        rev: ProjectRevision,
        old: &Path,
        new: &Path,
        verify: impl Fn() -> Result<()>,
        retire: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let mut engine = self.engine.lock().unwrap();
        let project = &self.record.manifest_path;
        ensure!(
            rev == engine.revision() && engine.dirty_documents().is_empty(),
            "Refresh and save all changes first"
        );
        self.storage_check(engine.saved_snapshot())?;
        let mut next = engine.saved_snapshot().clone();
        let root = project.parent().unwrap();
        let parent = rename::Source::read(project)?;
        let mut leases = vec![];
        let repo = vcs::Repo::new(project);
        repo.check_lineage(&next)?;
        for d in &mut next.manifest.documents {
            let path = root.join(&d.path);
            if let Ok(tail) = path.strip_prefix(old) {
                let destination = new.join(tail);
                let relative = destination
                    .strip_prefix(root)?
                    .to_str()
                    .context("Invalid filename")?
                    .replace('\\', "/");
                repo.check_rename(&d.path, &relative)?;
                engine.check_rename_dependencies(&d.path, &relative)?;
                attachments::check_claims(&path, Some(project))?;
                leases.push(crate::lease::Lease::acquire(&destination, true)?);
                d.path = relative;
            }
        }
        ensure!(!leases.is_empty(), "No members");
        let prior = next.manifest.revision;
        next.manifest.revision = prior.checked_add(1).context("Revision exhausted")?;
        let dir = eda_format::history::member_dir(root, &next.manifest, next.manifest.id)?;
        let bytes = eda_format::manifest::write_project(&next.manifest)?;
        let check = || -> Result<()> {
            self.owner.lock().unwrap().verify()?;
            parent.verify(project)?;
            ensure!(
                self.disk.current(project, engine.saved_snapshot()),
                "Project changed"
            );
            verify()
        };
        check()?;
        let stamp = vcs::reviewed_digest(
            root,
            vcs::files(&next, project)?,
            &std::collections::BTreeMap::from([(
                project.file_name().unwrap().to_str().unwrap(),
                bytes.as_bytes(),
            )]),
        )?;
        let marker = rename::intent(
            project,
            &format!(
                "{} → {} · {}",
                old.display(),
                new.display(),
                project.display()
            ),
        )?;
        eda_format::history::save_checked(
            project,
            &dir,
            prior,
            bytes.as_bytes(),
            |_| Ok(()),
            || check().map_err(|e| eda_format::FormatError::Invalid(e.to_string())),
        )?;
        self.disk.stamp.lock().unwrap().clear();
        ensure!(
            fs::read(project)? == bytes.as_bytes() && vcs::fingerprint(project, &next)? == stamp,
            "Manifest published. Review rename.intent"
        );
        engine.reopen_project(next);
        drop(leases);
        self.disk.published(project, &engine);
        ensure!(
            *self.disk.stamp.lock().unwrap() == stamp,
            "Reopen and review rename.intent"
        );
        verify()?;
        retire()?;
        marker.clear()
    }
}
