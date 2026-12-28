//! A member replacement publishes only the selected snapshot and the parent
//! link. The membership journal retains the staged inode until that decision.
use super::*;
use eda_format::{FormatError, history};
use same_file::Handle;

fn planned(job: &eda_model::OutputJob, name: &str) -> Result<()> {
    if let Some(l) = &job.layout {
        for (p, title) in std::iter::once((&l.active, &job.name))
            .chain(l.inactive.iter().map(|(p, j)| (p, &j.name)))
        {
            ensure!(
                !p.copies.iter().any(|path| key(path) == key(name)),
                "Required by Copy Files in {title}"
            );
            for f in &p.folders {
                ensure!(
                    f.child.is_empty()
                        || (key(name) != key(&f.child)
                            && !key(name).starts_with(&format!("{}/", key(&f.child)))),
                    "Planned output folder for {title}"
                );
            }
        }
    }
    Ok(())
}

/// Storage Manager retires local files, including arbitrary nonmembers.
/// A retained output job may still need a Copy Files input after revert.
pub fn check_storage_dependencies(path: &Path) -> Result<()> {
    for dir in path.ancestors().skip(1) {
        let name = path
            .strip_prefix(dir)?
            .to_str()
            .context("Invalid path")?
            .replace('\\', "/");
        for entry in fs::read_dir(dir)? {
            let project = entry?.path();
            if !project
                .extension()
                .is_some_and(|e| eda_format::native::PROJECT.matches(e))
            {
                continue;
            }
            eda_format::recovery::safe(&project)?;
            let m = manifest::parse_project(&fs::read_to_string(&project)?)?;
            for d in m
                .documents
                .iter()
                .filter(|d| d.kind == DocumentKind::OutputJob)
            {
                use eda_format::recovery::{Source, safe, timeline::Review};
                let file = dir.join(&d.path);
                safe(&file)?;
                let job = manifest::parse_output_job(&fs::read_to_string(&file)?)?;
                ensure!(job.id == d.id, "Output job changed");
                planned(&job, &name)
                    .with_context(|| format!("{} used by {}", path.display(), file.display()))?;
                let review = Review::read(
                    Source {
                        project: Some(project.clone()),
                        path: file.clone(),
                        id: d.id,
                        revision: job.revision,
                    },
                    Some(&m),
                )?;
                for event in review.events {
                    let retained =
                        manifest::parse_output_job(std::str::from_utf8(&event.bytes()?)?)?;
                    planned(&retained, &name).with_context(|| {
                        format!(
                            "{} used by {} · {}",
                            path.display(),
                            file.display(),
                            event.name()
                        )
                    })?;
                }
            }
        }
    }
    Ok(())
}
/// Common no-clobber policy for standalone snapshots and member replacement.
/// Check ancestor project claims even if a member is temporarily missing.
pub fn fresh_destination(path: &Path) -> Result<()> {
    check_destination(path, false)
}
pub fn check_destination(path: &Path, rename: bool) -> Result<()> {
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|p| matches!(p, std::path::Component::ParentDir)),
        "Choose an absolute path without traversal"
    );
    #[cfg(unix)]
    ensure!(
        !path.as_os_str().as_encoded_bytes().contains(&b'\\'),
        "Backslash is not a path separator"
    );
    let parent = path.parent().context("Choose a file")?;
    crate::export::reject_links(parent)?;
    ensure!(
        !parent.metadata()?.permissions().readonly(),
        "Read-only folder"
    );
    let leaf = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("Invalid name")?;
    project_io::new_path(parent, leaf)
        .context("Choose a fresh filename. Use Rename for case-only changes.")?;
    if !rename {
        relative(parent, leaf)?;
    } else {
        ensure!(!reserved(leaf), "Protected name");
    }
    check_claims(path, None)
}

/// Before unlinking a member, only its own manifest may refer to the
/// retiring name. Sibling projects can share both IDs and physical files.
pub fn check_claims(path: &Path, member_owner: Option<&Path>) -> Result<()> {
    let parent = path.parent().context("Missing folder")?;
    for dir in parent.ancestors() {
        ensure!(
            !dir.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| reserved(s)
                    && (!s.starts_with('.')
                        || matches!(s, ".git" | ".eda")
                        || s.starts_with(".eda-"))),
            "Protected folder"
        );
        ensure!(
            !dir.join("output_manifest.json").try_exists()?
                && !dir.join("release.json").try_exists()?,
            "Generated output folder"
        );
        let name = path
            .strip_prefix(dir)?
            .to_str()
            .context("Invalid path")?
            .replace('\\', "/");
        if !dir.try_exists()? {
            continue;
        }
        for entry in fs::read_dir(dir)? {
            let project = entry?.path();
            if member_owner == Some(project.as_path())
                || !project
                    .extension()
                    .is_some_and(|s| eda_format::native::PROJECT.matches(s))
            {
                continue;
            }
            let m = manifest::parse_project(&fs::read_to_string(&project)?)
                .with_context(|| format!("Cannot verify {}", project.display()))?;
            ensure!(
                !m.documents
                    .iter()
                    .map(|d| &d.path)
                    .chain(m.attachments.values())
                    .any(|p| key(p) == key(&name)),
                "Path owned by {} · resolve its reference to {name} first",
                project.display()
            );
            for doc in m
                .documents
                .iter()
                .filter(|d| d.kind == DocumentKind::OutputJob)
            {
                let job = manifest::parse_output_job(&fs::read_to_string(dir.join(&doc.path))?)?;
                planned(&job, &name)?;
            }
        }
    }
    Ok(())
}

/// Identity of the staged parent and the complete expected project stamp.
/// The host must carry these through adoption without sampling a new baseline.
pub struct Publication {
    pub parent: Handle,
    pub stamp: String,
}

impl Engine {
    pub fn save_document_as(&mut self, project: &Path, id: Id, stem: &str) -> Result<()> {
        let path = self.member_destination(project, id, stem)?;
        self.publish_snapshot(project, id, &path, false, |_, _| Ok(()), || Ok(()))
            .map(|_| ())
    }
    pub fn save_drawing_as(&mut self, project: &Path, id: Id, stem: &str) -> Result<()> {
        ensure!(self.state.drawings.contains_key(&id), "Missing drawing");
        self.save_document_as(project, id, stem)
    }
    pub fn member_destination(&self, project: &Path, id: Id, stem: &str) -> Result<PathBuf> {
        ensure!(
            super::super::rename::valid_stem(stem),
            "Invalid document name"
        );
        let doc = self
            .state
            .manifest
            .documents
            .iter()
            .find(|d| d.id == id)
            .context("Missing document")?;
        let suffix = eda_format::native::suffix(&doc.path).context("Missing extension")?;
        ensure!(
            eda_format::native::suffix(stem).is_none_or(|s| s == suffix),
            "Wrong document extension"
        );
        Ok(project.with_file_name(suffix.filename(stem)))
    }

    pub fn publish_snapshot(
        &mut self,
        project: &Path,
        id: Id,
        path: &Path,
        copy: bool,
        mut reserve: impl FnMut(&Path, &Path) -> Result<()>,
        current: impl Fn() -> Result<()>,
    ) -> Result<Option<Publication>> {
        let root = project.parent().context("Missing folder")?;
        let doc = self
            .state
            .manifest
            .documents
            .iter()
            .find(|d| d.id == id)
            .context("Missing document")?;
        ensure!(
            kind(path) == Some(doc.kind),
            "Keep the native document extension"
        );
        ensure!(
            !journal::pending(project) && project_io::inspect_save_intent(project)?.is_none(),
            "Recover the interrupted save first"
        );
        fresh_destination(path)?;
        if let Ok(rel) = path.strip_prefix(root) {
            let name = rel.to_str().context("Invalid path")?.replace('\\', "/");
            for j in self.state.jobs() {
                planned(j, &name)?;
            }
            relative(root, &name)?;
            ensure!(
                !self.state.manifest.documents.iter().any(|d| if copy {
                    key(&d.path) == key(&name)
                } else {
                    d.id != id && member_conflict(&d.path, &name)
                }),
                "Path reserved by another document"
            );
        }
        let before = fs::read(project)?;
        let parent = Handle::from_path(project)?;
        let baseline = crate::vcs::fingerprint(project, &self.saved)?;
        let check = || -> Result<()> {
            current()?;
            ensure!(
                Handle::from_path(project)? == parent
                    && fs::read(project)? == before
                    && crate::vcs::fingerprint(project, &self.saved)? == baseline,
                "Source or parent changed"
            );
            Ok(())
        };
        let render = |s: &ProjectState, d: &eda_model::DocumentRef| -> Result<Vec<u8>> {
            if !self.dirty.contains(&d.id)
                && self.saved.manifest.documents.iter().any(|v| v.id == d.id)
            {
                return Ok(fs::read(root.join(&d.path))?);
            }
            Ok(project_io::snapshot_bytes(
                project,
                s,
                d,
                &self.saved.manifest,
            )?)
        };
        if copy {
            let bytes = render(&self.state, doc)?;
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            file.write_all(&bytes)?;
            file.as_file().sync_all()?;
            reserve(path, file.path())?;
            let staged = Handle::from_path(file.path())?;
            check()?;
            fresh_destination(path)?;
            file.persist_noclobber(path)?;
            #[cfg(unix)]
            fs::File::open(path.parent().unwrap())?
                .sync_all()
                .with_context(|| {
                    format!(
                        "Copy published at {}. Verify durability before retrying.",
                        path.display()
                    )
                })?;
            ensure!(
                Handle::from_path(path)? == staged && fs::read(path)? == bytes,
                "Copy changed. Inspect {} before retrying.",
                path.display()
            );
            return Ok(None);
        }
        let name = path
            .strip_prefix(root)
            .context("Outside project. Use Save Copy As.")?
            .to_str()
            .context("Invalid name")?
            .replace('\\', "/");
        ensure!(
            independent(path, project)?,
            "Destination belongs to another project"
        );
        ensure!(self.pending.is_empty(), "Name new documents first");
        let pair = [self.state.symbols.id, self.state.footprints.id];
        ensure!(
            !pair.contains(&id) || !pair.iter().any(|d| self.dirty.contains(d)),
            "Save or discard both libraries before Save As"
        );
        let first = !self.saved.manifest.documents.iter().any(|d| d.id == id);
        let mut saved = self.saved.clone();
        let mut ids = vec![id];
        if first {
            ensure!(
                doc.kind == DocumentKind::Drawing,
                "Save new members with the project first"
            );
            ids = self
                .state
                .manifest
                .documents
                .iter()
                .filter(|d| {
                    d.kind == DocumentKind::Drawing && !self.saved.drawings.contains_key(&d.id)
                })
                .map(|d| d.id)
                .collect();
            saved.manifest.freeze_order();
            saved.manifest.documents.extend(
                self.state
                    .manifest
                    .documents
                    .iter()
                    .filter(|d| ids.contains(&d.id))
                    .cloned(),
            );
            saved.manifest.sync_display_order();
            saved.manifest.revision = self.state.manifest.revision;
            ensure!(
                saved.manifest == self.state.manifest,
                "Resolve unrelated project settings before naming the drawing"
            );
        } else {
            ensure!(
                !self.dirty.contains(&saved.manifest.id),
                "Save or discard project settings before Save As"
            );
            ensure!(
                self.save_dependencies(&[id]).iter().all(|v| *v == id),
                "Resolve linked edits with Save All first"
            );
        }
        copy_documents(&self.state, &mut saved, &ids);
        if first {
            // Save As publishes only new files and the manifest. A legacy
            // split must also replace the inline copy in the job atomically.
            crate::publishing::Book::read(&saved).context(
                "Save the drawings and Output Job together with Save first, then retry Save As",
            )?;
        }
        self.check_terminals(&saved, &ids, false)
            .map_err(anyhow::Error::msg)?;
        let revision = self.next_membership_revision()?;
        let history_key = history::binding(&saved.manifest, id)
            .is_none()
            .then(Id::new_v4);
        let job_revision = saved.job(id).map(|job| job.revision);
        let update = |manifest: &mut eda_model::Manifest| {
            if let Some(revision) = job_revision {
                manifest.record_job_revision(id, revision);
            }
            if let Some(d) = manifest.documents.iter_mut().find(|d| d.id == id) {
                d.path.clone_from(&name);
                if let Some(token) = history_key {
                    history::bind_member(manifest, id, token);
                }
                manifest.revision = revision;
            }
        };
        for h in self.undo.iter().chain(&self.redo) {
            ensure!(
                !h.state
                    .manifest
                    .documents
                    .iter()
                    .any(|d| d.id != id && member_conflict(&d.path, &name)),
                "Name in use by project history"
            );
        }
        let mut generated = vec![];
        for d in saved
            .manifest
            .documents
            .iter()
            .filter(|d| ids.contains(&d.id))
        {
            let dest = if d.id == id {
                name.clone()
            } else {
                d.path.clone()
            };
            fresh_destination(&root.join(&dest))?;
            generated.push((dest, render(&saved, d)?));
        }
        update(&mut saved.manifest);
        project_io::validate_project(&saved)?;
        let after = manifest::write_project(&saved.manifest)?;
        let parent_history = history::member_dir(root, &saved.manifest, saved.manifest.id)?;
        // Carry legacy versions once, without sharing an inode or a future
        // archive with the original file. The manifest commits the binding.
        if history_key.is_some() && !first {
            let source = history::member_dir(root, &self.saved.manifest, id)?;
            let archives = history::retained_in(&source)?;
            if !archives.is_empty() {
                let dest = history::member_dir(root, &saved.manifest, id)?;
                let parent = dest.parent().unwrap();
                fs::create_dir_all(parent)?;
                let temp = tempfile::tempdir_in(parent)?;
                for archive in archives {
                    ensure!(
                        archive.symlink_metadata()?.is_file(),
                        "Unsafe member archive"
                    );
                    let mut file =
                        fs::File::create_new(temp.path().join(archive.file_name().unwrap()))?;
                    std::io::copy(&mut fs::File::open(archive)?, &mut file)?;
                    file.sync_all()?;
                }
                ensure!(!dest.try_exists()?, "History destination occupied");
                fs::rename(temp.path(), &dest)?;
                #[cfg(unix)]
                for path in dest.ancestors().take_while(|p| *p != root) {
                    fs::File::open(path)?.sync_all()?;
                }
            }
        }

        let mut replacements = generated
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<std::collections::BTreeMap<_, _>>();
        replacements.insert(
            project
                .file_name()
                .and_then(|v| v.to_str())
                .context("Invalid project filename")?,
            after.as_bytes(),
        );
        let stamp =
            crate::vcs::reviewed_digest(root, crate::vcs::files(&saved, project)?, &replacements)?;
        let mut installed_parent = None;
        let staged = std::cell::RefCell::new(Vec::new());
        let targets = generated
            .iter()
            .map(|(n, b)| (root.join(n), digest(b)))
            .collect::<Vec<_>>();
        let installed = || -> Result<()> {
            for ((p, hash), h) in targets.iter().zip(staged.borrow().iter()) {
                ensure!(
                    Handle::from_path(p)? == *h && digest(&fs::read(p)?) == *hash,
                    "Destination changed · {}",
                    p.display()
                );
            }
            Ok(())
        };
        // A journal can finish recovery even after a failed directory sync.
        // Keep that uncertainty visible and let the host fence the old session.
        let mut parent_saved = false;
        let result = journal::publish(
            project,
            &before,
            after.as_bytes(),
            (vec![], generated),
            vec![],
            |dir| {
                for (i, (p, _)) in targets.iter().enumerate() {
                    let file = dir.join(i.to_string());
                    let handle = Handle::from_path(&file)?;
                    reserve(p, &file)?;
                    staged.borrow_mut().push(handle);
                    fresh_destination(p)?;
                }
                check()
            },
            || {
                let result = history::save_checked(
                    project,
                    &parent_history,
                    self.saved.manifest.revision,
                    after.as_bytes(),
                    |temp| {
                        installed_parent = Some(Handle::from_path(temp)?);
                        manifest::parse_project(&fs::read_to_string(temp)?)?;
                        Ok(())
                    },
                    || {
                        check()
                            .and_then(|_| installed())
                            .map_err(|e| FormatError::Invalid(e.to_string()))
                    },
                );
                #[cfg(test)]
                let result = result.and_then(|_| {
                    if tests::FAIL_AFTER_REPLACE.get() {
                        return Err(std::io::Error::other("directory sync failed").into());
                    }
                    Ok(())
                });
                parent_saved = result.is_ok();
                result
            },
        );
        result.with_context(|| {
            format!(
                "Save As failed · {} · {}. Inspect both paths and reopen if recovery is pending.",
                project.display(),
                path.display()
            )
        })?;
        ensure!(
            parent_saved
                && !journal::pending(project)
                && installed().is_ok()
                && installed_parent
                    .as_ref()
                    .is_some_and(|h| Handle::from_path(project).as_ref().ok() == Some(h))
                && fs::read(project).is_ok_and(|v| v == after.as_bytes()),
            "Publication uncertain · preserve {} and {} and reopen for recovery before saving.",
            project.display(),
            path.display()
        );
        let parent = installed_parent.context("Missing staged manifest")?;
        self.saves.forget(id);
        self.saved = saved;
        update(&mut self.state.manifest);
        for h in self.undo.iter_mut().chain(&mut self.redo) {
            update(&mut h.state.manifest)
        }
        self.dirty
            .retain(|d| *d != self.state.manifest.id && !ids.contains(d));
        self.revision = self.revision.next();
        Ok(Some(Publication { parent, stamp }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        pub(super) static FAIL_AFTER_REPLACE:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};
    }

    #[test]
    fn sync_failure_after_publication_reports_both_paths_for_recovery() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let project = tmp.path().join("Demo.edaproj");
        let mut e = Engine::new(crate::fixture::power_io());
        project_io::save_all(&project, e.snapshot())?;
        let pcb = e.snapshot().pcb.id;
        let old = crate::vcs::fingerprint(&project, e.saved_snapshot())?;
        FAIL_AFTER_REPLACE.set(true);
        let err = e
            .save_document_as(&project, pcb, "New")
            .unwrap_err()
            .to_string();
        FAIL_AFTER_REPLACE.set(false);
        assert!(
            err.contains("Demo.edaproj") && err.contains("New.cfpcb") && err.contains("reopen")
        );
        assert_ne!(crate::vcs::fingerprint(&project, e.saved_snapshot())?, old);
        assert!(
            project_io::load_project(&project)?
                .manifest
                .documents
                .iter()
                .any(|d| d.id == pcb && d.path == "New.cfpcb")
        );
        Ok(())
    }

    #[test]
    fn copy_pending_members_preserves_undo_dirty_and_unnamed_resources() -> Result<()> {
        use crate::publishing::{Book, Drawing};
        let tmp = tempfile::tempdir()?;
        let project = tmp.path().join("D.edaproj");
        let mut e = Engine::new(crate::fixture::project_only("D"));
        project_io::save_all(&project, e.snapshot())?;
        let manifest = fs::read(&project)?;
        for kind in [
            DocumentKind::Pcb,
            DocumentKind::Schematic,
            DocumentKind::OutputJob,
        ] {
            e.add_document(&project, kind, None, None)?;
        }
        let book = Book {
            documents: vec![Drawing::new(e.snapshot(), "Draft")],
            ..Default::default()
        };
        e.execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(book),
            },
        )?;
        let original = e.snapshot().clone();
        let dirty = e.dirty_documents().clone();
        let pending = e.pending().clone();
        let undo = e.undo_tip();
        let revision = e.revision();
        for doc in &original.manifest.documents {
            let source = tmp.path().join(&doc.path);
            fs::write(&source, b"unrelated")?;
            let path = tmp.path().join(format!("copy-{}", doc.path));
            e.publish_snapshot(&project, doc.id, &path, true, |_, _| Ok(()), || Ok(()))?;
            assert_eq!(native::identity(doc.kind, &path)?, doc.id);
            assert_eq!(fs::read(&source)?, b"unrelated");
            assert_eq!(fs::read(&project)?, manifest);
            assert_eq!(e.snapshot(), &original);
            assert_eq!(e.pending(), &pending);
            assert_eq!(e.dirty_documents(), &dirty);
            assert_eq!(e.undo_tip(), undo);
            assert_eq!(e.revision(), revision);
        }
        Ok(())
    }

    #[test]
    fn checks_all_reviewed_identities_at_commit_and_never_deletes_a_competitor() -> Result<()> {
        for failure in [
            "competing",
            "replaced",
            "source",
            "manifest",
            "history",
            "lock",
        ] {
            let tmp = tempfile::tempdir()?;
            let root = tmp.path();
            let project = root.join("Demo.edaproj");
            let mut e = Engine::new(crate::fixture::power_io());
            project_io::save_all(&project, e.snapshot())?;
            let old = fs::read(&project)?;
            let original = e.snapshot().clone();
            let rev = e.revision();
            let d = &original.manifest.documents[0];
            let source = root.join(&d.path);
            let dest = root.join(format!("new-{}", d.path));
            let err = e.publish_snapshot(
                &project,
                d.id,
                &dest,
                false,
                |path, _| {
                    match failure {
                        "competing" => fs::write(path, b"another creator")?,
                        "history" => fs::write(root.join(".eda/history"), b"blocked")?,
                        "lock" => bail!("lock failure"),
                        _ => (),
                    }
                    Ok(())
                },
                || {
                    if dest.exists() {
                        match failure {
                            "replaced" => {
                                fs::remove_file(&dest)?;
                                fs::write(&dest, b"another writer")?;
                            }
                            "source" => fs::write(&source, b"external")?,
                            "manifest" => fs::write(&project, b"external")?,
                            _ => (),
                        }
                    }
                    Ok(())
                },
            );
            assert!(err.is_err(), "{failure}");
            assert_eq!(e.revision(), rev);
            assert_eq!(e.snapshot(), &original);
            if failure == "manifest" {
                assert_eq!(fs::read(&project)?, b"external");
                assert!(journal::pending(&project));
                fs::write(&project, &old)?;
                journal::recover(&project, |_| Ok(()))?;
            }
            assert_eq!(fs::read(&project)?, old);
            match failure {
                "competing" => assert_eq!(fs::read(&dest)?, b"another creator"),
                "replaced" => assert_eq!(fs::read(&dest)?, b"another writer"),
                _ => assert!(!dest.exists(), "{failure}"),
            }
        }
        Ok(())
    }
}
