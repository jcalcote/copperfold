use eda_engine::Engine;
use eda_format::project_io::load_project;
use eda_model::{Id, ProjectRevision};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionMode {
    Visible,
    Background,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OwnerRecord {
    pub protocol_version: u16,
    pub project_id: Id,
    pub manifest_path: PathBuf,
    pub session_id: Id,
    pub pid: u32,
    pub endpoint: String,
    pub token: Id,
    pub mode: SessionMode,
}

#[derive(Debug, thiserror::Error)]
pub enum OwnerError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("native file error: {0}")]
    Format(#[from] eda_format::FormatError),
    #[error("owner record error: {0}")]
    Record(#[from] serde_json::Error),
    #[error("project has an existing owner")]
    AlreadyOwned,
    #[error("project owner record is unavailable")]
    RecordUnavailable,
}

pub fn runtime_dir() -> Result<PathBuf, OwnerError> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
    } else {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir)
                    .join(".local")
                    .join("state")
            })
    };
    let directory = base.join("eda2");
    fs::create_dir_all(&directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    }
    Ok(directory)
}

fn record_path(manifest_path: &Path) -> Result<PathBuf, OwnerError> {
    let path = manifest_path.canonicalize()?;
    let digest = Sha256::digest(path.to_string_lossy().as_bytes());
    let short = digest[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(runtime_dir()?.join(format!("{short}.json")))
}

pub fn read_record(manifest_path: &Path) -> Result<OwnerRecord, OwnerError> {
    let path = record_path(manifest_path)?;
    if !path.exists() {
        return Err(OwnerError::RecordUnavailable);
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub struct ProjectOwner {
    pub record: OwnerRecord,
    pub engine: Arc<Mutex<Engine>>,
    manifest_path: PathBuf,
    record_path: PathBuf,
    lock: File,
}

pub fn lock_project(manifest_path: &Path) -> Result<File, OwnerError> {
    let local_dir = manifest_path
        .parent()
        .expect("manifest parent")
        .join(".eda");
    fs::create_dir_all(&local_dir)?;
    let lock_path = local_dir.join("owner.lock");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    match lock.try_lock_exclusive() {
        Ok(()) => {}
        Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
            return Err(OwnerError::AlreadyOwned);
        }
        Err(error) => return Err(error.into()),
    }
    Ok(lock)
}

impl ProjectOwner {
    pub fn acquire(manifest_path: &Path, mode: SessionMode) -> Result<Self, OwnerError> {
        let manifest_path = manifest_path.canonicalize()?;
        let lock = lock_project(&manifest_path)?;
        let state = load_project(&manifest_path)?;
        let engine = Engine::new(state);
        let ProjectRevision { session_id, .. } = engine.revision();
        let record_path = record_path(&manifest_path)?;
        #[cfg(not(target_os = "macos"))]
        let stem = record_path
            .file_stem()
            .expect("record stem")
            .to_string_lossy();
        #[cfg(target_os = "macos")]
        let endpoint = {
            use std::os::unix::fs::FileTypeExt;
            // BSD local sockets are filesystem entries. Only the lock holder may
            // reclaim this project's socket after an unclean owner exit.
            let path = record_path.with_extension("sock");
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_socket() => fs::remove_file(&path)?,
                Ok(_) => {
                    return Err(OwnerError::Io(std::io::Error::other(
                        "socket path occupied",
                    )));
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            path.into_os_string()
                .into_string()
                .map_err(|_| OwnerError::Io(std::io::Error::other("non-UTF-8 socket path")))?
        };
        #[cfg(not(target_os = "macos"))]
        let endpoint = format!("eda2-{stem}");
        let record = OwnerRecord {
            protocol_version: 1,
            project_id: engine.snapshot().manifest.id,
            manifest_path: manifest_path.clone(),
            session_id,
            pid: std::process::id(),
            endpoint,
            token: Id::new_v4(),
            mode,
        };
        let temp = record_path.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec(&record)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
        }
        fs::rename(temp, &record_path)?;
        Ok(Self {
            record,
            engine: Arc::new(Mutex::new(engine)),
            manifest_path,
            record_path,
            lock,
        })
    }

    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }
}

impl Drop for ProjectOwner {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.record_path);
        let _ = self.lock.unlock();
    }
}
