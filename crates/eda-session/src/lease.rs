use anyhow::{Context, Result, ensure};
use same_file::Handle;
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Arc,
};
pub fn normalized(path: &Path) -> PathBuf {
    path.canonicalize()
        .ok()
        .or_else(|| {
            path.parent()?
                .canonicalize()
                .ok()
                .map(|d| d.join(path.file_name().unwrap_or_default()))
        })
        .unwrap_or_else(|| path.into())
}

// Advisory desktop reservations survive replace-by-rename via the path key,
// and hard links via an independent identity key. Never lock native data
// (mandatory Windows locks would prevent reading it).
#[derive(Clone)]
pub struct Lease {
    pub path: PathBuf,
    pub identity: Option<Arc<Handle>>,
    _locks: Vec<Arc<Reservation>>,
}
// A forked process may briefly retain the same open file description
// before exec. Unlock when the last application owner drops, even if the
// OS still has another descriptor. Lease clones and replacement path
// reservations share this guard, not just the underlying file.
struct Reservation(File);

impl Drop for Reservation {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn lock(key: impl std::hash::Hash, write: bool) -> Result<Arc<Reservation>> {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    let folder = directories::BaseDirs::new()
        .context("User directory unavailable")?
        .data_local_dir()
        .join("copperfold/file-owners");
    std::fs::create_dir_all(&folder)?;
    let f = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join(format!("{:x}", h.finish())))?;
    if write {
        f.try_lock()
    } else {
        f.try_lock_shared()
    }
    .context("File is in use. Close its editor or project first.")?;
    Ok(Arc::new(Reservation(f)))
}
pub(crate) struct Recovery {
    _locks: Vec<Arc<Reservation>>,
    _files: std::collections::HashSet<Handle>,
}

/// A published copy and its staged name can be hard links. Reserve both
/// names, but acquire their shared file identity just once.
pub(crate) fn reserve_recovery(paths: &[PathBuf]) -> Result<Recovery> {
    let mut locks = vec![];
    let mut files = std::collections::HashSet::new();
    for path in paths {
        if let Ok(m) = path.symlink_metadata() {
            ensure!(m.is_file(), "Invalid recovery file");
        }
        let path = normalized(path);
        locks.push(lock(("path", &path), true)?);
        if path.try_exists()? {
            let handle = Handle::from_path(&path)?;
            if !files.contains(&handle) {
                locks.push(lock(("file", &handle), true)?);
                files.insert(handle);
            }
        }
    }
    // The identity and path locks span recovery. Windows cannot retire
    // the journal directory while its children have open data handles.
    #[cfg(windows)]
    files.clear();
    Ok(Recovery {
        _locks: locks,
        _files: files,
    })
}

// A visible desktop and its host share one process. The desktop lends its
// live free-file reservations only for the duration of a synchronous handoff.
static HANDOFF: std::sync::Mutex<Vec<Lease>> = std::sync::Mutex::new(Vec::new());
pub struct Handoff(Vec<PathBuf>);
impl Drop for Handoff {
    fn drop(&mut self) {
        HANDOFF
            .lock()
            .unwrap()
            .retain(|l| !self.0.contains(&l.path));
    }
}
impl Lease {
    pub fn lend(files: Vec<Self>) -> Result<Handoff> {
        let mut held = HANDOFF.lock().unwrap();
        ensure!(
            !files.iter().any(|f| held.iter().any(|l| l.path == f.path)),
            "File handoff in progress"
        );
        let guard = Handoff(files.iter().map(|l| l.path.clone()).collect());
        held.extend(files);
        Ok(guard)
    }
    pub fn member(path: &Path) -> Result<Self> {
        let path = normalized(path);
        if let Some(lease) = HANDOFF.lock().unwrap().iter().find(|l| {
            l.path == path
                && !l._locks.is_empty()
                && l.identity.as_deref() == Handle::from_path(&path).ok().as_ref()
        }) {
            return Ok(lease.clone());
        }
        Self::acquire(&path, false)
    }

    /// Display name only. No reservation exists before the first Save As.
    pub fn unnamed(name: String) -> Self {
        Self {
            path: name.into(),
            identity: None,
            _locks: vec![],
        }
    }
    pub fn acquire(path: &Path, write: bool) -> Result<Self> {
        let path = normalized(path);
        if write
            && !path
                .extension()
                .is_some_and(|s| eda_format::native::GROUP.matches(s))
        {
            for dir in path.ancestors().skip(1) {
                eda_engine::commands::rename::check_folder(dir)?;
            }
        }
        let mut locks = vec![lock(("path", &path), write)?];
        let identity = if path.try_exists()? {
            ensure!(path.is_file(), "Expected a regular file");
            let handle = Handle::from_path(&path)?;
            locks.push(lock(("file", &handle), write)?);
            Some(Arc::new(handle))
        } else {
            None
        };
        Ok(Self {
            path,
            identity,
            _locks: locks,
        })
    }
    // Drop shared reservations only while attempting promotion. A failed
    // promotion leaves an inspection snapshot, never a writable editor.
    pub fn promote(&mut self) -> Result<()> {
        self._locks.clear();
        match Self::acquire(&self.path, true) {
            Ok(writer) if writer.identity == self.identity => {
                *self = writer;
                Ok(())
            }
            Ok(_) => anyhow::bail!("File changed · reopen it or use Save As"),
            Err(err) => {
                if let Ok(reader) = Self::acquire(&self.path, false) {
                    self._locks = reader._locks;
                }
                Err(err)
            }
        }
    }
    pub fn inspect(path: &Path) -> Result<Self> {
        if let Ok(reader) = Self::acquire(path, false) {
            return Ok(reader);
        }
        Ok(Self {
            path: path.canonicalize()?,
            identity: Some(Arc::new(Handle::from_path(path)?)),
            _locks: vec![],
        })
    }
    pub fn saved(&self, file: &Path) -> Result<Self> {
        let h = Handle::from_path(file)?;
        Ok(Self {
            path: self.path.clone(),
            _locks: vec![self._locks[0].clone(), lock(("file", &h), true)?],
            identity: Some(Arc::new(h)),
        })
    }
    /// The project owner keeps shared reservations, which exclude free
    /// writers while permitting another inspection of the saved document.
    pub(crate) fn into_member(self) -> Result<Self> {
        for guard in &self._locks {
            #[cfg(windows)]
            guard.0.unlock()?;
            guard.0.try_lock_shared()?;
        }
        Ok(self)
    }
    pub fn matches(&self, path: &Path) -> bool {
        self.path == normalized(path)
            || self
                .identity
                .as_deref()
                .is_some_and(|h| Handle::from_path(path).is_ok_and(|x| x == *h))
            || same_file::is_same_file(&self.path, path).unwrap_or(false)
    }
}

#[cfg(unix)]
#[test]
fn final_lease_unlocks_path_and_identity_despite_inherited_descriptors() -> Result<()> {
    use std::{fs, thread};
    let root = std::env::temp_dir().join(format!("lease-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root)?;
    let path = root.join("symbols.edaschlib");
    let alias = root.join("alias.edaschlib");
    let staged = root.join("staged");
    File::create_new(&path)?;
    File::create_new(&staged)?;
    let first = Lease::acquire(&path, true)?;
    let saved = first.saved(&staged)?;
    fs::rename(&staged, &path)?;
    fs::hard_link(&path, &alias)?;
    drop(first);
    // try_clone duplicates the same open file description, like fork.
    let inherited = saved
        ._locks
        .iter()
        .map(|l| l.0.try_clone())
        .collect::<std::io::Result<Vec<_>>>()?;
    thread::scope(|scope| -> Result<()> {
        let editor = saved.clone();
        drop(saved);
        let contend = || {
            assert!(Lease::acquire(&path, true).is_err());
            assert!(Lease::acquire(&alias, true).is_err());
        };
        scope.spawn(contend).join().unwrap();
        drop(editor);
        let reopened = scope
            .spawn(|| Lease::acquire(&path, true))
            .join()
            .unwrap()?;
        drop(inherited);
        contend();
        drop(reopened);
        let mut reader = Lease::acquire(&path, false)?;
        let inherited = reader._locks[0].0.try_clone()?;
        reader.promote()?;
        drop(inherited);
        contend();
        Ok(())
    })?;
    fs::remove_dir_all(root)?;
    Ok(())
}

impl Lease {
    // The source already protects the physical identity. Reserve a distinct
    // destination name before installation, including on case-sensitive disks.
    pub fn destination(source: &Path, target: &Path) -> Result<Option<Self>> {
        ensure!(
            source.parent() == target.parent(),
            "Rename within one folder only"
        );
        if normalized(source) == normalized(target) {
            return Ok(None);
        }
        ensure!(!target.try_exists()?, "Destination occupied");
        Ok(Some(Self::member(target)?))
    }
}
