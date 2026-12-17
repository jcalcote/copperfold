//! Automatic loop removal must only replace the path just bypassed.
use eda_engine::{Command, Coordinate, Engine, LoopRemoval, commands::preview_route_copper};
use eda_model::{
    Id,
    Layer::{self, BottomCopper, TopCopper},
    Point, ProjectState, Track, Unit, Via,
};

fn point(x: i64, y: i64) -> Point {
    Point::new(x * 400_000, y * 400_000)
}
fn track(s: &ProjectState, layer: Layer, from: i64, to: i64) -> Track {
    Track {
        locked: false,
        id: Id::new_v4(),
        net_id: s.pcb.nets[0].id,
        layer,
        width: 100_000,
        vertices: vec![point(from, 10), point(to, 10)],
    }
}
fn board() -> ProjectState {
    let mut s = eda_engine::fixture::empty_project("Reroute");
    s.pcb.nets.push(eda_model::pcb::Net {
        id: Id::new_v4(),
        color: None,
        name: "DATA".into(),
        preserve_loops: false,
        member_pad_ids: vec![],
    });
    s.pcb.tracks.push(track(&s, TopCopper, 5, 25));
    s
}
fn detour(s: &ProjectState, mode: LoopRemoval) -> Command {
    Command::CommitRoute {
        net_id: s.pcb.nets[0].id,
        layer: TopCopper,
        width: "100000".into(),
        width_unit: Unit::Native,
        vertices: [point(8, 10), point(10, 12), point(20, 12), point(22, 10)]
            .into_iter()
            .map(|p| Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: Unit::Native,
            })
            .collect(),
        loop_removal: mode,
        push_vias: false,
        push_obstacles: true,
        walkaround: false,
    }
}
fn routed(s: &ProjectState, mode: LoopRemoval) -> ProjectState {
    let mut engine = Engine::new(s.clone());
    engine.execute(engine.revision(), detour(s, mode)).unwrap();
    engine.snapshot().clone()
}

#[test]
fn rejoining_inside_one_track_preserves_both_tails_and_undo() {
    let s = board();
    let cmd = detour(&s, LoopRemoval::Tracks);
    let (edits, added) = preview_route_copper(&s, cmd.clone()).unwrap();
    let mut trial = s.clone();
    edits.install(&mut trial);
    trial.pcb.tracks.extend(added);
    let mut e = Engine::new(s.clone());
    let result = e.execute(e.revision(), cmd).unwrap();
    let tracks = &e.snapshot().pcb.tracks;
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0].id, s.pcb.tracks[0].id);
    assert_eq!(tracks[0].vertices, [point(5, 10), point(8, 10)]);
    assert_eq!(tracks[1].vertices, [point(22, 10), point(25, 10)]);
    for (actual, shown) in tracks.iter().zip(&trial.pcb.tracks) {
        assert_eq!(actual.vertices, shown.vertices);
        assert!(result.changed_object_ids.contains(&actual.id));
    }
    let transaction_id = result.transaction_id.unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(s.pcb.tracks, e.snapshot().pcb.tracks);
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks.len(), 3);
}

#[test]
fn preserve_intentional_loops_and_branches_across_multiple_records() {
    let mut s = board();
    let parallel = routed(&s, LoopRemoval::Off);
    assert_eq!(parallel.pcb.tracks.len(), 2);
    let still_parallel = routed(&parallel, LoopRemoval::Tracks);
    assert_eq!(
        &still_parallel.pcb.tracks[..2],
        parallel.pcb.tracks.as_slice()
    );
    s.pcb.tracks = vec![
        track(&s, TopCopper, 5, 13),
        track(&s, TopCopper, 19, 13),
        track(&s, TopCopper, 19, 25),
    ];
    let c = routed(&s, LoopRemoval::Tracks);
    assert_eq!(c.pcb.tracks.len(), 3);
    assert!(!c.pcb.tracks.contains(&s.pcb.tracks[1]));
    let mut branch = track(&s, TopCopper, 15, 16);
    branch.vertices[1] = point(15, 6);
    s.pcb.tracks.push(branch);
    let branched = routed(&s, LoopRemoval::Tracks);
    assert_eq!(&branched.pcb.tracks[..4], s.pcb.tracks.as_slice());
}

#[test]
fn remove_old_layer_transitions_only_with_permission_and_never_testpoints() {
    let mut s = board();
    s.pcb.tracks = vec![
        track(&s, TopCopper, 5, 12),
        track(&s, BottomCopper, 12, 18),
        track(&s, TopCopper, 18, 25),
    ];
    for x in [12, 18] {
        s.pcb.vias.push(Via {
            locked: false,
            id: Id::new_v4(),
            net_id: s.pcb.nets[0].id,
            position: point(x, 10),
            diameter: 240_000,
            drill: 120_000,
            layer_mask: 3,
            tented: [false; 2],
            testpoints: [false; 4],
        });
    }
    let kept = routed(&s, LoopRemoval::Tracks);
    assert_eq!(kept.pcb.vias, s.pcb.vias);
    assert_eq!(kept.pcb.tracks.len(), 4);
    let replaced = routed(&s, LoopRemoval::WithVias);
    assert!(replaced.pcb.vias.is_empty());
    assert_eq!(replaced.pcb.tracks.len(), 3);
    assert!(replaced.pcb.tracks.iter().all(|t| t.layer == TopCopper));
    s.pcb.vias[0].testpoints[0] = true;
    let protected = routed(&s, LoopRemoval::WithVias);
    assert_eq!(protected.pcb.vias, s.pcb.vias);
    assert_eq!(&protected.pcb.tracks[..3], s.pcb.tracks.as_slice());
}

#[test]
fn saved_net_protection_takes_precedence_over_a_route_request() {
    let original = board();
    let mut e = Engine::new(original.clone());
    let result = e
        .execute(
            e.revision(),
            Command::SetPreserveLoops {
                net_id: original.pcb.nets[0].id,
                enabled: true,
            },
        )
        .unwrap();
    let tx = result.transaction_id.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loops.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let reopened = eda_format::project_io::load_project(&path).unwrap();
    assert!(reopened.pcb.nets[0].preserve_loops);
    let after = routed(&reopened, LoopRemoval::WithVias);
    assert_eq!(after.pcb.tracks.len(), 2);
    assert_eq!(after.pcb.tracks[0], original.pcb.tracks[0]);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.nets, original.pcb.nets);
}

#[test]
fn automatic_loop_cleanup_leaves_a_locked_span_intact() {
    let mut s = board();
    s.pcb.tracks[0].locked = true;
    let after = routed(&s, LoopRemoval::Tracks);
    assert_eq!(after.pcb.tracks.len(), 2);
    assert_eq!(after.pcb.tracks[0], s.pcb.tracks[0]);
}
