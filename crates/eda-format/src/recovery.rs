//! The recovery index lives in the user's profile. A project cannot supply
//! paths for cleanup. An unindexed file is never adopted or deleted.
use crate::history::{publish_bytes, sync_parent};
use anyhow::{Context, Result, ensure};
use eda_model::Id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub backup: Backup,
    pub history: History,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    pub enabled: bool,
    pub minutes: u32,
    pub versions: u8,
    pub path: String,
}
impl Default for Backup {
    fn default() -> Self {
        Self {
            enabled: false,
            minutes: 30,
            versions: 5,
            path: String::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub days: u8,
    pub autosaves: bool,
    pub global: bool,
    pub path: String,
}
impl Default for History {
    fn default() -> Self {
        Self {
            days: 7,
            autosaves: false,
            global: false,
            path: String::new(),
        }
    }
}
pub fn profile() -> Result<PathBuf> {
    Ok(
        directories::ProjectDirs::from("org", "Copperfold", "Copperfold")
            .context("No configuration directory")?
            .config_dir()
            .to_owned(),
    )
}
fn resolve(path: &str, default: &str) -> Result<PathBuf> {
    if path.is_empty() {
        Ok(profile()?.join(default))
    } else {
        Ok(path.into())
    }
}
impl Policy {
    pub fn load() -> Result<Self> {
        #[derive(Deserialize, Default)]
        struct Settings {
            #[serde(default)]
            recovery: Policy,
        }
        let p = profile()?.join("preferences.json");
        let policy = if p.try_exists()? {
            serde_json::from_slice::<Settings>(&fs::read(p)?)?.recovery
        } else {
            Self::default()
        };
        policy.ranges()?;
        Ok(policy)
    }
    pub fn recovery(&self) -> Result<PathBuf> {
        resolve(&self.backup.path, "Recovery")
    }
    pub fn repository(&self) -> Result<PathBuf> {
        resolve(&self.history.path, "Repository")
    }
    fn ranges(&self) -> Result<()> {
        ensure!(
            (1..=10).contains(&self.history.days)
                && (1..=10).contains(&self.backup.versions)
                && self.backup.minutes > 0,
            "Use 1–10 days, 1–10 versions and at least one minute"
        );
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        self.ranges()?;
        for (enabled, path) in [
            (self.backup.enabled, self.recovery()?),
            (self.history.global, self.repository()?),
        ] {
            if enabled {
                safe(&path)?;
                ensure!(
                    !path.try_exists()? || path.is_dir(),
                    "Not a folder: {}",
                    path.display()
                );
            }
        }
        Ok(())
    }
}
pub fn safe(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Use an absolute path without '..': {}",
        path.display()
    );
    for p in path.ancestors() {
        match p.symlink_metadata() {
            Ok(m) => {
                ensure!(!m.is_symlink(), "Link in recovery path: {}", p.display());
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(
                        m.file_attributes() & 0x400 == 0,
                        "Reparse point in recovery path"
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn folder(dir: &Path) -> Result<()> {
    safe(dir)?;
    if !dir.try_exists()? {
        fs::create_dir_all(dir)?;
        safe(dir)?;
        for p in dir.ancestors().take_while(|p| p.parent().is_some()) {
            sync_parent(p)?;
        }
    }
    Ok(())
}
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_nanos()
        .try_into()?)
}
thread_local! {static WARNINGS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};}
pub fn warn(message: String) {
    eprintln!("{message}");
    WARNINGS.with_borrow_mut(|w| {
        if w.len() < 64 {
            w.push(message)
        }
    })
}
pub fn warnings() -> Vec<String> {
    WARNINGS.take()
}

#[derive(Clone, Debug)]
pub struct Source {
    pub project: Option<PathBuf>,
    pub path: PathBuf,
    pub id: Id,
    pub revision: u64,
}
impl Source {
    pub fn key(&self) -> String {
        let owner = self.project.as_ref().unwrap_or(&self.path);
        format!(
            "{}-{}-{}",
            if self.project.is_some() {
                "project"
            } else {
                "free"
            },
            digest(owner.as_os_str().as_encoded_bytes()),
            self.id
        )
    }
    pub fn leaf(&self) -> Result<&str> {
        let name = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid recovery filename")?;
        ensure!(
            !name.contains(['/', '\\', ':', '\0']) && name != "." && name != "..",
            "Unsafe archive name"
        );
        Ok(name)
    }
    pub fn numbered(&self, number: u64) -> Result<String> {
        let (stem, ext) = self.leaf()?.rsplit_once('.').context("Missing extension")?;
        Ok(format!("{stem}.~({number}).{ext}"))
    }
    fn destination(&self, p: &Policy) -> Result<PathBuf> {
        if let Some(project) = &self.project {
            let root = project.parent().context("Missing parent")?;
            let dir = if p.history.global {
                p.repository()?
                    .join(digest(project.as_os_str().as_encoded_bytes()))
            } else {
                root.join("History")
            };
            Ok(dir.join(
                self.path
                    .parent()
                    .context("Missing folder")?
                    .strip_prefix(root)?,
            ))
        } else {
            let base = if p.history.global {
                p.repository()?
            } else {
                profile()?.join("History")
            };
            Ok(base.join(self.key()))
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    labels: std::collections::BTreeMap<PathBuf, String>,
    #[serde(default)]
    retired: Vec<Version>,
    sequence: u64,
    versions: Vec<Version>,
}
#[derive(Serialize, Deserialize)]
struct Version {
    event: Option<Id>,
    sequence: u64,
    time: u64,
    revision: u64,
    name: String,
    archive: PathBuf,
    content: String,
    zip_digest: String,
    size: u64,
    native: PathBuf,
    auto: bool,
    label: Option<String>,
    pending: bool,
}

fn package(name: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer.start_file(
        name,
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default()),
    )?;
    writer.write_all(bytes)?;
    Ok(writer.finish()?.into_inner())
}
fn verify(zip: &[u8], v: &Version) -> Result<Vec<u8>> {
    ensure!(digest(zip) == v.zip_digest, "Archive changed");
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))?;
    ensure!(archive.len() == 1, "Expected exactly one document");
    let mut entry = archive.by_index(0)?;
    ensure!(
        entry.is_file()
            && !entry.is_symlink()
            && entry.name_raw() == v.name.as_bytes()
            && entry.enclosed_name().as_deref() == Some(Path::new(&v.name))
            && !v.name.contains(['/', '\\', ':', '\0'])
            && entry.size() == v.size,
        "Invalid archive member"
    );
    let mut bytes = Vec::new();
    (&mut entry)
        .take(v.size.saturating_add(1))
        .read_to_end(&mut bytes)?;
    ensure!(digest(&bytes) == v.content, "Extracted content changed");
    Ok(bytes)
}
/// Publish only to an unused name. A crash between publication and the
/// index update is reconciled by both digests on the next attempt.
fn publish(v: &mut Version) -> Result<()> {
    let path = &v.archive;
    safe(path)?;
    if !path.try_exists()? {
        safe(&v.native)?;
        let bytes = fs::read(&v.native)?;
        ensure!(digest(&bytes) == v.content, "Recovery source changed");
        let zip = package(&v.name, &bytes)?;
        verify(&zip, v)?;
        let dir = path.parent().context("Missing folder")?;
        folder(dir)?;
        let tmp = dir.join(format!("{}.pending", Id::new_v4()));
        let mut file = fs::File::create_new(&tmp)?;
        let result = (|| -> Result<()> {
            file.write_all(&zip)?;
            file.sync_all()?;
            drop(file);
            verify(&fs::read(&tmp)?, v)?;
            safe(path)?;
            fs::hard_link(&tmp, path)?;
            sync_parent(path)?;
            Ok(())
        })();
        let _ = fs::remove_file(tmp);
        result?;
    }
    verify(&fs::read(path)?, v)?;
    v.pending = false;
    Ok(())
}
fn expire(index: &mut Index, time: u64, days: u8) -> Result<()> {
    let mut ordinary = 0;
    let mut expired = vec![];
    for (i, v) in index.versions.iter().enumerate().rev() {
        if v.pending {
            continue;
        }
        if !v.auto {
            ordinary += 1;
        }
        if (!v.auto && ordinary <= 10)
            || v.label.is_some()
            || time.saturating_sub(v.time) <= u64::from(days) * 86_400_000_000_000
        {
            continue;
        }
        safe(&v.archive)?;
        if v.archive.try_exists()? {
            let handle = same_file::Handle::from_path(&v.archive)?;
            verify(&fs::read(&v.archive)?, v)
                .with_context(|| format!("Preserved changed {}", v.archive.display()))?;
            safe(&v.archive)?;
            ensure!(
                handle == same_file::Handle::from_path(&v.archive)?,
                "Archive changed"
            );
            fs::remove_file(&v.archive)?;
        }
        expired.push(i);
    }
    for i in expired {
        let v = index.versions.remove(i);
        if !v.auto {
            index.retired.push(v);
        }
    }
    Ok(())
}
// On Unix a concurrent process launch can inherit the open file description
// until exec, even with close-on-exec. Closing our descriptor alone may leave
// the next save contending with our own completed write.
struct IndexLock(fs::File);

impl IndexLock {
    fn acquire(file: fs::File) -> Result<Self> {
        file.try_lock()?;
        Ok(Self(file))
    }
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn record(source: &Source, native: &Path, event: Option<Id>, p: &Policy, time: u64) -> Result<()> {
    let auto = event.is_some();
    let dir = profile()?.join("HistoryIndex").join(source.key());
    folder(&dir)?;
    let lock = dir.join("lock");
    safe(&lock)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)?;
    let _guard = IndexLock::acquire(lock)?;
    let file = dir.join("versions.json");
    safe(&file)?;
    let mut index: Index = if file.try_exists()? {
        serde_json::from_slice(&fs::read(&file)?)?
    } else {
        Index::default()
    };
    let save = |index: &Index| -> Result<()> {
        publish_bytes(&file, &serde_json::to_vec_pretty(index)?)?;
        Ok(())
    };
    safe(native)?;
    let bytes = fs::read(native)?;
    let content = digest(&bytes);
    if !index.versions.iter().any(|v| {
        v.content == content
            && v.auto == auto
            && (if auto {
                v.event == event
            } else {
                v.native == native
            })
    }) {
        let dest = source.destination(p)?;
        let path = loop {
            index.sequence = index
                .sequence
                .checked_add(1)
                .context("Sequence exhausted")?;
            let mut name = source.numbered(index.sequence)?;
            if auto {
                name = format!("AutoSave-{time}-{name}");
            }
            let path = dest.join(format!("{name}.Zip"));
            if path.symlink_metadata().is_err() {
                break path;
            }
        };
        let name = source.leaf()?.to_owned();
        let zip_digest = digest(&package(&name, &bytes)?);
        index.versions.push(Version {
            event,
            sequence: index.sequence,
            time,
            revision: source.revision,
            name,
            archive: path,
            content,
            zip_digest,
            size: bytes.len() as u64,
            native: native.to_owned(),
            auto,
            label: if auto {
                None
            } else {
                timeline::provenance(native)?
            },
            pending: true,
        });
        save(&index)?;
    }
    if auto
        && let Some(v) = index
            .versions
            .iter_mut()
            .find(|v| v.pending && v.event == event)
    {
        v.native = native.to_owned();
    }
    let mut failures = vec![];
    for v in index.versions.iter_mut().filter(|v| v.pending) {
        if let Err(e) = publish(v) {
            failures.push(format!("{}: {e:#}", v.archive.display()));
        }
    }
    save(&index)?;
    ensure!(failures.is_empty(), "{}", failures.join("\n"));
    expire(&mut index, time, p.history.days)?;
    save(&index)
}
/// Only unlink a previously published, now expired, unlabelled native copy.
/// Unindexed backups (including legacy archives and interrupted operations)
/// have no proof of eligibility. Keep them for manual inspection.
pub(crate) fn prune_native(source: &Source, dir: &Path) -> Result<()> {
    if dir.ancestors().any(|root| {
        root.join(".eda/save-all.intent")
            .try_exists()
            .unwrap_or(true)
    }) {
        return Ok(());
    }
    let index_dir = profile()?.join("HistoryIndex").join(source.key());
    let file = index_dir.join("versions.json");
    safe(&file)?;
    if !file.try_exists()? {
        return Ok(());
    }
    let lock = index_dir.join("lock");
    safe(&lock)?;
    let lock = fs::File::options().write(true).open(lock)?;
    let _guard = IndexLock::acquire(lock)?;
    let mut index: Index = serde_json::from_slice(&fs::read(&file)?)?;
    let time = now()?;
    let mut changed = false;
    for i in (0..index.retired.len()).rev() {
        let v = &index.retired[i];
        if v.auto
            || v.label.is_some()
            || v.pending
            || v.native.parent() != Some(dir)
            || time.saturating_sub(v.time) <= 30 * 86_400_000_000_000
        {
            continue;
        }
        safe(&v.native)?;
        if v.native.try_exists()? {
            let handle = same_file::Handle::from_path(&v.native)?;
            ensure!(
                digest(&fs::read(&v.native)?) == v.content,
                "Changed native history at {}",
                v.native.display()
            );
            safe(&v.native)?;
            ensure!(
                same_file::Handle::from_path(&v.native)? == handle,
                "Replaced native history at {}",
                v.native.display()
            );
            fs::remove_file(&v.native)?;
        }
        index.retired.remove(i);
        changed = true;
    }
    if changed {
        publish_bytes(&file, &serde_json::to_vec_pretty(&index)?)?;
    }
    Ok(())
}
/// The native marker survives an unavailable user profile. Store the original
/// project-relative member name, never a destination or absolute path.
#[derive(Serialize, Deserialize)]
struct Retry {
    owner: String,
    order: u64,
    #[serde(default)]
    after: u64,
    member: Option<PathBuf>,
    revision: u64,
    time: u64,
    content: String,
}
impl Retry {
    fn original(&self, owner: &Source) -> Result<Source> {
        ensure!(self.owner == owner.key(), "Wrong recovery owner");
        let mut source = owner.clone();
        source.revision = self.revision;
        match (&owner.project, &self.member) {
            (Some(project), Some(relative)) => {
                for part in relative.components() {
                    let std::path::Component::Normal(name) = part else {
                        anyhow::bail!("Unsafe retry member");
                    };
                    let name = name.to_str().context("Invalid retry member encoding")?;
                    ensure!(
                        !name.contains(['\\', ':', '\0'])
                            && !name.ends_with(['.', ' '])
                            && !name.eq_ignore_ascii_case(".eda")
                            && !name.eq_ignore_ascii_case(".git"),
                        "Unsafe retry member"
                    );
                }
                ensure!(
                    relative.extension().is_some()
                        && crate::native::same_type(relative, &owner.path),
                    "Wrong retry file type"
                );
                source.path = project
                    .parent()
                    .context("Missing project folder")?
                    .join(relative);
            }
            (None, None) => {}
            _ => anyhow::bail!("Invalid retry owner type"),
        }
        source.leaf()?;
        Ok(source)
    }
}

fn contended(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<fs::TryLockError>(),
        Some(fs::TryLockError::WouldBlock)
    )
}

/// Retry only lock contention. The replay operation is idempotent, so it can
/// release all locks between attempts and pick up newly queued predecessors.
fn retry_busy<T>(budget: Duration, mut f: impl FnMut() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    let mut delay = Duration::from_millis(1);
    loop {
        match f() {
            Err(e) if contended(&e) && start.elapsed() < budget => {
                std::thread::sleep(delay.min(budget.saturating_sub(start.elapsed())));
                delay = (delay * 2).min(Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

/// Keep the short allocation lock separate from the replay lock. New free
/// saves never wait for compression or a slow global repository.
fn retry_directory(source: &Source) -> Result<PathBuf> {
    let owner = source.project.as_ref().unwrap_or(&source.path);
    let dir = owner
        .parent()
        .context("Missing owner directory")?
        .join(".eda/history-retry")
        .join(source.key());
    folder(&dir)?;
    Ok(dir)
}
fn retry_lock(source: &Source, name: &str) -> Result<(fs::File, PathBuf)> {
    let dir = retry_directory(source)?;
    let file = dir.join(name);
    safe(&file)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file)?;
    lock.try_lock()?;
    Ok((lock, dir))
}

pub struct Ticket {
    source: Source,
    native: PathBuf,
    recorded: bool,
}
impl Ticket {
    pub fn queue(source: Source, native: PathBuf, bytes: &[u8]) -> Self {
        let marker = native.with_extension("retry");
        let write = || -> Result<()> {
            let member = source
                .project
                .as_ref()
                .map(|project| -> Result<PathBuf> {
                    Ok(source
                        .path
                        .strip_prefix(project.parent().context("Missing project folder")?)?
                        .to_owned())
                })
                .transpose()?;
            let content = digest(bytes);
            let allocation = retry_busy(Duration::from_millis(12), || {
                retry_lock(&source, "queue.lock")
            });
            let (guard, dir) = match allocation {
                Ok((lock, dir)) => (Some(lock), dir),
                Err(e) if source.project.is_none() && contended(&e) => {
                    (None, retry_directory(&source)?)
                }
                Err(e) => return Err(e),
            };
            let read = |counter: &Path| -> Result<u64> {
                safe(counter)?;
                Ok(if counter.try_exists()? {
                    serde_json::from_slice(&fs::read(counter)?)?
                } else {
                    0
                })
            };
            let counter = dir.join("sequence");
            let last = read(&counter)?;
            let advance = |file: &Path, n: u64| -> Result<u64> {
                let next = n.checked_add(1).context("Retry sequence exhausted")?;
                publish_bytes(file, &serde_json::to_vec(&next)?)?;
                Ok(next)
            };
            // The free document lease serializes saves. If replay holds the
            // allocation lock, append after the last issued order without
            // touching its protected counter. This also survives a restart.
            let (order, after) = if guard.is_some() {
                (advance(&counter, last)?, 0)
            } else {
                let file = dir.join("deferred-sequence");
                (last, advance(&file, read(&file)?)?)
            };
            let data = Retry {
                owner: source.key(),
                order,
                after,
                member,
                revision: source.revision,
                time: now()?,
                content,
            };
            data.original(&source)?;
            // A concurrent replay must never see a partially written marker.
            let temp = marker.with_extension(format!("{}.pending", Id::new_v4()));
            let mut f = fs::File::create_new(&temp)?;
            let result = (|| -> Result<()> {
                f.write_all(&serde_json::to_vec(&data)?)?;
                f.sync_all()?;
                drop(f);
                fs::hard_link(&temp, &marker)?;
                sync_parent(&marker)?;
                Ok(())
            })();
            let _ = fs::remove_file(temp);
            result?;
            Ok(())
        };
        // Allocation runs inline with Save. Never wait indefinitely on a
        // foreign writer. Compression and longer retries belong to the worker.
        let result = write();
        if let Err(e) = &result {
            warn(format!(
                "Saved {}. Cannot persist Local History retry {}: {e:#}. Keep {}",
                source.path.display(),
                marker.display(),
                native.display()
            ));
        }
        Self {
            source,
            native,
            recorded: result.is_ok(),
        }
    }

    pub fn finish(self) {
        self.finish_with_budget(Duration::from_millis(12));
    }

    /// For the free-document worker only. Never run this on the UI thread.
    pub fn finish_background(self) {
        self.finish_with_budget(Duration::from_secs(1));
    }

    fn finish_with_budget(self, budget: Duration) {
        if let Err(e) = retry_busy(budget, || self.replay(budget)) {
            warn(format!(
                "Saved {}. Local History warning: {e:#}. Native version retained at {}. Pending copies retry on a later save.",
                self.source.path.display(),
                self.native.display()
            ));
        }
    }

    fn replay(&self, budget: Duration) -> Result<()> {
        let policy = Policy::load()?;
        let dir = self
            .native
            .parent()
            .context("Missing native archive directory")?;
        safe(dir)?;
        if !self.recorded {
            record(&self.source, &self.native, None, &policy, now()?)?;
            return prune_native(&self.source, dir);
        }
        // A competing worker can be processing an entire queue of durable
        // writes, much slower than the individual index and allocation locks.
        let (_replay, _) = retry_busy(budget * 5, || retry_lock(&self.source, "replay.lock"))?;
        let mut failures = vec![];
        let mut pending = vec![];
        let markers = {
            let (_allocation, _) = retry_lock(&self.source, "queue.lock")?;
            fs::read_dir(dir)?
                .map(|item| item.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()?
        };
        for marker in markers {
            if marker.extension().is_none_or(|e| e != "retry") {
                continue;
            }
            let read = || -> Result<_> {
                safe(&marker)?;
                let handle = same_file::Handle::from_path(&marker)?;
                let json = fs::read(&marker)?;
                let ticket: Retry = serde_json::from_slice(&json)?;
                Ok((ticket, json, handle))
            };
            match read() {
                Ok((ticket, json, handle)) if ticket.owner == self.source.key() => {
                    pending.push((ticket, marker, json, handle))
                }
                Ok(_) => {}
                Err(e) => failures.push(format!("{}: {e:#}", marker.display())),
            }
        }
        pending.sort_by_key(|(ticket, ..)| (ticket.order, ticket.after));
        for (ticket, marker, json, handle) in pending {
            let attempt = || -> Result<()> {
                let source = ticket.original(&self.source)?;
                let native = marker.with_extension("bak");
                safe(&native)?;
                ensure!(
                    digest(&fs::read(&native)?) == ticket.content,
                    "Native predecessor changed"
                );
                record(&source, &native, None, &policy, ticket.time)?;
                safe(&marker)?;
                ensure!(
                    json == fs::read(&marker)? && same_file::Handle::from_path(&marker)? == handle,
                    "Retry record changed"
                );
                fs::remove_file(&marker)?;
                sync_parent(&marker)?;
                Ok(())
            };
            if let Err(e) = attempt() {
                // A later ticket must not overtake this predecessor.
                if contended(&e) {
                    return Err(e);
                }
                failures.push(format!("{}: {e:#}", marker.display()));
            }
        }
        ensure!(failures.is_empty(), "{}", failures.join("\n"));
        prune_native(&self.source, dir)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Slot {
    #[serde(default = "Id::new_v4")]
    event: Id,
    pub original: PathBuf,
    pub project: Option<PathBuf>,
    pub id: Id,
    pub revision: u64,
    pub time: u64,
    pub order: u64,
    pub path: PathBuf,
    pub digest: String,
    pub companions: Vec<PathBuf>,
    pub pending: bool,
}
impl Slot {
    pub fn read(&self) -> Result<Vec<u8>> {
        safe(&self.path)?;
        let bytes = fs::read(&self.path)?;
        ensure!(
            digest(&bytes) == self.digest,
            "Backup missing or changed: {}",
            self.path.display()
        );
        Ok(bytes)
    }
    pub fn extract(&self, destination: &Path) -> Result<()> {
        let data = self.read()?;
        safe(destination)?;
        ensure!(
            destination != self.original
                && !destination
                    .as_os_str()
                    .eq_ignore_ascii_case(self.original.as_os_str()),
            "Choose a fresh location outside the original document path"
        );
        ensure!(
            crate::native::same_type(destination, &self.original),
            "Keep the original file extension"
        );
        let mut f = fs::File::create_new(destination)?;
        f.write_all(&data)?;
        f.sync_all()?;
        sync_parent(destination)?;
        ensure!(fs::read(destination)? == data, "Extracted file changed");
        Ok(())
    }
}
/// Metadata is isolated by session as well as original owner. No prior
/// session is ever resumed as a writer, even following a crash.
pub struct Rotation {
    writer: Id,
    order: u64,
    retries: Vec<Slot>,
    relocated: std::collections::BTreeMap<PathBuf, PathBuf>,
    slots: std::collections::BTreeMap<PathBuf, Slot>,
}
impl Default for Rotation {
    fn default() -> Self {
        Self {
            writer: Id::new_v4(),
            order: 0,
            retries: vec![],
            relocated: Default::default(),
            slots: Default::default(),
        }
    }
}
impl Rotation {
    fn save(&self) -> Result<()> {
        self.save_with(None)
    }
    // Keep both possible contents discoverable over the rename boundary.
    // Recovery accepts only the digest currently present at the slot path.
    fn save_with(&self, next: Option<&Slot>) -> Result<()> {
        let dir = profile()?.join("RecoveryIndex");
        folder(&dir)?;
        publish_bytes(
            &dir.join(format!("{}.json", self.writer)),
            &serde_json::to_vec(
                &self
                    .slots
                    .values()
                    .chain(&self.retries)
                    .chain(next)
                    .collect::<Vec<_>>(),
            )?,
        )?;
        Ok(())
    }
    pub fn retry(&mut self, p: &Policy) -> Result<()> {
        let mut failures = vec![];
        for slot in self
            .retries
            .iter_mut()
            .chain(self.slots.values_mut())
            .filter(|s| s.pending)
        {
            let source = Source {
                project: slot.project.clone(),
                path: slot.original.clone(),
                id: slot.id,
                revision: slot.revision,
            };
            match slot
                .read()
                .and_then(|_| record(&source, &slot.path, Some(slot.event), p, slot.time))
            {
                Ok(()) => slot.pending = false,
                Err(e) => failures.push(format!(
                    "Backup retained at {}. Local History warning: {e:#}",
                    slot.path.display()
                )),
            }
        }
        self.retries.retain(|slot| {
            if slot.pending {
                return true;
            }
            if slot.read().is_ok() {
                let _ = fs::remove_file(&slot.path);
            }
            false
        });
        self.save()?;
        ensure!(failures.is_empty(), "{}", failures.join("\n"));
        Ok(())
    }
    pub fn backup(
        &mut self,
        source: &Source,
        bytes: &[u8],
        companions: Vec<PathBuf>,
        p: &Policy,
        time: u64,
        current: impl Fn() -> bool,
    ) -> Result<Option<PathBuf>> {
        p.ranges()?;
        if !p.backup.enabled {
            return Ok(None);
        }
        let base = p
            .recovery()?
            .join(self.writer.to_string())
            .join(source.key());
        let mut dir = self.relocated.get(&base).unwrap_or(&base).clone();
        folder(&dir)?;
        for i in 1..=p.backup.versions {
            let path = dir.join(source.numbered(i.into())?);
            let suspect = match self.slots.get(&path) {
                Some(entry) => entry.read().is_err(),
                None => path.symlink_metadata().is_ok(),
            };
            if suspect {
                warn(format!(
                    "Preserved occupied or damaged recovery slot {}. Continuing in a new folder.",
                    path.display()
                ));
                dir = base.join(Id::new_v4().to_string());
                folder(&dir)?;
                self.relocated.insert(base, dir.clone());
                break;
            }
        }
        let mut paths = (1..=p.backup.versions)
            .map(|i| source.numbered(i.into()).map(|n| dir.join(n)))
            .collect::<Result<Vec<_>>>()?;
        let retain = paths.clone();
        paths.sort_by_key(|path| self.slots.get(path).map(|s| s.order));
        let hash = digest(bytes);
        let latest = self
            .slots
            .values()
            .filter(|s| s.path.parent() == Some(&dir) && s.original == source.path)
            .max_by_key(|s| s.order);
        let unchanged = latest
            .is_some_and(|s| s.digest == hash && retain.contains(&s.path) && s.read().is_ok());
        let result = if unchanged {
            None
        } else {
            let path = paths.first().context("No slots")?.to_owned();

            // A failed optional copy cannot hold up rotation. Give its
            // retry a private source before replacing this slot.
            if let Some(slot) = self.slots.get_mut(&path)
                && slot.pending
            {
                let pending = profile()?
                    .join("RecoveryIndex")
                    .join(self.writer.to_string())
                    .join(slot.order.to_string());
                folder(&pending)?;
                let copy = pending.join(path.file_name().context("Missing name")?);
                let data = slot.read()?;
                publish_bytes(&copy, &data)?;
                let mut retry = slot.clone();
                retry.path = copy;
                retry.read()?;
                self.retries.push(retry);
                slot.pending = false;
                self.save()?;
            }
            let next = Slot {
                event: Id::new_v4(),
                original: source.path.clone(),
                project: source.project.clone(),
                id: source.id,
                revision: source.revision,
                time,
                order: self.order + 1,
                path: path.clone(),
                digest: hash,
                companions,
                pending: p.history.autosaves,
            };
            let old = self.slots.get(&path);
            let check = || -> Result<()> {
                safe(&path)?;
                if let Some(entry) = old {
                    ensure!(
                        !entry.pending,
                        "Retry pending history first: {}",
                        path.display()
                    );
                    if path.try_exists()? {
                        entry.read()?;
                    }
                } else {
                    ensure!(
                        !path.try_exists()?,
                        "Occupied recovery slot: {}",
                        path.display()
                    );
                }
                Ok(())
            };
            check()?;
            let tmp = dir.join(format!("{}.pending", Id::new_v4()));
            let mut out = fs::File::create_new(&tmp)?;
            let publish = (|| -> Result<()> {
                out.write_all(bytes)?;
                out.sync_all()?;
                drop(out);
                ensure!(fs::read(&tmp)? == bytes, "Staged backup changed");
                self.save_with(Some(&next))?;
                ensure!(current(), "Editor changed. Backup will retry.");
                check()?;
                if old.is_some() {
                    fs::rename(&tmp, &path)?
                } else {
                    fs::hard_link(&tmp, &path)?
                }
                sync_parent(&path)?;
                Ok(())
            })();
            let _ = fs::remove_file(tmp);
            publish?;
            self.order += 1;
            self.slots.insert(path.clone(), next);
            self.save()?;
            Some(path)
        };
        let obsolete = self
            .slots
            .values()
            .filter(|s| {
                s.path.parent() == Some(&dir)
                    && s.original == source.path
                    && !s.pending
                    && !retain.contains(&s.path)
            })
            .map(|s| s.path.clone())
            .collect::<Vec<_>>();
        for path in obsolete {
            let slot = &self.slots[&path];
            ensure!(current(), "Owner changed");
            slot.read()?;
            fs::remove_file(&path)?;
            self.slots.remove(&path);
        }
        self.save()?;
        Ok(result)
    }
}
pub fn catalog() -> Result<Vec<Slot>> {
    let (slots, issues) = catalog_report()?;
    for issue in issues {
        warn(issue);
    }
    Ok(slots)
}
pub fn catalog_report() -> Result<(Vec<Slot>, Vec<String>)> {
    let dir = profile()?.join("RecoveryIndex");
    let mut slots = vec![];
    let mut issues = vec![];
    if dir.try_exists()? {
        safe(&dir)?;
        for item in fs::read_dir(dir)? {
            let file = item?.path();
            if !file.extension().is_some_and(|x| x == "json") {
                continue;
            }
            let read = || -> Result<Vec<Slot>> {
                safe(&file)?;
                Ok(serde_json::from_slice(&fs::read(&file)?)?)
            };
            match read() {
                Err(e) => issues.push(format!(
                    "Unreadable recovery index {}: {e:#}",
                    file.display()
                )),
                Ok(entries) => {
                    let mut by_path = std::collections::BTreeMap::<PathBuf, Vec<Slot>>::new();
                    for s in entries {
                        by_path.entry(s.path.clone()).or_default().push(s);
                    }
                    for (path, mut choices) in by_path {
                        choices.sort_by_key(|s| std::cmp::Reverse(s.order));
                        if let Some(s) = choices.into_iter().find(|s| s.read().is_ok()) {
                            slots.push(s)
                        } else {
                            issues.push(format!(
                                "Missing or changed recovery file: {}",
                                path.display()
                            ));
                        }
                    }
                }
            }
        }
        slots.sort_by_key(|s| std::cmp::Reverse((s.time, s.order)));
    }
    Ok((slots, issues))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<(PathBuf, Source, Policy)> {
        let dir = std::env::temp_dir()
            .canonicalize()?
            .join(Id::new_v4().to_string());
        fs::create_dir(&dir)?;
        let source = Source {
            project: Some(dir.join("Owner.edaproj")),
            path: dir.join("sheet.edasch"),
            id: Id::new_v4(),
            revision: 4,
        };
        let mut p = Policy::default();
        p.backup.enabled = true;
        p.backup.path = dir.join("Recovery").display().to_string();
        Ok((dir, source, p))
    }
    #[test]
    fn rotation_is_private_fenced_and_restart_readable() -> Result<()> {
        let (dir, source, mut p) = setup()?;
        let mut r = Rotation::default();
        for n in 0..11u8 {
            let slot = r.backup(&source, &[n], vec![], &p, 55, || true)?.unwrap();
            assert_eq!(
                slot.file_name().unwrap().to_str().unwrap(),
                source.numbered((n % 5 + 1).into())?
            );
            assert!(r.backup(&source, &[n], vec![], &p, 55, || true)?.is_none());
        }
        assert_eq!(r.slots.len(), 5);
        let extra = r.slots.keys().next().unwrap().with_file_name("mine");
        fs::write(&extra, b"keep")?;
        p.backup.versions = 1;
        let path = r.backup(&source, &[11], vec![], &p, 54, || true)?.unwrap();
        assert_eq!(r.slots.len(), 1);
        assert!(r.backup(&source, &[12], vec![], &p, 56, || false).is_err());
        assert_eq!(fs::read(&path)?, [11]);
        let prior = catalog()?.into_iter().find(|s| s.path == path).unwrap();
        assert_eq!(prior.read()?, [11]);
        assert_eq!(fs::read(extra)?, b"keep");
        let mut next = Rotation::default();
        let new = next
            .backup(&source, &[12], vec![], &p, 57, || true)?
            .unwrap();
        assert_ne!(path, new);
        fs::write(&new, [])?;
        let fresh = next
            .backup(&source, &[13], vec![], &p, 58, || true)?
            .unwrap();
        assert_ne!(fresh, new);
        assert!(fs::read(new)?.is_empty());
        assert_eq!(fs::read(fresh)?, [13]);
        assert!(prior.extract(&source.path).is_err());
        assert_eq!(prior.read()?, [11]);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn archive_retries_retains_labels_and_respects_repository_switch() -> Result<()> {
        let (dir, source, mut p) = setup()?;
        for days in [0, 1, 10, 11] {
            p.history.days = days;
            assert_eq!(p.validate().is_ok(), matches!(days, 1 | 10));
        }
        p.history.days = 1;
        let history = dir.join("History");
        let first = history.join("sheet.~(1).edasch.Zip");
        fs::create_dir(&history)?;
        fs::write(&first, b"keep")?;
        for i in 0..14 {
            let native = dir.join(format!("{i}.bak"));
            fs::write(&native, [i % 2])?;
            record(&source, &native, None, &p, 100)?;
        }
        assert_eq!(history.read_dir()?.count(), 15);
        let index = profile()?
            .join("HistoryIndex")
            .join(source.key())
            .join("versions.json");
        let mut ledger: Index = serde_json::from_slice(&fs::read(&index)?)?;
        ledger.versions[0].label = Some("production".into());
        publish_bytes(&index, &serde_json::to_vec(&ledger)?)?;
        let global = dir.join("global");
        p.history.global = true;
        p.history.path = global.display().to_string();
        fs::write(&global, [])?;
        let native = dir.join("previous.bak");
        fs::write(&native, b"previous")?;
        assert!(record(&source, &native, None, &p, 1).is_err());
        fs::remove_file(global)?;
        record(&source, &native, None, &p, 2)?;
        let ledger: Index = serde_json::from_slice(&fs::read(&index)?)?;
        assert_eq!(ledger.sequence, 16);
        let v = ledger.versions.last().unwrap();
        assert_eq!(verify(&fs::read(&v.archive)?, v)?, b"previous");
        let mut broken = fs::read(&v.archive)?;
        broken.pop();
        assert!(verify(&broken, v).is_err());
        p.history.global = false;
        record(
            &source,
            &native,
            Some(Id::new_v4()),
            &p,
            2 * 86_400_000_000_000,
        )?;
        let ledger: Index = serde_json::from_slice(&fs::read(&index)?)?;
        assert_eq!(ledger.versions.len(), 12);
        assert_eq!(ledger.versions[0].label.as_deref(), Some("production"));
        assert_eq!(fs::read(first)?, b"keep");
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn completed_history_write_releases_lock_before_inherited_descriptor_closes() -> Result<()> {
        let (dir, source, mut p) = setup()?;
        p.backup.versions = 1;
        p.history.autosaves = true;
        let key = profile()?.join("HistoryIndex").join(source.key());
        fs::create_dir_all(&key)?;
        let guard = IndexLock::acquire(fs::File::create_new(key.join("lock"))?)?;
        // A duplicate descriptor shares the open file description just as
        // a child does between fork and exec.
        let inherited = guard.0.try_clone()?;
        let mut rotation = Rotation::default();
        let slot = rotation
            .backup(&source, b"saved", vec![], &p, 100, || true)?
            .unwrap();
        assert!(rotation.retry(&p).is_err());
        assert!(!key.join("versions.json").try_exists()?);
        assert_eq!(fs::read(slot)?, b"saved");
        drop(guard);
        rotation.retry(&p)?;
        drop(inherited);
        rotation.retry(&p)?;
        let index: Index = serde_json::from_slice(&fs::read(key.join("versions.json"))?)?;
        assert_eq!(index.versions.len(), 1);
        let version = &index.versions[0];
        assert_eq!(verify(&fs::read(&version.archive)?, version)?, b"saved");
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn failed_optional_history_does_not_freeze_one_slot() -> Result<()> {
        let (dir, source, mut p) = setup()?;
        p.backup.versions = 1;
        p.history.autosaves = true;
        p.history.global = true;
        let global = dir.join("global");
        p.history.path = global.display().to_string();
        fs::write(&global, [])?;
        let mut rotation = Rotation::default();
        let slot = rotation
            .backup(&source, b"first", vec![], &p, 100, || true)?
            .unwrap();
        assert!(rotation.retry(&p).is_err());
        assert_eq!(
            rotation.backup(&source, b"second", vec![], &p, 100, || true)?,
            Some(slot.clone())
        );
        assert_eq!(fs::read(&slot)?, b"second");
        fs::remove_file(&global)?;
        rotation.retry(&p)?;
        rotation.retry(&p)?;
        assert_eq!(source.destination(&p)?.read_dir()?.count(), 2);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn interrupted_catalog_commit_and_foreign_slot() -> Result<()> {
        let (root, source, mut p) = setup()?;
        p.backup.versions = 1;
        let mut r = Rotation::default();
        let writer = r.writer;
        let index = profile()?
            .join("RecoveryIndex")
            .join(format!("{writer}.json"));
        let path = r
            .backup(&source, b"before", vec![], &p, 1, || true)?
            .unwrap();
        let held = index.with_extension("interrupted");
        // The private writer index was synced. Interrupt its final compaction
        // after changing the slot. Neither a running writer nor a temp file
        // is available to the next reader.
        assert!(
            r.backup(&source, b"after", vec![], &p, 2, || {
                fs::rename(&index, &held).unwrap();
                fs::create_dir(&index).unwrap();
                true
            })
            .is_err()
        );
        drop(r);
        fs::remove_dir(&index)?;
        fs::rename(&held, &index)?;
        let bad = index.with_file_name(format!("{}.json", Id::new_v4()));
        fs::write(&bad, b"malformed")?;
        let (slots, issues) = catalog_report()?;
        assert!(
            issues
                .iter()
                .any(|issue| issue.contains(&bad.display().to_string()))
        );
        assert_eq!(
            slots.iter().find(|s| s.path == path).unwrap().read()?,
            b"after"
        );
        fs::remove_file(bad)?;
        let mut other = Rotation::default();
        let dir = p
            .recovery()?
            .join(other.writer.to_string())
            .join(source.key());
        fs::create_dir_all(&dir)?;
        let foreign = dir.join(source.numbered(1)?);
        fs::write(&foreign, b"mine")?;
        let next = other
            .backup(&source, b"fresh", vec![], &p, 3, || true)?
            .unwrap();
        assert_ne!(next, foreign);
        assert_eq!(fs::read(&foreign)?, b"mine");
        assert_eq!(fs::read(next)?, b"fresh");
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn free_queue_lock_contention_preserves_durable_order() -> Result<()> {
        let (dir, mut source, _) = setup()?;
        source.project = None;
        let queue = |revision: u64| -> Result<Ticket> {
            let file = dir.join(format!("{revision}.bak"));
            let bytes = [revision as u8];
            fs::write(&file, bytes)?;
            Ok(Ticket::queue(
                Source {
                    revision,
                    ..source.clone()
                },
                file,
                &bytes,
            ))
        };
        let a = queue(1)?;
        let lock = retry_lock(&source, "queue.lock")?;
        let b = queue(2)?;
        drop(queue(3)?); // The next worker must discover this marker from disk.
        assert!(dir.join("3.retry").is_file());
        drop(lock);
        let d = queue(4)?;
        for t in [a, b, d] {
            t.finish_background();
        }
        assert!(warnings().is_empty());
        let key = profile()?.join("HistoryIndex").join(source.key());
        let index: Index = serde_json::from_slice(&fs::read(key.join("versions.json"))?)?;
        assert_eq!(index.versions.len(), 4);
        for (i, v) in (1..=4).zip(index.versions) {
            assert_eq!((v.sequence, v.revision), (i, i));
            assert_eq!(verify(&fs::read(&v.archive)?, &v)?, [i as u8]);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn free_workers_retry_transient_contention_in_sequence() -> Result<()> {
        let (dir, mut source, _) = setup()?;
        source.project = None;
        let key = profile()?.join("HistoryIndex").join(source.key());
        fs::create_dir_all(&key)?;
        let lock = fs::File::create_new(key.join("lock"))?;
        lock.try_lock()?;
        let mut tickets = vec![];
        for i in 1..=14_u8 {
            source.revision = u64::from(i);
            let backup = dir.join(format!("{i}.bak"));
            fs::write(&backup, [i])?;
            tickets.push(Ticket::queue(source.clone(), backup, &[i]));
        }
        let mut other = source.clone();
        other.path = dir.join("copy.edasch");
        let independent = dir.join("copy");
        fs::create_dir(&independent)?;
        let backup = independent.join("1.bak");
        fs::write(&backup, b"copy")?;
        let peer = Ticket::queue(other.clone(), backup, b"copy");
        std::thread::scope(|scope| {
            let workers: Vec<_> = tickets
                .into_iter()
                .rev()
                .map(|t| {
                    scope.spawn(move || {
                        t.finish_background();
                        warnings()
                    })
                })
                .collect();
            peer.finish_background();
            assert!(warnings().is_empty());
            assert!(
                profile()
                    .unwrap()
                    .join("HistoryIndex")
                    .join(other.key())
                    .join("versions.json")
                    .exists()
            );
            std::thread::sleep(Duration::from_millis(50));
            drop(lock);
            for worker in workers {
                let messages = worker.join().unwrap();
                assert!(messages.is_empty(), "{messages:?}");
            }
        });
        let index: Index = serde_json::from_slice(&fs::read(key.join("versions.json"))?)?;
        assert_eq!(index.versions.len(), 14);
        for (v, i) in index.versions.iter().zip(1..=14_u8) {
            assert_eq!((v.sequence, v.revision), (u64::from(i), u64::from(i)));
            assert_eq!(verify(&fs::read(&v.archive)?, v)?, [i]);
            assert_eq!(fs::read(&v.native)?, [i]);
            assert!(!v.native.with_extension("retry").try_exists()?);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn ordinary_retry_after_profile_lock() -> Result<()> {
        let (dir, source, _) = setup()?;
        let key = profile()?.join("HistoryIndex").join(source.key());
        fs::create_dir_all(&key)?;
        let lock = fs::File::create_new(key.join("lock"))?;
        lock.try_lock()?;
        let first = dir.join("1.bak");
        fs::write(&first, b"first")?;
        Ticket::queue(source.clone(), first.clone(), b"first").finish();
        assert!(
            warnings()
                .iter()
                .any(|w| w.contains("Local History warning"))
        );
        let marker = first.with_extension("retry");
        assert!(marker.try_exists()?);
        drop(lock);
        let next = dir.join("2.bak");
        fs::write(&next, b"second")?;
        Ticket::queue(source, next, b"second").finish();
        assert!(warnings().is_empty());
        assert!(!marker.try_exists()?);
        let index: Index = serde_json::from_slice(&fs::read(key.join("versions.json"))?)?;
        assert_eq!(index.versions.len(), 2);
        for (version, bytes) in index.versions.iter().zip([b"first".as_slice(), b"second"]) {
            assert_eq!(verify(&fs::read(&version.archive)?, version)?, bytes);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn reversed_clock_rename_and_concurrent_finishers_keep_publication_order() -> Result<()> {
        let (dir, mut source, _) = setup()?;
        let key = profile()?.join("HistoryIndex").join(source.key());
        fs::create_dir_all(&key)?;
        let lock = fs::File::create_new(key.join("lock"))?;
        lock.try_lock()?;
        source.path = dir.join("prior/power_io.edasch");
        let earlier = dir.join("1800000000000000000-1.bak");
        fs::write(&earlier, b"original")?;
        Ticket::queue(source.clone(), earlier.clone(), b"original").finish();
        let marker = earlier.with_extension("retry");
        let mut data: Retry = serde_json::from_slice(&fs::read(&marker)?)?;
        data.time = u64::MAX;
        fs::write(&marker, serde_json::to_vec(&data)?)?;
        drop(lock);
        source.path = dir.join("current/revised.edasch");
        let later = dir.join("1799000000000000000-1.bak");
        fs::write(&later, b"second")?;
        let second = Ticket::queue(source.clone(), later, b"second");
        let last = dir.join("1798000000000000000-1.bak");
        fs::write(&last, b"third")?;
        let third = Ticket::queue(source.clone(), last, b"third");
        std::thread::scope(|scope| {
            scope.spawn(|| third.finish());
            scope.spawn(|| second.finish());
        });
        assert!(!marker.try_exists()?);
        let index: Index = serde_json::from_slice(&fs::read(key.join("versions.json"))?)?;
        assert_eq!(index.versions.len(), 3);
        for (v, (leaf, file, bytes)) in index.versions.iter().zip([
            (
                "power_io.edasch",
                "prior/power_io.~(1).edasch.Zip",
                b"original".as_slice(),
            ),
            (
                "revised.edasch",
                "current/revised.~(2).edasch.Zip",
                b"second",
            ),
            (
                "revised.edasch",
                "current/revised.~(3).edasch.Zip",
                b"third",
            ),
        ]) {
            assert_eq!(v.name, leaf);
            assert_eq!(v.archive, dir.join("History").join(file));
            assert_eq!(verify(&fs::read(&v.archive)?, v)?, bytes);
        }
        for path in [
            "../outside.edasch",
            "/absolute.edasch",
            "folder/../../sheet.edasch",
            ".eda/out.edasch",
            "other.edapcb",
            "C:\\bad.edasch",
        ] {
            data.member = Some(path.into());
            assert!(data.original(&source).is_err(), "{path}");
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}

pub mod timeline;
