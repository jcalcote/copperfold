//! Missing documents stay reserved. A plan owns immutable inputs and publishes
//! only after the whole proposed project has passed the normal decoder.
mod changes;
use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::commands::{attachments, rename};
use eda_format::{history, manifest, project_io, recovery};
use eda_model::{DocumentKind, ProjectState};
use same_file::Handle;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

// A retained descriptor prevents inode reuse. Require a high resolution change
// time as well as the ordinary modification time. Where the filesystem cannot
// supply that signal, compare the content digest on each guarded request.
#[derive(PartialEq, Eq)]
struct Generation {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(unix)]
    modified: (i64, i64),
    #[cfg(unix)]
    size: u64,
}
#[cfg(unix)]
fn generation(meta: &fs::Metadata) -> Option<Generation> {
    use std::os::unix::fs::MetadataExt;
    (meta.is_file() && meta.nlink() == 1 && meta.ctime_nsec() % 1_000_000 != 0).then(|| {
        Generation {
            device: meta.dev(),
            inode: meta.ino(),
            size: meta.len(),
            changed: (meta.ctime(), meta.ctime_nsec()),
            modified: (meta.mtime(), meta.mtime_nsec()),
        }
    })
}
#[cfg(not(unix))]
fn generation(_: &fs::Metadata) -> Option<Generation> {
    None
}

#[derive(Default)]
pub(super) struct Baseline {
    generations: BTreeMap<String, Generation>,
    manifest_hash: String,
    hashes: BTreeMap<String, String>,
    lost: BTreeSet<String>,
    attachments: BTreeMap<String, Option<Arc<Handle>>>,
    missing_attachments: BTreeSet<String>,
}
impl Baseline {
    pub(super) fn reviewed(&self, path: &Path) -> BTreeMap<PathBuf, String> {
        let mut map = BTreeMap::from([(path.to_owned(), self.manifest_hash.clone())]);
        map.extend(
            self.hashes
                .iter()
                .map(|(name, h)| (path.with_file_name(name), h.clone())),
        );
        map
    }

    // Build the project fingerprint and all member hashes from the same
    // bytes. A second pass is a check against this stamp, never its source.
    pub(super) fn read(path: &Path, state: &ProjectState) -> Result<(Self, String)> {
        use sha2::{Digest, Sha256};
        let mut stamp = Sha256::new();
        let mut b = Self::default();
        for name in vcs::files(state, path)? {
            let p = path.with_file_name(&name);
            let before = p.symlink_metadata().ok().as_ref().and_then(generation);
            stamp.update(name.as_bytes());
            stamp.update([0]);
            let bytes = match fs::read(&p) {
                Ok(bytes) => bytes,
                Err(e) if p != path && e.kind() == io::ErrorKind::NotFound => {
                    stamp.update([0]);
                    b.lost.insert(name);
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            stamp.update([1]);
            stamp.update(&bytes);
            if p == path {
                b.manifest_hash = recovery::digest(&bytes);
                continue;
            }
            if let Some(stamp) = before
                && p.symlink_metadata()
                    .ok()
                    .as_ref()
                    .and_then(generation)
                    .as_ref()
                    == Some(&stamp)
            {
                b.generations.insert(name.clone(), stamp);
            }
            b.hashes.insert(name, recovery::digest(&bytes));
        }
        for name in state.manifest.attachments.values() {
            let p = path.with_file_name(name);
            b.attachments
                .insert(name.clone(), Handle::from_path(&p).ok().map(Arc::new));
            if absent(&p) {
                b.missing_attachments.insert(name.clone());
            }
        }
        Ok((b, format!("{:x}", stamp.finalize())))
    }
}

fn absent(path: &Path) -> bool {
    matches!(path.symlink_metadata(),Err(e) if e.kind()==io::ErrorKind::NotFound)
        && recovery::safe(path).is_ok()
}

fn repair_path(project: &Path, name: &str) -> Result<()> {
    let mut p = project.parent().context("Missing folder")?.to_owned();
    for part in name.split('/') {
        ensure!(
            rename::valid_stem(part) && !attachments::reserved(part),
            "Protected or invalid path · {name}"
        );
        if p.try_exists()? {
            for item in fs::read_dir(&p)? {
                let leaf = item?.file_name();
                ensure!(
                    leaf == part
                        || attachments::key(&leaf.to_string_lossy()) != attachments::key(part),
                    "Name conflicts with {} · {name}",
                    leaf.to_string_lossy()
                );
            }
        }
        p.push(part);
        recovery::safe(&p)?;
    }
    attachments::check_claims(&p, Some(project))?;
    Ok(())
}

impl Disk {
    pub(super) fn update_baseline(&self, mut next: Baseline) {
        let mut previous = self.missing.lock().unwrap();
        for name in &previous.missing_attachments {
            if next.attachments.contains_key(name) {
                next.missing_attachments.insert(name.clone());
            }
        }
        *previous = next;
    }
    // Poll only metadata for the tree. Authoritative operations recheck bytes.
    pub(super) fn incomplete(&self, path: &Path, saved: &ProjectState) -> bool {
        self.incomplete_for(path, saved, None)
    }
    pub(super) fn incomplete_for(
        &self,
        path: &Path,
        saved: &ProjectState,
        generating: Option<eda_model::Id>,
    ) -> bool {
        let mut baseline = self.missing.lock().unwrap();
        for d in &saved.manifest.documents {
            if absent(&path.with_file_name(&d.path)) {
                baseline.lost.insert(d.path.clone());
            }
        }
        baseline.lost.iter().any(|name| {
            !saved.manifest.documents.iter().any(|d| {
                d.path == *name
                    && (saved.unavailable_jobs.contains_key(&d.id)
                        || d.kind == DocumentKind::OutputJob
                            && generating.is_some_and(|id| id != d.id))
            })
        })
    }
    pub(super) fn check_sources(&self, path: &Path, saved: &ProjectState) -> Result<()> {
        let members = self.members.lock().unwrap();
        let baseline = self.missing.lock().unwrap();
        for d in &saved.manifest.documents {
            let p = path.with_file_name(&d.path);
            if absent(&p) {
                continue;
            }
            let meta = attachments::ordinary(&p)
                .with_context(|| format!("Unsafe or inaccessible document · {}", p.display()))?;
            let current = members
                .iter()
                .find(|m| m.path == p)
                .context("Missing member reservation")?;
            let same = current.identity.as_deref() == Some(&Handle::from_path(&p)?);
            if same
                && let Some(stamp) = generation(&meta)
                && baseline.generations.get(&d.path) == Some(&stamp)
            {
                continue;
            }
            let bytes = fs::read(&p).with_context(|| format!("Cannot read {}", p.display()))?;
            if baseline.hashes.get(&d.path) != Some(&recovery::digest(&bytes)) {
                recovery::timeline::checked_revision(&p, d.id, &bytes)
                    .and_then(|_| crate::local_history::validate_payload(&p, &bytes))
                    .with_context(|| {
                        format!("Corrupt or unsupported document · {}", p.display())
                    })?;
                anyhow::bail!(
                    "Changed document · {}. Reload or review replacement.",
                    p.display()
                );
            }
            ensure!(
                same,
                "Replaced document · {}. Reload or review replacement.",
                p.display()
            );
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Input {
    path: PathBuf,
    file: Arc<Handle>,
    parent: Arc<Handle>,
    bytes: Vec<u8>,
}
impl Input {
    fn read(path: &Path) -> Result<Self> {
        recovery::safe(path)?;
        attachments::ordinary(path)?;
        let file = Handle::from_path(path)?;
        let parent = Handle::from_path(path.parent().context("Missing folder")?)?;
        let bytes = fs::read(path)?;
        ensure!(file == Handle::from_path(path)?, "File changed");
        Ok(Self {
            path: path.into(),
            file: file.into(),
            parent: parent.into(),
            bytes,
        })
    }
    fn verify(&self) -> Result<()> {
        ensure!(
            *self == Self::read(&self.path)?,
            "Changed file or folder · {}",
            self.path.display()
        );
        Ok(())
    }
}
#[derive(Clone)]
enum Action {
    Remove,
    File(Input),
    Relink(Input, String),
    Git(vcs::MissingVersion),
}
#[derive(Clone)]
pub struct Choice {
    project: PathBuf,
    pub name: String,
    action: Action,
    pub summary: String,
    ancestor: PathBuf,
    parent: Arc<Handle>,
}
impl Choice {
    fn new(project: &Path, name: &str, action: Action, summary: String) -> Result<Self> {
        recovery::safe(project)?;
        let project = project.canonicalize()?;
        let p = project.with_file_name(name);
        recovery::safe(&p)?;
        let mut dir = p.parent().context("Missing directory")?;
        while !dir.try_exists()? {
            dir = dir.parent().context("Missing root")?;
        }
        let mut summary = summary;
        if dir != p.parent().unwrap() && !matches!(action, Action::Remove) {
            summary.push_str(&format!(
                " · recreate folders under {} through {}",
                dir.display(),
                p.parent().unwrap().display()
            ));
        }
        Ok(Self {
            project,
            name: name.into(),
            action,
            summary,
            ancestor: dir.into(),
            parent: Handle::from_path(dir)?.into(),
        })
    }
    pub fn remove(project: &Path, name: &str) -> Result<Self> {
        Self::new(
            project,
            name,
            Action::Remove,
            "Remove link from manifest · keep disk files".into(),
        )
    }
    pub fn file(project: &Path, name: &str, source: &Path) -> Result<Self> {
        recovery::safe(project)?;
        recovery::safe(source)?;
        let project_path = project.canonicalize()?;
        let reviewed = attachments::Addition::review(&project_path, source.into())?;
        let source = reviewed.source.as_path();
        let input = Input::read(source)?;
        let path = project_path.with_file_name(name);
        ensure!(
            eda_format::native::same_type(&path, source),
            "Choose a file of the same type"
        );
        let verb = if path == source {
            "Adopt existing file"
        } else {
            "Copy to registered path from"
        };
        let summary = format!(
            "{verb} {} · {}",
            source.display(),
            recovery::digest(&input.bytes)
        );
        Self::new(project, name, Action::File(input), summary)
    }
    pub fn update(project: &Path, name: &str, source: &Path) -> Result<Self> {
        let mut c = Self::file(project, name, source)?;
        let project = c.project.as_path();
        let Action::File(input) = &c.action else {
            unreachable!()
        };
        let source = input.path.as_path();
        if let Ok(tail) = source.strip_prefix(project.parent().unwrap())
            && source != project.with_file_name(name)
        {
            let next = tail.to_str().context("Invalid name")?.replace('\\', "/");
            ensure!(
                next.split('/')
                    .all(|s| rename::valid_stem(s) && !attachments::reserved(s)),
                "Protected or invalid member path"
            );
            attachments::check_claims(source, Some(project))?;
            c.summary = format!(
                "Change manifest path to {next} · keep identity. Archives in the former folder remain there · {}",
                recovery::digest(&fs::read(source)?)
            );
            c.action = Action::Relink(Input::read(source)?, next);
        }
        Ok(c)
    }
    pub fn git(project: &Path, name: &str) -> Result<Self> {
        let v = vcs::Repo::new(project).missing_version(name)?;
        let source = if v.committed == v.staged {
            "HEAD (matches index)"
        } else {
            "Index differs from HEAD · restore staged version"
        };
        let summary = format!(
            "{source} · HEAD {} · committed {} · index {} · keep staging",
            v.head, v.committed, v.staged
        );
        Self::new(project, name, Action::Git(v), summary)
    }
    fn verify(&self) -> Result<()> {
        ensure!(
            Handle::from_path(&self.ancestor)? == *self.parent,
            "Folder changed"
        );
        match &self.action {
            Action::Git(v) => ensure!(
                vcs::Repo::new(&self.project).missing_version(&self.name)? == *v,
                "HEAD or index changed. Review again."
            ),
            Action::File(f) | Action::Relink(f, _) => f.verify()?,
            Action::Remove => (),
        }
        Ok(())
    }
}

pub struct Plan {
    rev: ProjectRevision,
    project: Input,
    inputs: Vec<Input>,
    choices: Vec<Choice>,
    writes: BTreeMap<PathBuf, Vec<u8>>,
    pub notes: Vec<String>,
    next: ProjectState,
    membership: bool,
}
impl Host {
    /// A member can disappear and return between two UI polls. Only
    /// explicit Add Existing should treat an external replacement as repair.
    pub fn replacement_name(&self, source: &Path) -> Option<String> {
        recovery::safe(source).ok()?;
        let normalized = crate::lease::normalized(source);
        let source = normalized.as_path();
        let engine = self.engine.lock().unwrap();
        let path = &self.record.manifest_path;
        let manifest = &engine.saved_snapshot().manifest;
        let members = self.disk.members.lock().unwrap();
        let mut baseline = self.disk.missing.lock().unwrap();
        if let Some(name) = manifest
            .attachments
            .values()
            .find(|n| path.with_file_name(n) == source)
        {
            if baseline.attachments.get(name).and_then(Option::as_deref)
                != Handle::from_path(source).ok().as_ref()
            {
                baseline.missing_attachments.insert(name.clone());
            }
            return baseline
                .missing_attachments
                .contains(name)
                .then(|| name.clone());
        }
        let d = manifest
            .documents
            .iter()
            .find(|d| path.with_file_name(&d.path) == source)?;
        if members
            .iter()
            .find(|l| l.path == source)
            .is_some_and(|m| m.identity.as_deref() != Handle::from_path(source).ok().as_ref())
            || fs::read(source)
                .is_ok_and(|bytes| baseline.hashes.get(&d.path) != Some(&recovery::digest(&bytes)))
        {
            baseline.lost.insert(d.path.clone());
        }
        baseline.lost.contains(&d.path).then(|| d.path.clone())
    }
    pub fn missing_files(&self) -> BTreeSet<String> {
        let engine = self.engine.lock().unwrap();
        let path = &self.record.manifest_path;
        let saved = engine.saved_snapshot();
        if self.disk.interrupted.lock().unwrap().is_some() {
            return BTreeSet::new();
        }
        self.disk.incomplete(path, saved);
        let mut b = self.disk.missing.lock().unwrap();
        for name in saved.manifest.attachments.values() {
            if absent(&path.with_file_name(name)) {
                b.missing_attachments.insert(name.clone());
            }
        }
        b.lost
            .union(&b.missing_attachments)
            .cloned()
            .chain(
                saved
                    .manifest
                    .documents
                    .iter()
                    .filter(|d| saved.unavailable_jobs.contains_key(&d.id))
                    .map(|d| d.path.clone()),
            )
            .collect()
    }
    pub fn source_issue(&self) -> Option<String> {
        let engine = self.engine.lock().unwrap();
        if self.disk.interrupted.lock().unwrap().is_some() {
            return None;
        }
        self.disk
            .check_sources(&self.record.manifest_path, engine.saved_snapshot())
            .err()
            .map(|e| format!("{e:#}"))
    }
    fn repair_guard(&self, rev: ProjectRevision, engine: &eda_engine::Engine) -> Result<()> {
        ensure!(
            self.accepting.load(Ordering::Acquire) && engine.revision() == rev,
            "Project changed. Review again."
        );
        self.owner.lock().unwrap().verify()?;
        let path = &self.record.manifest_path;
        self.disk
            .review_intent(path, &[])
            .map_err(anyhow::Error::msg)?;
        ensure!(
            !attachments::pending(path) && project_io::inspect_save_intent(path)?.is_none(),
            "Recover interrupted save first"
        );
        Ok(())
    }
    pub fn review_missing(&self, rev: ProjectRevision, choices: Vec<Choice>) -> Result<Plan> {
        let engine = self.engine.lock().unwrap();
        self.repair_guard(rev, &engine)?;
        let path = &self.record.manifest_path;
        let project = Input::read(path)?;
        ensure!(
            self.disk.manifest.lock().unwrap().as_ref() == Some(&*project.file),
            "Manifest replaced"
        );
        let saved = engine.saved_snapshot();
        let mut m = manifest::parse_project(std::str::from_utf8(&project.bytes)?)?;

        let original = m.clone();
        self.disk.incomplete(path, saved);
        let members = self.disk.members.lock().unwrap();
        let baseline = self.disk.missing.lock().unwrap();
        ensure!(
            baseline.manifest_hash == recovery::digest(&project.bytes),
            "Manifest changed"
        );
        let mut files = BTreeMap::new();
        let mut inputs = vec![];
        let mut writes = BTreeMap::new();
        let mut notes = vec![];
        let mut names = BTreeSet::new();
        for c in &choices {
            let name = &c.name;
            ensure!(
                c.project == *path && names.insert(name),
                "Wrong owner or duplicate choice"
            );
            let doc = m.documents.iter().find(|d| d.path == *name);
            ensure!(
                doc.is_some() || m.attachments.values().any(|p| p == name),
                "Not a member"
            );
            let dest = path.with_file_name(name);
            repair_path(path, name)?;
            if doc.is_some() {
                ensure!(
                    baseline.lost.contains(name)
                        || doc.is_some_and(|d| saved.unavailable_jobs.contains_key(&d.id)),
                    "Not missing"
                );
            } else {
                ensure!(
                    baseline.missing_attachments.contains(name) || absent(&dest),
                    "Attachment was not missing"
                );
            }
            c.verify()?;
            let bytes = match &c.action {
                Action::Remove => {
                    ensure!(
                        !dest.try_exists()?,
                        "File returned. Review replacement first."
                    );
                    if let Some(d) = doc {
                        ensure!(
                            !matches!(
                                d.kind,
                                DocumentKind::SymbolLibrary | DocumentKind::FootprintLibrary
                            ),
                            "Restore the project library pair"
                        );
                        if d.kind == DocumentKind::Schematic {
                            ensure!(
                                saved.schematic.sheets.iter().all(|s| s.symbols.is_empty())
                                    && m.automatic_root() != Some(d.id),
                                "Restore required sheet first"
                            );
                        }
                        ensure!(
                            m.job_ids().count() < 2 || m.primary_job() != Some(d.id),
                            "Cannot remove the primary job first"
                        );
                        m.documents.retain(|d| d.path != *name);
                    } else {
                        m.attachments.retain(|_, p| p != name);
                    }
                    notes.push(format!("Remove {name} · dependent documents will be validated. Reload clears saved undo history."));
                    continue;
                }
                Action::Relink(f, next) => {
                    repair_path(path, next)?;
                    if dest.try_exists()? {
                        let old = Input::read(&dest)?;
                        ensure!(
                            doc.is_some_and(|d| saved.unavailable_jobs.contains_key(&d.id))
                                && baseline.hashes.get(name) == Some(&recovery::digest(&old.bytes)),
                            "Original file returned"
                        );
                        inputs.push(old);
                    }
                    ensure!(
                        !m.documents
                            .iter()
                            .map(|d| &d.path)
                            .chain(m.attachments.values())
                            .any(|p| attachments::key(p) == attachments::key(next)),
                        "Duplicate path"
                    );
                    if doc.is_some() {
                        engine.check_rename_dependencies(name, next)?;
                        m.documents
                            .iter_mut()
                            .find(|d| d.path == *name)
                            .unwrap()
                            .path = next.clone();
                    } else {
                        *m.attachments.values_mut().find(|d| **d == *name).unwrap() = next.clone();
                    }
                    files.insert(next.clone(), f.bytes.clone());
                    inputs.push(f.clone());
                    continue;
                }
                Action::File(f) if f.path == dest => {
                    attachments::check_claims(&dest, Some(path))?;
                    inputs.push(f.clone());
                    files.insert(name.clone(), f.bytes.clone());
                    continue;
                }
                Action::File(f) => f.bytes.clone(),
                Action::Git(v) => v.bytes.clone(),
            };
            ensure!(
                !dest.try_exists()?,
                "File returned · use Add Existing to Project"
            );

            files.insert(name.clone(), bytes.clone());
            writes.insert(dest, bytes);
        }
        ensure!(!choices.is_empty(), "Choose a repair first");
        for d in &m.documents {
            if !files.contains_key(&d.path) {
                ensure!(
                    !baseline.lost.contains(&d.path),
                    "Choose a repair for {}",
                    d.path
                );
                let source = Input::read(&path.with_file_name(&d.path))?;
                ensure!(members.iter().any(|m|m.path==source.path&&m.identity.as_ref()==Some(&source.file)),"Replaced member · {}",d.path);
                ensure!(
                    baseline.hashes.get(&d.path) == Some(&recovery::digest(&source.bytes)),
                    "Changed member · {}",
                    d.path
                );
                files.insert(d.path.clone(), source.bytes.clone());
                inputs.push(source);
            }
            notes.push(format!("{:?} · {} · {}", d.kind, d.path, d.id));
        }
        let membership = m != original;
        if membership {
            m.addition_order = original.project_order();
            m.update_membership();
            m.sync_display_order();
            m.revision = m.revision.checked_add(1).context("Revision exhausted")?;
            manifest::write_project(&m)?;
        }
        let next = project_io::recovery_snapshot(m, &files)?;
        // Replacing one conflicting job can bring a second file back into
        // service. Check and disclose every reactivated owner in the plan.
        for d in original.documents.iter().filter(|d| {
            d.kind == DocumentKind::OutputJob
                && (saved.unavailable_jobs.contains_key(&d.id)
                    || choices.iter().any(|choice| choice.name == d.path))
        }) {
            let Some(job) = next.job(d.id) else { continue };
            eda_engine::outputs::validate_file(&next, d.id)?;
            let target = next
                .manifest
                .documents
                .iter()
                .find(|n| n.id == d.id)
                .unwrap();
            let dir = history::member_dir(path.parent().unwrap(), &original, d.id)?;
            let mut floor = saved
                .job(d.id)
                .map_or(0, |j| j.revision)
                .max(original.job_revision_floor(d.id));
            for prior in history::retained_in(&dir)? {
                recovery::safe(&prior)?;
                if let Ok(old) = manifest::parse_output_job(&fs::read_to_string(&prior)?)
                    && old.id == d.id
                {
                    floor = floor.max(old.revision.saturating_add(1));
                }
            }
            ensure!(
                job.revision >= floor,
                "Stale output job revision {}. Locate revision {floor} or later",
                job.revision
            );
            notes.push(format!(
                "Confirm Output Job · {} · {} · revision {} · minimum known revision {floor}",
                target.path, job.name, job.revision
            ));
        }
        for (job, title) in eda_engine::release::jobs(&next) {
            for p in job.copies {
                ensure!(
                    !choices
                        .iter()
                        .any(|c| matches!(c.action, Action::Remove | Action::Relink(..))
                            && attachments::key(&c.name) == attachments::key(&p)),
                    "{title} needs {p}"
                );
            }
        }
        changes::describe(saved, &next, &baseline, &choices, &mut notes);
        notes.extend(attachments::check_repaired(saved, &next)?);
        eda_model::requirements::native(&next).map_err(anyhow::Error::msg)?;
        if !engine.dirty_documents().is_empty() {
            ensure!(
                !membership
                    && original
                        .documents
                        .iter()
                        .all(|d| files
                            .get(&d.path)
                            .is_some_and(|bytes| baseline.hashes.get(&d.path)
                                == Some(&recovery::digest(bytes)))),
                "Restore the original files first to preserve unsaved work"
            );
            project_io::validate_project(engine.snapshot())?;
            notes.push("Keep unsaved work and undo history".into());
        }
        Ok(Plan {
            membership,
            rev,
            project,
            choices,
            inputs,
            writes,
            next,
            notes,
        })
    }
}

impl Host {
    pub fn apply_missing(&self, plan: &Plan) -> Result<()> {
        let mut engine = self.engine.lock().unwrap();
        let path = &self.record.manifest_path;
        let root = path.parent().unwrap();
        ensure!(*path == plan.project.path, "Wrong project");
        let mut published = Vec::<Input>::new();
        let verify = |done: &[Input]| -> Result<()> {
            self.repair_guard(plan.rev, &engine)?;
            plan.project.verify()?;
            for f in plan.inputs.iter().chain(done) {
                f.verify()?;
            }
            for c in &plan.choices {
                c.verify()?;
                repair_path(path, &c.name)?;
                if let Action::Relink(_, next) = &c.action {
                    repair_path(path, next)?;
                }
                let p = path.with_file_name(&c.name);
                recovery::safe(&p)?;
                if !done.iter().chain(&plan.inputs).any(|f| f.path == p) {
                    ensure!(!p.try_exists()?, "Returned file · {}", p.display());
                }
            }
            Ok(())
        };
        verify(&published)?;
        let mut leases = vec![];
        for c in &plan.choices {
            let p = path.with_file_name(&c.name);
            if engine
                .saved_snapshot()
                .manifest
                .attachments
                .values()
                .any(|s| s == &c.name)
            {
                leases.push(crate::lease::Lease::acquire(&p, true)?);
            }
            if let Action::File(f) | Action::Relink(f, _) = &c.action
                && f.path != p
            {
                leases.push(crate::lease::Lease::member(&f.path)?);
            }
            if plan.writes.contains_key(&p) && c.ancestor != p.parent().unwrap() {
                let first = p
                    .strip_prefix(&c.ancestor)?
                    .components()
                    .next()
                    .context("Missing folder")?;
                ensure!(
                    !c.ancestor.join(first).try_exists()?,
                    "Folder changed. Review again."
                );
            }
        }
        // No destructive changes to members. An interruption leaves only full,
        // reviewed files in their original locations. Reopen to discover the
        // remainder. The optional membership exclusion is committed last.
        let mut dirs = BTreeMap::new();
        for (dest, bytes) in &plan.writes {
            let c = plan
                .choices
                .iter()
                .find(|c| path.with_file_name(&c.name) == *dest)
                .unwrap();
            let mut parent = c.ancestor.clone();
            for part in dest.parent().unwrap().strip_prefix(&parent)?.components() {
                verify(&published)?;
                parent.push(part);
                if let Some(id) = dirs.get(&parent) {
                    ensure!(*id == Handle::from_path(&parent)?, "Folder replaced");
                } else {
                    fs::create_dir(&parent)?;
                    dirs.insert(parent.clone(), Handle::from_path(&parent)?);
                    rename::sync(&parent)?;
                }
            }
            verify(&published)?;
            let id = attachments::restore_missing(dest, bytes, || {
                verify(&published)?;
                for (dir, id) in &dirs {
                    ensure!(Handle::from_path(dir)? == *id, "Folder changed");
                }
                Ok(())
            })?;
            let item = Input::read(dest)?;
            ensure!(
                item.bytes == *bytes && *item.file == id,
                "Changed publication"
            );
            published.push(item);
        }
        verify(&published)?;
        let saved = engine.saved_snapshot();
        let reservations = crate::owner::reserve_members(path, &plan.next.manifest)?;
        if plan.membership {
            let dir = history::member_dir(root, &saved.manifest, saved.manifest.id)?;
            let bytes = manifest::write_project(&plan.next.manifest)?;
            history::save_checked(
                path,
                &dir,
                saved.manifest.revision,
                bytes.as_bytes(),
                |_| Ok(()),
                || verify(&published).map_err(|e| eda_format::FormatError::Invalid(e.to_string())),
            )?;
        }
        ensure!(
            project_io::load_project(path)? == plan.next,
            "Project changed after repair. Reopen to inspect."
        );
        if engine.dirty_documents().is_empty() {
            engine.reopen_project(plan.next.clone());
        }
        self.disk.published(path, &engine);
        {
            let mut baseline = self.disk.missing.lock().unwrap();
            for choice in &plan.choices {
                baseline.missing_attachments.remove(&choice.name);
            }
        }
        drop(reservations);
        ensure!(
            self.disk.current(path, engine.saved_snapshot()),
            "Repair published. Reopen to verify owners."
        );
        Ok(())
    }
}

impl Host {
    /// Revert existing, saved working bytes only. Never run checkout/reset,
    /// which could modify the index or another project in the same worktree.
    pub fn revert_working(&self, rev: ProjectRevision, c: &Choice) -> Result<()> {
        let mut engine = self.engine.lock().unwrap();
        let path = &self.record.manifest_path;
        ensure!(
            *path == c.project && engine.dirty_documents().is_empty(),
            "Save pending work first"
        );
        let saved = engine.saved_snapshot();
        let doc = saved
            .manifest
            .documents
            .iter()
            .find(|d| d.path == c.name)
            .context("Not a native document")?;
        let dest = path.with_file_name(&c.name);
        let Action::Git(v) = &c.action else {
            anyhow::bail!("Select a Git revision")
        };
        let check = || -> Result<()> {
            self.repair_guard(rev, &engine)?;
            ensure!(
                self.disk.current(path, saved),
                "Working files changed. Reopen first."
            );
            attachments::ordinary(&dest)?;
            attachments::check_claims(&dest, Some(path))?;
            c.verify()
        };
        check()?;
        let next = project_io::preview_member(path, Some((doc.id, &v.bytes)))?;
        attachments::check_repaired(saved, &next)?;
        eda_model::requirements::native(&next).map_err(anyhow::Error::msg)?;
        let dir = history::member_dir(path.parent().unwrap(), &saved.manifest, doc.id)?;
        let revision =
            project_io::prior_revision(&dest, Some(doc.kind))?.context("Missing document")?;
        history::save_checked(
            &dest,
            &dir,
            revision,
            &v.bytes,
            |_| Ok(()),
            || check().map_err(|e| eda_format::FormatError::Invalid(e.to_string())),
        )?;
        ensure!(
            project_io::load_project(path)? == next,
            "Project changed. Reopen for inspection."
        );
        engine.reopen_project(next);
        self.disk.published(path, &engine);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::Client;
    use eda_model::Id;
    #[test]
    fn missing_batch_revalidates_and_keeps_owner() -> Result<()> {
        let initial = eda_engine::fixture::power_io();
        let dir = std::env::temp_dir().join(format!("missing-{}", Id::new_v4()));
        let p = dir.join("board.edaproj");
        project_io::save_all(&p, &initial)?;
        let saved = project_io::load_project(&p)?;
        let names = saved
            .manifest
            .documents
            .iter()
            .filter(|d| {
                matches!(
                    d.kind,
                    DocumentKind::Schematic
                        | DocumentKind::SymbolLibrary
                        | DocumentKind::FootprintLibrary
                )
            })
            .map(|d| d.path.clone())
            .collect::<Vec<_>>();
        let owner = Host::start(&p, SessionMode::Visible)?;
        let client = Client::attach_as(&p, eda_engine::undo::Origin::Mcp)?;
        let mut choices = vec![];
        fs::create_dir(dir.join("copies"))?;
        for n in &names {
            let copy = dir.join("copies").join(n);
            fs::rename(dir.join(n), &copy)?;
            choices.push(Choice::file(&p, n, &copy)?);
        }
        ensure!(
            client.request(Operation::ErcRun)?.error_message.is_some(),
            "unfenced"
        );
        drop(owner);
        let owner = Host::prepare_repairable(&p)?;
        owner.activate();
        assert!(Host::prepare_repairable(&p).is_err());
        let rev = owner.engine.lock().unwrap().revision();
        assert_eq!(owner.missing_files().len(), names.len());
        assert!(owner.review_missing(rev, choices[1..].to_vec()).is_err());
        let plan = owner.review_missing(rev, choices.clone())?;
        let last = dir.join("copies").join(names.last().unwrap());
        let bytes = fs::read(&last)?;
        fs::write(&last, b"wrong")?;
        assert!(owner.apply_missing(&plan).is_err());
        assert!(names.iter().all(|n| !dir.join(n).exists()));
        fs::write(last, bytes)?;
        owner.apply_missing(&owner.review_missing(rev, choices)?)?;
        assert!(owner.missing_files().is_empty());
        assert_eq!(project_io::load_project(&p)?, saved);
        drop(owner);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn missing_relink_and_dirty_retry() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("missing-{}", Id::new_v4()));
        let p = dir.join("board.edaproj");
        project_io::save_all(&p, &eda_engine::fixture::power_io())?;
        let saved = project_io::load_project(&p)?;
        let name = &saved
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == DocumentKind::Pcb)
            .unwrap()
            .path;
        let copy = dir.join("Moved.edapcb");
        fs::rename(dir.join(name), &copy)?;
        let h = Host::prepare_repairable(&p)?;
        h.activate();
        let rev = h.engine.lock().unwrap().revision();
        h.apply_missing(&h.review_missing(rev, vec![Choice::update(&p, name, &copy)?])?)?;
        let after = project_io::load_project(&p)?;
        assert_eq!(saved.pcb, after.pcb);
        assert!(
            after
                .manifest
                .documents
                .iter()
                .any(|d| d.path == "Moved.edapcb")
        );
        let c = Client::attach_as(&p, eda_engine::undo::Origin::Cli)?;
        let rev = h.engine.lock().unwrap().revision();
        let result = c.execute(
            rev,
            eda_engine::Command::SetProjectParameters {
                parameters: vec![eda_model::parameters::Parameter {
                    name: "Author".into(),
                    value: "Draft".into(),
                }],
            },
        )?;
        assert_eq!(result.error_message, None);

        fs::rename(&copy, dir.join(name))?;
        assert!(c.request(Operation::SaveAll)?.error_message.is_some());
        let choice = Choice::file(&p, "Moved.edapcb", &dir.join(name))?;
        h.apply_missing(&h.review_missing(result.project_revision, vec![choice])?)?;
        assert!(!h.engine.lock().unwrap().dirty_documents().is_empty());
        assert_eq!(c.request(Operation::SaveAll)?.error_message, None);
        assert_ne!(project_io::load_project(&p)?.manifest, after.manifest);
        drop(h);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn missing_git_index_and_head_revalidated() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("missing-{}", Id::new_v4()));
        let p = dir.join("board.edaproj");
        let mut initial = eda_engine::fixture::power_io();
        project_io::save_all(&p, &initial)?;
        let name = initial
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == DocumentKind::Pcb)
            .unwrap()
            .path
            .clone();
        let git = |args: &[&str]| -> Result<Vec<u8>> {
            let out = std::process::Command::new("git")
                .current_dir(&dir)
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()?;
            ensure!(
                out.status.success(),
                "Git failed · {}",
                String::from_utf8_lossy(&out.stderr)
            );
            Ok(out.stdout)
        };
        git(&["init"])?;
        git(&["add", "--", &name])?;
        git(&["commit", "-m", "Initial"])?;
        initial.pcb.revision += 1;
        project_io::save_one(&p, &initial, initial.pcb.id)?;
        let bytes = fs::read(dir.join(&name))?;
        git(&["add", "--", &name])?;
        fs::remove_file(dir.join(&name))?;
        let h = Host::prepare_repairable(&p)?;
        h.activate();
        let rev = h.engine.lock().unwrap().revision();
        let choice = Choice::git(&p, &name)?;
        assert!(choice.summary.contains("differs"));
        let plan = h.review_missing(rev, vec![choice])?;
        git(&["commit", "-m", "Moved"])?;
        assert!(h.apply_missing(&plan).is_err());
        fs::write(dir.join("other.txt"), b"keep")?;
        git(&["add", "other.txt"])?;
        let index = git(&["ls-files", "--stage"])?;
        h.apply_missing(&h.review_missing(rev, vec![Choice::git(&p, &name)?])?)?;
        assert_eq!(fs::read(dir.join(&name))?, bytes);
        assert_eq!(git(&["ls-files", "--stage"])?, index);
        drop(h);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    use crate::ipc::Client;
    use eda_model::Id;
    fn project() -> Result<PathBuf> {
        let root = std::env::temp_dir().join(format!("repair-{}", Id::new_v4()));
        let p = root.join("Fixture.edaproj");
        project_io::save_all(&p, &eda_engine::fixture::power_io())?;
        Ok(p)
    }

    #[test]
    fn immediate_listener_shutdown_releases_owner_for_reopen() -> Result<()> {
        let p = project()?;
        for _ in 0..12 {
            let host = Host::prepare_repairable(&p)?;
            host.activate();
            drop(host);
        }
        fs::remove_dir_all(p.parent().unwrap())?;
        Ok(())
    }

    #[test]
    fn missing_member_never_adopts_same_stem_alias() -> Result<()> {
        let p = project()?;
        let missing = p.with_file_name("power_io.cfpcb");
        let alias = p.with_file_name("power_io.eDaPcB");
        fs::rename(&missing, &alias)?;
        let original = fs::read(&alias)?;
        let manifest = fs::read(&p)?;
        assert!(project_io::load_project(&p).is_err());
        let h = Host::prepare_repairable(&p)?;
        h.activate();
        assert_eq!(
            h.missing_files(),
            BTreeSet::from(["power_io.cfpcb".to_string()])
        );
        drop(h);
        assert!(!missing.exists());
        assert_eq!(fs::read(&alias)?, original);
        assert_eq!(fs::read(&p)?, manifest);
        fs::remove_dir_all(p.parent().unwrap())?;
        Ok(())
    }

    #[test]
    fn missing_library_review_names_same_identity_pin_changes_and_uncertainty() -> Result<()> {
        let p = project()?;
        let mut s = project_io::load_project(&p)?;
        let h = Host::start(&p, SessionMode::Visible)?;
        let c = Client::attach(&p)?;
        let rev = h.engine.lock().unwrap().revision();
        let name = &s
            .manifest
            .documents
            .iter()
            .find(|d| d.id == s.symbols.id)
            .unwrap()
            .path;
        let f = p.with_file_name(name);
        let sym = &mut s.symbols.symbols[0];
        let before = std::mem::replace(&mut sym.pins[0].name, "Opposite".into());
        s.symbols.revision += 1;
        project_io::save_one(&p, &s, s.symbols.id)?;
        assert_eq!(
            c.request(Operation::DrcRun)?.error_code.as_deref(),
            Some("ExternalChange")
        );
        assert_eq!(h.replacement_name(&f).as_ref(), Some(name));
        let choice = Choice::file(&p, name, &f)?;
        let plan = h.review_missing(rev, vec![choice])?;
        assert!(
            plan.notes
                .iter()
                .any(|line| line.contains(&before) && line.contains("Opposite"))
        );
        drop(h);
        let copy = p.with_file_name("copy.edaschlib");
        fs::rename(&f, &copy)?;
        let h = Host::prepare_repairable(&p)?;
        h.activate();
        let rev = h.engine.lock().unwrap().revision();
        let plan = h.review_missing(rev, vec![Choice::file(&p, name, &copy)?])?;
        assert!(
            plan.notes
                .iter()
                .any(|n| n.contains("original unavailable"))
        );
        assert!(plan.notes.iter().any(|n| n.contains("Opposite")));
        drop(h);
        fs::remove_dir_all(p.parent().unwrap())?;
        Ok(())
    }
    #[test]
    fn missing_corruption_and_links_are_not_removable_absences() -> Result<()> {
        let p = project()?;
        let h = Host::start(&p, SessionMode::Visible)?;
        let c = Client::attach(&p)?;
        let f = p.with_file_name("symbols.cfschlib");
        let metadata = f.metadata()?;
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(&f, vec![0; metadata.len() as usize])?;
        fs::File::options()
            .write(true)
            .open(&f)?
            .set_modified(metadata.modified()?)?;
        assert!(
            c.request(Operation::DrcRun)?
                .error_message
                .unwrap()
                .contains("Corrupt")
        );
        assert!(h.missing_files().is_empty());
        #[cfg(unix)]
        {
            fs::remove_file(&f)?;
            std::os::unix::fs::symlink("gone", &f)?;
            assert!(
                c.request(Operation::DrcRun)?
                    .error_message
                    .unwrap()
                    .contains("Unsafe")
            );
            assert!(h.missing_files().is_empty());
        }
        drop(h);
        fs::remove_dir_all(p.parent().unwrap())?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn missing_case_collision_before_and_after_review() -> Result<()> {
        let p = project()?;
        let h = Host::start(&p, SessionMode::Visible)?;
        let rev = h.engine.lock().unwrap().revision();
        let name = "power_io.cfpcb";
        let f = p.with_file_name(name);
        let clash = p.with_file_name("POWER_IO.cfpcb");
        let copy = p.with_file_name("copy.edapcb");
        fs::copy(&f, &copy)?;
        fs::rename(&f, &clash)?;
        let c = Choice::file(&p, name, &copy)?;
        assert!(h.review_missing(rev, vec![c.clone()]).is_err());
        fs::remove_file(&clash)?;
        let plan = h.review_missing(rev, vec![c])?;
        fs::write(&clash, b"foreign")?;
        assert!(h.apply_missing(&plan).is_err());
        assert!(!f.exists());
        assert_eq!(fs::read(clash)?, b"foreign");
        drop(h);
        fs::remove_dir_all(p.parent().unwrap())?;
        Ok(())
    }
}
