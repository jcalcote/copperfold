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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

fn owner_path(manifest_path: &Path) -> Result<PathBuf, OwnerError> {
    let path = if manifest_path.is_relative() {
        eda_format::history::publication_path(manifest_path)?
    } else {
        manifest_path.to_owned()
    };
    Ok(path.canonicalize()?)
}

fn record_path(manifest_path: &Path) -> Result<PathBuf, OwnerError> {
    let path = owner_path(manifest_path)?;
    let digest = Sha256::digest(path.to_string_lossy().as_bytes());
    let short = digest[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(runtime_dir()?.join(format!("{short}.json")))
}

pub fn read_record(manifest_path: &Path) -> Result<OwnerRecord, OwnerError> {
    read_record_at(&record_path(manifest_path)?)
}

fn read_record_at(path: &Path) -> Result<OwnerRecord, OwnerError> {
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
    advertised: bool,
    _lock: ProjectLock,
    pub(crate) members: Arc<Mutex<Vec<crate::lease::Lease>>>,
}

/// Owns only the exclusive lock acquired on this open file description.
/// Closing the file alone can leave a Unix lock alive in a child before exec.
#[must_use]
pub struct ProjectLock(File);

impl Drop for ProjectLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}

pub fn lock_project(manifest_path: &Path) -> Result<ProjectLock, OwnerError> {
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
    Ok(ProjectLock(lock))
}

pub(crate) fn reserve_members(
    manifest_path: &Path,
    manifest: &eda_model::Manifest,
) -> std::io::Result<Vec<crate::lease::Lease>> {
    manifest.documents.iter().map(|d|{
        let path=manifest_path.parent().unwrap().join(&d.path);
        crate::lease::Lease::member(&path).map_err(|e| std::io::Error::other(
            format!("Cannot reserve {} · Save As or discard and close the free editor before opening the project. {e:#}",path.display())))
    }).collect()
}

impl ProjectOwner {
    pub fn acquire(manifest_path: &Path, mode: SessionMode) -> Result<Self, OwnerError> {
        Self::open(manifest_path, mode, false, true)
    }
    pub(crate) fn open(
        manifest_path: &Path,
        mode: SessionMode,
        manage: bool,
        advertise: bool,
    ) -> Result<Self, OwnerError> {
        let manifest_path = owner_path(manifest_path)?;
        let lock = lock_project(&manifest_path)?;
        eda_engine::commands::rename::check_intent(&manifest_path)
            .map_err(std::io::Error::other)?;
        eda_engine::commands::attachments::recover(&manifest_path, crate::lease::reserve_recovery)
            .map_err(std::io::Error::other)?;
        // Standby and background owners need the same protection as a visible
        // editor. Reserve before decoding, and reject a changing membership.
        let manifest = eda_format::manifest::parse_project(&fs::read_to_string(&manifest_path)?)?;
        let members = reserve_members(&manifest_path, &manifest)?;
        let state = if manage
            && members
                .iter()
                .zip(&manifest.documents)
                .any(|(m, d)| m.identity.is_none() && d.kind != eda_model::DocumentKind::OutputJob)
        {
            eda_format::project_io::inspection_snapshot(&manifest_path)?
        } else {
            load_project(&manifest_path)?
        };
        if state.manifest.documents != manifest.documents
            || members.iter().zip(&manifest.documents).any(|(lease, d)| {
                let path = manifest_path.parent().unwrap().join(&d.path);
                lease.path != crate::lease::normalized(&path)
                    || lease.identity.as_deref() != same_file::Handle::from_path(path).ok().as_ref()
            })
        {
            return Err(std::io::Error::other("Membership changed during open. Retry.").into());
        }
        let engine = Engine::new(state);
        let ProjectRevision { session_id, .. } = engine.revision();
        let mut record_path = record_path(&manifest_path)?;
        // A one-shot writer cannot share its automatic Save All or lifetime.
        if !advertise {
            record_path = record_path.with_file_name(format!("{}.private", Id::new_v4().simple()));
        }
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
        if advertise {
            let temp = record_path.with_extension("tmp");
            fs::write(&temp, serde_json::to_vec(&record)?)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
            }
            fs::rename(temp, &record_path)?;
        }
        Ok(Self {
            record,
            engine: Arc::new(Mutex::new(engine)),
            manifest_path,
            record_path,
            advertised: advertise,
            _lock: lock,
            members: Arc::new(Mutex::new(members)),
        })
    }

    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }
}

impl Drop for ProjectOwner {
    fn drop(&mut self) {
        if self.advertised {
            let _ = fs::remove_file(&self.record_path);
        }
    }
}

#[test]
#[cfg(unix)]
fn project_lock_scope_releases_even_with_inherited_descriptor() {
    let root = std::env::temp_dir().join(format!("lock-{}", Id::new_v4()));
    let path = root.join("Source.edaproj");
    eda_format::project_io::save_all(&path, &eda_engine::fixture::project_only("Source")).unwrap();
    let owner = ProjectOwner::acquire(&path, SessionMode::Visible).unwrap();
    let inherited = owner._lock.0.try_clone().unwrap();
    assert!(matches!(lock_project(&path), Err(OwnerError::AlreadyOwned)));
    drop(owner);
    let preview = lock_project(&path).unwrap();
    drop(inherited);
    let inherited = preview.0.try_clone().unwrap();
    assert!(matches!(lock_project(&path), Err(OwnerError::AlreadyOwned)));
    drop(preview);
    let next = lock_project(&path).unwrap();
    drop(inherited);
    assert!(matches!(lock_project(&path), Err(OwnerError::AlreadyOwned)));
    drop(next);
    fs::remove_dir_all(root).unwrap();
}

impl ProjectOwner {
    pub(crate) fn verify(&self) -> anyhow::Result<()> {
        // A case-only rename can change canonical spelling before switch().
        // Verify the credential at its published address throughout the move.
        anyhow::ensure!(
            self.advertised
                && read_record_at(&self.record_path)?.token == self.record.token
                && same_file::Handle::from_file(self._lock.0.try_clone()?)?
                    == same_file::Handle::from_path(
                        self.manifest_path.with_file_name(".eda/owner.lock")
                    )?,
            "Project owner changed. Reopen the project."
        );
        Ok(())
    }

    // The listener and directory lock live for the whole session. Rotate
    // credentials under the engine mutex before retiring the old record.
    pub(crate) fn stage_record(&self, path: &Path) -> anyhow::Result<(OwnerRecord, PathBuf)> {
        self.verify()?;
        let mut record = self.record.clone();
        record.token = Id::new_v4();
        record.manifest_path = path.to_owned();
        let dest = record_path(path)?;
        let temp = dest.with_extension(record.token.to_string());
        let mut f = File::create_new(&temp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        serde_json::to_writer(&mut f, &record)?;
        f.sync_all()?;
        drop(f);
        fs::rename(temp, &dest)?;
        Ok((record, dest))
    }
    pub(crate) fn switch(&mut self, (record, path): (OwnerRecord, PathBuf)) {
        if self.record_path != path {
            let _ = fs::remove_file(&self.record_path);
        }
        self.manifest_path = record.manifest_path.clone();
        self.record_path = path;
        self.record = record;
    }
}

#[test]
fn owner_verifies_published_record_until_rename_switch() -> anyhow::Result<()> {
    let root = std::env::temp_dir().join(format!("rename-{}", Id::new_v4()));
    let old = root.join("Source.cfproj");
    let new = root.join("source.cfproj");
    eda_format::project_io::save_all(&old, &eda_engine::fixture::project_only("Source"))?;
    let mut owner = ProjectOwner::acquire(&old, SessionMode::Visible)?;
    fs::rename(&old, &new)?;
    let staged = owner.stage_record(&new.canonicalize()?)?;
    owner.switch(staged);
    owner.verify()?;
    assert_eq!(read_record(&new)?, owner.record);
    let mut replacement = owner.record.clone();
    replacement.token = Id::new_v4();
    fs::write(&owner.record_path, serde_json::to_vec(&replacement)?)?;
    assert!(owner.verify().is_err());
    drop(owner);
    fs::remove_dir_all(root)?;
    Ok(())
}
