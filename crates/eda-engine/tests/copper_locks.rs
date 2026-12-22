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
            include_locked: None,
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
        push_first: false,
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

#[test]
fn unroute_includes_locks_only_by_explicit_choice_and_is_reversible() {
    let mut s = board();
    let net = s.pcb.vias[1].net_id;
    s.pcb.tracks[5].locked = true;
    s.pcb.vias[1].locked = true;
    for all in [false, true] {
        for include_locked in [false, true] {
            let mut e = Engine::new(s.clone());
            let cmd = if all {
                Command::UnrouteAll { include_locked }
            } else {
                Command::UnrouteNet {
                    net_id: net,
                    include_locked: Some(include_locked),
                }
            };
            let rev = e.revision();
            let tx = e.execute(rev, cmd.clone()).unwrap().transaction_id.unwrap();
            assert!(e.execute(rev, cmd).is_err());
            let after = &e.snapshot().pcb;
            assert_eq!(after.nets, s.pcb.nets);
            assert_eq!(after.pads, s.pcb.pads);
            let keep = |n, locked: bool| (!all && n != net) || (!include_locked && locked);
            assert_eq!(
                after.tracks,
                s.pcb
                    .tracks
                    .iter()
                    .filter(|t| keep(t.net_id, t.locked))
                    .cloned()
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                after.vias,
                s.pcb
                    .vias
                    .iter()
                    .filter(|v| keep(v.net_id, v.locked))
                    .cloned()
                    .collect::<Vec<_>>()
            );
            e.execute(e.revision(), Command::Undo { transaction_id: tx })
                .unwrap();
            assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
            assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
        }
    }
}

#[test]
fn clean_stacked_segments_preserves_properties_locks_and_nonoverlapping_runs() {
    let mut s = board();
    let original = s.pcb.tracks[0].clone();
    let net_id = original.net_id;
    let a = original.vertices[0];
    let b = original.vertices[1];
    let mut dupe = original.clone();
    dupe.id = Id::new_v4();
    dupe.vertices = vec![
        eda_model::Point::new(b.x, b.y + 100000),
        b,
        a,
        eda_model::Point::new(a.x, a.y - 200000),
    ];
    let mut wide = dupe.clone();
    wide.id = Id::new_v4();
    wide.width += 10000;
    let mut opposite = dupe.clone();
    opposite.id = Id::new_v4();
    opposite.layer = eda_model::Layer::BottomCopper;
    let mut foreign = dupe.clone();
    foreign.id = Id::new_v4();
    foreign.net_id = s.pcb.nets.iter().find(|n| n.id != net_id).unwrap().id;
    s.pcb.tracks.extend([
        dupe.clone(),
        wide.clone(),
        opposite.clone(),
        foreign.clone(),
    ]);
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(
            e.revision(),
            Command::CleanNets {
                net_id: Some(net_id),
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    let tracks = &e.snapshot().pcb.tracks;
    assert_eq!(tracks.len(), s.pcb.tracks.len() + 1);
    assert!(tracks.contains(&wide) && tracks.contains(&opposite) && tracks.contains(&foreign));
    assert!(tracks.contains(&original));
    assert_eq!(
        tracks.iter().find(|t| t.id == dupe.id).unwrap().vertices,
        dupe.vertices[..2]
    );
    assert!(
        tracks
            .iter()
            .any(|t| t.id != dupe.id && t.vertices == dupe.vertices[2..])
    );
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    let mut locked = original.clone();
    locked.id = Id::new_v4();
    locked.locked = true;
    s.pcb.tracks.push(locked.clone());
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::CleanNets { net_id: None })
        .unwrap();
    assert!(e.snapshot().pcb.tracks.contains(&locked));
    assert!(!e.snapshot().pcb.tracks.contains(&original));
    let rev = e.revision();
    assert!(
        e.execute(rev, Command::CleanNets { net_id: None })
            .unwrap()
            .transaction_id
            .is_none()
    );
    assert_eq!(e.revision(), rev);
}

#[test]
fn duplicate_via_review_keeps_locked_copies_even_if_they_were_added_last() {
    let mut s = board();
    // Power IO already contains two unrelated stacks. Review must keep
    // reporting those same copies after adding a new stack with locks.
    let existing = eda_engine::route_nodes::duplicate_vias(&s.pcb)
        .into_iter()
        .map(|v| v.id)
        .collect::<Vec<_>>();
    assert_eq!(existing.len(), 2);
    let id = s.pcb.vias[0].id;
    let mut v = s.pcb.vias[0].clone();
    v.id = Id::new_v4();
    v.locked = true;
    s.pcb.vias.push(v.clone());
    v.id = Id::new_v4();
    s.pcb.vias.push(v.clone());
    v.id = Id::new_v4();
    v.locked = false;
    v.tented[0] = !v.tented[0];
    s.pcb.vias.push(v);
    let duplicates = eda_engine::route_nodes::duplicate_vias(&s.pcb);
    assert_eq!(duplicates[0].id, id);
    assert_eq!(
        duplicates[1..].iter().map(|v| v.id).collect::<Vec<_>>(),
        existing
    );
}

#[test]
fn clean_vin12_preserves_each_locked_copy_and_exact_undo() {
    for locks in [[true, false], [false, true], [true, true]] {
        let mut s = board();
        let mut reverse = s.pcb.tracks[0].clone();
        let net_id = Some(reverse.net_id);
        s.pcb.tracks[0].locked = locks[0];
        reverse.id = Id::new_v4();
        reverse.locked = locks[1];
        reverse.vertices.reverse();
        s.pcb.tracks.push(reverse);
        let mut engine = Engine::new(s.clone());
        let rev = engine.revision();
        let result = engine.execute(rev, Command::CleanNets { net_id }).unwrap();
        let pcb = &engine.snapshot().pcb;
        assert_eq!(
            pcb.tracks,
            s.pcb
                .tracks
                .iter()
                .filter(|t| Some(t.net_id) != net_id || t.locked)
                .cloned()
                .collect::<Vec<_>>()
        );
        assert_eq!(pcb.vias, s.pcb.vias);
        if locks == [true, true] {
            assert_eq!(result.transaction_id, None);
            assert_eq!(engine.revision(), rev);
        } else {
            assert!(
                engine
                    .execute(rev, Command::CleanNets { net_id: None })
                    .is_err()
            );
            engine
                .execute(
                    engine.revision(),
                    Command::Undo {
                        transaction_id: result.transaction_id.unwrap(),
                    },
                )
                .unwrap();
            assert_eq!(engine.snapshot().pcb.tracks, s.pcb.tracks);
        }
    }
}
