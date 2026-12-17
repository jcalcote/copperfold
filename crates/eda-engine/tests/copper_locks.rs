//! Locked routing is selectable, but must survive direct and indirect edits.
use eda_engine::{Command, Coordinate, Engine, EngineError, commands::edit_routed_copper};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, ProjectState, Unit};
use std::path::Path;

fn board() -> ProjectState {
    load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}

fn set(object_ids: Vec<Id>, enabled: bool) -> Command {
    Command::SetCopperLocked {
        object_ids,
        enabled,
    }
}

#[test]
fn locks_are_atomic_reversible_and_survive_native_storage() {
    let s = board();
    let track = s.pcb.tracks[5].id;
    let via = s.pcb.vias[1].id;
    let mut engine = Engine::new(s.clone());
    for bad in [
        vec![],
        vec![track, track],
        vec![via, s.pcb.components[0].id],
    ] {
        let rev = engine.revision();
        assert!(matches!(
            engine.execute(rev, set(bad, true)),
            Err(EngineError::UnknownId)
        ));
        assert_eq!(engine.revision(), rev);
        assert_eq!(engine.snapshot(), &s);
    }
    let transaction_id = engine
        .execute(engine.revision(), set(vec![track, via], true))
        .unwrap()
        .transaction_id
        .unwrap();
    let locked = engine.snapshot().clone();
    assert!(locked.pcb.tracks[5].locked && locked.pcb.vias[1].locked);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, s.pcb.tracks);
    assert_eq!(engine.snapshot().pcb.vias, s.pcb.vias);
    engine
        .execute(engine.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, locked.pcb.tracks);
    assert_eq!(engine.snapshot().pcb.vias, locked.pcb.vias);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("locks.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(reopened.pcb, engine.snapshot().pcb);
    let mut engine = Engine::new(reopened.clone());
    let rev = engine.revision();
    let width = Command::SetTrackWidths {
        track_ids: vec![s.pcb.tracks[0].id, track],
        width: "0.3".into(),
        unit: Unit::Millimeter,
    };
    for cmd in [
        width.clone(),
        Command::DeleteRoutedCopper {
            object_ids: vec![via, s.pcb.tracks[0].id],
        },
        Command::UnrouteNet {
            net_id: s.pcb.vias[1].net_id,
        },
    ] {
        assert!(matches!(
            engine.execute(rev, cmd),
            Err(EngineError::SlideBlocked(_))
        ));
        assert_eq!(engine.revision(), rev);
        assert_eq!(engine.snapshot(), &reopened);
    }
    engine.execute(rev, set(vec![track, via], false)).unwrap();
    engine.execute(engine.revision(), width).unwrap();
    assert_ne!(engine.snapshot().pcb.tracks[5].width, s.pcb.tracks[5].width);
}

#[test]
fn push_respects_a_locked_via_and_either_connected_arm() {
    let s = board();
    let via = &s.pcb.vias[1];
    let slide = Command::SlideTrackSegment {
        track_id: s.pcb.tracks[5].id,
        segment_index: 1,
        offset: Coordinate {
            x: "0".into(),
            y: "-393700".into(),
            unit: Unit::Native,
        },
        zero_miter: false,
        push_obstacles: true,
        push_vias: true,
        hug_at: None,
    };
    let mut trial = s.clone();
    edit_routed_copper(&mut trial, &slide).unwrap();
    assert_ne!(trial.pcb.vias[1].position, via.position);
    let arms: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| t.vertices.contains(&via.position))
        .map(|t| t.id)
        .collect();
    assert_eq!(arms.len(), 2);
    for id in [via.id, arms[0], arms[1], s.pcb.tracks[5].id] {
        let mut engine = Engine::new(s.clone());
        engine
            .execute(engine.revision(), set(vec![id], true))
            .unwrap();
        let mut preview = engine.snapshot().clone();
        let err = edit_routed_copper(&mut preview, &slide).unwrap_err();
        if id == via.id {
            assert!(err.to_string().contains("locked"), "{err}");
        }
        assert_eq!(&preview, engine.snapshot());
        assert!(engine.execute(engine.revision(), slide.clone()).is_err());
        assert_eq!(&preview, engine.snapshot());
    }
}
