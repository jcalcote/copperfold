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
    let operation = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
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
        if path.exists() {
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
            #[cfg(test)]
            crate::save_crash_tests::boundary("after_archive");
        }
        #[cfg(test)]
        crate::save_crash_tests::boundary("before_replace");
        check()?;
        fs::rename(&temp, path)?;
        sync_parent(path)?;
        #[cfg(test)]
        crate::save_crash_tests::boundary("after_replace");
        Ok(())
    })();
    if operation.is_err() {
        let _ = fs::remove_file(&temp);
    }
    operation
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
    prune_in(&history_dir(path, document_id)?)
}
pub(crate) fn prune_in(dir: &Path) -> Result<(), FormatError> {
    for old in retained_in(dir)?.into_iter().skip(10) {
        fs::remove_file(old)?;
    }
    Ok(())
}
