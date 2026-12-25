use eda_engine::{
    Command, Coordinate, Engine, checks,
    commands::{edit_routed_copper, preview_route_tracks},
};
use eda_format::project_io::load_project;
use eda_model::{Point, ProjectState, Track, Unit};
use std::path::Path;

fn catalog() -> ProjectState {
    load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/catalog_power_io/design.edaproj"),
    )
    .unwrap()
}
fn coord(p: Point) -> Coordinate {
    Coordinate {
        x: p.x.to_string(),
        y: p.y.to_string(),
        unit: Unit::Native,
    }
}
fn slide(t: &Track, i: usize, p: Point, d: Point) -> Command {
    Command::SlideTrackSegment {
        track_id: t.id,
        segment_index: i,
        offset: coord(d),
        zero_miter: false,
        push_vias: false,
        push_obstacles: true,
        push_first: false,
        hug_at: Some(coord(p)),
    }
}
#[test]
fn rail_hugs_pads_and_regrab_removes_detour() {
    let mut state = catalog();
    let original = state.pcb.tracks[0].clone();
    let grab = Point::new(9_300_000, 8_000_000);
    let delta = Point::new(0, -1_400_000);
    let cmd = slide(&original, 0, grab, delta);
    let baseline = state.clone();
    let edits = edit_routed_copper(&mut state, &cmd).unwrap();
    let rail = state.pcb.tracks[0].clone();
    assert_eq!(edits.len(), 2);
    assert!(rail.vertices.len() > 4);
    let target = grab.y + delta.y;
    let i = rail
        .vertices
        .windows(2)
        .position(|p| p[0].y == target && p[1].y == target && (p[0].x..=p[1].x).contains(&grab.x))
        .unwrap();
    assert!(checks::drc(&state).is_empty());
    let mut eng = Engine::new(baseline.clone());
    let r = eng.execute(eng.revision(), cmd).unwrap();
    assert_eq!(eng.snapshot().pcb.tracks, state.pcb.tracks);
    eng.execute(
        eng.revision(),
        Command::Undo {
            transaction_id: r.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(eng.snapshot().pcb.tracks, baseline.pcb.tracks);
    edit_routed_copper(
        &mut state,
        &slide(
            &rail,
            i,
            Point::new(grab.x, target),
            Point::new(0, -delta.y),
        ),
    )
    .unwrap();
    assert_eq!(state.pcb.tracks[0], original);
}
fn power_io() -> ProjectState {
    load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn route(track: &Track, vertices: &[Point], push: bool) -> Command {
    Command::CommitRoute {
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        loop_removal: Default::default(),
        walkaround: true,
        push_vias: false,
        push_obstacles: push,
        net_id: track.net_id,
        layer: track.layer,
        width: track.width.to_string(),
        width_unit: Unit::Native,
        vertices: vertices.iter().copied().map(coord).collect(),
    }
}

#[test]
fn walkaround_reconnects_led_without_displacing_copper() {
    let mut state = power_io();
    let net = state
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "LED_A")
        .unwrap()
        .id;
    let i = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.net_id == net)
        .unwrap();
    let led = state.pcb.tracks.remove(i);
    let ends = [led.vertices[0], *led.vertices.last().unwrap()];
    let cmd = route(&led, &ends, false);
    assert!(eda_engine::commands::legal_route_completion(&state, &cmd));
    let mut undersized = cmd.clone();
    if let Command::CommitRoute { width, .. } = &mut undersized {
        *width = "1".into();
    }
    assert!(!eda_engine::commands::legal_route_completion(
        &state,
        &undersized
    ));
    let (moved, new) = preview_route_tracks(&state, cmd.clone()).unwrap();
    assert!(moved.is_empty());
    assert!(new[0].vertices.len() > 2);
    assert_eq!(new[0].vertices.first(), Some(&ends[0]));
    assert_eq!(new[0].vertices.last(), Some(&ends[1]));
    let mut engine = Engine::new(state.clone());
    engine.execute(engine.revision(), cmd).unwrap();
    let tracks = &engine.snapshot().pcb.tracks;
    assert_eq!(tracks[..state.pcb.tracks.len()], state.pcb.tracks);
    assert_eq!(tracks.last().unwrap().vertices, new[0].vertices);
    assert!(checks::drc(engine.snapshot()).is_empty());
}

#[test]
fn switching_to_hug_n_push_reconnects_the_fused_supply_in_one_transaction() {
    let mut state = power_io();
    let start = Point::new(5_118_110, 5_511_811);
    let end = Point::new(5_905_512, 4_330_709);
    let i = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.vertices.first() == Some(&start) && t.vertices.last() == Some(&end))
        .unwrap();
    let supply = state.pcb.tracks.remove(i);
    let path = [start, Point::new(end.x, start.y - (end.x - start.x)), end];
    let mut engine = Engine::new(state.clone());
    let rev = engine.revision();
    assert!(engine.execute(rev, route(&supply, &path, false)).is_err());
    assert_eq!(rev, engine.revision());
    let cmd = route(&supply, &path, true);
    let (moved, new) = preview_route_tracks(&state, cmd.clone()).unwrap();
    assert_eq!(moved.len(), 1);
    let gnd = state.pcb.nets.iter().find(|n| n.name == "GND").unwrap().id;
    assert_eq!(moved[0].net_id, gnd);
    let result = engine.execute(rev, cmd).unwrap();
    assert_eq!(result.changed_object_ids.len(), 2);
    assert!(engine.snapshot().pcb.tracks.contains(&moved[0]));
    assert_eq!(
        engine.snapshot().pcb.tracks.last().unwrap().vertices,
        new[0].vertices
    );
    assert!(checks::drc(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, state.pcb.tracks);
}

#[test]
fn dragging_either_way_past_a_fixed_via_restores_the_line_in_all_eight_orientations() {
    let mut state = eda_engine::fixture::empty_project("Direction cases");
    let template = catalog().pcb.tracks[0].clone();
    let net = eda_model::Id::new_v4();
    for (tx, ty) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ] {
        for side in [-1, 1] {
            let point = |u: i64, v: i64| {
                Point::new(9_000_000 + tx * u - ty * v, 5_500_000 + ty * u + tx * v)
            };
            let delta = |v: i64| Point::new(-ty * v, tx * v);
            let mut track = template.clone();
            track.vertices = vec![point(-2_000_000, 0), point(2_000_000, 0)];
            state.pcb.tracks = vec![track.clone()];
            state.pcb.vias = vec![eda_model::Via {
                protection: Default::default(),
                diameter_nm: None,
                drill_nm: None,
                micro: None,
                locked: false,
                id: eda_model::Id::new_v4(),
                net_id: net,
                position: point(0, side * 640_000),
                diameter: 240_000,
                drill: 100_000,
                layer_mask: 3,
                tented: [false; 2],
                testpoints: [false; 4],
            }];
            let h = side * 800_000;
            let grab = 1_090_000;
            edit_routed_copper(&mut state, &slide(&track, 0, point(grab, 0), delta(h))).unwrap();
            let path = state.pcb.tracks[0].clone();
            assert!(path.vertices.len() > 4);
            let grip = point(grab, h);
            let i = path
                .vertices
                .windows(2)
                .position(|p| {
                    let d = |a: Point, b: Point| (a.x - b.x).abs().max((a.y - b.y).abs());
                    (p[1].x - p[0].x).signum() == tx
                        && (p[1].y - p[0].y).signum() == ty
                        && d(p[0], grip) + d(grip, p[1]) == d(p[0], p[1])
                })
                .unwrap();
            edit_routed_copper(&mut state, &slide(&path, i, grip, delta(-h))).unwrap();
            assert_eq!(state.pcb.tracks[0], track);
        }
    }
}

#[test]
fn routed_power_io_led_track_can_shove_ground_and_undo() {
    let state = power_io();
    let led = state
        .pcb
        .tracks
        .iter()
        .find(|t| {
            state
                .pcb
                .nets
                .iter()
                .any(|n| n.id == t.net_id && n.name == "LED_A")
        })
        .unwrap();
    let edge = &led.vertices[1..=2];
    let grab = Point::new(edge[0].x + (edge[1].x - edge[0].x) * 6 / 8, edge[0].y);
    let cmd = slide(led, 1, grab, Point::new(0, -393_700));
    let mut engine = Engine::new(state.clone());
    let moved = engine.execute(engine.revision(), cmd).unwrap();
    assert_eq!(moved.changed_object_ids.len(), 2);
    assert!(checks::drc(engine.snapshot()).is_empty());
    let txn = moved.transaction_id.unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: txn,
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, state.pcb.tracks);
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: txn,
            },
        )
        .unwrap();
    assert!(checks::drc(engine.snapshot()).is_empty());
}

#[test]
fn pushing_led_a_moves_ground_via_and_both_arms_or_rolls_back() {
    let state = power_io();
    let led = state
        .pcb
        .tracks
        .iter()
        .find(|t| {
            state
                .pcb
                .nets
                .iter()
                .any(|n| n.id == t.net_id && n.name == "LED_A")
        })
        .unwrap();
    let via = &state.pcb.vias[1];
    let arms = state
        .pcb
        .tracks
        .iter()
        .filter(|t| t.vertices.contains(&via.position))
        .collect::<Vec<_>>();
    assert_eq!(arms.len(), 2);
    let slide = |enabled| Command::SlideTrackSegment {
        track_id: led.id,
        segment_index: 1,
        offset: coord(Point::new(0, -393_700)),
        zero_miter: false,
        push_obstacles: true,
        push_vias: enabled,
        push_first: false,
        hug_at: None,
    };
    let mut engine = Engine::new(state.clone());
    let rev = engine.revision();
    assert!(engine.execute(rev, slide(false)).is_err());
    assert_eq!(engine.snapshot(), &state);
    let mut preview = state.clone();
    let ids = edit_routed_copper(&mut preview, &slide(true)).unwrap();
    let result = engine.execute(rev, slide(true)).unwrap();
    let pcb = &engine.snapshot().pcb;
    let at = pcb.vias[1].position;
    assert!(at.y < via.position.y);
    assert_eq!(pcb.vias, preview.pcb.vias);
    assert_eq!(pcb.tracks, preview.pcb.tracks);
    for id in [led.id, via.id, arms[0].id, arms[1].id] {
        assert!(ids.contains(&id) && result.changed_object_ids.contains(&id));
    }
    for arm in arms {
        assert!(
            pcb.tracks
                .iter()
                .find(|t| t.id == arm.id)
                .unwrap()
                .vertices
                .contains(&at)
        );
    }
    assert!(checks::drc(engine.snapshot()).is_empty());
    let transaction_id = result.transaction_id.unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(&engine.snapshot().pcb.vias, &state.pcb.vias);
    assert_eq!(&engine.snapshot().pcb.tracks, &state.pcb.tracks);
    let mut protected = state.clone();
    protected.pcb.vias[1].testpoints[0] = true;
    let mut trial = protected.clone();
    assert!(edit_routed_copper(&mut trial, &slide(true)).is_err());
    assert_eq!(trial, protected);
}

#[test]
fn new_led_route_can_push_a_via_and_preview_matches_commit() {
    let mut s = power_io();
    let led = s.pcb.tracks.remove(5);
    let mut path = led.vertices.clone();
    path[1].y -= 320_000;
    path[2].y -= 320_000;
    for hug in [false, true] {
        let mut cmd = route(&led, &path, true);
        if let Command::CommitRoute {
            walkaround,
            push_vias,
            ..
        } = &mut cmd
        {
            *walkaround = hug;
            *push_vias = true;
        }
        let (edits, tracks) = eda_engine::commands::preview_route_copper(&s, cmd.clone()).unwrap();
        assert_eq!(edits.vias.len(), 1);
        assert_eq!(edits.tracks.len(), 2);
        assert_eq!(tracks[0].vertices, path);
        let mut engine = Engine::new(s.clone());
        let result = engine.execute(engine.revision(), cmd).unwrap();
        assert!(result.changed_object_ids.contains(&edits.vias[0].id));
        let pcb = &engine.snapshot().pcb;
        assert_eq!(pcb.vias[1], edits.vias[0]);
        for arm in edits.tracks {
            assert!(pcb.tracks.contains(&arm));
        }
        assert!(checks::drc(engine.snapshot()).is_empty());
    }
}

#[test]
fn dragging_a_ground_via_can_push_led_a_while_retaining_both_anchors() {
    let s = power_io();
    let via = &s.pcb.vias[1];
    let target = Point::new(via.position.x, via.position.y + 200_000);
    let cmd = |push| Command::DragVia {
        via_id: via.id,
        position: coord(target),
        push_obstacles: push,
        push_vias: false,
    };
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(e.execute(rev, cmd(false)).is_err());
    assert_eq!(e.snapshot(), &s);
    let changes = e.execute(rev, cmd(true)).unwrap();
    let pcb = &e.snapshot().pcb;
    assert_eq!(pcb.vias[1].position, target);
    assert!(changes.changed_object_ids.contains(&pcb.tracks[5].id));
    assert!(checks::drc(e.snapshot()).is_empty());
    for (before, after) in s.pcb.tracks.iter().zip(&pcb.tracks) {
        if before.vertices.contains(&via.position) {
            assert!(after.vertices.contains(&target));
        } else {
            assert_eq!(before.vertices.first(), after.vertices.first());
            assert_eq!(before.vertices.last(), after.vertices.last());
        }
    }
}

#[test]
fn via_push_respects_a_bottom_layer_obstacle_and_leaves_no_partial_motion() {
    let mut s = power_io();
    let via = &s.pcb.vias[1];
    let led = &s.pcb.tracks[5];
    let at = via.position;
    let cmd = Command::SlideTrackSegment {
        track_id: led.id,
        segment_index: 1,
        offset: coord(Point::new(0, -393_700)),
        zero_miter: false,
        push_obstacles: true,
        push_vias: true,
        push_first: false,
        hug_at: None,
    };
    s.pcb.tracks.push(Track {
        width_nm: None,
        locked: false,
        id: eda_model::Id::new_v4(),
        net_id: led.net_id,
        layer: eda_model::Layer::BottomCopper,
        width: led.width,
        vertices: vec![
            Point::new(at.x - 400_000, at.y - 360_000),
            Point::new(at.x + 400_000, at.y - 360_000),
        ],
    });
    let before = s.clone();
    assert!(
        matches!(edit_routed_copper(&mut s,&cmd),Err(eda_engine::EngineError::SlideObstruction{object_id,..}) if object_id==before.pcb.vias[1].id)
    );
    assert_eq!(before, s);
}

#[test]
fn led_shove_uses_scoped_clearance_and_rolls_back_an_impossible_move() {
    let mut s = power_io();
    let net = s.pcb.nets.iter().find(|n| n.name == "LED_A").unwrap().id;
    let led = s.pcb.tracks.iter().find(|t| t.net_id == net).unwrap();
    let edge = &led.vertices[1..=2];
    let grab = Point::new(edge[0].x + (edge[1].x - edge[0].x) * 6 / 8, edge[0].y);
    let cmd = slide(led, 1, grab, Point::new(0, -393_700));
    let mut baseline = Engine::new(s.clone());
    baseline.execute(baseline.revision(), cmd.clone()).unwrap();
    s.pcb
        .board
        .routing
        .classes
        .push(eda_model::routing::NetClass {
            name: "LED".into(),
            nets: vec![net],
        });
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Extra margin".into(),
        class: Some("LED".into()),
        layer: Some(led.layer),
        clearance: Some(eda_model::Microns::whole(250)),
        ..Default::default()
    });
    let mut engine = Engine::new(s.clone());
    engine.execute(engine.revision(), cmd.clone()).unwrap();
    assert_ne!(engine.snapshot().pcb.tracks, baseline.snapshot().pcb.tracks);
    assert!(checks::drc(engine.snapshot()).is_empty());
    s.pcb.board.routing.rules[0].clearance = Some(eda_model::Microns::whole(5000));
    let mut engine = Engine::new(s.clone());
    assert!(engine.execute(engine.revision(), cmd).is_err());
    assert_eq!(engine.snapshot().pcb.tracks, s.pcb.tracks);
}

fn corridor(count: usize) -> (ProjectState, Track) {
    let mut state = eda_engine::fixture::empty_project("Routing channel");
    let source = catalog();
    state.pcb.nets = source.pcb.nets.clone();
    let mut t = source.pcb.tracks[0].clone();
    t.vertices = vec![
        Point::new(6_000_000, 5_000_000),
        Point::new(11_000_000, 5_000_000),
    ];
    t.width = 400_000;
    let net = state.pcb.nets.iter().find(|n| n.id != t.net_id).unwrap().id;
    for i in 0..count {
        state.pcb.vias.push(eda_model::Via {
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
            micro: None,
            locked: false,
            id: eda_model::Id::new_v4(),
            net_id: net,
            position: Point::new(8_000_000, 5_340_000 + i as i64 * 380_000),
            diameter: 240_000,
            drill: 100_000,
            layer_mask: 3,
            tented: [false; 2],
            testpoints: [false; 4],
        });
    }
    (state, t)
}

#[test]
fn neck_down_preserves_full_width_either_side_and_undo() {
    let (s, t) = corridor(1);
    let mut cmd = route(&t, &t.vertices, false);
    if let Command::CommitRoute { auto_neck, .. } = &mut cmd {
        *auto_neck = true
    }
    let (_, planned) = preview_route_tracks(&s, cmd.clone()).unwrap();
    assert_eq!(
        planned.iter().map(|t| t.width).collect::<Vec<_>>(),
        [
            t.width,
            440_000 - 2 * checks::constraints(&s).copper_clearance,
            t.width
        ]
    );
    assert!(
        planned
            .windows(2)
            .all(|p| p[0].vertices.last() == p[1].vertices.first())
    );
    let mut e = Engine::new(s.clone());
    let r = e.execute(e.revision(), cmd).unwrap();
    assert_eq!(
        e.snapshot()
            .pcb
            .tracks
            .iter()
            .map(|t| &t.vertices)
            .collect::<Vec<_>>(),
        planned.iter().map(|t| &t.vertices).collect::<Vec<_>>()
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: r.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
}

#[test]
fn shove_tight_via_row_or_restore_the_entire_array() {
    let (mut s, t) = corridor(4);
    for (i, v) in s.pcb.vias.iter_mut().enumerate() {
        v.net_id = eda_model::Id::new_v4();
        v.position.y = 5_300_000 + i as i64 * 350_000;
    }
    let mut cmd = route(&t, &t.vertices, true);
    if let Command::CommitRoute {
        walkaround,
        push_vias,
        ..
    } = &mut cmd
    {
        *walkaround = false;
        *push_vias = true;
    }
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), cmd.clone()).unwrap();
    for (a, b) in s.pcb.vias.iter().zip(&e.snapshot().pcb.vias) {
        assert!(b.position.y > a.position.y);
    }
    s.pcb.vias.last_mut().unwrap().locked = true;
    let mut e = Engine::new(s.clone());
    assert!(e.execute(e.revision(), cmd).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn push_first_uses_grab_to_bend_around_fixed_land() {
    let mut s = catalog();
    let mut cmd = slide(
        &s.pcb.tracks[0],
        0,
        Point::new(9_300_000, 8_000_000),
        Point::new(0, -1_400_000),
    );
    if let Command::SlideTrackSegment { push_first, .. } = &mut cmd {
        *push_first = true
    }
    edit_routed_copper(&mut s, &cmd).unwrap();
    assert!(s.pcb.tracks[0].vertices.len() > 4);
    assert!(checks::drc(&s).is_empty());
}
#[test]
fn regrab_tag_grid_rail_crosses_baseline_then_returns_exactly() {
    for push in [true, false] {
        let x = 9_300_000;
        let mut s = catalog();
        let original = s.pcb.tracks[0].clone();
        for (grab, delta) in [(9_842_500, -7), (x, 8), (x, -1)] {
            let rail = &s.pcb.tracks[0];
            let i = rail
                .vertices
                .windows(2)
                .position(|e| e[0].y == e[1].y && (e[0].x..=e[1].x).contains(&grab))
                .unwrap();
            let mut cmd = slide(
                rail,
                i,
                Point::new(grab, rail.vertices[i].y),
                Point::new(0, 196_850 * delta),
            );
            if let Command::SlideTrackSegment { push_first, .. } = &mut cmd {
                *push_first = push;
            }
            edit_routed_copper(&mut s, &cmd).unwrap();
            if delta == 8 {
                assert_eq!(s.pcb.tracks[0].vertices.len(), 4);
            }
        }
        assert_eq!(s.pcb.tracks[0], original);
        assert!(checks::drc(&s).is_empty());
    }
}

#[test]
fn midpoint_never_retraces_after_crossing_half_span() {
    let mut state = eda_engine::fixture::empty_project("Midpoint");
    let mut track = catalog().pcb.tracks[0].clone();
    for (x, y) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ] {
        let p = |k| Point::new(9_000_000 + x * k, 5_500_000 + y * k);
        track.vertices = vec![p(-1_000_000), p(1_000_000)];
        for d in [-1_200_000, 1_200_000] {
            state.pcb.tracks = vec![track.clone()];
            let cmd = Command::InteractiveDrag {
                edit: Box::new(slide(&track, 0, p(0), Point::new(-y * d, x * d))),
                options: eda_engine::commands::interactive::Drag {
                    middle: true,
                    ..Default::default()
                },
            };
            if edit_routed_copper(&mut state, &cmd).is_ok() {
                assert!(
                    !state.pcb.tracks[0]
                        .vertices
                        .windows(3)
                        .any(|p| eda_model::primitive::retraces(p[0], p[1], p[2]))
                );
            } else {
                assert_eq!(state.pcb.tracks[0], track);
            }
        }
    }
}

#[test]
fn automatic_neck_keeps_the_wider_bypassed_connection() {
    let (mut s, t) = corridor(1);
    let mut old = t.clone();
    old.vertices = vec![
        t.vertices[0],
        Point::new(6_000_000, 4_000_000),
        Point::new(11_000_000, 4_000_000),
        t.vertices[1],
    ];
    s.pcb.tracks.push(old.clone());
    for neck in [false, true] {
        let mut cmd = route(&t, &t.vertices, false);
        if let Command::CommitRoute {
            auto_neck,
            loop_removal,
            ..
        } = &mut cmd
        {
            *auto_neck = neck;
            *loop_removal = eda_engine::LoopRemoval::Tracks;
        }
        if !neck {
            s.pcb.vias[0].position.y = 5_900_000;
        } else {
            s.pcb.vias[0].position.y = 5_340_000;
        }
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), cmd).unwrap();
        assert_eq!(e.snapshot().pcb.tracks.contains(&old), neck);
    }
}

#[test]
fn retrace_finds_widest_clear_size_and_rejects_impossible_minimum() {
    let (mut s, mut t) = corridor(1);
    t.width = 110000;
    s.pcb.tracks.push(t.clone());
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Resize".into(),
        net: Some(t.net_id),
        width: Some([
            Some(eda_model::Microns::whole(250)),
            Some(eda_model::Microns::whole(950)),
            Some(eda_model::Microns::whole(1100)),
        ]),
        ..Default::default()
    });
    let cmd = Command::ReviseRouting {
        ids: vec![t.id],
        vias: false,
        effort: None,
    };
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), cmd.clone()).unwrap();
    assert_eq!(
        e.snapshot().pcb.tracks[0].width,
        440000 - 2 * checks::constraints(&s).copper_clearance
    );
    assert_eq!(e.snapshot().pcb.tracks[0].vertices, t.vertices);
    assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    s.pcb.board.routing.rules[0].width = Some([
        Some(eda_model::Microns::whole(800)),
        Some(eda_model::Microns::whole(950)),
        Some(eda_model::Microns::whole(1100)),
    ]);
    let mut e = Engine::new(s.clone());
    assert!(e.execute(e.revision(), cmd).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn width_search_fits_exact_gaps_even_when_manual_rounding_allows_one_more_unit() {
    use eda_model::pcb::{CopperKind, FixedCopper};
    for fixed in [false, true] {
        let (mut s, mut t) = corridor(1);
        let clearance = checks::constraints(&s).copper_clearance;
        let ceiling = if fixed {
            let v = s.pcb.vias.pop().unwrap();
            s.pcb.board.fixed_copper.push(FixedCopper {
                id: v.id,
                kind: CopperKind::Fill,
                layer: t.layer,
                net_id: Some(v.net_id),
                locked: false,
                vertices: FixedCopper::rectangle(
                    Point::new(7_900_000, 5_220_000),
                    Point::new(8_100_000, 5_460_000),
                ),
            });
            440_000 - 2 * clearance
        } else {
            // An odd obstacle diameter also permits an odd exact width.
            s.pcb.vias[0].diameter += 1;
            439_999 - 2 * clearance
        };
        s.pcb.board.routing.rules.push(eda_model::routing::Rule {
            name: "Resize".into(),
            net: Some(t.net_id),
            width: Some([
                Some(eda_model::Microns::whole(250)),
                Some(eda_model::Microns::whole(950)),
                Some(eda_model::Microns::whole(1100)),
            ]),
            ..Default::default()
        });
        for extra in [1, 2] {
            t.width = ceiling + extra;
            let warning = checks::route_preview_warning(
                &s,
                t.net_id,
                t.layer,
                t.width,
                t.vertices[0],
                &t.vertices[1..],
            );
            assert_eq!(warning.is_some(), extra == 2);
            let mut manual = s.clone();
            manual.pcb.tracks.push(t.clone());
            assert_eq!(
                eda_engine::route_nodes::validate(&s, &manual, &[t.id]).is_err(),
                extra == 2
            );
            assert_eq!(
                checks::drc(&manual)
                    .iter()
                    .any(|f| f.rule_id == "DRC_CLEARANCE"),
                extra == 2
            );
        }
        t.width = 110_000;
        s.pcb.tracks.push(t.clone());
        let mut e = Engine::new(s);
        e.execute(
            e.revision(),
            Command::ReviseRouting {
                ids: vec![t.id],
                vias: false,
                effort: None,
            },
        )
        .unwrap();
        assert_eq!(e.snapshot().pcb.tracks[0].width, ceiling);
    }
}

#[test]
fn far_side_slide_lands_beyond_locked_via_only_when_clear() {
    let (mut s, t) = corridor(1);
    s.pcb.vias[0].position.y = 5_800_000;
    s.pcb.vias[0].locked = true;
    s.pcb.tracks.push(t.clone());
    for push_first in [false, true] {
        let command = |dy| {
            let mut cmd = slide(&t, 0, Point::new(8_000_000, 5_000_000), Point::new(0, dy));
            if let Command::SlideTrackSegment {
                push_first: pref, ..
            } = &mut cmd
            {
                *pref = push_first;
            }
            cmd
        };
        let mut e = Engine::new(s.clone());
        assert!(e.execute(e.revision(), command(800_000)).is_err());
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
        assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
        let mut shown = s.clone();
        edit_routed_copper(&mut shown, &command(1_500_000)).unwrap();
        let result = e.execute(e.revision(), command(1_500_000)).unwrap();
        assert_eq!(shown.pcb.tracks, e.snapshot().pcb.tracks);
        assert_eq!(shown.pcb.vias, s.pcb.vias);
        let path = &shown.pcb.tracks[0].vertices;
        assert_eq!(path.first(), t.vertices.first());
        assert_eq!(path.last(), t.vertices.last());
        assert!(
            path.windows(2)
                .any(|p| p[0].y == 6_500_000 && p[1].y == 6_500_000)
        );
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
        assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    }
}

#[test]
fn pad_jump_keeps_both_terminal_contacts_and_stop_still_blocks() {
    let mut s = power_io();
    s.pcb.vias.clear();
    s.pcb
        .components
        .retain(|c| matches!(c.designator.as_str(), "J1" | "F1" | "TP1"));
    s.pcb
        .pads
        .retain(|p| s.pcb.components.iter().any(|c| c.id == p.component_id));
    let vin = s.pcb.nets.iter().find(|n| n.name == "VIN12").unwrap().id;
    s.pcb.tracks.retain(|t| t.net_id == vin);
    let f = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "F1")
        .unwrap();
    f.position.x += 6_000_000;
    s.pcb.tracks[0].vertices[1].x += 6_000_000;
    let track = &s.pcb.tracks[0];
    let grab = Point::new(5_118_110, track.vertices[0].y);
    let mut cmd = slide(track, 0, grab, Point::new(0, 1_800_000));
    let mut stop = cmd.clone();
    if let Command::SlideTrackSegment {
        push_obstacles,
        hug_at,
        ..
    } = &mut stop
    {
        *push_obstacles = false;
        *hug_at = None;
    }
    for push_first in [false, true] {
        if let Command::SlideTrackSegment {
            push_first: first, ..
        } = &mut cmd
        {
            *first = push_first;
        }
        let mut e = Engine::new(s.clone());
        let tx = e
            .execute(e.revision(), cmd.clone())
            .unwrap()
            .transaction_id
            .unwrap();
        let p = &e.snapshot().pcb.tracks[0].vertices;
        assert_eq!(p.first(), track.vertices.first());
        assert_eq!(p.last(), track.vertices.last());
        assert!(p.windows(2).any(|a| a[0].y == grab.y + 1_800_000
            && a[1].y == a[0].y
            && (a[0].x..a[1].x).contains(&grab.x)));
        e.execute(e.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    }
    if let Command::SlideTrackSegment { offset, .. } = &mut stop {
        *offset = coord(Point::new(0, 787_402));
    }
    assert!(edit_routed_copper(&mut s, &stop).is_err());
}
