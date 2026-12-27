use crate::FormatError;
use eda_model::{Id, Manifest};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn sync_parent(path: &Path) -> Result<(), FormatError> {
    #[cfg(not(unix))]
    let _ = path;
    #[cfg(unix)]
    fs::File::open(
        path.parent()
            .ok_or_else(|| FormatError::Invalid("parent".into()))?,
    )?
    .sync_all()?;
    Ok(())
}

// Publish metadata only after its complete payload reaches the filesystem.
pub(crate) fn publish_bytes(path: &Path, bytes: &[u8]) -> Result<(), FormatError> {
    let temp = path.with_extension(format!("{}.pending", Id::new_v4()));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        sync_parent(path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn history_dir(path: &Path, document_id: Id) -> Result<PathBuf, FormatError> {
    let root = path
        .parent()
        .ok_or_else(|| FormatError::Invalid("parent".into()))?;
    Ok(root
        .join(".eda")
        .join("history")
        .join(document_id.to_string()))
}

const BINDING: &str = "extension.copperfold_history";

/// Before the first Save As, preserve the historical sibling archive. Once
/// relinked, use an owner-local namespace independent of both member paths.
pub fn member_dir(root: &Path, project: &Manifest, id: Id) -> Result<PathBuf, FormatError> {
    let dir = if id == project.id {
        root.join(".eda/history").join(id.to_string())
    } else if let Some(value) = project
        .extensions
        .get(BINDING)
        .and_then(|v| v.get(&id.to_string()))
    {
        let token: Id = serde_json::from_str(value)
            .map_err(|_| FormatError::Invalid("Invalid history identity".into()))?;
        root.join(".eda/history")
            .join(project.id.to_string())
            .join(id.to_string())
            .join(token.to_string())
    } else {
        let member = project
            .documents
            .iter()
            .find(|d| d.id == id)
            .ok_or_else(|| FormatError::Invalid("Missing history member".into()))?;
        history_dir(&root.join(&member.path), id)?
    };
    let mut cursor = root.to_path_buf();
    let unsafe_dir = || FormatError::Invalid("Unsafe history folder".into());
    for part in dir
        .strip_prefix(root)
        .map_err(|_| unsafe_dir())?
        .components()
    {
        let std::path::Component::Normal(name) = part else {
            return Err(unsafe_dir());
        };
        cursor.push(name);
        if cursor.is_symlink() {
            return Err(unsafe_dir());
        }
        #[cfg(windows)]
        if let Ok(m) = cursor.symlink_metadata() {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return Err(unsafe_dir());
            }
        }
    }
    Ok(dir)
}

pub fn bind_member(project: &mut Manifest, id: Id, token: Id) {
    project
        .extensions
        .entry(BINDING.into())
        .or_default()
        .insert(id.to_string(), format!("\"{token}\""));
}
pub fn binding(project: &Manifest, id: Id) -> Option<&str> {
    project
        .extensions
        .get(BINDING)?
        .get(&id.to_string())
        .map(String::as_str)
}

/// Resolve the caller's file without following user-selected links or '..'.
pub fn publication_path(input: &Path) -> Result<PathBuf, FormatError> {
    // Reject traversal before Windows absolute path normalization can erase it.
    if input.file_name().is_none()
        || input
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(FormatError::Invalid("Use a filename without '..'".into()));
    }
    let path = if input.is_absolute() {
        input.to_owned()
    } else {
        std::path::absolute(input)?
    };
    #[cfg(target_os = "macos")]
    let path = {
        let mut path = path;
        // macOS standard temporary roots are system aliases.
        for alias in ["/tmp", "/var"] {
            if let Ok(tail) = path.strip_prefix(alias) {
                let real = Path::new("/private").join(&alias[1..]);
                if Path::new(alias).canonicalize()? == real {
                    path = real.join(tail);
                }
                break;
            }
        }
        path
    };
    crate::recovery::safe(&path).map_err(|e| FormatError::Invalid(e.to_string()))?;
    Ok(path)
}

/// Writes a full replacement document. The caller validates the temporary
/// native file before the old working file is replaced.
pub fn save_document(
    path: &Path,
    document_id: Id,
    previous_revision: u64,
    bytes: &[u8],
    validate: impl FnOnce(&Path) -> Result<(), FormatError>,
) -> Result<(), FormatError> {
    save_checked(
        path,
        &history_dir(path, document_id)?,
        previous_revision,
        bytes,
        validate,
        || Ok(()),
    )
}

/// Recheck the reviewed inputs after archival and immediately before replacement.
pub fn save_checked(
    path: &Path,
    dir: &Path,
    previous_revision: u64,
    bytes: &[u8],
    validate: impl FnOnce(&Path) -> Result<(), FormatError>,
    check: impl FnOnce() -> Result<(), FormatError>,
) -> Result<(), FormatError> {
    let path = publication_path(path)?;
    let dir = publication_path(dir)?;
    if let Some(ticket) = save_member_checked(
        (&path, document_id_from_dir(&dir)?),
        &path,
        &dir,
        Previous::Reviewed(previous_revision),
        bytes,
        validate,
        check,
    )? {
        ticket.finish();
    }
    Ok(())
}
fn document_id_from_dir(dir: &Path) -> Result<Id, FormatError> {
    dir.file_name()
        .and_then(|n| n.to_str())
        .and_then(|s| Id::parse_str(s).ok())
        .ok_or_else(|| FormatError::Invalid("history ID".into()))
}

pub(crate) enum Previous<'a> {
    // Restore and other callers supply their own final review check.
    Reviewed(u64),
    Selected {
        revision: u64,
        hash: Option<&'a str>,
    },
}

pub(crate) fn save_member_checked(
    owner: (&Path, Id),
    path: &Path,
    dir: &Path,
    previous: Previous<'_>,
    bytes: &[u8],
    validate: impl FnOnce(&Path) -> Result<(), FormatError>,
    check: impl FnOnce() -> Result<(), FormatError>,
) -> Result<Option<crate::recovery::Ticket>, FormatError> {
    let parent = path
        .parent()
        .ok_or_else(|| FormatError::Invalid("parent".into()))?;
    fs::create_dir_all(parent)?;
    let leaf = path
        .file_name()
        .ok_or_else(|| FormatError::Invalid("name".into()))?
        .to_string_lossy();
    let suffix = format!("{}.tmp", Id::new_v4());
    // A valid native file may already use the entire component length limit.
    let temp = if leaf.len() + suffix.len() + 2 > 255 {
        parent.join(format!(".{suffix}"))
    } else {
        parent.join(format!(".{leaf}.{suffix}"))
    };
    let temp = std::path::absolute(temp)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    // Only own cleanup after exclusive creation. Both persist paths consume
    // the guard on success, leaving a later occupant of this name alone.
    let temp = tempfile::TempPath::try_from_path(temp)?;
    file.write_all(bytes)?;
    #[cfg(test)]
    crate::save_crash_tests::boundary("before_temp_flush");
    #[cfg(test)]
    crate::save_crash_tests::before_sync()?;
    file.sync_all()?;
    drop(file);
    #[cfg(test)]
    crate::save_crash_tests::boundary("after_temp_flush");
    validate(&temp)?;
    let mut predecessor = None;
    let conflict = || FormatError::Invalid(format!("Changed during save: {}", path.display()));
    let exists = path.try_exists()?;
    let previous_revision = match previous {
        Previous::Reviewed(revision) => revision,
        Previous::Selected { revision, hash } => {
            if path.is_symlink() || exists != hash.is_some() {
                return Err(conflict());
            }
            revision
        }
    };
    if exists {
        fs::create_dir_all(dir)?;
        // Persist every new directory entry leading to this backup.
        for ancestor in dir.ancestors() {
            sync_parent(ancestor)?;
            if ancestor.file_name().is_some_and(|n| n == ".eda") {
                break;
            }
        }
        let old = fs::read(path)?;
        let digest = Sha256::digest(&old);
        if let Previous::Selected {
            hash: Some(expected),
            ..
        } = previous
            && format!("{digest:x}") != expected
        {
            return Err(conflict());
        }
        let short_hash = digest[..6]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| FormatError::Invalid("clock".into()))?
            .as_nanos();
        let archived = dir.join(format!("{nanos}-{previous_revision}-{short_hash}.bak"));
        publish_bytes(&archived, &old)?;
        if fs::read(&archived)? != old {
            return Err(FormatError::Integrity(archived.display().to_string()));
        }
        predecessor = Some((archived, old));
        #[cfg(test)]
        crate::save_crash_tests::boundary("after_archive");
    }
    #[cfg(test)]
    crate::save_crash_tests::boundary("before_replace");
    #[cfg(test)]
    crate::save_crash_tests::intervene("before_replace", path);
    if let Some((archived, old)) = &predecessor
        && (fs::read(path)? != *old || fs::read(archived)? != *old || archived.is_symlink())
    {
        return Err(FormatError::Invalid(
            "Predecessor changed before replacement".into(),
        ));
    }
    check()?;
    match previous {
        Previous::Selected { hash: None, .. } => {
            // An absent predecessor must stay absent up to publication.
            temp.persist_noclobber(path).map_err(|e| e.error)?;
        }
        Previous::Selected { .. } if path.is_symlink() => return Err(conflict()),
        // A project identity handle may still be open with delete sharing.
        // Windows needs std's extended rename fallback in that case. Our
        // staging file was created with ordinary attributes above.
        #[cfg(windows)]
        _ => {
            let mut staged = temp;
            fs::rename(&staged, path)?;
            staged.disable_cleanup(true);
        }
        #[cfg(not(windows))]
        _ => temp.persist(path).map_err(|e| e.error)?,
    }
    sync_parent(path)?;
    #[cfg(test)]
    crate::save_crash_tests::boundary("after_replace");
    Ok(predecessor.map(|(native, old)| {
        crate::recovery::Ticket::queue(
            crate::recovery::Source {
                project: Some(owner.0.to_owned()),
                id: owner.1,
                path: path.to_owned(),
                revision: previous_revision,
            },
            native,
            &old,
        )
    }))
}

pub fn retained_versions(path: &Path, document_id: Id) -> Result<Vec<PathBuf>, FormatError> {
    retained_in(&history_dir(path, document_id)?)
}
pub fn retained_in(dir: &Path) -> Result<Vec<PathBuf>, FormatError> {
    if !dir.try_exists()? {
        return Ok(Vec::new());
    }
    let mut versions: Vec<_> = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    versions.retain(|path| path.extension().is_some_and(|ext| ext == "bak"));
    versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    Ok(versions)
}

pub fn prune_history(path: &Path, document_id: Id) -> Result<(), FormatError> {
    prune_in(&history_dir(path, document_id)?, path, document_id)
}
pub(crate) fn prune_in(dir: &Path, project: &Path, id: Id) -> Result<(), FormatError> {
    let source = crate::recovery::Source {
        project: Some(project.to_owned()),
        path: project.to_owned(),
        id,
        revision: 0,
    };
    crate::recovery::prune_native(&source, dir)
        .map_err(|e| FormatError::Invalid(format!("{}: {e:#}", dir.display())))
}

/// An old manifest or interrupted transaction can still require a private
/// binding no longer present in the working manifest. Inventory only.
pub fn audit(project: &Path) -> anyhow::Result<String> {
    let root = project
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Missing project folder"))?;
    let active = crate::manifest::parse_project(&fs::read_to_string(project)?)?;
    let base = member_dir(root, &active, active.id)?;
    let mut historical = vec![];
    let mut uncertain = root.join(".eda/save-all.intent").try_exists()?
        || root.join(".eda/membership").try_exists()?;
    for file in retained_in(&base)? {
        crate::recovery::safe(&file)?;
        if let Ok(m) = crate::manifest::parse_project(&fs::read_to_string(file)?) {
            historical.push(m)
        } else {
            uncertain = true
        }
    }
    let mut report=vec!["Private copies retained. Unreferenced copies may still be needed by other projects or interrupted operations.".to_string()];
    if base.try_exists()? {
        for item in fs::read_dir(&base)? {
            let item = item?;
            if !item.file_type()?.is_dir() {
                continue;
            }
            let Ok(id) = Id::parse_str(&item.file_name().to_string_lossy()) else {
                continue;
            };
            for dir in fs::read_dir(item.path())? {
                let dir = dir?;
                if !dir.file_type()?.is_dir() {
                    continue;
                }
                let path = dir.path();
                let bound = |m: &Manifest| member_dir(root, m, id).is_ok_and(|d| d == path);
                let status = if bound(&active) {
                    "Current"
                } else if historical.iter().any(bound) {
                    "Earlier manifest"
                } else if uncertain {
                    "Unresolved"
                } else {
                    "Unreferenced by inspected manifests"
                };
                let mut size = 0;
                for file in fs::read_dir(&path)? {
                    let file = file?;
                    if file.file_type()?.is_file() {
                        size += file.metadata()?.len();
                    }
                }
                report.push(format!("{status} · {size} bytes · {}", path.display()));
            }
        }
    }
    Ok(report.join("\n"))
}
