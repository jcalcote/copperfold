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
        width_nm: None,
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
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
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
    let mut grazing = detour(&s, LoopRemoval::WithVias);
    if let Command::CommitRoute { vertices, .. } = &mut grazing {
        for bend in &mut vertices[1..3] {
            bend.y = "4160000".into();
        }
    }
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), grazing).unwrap();
    assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    for dx in [110_000, 160_000, 170_000, 170_001] {
        let mut branched = s.clone();
        let mut branch = track(&s, TopCopper, 12, 12);
        branch.vertices = vec![
            Point::new(4_800_000 + dx, 4_000_000),
            Point::new(5_500_000, 4_000_000),
        ];
        branch.locked = true;
        branched.pcb.tracks.push(branch.clone());
        let result = routed(&branched, LoopRemoval::WithVias);
        if dx <= 170_000 {
            assert_eq!(result.pcb.vias, branched.pcb.vias);
            assert_eq!(&result.pcb.tracks[..4], branched.pcb.tracks.as_slice());
            let (preview, _) =
                preview_route_copper(&branched, detour(&branched, LoopRemoval::WithVias)).unwrap();
            assert!(preview.removed.is_empty() && preview.tracks.is_empty());
        } else {
            assert!(result.pcb.vias.is_empty());
            assert!(result.pcb.tracks.contains(&branch));
        }
    }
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
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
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
            center_ratio: 0,
            radius_native: None,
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
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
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
            center_ratio: 0,
            radius_native: None,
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

#[test]
fn optional_centering_stays_between_vias_and_respects_the_gap() {
    use eda_engine::{checks, geometry};
    let mut s = board();
    s.pcb.tracks.clear();
    let other = Id::new_v4();
    s.pcb.nets.push(eda_model::pcb::Net {
        id: other,
        name: "Other".into(),
        color: None,
        preserve_loops: false,
        member_pad_ids: vec![],
    });
    let clearance = checks::constraints(&s).copper_clearance;
    for y in [4300000, 3550000] {
        s.pcb.vias.push(Via {
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
            id: Id::new_v4(),
            net_id: other,
            position: Point::new(6000000, y),
            diameter: 240000,
            drill: 120000,
            layer_mask: 3,
            micro: None,
            locked: false,
            tented: [false; 2],
            testpoints: [false; 4],
        });
    }
    for ratio in [0, 2] {
        let mut cmd = click(&s, &[point(8, 10), point(22, 10)], vec![], "0.254");
        if let Command::RouteStep { step } = &mut cmd {
            step.center_ratio = ratio;
            step.walk = true;
        }
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), cmd).unwrap();
        let result = e.snapshot();
        assert_eq!(result.pcb.vias, s.pcb.vias);
        let t = &result.pcb.tracks[0];
        if ratio == 0 {
            assert_eq!(t.vertices.len(), 2)
        } else {
            let shapes = geometry::copper(result);
            let gaps: Vec<_> = shapes
                .iter()
                .filter(|l| l.net_id == Some(other))
                .map(|l| {
                    shapes
                        .iter()
                        .filter(|a| a.object_id == t.id)
                        .map(|a| geometry::separation(a.shape, l.shape))
                        .fold(f64::INFINITY, f64::min)
                })
                .collect();
            assert!(gaps.iter().all(|&g| g >= clearance as f64));
            assert!((gaps[0] - gaps[1]).abs() < 500., "{gaps:?}");
        }
    }
}

#[test]
fn via_drop_survives_lock_and_failed_edit_then_retires_on_resize() {
    let mut s = board();
    let t = s.pcb.tracks[0].clone();
    let via_id = Id::new_v4();
    s.pcb.vias.push(Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: via_id,
        net_id: t.net_id,
        position: t.vertices[0],
        diameter: 300000,
        drill: 120000,
        layer_mask: 3,
        micro: None,
        locked: false,
        tented: [false; 2],
        testpoints: [false; 4],
    });
    let mut e = Engine::new(s);
    let apply = |vias| Command::Teardrops {
        ids: Some(vec![via_id]),
        remove: false,
        settings: eda_model::pcb::DropSettings {
            vias,
            ..Default::default()
        },
    };
    e.execute(e.revision(), apply(false)).unwrap();
    assert!(e.snapshot().pcb.board.fixed_copper.is_empty());
    let receipt = e.execute(e.revision(), apply(true)).unwrap();
    assert_eq!(receipt.teardrop_report.len(), 1);
    assert!(
        receipt.teardrop_report[0].contains("added"),
        "{:?}",
        receipt.teardrop_report
    );
    let owner = e
        .snapshot()
        .pcb
        .board
        .drops
        .owners
        .values()
        .next()
        .unwrap()
        .clone();
    assert_eq!(owner.land, via_id);
    let p = &owner.shape.vertices;
    assert_eq!(p[2].x - p[0].x, 240000);
    assert_eq!(p[4].y - p[1].y, 210000);
    for enabled in [true, false] {
        e.execute(
            e.revision(),
            Command::SetCopperLocked {
                object_ids: vec![t.id],
                enabled,
            },
        )
        .unwrap();
        assert!(e.snapshot().pcb.board.drops.owns(&owner.shape));
    }
    let resize = |diameter: &str| Command::SetViaDimensions {
        via_id,
        diameter: diameter.into(),
        drill: "120000".into(),
        unit: Unit::Native,
    };
    assert!(e.execute(e.revision(), resize("100000")).is_err());
    assert!(e.snapshot().pcb.board.drops.owns(&owner.shape));
    e.execute(e.revision(), resize("340000")).unwrap();
    assert!(e.snapshot().pcb.board.fixed_copper.is_empty());
}

#[test]
fn centering_ratio_two_adds_two_clearances_without_shoving() {
    use eda_engine::geometry;
    let mut s = board();
    s.pcb.tracks.clear();
    let other = Id::new_v4();
    s.pcb.nets.push(eda_model::pcb::Net {
        id: other,
        name: "Other".into(),
        color: None,
        preserve_loops: false,
        member_pad_ids: vec![],
    });
    s.pcb.vias.push(Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: Id::new_v4(),
        net_id: other,
        position: Point::new(6000000, 4270000),
        diameter: 240000,
        drill: 120000,
        layer_mask: 3,
        micro: None,
        locked: false,
        tented: [false; 2],
        testpoints: [false; 4],
    });
    s.pcb
        .applied_constraints
        .push(eda_model::project::Constraint {
            id: Id::new_v4(),
            rule_id: "DRC_CLEARANCE".into(),
            scope_kind: "project".into(),
            scope_id: s.manifest.id,
            value: "0.15".into(),
            unit: "mm".into(),
        });
    assert_eq!(
        eda_engine::checks::constraints(&s).copper_clearance,
        eda_model::stack::native_um(150)
    );
    let mut cmd = click(&s, &[point(8, 10), point(22, 10)], vec![], "0.254");
    if let Command::RouteStep { step } = &mut cmd {
        step.center_ratio = 2;
        step.walk = true;
    }
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), cmd).unwrap();
    assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    let shapes = geometry::copper(e.snapshot());
    let via = shapes.iter().find(|c| c.net_id == Some(other)).unwrap();
    let gap = shapes
        .iter()
        .filter(|c| c.net_id == Some(s.pcb.nets[0].id))
        .map(|c| geometry::separation(c.shape, via.shape))
        .fold(f64::INFINITY, f64::min);
    assert!(
        (gap - 3. * eda_model::stack::native_um(150) as f64).abs() < 5.,
        "{gap}"
    );
}

#[test]
fn permitted_foil_applies_to_route_preview_commit_and_via_exit() {
    let mut s = board();
    let net = s.pcb.nets[0].id;
    let run = click(&s, &[point(8, 10), point(8, 14)], vec![], "0.3");
    let mut via = run.clone();
    let Command::RouteStep { step } = &mut via else {
        unreachable!()
    };
    step.transition = Some((
        BottomCopper,
        eda_engine::RouteVia {
            diameter: "0.8".into(),
            drill: "0.3".into(),
            unit: Unit::Millimeter,
        },
        3,
    ));
    for (allowed, command) in [(TopCopper, via), (BottomCopper, run.clone())] {
        s.pcb
            .board
            .routing
            .planning
            .nets
            .entry(net)
            .or_default()
            .allowed = vec![allowed];
        assert!(
            preview_route_copper(&s, command.clone())
                .is_err_and(|err| err.to_string().contains("forbidden"))
        );
        let mut engine = Engine::new(s.clone());
        assert!(engine.execute(engine.revision(), command).is_err());
        assert_eq!(engine.snapshot().pcb, s.pcb);
    }
    s.pcb.board.routing.planning.nets.clear();
    assert!(preview_route_copper(&s, run).is_ok());
}

#[test]
fn interior_crossing_trims_only_the_new_dead_side_of_a_tee() {
    let mut s = board();
    let mut stub = track(&s, TopCopper, 15, 15);
    stub.vertices[1] = point(15, 16);
    s.pcb.tracks.push(stub.clone());
    let mut unrelated = stub.clone();
    unrelated.id = Id::new_v4();
    unrelated.vertices = vec![point(17, 10), point(17, 7)];
    s.pcb.tracks.push(unrelated.clone());
    let mut cmd = click(&s, &[point(9, 12), point(21, 12)], vec![], "0.3");
    let Command::RouteStep { step } = &mut cmd else {
        unreachable!()
    };
    step.origin = (point(9, 12), TopCopper);
    let mut on = cmd.clone();
    let Command::RouteStep { step } = &mut on else {
        unreachable!()
    };
    step.trim = true;
    let (edits, _) = preview_route_copper(&s, cmd).unwrap();
    assert!(edits.tracks.is_empty());
    let (edits, _) = preview_route_copper(&s, on.clone()).unwrap();
    assert_eq!(edits.tracks.len(), 1);
    assert_eq!(edits.tracks[0].vertices, [point(15, 10), point(15, 12)]);
    let mut e = Engine::new(s.clone());
    let transaction_id = e
        .execute(e.revision(), on.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks[1], edits.tracks[0]);
    assert_eq!(e.snapshot().pcb.tracks[0], s.pcb.tracks[0]);
    assert_eq!(e.snapshot().pcb.tracks[2], unrelated);
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks[1], edits.tracks[0]);
    for i in 0..5 {
        let mut protected = s.clone();
        match i {
            0 => protected.pcb.tracks[1].locked = true,
            1 => protected.pcb.tracks[1].width = 150_000,
            2 => protected.pcb.nets[0].preserve_loops = true,
            3 => protected
                .pcb
                .board
                .primitives
                .push(locked_line(stub.net_id, point(15, 16))),
            _ => protected.pcb.vias.push(Via {
                protection: Default::default(),
                diameter_nm: None,
                drill_nm: None,
                id: Id::new_v4(),
                net_id: stub.net_id,
                position: point(15, 16),
                diameter: 240000,
                drill: 120000,
                layer_mask: 3,
                micro: None,
                locked: false,
                tented: [false; 2],
                testpoints: [false; 4],
            }),
        }
        let (edits, _) = preview_route_copper(&protected, on.clone()).unwrap();
        assert!(edits.tracks.is_empty() && edits.removed.is_empty());
    }
}

#[test]
fn vin12_rejoins_both_directions_and_explains_uncertain_contact() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let s = eda_format::project_io::load_project(&fixture).unwrap();
    let vin = s.pcb.nets.iter().find(|n| n.name == "VIN12").unwrap().id;
    let old = s.pcb.tracks.iter().find(|t| t.net_id == vin).unwrap();
    let [a, b] = [old.vertices[0], *old.vertices.last().unwrap()];
    let run = |a: Point, b: Point, prior: Vec<Id>, origin: Point| {
        let Command::RouteStep { mut step } = click(&s, &[a, b], prior, "0.50") else {
            unreachable!()
        };
        step.net = Some(vin);
        step.origin = (origin, TopCopper);
        step
    };
    for (a, b) in [(a, b), (b, a)] {
        for x in [1_968_504, 2_165_354] {
            let turn = Point::new(x, 3_740_157);
            let mut e = Engine::new(s.clone());
            let first = e
                .execute(
                    e.revision(),
                    Command::RouteStep {
                        step: run(a, turn, vec![], a),
                    },
                )
                .unwrap();
            let step = run(turn, b, first.changed_object_ids, a);
            assert_eq!(step.retention_hint(e.snapshot()), None);
            let tx = e
                .execute(e.revision(), Command::RouteStep { step })
                .unwrap()
                .transaction_id
                .unwrap();
            assert!(!e.snapshot().pcb.tracks.contains(old));
            e.execute(e.revision(), Command::Undo { transaction_id: tx })
                .unwrap();
            assert!(e.snapshot().pcb.tracks.contains(old));
        }
    }
    let mut grazing = s.clone();
    let mut copper = old.clone();
    copper.id = Id::new_v4();
    copper.vertices = vec![
        Point::new(a.x + 800_000, a.y - 190_000),
        Point::new(a.x + 800_000, a.y - 850_000),
    ];
    grazing.pcb.tracks.push(copper);
    let mut step = run(a, b, vec![], a);
    step.vertices.insert(
        1,
        Coordinate {
            x: "5.5".into(),
            y: "14".into(),
            unit: Unit::Millimeter,
        },
    );
    assert!(step.retention_hint(&grazing).unwrap().contains("grazing"));
    let mut e = Engine::new(grazing);
    e.execute(e.revision(), Command::RouteStep { step })
        .unwrap();
    assert!(e.snapshot().pcb.tracks.contains(old));
}

fn locked_line(net_id: Id, at: Point) -> eda_model::primitive::Primitive {
    let p = eda_model::primitive::Primitive {
        id: Id::new_v4(),
        kind: eda_model::primitive::Kind::Line,
        points: vec![at, Point::new(at.x + 2_000_000, at.y)],
        width: 100000,
        locked: true,
        net_id: Some(net_id),
        ..Default::default()
    };
    assert!(p.valid());
    p
}
#[test]
fn locked_free_stroke_blocks_rejoin_or_trimming_that_would_strand_it() {
    for x in [15, 25] {
        let mut s = board();
        s.pcb
            .board
            .primitives
            .push(locked_line(s.pcb.nets[0].id, point(x, 10)));
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), trim(&s, LoopRemoval::Tracks))
            .unwrap();
        assert!(e.snapshot().pcb.tracks.contains(&s.pcb.tracks[0]));
        assert_eq!(e.snapshot().pcb.board.primitives, s.pcb.board.primitives);
    }
}
