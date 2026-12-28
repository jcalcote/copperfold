pub(crate) mod assets;
use eda_engine::eco::EcoProposal;
use eda_engine::{Command, CommandResult};
use eda_model::{Id, ProjectRevision, ProjectState};
use interprocess::local_socket::{Name, Stream, prelude::*};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::owner::{OwnerError, OwnerRecord, read_record};

/// File identities come from the owner's held handles, even if a pathname
/// has subsequently been replaced. A client must never bless the replacement
/// by sampling a fresh handle while closing its view.
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct DesktopFiles {
    pub current: bool,
    pub manifest: Option<u64>,
    pub members: Vec<(PathBuf, u64)>,
}
pub fn file_identity(handle: &same_file::Handle) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    handle.hash(&mut hash);
    hash.finish()
}

const MAX_MESSAGE: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "operation", content = "args", rename_all = "snake_case")]
pub enum Operation {
    Identity,
    Ready,
    SaveMembership {
        expected_revision: ProjectRevision,
        change: eda_engine::commands::attachments::Change,
    },
    Release {
        expected_revision: ProjectRevision,
        token: Id,
        action: Release,
    },
    VersionControl {
        action: eda_engine::vcs::Action,
        stamp: String,
        expected_revision: ProjectRevision,
    },
    AddBom {
        expected_revision: ProjectRevision,
        name: String,
        settings: Box<eda_model::bom::Settings>,
    },
    RemoveBom {
        expected_revision: ProjectRevision,
    },
    AddJobDefault {
        expected_revision: ProjectRevision,
        job: Box<eda_model::OutputJob>,
    },
    AddPcbDefault {
        expected_revision: ProjectRevision,
        board: Box<eda_model::Board>,
    },
    AddDocument {
        expected_revision: ProjectRevision,
        kind: eda_model::DocumentKind,
        name: Option<String>,
        page: Option<Box<eda_model::schematic::SheetDefaults>>,
    },
    BomSnapshot,
    EditorDocuments,
    /// Validate close choices and publish saves, retaining every unsaved edit.
    PrepareClose {
        expected_revision: ProjectRevision,
        save: Vec<Id>,
        discard: Vec<Id>,
        names: std::collections::BTreeMap<Id, String>,
    },
    SaveNamed {
        expected_revision: ProjectRevision,
        save: Vec<Id>,
        discard: Vec<Id>,
        names: std::collections::BTreeMap<Id, String>,
    },
    ProjectGet,
    Snapshot,
    EditorSnapshot,
    HistoryActions,
    HistoryGet,
    LocalVersions {
        document_id: Id,
    },
    RestoreLocalVersion {
        document_id: Id,
        key: String,
        expected_revision: ProjectRevision,
    },
    RedoTip,
    ResolveRules {
        net_id: Id,
        layer: eda_model::Layer,
    },
    DocumentGet {
        document_id: Id,
    },
    ObjectGet {
        object_id: Id,
    },
    ProbeReport {
        stage: eda_engine::testpoints::Stage,
    },
    FilterObjects {
        document_id: Id,
        expression: String,
    },
    ObjectFind {
        document_id: Id,
        kind: Option<String>,
        cursor: Option<String>,
        limit: usize,
    },
    Execute {
        #[serde(default)]
        preserve_wire_segments: bool,
        expected_revision: ProjectRevision,
        command: Box<Command>,
    },
    GuardReviewedRequirements {
        expected_revision: ProjectRevision,
        drafts: [bool; 2],
    },
    GuardRequirements {
        drafts: [bool; 2],
    },
    MigrateRequirements {
        expected_revision: ProjectRevision,
    },
    Requirements,
    EcoPropose,
    EcoValidate {
        proposal: EcoProposal,
        enabled_row_ids: Vec<Id>,
    },
    ErcRun,
    DrcRun,
    DrcOrdinary,
    OperationStatus,
    StepEdit {
        expected_revision: ProjectRevision,
        footprint: Id,
        model: Box<eda_model::schematic::StepModel>,
        reused: Vec<(usize, String)>,
    },
    DocumentStatus,
    DesktopFiles,
    ResolveDocuments {
        expected_revision: ProjectRevision,
        save: Vec<Id>,
        discard: Vec<Id>,
    },
    SaveAll,
    SaveCurrent {
        expected_revision: Option<ProjectRevision>,
        document_id: Option<Id>,
    },
    SaveDependencies {
        documents: Vec<Id>,
    },
    SaveSnapshot {
        document_id: Id,
        destination: PathBuf,
        copy: bool,
        expected_revision: ProjectRevision,
    },
    SaveDrawingAs {
        document_id: Id,
        stem: String,
        expected_revision: ProjectRevision,
    },
    SaveDocumentAs {
        document_id: Id,
        stem: String,
        expected_revision: ProjectRevision,
    },
    RenameDocument {
        document_id: Id,
        stem: String,
        expected_revision: ProjectRevision,
    },
    SaveDocument {
        document_id: Id,
    },
    Ipc2581 {
        destination: PathBuf,
        checked_revision: ProjectRevision,
        settings: eda_engine::exchange::Settings,
    },
    DirectReport {
        destination: PathBuf,
        checked_revision: ProjectRevision,
        choices: Box<eda_engine::export::DirectReport>,
    },
    DirectFabrication {
        destination: PathBuf,
        checked_revision: ProjectRevision,
        registration: eda_model::outputs::Registration,
        layers: Vec<String>,
        drill: bool,
    },
    OutputsGenerate {
        #[serde(default)]
        job_id: Option<Id>,
        destination: PathBuf,
        checked_revision: ProjectRevision,
    },
}

impl Operation {
    pub(crate) fn long_task(&self) -> Option<(&'static str, Option<&Path>)> {
        Some(match self {
            Self::DrcRun | Self::DrcOrdinary => ("DRC", None),
            Self::OutputsGenerate { destination, .. } => ("Output Job", Some(destination)),
            Self::DirectFabrication { destination, .. } => ("Fabrication", Some(destination)),
            Self::DirectReport { destination, .. } => ("Report", Some(destination)),
            Self::Ipc2581 { destination, .. } => ("IPC-2581", Some(destination)),
            _ => return None,
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub progress: bool,
    #[serde(default)]
    pub known_steps: Option<Vec<String>>,
    #[serde(default)]
    pub origin: eda_engine::undo::Origin,
    pub request_id: Id,
    pub project_id: Id,
    pub session_id: Id,
    pub token: Id,
    pub operation: Operation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Response {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub request_id: Id,
    pub project_revision: ProjectRevision,
    pub result: Option<serde_json::Value>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

impl Response {
    pub fn ok<T: Serialize>(request_id: Id, revision: ProjectRevision, result: T) -> Self {
        Self {
            request_id,
            project_revision: revision,
            warnings: vec![],
            result: Some(serde_json::to_value(result).expect("serializable response")),
            error_code: None,
            error_message: None,
        }
    }
    pub fn error(
        request_id: Id,
        revision: ProjectRevision,
        code: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            request_id,
            project_revision: revision,
            warnings: vec![],
            result: None,
            error_code: Some(code.into()),
            error_message: Some(message.into()),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("owner error: {0}")]
    Owner(#[from] OwnerError),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("WrongOwner: session identity mismatch. Reopen the intended project and reconnect.")]
    WrongResponse,
    #[error(
        "SessionUnavailable: project is opening or closing. Reconnect to the intended project."
    )]
    SessionUnavailable,
    #[error("{0}")]
    Rejected(String),
}

pub fn read_line_bounded(stream: &mut impl Read) -> io::Result<Vec<u8>> {
    read_frame(&mut io::BufReader::new(stream))
}
fn read_frame(stream: &mut impl io::BufRead) -> io::Result<Vec<u8>> {
    use std::io::BufRead;
    let mut bytes = vec![];
    stream
        .take((MAX_MESSAGE + 1) as u64)
        .read_until(b'\n', &mut bytes)?;
    if bytes.pop() != Some(b'\n') {
        return Err(if bytes.len() >= MAX_MESSAGE {
            io::Error::new(io::ErrorKind::InvalidData, "IPC message too large")
        } else {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "IPC closed before message end. Inspect operation status and output before retrying.",
            )
        });
    }
    Ok(bytes)
}

pub(crate) fn socket_name(endpoint: &str) -> io::Result<Name<'_>> {
    #[cfg(target_os = "macos")]
    {
        Path::new(endpoint).to_fs_name::<interprocess::local_socket::GenericFilePath>()
    }
    #[cfg(not(target_os = "macos"))]
    {
        endpoint.to_ns_name::<interprocess::local_socket::GenericNamespaced>()
    }
}

fn connect(endpoint: &str) -> io::Result<Stream> {
    Stream::connect(socket_name(endpoint)?)
}

#[derive(Clone)]
pub struct Client {
    cache: assets::Cache,
    origin: eda_engine::undo::Origin,
    pub record: OwnerRecord,
}

impl Client {
    pub fn attach(manifest_path: &Path) -> Result<Self, ClientError> {
        Self::attach_as(manifest_path, eda_engine::undo::Origin::Unspecified)
    }
    pub fn attach_as(
        manifest_path: &Path,
        origin: eda_engine::undo::Origin,
    ) -> Result<Self, ClientError> {
        let client = Self::bind(manifest_path, origin)?;
        // Startup needs an authenticated client for the initial snapshot
        // before the window can activate the owner.
        client.check_identity(Operation::Identity)?;
        Ok(client)
    }

    fn bind(manifest_path: &Path, origin: eda_engine::undo::Origin) -> Result<Self, ClientError> {
        let record = read_record(manifest_path)?;
        if record.manifest_path != manifest_path.canonicalize()? || record.protocol_version != 1 {
            return Err(ClientError::WrongResponse);
        }
        Ok(Self {
            record,
            origin,
            cache: Default::default(),
        })
    }

    pub fn wait_for_owner(
        path: &Path,
        origin: eda_engine::undo::Origin,
    ) -> Result<Self, ClientError> {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            match Self::bind(path, origin) {
                Err(ClientError::Owner(OwnerError::RecordUnavailable))
                    if std::time::Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(40))
                }
                result => {
                    let client = result?;
                    client.wait_ready()?;
                    return Ok(client);
                }
            }
        }
    }

    /// Only poll identity on the pinned session. Never resubmit a command.
    pub fn wait_ready(&self) -> Result<(), ClientError> {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match self.verify() {
                Err(ClientError::SessionUnavailable) if std::time::Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(40))
                }
                result => return result.map(|_| ()),
            }
        }
    }

    pub(crate) fn private(record: OwnerRecord) -> Self {
        Self {
            record,
            cache: Default::default(),
            origin: eda_engine::undo::Origin::Cli,
        }
    }

    pub fn verify(&self) -> Result<Response, ClientError> {
        self.check_identity(Operation::Ready)
    }

    fn check_identity(&self, operation: Operation) -> Result<Response, ClientError> {
        if read_record(&self.record.manifest_path)? != self.record {
            return Err(ClientError::WrongResponse);
        }
        let response = self.request(operation)?;
        if response.error_code.as_deref() == Some("SessionUnavailable") {
            return Err(ClientError::SessionUnavailable);
        }
        if response.result.as_ref() != Some(&serde_json::to_value(&self.record)?) {
            return Err(ClientError::WrongResponse);
        }
        Ok(response)
    }

    pub fn request(&self, operation: Operation) -> Result<Response, ClientError> {
        // Named pipes lack portable send/receive timeouts. Bound the whole
        // exchange, including connect and partial frames. Never replay a write.
        let deadline = match operation {
            Operation::Identity | Operation::Ready => 2,
            Operation::OperationStatus | Operation::ProjectGet | Operation::DocumentStatus => 5,
            _ => 120,
        };
        let client = self.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let request_id = Id::new_v4();
        let task = operation.long_task().map(|(name, _)| name);
        let start = std::time::Instant::now();
        thread::spawn(move || {
            let _ = tx.send(Some(client.exchange(operation, request_id, &tx)));
        });
        let response = loop {
            let reply=rx.recv_timeout(Duration::from_secs(deadline)).map_err(|_| {
                let message=format!("OwnerUnavailable. Outcome unknown for {request_id}. Reconnect and inspect operation status and output before retrying.");
                ClientError::Io(io::Error::new(io::ErrorKind::TimedOut,message))
            })?;
            if let Some(response) = reply {
                break response?;
            }
            eprintln!(
                "{} · project {} · session {} · request {} · working {} s",
                task.unwrap_or_default(),
                self.record.project_id,
                self.record.session_id,
                request_id,
                start.elapsed().as_secs()
            );
        };
        for w in &response.warnings {
            eda_format::recovery::warn(w.clone());
        }
        Ok(response)
    }

    fn exchange(
        &self,
        operation: Operation,
        request_id: Id,
        tx: &std::sync::mpsc::SyncSender<Option<Result<Response, ClientError>>>,
    ) -> Result<Response, ClientError> {
        let start = std::time::Instant::now();
        let known = self.cache.lock().unwrap().clone();
        let mut operation = operation;
        assets::compress(&mut operation, &known);
        let progress = operation.long_task().is_some();
        let snapshot = matches!(
            operation,
            Operation::EditorDocuments
                | Operation::EditorSnapshot
                | Operation::Snapshot
                | Operation::BomSnapshot
        );
        let tuple = matches!(
            operation,
            Operation::EditorDocuments | Operation::EditorSnapshot
        );
        let request = Request {
            progress,
            known_steps: snapshot.then(|| known.keys().cloned().collect()),
            origin: self.origin,
            request_id,
            project_id: self.record.project_id,
            session_id: self.record.session_id,
            token: self.record.token,
            operation,
        };
        let mut last_error = None;
        for _ in 0..10 {
            match connect(&self.record.endpoint) {
                Ok(mut stream) => {
                    #[cfg(unix)]
                    {
                        use interprocess::local_socket::traits::StreamCommon;
                        use std::os::unix::fs::MetadataExt;
                        let user = std::fs::metadata(crate::owner::runtime_dir()?)?.uid();
                        if stream.peer_creds()?.euid() != Some(user) {
                            return Err(ClientError::WrongResponse);
                        }
                        let timeout = Some(Duration::from_secs(120));
                        stream.set_send_timeout(timeout)?;
                        stream.set_recv_timeout(timeout)?;
                    }
                    let mut bytes = serde_json::to_vec(&request)?;
                    bytes.push(b'\n');
                    stream.write_all(&bytes)?;
                    let mut reader = io::BufReader::new(stream);
                    loop {
                        let frame = read_frame(&mut reader)?;
                        let mut response: Response = serde_json::from_slice(&frame)?;
                        if response.request_id != request_id
                            || response.project_revision.session_id != self.record.session_id
                        {
                            return Err(ClientError::WrongResponse);
                        }

                        if progress
                            && response.error_code.as_deref() == Some("Working")
                            && response.result.as_ref()
                                == Some(&serde_json::json!(self.record.project_id))
                        {
                            if tx.send(None).is_err() {
                                return Err(ClientError::SessionUnavailable);
                            }
                            continue;
                        }
                        if snapshot && let Some(value) = response.result.as_mut() {
                            let state = if tuple {
                                value.get_mut(0).ok_or(ClientError::WrongResponse)?
                            } else {
                                value
                            };
                            assets::decode(state, &known, &self.cache)?;
                        }
                        if std::env::var_os("COPPERFOLD_IPC_METRICS").is_some() {
                            eprintln!(
                                "IPC snapshot={snapshot} revision={} sent={} received={} elapsed={:?}",
                                response.project_revision.sequence,
                                bytes.len(),
                                frame.len() + 1,
                                start.elapsed()
                            );
                        }
                        return Ok(response);
                    }
                }
                Err(error) => {
                    last_error = Some(error);
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
        Err(ClientError::Io(io::Error::other(format!(
            "Project session disconnected. Reopen the intended project and reconnect. {}",
            last_error.expect("attempts")
        ))))
    }

    pub fn snapshot(&self) -> Result<ProjectState, ClientError> {
        let response = self.request(Operation::Snapshot)?;
        serde_json::from_value(response.result.ok_or(ClientError::WrongResponse)?)
            .map_err(ClientError::from)
    }

    pub fn execute(
        &self,
        expected_revision: ProjectRevision,
        command: Command,
    ) -> Result<Response, ClientError> {
        self.execute_with_options(expected_revision, command, true)
    }
    pub fn execute_with_options(
        &self,
        expected_revision: ProjectRevision,
        command: Command,
        optimize_wires: bool,
    ) -> Result<Response, ClientError> {
        self.request(Operation::Execute {
            preserve_wire_segments: !optimize_wires,
            expected_revision,
            command: Box::new(command),
        })
    }

    pub fn propose_eco(&self) -> Result<EcoProposal, ClientError> {
        let response = self.request(Operation::EcoPropose)?;
        if let Some(e) = response.error_message {
            return Err(ClientError::Rejected(e));
        }
        serde_json::from_value(response.result.ok_or(ClientError::WrongResponse)?)
            .map_err(ClientError::from)
    }

    pub fn last_command_result(&self, response: Response) -> Result<CommandResult, ClientError> {
        serde_json::from_value(response.result.ok_or(ClientError::WrongResponse)?)
            .map_err(ClientError::from)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Release {
    Prepare {
        config: eda_engine::release::Config,
        bypass: bool,
    },
    Inspect {
        path: Option<String>,
    },
    Progress,
    Cancel,
    Publish,
}
