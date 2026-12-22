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
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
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
            micro: None,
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

fn trim(s: &ProjectState, mode: LoopRemoval) -> Command {
    let mut cmd = detour(s, mode);
    let Command::CommitRoute {
        remove_antennas, ..
    } = &mut cmd
    else {
        unreachable!()
    };
    *remove_antennas = true;
    cmd
}

#[test]
fn antenna_cleanup_is_local_optional_previewed_and_undoable() {
    let mut s = board();
    s.pcb.tracks.push(track(&s, TopCopper, 30, 35));
    let mut e = Engine::new(s.clone());
    let cmd = trim(&s, LoopRemoval::Tracks);
    let (edits, added) = preview_route_copper(&s, cmd.clone()).unwrap();
    let mut preview = s.clone();
    edits.install(&mut preview);
    assert_eq!(preview.pcb.tracks, s.pcb.tracks[1..]);
    let transaction_id = e
        .execute(e.revision(), cmd)
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks.len(), 2);
    assert_eq!(e.snapshot().pcb.tracks[0], s.pcb.tracks[1]);
    assert_eq!(e.snapshot().pcb.tracks[1].vertices, added[0].vertices);
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    e.execute(e.revision(), trim(&s, LoopRemoval::Off)).unwrap();
    assert_eq!(&e.snapshot().pcb.tracks[..2], s.pcb.tracks.as_slice());
}

#[test]
fn trim_one_ended_rejoin_but_keep_via_branch_lock_and_possible_pour_contact() {
    let mut s = board();
    s.pcb.tracks[0].vertices[1] = point(12, 10);
    s.pcb.tracks.push(track(&s, TopCopper, 12, 15));
    s.pcb.vias.push(Via {
        micro: None,
        id: Id::new_v4(),
        locked: false,
        net_id: s.pcb.nets[0].id,
        position: point(5, 10),
        diameter: 240_000,
        drill: 120_000,
        layer_mask: 3,
        tented: [false; 2],
        testpoints: [false; 4],
    });
    let clean = |s: &ProjectState| {
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), trim(s, LoopRemoval::WithVias))
            .unwrap();
        let pcb = &e.snapshot().pcb;
        assert_eq!(pcb.vias, s.pcb.vias);
        pcb.tracks[..pcb.tracks.len() - 1].to_vec()
    };
    let trimmed = clean(&s);
    assert_eq!(trimmed.len(), 1);
    assert_eq!(trimmed[0].vertices, [point(5, 10), point(8, 10)]);
    let mut via = s.pcb.vias[0].clone();
    via.id = Id::new_v4();
    via.position = point(15, 10);
    s.pcb.vias.push(via);
    assert_eq!(clean(&s), s.pcb.tracks);
    s.pcb.vias.pop();
    s.pcb.tracks[1].locked = true;
    assert_eq!(clean(&s), s.pcb.tracks);
    s.pcb.tracks[1].locked = false;
    let mut branch = track(&s, TopCopper, 12, 12);
    branch.vertices[1] = point(12, 6);
    s.pcb.tracks.push(branch);
    assert_eq!(clean(&s), s.pcb.tracks);
    s.pcb.tracks.pop();
    s.pcb.nets[0].preserve_loops = true;
    assert_eq!(clean(&s), s.pcb.tracks);
    s.pcb.nets[0].preserve_loops = false;
    s.pcb
        .board
        .pours
        .polygons
        .push(eda_model::pcb::Polygon::new(
            TopCopper,
            eda_model::pcb::Zone::Pour(s.pcb.nets[0].id),
            vec![point(13, 8), point(17, 8), point(17, 12), point(13, 12)],
        ));
    assert_eq!(clean(&s), s.pcb.tracks);
}

fn click(s: &ProjectState, vertices: &[Point], prior: Vec<Id>, width: &str) -> Command {
    use eda_engine::commands::interactive::Step;
    Command::RouteStep {
        step: Box::new(Step {
            net: Some(s.pcb.nets[0].id),
            layer: TopCopper,
            width: width.into(),
            vertices: vertices
                .iter()
                .map(|p| Coordinate {
                    x: p.x.to_string(),
                    y: p.y.to_string(),
                    unit: Unit::Native,
                })
                .collect(),
            radius_um: None,
            transition: None,
            origin: (point(8, 10), TopCopper),
            prior,
            loop_removal: LoopRemoval::Tracks,
            trim: false,
            walk: false,
            push: false,
            push_vias: false,
            ignore: false,
            auto_neck: false,
            gloss: 0,
            neighbor_gloss: 0,
        }),
    }
}

#[test]
fn inconsistent_origin_cannot_remove_copper() {
    let mut s = board();
    let entry = point(20, 12);
    let t = Track {
        vertices: vec![point(8, 10), entry],
        ..track(&s, BottomCopper, 8, 20)
    };
    s.pcb.tracks.push(t.clone());
    for prior in [
        vec![],
        vec![Id::new_v4()],
        vec![t.id],
        vec![s.pcb.tracks[0].id],
    ] {
        let mut e = Engine::new(s.clone());
        let cmd = click(&s, &[entry, point(22, 10)], prior, "0.4");
        e.execute(e.revision(), cmd).unwrap();
        assert!(e.snapshot().pcb.tracks.starts_with(&s.pcb.tracks));
    }
}

#[test]
fn prior_walk_requires_both_vias_for_a_layer_change_and_return() {
    let mut s = board();
    let a = point(8, 10);
    let b = point(10, 12);
    let c = point(20, 12);
    let d = point(22, 10);
    let top = Track {
        vertices: vec![a, b],
        ..track(&s, TopCopper, 8, 10)
    };
    let bottom = Track {
        vertices: vec![b, c],
        ..track(&s, BottomCopper, 10, 20)
    };
    let mut prior = vec![bottom.id, top.id];
    s.pcb.tracks.extend([top, bottom]);
    for position in [b, c] {
        let id = Id::new_v4();
        s.pcb.vias.push(Via {
            id,
            position,
            net_id: s.pcb.nets[0].id,
            layer_mask: 3,
            diameter: 240_000,
            drill: 120_000,
            tented: [false; 2],
            locked: false,
            micro: None,
            testpoints: [false; 4],
        });
        prior.push(id);
    }
    for missing in [Some(0), Some(1), Some(2), Some(3), None] {
        let mut ids = prior.clone();
        if let Some(i) = missing {
            ids.remove(i);
        }
        let mut e = Engine::new(s.clone());
        let cmd = click(&s, &[c, d], ids, "0.4");
        e.execute(e.revision(), cmd).unwrap();
        assert_eq!(
            e.snapshot().pcb.tracks.contains(&s.pcb.tracks[0]),
            missing.is_some()
        );
        assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    }
}

#[test]
fn second_rejoin_only_replaces_the_second_span_even_after_reenabling() {
    for keep in [false, true] {
        let s = board();
        let mut e = Engine::new(s.clone());
        let mut first = click(
            &s,
            &[point(8, 10), point(10, 12), point(14, 12), point(16, 10)],
            vec![],
            "0.4",
        );
        if keep && let Command::RouteStep { step } = &mut first {
            step.loop_removal = LoopRemoval::Off;
        }
        e.execute(e.revision(), first).unwrap();
        let after_first = e.snapshot().pcb.tracks.clone();
        let prior = after_first.iter().skip(1).map(|t| t.id).collect();
        let second = click(
            &s,
            &[point(16, 10), point(18, 12), point(20, 12), point(22, 10)],
            prior,
            "0.4",
        );
        let tx = e
            .execute(e.revision(), second)
            .unwrap()
            .transaction_id
            .unwrap();
        let tracks = &e.snapshot().pcb.tracks;
        let stop = if keep { 16 } else { 8 };
        assert!(
            tracks
                .iter()
                .any(|t| t.vertices == [point(5, 10), point(stop, 10)])
        );
        assert!(
            tracks
                .iter()
                .any(|t| t.vertices == [point(22, 10), point(25, 10)])
        );
        assert!(tracks.contains(after_first.last().unwrap()));
        e.execute(e.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(e.snapshot().pcb.tracks, after_first);
    }
}

#[test]
fn interactive_rejoin_keeps_prior_click_width_and_backspace_restores_original_span() {
    let s = board();
    let mut e = Engine::new(s.clone());
    let run = |vertices: &[Point], prior: Vec<Id>, width: &str| click(&s, vertices, prior, width);
    e.execute(
        e.revision(),
        run(&[point(8, 10), point(10, 12)], vec![], "0.30"),
    )
    .unwrap();
    let first = e.snapshot().pcb.tracks.clone();
    let mut wider = e.snapshot().clone();
    wider.pcb.tracks[0].width = 130_000;
    let mut alternate = Engine::new(wider.clone());
    alternate
        .execute(
            alternate.revision(),
            run(
                &[point(10, 12), point(20, 12), point(22, 10)],
                vec![first[1].id],
                "0.40",
            ),
        )
        .unwrap();
    assert_eq!(alternate.snapshot().pcb.tracks[0], wider.pcb.tracks[0]);
    let tx = e
        .execute(
            e.revision(),
            run(
                &[point(10, 12), point(20, 12), point(22, 10)],
                vec![first[1].id],
                "0.40",
            ),
        )
        .unwrap()
        .transaction_id
        .unwrap();
    let tracks = &e.snapshot().pcb.tracks;
    assert_eq!(tracks[0].vertices, [point(5, 10), point(8, 10)]);
    assert_eq!(tracks[1].vertices, [point(22, 10), point(25, 10)]);
    assert_eq!(tracks[2], first[1]);
    assert_ne!(tracks[2].width, tracks[3].width);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, first);
}

#[test]
fn no_net_only_exempts_exact_authored_joints_across_save_and_delete() {
    use eda_engine::commands::interactive::Step;
    let s = board();
    let mut e = Engine::new(s.clone());
    let run = |vertices: &[Point], prior: Vec<Id>, width: &str| Command::RouteStep {
        step: Box::new(Step {
            net: None,
            layer: TopCopper,
            width: width.into(),
            vertices: vertices
                .iter()
                .map(|p| Coordinate {
                    x: p.x.to_string(),
                    y: p.y.to_string(),
                    unit: Unit::Native,
                })
                .collect(),
            radius_um: None,
            transition: None,
            origin: (point(8, 10), TopCopper),
            prior,
            loop_removal: LoopRemoval::Tracks,
            trim: false,
            walk: false,
            push: false,
            push_vias: false,
            ignore: false,
            auto_neck: false,
            gloss: 0,
            neighbor_gloss: 0,
        }),
    };

    let first = run(&[point(8, 15), point(12, 15)], vec![], "0.30");
    e.execute(e.revision(), first).unwrap();
    let id = e.snapshot().pcb.board.primitives[0].id;
    let back = run(&[point(12, 15), point(10, 15)], vec![id], "0.30");
    assert!(preview_route_copper(e.snapshot(), back).is_err());
    let second = run(&[point(12, 15), point(12, 18)], vec![id], "0.30");
    preview_route_copper(e.snapshot(), second.clone()).unwrap();
    e.execute(e.revision(), second).unwrap();
    let mut saved = e.snapshot().clone();
    saved.pcb.nets.clear();
    saved.pcb.tracks.clear();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board.edaproj");
    eda_format::project_io::save_all(&path, &saved).unwrap();
    let reopened = eda_format::project_io::load_project(&path).unwrap();
    let clear = |s: &ProjectState| {
        !eda_engine::checks::drc(s)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE")
    };
    assert!(clear(&reopened));
    let mut other = reopened.pcb.board.primitives[0].clone();
    let mut e = Engine::new(reopened);
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(id),
            item: None,
        },
    )
    .unwrap();
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut reopened = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(reopened.pcb.board.primitives.len(), 1);
    assert!(clear(&reopened));
    other.id = Id::new_v4();
    reopened.pcb.board.primitives.push(other);
    assert!(!clear(&reopened));
    let crossing = run(&[point(12, 18), point(12, 15)], vec![], "0.30");
    assert!(preview_route_copper(&reopened, crossing).is_err());
}

#[test]
fn never_bypass_wider_existing_sections_even_by_one_native_unit() {
    for old in [99_999, 100_000, 100_001, 200_000] {
        let mut s = board();
        s.pcb.tracks[0].width = old;
        let result = routed(&s, LoopRemoval::Tracks);
        assert_eq!(result.pcb.tracks.contains(&s.pcb.tracks[0]), old > 100_000);
        let Command::CommitRoute {
            vertices, net_id, ..
        } = detour(&s, LoopRemoval::Tracks)
        else {
            unreachable!()
        };
        let mut engine = Engine::new(s.clone());
        engine
            .execute(
                engine.revision(),
                Command::CommitRouteWithVias {
                    legs: [0..2, 1..4]
                        .into_iter()
                        .map(|range| eda_engine::RouteLeg {
                            layer: TopCopper,
                            via: None,
                            width: (range.start == 0).then(|| "100000".into()),
                            vertices: vertices[range].to_vec(),
                        })
                        .collect(),
                    net_id,
                    width: "200000".into(),
                    width_unit: Unit::Native,
                    loop_removal: LoopRemoval::Tracks,
                    walkaround: false,
                    push_obstacles: false,
                    push_vias: false,
                    remove_antennas: false,
                    auto_neck: false,
                    radius_um: None,
                },
            )
            .unwrap();
        assert_eq!(
            engine.snapshot().pcb.tracks.contains(&s.pcb.tracks[0]),
            old > 100_000
        );
    }
}

#[test]
fn interactive_antenna_cleanup_waits_for_rejoin_and_undo_restores_waypoint() {
    let s = board();
    let mut e = Engine::new(s.clone());
    let run = |points: &[Point], prior| {
        let mut cmd = click(&s, points, prior, "0.30");
        let Command::RouteStep { step } = &mut cmd else {
            unreachable!()
        };
        step.trim = true;
        cmd
    };
    let first = run(&[point(8, 10), point(10, 12)], vec![]);
    let tx1 = e
        .execute(e.revision(), first)
        .unwrap()
        .transaction_id
        .unwrap();
    let interim = e.snapshot().pcb.tracks.clone();
    assert_eq!(interim[0], s.pcb.tracks[0]);
    let second = run(
        &[point(10, 12), point(20, 12), point(22, 10)],
        vec![interim[1].id],
    );
    let (preview, _) = preview_route_copper(e.snapshot(), second.clone()).unwrap();
    let mut trial = e.snapshot().clone();
    preview.install(&mut trial);
    assert_eq!(trial.pcb.tracks, interim[1..]);
    let tx2 = e
        .execute(e.revision(), second)
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks.len(), 2);
    assert_eq!(e.snapshot().pcb.tracks[0], interim[1]);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx2,
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, interim);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx1,
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
}
