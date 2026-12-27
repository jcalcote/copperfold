//! A permanent, unversioned dispatch copy reads one atomic current record.
//! The retiring GUI process alone can publish a candidate. A candidate only
//! writes a nonce-bound acknowledgement, never its own current record.
use super::*;
use bundle::{APP, source, verify};
use feed::{Offer, stable};
use std::process::Stdio;
use tempfile::TempDir;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CopyInfo {
    pub version: String,
    id: Uuid,
    inventory: String,
}
impl CopyInfo {
    pub fn path(&self) -> Result<PathBuf> {
        Ok(root()?.join(format!("version-{}", self.id)))
    }
    pub fn exe(&self) -> Result<PathBuf> {
        Ok(self.path()?.join(APP))
    }
    fn verify(&self, strict: bool) -> Result<()> {
        eda_engine::export::reject_links(&self.path()?)?;
        ensure!(
            verify(&self.path()?, &self.version, strict)? == self.inventory,
            "Inventory changed"
        );
        Ok(())
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Info {
    pub current: Option<CopyInfo>,
    pub previous: Option<CopyInfo>,
    pending: Option<(Uuid, CopyInfo)>,
    committed: Option<Uuid>,
    launcher_sha256: Option<String>,
    pub rolled_back: Option<String>,
    pub recovery: String,
}
impl Info {
    fn save(&self) -> Result<()> {
        write(&root()?.join("current.json"), self)
    }
    pub fn running(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|c| c.version == VERSION && c.path().ok() == source().ok())
    }
}
pub fn info() -> Result<Info> {
    read(&root()?.join("current.json"))
}
pub fn dismiss_recovery() -> Result<()> {
    let _guard = exclusive(&private()?.join("update.lock"))?;
    let mut state = info()?;
    if !state.recovery.is_empty() && state.pending.is_none() {
        state.recovery.clear();
        state.save()?;
    }
    Ok(())
}
pub fn stable_path() -> Result<PathBuf> {
    register::stable()
}

#[derive(Default, Serialize, Deserialize)]
struct Highest {
    seen: Option<(String, String)>,
}
impl Highest {
    fn observe(&mut self, version: &str, id: &str) -> Result<()> {
        let release = stable(version)?;
        if let Some((old, digest)) = &self.seen {
            let last = stable(old)?;
            ensure!(
                release > last || (release == last && digest == id),
                "Stale release or changed manifest. Check the release page."
            );
        }
        self.seen = Some((version.to_owned(), id.to_owned()));
        Ok(())
    }
}
pub(super) fn observe(offer: &Offer) -> Result<()> {
    let root = private()?;
    let _guard = exclusive(&root.join("metadata.lock"))?;
    let path = root.join("highest.json");
    let mut highest: Highest = read(&path)?;
    highest.observe(&offer.version, &offer.identity)?;
    write(&path, &highest)
}

static LEASE: Mutex<Option<File>> = Mutex::new(None);
static ATTEMPT: Mutex<Option<Uuid>> = Mutex::new(None);
static RESTART: Mutex<Option<Restart>> = Mutex::new(None);

fn enter(root: &Path) -> Result<File> {
    let gate = lock(&root.join("gate.lock"))?;
    gate.try_lock_shared()
        .context("Copperfold is restarting. Retry shortly.")?;
    Ok(gate)
}
fn attach(root: &Path) -> Result<()> {
    let f = lock(&root.join("sessions.lock"))?;
    f.try_lock_shared().context("Update in progress")?;
    *LEASE.lock().unwrap() = Some(f);
    Ok(())
}
struct Reservation {
    _gate: File,
}
impl Reservation {
    fn acquire() -> Result<Self> {
        let root = private()?;
        let gate = exclusive(&root.join("gate.lock"))?;
        let lease = LEASE
            .lock()
            .unwrap()
            .take()
            .context("Cannot reserve this installation. Launch a complete writable package.")?;
        drop(lease);
        let check = exclusive(&root.join("sessions.lock"));
        let busy = check.is_err();
        drop(check);
        attach(&root)?;
        ensure!(
            !busy,
            "Close other Copperfold windows, background processes and MCP clients before retrying."
        );
        Ok(Self { _gate: gate })
    }
}

#[cfg(update_fixture)]
fn fixture_flag(name: &str) -> bool {
    Path::new(env!("COPPERFOLD_TEST_FEED")).join(name).is_file()
}
#[cfg(update_fixture)]
fn fixture_wait(name: &str) {
    let start = Instant::now();
    while fixture_flag(name) && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn dispatch() -> Result<bool> {
    #[cfg(update_fixture)]
    std::hint::black_box("COPPERFOLD-DISPOSABLE-FIXTURE");
    let exe = std::env::current_exe()?;
    let launcher =
        stable_path().is_ok_and(|p| p == exe || p.canonicalize().ok().as_ref() == Some(&exe));
    if launcher {
        let root = private()?;
        let gate = if std::env::args_os()
            .nth(1)
            .is_some_and(|a| a == "--installation-probe")
        {
            None
        } else {
            Some(enter(&root)?)
        };
        let current = info()?
            .current
            .context("No healthy installation. Open a retained version directly.")?;
        let dest = current.exe()?;
        ensure!(dest != exe && !dest.is_symlink(), "Invalid stable target");
        let mut next = Command::new(dest);
        next.args(std::env::args_os().skip(1));
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let _gate = gate;
            return Err(next.exec().into());
        }
        #[cfg(not(unix))]
        {
            let mut child = next.spawn()?;
            drop(gate);
            std::process::exit(child.wait()?.code().unwrap_or(1));
        }
    }
    if !packaged() {
        return Ok(false);
    }
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("--installation-probe") => {
            println!("Copperfold {VERSION} {TARGET}");
            return Ok(true);
        }
        Some("--installation-start") => {
            let id: Uuid = args
                .next()
                .and_then(|s| s.into_string().ok())
                .context("Missing attempt")?
                .parse()?;
            let (attempt, candidate) = info()?.pending.context("Expired installation attempt")?;
            ensure!(
                attempt == id && candidate.exe()? == exe && candidate.version == VERSION,
                "Invalid startup attempt"
            );
            #[cfg(update_fixture)]
            {
                ensure!(!fixture_flag("fail-start"), "Disposable startup failure");
                fixture_wait("hold-start");
            }
            *ATTEMPT.lock().unwrap() = Some(id);
            return Ok(false);
        }
        _ => {}
    }
    // A read-only profile may still run the portable program offline.
    if let Ok(root) = private() {
        let _gate = match enter(&root) {
            Ok(gate) => gate,
            Err(e)
                if e.downcast_ref::<std::io::Error>().is_some_and(|err| {
                    matches!(
                        err.kind(),
                        std::io::ErrorKind::PermissionDenied
                            | std::io::ErrorKind::ReadOnlyFilesystem
                    )
                }) =>
            {
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        attach(&root)?;
        if let Ok(mut state) = info()
            && state.pending.take().is_some()
        {
            state.recovery = String::from(
                "Upgrade interrupted before startup confirmation. The last healthy version is still active.",
            );
            state.save()?;
        }
    }
    Ok(false)
}
pub fn take_attempt() -> Option<Uuid> {
    ATTEMPT.lock().unwrap().take()
}

fn probe(path: &Path, version: &str) -> Result<()> {
    let mut child = Command::new(path)
        .arg("--installation-probe")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not launch {}", path.display()))?;
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        ensure!(
            start.elapsed() < Duration::from_secs(15),
            "Startup probe timed out"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    let out = child.wait_with_output()?;
    ensure!(
        out.status.success()
            && String::from_utf8(out.stdout)?.trim() == format!("Copperfold {version} {TARGET}"),
        "Executable identity mismatch"
    );
    Ok(())
}

struct Stage {
    dir: TempDir,
    copy: CopyInfo,
}
impl Stage {
    fn new(
        root: &Path,
        version: &str,
        build: impl FnOnce(&Path) -> Result<String>,
    ) -> Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix(".staging-")
            .tempdir_in(root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
        }
        let inventory = build(dir.path())?;
        probe(&dir.path().join(APP), version)?;
        Ok(Self {
            dir,
            copy: CopyInfo {
                version: version.into(),
                id: Uuid::new_v4(),
                inventory,
            },
        })
    }
    fn publish(self) -> Result<CopyInfo> {
        let p = self.copy.path()?;
        crate::desktop::ui::startup::publish(self.dir.path(), &p)?;
        let _ = self.dir.keep();
        self.copy.verify(true)?;
        Ok(self.copy)
    }
}

pub struct Ready {
    _update: File,
    stage: Option<Stage>,
    target: Option<CopyInfo>,
    retained: Option<Stage>,
    offer: Option<Offer>,
}
impl Ready {
    pub fn version(&self) -> &str {
        self.stage
            .as_ref()
            .map(|s| s.copy.version.as_str())
            .or_else(|| self.target.as_ref().map(|c| c.version.as_str()))
            .unwrap_or(VERSION)
    }
    fn install(&mut self) -> Result<Info> {
        let mut state = info()?;
        if let Some(stage) = self.retained.take() {
            ensure!(
                state.current.is_none(),
                "Already installed. Open the managed application."
            );
            let copy = stage.publish()?;
            probe(&copy.exe()?, VERSION)?;
            state.launcher_sha256 = Some(file_hash(&mut File::open(copy.exe()?)?)?);
            register::create(&copy.path()?)?;
            state.current = Some(copy);
            state.save()?;
            probe(&stable_path()?, VERSION)?;
        } else {
            ensure!(
                state.running(),
                "Open the current managed installation first."
            );
        }
        Ok(state)
    }
    pub fn install_only(mut self) -> Result<()> {
        let _reservation = Reservation::acquire()?;
        ensure!(
            self.target.is_none() && self.stage.is_none(),
            "Restart required"
        );
        self.install()?;
        Ok(())
    }
    pub fn reserve(self) -> Result<Restart> {
        if let Some(offer) = &self.offer {
            observe(offer)?;
        }
        let reservation = Reservation::acquire()?;
        let state = info()?;
        if let Some(current) = state.current {
            current.verify(false)?;
            let path = stable_path()?;
            ensure!(
                !path.is_symlink()
                    && Some(file_hash(&mut File::open(&path)?)?) == state.launcher_sha256,
                "Managed launcher was changed. Open the retained application directly and inspect the installation."
            );
            probe(&path, VERSION)?;
        } else {
            register::preflight()?;
        }
        Ok(Restart {
            _reservation: reservation,
            ready: self,
        })
    }
}

pub fn prepare(offer: Option<Offer>, progress: &Progress) -> Result<Ready> {
    let root = private()?;
    let guard = exclusive(&root.join("update.lock"))?;
    let state = info()?;
    let retained = if state.current.is_some() {
        ensure!(
            state.running(),
            "An installation already exists at {}. Open it to update. Portable files are unchanged.",
            stable_path()?.display()
        );
        ensure!(offer.is_some(), "Already installed");
        None
    } else {
        ensure!(
            !stable_path()?.try_exists()?,
            "Existing launcher. Open it or inspect manually."
        );
        register::preflight()?;
        let source = source()?;
        let stage=Stage::new(&root, VERSION, |dest| bundle::copy(&source,dest,progress))
            .context("Need a complete unmodified portable copy. Extract a fresh archive and keep your projects separately.")?;
        Some(stage)
    };
    let stage = if let Some(offer) = &offer {
        ensure!(stable(&offer.version)? > stable(VERSION)?, "No upgrade");
        observe(offer)?;
        let file = offer.download(progress, tempfile::tempfile_in(&root)?)?;
        progress.active()?;
        Some(Stage::new(&root, &offer.version, |dest| {
            bundle::unpack(file, dest, &offer.version, progress)
        })?)
    } else {
        None
    };
    progress.active()?;
    Ok(Ready {
        _update: guard,
        stage,
        target: None,
        retained,
        offer,
    })
}
pub fn rollback() -> Result<Ready> {
    let guard = exclusive(&private()?.join("update.lock"))?;
    let state = info()?;
    ensure!(
        state.running(),
        "Start the current managed version to roll back."
    );
    let target = state.previous.context("No previous version")?;
    target.verify(false)?;
    probe(&target.exe()?, &target.version)?;
    Ok(Ready {
        _update: guard,
        stage: None,
        target: Some(target),
        retained: None,
        offer: None,
    })
}

pub fn remove() -> Result<()> {
    let _guard = exclusive(&private()?.join("update.lock"))?;
    let _reservation = Reservation::acquire()?;
    let mut state = info()?;
    ensure!(state.running(), "Start the current managed version first");
    let previous = state.previous.take().context("No previous version")?;
    ensure!(
        state.current.as_ref().is_some_and(|c| c.id != previous.id),
        "Cannot remove the current version"
    );
    previous.verify(true)?;
    let path = previous.path()?;
    state.save()?;
    bundle::remove_known(&path, &previous.version, &previous.inventory)
}

pub struct Restart {
    _reservation: Reservation,
    ready: Ready,
}
impl Restart {
    pub fn confirm(self) {
        *RESTART.lock().unwrap() = Some(self)
    }
    fn launch(mut self) -> Result<()> {
        let mut state = self.ready.install()?;
        if let Err(error) = self.start(&mut state) {
            state.pending = None;
            state.recovery =
                format!("Update failed. The previous application remains active. {error:#}");
            state.save()?;
            return Err(error);
        }
        Ok(())
    }
    fn start(&mut self, state: &mut Info) -> Result<()> {
        let id = Uuid::new_v4();
        let candidate = if let Some(stage) = &self.ready.stage {
            stage.copy.clone()
        } else {
            let target = self.ready.target.take().context("No previous version")?;
            ensure!(
                state.previous.as_ref() == Some(&target),
                "Previous version changed"
            );
            target
        };
        state.pending = Some((id, candidate.clone()));
        state.save()?;
        if let Some(stage) = self.ready.stage.take() {
            stage.publish()?;
        } else {
            candidate.verify(false)?;
        }
        let ack = root()?.join(format!("ack-{id}"));
        let mut child = Command::new(candidate.exe()?)
            .arg("--installation-start")
            .arg(id.to_string())
            .spawn()
            .context("Could not launch updated application")?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(45) {
            ensure!(
                child.try_wait()?.is_none(),
                "New desktop closed before acknowledging startup"
            );
            if ack.try_exists()? {
                ensure!(
                    fs::read_to_string(&ack)? == id.to_string(),
                    "Invalid startup acknowledgement"
                );
                #[cfg(update_fixture)]
                fixture_wait("hold-commit");
                ensure!(
                    start.elapsed() < Duration::from_secs(45) && child.try_wait()?.is_none(),
                    "Expired startup acknowledgement"
                );
                fs::remove_file(&ack)?;
                let mut next = state.clone();
                next.previous = next.current.replace(candidate.clone());
                next.pending = None;
                next.committed = Some(id);
                next.recovery.clear();
                next.rolled_back =
                    (stable(&candidate.version)? < stable(VERSION)?).then(|| VERSION.to_owned());
                next.save()?;
                #[cfg(update_fixture)]
                fixture_wait("hold-after-commit");
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        bail!("New desktop did not acknowledge startup")
    }
}

pub fn finish() -> Result<()> {
    if let Some(restart) = RESTART.lock().unwrap().take() {
        restart.launch()?;
    }
    Ok(())
}
pub fn acknowledge(id: Uuid) -> Result<Info> {
    let root = private()?;
    ensure!(
        info()?.pending.is_some_and(|(attempt, _)| attempt == id),
        "Expired upgrade attempt"
    );
    ensure!(enter(&root).is_err(), "Update helper has exited");
    let mut file = tempfile::NamedTempFile::new_in(&root)?;
    write!(file, "{id}")?;
    file.persist_noclobber(root.join(format!("ack-{id}")))?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(50) {
        if let Ok(_gate) = enter(&root) {
            attach(&root)?;
            let state = info()?;
            ensure!(
                state.committed == Some(id) && state.running(),
                "Update was interrupted"
            );
            return Ok(state);
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    bail!("Update helper timed out")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_and_equivocation_survive_restart() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("highest.json");
        let mut h: Highest = read(&file)?;
        h.observe("1.0.1", "ok")?;
        write(&file, &h)?;
        let mut h: Highest = read(&file)?;
        assert!(h.observe("1.0.0", "ok").is_err());
        assert!(h.observe("1.0.1", "other").is_err());
        h.observe("1.0.1", "ok")?;
        h.observe("1.0.2", "new")?;
        Ok(())
    }
    #[test]
    fn competing_launches_and_update_locks() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let p = tmp.path().join("gate.lock");
        let f = enter(tmp.path())?;
        assert!(exclusive(&p).is_err());
        drop(f);
        let exclusive = exclusive(&p)?;
        assert!(enter(tmp.path()).is_err());
        drop(exclusive);
        enter(tmp.path())?;
        Ok(())
    }
}
