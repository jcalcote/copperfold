use eda_engine::{Command, Coordinate, Engine};
use eda_format::{
    cfb, history,
    project_io::{inspect_save_intent, load_project, save_all},
};
use eda_model::{Id, Unit};
use std::{fs, path::Path};

fn project(dir: &Path) -> std::path::PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let path = dir.join("power_io.edaproj");
    save_all(&path, &load_project(&src).unwrap()).unwrap();
    path
}

fn execute(engine: &mut Engine, command: Command) {
    engine.execute(engine.revision(), command).unwrap();
}

fn undo(engine: &mut Engine) {
    let transaction_id = engine.undo_tip().unwrap();
    execute(engine, Command::Undo { transaction_id });
}

fn mm(x: i32, y: i32) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Millimeter,
    }
}

fn label(engine: &mut Engine, sheet_id: Id, x: i32) {
    execute(
        engine,
        Command::PlaceNetLabel {
            sheet_id,
            position: mm(x, 20),
            name: format!("LOCAL{x}"),
        },
    );
}

#[test]
fn independent_child_restores_original_and_intermediate_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path());
    let root = dir.path().join("power_io.edasch");
    let mut e = Engine::new(load_project(&path).unwrap());
    let parent = e.snapshot().schematic.sheets[0].id;
    execute(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "Child".into(),
            position: mm(30, 126),
        },
    );
    save_all(&path, e.snapshot()).unwrap();
    let child = e
        .snapshot()
        .schematic
        .sheets
        .iter()
        .find(|s| s.file.is_some())
        .unwrap();
    let sheet_id = child.id;
    let id = child.file.unwrap().0;
    let file = dir.path().join(
        &e.snapshot()
            .manifest
            .documents
            .iter()
            .find(|d| d.id == id)
            .unwrap()
            .path,
    );
    let mut raw = cfb::read(&file).unwrap();
    raw.extra_streams.insert("Extension".into(), vec![1, 2, 3]);
    // A pre-session file with real CFB directory dates.
    cfb::write(&file, &raw).unwrap();
    let initial = fs::read(&file).unwrap();
    let parent_bytes = fs::read(&root).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    label(&mut e, sheet_id, 21);
    undo(&mut e);
    e.publish_documents(&path, &[id], true, false).unwrap();
    assert_eq!(fs::read(&file).unwrap(), initial);
    assert!(history::retained_versions(&file, id).unwrap().is_empty());

    label(&mut e, sheet_id, 21);
    e.publish_documents(&path, &[id], true, false).unwrap();
    let first = fs::read(&file).unwrap();
    assert_ne!(first, initial);
    assert_eq!(cfb::read(&file).unwrap().extra_streams, raw.extra_streams);
    label(&mut e, sheet_id, 22);
    e.publish_documents(&path, &[id], false, false).unwrap();
    let second = fs::read(&file).unwrap();
    assert_ne!(first, second);
    let stale = e.revision();
    for (redo, expected) in [
        (false, &first),
        (false, &initial),
        (true, &first),
        (false, &initial),
    ] {
        let live = e.snapshot().schematic.document(id).unwrap().revision;
        if redo {
            let transaction_id = e.redo_tip().unwrap();
            execute(&mut e, Command::Redo { transaction_id });
        } else {
            undo(&mut e);
        }
        assert!(e.dirty_documents().contains(&id));
        e.publish_documents(&path, &[id], !redo, false).unwrap();
        assert_eq!(&fs::read(&file).unwrap(), expected);
        assert_eq!(e.saved_snapshot(), &load_project(&path).unwrap());
        assert!(e.snapshot().schematic.document(id).unwrap().revision > live);
        assert!(e.dirty_documents().is_empty());
    }
    assert!(
        e.execute(
            stale,
            Command::Redo {
                transaction_id: e.redo_tip().unwrap()
            }
        )
        .is_err()
    );
    assert_eq!(fs::read(&root).unwrap(), parent_bytes);
    assert!(
        history::retained_versions(&file, id)
            .unwrap()
            .iter()
            .any(|p| fs::read(p).unwrap() == second)
    );
}

#[test]
fn partial_save_retry_uses_restored_targets_and_preserves_live_stamps() {
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path());
    let sheet = dir.path().join("power_io.edasch");
    let board = dir.path().join("power_io.edapcb");
    for p in [&sheet, &board] {
        cfb::write(p, &cfb::read(p).unwrap()).unwrap();
    }
    let original = [fs::read(&sheet).unwrap(), fs::read(&board).unwrap()];
    let saved = load_project(&path).unwrap();
    let mut e = Engine::new(saved.clone());
    label(&mut e, saved.schematic.sheets[0].id, 27);
    let track = saved.pcb.tracks[0].id;
    let width = |w: &str| Command::SetTrackWidths {
        track_ids: vec![track],
        width: w.into(),
        unit: Unit::Millimeter,
    };
    execute(&mut e, width("0.31"));
    let ids = [saved.schematic.id, saved.pcb.id];
    e.publish_documents(&path, &ids, false, false).unwrap();
    let intermediate = e.saved_snapshot().clone();
    undo(&mut e);
    undo(&mut e);
    let blocked = history::member_dir(dir.path(), &saved.manifest, ids[1]).unwrap();
    let moved = blocked.with_extension("hold");
    fs::rename(&blocked, &moved).unwrap();
    fs::write(&blocked, "blocked").unwrap();
    assert!(e.publish_documents(&path, &ids, false, false).is_err());
    let entries = inspect_save_intent(&path).unwrap().unwrap();
    assert_eq!(
        entries.iter().map(|i| i.state).collect::<Vec<_>>(),
        ["target", "prior"]
    );
    assert_eq!(e.saved_snapshot(), &intermediate);
    assert_eq!(e.dirty_documents().len(), 2);
    fs::remove_file(&blocked).unwrap();
    fs::rename(&moved, &blocked).unwrap();
    e.publish_documents(&path, &ids, false, true).unwrap();
    assert_eq!(
        [fs::read(&sheet).unwrap(), fs::read(&board).unwrap()],
        original
    );
    assert_eq!(e.saved_snapshot(), &saved);
    assert_eq!(load_project(&path).unwrap(), saved);
    assert!(e.snapshot().pcb.revision > intermediate.pcb.revision);
    assert!(e.snapshot().schematic.revision > intermediate.schematic.revision);
    execute(&mut e, width("0.32"));
    e.publish_documents(&path, &[ids[1]], true, false).unwrap();
    assert_eq!(e.saved_snapshot(), &load_project(&path).unwrap());
    assert_eq!(e.snapshot().pcb.revision, e.saved_snapshot().pcb.revision);
    assert_ne!(fs::read(board).unwrap(), original[1]);
}

#[test]
fn mixed_save_all_records_and_restores_the_existing_sheet() {
    // Publish a draft alongside the edit or alongside its reversal.
    for add_before_edit in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = project(dir.path());
        let root = dir.path().join("power_io.edasch");
        let mut e = Engine::new(load_project(&path).unwrap());
        let id = e.snapshot().schematic.id;
        let sheet = e.snapshot().schematic.sheets[0].id;
        let add = |e: &mut Engine| {
            e.add_document(
                &path,
                eda_model::DocumentKind::Schematic,
                Some("More"),
                None,
            )
            .unwrap();
        };
        let save_all = |e: &mut Engine| {
            let ids = e.dirty_documents().iter().copied().collect::<Vec<_>>();
            if e.pending().is_empty() {
                e.publish_documents(&path, &ids, false, false).unwrap();
            } else {
                e.resolve_pending(&path, &ids, &[], &Default::default())
                    .unwrap();
            }
            assert!(e.dirty_documents().is_empty());
            // This fixture has no drawings. Reopening orders document
            // records by ID while adding a sheet appends its record.
            let mut saved = e.saved_snapshot().clone();
            saved.manifest.documents.sort_by_key(|d| d.id);
            assert_eq!(saved, load_project(&path).unwrap());
        };
        label(&mut e, sheet, 24);
        save_all(&mut e);
        let first = fs::read(&root).unwrap();
        if add_before_edit {
            add(&mut e);
        }
        label(&mut e, sheet, 25);
        save_all(&mut e);
        assert_ne!(fs::read(&root).unwrap(), first);
        undo(&mut e);
        if !add_before_edit {
            add(&mut e);
        }
        save_all(&mut e);
        assert!(dir.path().join("More.edasch").is_file());
        assert_eq!(fs::read(&root).unwrap(), first);
        assert!(
            e.snapshot().schematic.document(id).unwrap().revision
                > e.saved_snapshot().schematic.revision
        );
    }
}
