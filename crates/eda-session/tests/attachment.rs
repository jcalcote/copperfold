use eda_engine::{Command, Coordinate, fixture};
use eda_format::project_io::save_all;
use eda_model::{Id, Unit};
use eda_session::host::Host;
use eda_session::ipc::{Client, Operation};
use eda_session::owner::{OwnerError, SessionMode};

#[test]
fn one_owner_and_stale_client_edit() {
    let folder = std::env::temp_dir().join(format!("eda-session-{}", Id::new_v4()));
    let manifest = folder.join("power_io.edaproj");
    let state = fixture::power_io();
    save_all(&manifest, &state).expect("fixture save");
    let file = folder.join("power_io.cfsch");
    let original = std::fs::read(&file).unwrap();
    let host = Host::start(&manifest, SessionMode::Background).expect("start host");
    assert!(matches!(
        Host::start(&manifest, SessionMode::Visible),
        Err(eda_session::host::HostError::Owner(
            OwnerError::AlreadyOwned
        ))
    ));
    let client = Client::attach_as(&manifest, eda_engine::undo::Origin::Mcp).expect("attach");
    let first = client.request(Operation::ProjectGet).expect("project get");
    assert_eq!(first.project_revision.session_id, host.record.session_id);
    let expected = first.project_revision;
    let result = client
        .execute(
            expected,
            Command::PlaceNetLabel {
                sheet_id: state.schematic.sheets[0].id,
                position: Coordinate {
                    x: "1".into(),
                    y: "1".into(),
                    unit: Unit::Millimeter,
                },
                name: "TEST".into(),
            },
        )
        .expect("first edit");
    assert!(result.error_code.is_none());
    let stale = client
        .execute(
            expected,
            Command::PlaceNetLabel {
                sheet_id: state.schematic.sheets[0].id,
                position: Coordinate {
                    x: "2".into(),
                    y: "1".into(),
                    unit: Unit::Millimeter,
                },
                name: "STALE".into(),
            },
        )
        .expect("stale response");
    assert!(stale.error_code.is_some());
    assert_eq!(
        client.snapshot().expect("snapshot").schematic.labels.len(),
        state.schematic.labels.len() + 1
    );
    let actions = |c: &Client| {
        serde_json::from_value::<[Option<eda_engine::undo::HistoryAction>; 2]>(
            c.request(Operation::HistoryActions)
                .unwrap()
                .result
                .unwrap(),
        )
        .unwrap()
    };
    let [Some(tip), None] = actions(&client) else {
        panic!("expected the MCP edit at the undo tip");
    };
    assert_eq!(tip.origin, eda_engine::undo::Origin::Mcp);
    let desktop = Client::attach_as(&manifest, eda_engine::undo::Origin::Desktop).unwrap();
    let save = || {
        let result = client
            .request(Operation::SaveDocument {
                document_id: state.schematic.id,
            })
            .unwrap();
        assert_eq!(result.error_code, None);
        std::fs::read(&file).unwrap()
    };
    let edited = save();
    assert_ne!(edited, original);
    let undo = desktop
        .execute(
            result.project_revision,
            Command::Undo {
                transaction_id: tip.transaction_id,
            },
        )
        .unwrap();
    assert!(undo.error_code.is_none());
    assert_eq!(actions(&client), [None, Some(tip.clone())]);
    assert_eq!(save(), original);
    assert!(host.desktop_files().current);
    let redo = desktop
        .execute(
            undo.project_revision,
            Command::Redo {
                transaction_id: tip.transaction_id,
            },
        )
        .unwrap();
    assert!(redo.error_code.is_none());
    assert_eq!(actions(&client), [Some(tip), None]);
    assert_eq!(
        client.request(Operation::SaveAll).expect("save").error_code,
        None
    );
    assert_eq!(std::fs::read(&file).unwrap(), edited);
    assert!(host.desktop_files().current);
    drop(host);
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn save_active_discard_other_and_observe_from_second_client() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = eda_format::project_io::load_project(&fixture).unwrap();
    let folder = std::env::temp_dir().join(format!("copperfold-save-{}", Id::new_v4()));
    let manifest = folder.join("power_io.edaproj");
    save_all(&manifest, &state).unwrap();
    let sheet_path = folder.join("power_io.edasch");
    let original_sheet = std::fs::read(&sheet_path).unwrap();
    let host = Host::start(&manifest, SessionMode::Visible).unwrap();
    let editor = Client::attach(&manifest).unwrap();
    let observer = Client::attach(&manifest).unwrap();
    let dirty = || -> Vec<Id> {
        serde_json::from_value(
            observer
                .request(Operation::DocumentStatus)
                .unwrap()
                .result
                .unwrap(),
        )
        .unwrap()
    };
    let rev = || {
        editor
            .request(Operation::ProjectGet)
            .unwrap()
            .project_revision
    };
    let parts = state
        .schematic
        .components
        .iter()
        .take(2)
        .map(|c| c.id)
        .collect();
    editor
        .execute(
            rev(),
            Command::SetComponentValues {
                component_ids: parts,
                value: "changed".into(),
            },
        )
        .unwrap();
    let after_sheet = rev();
    let tracks: Vec<_> = state.pcb.tracks.iter().take(2).map(|t| t.id).collect();
    let width = |ids| Command::SetTrackWidths {
        track_ids: ids,
        width: "0.31".into(),
        unit: Unit::Millimeter,
    };
    let bad = editor
        .execute(rev(), width(vec![tracks[0], Id::new_v4()]))
        .unwrap();
    assert!(bad.error_code.is_some());
    assert_eq!(after_sheet, rev());
    editor.execute(rev(), width(tracks.clone())).unwrap();
    assert_eq!(dirty().len(), 2);
    // A failed grouped save must retain both pending edits, including the discard choice.
    let intent = folder.join(".eda/save-all.intent");
    std::fs::write(&intent, b"incomplete journal").unwrap();
    let at = rev();
    let failed = observer
        .request(Operation::ResolveDocuments {
            expected_revision: at,
            save: vec![state.pcb.id],
            discard: vec![state.schematic.id],
        })
        .unwrap();
    assert_eq!(failed.error_code.as_deref(), Some("SaveFailed"));
    assert_eq!(rev(), at);
    assert_eq!(dirty().len(), 2);
    std::fs::remove_file(intent).unwrap();
    let discard = |rev| Operation::ResolveDocuments {
        expected_revision: rev,
        save: vec![],
        discard: vec![state.schematic.id],
    };
    assert_eq!(
        observer
            .request(discard(after_sheet))
            .unwrap()
            .error_code
            .as_deref(),
        Some("StaleRevision")
    );
    assert!(
        editor
            .request(Operation::SaveDocument {
                document_id: state.pcb.id
            })
            .unwrap()
            .error_code
            .is_none()
    );
    assert_eq!(dirty(), vec![state.schematic.id]);
    assert!(
        observer
            .request(discard(rev()))
            .unwrap()
            .error_code
            .is_none()
    );
    assert!(dirty().is_empty());
    let undo = editor
        .request(Operation::HistoryGet)
        .unwrap()
        .result
        .unwrap();
    editor
        .execute(
            rev(),
            Command::Undo {
                transaction_id: serde_json::from_value(undo).unwrap(),
            },
        )
        .unwrap();
    assert_eq!(dirty(), vec![state.schematic.id]);
    let redo = editor.request(Operation::RedoTip).unwrap().result.unwrap();
    editor
        .execute(
            rev(),
            Command::Redo {
                transaction_id: serde_json::from_value(redo).unwrap(),
            },
        )
        .unwrap();
    assert!(dirty().is_empty());
    editor.request(Operation::SaveAll).unwrap();
    drop(host);
    let reopened = eda_format::project_io::load_project(&manifest).unwrap();
    assert_eq!(std::fs::read(&sheet_path).unwrap(), original_sheet);
    assert_eq!(reopened.schematic, state.schematic);
    let changed: Vec<_> = reopened
        .pcb
        .tracks
        .iter()
        .zip(&state.pcb.tracks)
        .filter(|(a, b)| a != b)
        .map(|(t, _)| t.id)
        .collect();
    assert_eq!(changed, tracks);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn historical_schematic_restores_in_session_and_can_be_undone_before_save() {
    let dir = std::env::temp_dir().join(format!("copperfold-version-{}", Id::new_v4()));
    let path = dir.join("test.edaproj");
    let state = fixture::power_io();
    let id = state.schematic.id;
    save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Background).unwrap();
    let client = Client::attach(&path).unwrap();
    let initial = client
        .request(Operation::ProjectGet)
        .unwrap()
        .project_revision;
    let edit = client
        .execute(
            initial,
            Command::SetComponent {
                component_id: state.schematic.components[0].id,
                designator: None,
                value: Some("revised".into()),
                footprint_id: None,
            },
        )
        .unwrap();
    assert!(edit.error_code.is_none());
    assert!(
        client
            .request(Operation::SaveDocument { document_id: id })
            .unwrap()
            .error_code
            .is_none()
    );
    let r = client
        .request(Operation::LocalVersions { document_id: id })
        .unwrap();
    let versions: Vec<eda_session::local_history::Version> =
        serde_json::from_value(r.result.unwrap()).unwrap();
    let restore = |expected_revision, key| {
        client
            .request(Operation::RestoreLocalVersion {
                document_id: id,
                key,
                expected_revision,
            })
            .unwrap()
    };
    assert_eq!(
        restore(initial, versions[0].key.clone())
            .error_code
            .as_deref(),
        Some("StaleRevision")
    );
    assert!(
        restore(edit.project_revision, "invalid.bak".into())
            .error_code
            .is_some()
    );
    let restored = restore(edit.project_revision, versions[0].key.clone());
    assert!(restored.error_code.is_none());
    assert_eq!(
        client.snapshot().unwrap().schematic.components,
        state.schematic.components
    );
    assert_eq!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .schematic
            .components[0]
            .value,
        "revised"
    );
    let result: eda_engine::CommandResult =
        serde_json::from_value(restored.result.unwrap()).unwrap();
    client
        .execute(
            restored.project_revision,
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(
        client.snapshot().unwrap().schematic.components[0].value,
        "revised"
    );
    drop(host);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn external_edits_block_overwrites_without_losing_the_editor_copy() {
    use eda_engine::vcs::{Action, Report};
    let folder = std::env::temp_dir().join(format!("copperfold-external-{}", Id::new_v4()));
    let manifest = folder.join("power_io.edaproj");
    let mut state = fixture::power_io();
    state
        .manifest
        .attachments
        .insert(Id::new_v4(), "Design notes.txt".into());
    state.manifest.sync_display_order();
    save_all(&manifest, &state).unwrap();
    std::fs::write(folder.join("Design notes.txt"), b"project assets").unwrap();
    let host = Host::start(&manifest, SessionMode::Background).unwrap();
    let client = Client::attach(&manifest).unwrap();
    let revision = client
        .request(Operation::DocumentStatus)
        .unwrap()
        .project_revision;
    let result = client
        .execute(
            revision,
            Command::PlaceNetLabel {
                sheet_id: state.schematic.sheets[0].id,
                position: Coordinate {
                    x: "1".into(),
                    y: "1".into(),
                    unit: Unit::Millimeter,
                },
                name: "LOCAL".into(),
            },
        )
        .unwrap();
    assert!(result.error_code.is_none());
    let mut external = state.clone();
    external.schematic.components[0].value = "EXTERNAL".into();
    save_all(&manifest, &external).unwrap();
    for op in [
        Operation::SaveAll,
        Operation::SaveDocument {
            document_id: state.schematic.id,
        },
    ] {
        assert_eq!(
            client.request(op).unwrap().error_code.as_deref(),
            Some("ExternalChange")
        );
    }
    let r = client
        .request(Operation::VersionControl {
            action: Action::Status,
            stamp: String::new(),
            expected_revision: revision,
        })
        .unwrap();
    let report: Report = serde_json::from_value(r.result.unwrap()).unwrap();
    assert!(report.status.changed_on_disk);
    assert_eq!(
        client.snapshot().unwrap().schematic.labels.len(),
        state.schematic.labels.len() + 1
    );
    assert_eq!(
        eda_format::project_io::load_project(&manifest)
            .unwrap()
            .schematic
            .components[0]
            .value,
        "EXTERNAL"
    );
    let editor_before = client.snapshot().unwrap();
    let recovery = folder.join(".eda/recovery");
    std::fs::write(&recovery, b"blocked").unwrap();
    let failed = client
        .request(Operation::VersionControl {
            action: Action::Reload,
            stamp: report.status.stamp.clone(),
            expected_revision: r.project_revision,
        })
        .unwrap();
    assert_eq!(failed.error_code.as_deref(), Some("ReloadFailed"));
    assert_eq!(client.snapshot().unwrap(), editor_before);
    assert_eq!(std::fs::read(&recovery).unwrap(), b"blocked");
    std::fs::remove_file(&recovery).unwrap();
    let r = client
        .request(Operation::VersionControl {
            action: Action::Reload,
            stamp: report.status.stamp,
            expected_revision: r.project_revision,
        })
        .unwrap();
    assert!(r.error_code.is_none(), "{:?}", r.error_message);
    assert_eq!(
        client.snapshot().unwrap().schematic.components[0].value,
        "EXTERNAL"
    );
    let dir = std::fs::read_dir(folder.join(".eda/recovery"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        std::fs::read(dir.join("Design notes.txt")).unwrap(),
        b"project assets"
    );
    let backup = eda_format::project_io::load_project(&dir.join("power_io.edaproj")).unwrap();
    assert_eq!(
        backup.schematic.labels.len(),
        state.schematic.labels.len() + 1
    );
    assert_ne!(backup.schematic.components[0].value, "EXTERNAL");
    drop(host);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn desktop_switch_keeps_discarded_board_until_revision_checked_retirement() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = eda_format::project_io::load_project(&fixture).unwrap();
    let folder = std::env::temp_dir().join(format!("copperfold-handoff-{}", Id::new_v4()));
    let path = folder.join("power_io.edaproj");
    save_all(&path, &original).unwrap();
    let host = Host::prepare_visible(&path).unwrap();
    let actor = Client::attach(&path).unwrap();
    let desktop = Client::attach_as(&path, eda_engine::undo::Origin::Desktop).unwrap();
    let change = |name: &str| Command::SetComponentValues {
        component_ids: vec![original.schematic.components[0].id],
        value: name.into(),
    };
    let initial = actor
        .request(Operation::DocumentStatus)
        .unwrap()
        .project_revision;
    assert_eq!(
        actor
            .execute(initial, change("early"))
            .unwrap()
            .error_code
            .as_deref(),
        Some("SessionUnavailable")
    );
    host.activate();
    let sheet = desktop.execute(initial, change("saved")).unwrap();
    assert_eq!(sheet.error_message, None);
    let edit = desktop
        .execute(
            sheet.project_revision,
            Command::SetTrackWidths {
                track_ids: vec![original.pcb.tracks[0].id],
                width: "0.31".into(),
                unit: Unit::Millimeter,
            },
        )
        .unwrap();
    assert_eq!(edit.error_message, None);
    let prepare = |expected_revision| {
        desktop
            .request(Operation::PrepareClose {
                expected_revision,
                save: vec![original.schematic.id],
                discard: vec![original.pcb.id],
                names: Default::default(),
            })
            .unwrap()
    };
    let prepared = prepare(edit.project_revision);
    assert_eq!(prepared.error_message, None);
    let after_save = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(after_save.pcb, original.pcb);
    let active = actor.snapshot().unwrap();
    assert_ne!(active.pcb, original.pcb);
    assert_eq!(active.schematic, after_save.schematic);
    assert_ne!(active.schematic, original.schematic);
    // Hold the handoff here and run an attached write in the exact gap
    // between save and receiving the new project.
    let late = actor
        .execute(prepared.project_revision, change("second"))
        .unwrap();
    assert_eq!(late.error_message, None);
    assert!(!host.retire(prepared.project_revision));
    let retained = actor.snapshot().unwrap();
    assert_eq!(retained.pcb, active.pcb);
    assert_ne!(retained.schematic, active.schematic);
    let retry = prepare(late.project_revision);
    assert_eq!(retry.error_message, None);
    assert!(host.retire(retry.project_revision));
    assert_eq!(
        actor
            .execute(retry.project_revision, change("too late"))
            .unwrap()
            .error_code
            .as_deref(),
        Some("SessionUnavailable")
    );
    drop(host);
    let reopened = Host::start(&path, SessionMode::Visible).unwrap();
    let disk = Client::attach(&path).unwrap().snapshot().unwrap();
    assert_eq!(disk.pcb, original.pcb);
    assert_eq!(disk.schematic, retained.schematic);
    drop(reopened);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn standalone_cli_is_exclusive_and_dirty_background_close_is_recoverable() -> anyhow::Result<()> {
    let folder = std::env::temp_dir().join(format!("session-{}", Id::new_v4()));
    let path = folder.join("Power.edaproj");
    let state = fixture::power_io();
    save_all(&path, &state)?;
    let (cli, client) = Host::standalone_cli(&path)?;
    assert!(Client::attach(&path).is_err());
    assert!(Host::start(&path, SessionMode::Visible).is_err());
    assert_eq!(client.snapshot()?, state);
    drop(cli);
    let host = Host::start(&path, SessionMode::Background)?;
    let other = Client::attach_as(&path, eda_engine::undo::Origin::Mcp)?;
    let rev = other.verify()?.project_revision;
    let edit = other.execute(
        rev,
        Command::SetNetLabel {
            label_id: state.schematic.labels[0].id,
            name: Some("UNSAVED".into()),
            position: None,
        },
    )?;
    assert_eq!(edit.error_code, None);
    let changed = other.snapshot()?;
    let recovery = host.close_background()?.unwrap();
    assert_eq!(eda_format::project_io::load_project(&recovery)?, changed);
    assert_eq!(eda_format::project_io::load_project(&path)?, state);
    assert_eq!(
        other.request(Operation::SaveAll)?.error_code.as_deref(),
        Some("SessionUnavailable")
    );
    drop(host);
    let next = Host::start(&path, SessionMode::Background)?;
    assert!(other.verify().is_err());
    assert_eq!(next.close_background()?, None);
    drop(next);
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn cursor_scoped_to_document_filter_and_session() -> anyhow::Result<()> {
    let folder = std::env::temp_dir().join(format!("cursor-{}", Id::new_v4()));
    let path = folder.join("Power.edaproj");
    let state = fixture::power_io();
    save_all(&path, &state)?;
    let host = Host::start(&path, SessionMode::Background)?;
    let client = Client::attach(&path)?;
    let page = |document_id, kind: Option<&str>, cursor: Option<String>| Operation::ObjectFind {
        document_id,
        kind: kind.map(String::from),
        cursor,
        limit: 1,
    };
    let sheet = state.schematic.id;
    let result = client.request(page(sheet, None, None))?.result.unwrap();
    let cursor = result["next_cursor"].as_str().unwrap().to_string();
    let next = client
        .request(page(sheet, None, Some(cursor.clone())))?
        .result
        .unwrap();
    assert_ne!(next["items"], result["items"]);
    for (id, kind) in [(state.pcb.id, None), (sheet, Some("component"))] {
        assert_eq!(
            client
                .request(page(id, kind, Some(cursor.clone())))?
                .error_code
                .as_deref(),
            Some("StaleCursor")
        );
    }
    drop(host);
    let next = Host::start(&path, SessionMode::Background)?;
    assert_eq!(
        Client::attach(&path)?
            .request(page(sheet, None, Some(cursor)))?
            .error_code
            .as_deref(),
        Some("StaleCursor")
    );
    drop(next);
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn visible_identity_precedes_external_readiness() -> anyhow::Result<()> {
    use eda_engine::undo::Origin;
    use eda_session::ipc::ClientError;
    let folder = std::env::temp_dir().join(format!("ready-{}", Id::new_v4()));
    let path = folder.join("Power.edaproj");
    save_all(&path, &fixture::power_io())?;
    let host = Host::prepare_visible(&path)?;
    let initial = Client::attach_as(&path, Origin::Desktop)?.request(Operation::EditorDocuments)?;
    assert!(initial.result.is_some());
    let mcp = Client::attach_as(&path, Origin::Mcp)?;
    assert!(matches!(mcp.verify(), Err(ClientError::SessionUnavailable)));
    let waiter = std::thread::spawn({
        let path = path.clone();
        move || Client::wait_for_owner(&path, Origin::Cli)
    });
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!waiter.is_finished());
    host.activate();
    let cli = waiter.join().unwrap()?;
    assert_eq!(mcp.verify()?.project_revision, initial.project_revision);
    let checked = cli.request(Operation::DrcRun)?;
    assert_eq!(checked.error_code, None);
    assert_eq!(checked.project_revision, initial.project_revision);
    assert!(host.retire(initial.project_revision));
    assert!(matches!(mcp.verify(), Err(ClientError::SessionUnavailable)));
    drop(host);
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn production_owner_grants_only_identity_and_receipts() -> anyhow::Result<()> {
    let folder = std::env::temp_dir().join(format!("production-{}", Id::new_v4()));
    let path = folder.join("power_io.cfproj");
    save_all(&path, &fixture::power_io())?;
    let (host, client) = Host::production_cli(&path)?;
    let observer = Client::wait_for_owner(&path, eda_engine::undo::Origin::Mcp)?;
    for operation in [Operation::SaveAll, Operation::Snapshot, Operation::DrcRun] {
        assert_eq!(
            observer.request(operation)?.error_code.as_deref(),
            Some("SessionUnavailable")
        );
    }
    let result = client.request(Operation::DrcRun)?;
    let receipts = observer
        .request(Operation::OperationStatus)?
        .result
        .unwrap();
    assert_eq!(receipts[0]["request_id"], result.request_id.to_string());
    assert_eq!(receipts[0]["completed"], true);
    drop(host);
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn reviewed_reload_fences_saved_history_stale_disk_and_invalid_sources() -> anyhow::Result<()> {
    use eda_engine::vcs::{Action, Report};
    use std::fs;
    let folder = std::env::temp_dir().join(format!("reviewed-reload-{}", Id::new_v4()));
    let path = folder.join("Power.edaproj");
    let mut state = fixture::power_io();
    save_all(&path, &state)?;
    let host = Host::start(&path, SessionMode::Visible)?;
    let client = Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?;
    let rev = || host.engine.lock().unwrap().revision();
    let status = || -> anyhow::Result<Report> {
        Ok(serde_json::from_value(
            client
                .request(Operation::VersionControl {
                    action: Action::Status,
                    stamp: String::new(),
                    expected_revision: rev(),
                })?
                .result
                .unwrap(),
        )?)
    };
    let reload = |r: &Report, automatic| {
        client.request(Operation::VersionControl {
            action: Action::ReviewedReload {
                automatic,
                review: r.status.reload.clone(),
            },
            stamp: r.status.stamp.clone(),
            expected_revision: rev(),
        })
    };
    let edit = || {
        client.execute(
            rev(),
            Command::PlaceNetLabel {
                sheet_id: state.schematic.sheets[0].id,
                position: Coordinate {
                    x: "10".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter,
                },
                name: "M6".into(),
            },
        )
    };
    assert!(edit()?.error_code.is_none());
    assert!(client.request(Operation::SaveAll)?.error_code.is_none());
    let transaction_id = host.engine.lock().unwrap().undo_tip().unwrap();
    assert!(
        client
            .execute(rev(), Command::Undo { transaction_id })?
            .error_code
            .is_none()
    );
    assert!(
        client
            .execute(rev(), Command::Redo { transaction_id })?
            .error_code
            .is_none()
    );
    state.schematic.components[0].value = "External".into();
    save_all(&path, &state)?;
    let review = status()?;
    assert!(review.status.reload.history && !review.status.reload.dirty);
    assert!(reload(&review, true)?.error_code.is_some());
    assert_eq!(host.engine.lock().unwrap().undo_tip(), Some(transaction_id));
    state.schematic.components[0].value = "Newer".into();
    save_all(&path, &state)?;
    assert!(reload(&review, false)?.error_code.is_some());
    let member = folder.join("power_io.cfsch");
    let good = fs::read(&member)?;
    fs::write(&member, b"broken")?;
    assert!(reload(&status()?, false)?.error_code.is_some());
    fs::remove_file(&member)?;
    assert!(reload(&status()?, false)?.error_code.is_some());
    #[cfg(unix)]
    {
        let linked = folder.join("linked");
        fs::write(&linked, &good)?;
        std::os::unix::fs::symlink(&linked, &member)?;
        assert!(reload(&status()?, false)?.error_code.is_some());
        fs::remove_file(&member)?;
    }
    fs::write(&member, good)?;
    assert_eq!(host.engine.lock().unwrap().undo_tip(), Some(transaction_id));
    assert!(reload(&status()?, false)?.error_code.is_none());
    assert_eq!(client.snapshot()?, state);
    assert_eq!(host.engine.lock().unwrap().undo_tip(), None);
    assert!(edit()?.error_code.is_none());
    let transaction_id = host.engine.lock().unwrap().undo_tip().unwrap();
    assert!(
        client
            .execute(rev(), Command::Undo { transaction_id })?
            .error_code
            .is_none()
    );
    assert!(client.request(Operation::SaveAll)?.error_code.is_none());
    assert_eq!(eda_format::project_io::load_project(&path)?, state);
    state.schematic.components[0].value = "Again".into();
    save_all(&path, &state)?;
    assert!(reload(&status()?, true)?.error_code.is_some());
    assert_eq!(host.engine.lock().unwrap().redo_tip(), Some(transaction_id));
    drop(host);
    fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn release_after_saved_reversal_checks_actual_disk_revisions() -> anyhow::Result<()> {
    use eda_engine::release::{Config, DataSet, Kind};
    use eda_format::project_io::load_project;
    use eda_session::ipc::Release;
    use std::fs;

    let root = std::env::temp_dir().join(format!("release-reversal-{}", Id::new_v4()));
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = load_project(&fixture)?;
    let path = root.join("input/power_io.edaproj");
    save_all(&path, &original)?;
    let host = Host::start(&path, SessionMode::Background)?;
    let client = Client::attach(&path)?;
    let revision = client.request(Operation::ProjectGet)?.project_revision;
    let edit = client.execute(
        revision,
        Command::SetTrackWidths {
            track_ids: vec![original.pcb.tracks[0].id],
            width: "0.31".into(),
            unit: Unit::Millimeter,
        },
    )?;
    assert_eq!(edit.error_message, None);
    let [Some(tip), _] = serde_json::from_value::<[Option<eda_engine::undo::HistoryAction>; 2]>(
        client.request(Operation::HistoryActions)?.result.unwrap(),
    )?
    else {
        panic!("missing width edit")
    };
    assert_eq!(client.request(Operation::SaveAll)?.error_message, None);
    let undo = client.execute(
        edit.project_revision,
        Command::Undo {
            transaction_id: tip.transaction_id,
        },
    )?;
    assert_eq!(undo.error_message, None);
    let config = Config {
        destination: root.join("delivery"),
        zip: false,
        sources: "Sources".into(),
        sets: vec![DataSet {
            kind: Kind::Fabrication,
            variant: None,
            child: "Fab".into(),
            jobs: vec![eda_engine::outputs::profile(&original).id],
        }],
    };
    let release = |token, action| {
        client.request(Operation::Release {
            expected_revision: undo.project_revision,
            token,
            action,
        })
    };
    let prepare = || Release::Prepare {
        config: config.clone(),
        bypass: false,
    };
    assert!(release(Id::new_v4(), prepare())?.error_code.is_some());
    assert_eq!(client.request(Operation::SaveAll)?.error_message, None);
    assert_eq!(load_project(&path)?.pcb, original.pcb);
    assert!(client.snapshot()?.pcb.revision > original.pcb.revision);
    let token = Id::new_v4();
    assert_eq!(release(token, prepare())?.error_message, None);
    assert_eq!(release(token, Release::Publish)?.error_message, None);
    assert_eq!(
        load_project(&config.destination.join("Sources/power_io.edaproj"))?.pcb,
        original.pcb
    );
    let next = Id::new_v4();
    assert_eq!(
        release(
            next,
            Release::Prepare {
                config: Config {
                    destination: root.join("again"),
                    ..config.clone()
                },
                bypass: false
            }
        )?
        .error_message,
        None
    );
    let mut external = original;
    external.pcb.revision += 1;
    save_all(&path, &external)?;
    assert!(release(next, Release::Publish)?.error_code.is_some());
    assert!(!root.join("again").exists());
    drop(host);
    fs::remove_dir_all(root)?;
    Ok(())
}
