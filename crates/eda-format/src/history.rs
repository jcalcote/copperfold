use crate::FormatError;
use eda_model::Id;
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

/// Writes a full replacement document. The caller validates the temporary
/// native file before the old working file is replaced.
pub fn save_document(
    path: &Path,
    document_id: Id,
    previous_revision: u64,
    bytes: &[u8],
    validate: impl FnOnce(&Path) -> Result<(), FormatError>,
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
            let dir = history_dir(path, document_id)?;
            fs::create_dir_all(&dir)?;
            // Persist every new directory entry leading to this backup.
            for ancestor in dir.ancestors().take_while(|p| *p != parent) {
                sync_parent(ancestor)?;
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
    let dir = history_dir(path, document_id)?;
    if !dir.exists() {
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
    for old in retained_versions(path, document_id)?.into_iter().skip(10) {
        fs::remove_file(old)?;
    }
    Ok(())
}
