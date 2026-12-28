//! Reviewed project membership, file publication and panel order.
use super::*;
use anyhow::{Context, Result, bail, ensure};
use eda_format::{manifest, project_io};
use eda_model::{DocumentKind, Manifest};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    hash::{Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

mod journal;
mod save_as;
pub use save_as::{Publication, check_storage_dependencies, fresh_destination};
pub use save_as::{check_claims, check_destination};
mod native;
pub use journal::{pending, recover};
pub use native::kind;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Addition {
    pub source: PathBuf,
    pub path: String,
    stamp: String,
    #[serde(default)]
    pub owner: Option<PathBuf>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Removal {
    pub id: Id,
    pub path: String,
    stamp: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Change {
    Add(Vec<Addition>),
    Remove { items: Vec<Removal>, delete: bool },
    Move { from: Id, to: Id, after: bool },
}
pub fn key(s: &str) -> String {
    s.nfc().collect::<String>().to_lowercase()
}
/// Compare proposed project members only. Stored references always resolve
/// literally, even when both spellings already exist in an older project.
pub(crate) fn member_conflict(a: &str, b: &str) -> bool {
    key(a) == key(b)
        || eda_format::native::suffix(a)
            .is_some_and(|s| s.accepts(b) && key(s.stem(a)) == key(s.stem(b)))
}
fn native(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        s.to_ascii_lowercase().starts_with("eda") || eda_format::native::suffix(path).is_some()
    })
}
pub fn reserved(part: &str) -> bool {
    let s = key(part);
    s.starts_with('.')
        || s.starts_with("project outputs")
        || s.ends_with(".lock")
        || matches!(
            s.as_str(),
            "history"
                | "outputs"
                | "releases"
                | "output_manifest.json"
                | "release.json"
                | "locks"
                | "__macosx"
                | "cvs"
                | "node_modules"
        )
}
pub fn ordinary(path: &Path) -> Result<fs::Metadata> {
    let parent = path.parent().context("Missing parent")?;
    crate::export::reject_links(parent)?;
    let m = path.symlink_metadata()?;
    ensure!(m.is_file(), "Choose a regular file without symbolic links");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(m.nlink() == 1, "Hard link · choose an independent file");
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(m.file_attributes() & 0x400 == 0, "Reparse point");
        let f = winsafe::File::open(
            path.to_str().context("Invalid path")?,
            winsafe::FileAccess::ExistingReadOnly,
        )?;
        ensure!(
            f.hfile().GetFileInformationByHandle()?.nNumberOfLinks == 1,
            "Hard link"
        );
    }
    Ok(m)
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn inspect(path: &Path) -> Result<(String, Vec<u8>)> {
    let m = ordinary(path)?;
    ensure!(m.len() <= 256 * 1024 * 1024, "Attachment exceeds 256 MiB");
    let file = fs::File::open(path)?;
    let handle = same_file::Handle::from_file(file.try_clone()?)?;
    let mut bytes = vec![];
    file.take(m.len() + 1).read_to_end(&mut bytes)?;
    ensure!(
        m.len() == bytes.len() as u64 && same_file::Handle::from_path(path)? == handle,
        "File changed"
    );
    let mut h = std::collections::hash_map::DefaultHasher::new();
    handle.hash(&mut h);
    Ok((
        format!("{}-{:?}-{}", h.finish(), m.modified()?, digest(&bytes)),
        bytes,
    ))
}
fn file_stamp(path: &Path) -> Result<String> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!("Missing file"),
        _ => Ok(inspect(path)?.0),
    }
}
fn stamp_if_present(path: &Path) -> Result<Option<String>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Ok(Some(file_stamp(path)?)),
    }
}
fn independent(path: &Path, project: &Path) -> Result<bool> {
    let root = project.parent().unwrap();
    let parent = path.parent().context("Choose a file")?;
    crate::export::reject_links(parent)?;
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Choose an absolute source without traversal"
    );
    ensure!(
        !native(path) || kind(path).is_some(),
        "Select a supported native document, not a project or managed resource"
    );
    let mut local = path.starts_with(root);
    for part in path.strip_prefix(root).unwrap_or(path).iter() {
        ensure!(
            !reserved(part.to_str().context("Invalid path")?),
            "Protected project or history path"
        );
    }
    for folder in parent.ancestors() {
        if folder.starts_with(root) || !path.starts_with(root) {
            for marker in ["output_manifest.json", "release.json"] {
                ensure!(
                    !folder.join(marker).try_exists()?,
                    "Generated output folder"
                );
            }
        }
        // Exclusion is valid after a whole attachment folder disappears.
        // Continue checking every existing ancestor for another owner.
        let entries = match fs::read_dir(folder) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            result => result?,
        };
        for entry in entries {
            let owner = entry?.path();
            if !owner
                .extension()
                .is_some_and(|s| eda_format::native::PROJECT.matches(s))
            {
                continue;
            }
            let rel = path
                .strip_prefix(folder)?
                .to_str()
                .context("Invalid path")?
                .replace('\\', "/");
            if owner == project {
                continue;
            }
            if folder.starts_with(root) {
                local = false
            }
            ordinary(&owner)?;
            let m = manifest::parse_project(&fs::read_to_string(&owner)?)
                .with_context(|| format!("Cannot verify {}", owner.display()))?;
            if m.documents.iter().any(|d| key(&d.path) == key(&rel)) {
                ensure!(
                    kind(path).is_some(),
                    "Native document of {}",
                    owner.display()
                );
                local = false;
            }
            if m.attachments.values().any(|n| key(n) == key(&rel)) {
                local = false
            }
        }
    }
    Ok(local)
}
fn relative(root: &Path, path: &str) -> Result<PathBuf> {
    ensure!(
        path.split('/')
            .all(|s| super::rename::valid_stem(s) && !reserved(s))
            && (!native(Path::new(path)) || kind(Path::new(path)).is_some()),
        "Use a project-relative attachment path in an existing folder"
    );
    let mut p = root.to_owned();
    for part in path.split('/') {
        crate::export::reject_links(&p)?;
        for entry in fs::read_dir(&p)? {
            let name = entry?.file_name();
            ensure!(
                name == part || key(&name.to_string_lossy()) != key(part),
                "Name conflicts with {}",
                name.to_string_lossy()
            );
        }
        p.push(part);
    }
    Ok(p)
}
fn dependency(s: &ProjectState, name: &str) -> Result<()> {
    for (profile, job) in crate::release::jobs(s) {
        ensure!(
            !profile.copies.iter().any(|p| key(p) == key(name)),
            "Required by Copy Files in {job} · {name}"
        );
    }
    Ok(())
}
impl Addition {
    pub fn review(project: &Path, source: PathBuf) -> Result<Self> {
        // A Windows picker returns a drive path while a running owner
        // uses a verbatim path. Check the original spelling before resolving
        // it so canonicalization cannot silently accept links or traversal.
        #[cfg(windows)]
        let source = if project == project.canonicalize()? {
            ensure!(
                source.is_absolute()
                    && !source
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir)),
                "Choose an absolute source without traversal"
            );
            ordinary(&source)?;
            source.canonicalize()?
        } else {
            source
        };
        let path = if independent(&source, project)? {
            source
                .strip_prefix(project.parent().unwrap())?
                .to_str()
                .context("Invalid path")?
                .replace('\\', "/")
        } else {
            source
                .file_name()
                .and_then(|s| s.to_str())
                .context("Invalid filename")?
                .to_owned()
        };
        let (stamp, b) = inspect(&source)?;
        ensure!(
            kind(&source).is_some()
                || !b.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1")
                    && !std::str::from_utf8(&b).is_ok_and(|text| text
                        .lines()
                        .any(|line| matches!(line.trim(), "[project]" | "[output_job]" | "[job]")))
                    && serde_json::from_slice::<eda_model::project::DrawingFile>(&b).is_err()
                    && serde_json::from_slice::<eda_model::bom::Document>(&b).is_err(),
            "Native or compound data cannot be attached as text"
        );
        Ok(Self {
            source,
            path,
            stamp,
            owner: None,
        })
    }
}
impl Removal {
    pub fn review(project: &Path, s: &ProjectState, id: Id) -> Result<Self> {
        let path = s
            .manifest
            .attachments
            .get(&id)
            .or_else(|| {
                s.manifest
                    .documents
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| &d.path)
            })
            .context("Unknown member")?
            .clone();
        dependency(s, &path)?;
        let p = project.parent().unwrap().join(&path);
        ensure!(independent(&p, project)?, "File belongs to another project");
        let stamp = stamp_if_present(&p)?;
        ensure!(
            stamp.is_some() || s.manifest.attachments.contains_key(&id),
            "Required native document missing"
        );
        Ok(Self { id, path, stamp })
    }
    pub fn missing(&self) -> bool {
        self.stamp.is_none()
    }
}
fn category(m: &Manifest, id: Id) -> Result<Option<DocumentKind>> {
    use DocumentKind::*;
    if m.attachments.contains_key(&id) {
        return Ok(None);
    }
    Ok(Some(
        match m
            .documents
            .iter()
            .find(|d| d.id == id)
            .context("Unknown member")?
            .kind
        {
            Schematic | Pcb | ActiveBom | Drawing => Schematic,
            k => k,
        },
    ))
}
impl Engine {
    pub fn save_membership(
        &mut self,
        project: &Path,
        change: Change,
        mut reserve: impl FnMut(&Path) -> Result<()>,
    ) -> Result<()> {
        self.apply_membership(project, change, &mut reserve, false)
            .map(|_| ())
    }
    pub fn preview_membership(&mut self, project: &Path, change: Change) -> Result<Vec<String>> {
        self.apply_membership(project, change, |_| Ok(()), true)
    }
    fn apply_membership(
        &mut self,
        project: &Path,
        change: Change,
        mut reserve: impl FnMut(&Path) -> Result<()>,
        preview: bool,
    ) -> Result<Vec<String>> {
        ensure!(
            self.dirty.is_empty() && self.pending.is_empty() && self.eco_warning().is_none(),
            "Save or discard outstanding project edits separately, then retry"
        );
        ordinary(project)?;
        let root = project.parent().context("Project root")?;
        let before = fs::read(project)?;
        let mut next = self.state.clone();
        next.manifest.freeze_order();
        next.manifest.sync_display_order();
        let mut notes = vec![];
        let mut generated = vec![];
        let mut design = false;
        let mut copies = vec![];
        let mut checks = vec![];
        let mut deletes = vec![];
        match change {
            Change::Move { from, to, after } => {
                let m = &mut next.manifest;
                ensure!(
                    from != to && category(m, from)? == category(m, to)?,
                    "Move within one category"
                );
                m.display_order.retain(|id| *id != from);
                let i = m
                    .display_order
                    .iter()
                    .position(|id| *id == to)
                    .context("Unknown target")?;
                m.display_order.insert(i + usize::from(after), from);
            }
            Change::Add(items) => {
                ensure!(!items.is_empty(), "Select files");
                let mut seen = HashSet::new();
                let mut native_files = vec![];
                let mut sources = std::collections::HashMap::new();
                for item in items {
                    let m = &mut next.manifest;
                    let src = &item.source;
                    let dest = relative(root, &item.path).with_context(|| item.path.clone())?;
                    ensure!(
                        seen.insert(src.clone()),
                        "Duplicate source {}",
                        src.display()
                    );
                    ensure!(
                        kind(src) == kind(&dest),
                        "Keep the original document type · {}",
                        item.path
                    );
                    reserve(src)?;
                    let checked = Addition::review(project, src.clone())
                        .with_context(|| src.display().to_string())?;
                    ensure!(
                        item.stamp == checked.stamp,
                        "{} changed. Review again.",
                        src.display()
                    );
                    ensure!(
                        independent(&dest, project)?,
                        "Cannot publish into another project · {}",
                        item.path
                    );
                    dependency(&self.state, &item.path)?;
                    ensure!(
                        !m.documents
                            .iter()
                            .map(|d| &d.path)
                            .chain(m.attachments.values())
                            .any(|p| member_conflict(p, &item.path)),
                        "Already a member · {}",
                        item.path
                    );
                    // The caller may have reviewed an ordinary drive path
                    // before handing it to a Windows host with a verbatim
                    // project root. Compare in the host's path namespace.
                    if dest != checked.source {
                        reserve(&dest)?;
                        project_io::new_path(root, &item.path)?;
                        copies.push((src.clone(), item.path.clone(), item.stamp.clone()));
                    }
                    checks.push((src.clone(), Some(item.stamp)));
                    if let Some(k) = kind(src) {
                        let id =
                            native::identity(k, src).with_context(|| src.display().to_string())?;
                        ensure!(
                            !m.documents.iter().any(|d| d.id == id),
                            "Duplicate native ID · {}",
                            item.path
                        );
                        m.addition_order.push(id);
                        m.display_order.push(id);
                        m.documents.push(eda_model::DocumentRef {
                            id,
                            path: item.path.clone(),
                            kind: k,
                            format_version: 1,
                        });
                        if let Some(p) = item.owner {
                            let owner = project_io::load_project(&p)?;
                            ensure!(
                                owner.manifest.documents.iter().any(
                                    |d| d.id == id && p.parent().unwrap().join(&d.path) == *src
                                ),
                                "Wrong source project"
                            );
                            sources.insert(src.clone(), owner);
                        }
                        native_files.push((k, src.clone(), item.path));
                    } else {
                        let id = Id::new_v4();
                        m.addition_order.push(id);
                        m.display_order.push(id);
                        m.attachments.insert(id, item.path);
                    }
                }
                if !native_files.is_empty() {
                    if let Some(id) = self.state.manifest.primary_job() {
                        next.manifest.pin_primary_job(id);
                    } else {
                        ensure!(
                            next.manifest.job_ids().count() <= 1,
                            "Add a primary job first"
                        );
                    }
                    design = true;
                    native::add(
                        &mut next,
                        root,
                        native_files,
                        &sources,
                        &mut notes,
                        &mut generated,
                    )?;
                    for id in next.manifest.job_ids().collect::<Vec<_>>() {
                        if self.state.job(id).is_none()
                            && let Some(j) = next.job(id)
                        {
                            next.manifest.record_job_revision(id, j.revision);
                        }
                    }
                    for (name, _) in &generated {
                        let dest = relative(root, name)?;
                        ensure!(independent(&dest, project)?, "Another owner · {name}");
                        project_io::new_path(root, name)?;
                        reserve(&dest)?;
                    }
                }
            }
            Change::Remove { items, delete } => {
                ensure!(!items.is_empty(), "Choose documents");
                let m = &mut next.manifest;
                for item in items {
                    let target = root.join(&item.path);
                    if m.attachments.remove(&item.id) == Some(item.path.clone()) {
                        reserve(&target)?;
                    } else {
                        let at = m
                            .documents
                            .iter()
                            .position(|d| d.id == item.id && d.path == item.path)
                            .context("Unknown member")?;
                        m.documents.remove(at);
                        design = true;
                    }
                    let current = Removal::review(project, &self.state, item.id)
                        .with_context(|| item.path.clone())?;
                    ensure!(
                        item.stamp == current.stamp,
                        "{} changed. Review again.",
                        item.path
                    );
                    if delete {
                        ensure!(!item.missing(), "Missing attachment · {}", item.path);
                        relative(root, &item.path)?;
                        deletes.push(item.path.clone());
                    }
                    checks.push((target, item.stamp));
                }
                m.sync_display_order();
                if design {
                    native::remove(&mut next, &self.state.manifest, root, &mut notes)?;
                }
            }
        }
        if design {
            next.manifest.update_membership();
            native::dependencies(&self.state, &next, &mut notes)?;
            if next.jobs().any(|j| self.state.job(j.id).is_none()) {
                for (profile, name) in crate::release::jobs(&next) {
                    for path in profile.copies {
                        if self.state.manifest.attachments.values().any(|p| *p == path) {
                            let file = relative(root, &path)?;
                            ensure!(
                                independent(&file, project)?,
                                "Input owned by another project · {path}"
                            );
                            let stamp = file_stamp(&file).with_context(|| {
                                format!("Missing Copy Files input · {path} · {name}")
                            })?;
                            checks.push((file, Some(stamp)));
                        }
                    }
                }
            }
        }
        let m = &mut next.manifest;
        crate::release::check_names(
            &m.documents
                .iter()
                .map(|d| d.path.clone())
                .chain(m.attachments.values().cloned())
                .collect::<Vec<_>>(),
        )?;
        m.revision = self.next_membership_revision()?;
        let after = manifest::write_project(m)?;
        project_io::validate_project(&next)?;
        if preview {
            return Ok(notes);
        }
        journal::publish(
            project,
            &before,
            after.as_bytes(),
            (copies, generated),
            deletes,
            |_| {
                for (path, stamp) in &checks {
                    ensure!(
                        &stamp_if_present(path)? == stamp,
                        "{} changed",
                        path.display()
                    );
                }
                Ok(())
            },
            || project_io::save_one(project, &next, next.manifest.id),
        )?;
        if design {
            for file in &self.saved.manifest.documents {
                if !next.manifest.documents.iter().any(|d| d.id == file.id) {
                    self.saves.forget(file.id);
                }
            }
            self.undo.clear();
            self.redo.clear();
        }
        for item in self.undo.iter_mut().chain(&mut self.redo) {
            let prev = &mut item.state.manifest;
            prev.attachments = next.manifest.attachments.clone();
            prev.addition_order = next.manifest.addition_order.clone();
            prev.display_order = next.manifest.display_order.clone();
            prev.sync_display_order();
        }
        self.saved = next.clone();
        self.state = next;
        self.revision = self.revision.next();
        Ok(notes)
    }
}

fn starts_ascii(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}

pub fn view(
    project: &Path,
    state: &ProjectState,
    id: Id,
    open: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let name = state
        .manifest
        .attachments
        .get(&id)
        .context("Unknown attachment")?;
    let p = relative(project.parent().unwrap(), name)?;
    ensure!(independent(&p, project)?, "Another project owns that path");
    let (stamp, b) = inspect(&p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            p.metadata()?.permissions().mode() & 0o111 == 0,
            "Executable file · opening blocked"
        );
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let ok = match ext.as_str() {
        "txt" | "csv" | "tsv" | "md" => std::str::from_utf8(&b).is_ok_and(|s| {
            let text = s.trim_start_matches('\u{feff}').trim_start();
            // Launcher sections and batch commands may follow a comment.
            !text.contains('\0')
                && !["mz", "\x7felf", "%pdf"]
                    .iter()
                    .any(|prefix| starts_ascii(text, prefix))
                && !text.split(['\r', '\n']).any(|line| {
                    let line = line.trim_start();
                    [
                        "#!",
                        "@echo",
                        "echo off",
                        "[internetshortcut]",
                        "[desktop entry]",
                        "<script",
                        "<html",
                        "<!doctype",
                        "powershell ",
                        "cmd.exe ",
                    ]
                    .iter()
                    .any(|prefix| starts_ascii(line, prefix))
                })
        }),
        "pdf" => {
            b.starts_with(b"%PDF-")
                && b.windows(5).any(|w| w == b"%%EOF")
                && ![
                    b"/Launch".as_slice(),
                    b"/JavaScript",
                    b"/OpenAction",
                    b"/JS",
                ]
                .iter()
                .any(|t| b.windows(t.len()).any(|w| w == *t))
        }
        "xlsx" | "ods" if b.starts_with(b"PK\x03\x04") => {
            let zip = zip::ZipArchive::new(std::io::Cursor::new(&b))?;
            zip.index_for_name(if ext == "xlsx" {
                "xl/workbook.xml"
            } else {
                "content.xml"
            })
            .is_some()
                && !zip.file_names().any(|s| {
                    let Ok(s) = s else { return true };
                    s.to_ascii_lowercase().contains("vbaproject")
                        || s.starts_with("Scripts/")
                        || s.starts_with("Basic/")
                })
        }
        _ => false,
    };
    ensure!(
        ok,
        "External opening blocked · use a trusted PDF, text file or spreadsheet"
    );
    ensure!(file_stamp(&p)? == stamp, "File changed");
    open(&p)
}

/// Publish a reviewed, absent member without ever replacing a late arrival.
pub fn restore_missing(
    path: &Path,
    bytes: &[u8],
    check: impl FnOnce() -> Result<()>,
) -> Result<same_file::Handle> {
    let parent = path.parent().context("Missing parent")?;
    let mut stage = tempfile::NamedTempFile::new_in(parent)?;
    let id = same_file::Handle::from_file(stage.as_file().try_clone()?)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    check()?;
    ensure!(
        same_file::Handle::from_path(stage.path())? == id && fs::read(stage.path())? == bytes,
        "Changed stage"
    );
    // Keep a shared identity through publication without leaving a writable
    // descriptor behind for the subsequent Windows link-count inspection.
    let reader = same_file::Handle::from_path(stage.path())?;
    ensure!(reader == id, "Changed stage");
    drop(id);
    stage.persist_noclobber(path)?;
    super::rename::sync(path)?;
    Ok(reader)
}

pub fn check_repaired(old: &ProjectState, next: &ProjectState) -> Result<Vec<String>> {
    let mut notes = vec![];
    native::dependencies(old, next, &mut notes)?;
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<(tempfile::TempDir, PathBuf, Engine)> {
        let tmp = tempfile::Builder::new().prefix("membership").tempdir()?;
        let project = tmp.path().join("Target/Local.edaproj");
        fs::create_dir(project.parent().unwrap())?;
        let s = crate::fixture::project_only("Target");
        project_io::save_all(&project, &s)?;
        Ok((tmp, project, Engine::new(s)))
    }
    #[test]
    fn attachments_keep_independent_bytes_revision_order_and_missing_paths() -> Result<()> {
        let (tmp, project, mut e) = setup()?;
        let root = project.parent().unwrap();
        let local = root.join("A.txt");
        let external = tmp.path().join("B & C.csv");
        fs::write(&local, "A")?;
        fs::write(&external, "b,c")?;
        let add = vec![
            Addition::review(&project, external.clone())?,
            Addition::review(&project, local.clone())?,
        ];
        let rev = e.revision();
        e.save_membership(&project, Change::Add(add), |_| Ok(()))?;
        assert_eq!(rev.next(), e.revision());
        let ids = e.snapshot().manifest.display_order.clone();
        fs::write(&external, "other")?;
        view(&project, e.snapshot(), ids[0], |p| {
            assert_eq!(fs::read(p)?, b"b,c");
            Ok(())
        })?;
        e.save_membership(
            &project,
            Change::Move {
                from: ids[0],
                to: ids[1],
                after: true,
            },
            |_| Ok(()),
        )?;
        fs::remove_file(&local)?;
        let s = project_io::load_project(&project)?;
        assert_eq!(s.manifest.display_order, [ids[1], ids[0]]);
        assert_eq!(s.manifest.project_order(), ids);
        assert!(view(&project, &s, ids[1], |_| panic!()).is_err());
        let items = ids
            .iter()
            .map(|id| Removal::review(&project, &s, *id))
            .collect::<Result<Vec<_>>>()?;
        assert!(
            e.save_membership(
                &project,
                Change::Remove {
                    items: items.clone(),
                    delete: true
                },
                |_| Ok(())
            )
            .is_err()
        );
        assert_eq!(project_io::load_project(&project)?, s);
        e.save_membership(
            &project,
            Change::Remove {
                items: items[1..].to_vec(),
                delete: false,
            },
            |_| Ok(()),
        )?;
        e.save_membership(
            &project,
            Change::Remove {
                items: items[..1].to_vec(),
                delete: true,
            },
            |_| Ok(()),
        )?;
        assert!(!root.join("B & C.csv").exists());
        assert_eq!(fs::read(external)?, b"other");
        Ok(())
    }
    #[test]
    fn attachment_identity_cannot_shadow_a_persistent_design_object() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let project = temp.path().join("Power.edaproj");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
        let original = project_io::load_project(&fixture)?;
        project_io::save_all(&project, &original)?;
        let mut engine = Engine::new(original.clone());
        let file = temp.path().join("a.txt");
        fs::write(&file, "hello")?;
        engine.save_membership(
            &project,
            Change::Add(vec![Addition::review(&project, file)?]),
            |_| Ok(()),
        )?;
        let id = engine
            .snapshot()
            .manifest
            .display_order
            .last()
            .copied()
            .unwrap();
        engine.add_bom(&project, "Bill", Default::default())?;
        engine.remove_bom(&project)?;
        let reopened = project_io::load_project(&project)?;
        assert_eq!(reopened.manifest.attachments[&id], "a.txt");
        assert_eq!(reopened.schematic, original.schematic);
        assert_eq!(reopened.pcb, original.pcb);
        let text = fs::read_to_string(&project)?;
        for object in [
            original.schematic.components[0].id,
            original.pcb.board.id,
            original.symbols.symbols[0].id,
        ] {
            fs::write(&project, text.replace(&id.to_string(), &object.to_string()))?;
            assert!(
                matches!(project_io::load_project(&project),Err(eda_format::FormatError::Invalid(message)) if message==format!("duplicate persistent ID {object}"))
            );
        }
        Ok(())
    }
    #[test]
    fn missing_folder_allows_exclusion_but_never_delete() -> Result<()> {
        for batch in [false, true] {
            let (temp, project, mut engine) = setup()?;
            let root = project.parent().unwrap();
            let folder = root.join("docs");
            fs::create_dir(&folder)?;
            let source = folder.join("a.txt");
            fs::write(&source, "moved")?;
            let mut files = vec![Addition::review(&project, source)?];
            let other = root.join("other.txt");
            if batch {
                fs::write(&other, "keep")?;
                files.push(Addition::review(&project, other.clone())?);
            }
            engine.save_membership(&project, Change::Add(files), |_| Ok(()))?;
            let moved = temp.path().join("moved");
            fs::rename(&folder, &moved)?;
            let opened = project_io::load_project(&project)?;
            let items = opened
                .manifest
                .display_order
                .iter()
                .map(|id| Removal::review(&project, &opened, *id))
                .collect::<Result<Vec<_>>>()?;
            assert!(items[0].missing());
            assert!(
                engine
                    .save_membership(
                        &project,
                        Change::Remove {
                            items: items.clone(),
                            delete: true
                        },
                        |_| Ok(())
                    )
                    .is_err()
            );
            assert_eq!(project_io::load_project(&project)?, opened);
            engine.save_membership(
                &project,
                Change::Remove {
                    items,
                    delete: false,
                },
                |_| Ok(()),
            )?;
            assert!(
                project_io::load_project(&project)?
                    .manifest
                    .attachments
                    .is_empty()
            );
            assert!(!folder.exists());
            assert_eq!(fs::read(moved.join("a.txt"))?, b"moved");
            if batch {
                assert_eq!(fs::read(&other)?, b"keep");
            }
        }
        Ok(())
    }
    #[test]
    fn commented_launchers_never_reach_viewer() -> Result<()> {
        let (_tmp, project, mut engine) = setup()?;
        let source = project.parent().unwrap().join("notes.txt");
        fs::write(&source, "# Parts\nR1")?;
        engine.save_membership(
            &project,
            Change::Add(vec![Addition::review(&project, source.clone())?]),
            |_| Ok(()),
        )?;
        let state = engine.snapshot();
        let id = state.manifest.display_order[0];
        view(&project, state, id, |p| {
            assert_eq!(p, source);
            Ok(())
        })?;
        for content in [
            "# comment\n[Desktop Entry]\nExec=editor",
            "rem comment\r\n  @EcHo off",
            "\u{feff}# comment\n  [InternetShortcut]",
        ] {
            fs::write(&source, content)?;
            assert!(view(&project, state, id, |_| panic!("Opened {content}")).is_err());
        }
        Ok(())
    }
    #[test]
    fn refusal_preserves_batch_and_rejects_unsafe_launch() -> Result<()> {
        let (tmp, p, mut e) = setup()?;
        let root = p.parent().unwrap();
        let src = tmp.path().join("script.txt");
        fs::write(&src, "#!/bin/sh")?;
        let item = Addition::review(&p, src.clone())?;
        for path in [
            "../a.txt",
            ".eda/history/x",
            "/a",
            "C:/x",
            "a.edaproj",
            "a.edasch",
            "a//b",
        ] {
            let mut bad = item.clone();
            bad.path = path.into();
            assert!(
                e.save_membership(&p, Change::Add(vec![bad]), |_| Ok(()))
                    .is_err()
            );
        }
        let late = tmp.path().join("late.txt");
        fs::write(&late, "first")?;
        let second = Addition::review(&p, late.clone())?;
        fs::write(&late, "second")?;
        assert!(
            e.save_membership(&p, Change::Add(vec![item.clone(), second]), |_| Ok(()))
                .is_err()
        );
        assert!(!root.join("script.txt").exists());
        e.save_membership(&p, Change::Add(vec![item]), |_| Ok(()))?;
        let id = e.snapshot().manifest.display_order[0];
        assert!(view(&p, e.snapshot(), id, |_| panic!()).is_err());
        let rm = Removal::review(&p, e.snapshot(), id)?;
        fs::write(root.join("script.txt"), "replaced")?;
        assert!(
            e.save_membership(
                &p,
                Change::Remove {
                    items: vec![rm],
                    delete: true
                },
                |_| Ok(())
            )
            .is_err()
        );
        assert_eq!(fs::read(root.join("script.txt"))?, b"replaced");
        Ok(())
    }
    #[test]
    fn nested_owners_copy_and_failed_history_write_rolls_back() -> Result<()> {
        let (_tmp, p, mut e) = setup()?;
        let root = p.parent().unwrap();
        fs::create_dir(root.join("Nested"))?;
        let owner = root.join("Nested/B.edaproj");
        let mut b = crate::fixture::project_only("B");
        b.manifest
            .attachments
            .insert(Id::new_v4(), "part.pdf".into());
        project_io::save_all(&owner, &b)?;
        let src = root.join("Nested/part.pdf");
        fs::write(&src, b"%PDF-1.4\n%%EOF")?;
        let item = Addition::review(&p, src.clone())?;
        assert_eq!(item.path, "part.pdf");
        fs::create_dir_all(root.join(".eda"))?;
        let history = root.join(".eda/history");
        fs::write(&history, b"blocked")?;
        assert!(
            e.save_membership(&p, Change::Add(vec![item.clone()]), |_| Ok(()))
                .is_err()
        );
        assert!(!root.join("part.pdf").exists());
        fs::remove_file(history)?;
        e.save_membership(&p, Change::Add(vec![item]), |_| Ok(()))?;
        let id = e.snapshot().manifest.display_order[0];
        view(&p, e.snapshot(), id, |file| {
            assert_eq!(file, root.join("part.pdf"));
            Ok(())
        })?;
        let rm = Removal::review(&p, e.snapshot(), id)?;
        e.save_membership(
            &p,
            Change::Remove {
                items: vec![rm],
                delete: true,
            },
            |_| Ok(()),
        )?;
        assert!(src.exists());
        assert_eq!(project_io::load_project(&owner)?, b);
        Ok(())
    }
}
