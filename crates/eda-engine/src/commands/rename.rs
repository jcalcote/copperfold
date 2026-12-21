use super::*;
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub(super) fn valid_stem(s: &str) -> bool {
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
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix)
                .is_some_and(|n| matches!(n.parse::<u8>(), Ok(1..=9)))
        })
}

impl Engine {
    pub(super) fn next_membership_revision(&self) -> Result<u64> {
        self.state
            .manifest
            .revision
            .max(self.saved.manifest.revision)
            .checked_add(1)
            .context("Manifest revision overflow")
    }
    pub fn save_document_as(&mut self, manifest: &Path, id: Id, stem: &str) -> Result<()> {
        if self.state.active_bom.as_ref().is_some_and(|b| b.id == id) {
            ensure!(valid_stem(stem), "Invalid ActiveBOM name");
            let path = format!("{stem}.edabom");
            let revision = self.next_membership_revision()?;
            let update = |s: &mut ProjectState| {
                if let Some(doc) = s.manifest.documents.iter_mut().find(|d| d.id == id) {
                    doc.path.clone_from(&path);
                    s.manifest.revision = revision;
                }
            };
            let mut saved = self.saved.clone();
            saved.active_bom.clone_from(&self.state.active_bom);
            update(&mut saved);
            eda_format::project_io::save_additions(
                manifest,
                &saved,
                &[saved.manifest.id, id],
                &[id],
            )?;
            self.saved = saved;
            update(&mut self.state);
            for item in self.undo.iter_mut().chain(&mut self.redo) {
                update(&mut item.state);
            }
            self.dirty.remove(&id);
            self.revision = self.revision.next();
            return Ok(());
        }
        self.save_drawing_as(manifest, id, stem)
    }
    pub fn save_drawing_as(&mut self, manifest: &Path, id: Id, stem: &str) -> Result<()> {
        ensure!(
            valid_stem(stem) && self.state.drawings.contains_key(&id),
            "Choose a valid drawing file name"
        );
        let path = format!("{stem}.edadwf");
        let root = manifest.parent().context("Missing project directory")?;
        ensure!(
            !root.join(&path).try_exists()? && !root.join(&path).is_symlink(),
            "File already exists. Choose another name."
        );
        for s in [&self.state, &self.saved]
            .into_iter()
            .chain(self.undo.iter().chain(&self.redo).map(|h| &h.state))
        {
            ensure!(
                !s.manifest
                    .documents
                    .iter()
                    .any(|d| d.id != id && d.path.eq_ignore_ascii_case(&path)),
                "Name in use"
            );
        }
        let update = |s: &mut ProjectState| {
            if let Some(d) = s.manifest.documents.iter_mut().find(|d| d.id == id) {
                d.path.clone_from(&path);
            }
        };
        let mut candidate = self.state.clone();
        update(&mut candidate);
        candidate.manifest.revision += 1;
        let group = self.related_documents(&[id, candidate.manifest.id]);
        self.validate_library_save(&group)
            .map_err(anyhow::Error::msg)?;
        eda_format::project_io::save_documents(manifest, &candidate, Some(&group))?;
        self.state = candidate;
        self.mark_saved(&group);
        for h in self.undo.iter_mut().chain(&mut self.redo) {
            update(&mut h.state);
        }
        self.revision = self.revision.next();
        Ok(())
    }

    /// Immediate file operation. Keep document identity and unsaved content,
    /// including in history snapshots that may later become the active state.
    pub fn rename_document(
        &mut self,
        manifest: &Path,
        id: Id,
        stem: &str,
    ) -> Result<Option<String>> {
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
            return Ok(None);
        }
        for s in [&self.state, &self.saved]
            .into_iter()
            .chain(self.undo.iter().chain(&self.redo).map(|h| &h.state))
        {
            ensure!(
                !s.manifest
                    .documents
                    .iter()
                    .any(|d| d.id != id && d.path.eq_ignore_ascii_case(&path)),
                "Another project document uses that name"
            );
        }
        crate::vcs::Repo::new(manifest).check_rename(&doc.path, &path)?;
        let revision = self
            .saved
            .manifest
            .revision
            .checked_add(1)
            .context("Manifest revision overflow")?;
        let update = |s: &mut ProjectState| {
            if let Some(d) = s.manifest.documents.iter_mut().find(|d| d.id == id) {
                d.path.clone_from(&path);
                s.manifest.revision = s.manifest.revision.max(revision);
            }
        };
        let mut saved = self.saved.clone();
        update(&mut saved);
        let warning = eda_format::project_io::rename_file(manifest, &self.saved, &saved, id)?;
        self.saved = saved;
        update(&mut self.state);
        for item in self.undo.iter_mut().chain(&mut self.redo) {
            update(&mut item.state);
        }
        self.revision = self.revision.next();
        Ok(warning)
    }
}
