use crate::ipc::{Operation, Release, Request, Response, read_line_bounded, socket_name};
use crate::owner::{OwnerError, OwnerRecord, ProjectOwner, SessionMode};
use eda_engine::{checks, eco, export, queries, vcs};
use eda_model::ProjectRevision;
use interprocess::local_socket::{ListenerOptions, prelude::*};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("owner error: {0}")]
    Owner(#[from] OwnerError),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

pub mod missing;
mod rename;
mod storage;
pub use rename::Reviewed;
pub struct Host {
    owner: Arc<Mutex<ProjectOwner>>,
    pub record: OwnerRecord,
    pub engine: Arc<Mutex<eda_engine::Engine>>,
    disk: Arc<Disk>,
    accepting: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn cursor_index(
    cursor: Option<&str>,
    revision: ProjectRevision,
    document: eda_model::Id,
    kind: Option<&str>,
) -> Result<usize, &'static str> {
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    let (source, doc, filter, index): (ProjectRevision, eda_model::Id, Option<String>, usize) =
        serde_json::from_str(cursor).map_err(|_| "InvalidCursor")?;
    if source != revision || doc != document || filter.as_deref() != kind {
        return Err("StaleCursor");
    }
    Ok(index)
}

impl Host {
    pub fn start(manifest_path: &Path, mode: SessionMode) -> Result<Self, HostError> {
        Self::launch(manifest_path, mode, true, false, true, None)
    }

    pub fn standalone_cli(path: &Path) -> Result<(Self, crate::ipc::Client), HostError> {
        let host = Self::launch(path, SessionMode::Background, true, false, false, None)?;
        let client = crate::ipc::Client::private(host.record.clone());
        Ok((host, client))
    }

    /// The public identity may inspect progress only. A one-shot owner
    /// never admits another editor or an operation from an attached client.
    pub fn production_cli(path: &Path) -> Result<(Self, crate::ipc::Client), HostError> {
        let token = eda_model::Id::new_v4();
        let host = Self::launch(
            path,
            SessionMode::Background,
            true,
            false,
            true,
            Some(token),
        )?;
        let mut private = host.record.clone();
        private.token = token;
        Ok((host, crate::ipc::Client::private(private)))
    }

    /// Freeze admission at the same boundary as dispatch. A failed recovery
    /// leaves the owner live so another participant can still explicitly save.
    pub fn close_background(&self) -> anyhow::Result<Option<std::path::PathBuf>> {
        use anyhow::Context;
        let engine = self.engine.lock().unwrap();
        let record = self.owner.lock().unwrap().record.clone();
        anyhow::ensure!(
            record.mode == SessionMode::Background,
            "Review changes in the desktop"
        );
        let mut recovery = None;
        if !engine.dirty_documents().is_empty() {
            let root = record
                .manifest_path
                .with_file_name(format!(".eda/unsaved-{}", eda_model::Id::new_v4()));
            let path = root.join(record.manifest_path.file_name().unwrap());
            let directory = std::fs::DirBuilder::new();
            #[cfg(unix)]
            let directory = {
                use std::os::unix::fs::DirBuilderExt;
                let mut directory = directory;
                directory.mode(0o700);
                directory
            };
            directory
                .create(&root)
                .with_context(|| format!("Cannot create {}", root.display()))?;
            eda_format::project_io::save_all(&path, engine.snapshot())
                .with_context(|| format!("Cannot preserve changes in {}", path.display()))?;
            eda_format::project_io::load_project(&path)
                .with_context(|| format!("Cannot reopen {}", path.display()))?;
            recovery = Some(path);
        }
        self.accepting.store(false, Ordering::Release);
        Ok(recovery)
    }

    /// Load a candidate for the desktop. Until activation only the editor's
    /// initial reads may proceed. A cancelled candidate never accepts edits.
    pub fn prepare_visible(path: &Path) -> Result<Self, HostError> {
        Self::launch(path, SessionMode::Visible, false, false, true, None)
    }
    pub fn prepare_repairable(path: &Path) -> Result<Self, HostError> {
        Self::launch(path, SessionMode::Visible, false, true, true, None)
    }

    pub fn activate(&self) {
        self.accepting.store(true, Ordering::Release);
    }

    /// Check the reviewed revision and retire under the same lock as dispatch,
    /// including requests that connected earlier but are still queued.
    pub fn retire(&self, expected: ProjectRevision) -> bool {
        let Ok(engine) = self.engine.lock() else {
            return false;
        };
        engine.revision() == expected
            && self.check_close(&[]).is_ok()
            && self.accepting.swap(false, Ordering::AcqRel)
    }

    /// A failed publication can leave the revision unchanged. Repeat this
    /// check under the engine lock before retiring or committing discards.
    pub fn check_close(&self, save: &[eda_model::Id]) -> Result<(), String> {
        self.disk
            .review_intent(&self.record.manifest_path, save)
            .map(|_| ())
    }

    /// Verify the disk baseline held by this session before a group handoff.
    pub fn desktop_files(&self) -> crate::ipc::DesktopFiles {
        let Ok(engine) = self.engine.lock() else {
            return Default::default();
        };
        self.disk.files(&self.record.manifest_path, &engine)
    }

    fn launch(
        manifest_path: &Path,
        mode: SessionMode,
        active: bool,
        manage: bool,
        advertise: bool,
        production_token: Option<eda_model::Id>,
    ) -> Result<Self, HostError> {
        let accepting = Arc::new(AtomicBool::new(active));
        let gate = accepting.clone();
        let owner = ProjectOwner::open(manifest_path, mode, manage, advertise)?;
        let (baseline, stamp) = missing::Baseline::read(
            owner.manifest_path(),
            owner.engine.lock().unwrap().saved_snapshot(),
        )
        .map_err(io::Error::other)?;
        let disk = Arc::new(Disk {
            assets: Default::default(),
            production_token,
            running: Default::default(),
            receipts: Default::default(),
            missing: Mutex::new(baseline),
            interrupted: Mutex::new(None),
            manifest: Mutex::new(Some(same_file::Handle::from_path(owner.manifest_path())?)),
            members: owner.members.clone(),
            stamp: Mutex::new(stamp),
        });
        let live = disk.clone();
        let record = owner.record.clone();
        let engine = owner.engine.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let ready = std::sync::mpsc::sync_channel(1);
        let stop_thread = stop.clone();
        let guard = Arc::new(Mutex::new(owner));
        let owner = guard.clone();
        let worker = thread::spawn(move || {
            let result = serve(owner, live, gate, stop_thread, &ready.0);
            if let Err(error) = result {
                eprintln!("session host stopped: {error}");
            }
        });
        ready
            .1
            .recv()
            .map_err(|_| io::Error::other("session listener failed"))??;
        Ok(Self {
            owner: guard,
            record,
            engine,
            disk,
            accepting,
            stop,
            thread: Some(worker),
        })
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Windows retries accept internally if the pipe client disconnects
        // before ConnectNamedPipe. Hold the wake connection until the listener
        // observes stop, including when the owner closes immediately on startup.
        let wake = socket_name(&self.record.endpoint)
            .and_then(interprocess::local_socket::Stream::connect);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
        drop(wake);
    }
}

struct InFlight<'a>(&'a Disk);
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.running.lock().unwrap().take();
    }
}
struct Disk {
    assets: crate::ipc::assets::Cache,
    production_token: Option<eda_model::Id>,
    running: Mutex<Option<(ProjectRevision, serde_json::Value)>>,
    receipts: Mutex<std::collections::VecDeque<serde_json::Value>>,
    missing: Mutex<missing::Baseline>,
    interrupted: Mutex<Option<Vec<u8>>>,
    manifest: Mutex<Option<same_file::Handle>>,
    stamp: Mutex<String>,
    members: Arc<Mutex<Vec<crate::lease::Lease>>>,
}
impl Disk {
    fn review_intent(&self, path: &Path, save: &[eda_model::Id]) -> Result<bool, String> {
        eda_engine::commands::rename::check_intent(path).map_err(|e| e.to_string())?;
        let journal = path.with_file_name(".eda/save-all.intent");
        let recorded = self.interrupted.lock().unwrap();
        if let Some(bytes) = recorded.as_ref()
            && std::fs::read(&journal).as_ref().ok() != Some(bytes)
        {
            return Err(format!(
                "Incomplete save. Restore the original {} before retrying Save All.",
                journal.display()
            ));
        }
        let items = eda_format::project_io::inspect_save_intent(path).map_err(|e| {
            format!(
                "Cannot verify {}. Preserve the files and resolve the interrupted save. {e}",
                journal.display()
            )
        })?;
        let Some(items) = items else { return Ok(false) };
        if recorded.is_none() && items.iter().all(|i| i.state == "target") {
            return Ok(false);
        }
        if !items.iter().all(|i| save.contains(&i.document_id)) {
            return Err("Incomplete save. Fix the write error and retry Save All before editing, discarding or closing.".into());
        }
        Ok(true)
    }

    fn current(&self, path: &Path, saved: &eda_model::ProjectState) -> bool {
        let manifest = self.manifest.lock().unwrap();
        let members = self.members.lock().unwrap();
        manifest
            .as_ref()
            .is_some_and(|h| same_file::Handle::from_path(path).is_ok_and(|live| *h == live))
            && vcs::fingerprint(path, saved).is_ok_and(|h| h == *self.stamp.lock().unwrap())
            && members.iter().all(|m| {
                m.identity.as_deref() == same_file::Handle::from_path(&m.path).ok().as_ref()
            })
    }
    fn files(&self, path: &Path, engine: &eda_engine::Engine) -> crate::ipc::DesktopFiles {
        use crate::ipc::{DesktopFiles, file_identity};
        let current = self.current(path, engine.saved_snapshot());
        let manifest = self.manifest.lock().unwrap();
        let members = self.members.lock().unwrap();
        DesktopFiles {
            current,
            manifest: manifest.as_ref().map(file_identity),
            members: members
                .iter()
                .filter_map(|m| Some((m.path.clone(), file_identity(m.identity.as_deref()?))))
                .collect(),
        }
    }

    fn adopt_snapshot(
        &self,
        manifest_path: &Path,
        engine: &eda_engine::Engine,
        leases: Vec<crate::lease::Lease>,
        publication: eda_engine::commands::attachments::Publication,
    ) -> anyhow::Result<()> {
        // Fence first. Neither a failed lock transition nor a foreign edit can
        // authorize a retry against the old membership or a fresh disk sample.
        self.stamp.lock().unwrap().clear();
        let mut held = self.members.lock().unwrap().clone();
        for lease in leases {
            held.push(lease.into_member()?);
        }
        let saved = engine.saved_snapshot();
        let mut next = Vec::new();
        for d in &saved.manifest.documents {
            let path = manifest_path.with_file_name(&d.path);
            let lease = held
                .iter()
                .find(|l| l.path == crate::lease::normalized(&path))
                .ok_or_else(|| anyhow::anyhow!("Missing reservation for {}", path.display()))?;
            anyhow::ensure!(
                lease.identity.as_deref() == Some(&same_file::Handle::from_path(&path)?),
                "Changed file · {}",
                path.display()
            );
            next.push(lease.clone());
        }
        let (baseline, stamp) = missing::Baseline::read(manifest_path, saved)?;
        anyhow::ensure!(
            same_file::Handle::from_path(manifest_path)? == publication.parent
                && stamp == publication.stamp,
            "Published files changed before adoption"
        );
        *self.manifest.lock().unwrap() = Some(publication.parent);
        *self.members.lock().unwrap() = next;
        self.update_baseline(baseline);
        *self.stamp.lock().unwrap() = publication.stamp;
        if !self.current(manifest_path, saved) {
            self.stamp.lock().unwrap().clear();
            anyhow::bail!("Published files changed during adoption");
        }
        Ok(())
    }
    fn published(&self, path: &Path, engine: &eda_engine::Engine) {
        let _ = self.publish_checked(path, engine.saved_snapshot(), None);
    }
    fn publish_checked(
        &self,
        path: &Path,
        saved: &eda_model::ProjectState,
        expected: Option<&SaveReview>,
    ) -> anyhow::Result<()> {
        self.stamp.lock().unwrap().clear();
        // Acquire before retiring the previous set. Atomic replacements
        // change physical identity even though the path remains the same.
        let handle = same_file::Handle::from_path(path)?;
        let next = crate::owner::reserve_members(path, &saved.manifest)?;
        let (baseline, stamp) = missing::Baseline::read(path, saved)?;
        anyhow::ensure!(
            expected.is_none_or(|map| &baseline.reviewed(path) == map),
            "Published files differ from reviewed save"
        );
        *self.manifest.lock().unwrap() = Some(handle);
        *self.members.lock().unwrap() = next;
        self.finish_publication(path, saved, baseline, stamp)
    }
    fn finish_publication(
        &self,
        path: &Path,
        saved: &eda_model::ProjectState,
        baseline: missing::Baseline,
        stamp: String,
    ) -> anyhow::Result<()> {
        *self.stamp.lock().unwrap() = stamp;
        if !self.current(path, saved) {
            self.stamp.lock().unwrap().clear();
            anyhow::bail!("Files changed during publication");
        }
        self.update_baseline(baseline);
        Ok(())
    }
}
fn serve(
    owner: Arc<Mutex<ProjectOwner>>,
    disk: Arc<Disk>,
    accepting: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    ready: &std::sync::mpsc::SyncSender<io::Result<()>>,
) -> io::Result<()> {
    let endpoint = owner.lock().unwrap().record.endpoint.clone();
    let name = socket_name(&endpoint)?;
    let listener = match ListenerOptions::new().name(name).create_sync() {
        Ok(listener) => {
            let _ = ready.send(Ok(()));
            listener
        }
        Err(error) => {
            let _ = ready.send(Err(io::Error::new(error.kind(), error.to_string())));
            return Err(error);
        }
    };
    let release = Arc::new(Mutex::new(Review::default()));
    for connection in listener.incoming() {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let Ok(mut connection) = connection else {
            continue;
        };
        let gate = accepting.clone();
        let disk = Arc::downgrade(&disk);
        let release = release.clone();
        let owner_record = Arc::downgrade(&owner);
        thread::spawn(move || {
            #[cfg(unix)]
            {
                use interprocess::local_socket::traits::StreamCommon;
                use std::os::unix::fs::MetadataExt;
                let Some(current_uid) = crate::owner::runtime_dir()
                    .ok()
                    .and_then(|dir| std::fs::metadata(dir).ok())
                    .map(|metadata| metadata.uid())
                else {
                    return;
                };
                if connection.peer_creds().ok().and_then(|creds| creds.euid()) != Some(current_uid)
                {
                    return;
                }
            }
            let Ok(bytes) = read_line_bounded(&mut connection) else {
                return;
            };
            let Ok(request) = serde_json::from_slice::<Request>(&bytes) else {
                return;
            };
            let (Some(owner_record), Some(disk)) = (owner_record.upgrade(), disk.upgrade()) else {
                return;
            };
            let owner_engine = owner_record.lock().unwrap().engine.clone();
            let task = request
                .operation
                .long_task()
                .map(|(name, path)| (name, path.map(Path::to_owned)));
            let id = request.request_id;
            let session_id = request.session_id;
            let project = request.project_id;
            let progress = request.progress && task.is_some();
            let run = move || {
                let mut response = dispatch(
                    &owner_record,
                    &owner_engine,
                    &gate,
                    &disk,
                    &release,
                    request,
                );
                response.warnings = eda_format::recovery::warnings();
                if let Some((name, path)) = task
                    && response.error_code.as_deref() != Some("WrongOwner")
                {
                    let mut receipts = disk.receipts.lock().unwrap();
                    receipts.push_front(serde_json::json!({
                        "request_id":id,"project_id":project,"project_revision":response.project_revision,
                        "task":name,"destination":path,"running":false,"completed":response.error_code.is_none(),
                        "error_code":response.error_code,"error_message":response.error_message,
                        "findings":response.result.as_ref().and_then(|v|v.as_array()).map(Vec::len)
                    }));
                    receipts.truncate(32);
                }
                response
            };
            let response = if progress {
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                thread::spawn(move || {
                    let _ = tx.send(run());
                });
                let mut heartbeat = Response::ok(
                    id,
                    ProjectRevision {
                        session_id,
                        sequence: 0,
                    },
                    project,
                );
                heartbeat.error_code = Some("Working".into());
                let mut bytes = serde_json::to_vec(&heartbeat).unwrap();
                bytes.push(b'\n');
                loop {
                    match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                        Ok(result) => break result,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(_) => {
                            if connection.write_all(&bytes).is_err() {
                                return;
                            }
                        }
                    }
                }
            } else {
                run()
            };
            if let Ok(mut bytes) = serde_json::to_vec(&response) {
                bytes.push(b'\n');
                let _ = connection.write_all(&bytes);
            }
        });
    }
    Ok(())
}

fn dispatch(
    live: &Mutex<ProjectOwner>,
    engine: &Mutex<eda_engine::Engine>,
    accepting: &AtomicBool,
    disk: &Disk,
    review: &Mutex<Review>,
    mut request: Request,
) -> Response {
    let owner = engine;
    let current = live.lock().unwrap().record.clone();
    let running = disk.running.lock().unwrap().clone();
    let revision = running
        .as_ref()
        .map(|(rev, _)| *rev)
        .unwrap_or(ProjectRevision {
            session_id: current.session_id,
            sequence: 0,
        });
    let private = disk.production_token == Some(request.token);
    if request.project_id != current.project_id
        || request.session_id != current.session_id
        || (!private && request.token != current.token)
    {
        return Response::error(
            request.request_id,
            revision,
            "WrongOwner",
            "Owner changed. Reopen the renamed project and reconnect.",
        );
    }
    let inspect = matches!(
        request.operation,
        Operation::Identity | Operation::Ready | Operation::OperationStatus
    );
    if disk.production_token.is_some() && !private && !inspect {
        return Response::error(
            request.request_id,
            revision,
            "SessionUnavailable",
            "Standalone production command. Only operation status is available. Wait until it exits.",
        );
    }
    if let Some((revision, active)) = running {
        if matches!(request.operation, Operation::OperationStatus) {
            let mut rows = disk.receipts.lock().unwrap().clone();
            rows.push_front(active);
            return Response::ok(request.request_id, revision, rows);
        }
        if inspect {
            return Response::ok(request.request_id, revision, current);
        }
        return Response::error(
            request.request_id,
            revision,
            "SessionBusy",
            format!(
                "Owner working on {}. Check operation status before retrying.",
                active["task"]
            ),
        );
    }
    let mut engine = engine.lock().expect("engine mutex poisoned");
    let revision = engine.revision();
    let record = live.lock().unwrap().record.clone();
    let manifest_path = record.manifest_path.as_path();
    if record != current {
        return Response::error(
            request.request_id,
            revision,
            "WrongOwner",
            "Owner changed. Reopen the renamed project and reconnect.",
        );
    }
    if !crate::ipc::assets::expand(&disk.assets, &mut request.operation, revision) {
        return Response::error(
            request.request_id,
            revision,
            "StaleRevision",
            "STEP asset or revision changed. Refresh and review replacement.",
        );
    }
    if matches!(request.operation, Operation::Identity) {
        return Response::ok(request.request_id, revision, record);
    }
    if !accepting.load(Ordering::Acquire)
        && !matches!(
            request.operation,
            Operation::Snapshot | Operation::EditorDocuments | Operation::DocumentStatus
        )
    {
        return Response::error(
            request.request_id,
            revision,
            "SessionUnavailable",
            "Project is opening or closing. Reopen the intended project and reconnect.",
        );
    }
    if matches!(request.operation, Operation::OperationStatus) {
        return Response::ok(
            request.request_id,
            revision,
            &*disk.receipts.lock().unwrap(),
        );
    }
    if matches!(request.operation, Operation::Ready) {
        return Response::ok(request.request_id, revision, record);
    }
    let _running=request.operation.long_task().map(|(name,path)|{
        *disk.running.lock().unwrap()=Some((revision,serde_json::json!({"task":name,"destination":path,"request_id":request.request_id,"project_id":record.project_id,"project_revision":revision,"running":true})));
        InFlight(disk)
    });
    if let Err(e) = eda_engine::commands::rename::check_intent(manifest_path)
        && !matches!(
            request.operation,
            Operation::Snapshot | Operation::DocumentStatus | Operation::EditorDocuments
        )
    {
        return Response::error(request.request_id, revision, "Recovery", e.to_string());
    }
    let mut reload_request = None;
    if let Operation::VersionControl { action, .. } = &mut request.operation
        && let vcs::Action::ReviewedReload { automatic, review } = action
    {
        reload_request = Some((*automatic, review.clone()));
        *action = vcs::Action::Reload;
    }
    // Inspection and reviewed reload must remain available after an external
    // edit. Other clients may not evaluate or publish stale engineering data.
    if !matches!(
        request.operation,
        Operation::DocumentStatus
            | Operation::DesktopFiles
            | Operation::LocalVersions { .. }
            | Operation::SaveDependencies { .. }
            | Operation::VersionControl {
                action: vcs::Action::Status
                    | vcs::Action::Reload
                    | vcs::Action::Compare(_)
                    | vcs::Action::Resolve { .. },
                ..
            }
    ) && !(matches!(
        request.operation,
        Operation::Snapshot | Operation::EditorDocuments
    ) && matches!(
        request.origin,
        eda_engine::undo::Origin::Unspecified | eda_engine::undo::Origin::Desktop
    )) && !matches!(&request.operation,Operation::PrepareClose{save,..} if save.is_empty())
        && disk.interrupted.lock().unwrap().is_none()
        && let Err(error) = disk.check_sources(manifest_path, engine.saved_snapshot())
    {
        return Response::error(
            request.request_id,
            revision,
            "ExternalChange",
            format!("{error:#}"),
        );
    }
    if !matches!(
        request.operation,
        Operation::DocumentStatus
            | Operation::DesktopFiles
            | Operation::LocalVersions { .. }
            | Operation::VersionControl {
                action: vcs::Action::Status | vcs::Action::Reload,
                ..
            }
    ) && !(matches!(request.origin, eda_engine::undo::Origin::Desktop)
        && (matches!(
            request.operation,
            Operation::EditorDocuments | Operation::Snapshot | Operation::SaveDependencies { .. }
        ) || matches!(&request.operation, Operation::PrepareClose{save,..} if save.is_empty())))
        && disk.interrupted.lock().unwrap().is_none()
        && disk.incomplete_for(
            manifest_path,
            engine.saved_snapshot(),
            match &request.operation {
                Operation::OutputsGenerate { job_id, .. } => {
                    job_id.or_else(|| engine.snapshot().manifest.primary_job())
                }
                Operation::DirectReport { .. } | Operation::DirectFabrication { .. } => {
                    Some(eda_model::Id::nil())
                }
                _ => None,
            },
        )
    {
        return Response::error(
            request.request_id,
            revision,
            "MissingSource",
            "Required source missing or replaced. Repair missing files in the owning desktop or reopen the project.",
        );
    }
    if let Operation::SaveDependencies { documents } = &request.operation {
        return Response::ok(
            request.request_id,
            revision,
            engine.save_dependencies(documents),
        );
    }
    if let Operation::SaveSnapshot {
        document_id,
        destination,
        copy: false,
        expected_revision,
    } = &request.operation
        && engine.saved_snapshot().manifest.documents.iter().any(|d| {
            d.id == *document_id
                && manifest_path.with_file_name(&d.path).as_os_str() == destination.as_os_str()
        })
    {
        request.operation = Operation::SaveCurrent {
            expected_revision: Some(*expected_revision),
            document_id: Some(*document_id),
        };
    }
    if let Operation::SaveCurrent {
        expected_revision,
        document_id,
    } = request.operation
    {
        if expected_revision.is_some_and(|r| r != revision) {
            return Response::error(
                request.request_id,
                revision,
                "StaleRevision",
                "Session or revision changed. Review changes before saving.",
            );
        }
        request.operation = if let Some(document_id) = document_id {
            let manifest = &engine.snapshot().manifest;
            if manifest.id != document_id && !manifest.documents.iter().any(|d| d.id == document_id)
            {
                return Response::error(
                    request.request_id,
                    revision,
                    "MissingDocument",
                    "Unknown document",
                );
            }
            let named_addition = engine.pending().get(&document_id) == Some(&false)
                && manifest.documents.iter().all(|d| {
                    d.id == document_id
                        || !engine.pending().contains_key(&d.id)
                        || matches!(d.kind, SymbolLibrary | FootprintLibrary)
                });
            if !named_addition
                && engine
                    .save_dependencies(&[document_id])
                    .iter()
                    .any(|&id| id != document_id)
            {
                return Response::error(
                    request.request_id,
                    revision,
                    "LinkedDocuments",
                    "Review related changes and use Save All. Name interactive drafts in the editor.",
                );
            }
            Operation::SaveDocument { document_id }
        } else {
            Operation::SaveAll
        };
    }
    if matches!(request.operation, Operation::DesktopFiles) {
        return Response::ok(
            request.request_id,
            revision,
            disk.files(manifest_path, &engine),
        );
    }
    use eda_model::DocumentKind::*;
    let dependencies: &[_] = match &request.operation {
        Operation::Release {
            action: Release::Cancel,
            ..
        } => &[],
        Operation::Release { .. } => &[Schematic, Pcb, OutputJob],
        Operation::OutputsGenerate { .. } => &[OutputJob],
        Operation::BomSnapshot if !engine.snapshot().manifest.has(ActiveBom) => &[Schematic],
        Operation::ErcRun => &[Schematic],
        Operation::EcoPropose | Operation::EcoValidate { .. } => &[Schematic, Pcb],
        Operation::DirectReport { choices, .. }
            if matches!(
                choices.generator,
                eda_model::outputs::Generator::Bom
                    | eda_model::outputs::Generator::Consolidated
                    | eda_model::outputs::Generator::Variants
            ) =>
        {
            &[Schematic]
        }
        Operation::DrcRun
        | Operation::DrcOrdinary
        | Operation::DirectFabrication { .. }
        | Operation::DirectReport { .. }
        | Operation::Ipc2581 { .. }
        | Operation::ResolveRules { .. }
        | Operation::ProbeReport { .. } => &[Pcb],
        Operation::LocalVersions { document_id }
        | Operation::RestoreLocalVersion { document_id, .. }
        | Operation::FilterObjects { document_id, .. }
            if !engine
                .snapshot()
                .manifest
                .documents
                .iter()
                .any(|d| d.id == *document_id) =>
        {
            return Response::error(
                request.request_id,
                revision,
                "MissingDocument",
                "Unknown document",
            );
        }
        _ => &[],
    };
    if let Err(e) = engine.snapshot().manifest.require(dependencies) {
        return Response::error(request.request_id, revision, "MissingDocument", e);
    }
    if matches!(
        request.operation,
        Operation::GuardRequirements { .. }
            | Operation::GuardReviewedRequirements { .. }
            | Operation::MigrateRequirements { .. }
    ) && request.origin != eda_engine::undo::Origin::Desktop
    {
        return Response::error(
            request.request_id,
            revision,
            "DesktopOnly",
            "Review constraints in the desktop editor",
        );
    }
    if matches!(
        &request.operation,
        Operation::EcoPropose | Operation::EcoValidate { .. }
    ) || matches!(&request.operation,Operation::Execute{command,..} if matches!(command.as_ref(),eda_engine::Command::ApplyEco{..}))
    {
        if let Some(msg) = engine.eco_warning() {
            return Response::error(request.request_id, revision, "UnsavedConstraints", msg);
        }
        if engine.snapshot().manifest.managed().is_some()
            && engine.snapshot().manifest.constraints
                != engine.saved_snapshot().manifest.constraints
        {
            return Response::error(
                request.request_id,
                revision,
                "UnsavedConstraints",
                "Save source constraints in the project before Update PCB",
            );
        }
    }
    // Undo after one file was published would leave a clean in-memory
    // baseline that no longer exists on disk. Keep the exact retry available.
    let blocked = matches!(
        request.operation,
        Operation::Execute { .. }
            | Operation::RestoreLocalVersion { .. }
            | Operation::AddDocument { .. }
            | Operation::AddJobDefault { .. }
            | Operation::AddPcbDefault { .. }
            | Operation::ResolveDocuments { .. }
    );
    let saving = matches!(
        &request.operation,
        Operation::MigrateRequirements { .. }
            | Operation::SaveMembership { .. }
            | Operation::SaveNamed { .. }
            | Operation::AddBom { .. }
            | Operation::RemoveBom { .. }
            | Operation::AddDocument {
                kind: ActiveBom,
                ..
            }
            | Operation::SaveSnapshot { .. }
            | Operation::SaveDrawingAs { .. }
            | Operation::SaveDocumentAs { .. }
            | Operation::RenameDocument { .. }
            | Operation::SaveAll
            | Operation::SaveDocument { .. }
    ) || matches!(&request.operation,Operation::ResolveDocuments{save,..} | Operation::PrepareClose{save,..} if !save.is_empty());
    let mut interrupted = false;
    if blocked
        || saving
        || matches!(
            request.operation,
            Operation::PrepareClose { .. }
                | Operation::VersionControl {
                    action: vcs::Action::Reload
                        | vcs::Action::Restore(_)
                        | vcs::Action::Switch(_)
                        | vcs::Action::FastForward(_)
                        | vcs::Action::Resolve { .. }
                        | vcs::Action::ApplyMerge(_),
                    ..
                }
        )
    {
        let all;
        let selection = match &request.operation {
            Operation::SaveAll => {
                all = engine.dirty_documents().iter().copied().collect::<Vec<_>>();
                all.as_slice()
            }
            Operation::PrepareClose { save, .. } => save.as_slice(),
            _ => &[],
        };
        match disk.review_intent(manifest_path, selection) {
            Ok(value) => interrupted = value,
            Err(error) => {
                return Response::error(
                    request.request_id,
                    revision,
                    if matches!(request.operation, Operation::ResolveDocuments { .. }) && saving {
                        "SaveFailed"
                    } else {
                        "IncompleteSave"
                    },
                    error,
                );
            }
        }
    }
    if eda_engine::commands::attachments::pending(manifest_path)
        && (saving
            || matches!(
                request.operation,
                Operation::VersionControl { .. } | Operation::Execute { .. }
            ))
    {
        return Response::error(
            request.request_id,
            revision,
            "Recovery",
            "Reopen to finish the interrupted attachment save",
        );
    }
    let changed = || {
        vcs::fingerprint(manifest_path, engine.saved_snapshot())
            .map_or(true, |h| h != *disk.stamp.lock().unwrap())
    };
    if let Operation::Release {
        expected_revision,
        token,
        action,
    } = request.operation
    {
        let id = request.request_id;
        let fail = |m: String| Response::error(id, revision, "ReleaseFailed", m);
        let mut run = review.lock().unwrap();
        if token.is_nil() {
            return fail("Missing release token".into());
        }
        if matches!(action, Release::Cancel) {
            if run.token != token {
                return fail("Review expired · prepare again".into());
            }
            *run = Review::default();
            return Response::ok(id, revision, true);
        }
        if expected_revision != revision {
            return Response::error(
                id,
                revision,
                "StaleRevision",
                "Project changed · prepare again",
            );
        }
        if matches!(action, Release::Progress) {
            return Response::ok(
                id,
                revision,
                if run.token == token {
                    &run.progress
                } else {
                    "Waiting"
                },
            );
        }
        if !engine.dirty_documents().is_empty() || changed() {
            if run.token == token {
                *run = Review::default()
            }
            return fail(
                "Save all changes or reload changed project files before preparing".into(),
            );
        }
        if let Release::Prepare { config, bypass } = action {
            if run.token == token {
                return fail("Use a fresh release token to prepare again".into());
            }
            *run = Review {
                token,
                ..Default::default()
            };
            drop(run);
            // A reversal may republish byte-identical native files with
            // their earlier revisions. Keep live edit stamps monotonic, but
            // use the stamps recorded by the successful save for release.
            // prepare still compares all content with a fresh disk read.
            let mut state = engine.snapshot().clone();
            let saved = engine.saved_snapshot();
            state.pcb.revision = saved.pcb.revision;
            state.schematic.revision = saved.schematic.revision;
            for sheet in &mut state.schematic.sheets {
                if let Some((id, stamp)) = sheet.file.as_mut()
                    && let Some((_, revision)) = saved
                        .schematic
                        .sheets
                        .iter()
                        .filter_map(|s| s.file)
                        .find(|(saved_id, _)| saved_id == id)
                {
                    *stamp = revision;
                }
            }
            drop(engine);
            let prepared = eda_engine::release::prepare(
                &state,
                manifest_path,
                revision,
                config,
                bypass,
                |message| {
                    let mut run = review.lock().unwrap();
                    if run.token != token {
                        return Err(io::Error::other("Release stopped").into());
                    }
                    run.progress = message.into();
                    Ok(())
                },
            );
            let engine = owner.lock().unwrap();
            let mut run = review.lock().unwrap();
            if run.token != token || engine.revision() != revision {
                return fail("Release stopped or project changed · prepare again".into());
            }
            return match prepared {
                Ok(p) => {
                    let answer = Response::ok(
                        id,
                        revision,
                        serde_json::json!({"token":token,"report":p.report()}),
                    );
                    run.prepared = Some(p);
                    answer
                }
                Err(e) => fail(format!("{e:#}")),
            };
        }
        if run.token != token {
            return fail("Review expired · prepare again".into());
        }
        let Some(p) = run.prepared.take() else {
            return fail("Prepare before review or publication".into());
        };
        if let Release::Inspect { path } = action {
            if let Err(e) = p.verify(engine.snapshot(), manifest_path, revision) {
                return fail(format!("{e:#}"));
            }
            let answer = match path {
                None => Response::ok(id, revision, p.report()),
                Some(path) => match p.view(&path) {
                    Ok(text) => Response::ok(id, revision, text),
                    Err(e) => fail(e.to_string()),
                },
            };
            run.prepared = Some(p);
            return answer;
        }
        return match p.publish(engine.snapshot(), manifest_path, revision) {
            Ok(report) => Response::ok(id, revision, report),
            Err(e) => fail(format!("{e:#}")),
        };
    }
    if let Operation::VersionControl {
        action,
        stamp,
        expected_revision,
    } = request.operation
    {
        use vcs::Action;
        let repo = vcs::Repo::new(manifest_path);
        if matches!(action, Action::Status) && !repo.exists() {
            let stamp = match vcs::fingerprint(manifest_path, engine.saved_snapshot()) {
                Ok(hash) => hash,
                Err(e) => {
                    return Response::error(request.request_id, revision, "Disk", e.to_string());
                }
            };
            let changed_on_disk = !disk.current(manifest_path, engine.saved_snapshot());
            let status = vcs::Status {
                changed_on_disk,
                reload: if changed_on_disk {
                    repo.reload_review(&engine)
                } else {
                    Default::default()
                },
                stamp,
                ..Default::default()
            };
            return Response::ok(
                request.request_id,
                revision,
                vcs::Report {
                    status,
                    ..Default::default()
                },
            );
        }
        let external = !disk.current(manifest_path, engine.saved_snapshot());
        if revision != expected_revision && !matches!(action, Action::Status) {
            return Response::error(
                request.request_id,
                revision,
                "StaleRevision",
                "The project has changed. Refresh and review.",
            );
        }
        if matches!(
            action,
            Action::Fetch(_) | Action::Compare(_) | Action::Status
        ) {
            let reload =
                (external && matches!(action, Action::Status)).then(|| repo.reload_review(&engine));
            let mut snapshot = eda_engine::Engine::new(engine.snapshot().clone());
            drop(engine);
            return match repo.run(action, &mut snapshot, &stamp, external, request.origin) {
                Ok(mut report) => {
                    if let Some(review) = reload {
                        report.status.reload = review;
                    }
                    Response::ok(request.request_id, revision, report)
                }
                Err(e) => Response::error(request.request_id, revision, "Git", format!("{e:#}")),
            };
        }
        if matches!(action, Action::Reload) {
            let outcome = (|| -> anyhow::Result<_> {
                live.lock().unwrap().verify()?;
                let (automatic, review) =
                    reload_request.unwrap_or_else(|| (false, repo.reload_review(&engine)));
                anyhow::ensure!(
                    !automatic
                        || (record.mode == SessionMode::Visible
                            && request.origin == eda_engine::undo::Origin::Desktop
                            && external
                            && !review.dirty
                            && !review.history),
                    "Automatic reload cancelled. Review edits and undo history."
                );
                let mut status = repo.status(engine.snapshot())?;
                if status.root.is_empty() {
                    status.stamp = vcs::fingerprint(manifest_path, engine.saved_snapshot())?;
                }
                anyhow::ensure!(
                    status.stamp == stamp,
                    "Disk changed. Refresh and review again."
                );
                let (next, message) = repo.prepare_reload(&engine, &review)?;
                let leases = crate::owner::reserve_members(manifest_path, &next.manifest)?;
                let handle = same_file::Handle::from_path(manifest_path)?;
                let (baseline, stamp) = missing::Baseline::read(manifest_path, &next)?;
                live.lock().unwrap().verify()?;
                anyhow::ensure!(
                    repo.reload_review(&engine) == review
                        && stamp == vcs::fingerprint(manifest_path, &next)?
                        && handle == same_file::Handle::from_path(manifest_path)?
                        && leases.iter().all(|l| l.identity.is_some()
                            && l.identity.as_deref()
                                == same_file::Handle::from_path(&l.path).ok().as_ref()),
                    "Files changed during reload. Refresh and review again."
                );
                engine.reopen_project(next);
                *disk.members.lock().unwrap() = leases;
                *disk.manifest.lock().unwrap() = Some(handle);
                *disk.missing.lock().unwrap() = baseline;
                *disk.stamp.lock().unwrap() = stamp;
                Ok(vcs::Report {
                    message,
                    reloaded: true,
                    status,
                    ..Default::default()
                })
            })();
            return match outcome {
                Ok(report) => Response::ok(request.request_id, engine.revision(), report),
                Err(e) => Response::error(
                    request.request_id,
                    revision,
                    "ReloadFailed",
                    format!("Editor retained. {e:#}"),
                ),
            };
        }
        let reload = matches!(action, Action::Switch(_) | Action::FastForward(_));
        return match repo.run(action, &mut engine, &stamp, external, request.origin) {
            Ok(mut report) => {
                if reload {
                    disk.published(manifest_path, &engine);
                }
                report.status.changed_on_disk =
                    !disk.current(manifest_path, engine.saved_snapshot());
                Response::ok(request.request_id, engine.revision(), report)
            }
            Err(e) => Response::error(
                request.request_id,
                engine.revision(),
                "Git",
                format!("{e:#}"),
            ),
        };
    }
    let reviewed = matches!(
        request.operation,
        Operation::SaveAll | Operation::PrepareClose { .. }
    );
    let retry = (reviewed && interrupted)
        .then(|| verified_prior(manifest_path, engine.saved_snapshot()))
        .flatten()
        .filter(|(h, _)| h == &*disk.stamp.lock().unwrap());
    let resume = retry.is_some();
    if (saving || matches!(request.operation, Operation::BomSnapshot))
        && !resume
        && !disk.files(manifest_path, &engine).current
    {
        return Response::error(
            request.request_id,
            revision,
            "ExternalChange",
            "Project files changed on disk. Preserve your edits and compare in History & Version Control before saving.",
        );
    }
    if let Operation::RenameDocument {
        document_id,
        stem,
        expected_revision,
    } = request.operation
    {
        let result = (|| -> anyhow::Result<_> {
            anyhow::ensure!(
                expected_revision == revision,
                "Project changed. Reopen Rename."
            );
            let saved = engine.saved_snapshot().clone();
            let doc = saved
                .manifest
                .documents
                .iter()
                .find(|d| d.id == document_id)
                .ok_or_else(|| anyhow::anyhow!("Save the new document first"))?;
            let source = manifest_path.with_file_name(&doc.path);
            let target = source.with_file_name(format!(
                "{}.{}",
                stem,
                source.extension().unwrap_or_default().to_string_lossy()
            ));
            let _reservation = crate::lease::Lease::destination(&source, &target)?;
            let (mut warning, publication) = engine.rename_checked(
                manifest_path,
                document_id,
                &stem,
                || {
                    live.lock().unwrap().verify()?;
                    anyhow::ensure!(
                        disk.current(manifest_path, &saved),
                        "Project changed on disk"
                    );
                    Ok(())
                },
                || live.lock().unwrap().verify(),
            )?;
            if let Some(publication) = publication {
                disk.stamp.lock().unwrap().clear();
                let adopt = (|| -> anyhow::Result<()> {
                    let next = crate::lease::Lease::member(&target)?;
                    let held = disk.members.lock().unwrap();
                    anyhow::ensure!(
                        held.iter()
                            .any(|m| m.path == source && m.identity == next.identity),
                        "Source identity changed during rename"
                    );
                    drop(held);
                    disk.adopt_snapshot(manifest_path, &engine, vec![next], publication)
                })();
                if let Err(e) = adopt {
                    warning = Some(format!(
                        "Renamed {} to {}. Preserve changes and reopen for review · {e:#} {}",
                        source.display(),
                        target.display(),
                        warning.unwrap_or_default()
                    ));
                }
            }
            Ok(warning)
        })();
        return match result {
            Ok(warning) => Response::ok(
                request.request_id,
                engine.revision(),
                serde_json::json!({"warning":warning}),
            ),
            Err(e) => Response::error(
                request.request_id,
                revision,
                "RenameFailed",
                format!("{e:#}"),
            ),
        };
    }
    let snapshot = match &request.operation {
        Operation::SaveSnapshot {
            document_id,
            destination,
            copy,
            expected_revision,
        } => Some((
            *document_id,
            Ok(destination.clone()),
            *copy,
            *expected_revision,
        )),
        Operation::SaveDocumentAs {
            document_id,
            stem,
            expected_revision,
        }
        | Operation::SaveDrawingAs {
            document_id,
            stem,
            expected_revision,
        } => Some((
            *document_id,
            engine.member_destination(manifest_path, *document_id, stem),
            false,
            *expected_revision,
        )),
        _ => None,
    };
    if let Some((id, path, copy, expected)) = snapshot {
        if expected != revision {
            return Response::error(
                request.request_id,
                revision,
                "StaleRevision",
                "Project changed. Reopen Save As.",
            );
        }
        let result = (|| -> anyhow::Result<()> {
            let path = path?;
            #[cfg(windows)]
            let path = {
                eda_format::recovery::safe(&path)?;
                crate::lease::normalized(&path)
            };
            let mut leases = vec![];
            let saved = engine.saved_snapshot().clone();
            let publication = engine.publish_snapshot(
                manifest_path,
                id,
                &path,
                copy,
                |target, stage| {
                    let writer = crate::lease::Lease::acquire(target, true)?;
                    anyhow::ensure!(writer.identity.is_none(), "Destination appeared");
                    leases.push(writer.saved(stage)?);
                    Ok(())
                },
                || {
                    anyhow::ensure!(
                        disk.current(manifest_path, &saved),
                        "Project files changed during save"
                    );
                    Ok(())
                },
            )?;
            if let Some(publication) = publication {
                let adopt = disk.adopt_snapshot(manifest_path, &engine, leases, publication);
                if let Err(e) = adopt {
                    disk.stamp.lock().unwrap().clear();
                    anyhow::bail!(
                        "Published {} and {}. Preserve both files and reopen before saving. {e:#}",
                        path.display(),
                        manifest_path.display()
                    )
                }
            }
            Ok(())
        })();
        return match result {
            Ok(()) => Response::ok(request.request_id, engine.revision(), serde_json::json!({})),
            Err(e) => Response::error(
                request.request_id,
                engine.revision(),
                "SaveFailed",
                format!("{e:#}"),
            ),
        };
    }
    let save_request = request.request_id;
    let ordinary = saving
        && matches!(
            request.operation,
            Operation::SaveDocument { .. }
                | Operation::SaveAll
                | Operation::PrepareClose { .. }
                | Operation::ResolveDocuments { .. }
        );
    if ordinary {
        let baseline = retry
            .map(|(_, hashes)| hashes)
            .unwrap_or_else(|| disk.missing.lock().unwrap().reviewed(manifest_path));
        engine.swap_save_review(Some(baseline));
    }
    let mut response = dispatch_editor(&mut engine, manifest_path, request, resume, &disk.assets);
    let expected = engine.swap_save_review(None);
    if reviewed
        && response.error_code.as_deref() == Some("SaveFailed")
        && let Ok(Some(items)) = eda_format::project_io::inspect_save_intent(manifest_path)
        && items.iter().all(|i| matches!(i.state, "prior" | "target"))
    {
        *disk.interrupted.lock().unwrap() =
            std::fs::read(manifest_path.with_file_name(".eda/save-all.intent")).ok();
        response.error_message = Some(format!(
            "Incomplete save. Fix the write error, then retry Save All before editing. {}. {}",
            items
                .iter()
                .map(|i| format!(
                    "{} ({})",
                    manifest_path.with_file_name(&i.path).display(),
                    if i.state == "target" {
                        "saved"
                    } else {
                        "unsaved"
                    }
                ))
                .collect::<Vec<_>>()
                .join(", "),
            response.error_message.unwrap_or_default()
        ));
    }
    if saving && response.error_code.is_none() {
        *disk.interrupted.lock().unwrap() = None;
        if disk
            .publish_checked(manifest_path, engine.saved_snapshot(), expected.as_ref())
            .is_err()
        {
            return Response::error(
                save_request,
                engine.revision(),
                "ExternalChange",
                "Files changed during save. Review disk contents before continuing.",
            );
        }
    }
    response
}
fn dispatch_editor(
    engine: &mut eda_engine::Engine,
    manifest_path: &Path,
    request: Request,
    resume: bool,
    assets: &crate::ipc::assets::Cache,
) -> Response {
    let revision = engine.revision();
    if let Operation::AddJobDefault {
        expected_revision,
        job,
    } = request.operation
    {
        if expected_revision != revision || request.origin != eda_engine::undo::Origin::Desktop {
            return Response::error(
                request.request_id,
                revision,
                "StaleRevision",
                "Review Output Job settings in the current editor",
            );
        }
        return match engine.add_job_default(manifest_path, *job) {
            Ok(doc) => Response::ok(request.request_id, engine.revision(), doc),
            Err(e) => Response::error(request.request_id, revision, "AddFailed", e.to_string()),
        };
    }
    if let Operation::AddPcbDefault {
        expected_revision,
        board,
    } = request.operation
    {
        if expected_revision != revision || request.origin != eda_engine::undo::Origin::Desktop {
            return Response::error(
                request.request_id,
                revision,
                "StaleRevision",
                "Review PCB settings in the current editor",
            );
        }
        return match engine.add_pcb(manifest_path, &board) {
            Ok(doc) => Response::ok(request.request_id, engine.revision(), doc),
            Err(e) => Response::error(request.request_id, revision, "AddFailed", e.to_string()),
        };
    }
    if let Operation::AddDocument {
        expected_revision,
        kind,
        name,
        page,
    } = request.operation
    {
        if expected_revision != revision {
            return Response::error(
                request.request_id,
                revision,
                "StaleRevision",
                "Project changed before addition",
            );
        }
        if name.is_none() && request.origin != eda_engine::undo::Origin::Desktop {
            return Response::error(
                request.request_id,
                revision,
                "NameRequired",
                "Supply a project-relative document name",
            );
        }
        return match engine.add_document(manifest_path, kind, name.as_deref(), page.map(|p| *p)) {
            Ok(doc) => Response::ok(request.request_id, engine.revision(), doc),
            Err(e) => Response::error(request.request_id, revision, "AddFailed", e.to_string()),
        };
    }
    // Project library members share a component identity. Never split a pair
    // through an individual save or a selective close. First-save resources
    // continue through the existing all-new-documents transaction.
    let libraries = [
        engine.snapshot().symbols.id,
        engine.snapshot().footprints.id,
    ];
    let library_dirty =
        |id: &eda_model::Id| libraries.contains(id) && engine.dirty_documents().contains(id);
    let unsafe_choice = match &request.operation {
        Operation::SaveDocument { document_id } => libraries.contains(document_id),
        Operation::PrepareClose { save, discard, .. }
        | Operation::ResolveDocuments { save, discard, .. }
        | Operation::SaveNamed { save, discard, .. } => {
            (discard.iter().any(library_dirty)
                && libraries.iter().any(|id| {
                    library_dirty(id) && !discard.contains(id) && !engine.pending().contains_key(id)
                }))
                || (save.iter().any(library_dirty)
                    && libraries.iter().any(|id| {
                        library_dirty(id)
                            && !save.contains(id)
                            && !engine.pending().contains_key(id)
                    }))
        }
        _ => false,
    };
    if unsafe_choice {
        return Response::error(
            request.request_id,
            revision,
            "LinkedLibraries",
            "Save or discard both project libraries together.",
        );
    }
    let defer = matches!(request.operation, Operation::PrepareClose { .. });
    if !engine.pending().is_empty() {
        let mut names = Default::default();
        let choices = match &request.operation {
            Operation::SaveAll => {
                Some((engine.dirty_documents().iter().copied().collect(), vec![]))
            }
            Operation::SaveDocument { document_id } => Some((vec![*document_id], vec![])),
            Operation::PrepareClose {
                expected_revision,
                save,
                discard,
                ..
            }
            | Operation::SaveNamed {
                expected_revision,
                save,
                discard,
                ..
            }
            | Operation::ResolveDocuments {
                expected_revision,
                save,
                discard,
            } => {
                let mut seen = std::collections::HashSet::new();
                if *expected_revision != revision
                    || !save
                        .iter()
                        .chain(discard)
                        .all(|id| engine.dirty_documents().contains(id) && seen.insert(*id))
                {
                    return Response::error(
                        request.request_id,
                        revision,
                        "StaleRevision",
                        "Document selection changed. Review your choices again.",
                    );
                }
                if let Operation::SaveNamed { names: n, .. }
                | Operation::PrepareClose { names: n, .. } = &request.operation
                {
                    if request.origin != eda_engine::undo::Origin::Desktop {
                        return Response::error(
                            request.request_id,
                            revision,
                            "NameRequired",
                            "Name interactive drafts from the editor.",
                        );
                    }
                    names = n.clone();
                }
                Some((save.clone(), discard.clone()))
            }
            _ => None,
        };
        if let Some((save, discard)) = choices {
            let touched = engine
                .related_documents(&save)
                .into_iter()
                .chain(engine.related_documents(&discard))
                .any(|id| {
                    id == engine.snapshot().manifest.id || engine.pending().contains_key(&id)
                });
            if touched {
                return match engine.resolve_pending_for_close(
                    manifest_path,
                    &save,
                    &discard,
                    &names,
                    defer,
                ) {
                    Ok(()) => Response::ok(request.request_id, engine.revision(), true),
                    Err(e) => {
                        Response::error(request.request_id, revision, "SaveFailed", e.to_string())
                    }
                };
            }
        }
    }
    match request.operation {
        Operation::AddJobDefault { .. }
        | Operation::AddPcbDefault { .. }
        | Operation::SaveNamed { .. }
        | Operation::AddDocument { .. } => Response::error(
            request.request_id,
            revision,
            "StaleRevision",
            "Review the new documents again",
        ),
        Operation::SaveCurrent { .. }
        | Operation::SaveDependencies { .. }
        | Operation::DesktopFiles
        | Operation::Release { .. }
        | Operation::VersionControl { .. } => {
            unreachable!()
        }
        Operation::SaveMembership {
            expected_revision,
            change,
        } => {
            if expected_revision != revision || request.origin != eda_engine::undo::Origin::Desktop
            {
                return Response::error(
                    request.request_id,
                    revision,
                    "StaleRevision",
                    "Review membership in the current desktop project",
                );
            }
            let mut leases = vec![];
            match engine.save_membership(manifest_path, change, |path| {
                leases.push(if eda_engine::commands::attachments::kind(path).is_some() {
                    crate::lease::Lease::member(path)?
                } else {
                    crate::lease::Lease::acquire(path, true)?
                });
                Ok(())
            }) {
                Ok(()) => Response::ok(request.request_id, engine.revision(), true),
                Err(e) => {
                    Response::error(request.request_id, revision, "Membership", format!("{e:#}"))
                }
            }
        }
        Operation::GuardReviewedRequirements {
            expected_revision, ..
        } if expected_revision != revision => Response::error(
            request.request_id,
            revision,
            "StaleRevision",
            "Project changed during constraint review.",
        ),
        Operation::GuardReviewedRequirements { drafts, .. }
        | Operation::GuardRequirements { drafts } => {
            engine.guard_requirements(drafts);
            Response::ok(request.request_id, engine.revision(), true)
        }
        Operation::MigrateRequirements { expected_revision } => {
            match engine.migrate_requirements(manifest_path, expected_revision) {
                Ok(()) => Response::ok(request.request_id, engine.revision(), true),
                Err(m) => Response::error(request.request_id, revision, "Migration", m),
            }
        }
        Operation::Requirements => {
            let s = engine.snapshot();
            Response::ok(
                request.request_id,
                revision,
                serde_json::json!({
                    "project_id": s.manifest.id,
                    "manifest_revision": s.manifest.revision,
                    "schematic_revision": s.schematic.revision,
                    "pcb_revision": s.pcb.revision,
                    "mode": s.manifest.workflow(),
                    "rows": s.manifest.constraints,
                    "nets": eda_engine::requirements::nets(s),
                    "pcb_nets": s.pcb.nets.iter().map(|n| (n.id, &n.name)).collect::<std::collections::BTreeMap<_,_>>(),
                    "stack": eda_engine::requirements::Stack::linked(s),
                    "applied_rows": s.pcb.applied_constraints,
                    "applied_widths": s.pcb.nets.iter().flat_map(|n|s.pcb.board.layers().into_iter().filter(|l|s.pcb.board.signal(*l)).map(move |l|{
                        let v=eda_engine::checks::physical::settings(s,n.id,l.bit());
                        serde_json::json!({"net":n.id,"layer":l,"name":s.pcb.board.title(l),"width":[Some(v.default_track_width),v.preferred_track_width,v.maximum_track_width]})
                    })).collect::<Vec<_>>(),
                    "scope_ids": {
                        "project": "project_id",
                        "net": "PCB UUID from pcb_nets (constraints_set or legacy rows)",
                        "source_net": "compiled UUID from nets (constraints_replace)",
                        "class": "unique class UUID with compiled members from nets (constraints_replace)"
                    }
                }),
            )
        }
        Operation::StepEdit { .. }
        | Operation::Identity
        | Operation::Ready
        | Operation::OperationStatus => unreachable!(),
        Operation::ProjectGet => {
            let mut result = serde_json::to_value(&engine.snapshot().manifest).unwrap();
            result["workflow"] = engine.snapshot().manifest.workflow().into();
            result["variant_occurrences"] =
                serde_json::to_value(eda_engine::variants::rows(engine.snapshot())).unwrap();
            Response::ok(request.request_id, revision, result)
        }
        Operation::EditorDocuments => Response::ok(
            request.request_id,
            revision,
            (
                crate::ipc::assets::encode(
                    engine.snapshot(),
                    request.known_steps.as_deref(),
                    assets,
                ),
                engine.history_actions(),
                engine.pending(),
                engine.dirty_documents(),
                engine
                    .pending_job()
                    .then_some(engine.snapshot().output_job.id),
            ),
        ),
        Operation::EditorSnapshot => Response::ok(
            request.request_id,
            revision,
            (
                crate::ipc::assets::encode(
                    engine.snapshot(),
                    request.known_steps.as_deref(),
                    assets,
                ),
                engine.history_actions(),
            ),
        ),
        Operation::HistoryActions => {
            Response::ok(request.request_id, revision, engine.history_actions())
        }
        Operation::BomSnapshot | Operation::Snapshot => Response::ok(
            request.request_id,
            revision,
            crate::ipc::assets::encode(engine.snapshot(), request.known_steps.as_deref(), assets),
        ),
        Operation::RedoTip => Response::ok(request.request_id, revision, engine.redo_tip()),
        Operation::LocalVersions { document_id } => match crate::local_history::versions(
            manifest_path,
            &engine.snapshot().manifest,
            document_id,
        ) {
            Ok(versions) => Response::ok(request.request_id, revision, versions),
            Err(e) => Response::error(
                request.request_id,
                revision,
                "HistoryReadFailed",
                e.to_string(),
            ),
        },
        Operation::RestoreLocalVersion {
            document_id,
            key,
            expected_revision,
        } => {
            if expected_revision != revision {
                return Response::error(
                    request.request_id,
                    revision,
                    "StaleRevision",
                    "Project changed since reviewing local history",
                );
            }
            match crate::local_history::restore(manifest_path, engine.snapshot(), document_id, &key)
            {
                Ok(cmd) => match engine.execute_as(expected_revision, cmd, request.origin) {
                    Ok(result) => Response::ok(request.request_id, engine.revision(), result),
                    Err(e) => {
                        Response::error(request.request_id, revision, e.code(), e.to_string())
                    }
                },
                Err(e) => Response::error(
                    request.request_id,
                    revision,
                    "HistoryReadFailed",
                    e.to_string(),
                ),
            }
        }
        Operation::HistoryGet => Response::ok(request.request_id, revision, engine.undo_tip()),
        Operation::ResolveRules { net_id, layer } => {
            let s = engine.snapshot();
            if !s.pcb.nets.iter().any(|n| n.id == net_id) || !s.pcb.board.layers().contains(&layer)
            {
                Response::error(
                    request.request_id,
                    revision,
                    "UnknownId",
                    "unknown PCB net or layer",
                )
            } else if let Err(reason) = eda_engine::requirements::board(s) {
                Response::error(request.request_id, revision, "ConflictingRules", reason)
            } else {
                let policy = &s.pcb.board.routing;
                let r = eda_engine::checks::physical::resolve(
                    s,
                    net_id,
                    layer.bit(),
                    &eda_engine::checks::constraints(s),
                );
                let name = |i: Option<usize>| i.map(|i| &policy.rules[i].name);
                Response::ok(
                    request.request_id,
                    revision,
                    serde_json::json!({"source_widths":eda_engine::requirements::scoped_on(&s.pcb.applied_constraints,net_id,Some(layer)),"project_widths":eda_engine::requirements::project_cells(&s.pcb.applied_constraints,Some(layer)),"settings":r.settings,"dimensions_um":{"width":r.sizes[0],"diameter":r.sizes[1],"drill":r.sizes[2],"clearance":r.gap,"ring":r.ring},"profile":policy.profile(),"size_sources":{"width":r.sources[0].map(name),"diameter":r.sources[1].map(name),"drill":r.sources[2].map(name)},"overrides":{"width":name(r.width),"clearance":name(r.clearance),"diameter":name(r.diameter),"drill":name(r.drill)}}),
                )
            }
        }
        Operation::DocumentGet { document_id } => {
            match queries::document_get(engine.snapshot(), document_id) {
                Some(value) => Response::ok(request.request_id, revision, value),
                None => Response::error(
                    request.request_id,
                    revision,
                    "UnknownId",
                    "document not found",
                ),
            }
        }
        Operation::ObjectGet { object_id } => {
            match queries::object_get(engine.snapshot(), object_id) {
                Some(value) => Response::ok(request.request_id, revision, value),
                None => Response::error(
                    request.request_id,
                    revision,
                    "UnknownId",
                    "object not found",
                ),
            }
        }
        Operation::ProbeReport { stage } => {
            let s = engine.snapshot();
            let rows = eda_engine::testpoints::report_rows(s, stage);
            Response::ok(
                request.request_id,
                revision,
                serde_json::json!({"stage":stage,"sites":rows,"coverage_csv":eda_engine::testpoints::coverage_report(s)}),
            )
        }
        Operation::FilterObjects {
            document_id,
            expression,
        } => match eda_engine::filter::matching(engine.snapshot(), document_id, &expression) {
            Ok(ids) => Response::ok(
                request.request_id,
                revision,
                serde_json::json!({"object_ids":ids}),
            ),
            Err(reason) => Response::error(request.request_id, revision, "InvalidQuery", reason),
        },
        Operation::ObjectFind {
            document_id,
            kind,
            cursor,
            limit,
        } => match cursor_index(cursor.as_deref(), revision, document_id, kind.as_deref()) {
            Ok(index) => match queries::object_find(
                engine.snapshot(),
                document_id,
                kind.as_deref(),
                index,
                limit,
            ) {
                Some(value) => Response::ok(
                    request.request_id,
                    revision,
                    serde_json::json!({
                        "items": value.items,
                        "next_cursor": value.next_cursor.map(|next| serde_json::to_string(&(revision,document_id,kind,next)).unwrap()),
                    }),
                ),
                None => Response::error(
                    request.request_id,
                    revision,
                    "InvalidCursor",
                    "document or cursor not found",
                ),
            },
            Err(code) => Response::error(
                request.request_id,
                revision,
                code,
                "cursor is invalid or belongs to an earlier revision",
            ),
        },
        Operation::Execute {
            preserve_wire_segments,
            expected_revision,
            command,
        } => {
            if matches!(
                command.as_ref(),
                eda_engine::Command::NumberSheets { .. }
                    | eda_engine::Command::SetProjectOptions {
                        automatic: Some(_),
                        ..
                    }
            ) && let Err(e) =
                eda_engine::numbering::writable(&engine.snapshot().manifest, manifest_path)
            {
                return Response::error(request.request_id, revision, "ReadOnly", e);
            }
            let comparison = match command.as_ref() {
                eda_engine::Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                } => Some((
                    proposal.clone(),
                    enabled_row_ids.clone(),
                    engine.snapshot().pcb.clone(),
                )),
                _ => None,
            };
            match engine.execute_with_options(
                expected_revision,
                *command,
                request.origin,
                !preserve_wire_segments,
            ) {
                Ok(result) => {
                    if let Some((proposal, enabled, before)) = comparison {
                        let mut receipt = serde_json::to_value(&result).unwrap();
                        let mut pending = eco::validate_rows(&proposal, &enabled);
                        pending.retain(|r| result.pending_eco_row_ids.contains(&r.row_id));
                        for check in &mut pending {
                            if !check.enabled {
                                check.reason = Some("Disabled".into())
                            }
                        }
                        receipt["proposal_id"] = serde_json::json!(proposal.id);
                        receipt["executed_row_ids"] = serde_json::json!(result.changed_object_ids);
                        receipt["pending"] = serde_json::json!(pending);
                        receipt["synchronized"] = serde_json::json!(
                            eco::propose(engine.snapshot(), engine.revision())
                                .pending_count()
                                .is_ok_and(|n| n == 0)
                        );
                        receipt["affected_object_ids"] =
                            serde_json::json!(eco::affected(&before, &engine.snapshot().pcb));
                        return Response::ok(request.request_id, engine.revision(), receipt);
                    }
                    Response::ok(request.request_id, engine.revision(), result)
                }
                Err(error) => Response::error(
                    request.request_id,
                    engine.revision(),
                    error.code(),
                    error.to_string(),
                ),
            }
        }
        Operation::EcoPropose => Response::ok(
            request.request_id,
            revision,
            eco::propose(engine.snapshot(), revision),
        ),
        Operation::EcoValidate {
            proposal,
            enabled_row_ids,
        } => {
            if let Some(message) = proposal.unavailable {
                return Response::error(request.request_id, revision, "UnavailableEco", message);
            }
            if proposal.project_revision != revision
                || proposal.schematic_revision != engine.snapshot().schematic.revision
                || proposal.pcb_revision != engine.snapshot().pcb.revision
                || proposal.symbol_revision != engine.snapshot().symbols.revision
                || proposal.footprint_revision != engine.snapshot().footprints.revision
                || proposal.constraint_revision != engine.snapshot().manifest.revision
            {
                Response::error(
                    request.request_id,
                    revision,
                    "StaleEco",
                    "ECO proposal inputs changed",
                )
            } else {
                if let Err(error) = eco::check_pending_swaps(engine.snapshot()) {
                    return Response::error(
                        request.request_id,
                        revision,
                        error.code(),
                        error.to_string(),
                    );
                }
                if let Err(reason) =
                    eco::verify_selection(engine.snapshot(), &proposal, &enabled_row_ids)
                {
                    return Response::error(request.request_id, revision, "StaleEco", reason);
                }
                let mut rows = eco::validate_rows(&proposal, &enabled_row_ids);
                if let Err(reason) = engine.check_eco(&proposal, &enabled_row_ids) {
                    for check in rows.iter_mut().filter(|r| r.enabled && r.valid) {
                        check.valid = false;
                        check.reason = Some(reason.to_string());
                    }
                }
                Response::ok(
                    request.request_id,
                    revision,
                    serde_json::json!({"proposal_id":proposal.id,"rows":rows}),
                )
            }
        }
        Operation::ErcRun => Response::ok(
            request.request_id,
            revision,
            checks::validate_circuit(engine.snapshot()),
        ),
        Operation::DrcRun => {
            let batch = checks::batch::run(engine.snapshot());
            let mut response = Response::ok(request.request_id, revision, batch.findings);
            if batch.incomplete {
                response.error_code = Some("IncompleteDrc".into());
                response.error_message = Some(batch.notes.join(" · "));
            }
            response.warnings = batch.notes;
            response
        }
        Operation::DrcOrdinary => {
            Response::ok(request.request_id, revision, checks::drc(engine.snapshot()))
        }
        Operation::DocumentStatus => {
            Response::ok(request.request_id, revision, engine.dirty_documents())
        }
        Operation::PrepareClose {
            expected_revision,
            save,
            discard,
            ..
        }
        | Operation::ResolveDocuments {
            expected_revision,
            save,
            discard,
        } => {
            let mut seen = std::collections::HashSet::new();
            if expected_revision != revision
                || !save
                    .iter()
                    .chain(&discard)
                    .all(|id| engine.dirty_documents().contains(id) && seen.insert(*id))
            {
                return Response::error(
                    request.request_id,
                    revision,
                    "StaleRevision",
                    "Document state changed. Review the close choices again.",
                );
            }
            let save = engine.related_documents(&save);
            if save.iter().any(|id| discard.contains(id))
                || engine
                    .related_documents(&discard)
                    .iter()
                    .any(|id| !discard.contains(id))
            {
                return Response::error(
                    request.request_id,
                    revision,
                    "LinkedDocuments",
                    "Save or discard the related project documents together. Use the project close review for a linked discard.",
                );
            }
            let restored = if discard.is_empty() {
                None
            } else {
                match engine.prepare_discard(&discard) {
                    Ok(next) => Some(next),
                    Err(error) => {
                        return Response::error(
                            request.request_id,
                            revision,
                            "DiscardFailed",
                            error,
                        );
                    }
                }
            };
            if let Err(error) = engine.validate_library_save(&save) {
                return Response::error(request.request_id, revision, "LinkedLibraries", error);
            }
            if let Err(error) = engine.publish_documents(manifest_path, &save, false, resume) {
                return Response::error(
                    request.request_id,
                    revision,
                    "SaveFailed",
                    error.to_string(),
                );
            }
            if !defer
                && let Some(next) = restored
                && let Err(error) = engine.commit_discard_as(next, request.origin)
            {
                return Response::error(
                    request.request_id,
                    engine.revision(),
                    error.code(),
                    error.to_string(),
                );
            }
            Response::ok(request.request_id, engine.revision(), true)
        }
        Operation::SaveSnapshot { .. }
        | Operation::SaveDrawingAs { .. }
        | Operation::SaveDocumentAs { .. } => unreachable!("handled with disk reservations"),
        Operation::AddBom {
            expected_revision,
            name,
            settings,
        } => {
            if expected_revision != revision {
                return Response::error(
                    request.request_id,
                    revision,
                    "StaleRevision",
                    "Project changed. Retry creation.",
                );
            }
            match engine.add_bom(manifest_path, &name, *settings) {
                Ok(d) => Response::ok(request.request_id, engine.revision(), d),
                Err(e) => Response::error(request.request_id, revision, "AddFailed", e.to_string()),
            }
        }
        Operation::RemoveBom { expected_revision } => {
            if expected_revision != revision {
                return Response::error(
                    request.request_id,
                    revision,
                    "StaleRevision",
                    "Project changed. Retry removal.",
                );
            }
            match engine.remove_bom(manifest_path) {
                Ok(()) => Response::ok(request.request_id, engine.revision(), true),
                Err(e) => {
                    Response::error(request.request_id, revision, "RemoveFailed", e.to_string())
                }
            }
        }
        Operation::RenameDocument { .. } => unreachable!(),
        Operation::SaveAll => {
            let dirty: Vec<_> = engine.dirty_documents().iter().copied().collect();
            match engine.publish_documents(manifest_path, &dirty, false, resume) {
                Ok(()) => Response::ok(
                    request.request_id,
                    revision,
                    serde_json::json!({"saved":true}),
                ),
                Err(error) => Response::error(
                    request.request_id,
                    revision,
                    "SaveFailed",
                    error.to_string(),
                ),
            }
        }
        Operation::SaveDocument { document_id } => {
            if document_id == engine.snapshot().manifest.id
                && !engine.dirty_documents().contains(&document_id)
            {
                return Response::ok(request.request_id, revision, true);
            }
            let group = engine.related_documents(&[document_id]);
            if let Err(error) = engine.validate_library_save(&group) {
                return Response::error(request.request_id, revision, "LinkedLibraries", error);
            }
            match engine.publish_documents(manifest_path, &group, true, false) {
                Ok(()) => Response::ok(
                    request.request_id,
                    revision,
                    serde_json::json!({"saved_document_id":document_id}),
                ),
                Err(error) => Response::error(
                    request.request_id,
                    revision,
                    "SaveFailed",
                    error.to_string(),
                ),
            }
        }
        Operation::Ipc2581 {
            checked_revision, ..
        }
        | Operation::DirectReport {
            checked_revision, ..
        }
        | Operation::DirectFabrication {
            checked_revision, ..
        }
        | Operation::OutputsGenerate {
            checked_revision, ..
        } if checked_revision != revision => Response::error(
            request.request_id,
            revision,
            "StaleRevision",
            "checked revision differs from current project revision",
        ),
        Operation::Ipc2581 {
            destination,
            settings,
            ..
        } => {
            match eda_engine::exchange::export(engine.snapshot(), revision, &destination, settings)
            {
                Ok(result) => Response::ok(request.request_id, revision, result),
                Err(error) => Response::error(
                    request.request_id,
                    revision,
                    "OutputFailed",
                    error.to_string(),
                ),
            }
        }
        Operation::DirectReport {
            destination,
            choices,
            ..
        } => match choices.generate(engine.snapshot(), revision, &destination) {
            Ok(result) => Response::ok(request.request_id, revision, result),
            Err(error) => Response::error(
                request.request_id,
                revision,
                "OutputFailed",
                error.to_string(),
            ),
        },
        Operation::DirectFabrication {
            destination,
            registration,
            layers,
            drill,
            ..
        } => match export::direct(
            engine.snapshot(),
            revision,
            &destination,
            registration,
            layers,
            drill,
        ) {
            Ok(result) => Response::ok(request.request_id, revision, result),
            Err(error) => Response::error(
                request.request_id,
                revision,
                "OutputFailed",
                error.to_string(),
            ),
        },
        Operation::OutputsGenerate {
            destination,
            job_id,
            ..
        } => {
            let view;
            let state = if let Some(id) = job_id {
                match engine.snapshot().job_view(id) {
                    Ok(s) => {
                        view = s;
                        &view
                    }
                    Err(e) => {
                        return Response::error(request.request_id, revision, "UnknownJob", e);
                    }
                }
            } else {
                engine.snapshot()
            };
            match eda_engine::release::direct(state, manifest_path, revision, &destination) {
                Ok(result) => Response::ok(request.request_id, revision, result),
                Err(error) => Response::error(
                    request.request_id,
                    revision,
                    "OutputFailed",
                    error.to_string(),
                ),
            }
        }
    }
}

#[derive(Default)]
struct Review {
    token: eda_model::Id,
    progress: String,
    prepared: Option<eda_engine::release::Prepared>,
}

/// Reconstruct the owner's pre-write fingerprint, substituting verified
/// history only for journal targets already published. Unrelated documents
/// remain covered by the normal disk guard. The format writer checks every
/// rendered target against the same intent before resuming.
type SaveReview = std::collections::BTreeMap<std::path::PathBuf, String>;
fn verified_prior(
    manifest: &Path,
    saved: &eda_model::ProjectState,
) -> Option<(String, SaveReview)> {
    let mut review = SaveReview::new();
    use sha2::{Digest, Sha256};
    use std::fs;
    let root = manifest.parent()?;
    let journal: eda_format::project_io::SaveIntent =
        serde_json::from_slice(&fs::read(root.join(".eda/save-all.intent")).ok()?).ok()?;
    let mut hash = Sha256::new();
    let digest = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    for name in vcs::files(saved, manifest).ok()? {
        let path = root.join(&name);
        let mut bytes = fs::read(&path).ok()?;
        review.insert(path.clone(), digest(&bytes));
        if let Some(e) = journal.entries.iter().find(|e| e.path == name) {
            let prior = e.prior_hash.as_ref()?;
            let actual = digest(&bytes);
            if actual == e.target_hash {
                bytes = eda_format::history::retained_in(
                    &eda_format::history::member_dir(root, &saved.manifest, e.document_id).ok()?,
                )
                .ok()?
                .into_iter()
                .filter_map(|p| fs::read(p).ok())
                .find(|v| &digest(v) == prior)?;
            } else if &actual != prior {
                return None;
            }
        }
        hash.update(name.as_bytes());
        hash.update([0, 1]);
        hash.update(bytes);
    }
    Some((format!("{:x}", hash.finalize()), review))
}

#[cfg(test)]
#[test]
fn failed_snapshot_adoption_does_not_rebase_onto_a_changed_destination() -> anyhow::Result<()> {
    use crate::lease::Lease;
    use std::fs;
    for changed in ["target", "manifest", "peer"] {
        for replace in [true, false] {
            let root = std::env::temp_dir().join(format!("adopt-{}", eda_model::Id::new_v4()));
            let path = root.join("A.edaproj");
            let mut e = eda_engine::Engine::new(eda_engine::fixture::power_io());
            eda_format::project_io::save_all(&path, e.snapshot())?;
            let disk = Disk {
                assets: Default::default(),
                production_token: None,
                running: Default::default(),
                receipts: Default::default(),
                missing: Default::default(),
                interrupted: Mutex::new(None),
                manifest: Mutex::new(None),
                stamp: Mutex::new(String::new()),
                members: Default::default(),
            };
            disk.published(&path, &e);
            assert!(disk.files(&path, &e).current);
            let mut leases = vec![];
            let target = root.join("Board.edapcb");
            let publication = e.publish_snapshot(
                &path,
                e.snapshot().pcb.id,
                &target,
                false,
                |name, stage| {
                    leases.push(Lease::acquire(name, true)?.saved(stage)?);
                    Ok(())
                },
                || Ok(()),
            )?;
            let subject = match changed {
                "manifest" => path.clone(),
                "peer" => path.with_file_name(
                    &e.snapshot()
                        .manifest
                        .documents
                        .iter()
                        .find(|d| d.id == e.snapshot().schematic.id)
                        .unwrap()
                        .path,
                ),
                _ => target.clone(),
            };
            let bytes = if replace {
                fs::rename(&subject, root.join("prior"))?;
                fs::read(root.join("prior"))?
            } else {
                b"foreign".to_vec()
            };
            fs::write(&subject, &bytes)?;
            assert!(
                disk.adopt_snapshot(&path, &e, leases, publication.unwrap())
                    .is_err(),
                "{changed} {replace}"
            );
            assert!(!disk.files(&path, &e).current);
            assert!(disk.stamp.lock().unwrap().is_empty());
            assert_eq!(fs::read(subject)?, bytes);
            drop(disk);
            fs::remove_dir_all(root)?;
        }
    }
    Ok(())
}

#[test]
fn no_op_publication_never_adopts_a_later_manifest_or_untouched_member() -> anyhow::Result<()> {
    use std::fs;
    for name in ["power_io.edaproj", "power_io.cfsch"] {
        let root = std::env::temp_dir().join(format!("save-adoption-{}", eda_model::Id::new_v4()));
        let path = root.join("power_io.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::power_io())?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let path = &host.record.manifest_path;
        let client = crate::ipc::Client::attach_as(path, eda_engine::undo::Origin::Desktop)?;
        assert_eq!(client.request(Operation::SaveAll)?.error_message, None);
        {
            let engine = host.engine.lock().unwrap();
            let saved = engine.saved_snapshot();
            let (baseline, stamp) = missing::Baseline::read(path, saved)?;
            assert_eq!(stamp, vcs::fingerprint(path, saved)?);
            let reviewed = baseline.reviewed(path);
            let changed = path.with_file_name(name);
            fs::OpenOptions::new()
                .append(true)
                .open(&changed)?
                .write_all(b"# foreign\n")?;
            assert!(
                host.disk
                    .finish_publication(path, saved, baseline, stamp)
                    .is_err()
            );
            assert!(!host.disk.current(path, saved));
            assert!(
                host.disk
                    .publish_checked(path, saved, Some(&reviewed))
                    .is_err()
            );
            assert_eq!(host.disk.missing.lock().unwrap().reviewed(path), reviewed);
            assert!(fs::read(changed)?.ends_with(b"# foreign\n"));
        }
        assert!(!host.desktop_files().current);
        assert!(client.request(Operation::SaveAll)?.error_code.is_some());
        drop(host);
        fs::remove_dir_all(root)?;
    }
    Ok(())
}
