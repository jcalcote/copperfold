use super::*;
use crate::{
    Command, Coordinate, Engine,
    commands::attachments::{Addition, Change},
    fixture,
    library::authoring,
    undo::Origin,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Unit, parameters::Parameter};
use std::{collections::BTreeSet, fs, path::Path};

fn edit(i: usize) -> Command {
    Command::SetProjectParameters {
        parameters: vec![Parameter {
            name: "Designer".into(),
            value: i.to_string(),
        }],
    }
}

fn save(engine: &mut Engine, path: &Path) {
    let ids: Vec<_> = engine.dirty_documents().iter().copied().collect();
    engine.publish_documents(path, &ids, false, false).unwrap();
    assert!(engine.dirty_documents().is_empty());
    assert_eq!(load_project(path).unwrap(), *engine.saved_snapshot());
}

fn assert_contents(engine: &Engine, expected: &ProjectState) {
    let mut expected = expected.clone();
    let mut saved = engine.saved_snapshot().clone();
    let mut dirty = BTreeSet::new();
    macro_rules! check {
        ($field:ident) => {
            expected.$field.revision = engine.snapshot().$field.revision;
            saved.$field.revision = expected.$field.revision;
            if expected.$field != saved.$field {
                dirty.insert(expected.$field.id);
            }
        };
    }
    check!(symbols);
    check!(footprints);
    check!(manifest);
    check!(schematic);
    assert_eq!(engine.snapshot(), &expected);
    assert_eq!(engine.dirty_documents(), &dirty);
}

fn step(engine: &mut Engine, redo: bool) {
    let command = |transaction_id| {
        if redo {
            Command::Redo { transaction_id }
        } else {
            Command::Undo { transaction_id }
        }
    };
    let tip = engine.history_actions()[usize::from(redo)].unwrap().clone();
    let rev = engine.revision();
    let before = engine.snapshot().clone();
    assert!(engine.execute(rev, command(Id::nil())).is_err());
    assert_eq!(engine.revision(), rev);
    assert_eq!(engine.snapshot(), &before);
    let result = engine.execute(rev, command(tip.transaction_id)).unwrap();
    assert_eq!(engine.revision(), rev.next());
    assert_eq!(engine.history_actions()[usize::from(!redo)], Some(&tip));
    macro_rules! progression {
        ($field:ident) => {
            assert_eq!(
                engine.snapshot().$field.revision,
                before.$field.revision
                    + u64::from(result.changed_document_ids.contains(&before.$field.id))
            );
        };
    }
    progression!(manifest);
    progression!(symbols);
    progression!(footprints);
    progression!(schematic);
}

#[test]
fn long_history_across_saves() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Test.cfproj");
    save_all(&path, &fixture::empty_project("Test")).unwrap();
    let board = temp.path().join("PCB1.cfpcb");
    let bytes = fs::read(&board).unwrap();
    let mut engine = Engine::new(load_project(&path).unwrap());
    let sheet_id = engine.snapshot().schematic.sheets[0].id;
    let mut states = vec![engine.snapshot().clone()];
    for i in 1..=120 {
        let command = match i {
            20 | 60 | 100 => {
                let mut part = authoring::blank();
                part.symbol.name = format!("Part{i}");
                part.footprint.name = format!("Package{i}");
                Command::SaveCustomPart {
                    part: Box::new(part),
                    previous: None,
                }
            }
            21 => Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: None,
                sheet_id,
                symbol_id: engine
                    .snapshot()
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.name == "Part20")
                    .unwrap()
                    .id,
                position: Coordinate {
                    x: "30".into(),
                    y: "40".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                designator: "U1".into(),
                value: "test".into(),
            },
            i if i % 3 == 0 => Command::PlaceNetLabel {
                sheet_id,
                position: Coordinate {
                    x: i.to_string(),
                    y: "20".into(),
                    unit: Unit::Millimeter,
                },
                name: format!("LOCAL{i}"),
            },
            _ => edit(i),
        };
        let origin = if i % 2 == 0 {
            Origin::Desktop
        } else {
            Origin::Mcp
        };
        engine
            .execute_as(engine.revision(), command, origin)
            .unwrap();
        assert_eq!(engine.history_actions()[0].unwrap().origin, origin);
        states.push(engine.snapshot().clone());
        assert_contents(&engine, &states[i]);
        if i % 40 == 0 {
            save(&mut engine, &path);
        }
    }
    assert_eq!(engine.snapshot().schematic.bindings.len(), 2);
    assert_eq!(engine.undo.len(), 120);
    assert_eq!(copies(&engine.undo), (4, 4));
    for i in (0..120).rev() {
        step(&mut engine, false);
        assert_contents(&engine, &states[i]);
        if i == 80 {
            save(&mut engine, &path);
        }
    }
    assert_eq!(engine.undo_tip(), None);
    assert_eq!(copies(&engine.redo), (4, 4));
    for state in states.iter().skip(1) {
        step(&mut engine, true);
        assert_contents(&engine, state);
    }
    assert_eq!(engine.redo_tip(), None);
    step(&mut engine, false);
    let old = engine.redo_tip().unwrap();
    let rev = engine.revision();
    assert!(
        engine
            .execute(
                rev,
                Command::PlaceNetLabel {
                    sheet_id,
                    position: Coordinate {
                        x: "bad".into(),
                        y: "20".into(),
                        unit: Unit::Millimeter
                    },
                    name: "Invalid".into()
                }
            )
            .is_err()
    );
    assert_eq!(engine.redo_tip(), Some(old));
    assert_contents(&engine, &states[119]);
    engine.execute(rev, edit(999)).unwrap();
    assert!(engine.redo_tip().is_none());
    assert!(
        engine
            .execute(
                engine.revision(),
                Command::Redo {
                    transaction_id: old
                }
            )
            .is_err()
    );
    let expected = engine.snapshot().clone();
    save(&mut engine, &path);
    engine.reopen_project(load_project(&path).unwrap());
    assert_contents(&engine, &expected);
    assert_eq!(engine.history_actions(), [None, None]);
    assert_eq!(fs::read(board).unwrap(), bytes);
}

#[test]
fn late_attachment_survives_library_discard_rename_and_save_as() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Test.cfproj");
    save_all(&path, &fixture::empty_project("Test")).unwrap();
    let mut engine = Engine::new(load_project(&path).unwrap());
    let original = engine.snapshot().clone();
    let ids = [original.symbols.id, original.footprints.id];
    engine
        .execute(
            engine.revision(),
            Command::SaveCustomPart {
                part: Box::new(authoring::blank()),
                previous: None,
            },
        )
        .unwrap();
    let added = engine.snapshot().clone();
    let discard = engine.prepare_discard(&ids).unwrap();
    engine.commit_discard(discard).unwrap();
    assert_contents(&engine, &original);
    step(&mut engine, false);
    assert_contents(&engine, &added);
    save(&mut engine, &path);
    let file = temp.path().join("readme.txt");
    fs::write(&file, "keep").unwrap();
    let addition = Addition::review(&path, file.clone()).unwrap();
    engine
        .save_membership(&path, Change::Add(vec![addition]), |_| Ok(()))
        .unwrap();
    engine.rename_document(&path, ids[0], "Updated").unwrap();
    engine
        .save_document_as(&path, original.schematic.id, "Copied")
        .unwrap();
    let manifest = engine.snapshot().manifest.clone();
    for redo in [true, false, false, true] {
        step(&mut engine, redo);
        assert_eq!(engine.snapshot().manifest, manifest);
        assert_eq!(fs::read(&file).unwrap(), b"keep");
    }
    assert_eq!(engine.snapshot().symbols.symbols, added.symbols.symbols);
    assert_eq!(
        engine.snapshot().footprints.footprints,
        added.footprints.footprints
    );
}

fn copies(stack: &[HistoryItem]) -> (usize, usize) {
    let symbols: BTreeSet<_> = stack
        .iter()
        .map(|h| Arc::as_ptr(&h.state.symbols))
        .collect();
    let footprints: BTreeSet<_> = stack
        .iter()
        .map(|h| Arc::as_ptr(&h.state.footprints))
        .collect();
    (symbols.len(), footprints.len())
}

#[test]
fn retained_libraries() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Heavy.cfproj");
    let mut state = fixture::empty_project("Heavy");
    for i in 0..400 {
        let mut part = authoring::blank();
        part.symbol.name = format!("Part{i}");
        part.footprint.name = format!("Package{i}");
        state.symbols.symbols.push(part.symbol);
        state.footprints.footprints.push(part.footprint);
    }
    save_all(&path, &state).unwrap();
    drop(state);
    for cycle in 1..=3 {
        let mut engine = Engine::new(load_project(&path).unwrap());
        assert_eq!(engine.history_actions(), [None, None]);
        for i in 0..100 {
            engine.execute(engine.revision(), edit(i)).unwrap();
        }
        for n in [0, 50, 100] {
            while engine.redo.len() < n {
                let transaction_id = engine.undo_tip().unwrap();
                engine
                    .execute(engine.revision(), Command::Undo { transaction_id })
                    .unwrap();
            }
            for stack in [&engine.undo, &engine.redo] {
                let count = usize::from(!stack.is_empty());
                assert_eq!(copies(stack), (count, count));
            }
            eprintln!(
                "cycle {cycle}, undo {} {:?}, redo {} {:?}",
                engine.undo.len(),
                copies(&engine.undo),
                engine.redo.len(),
                copies(&engine.redo)
            );
        }
        let weak = Arc::downgrade(&engine.redo[0].state.symbols);
        drop(engine);
        assert!(weak.upgrade().is_none());
    }
}

#[test]
fn stage_revision_retains_inactive_and_changed_libraries() {
    let empty = fixture::project_only("Empty");
    let populated = fixture::empty_project("Parts");
    let mut engine = Engine::new(empty.clone());
    engine
        .stage_revision(populated.clone(), "Load parts".into(), Origin::Desktop)
        .unwrap();
    engine.execute(engine.revision(), edit(1)).unwrap();
    assert_eq!(copies(&engine.undo), (2, 2));
    let mut updated = engine.snapshot().clone();
    updated.symbols.symbols[0].name.push_str(" revised");
    updated.footprints.footprints[0].name.push_str(" revised");
    engine
        .stage_revision(updated.clone(), "Revise parts".into(), Origin::Mcp)
        .unwrap();
    for _ in 0..3 {
        let transaction_id = engine.undo_tip().unwrap();
        engine
            .execute(engine.revision(), Command::Undo { transaction_id })
            .unwrap();
    }
    assert_eq!(engine.snapshot().symbols.id, empty.symbols.id);
    assert!(engine.snapshot().symbols.symbols.is_empty());
    assert_eq!(engine.snapshot().footprints.id, empty.footprints.id);
    assert!(engine.snapshot().footprints.footprints.is_empty());
    for expected in [&populated, &populated, &updated] {
        let transaction_id = engine.redo_tip().unwrap();
        engine
            .execute(engine.revision(), Command::Redo { transaction_id })
            .unwrap();
        assert_eq!(engine.snapshot().symbols.symbols, expected.symbols.symbols);
        assert_eq!(
            engine.snapshot().footprints.footprints,
            expected.footprints.footprints
        );
    }
}
