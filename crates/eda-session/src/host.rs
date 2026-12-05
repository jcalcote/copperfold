use crate::ipc::{Operation, Request, Response, read_line_bounded, socket_name};
use crate::owner::{OwnerError, OwnerRecord, ProjectOwner, SessionMode};
use eda_engine::{checks, eco, export, queries};
use eda_format::project_io::{save_documents, save_one};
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

pub struct Host {
    pub record: OwnerRecord,
    pub engine: Arc<Mutex<eda_engine::Engine>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn cursor_index(cursor: Option<&str>, revision: ProjectRevision) -> Result<usize, &'static str> {
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    let mut parts = cursor.split(':');
    let session = parts
        .next()
        .and_then(|part| part.parse::<eda_model::Id>().ok())
        .ok_or("InvalidCursor")?;
    let sequence = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .ok_or("InvalidCursor")?;
    let index = parts
        .next()
        .and_then(|part| part.parse::<usize>().ok())
        .ok_or("InvalidCursor")?;
    if parts.next().is_some() {
        return Err("InvalidCursor");
    }
    if session != revision.session_id || sequence != revision.sequence {
        return Err("StaleCursor");
    }
    Ok(index)
}

impl Host {
    pub fn start(manifest_path: &Path, mode: SessionMode) -> Result<Self, HostError> {
        let owner = ProjectOwner::acquire(manifest_path, mode)?;
        let record = owner.record.clone();
        let engine = owner.engine.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let ready = std::sync::mpsc::sync_channel(1);
        let stop_thread = stop.clone();
        let worker = thread::spawn(move || {
            let result = serve(owner, stop_thread, &ready.0);
            if let Err(error) = result {
                eprintln!("session host stopped: {error}");
            }
        });
        ready
            .1
            .recv()
            .map_err(|_| io::Error::other("session listener failed"))??;
        Ok(Self {
            record,
            engine,
            stop,
            thread: Some(worker),
        })
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(name) = socket_name(&self.record.endpoint) {
            let _ = interprocess::local_socket::Stream::connect(name);
        }
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

fn serve(
    owner: ProjectOwner,
    stop: Arc<AtomicBool>,
    ready: &std::sync::mpsc::SyncSender<io::Result<()>>,
) -> io::Result<()> {
    let name = socket_name(&owner.record.endpoint)?;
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
    for connection in listener.incoming() {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let Ok(mut connection) = connection else {
            continue;
        };
        let owner_engine = owner.engine.clone();
        let owner_record = owner.record.clone();
        let manifest_path = owner.manifest_path().to_path_buf();
        thread::spawn(move || {
            #[cfg(unix)]
            {
                use interprocess::local_socket::traits::StreamCommon;
                use std::os::unix::fs::MetadataExt;
                let current_uid =
                    std::fs::metadata(crate::owner::runtime_dir().expect("runtime dir"))
                        .map(|metadata| metadata.uid());
                if connection.peer_creds().ok().and_then(|creds| creds.euid()) != current_uid.ok() {
                    return;
                }
            }
            let Ok(bytes) = read_line_bounded(&mut connection) else {
                return;
            };
            let Ok(request) = serde_json::from_slice::<Request>(&bytes) else {
                return;
            };
            let response = dispatch(&owner_record, &owner_engine, &manifest_path, request);
            if let Ok(mut bytes) = serde_json::to_vec(&response) {
                bytes.push(b'\n');
                let _ = connection.write_all(&bytes);
            }
        });
    }
    Ok(())
}

fn dispatch(
    record: &OwnerRecord,
    engine: &Mutex<eda_engine::Engine>,
    manifest_path: &Path,
    request: Request,
) -> Response {
    let mut engine = engine.lock().expect("engine mutex poisoned");
    let revision = engine.revision();
    if request.project_id != record.project_id
        || request.session_id != record.session_id
        || request.token != record.token
    {
        return Response::error(
            request.request_id,
            revision,
            "WrongOwner",
            "owner handshake failed",
        );
    }
    match request.operation {
        Operation::ProjectGet => {
            Response::ok(request.request_id, revision, &engine.snapshot().manifest)
        }
        Operation::EditorSnapshot => Response::ok(
            request.request_id,
            revision,
            (engine.snapshot(), engine.history_actions()),
        ),
        Operation::HistoryActions => {
            Response::ok(request.request_id, revision, engine.history_actions())
        }
        Operation::Snapshot => Response::ok(request.request_id, revision, engine.snapshot()),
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
            match crate::local_history::restore(
                manifest_path,
                &engine.snapshot().manifest,
                document_id,
                &key,
            ) {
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
        } => match cursor_index(cursor.as_deref(), revision) {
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
                        "next_cursor": value.next_cursor.map(|next| format!("{}:{}:{next}", revision.session_id, revision.sequence)),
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
            expected_revision,
            command,
        } => match engine.execute_as(expected_revision, command, request.origin) {
            Ok(result) => Response::ok(request.request_id, engine.revision(), result),
            Err(error) => Response::error(
                request.request_id,
                engine.revision(),
                error.code(),
                error.to_string(),
            ),
        },
        Operation::EcoPropose => Response::ok(
            request.request_id,
            revision,
            eco::propose(engine.snapshot(), revision),
        ),
        Operation::EcoValidate {
            proposal,
            enabled_row_ids,
        } => {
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
                let rows = eco::validate_rows(&proposal, &enabled_row_ids);
                Response::ok(
                    request.request_id,
                    revision,
                    serde_json::json!({"proposal_id":proposal.id,"rows":rows}),
                )
            }
        }
        Operation::ErcRun => {
            Response::ok(request.request_id, revision, checks::erc(engine.snapshot()))
        }
        Operation::DrcRun => {
            Response::ok(request.request_id, revision, checks::drc(engine.snapshot()))
        }
        Operation::DocumentStatus => {
            Response::ok(request.request_id, revision, engine.dirty_documents())
        }
        Operation::ResolveDocuments {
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
                    "Save or discard the related schematic documents together. Use the project close review for a linked discard.",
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
            if let Err(error) = save_documents(manifest_path, engine.snapshot(), Some(&save)) {
                return Response::error(
                    request.request_id,
                    revision,
                    "SaveFailed",
                    error.to_string(),
                );
            }
            engine.mark_saved(&save);
            if let Some(next) = restored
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
        Operation::SaveAll => {
            let dirty: Vec<_> = engine.dirty_documents().iter().copied().collect();
            match save_documents(manifest_path, engine.snapshot(), Some(&dirty)) {
                Ok(()) => {
                    engine.mark_saved(&dirty);
                    Response::ok(
                        request.request_id,
                        revision,
                        serde_json::json!({"saved":true}),
                    )
                }
                Err(error) => Response::error(
                    request.request_id,
                    revision,
                    "SaveFailed",
                    error.to_string(),
                ),
            }
        }
        Operation::SaveDocument { document_id } => {
            let group = engine.related_documents(&[document_id]);
            let saved = if group.len() == 1 {
                save_one(manifest_path, engine.snapshot(), document_id)
            } else {
                save_documents(manifest_path, engine.snapshot(), Some(&group))
            };
            match saved {
                Ok(()) => {
                    engine.mark_saved(&group);
                    Response::ok(
                        request.request_id,
                        revision,
                        serde_json::json!({"saved_document_id":document_id}),
                    )
                }
                Err(error) => Response::error(
                    request.request_id,
                    revision,
                    "SaveFailed",
                    error.to_string(),
                ),
            }
        }
        Operation::OutputsGenerate {
            checked_revision, ..
        } if checked_revision != revision => Response::error(
            request.request_id,
            revision,
            "StaleRevision",
            "checked revision differs from current project revision",
        ),
        Operation::OutputsGenerate { destination, .. } => {
            match export::generate(engine.snapshot(), revision, &destination) {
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
