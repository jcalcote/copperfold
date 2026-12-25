#[path = "support/maze.rs"]
mod maze;
use eda_engine::{
    Command, Engine, checks,
    planning::{batch::*, ratsnest},
};
use eda_model::{Layer, Point, stack::native_um as u};
fn top() -> Request {
    Request {
        layers: vec![Layer::TopCopper],
        ..Default::default()
    }
}
#[test]
fn alternating_barriers() {
    let s = maze::build(2, false);
    let r = review(&s, &top(), || true, |_| {}).unwrap();
    assert_eq!(r.completed, 2, "{:?}", r.remaining);
    assert!(r.bends >= 6 && r.vias.is_empty());
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let cmd = r.command();
    e.execute(rev, cmd.clone()).unwrap();
    assert!(e.execute(rev, cmd).is_err());
    assert!(checks::drc(e.snapshot()).is_empty());
    assert_eq!(
        s.pcb.board.fixed_copper,
        e.snapshot().pcb.board.fixed_copper
    );
    assert!(ratsnest(e.snapshot()).is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Maze.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    assert_eq!(
        eda_format::project_io::load_project(&file).unwrap().pcb,
        e.snapshot().pcb
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(ratsnest(e.snapshot()), ratsnest(&s));
}
#[test]
fn layer_changes_and_via_budget() {
    let s = maze::via_board();
    let mut req = Request {
        layers: vec![Layer::TopCopper, Layer::BottomCopper],
        passes: 1,
        max_vias: 1,
        max_nodes: 5000,
        ..Default::default()
    };
    req.scope.nets = vec![s.pcb.nets[0].id];
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 0);
    req.max_vias = 2;
    req.max_nodes = 40000;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 1, "{:?}", r.remaining);
    assert_eq!(r.vias.len(), 2);
    assert!(r.vias.iter().all(|v| v.layer_mask == 3));
    let mut e = Engine::new(s);
    e.execute(e.revision(), r.command()).unwrap();
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .all(|f| f.rule_id == "DRC_UNROUTED")
    );
}
#[test]
fn partial_scope_retry_and_stop() {
    let mut s = maze::build(4, false);
    s.pcb.board.fixed_copper.clear();
    let n = s.pcb.nets[0].id;
    s.pcb
        .board
        .routing
        .planning
        .nets
        .entry(n)
        .or_default()
        .protect = true;
    let mut req = top();
    req.strategy = Strategy::Orthogonal;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!((r.requested, r.completed), (4, 3));
    assert_eq!(r.remaining[0].reason.as_deref(), Some("Protected"));
    let (net, a, b) = ratsnest(&s)
        .into_iter()
        .find(|(id, _, _)| *id != n)
        .unwrap();
    req.scope.area = vec![
        Point::new(u(1000), a.y - u(500)),
        Point::new(u(49000), a.y - u(500)),
        Point::new(u(49000), b.y + u(500)),
        Point::new(u(1000), b.y + u(500)),
    ];
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!((r.requested, r.completed), (1, 1));
    assert_eq!(r.tracks[0].net_id, net);
    req.scope.area.clear();
    req.max_nodes = 1;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.passes, 2);
    assert!(r.tracks.is_empty());
}

#[test]
fn priority_stop_and_zero_import_minimum() {
    let mut s = maze::build(4, false);
    s.pcb.board.fixed_copper.clear();
    let id = s.pcb.nets.last().unwrap().id;
    s.pcb
        .board
        .routing
        .planning
        .nets
        .entry(id)
        .or_default()
        .priority = 95;
    let stop = std::cell::Cell::new(false);
    let r = review(&s, &top(), || !stop.get(), |p| stop.set(p.done >= 1)).unwrap();
    assert!(r.stopped);
    assert_eq!((r.completed, r.remaining.len()), (1, 3));
    assert_eq!(r.proposals[0].net_id, id);
    assert!(s.pcb.tracks.is_empty());
    let rules = eda_model::RuleSettings {
        default_track_width: 0,
        maximum_track_width: Some(u(150)),
        ..Default::default()
    };
    assert_eq!(eda_engine::planning::route_width(&rules), u(150));
}
#[test]
fn retry_passes_improve_the_slalom() {
    let s = maze::build(6, false);
    let once = review(&s, &Request { passes: 1, ..top() }, || true, |_| {}).unwrap();
    let r = review(&s, &top(), || true, |_| {}).unwrap();
    assert_eq!(r.completed, 6, "{:?}", r.remaining);
    assert!(r.completed >= once.completed);
    assert_eq!(r.tracks.len(), 6);
    assert!(r.vias.is_empty());
    let mut bad = r;
    bad.proposals
        .last_mut()
        .unwrap()
        .replace
        .push(s.pcb.board.fixed_copper[0].id);
    let mut engine = Engine::new(s.clone());
    let rev = engine.revision();
    assert!(engine.execute(rev, bad.command()).is_err());
    assert_eq!(rev, engine.revision());
    assert_eq!(engine.snapshot().pcb, s.pcb);
}

fn global() -> Request {
    Request {
        strategy: Strategy::GloballyOptimizedMain,
        passes: 3,
        ..top()
    }
}
fn choke() -> eda_model::ProjectState {
    let mut s = maze::build(2, false);
    s.pcb.board.fixed_copper.clear();
    maze::wall(&mut s, Layer::TopCopper, 24500, 350, 14560);
    maze::wall(&mut s, Layer::TopCopper, 24500, 15440, 29650);
    let plan = &mut s.pcb.board.routing.planning.nets;
    plan.entry(s.pcb.nets[0].id).or_default().priority = 90;
    plan.entry(s.pcb.nets[1].id).or_default().allowed = vec![Layer::TopCopper];
    s
}

#[test]
fn selective_displacement_keeps_priority_and_opens_a_lane() {
    let s = choke();
    let mut req = global();
    req.layers.push(Layer::BottomCopper);
    req.max_vias = 0;
    req.passes = 1;
    let one = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(one.proposals[0].net_id, s.pcb.nets[0].id);
    assert_eq!(one.completed, 1, "{one:?}");
    req.passes = 3;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    let m = r.optimization.as_ref().unwrap();
    assert_eq!(r.completed, 2, "{m:?} {:?}", r.remaining);
    assert!(
        m.displaced > 0 && m.history_cells > 0 && m.recovered == 1,
        "{m:?}"
    );
    assert!(
        r.tracks
            .iter()
            .any(|t| t.net_id == s.pcb.nets[0].id && t.layer == Layer::BottomCopper)
    );
    let mut engine = Engine::new(s);
    engine.execute(engine.revision(), r.command()).unwrap();
    assert!(checks::drc(engine.snapshot()).is_empty());
}
#[test]
fn impossible_channel_rolls_back_and_stop_preserves_initial_route() {
    let s = choke();
    let req = Request {
        cleanup: false,
        ..global()
    };
    let r = review(&s, &req, || true, |_| {}).unwrap();
    let m = r.optimization.as_ref().unwrap();
    assert_eq!(r.completed, 1, "{m:?}");
    assert!(m.rollbacks > 0 && m.displaced == 0, "{m:?}");
    let stop = std::cell::Cell::new(false);
    let partial = review(&s, &req, || !stop.get(), |u| stop.set(u.pass > 1)).unwrap();
    assert!(partial.stopped);
    assert_eq!(partial.proposals, r.proposals);
    assert!(s.pcb.tracks.is_empty());
}
#[test]
fn global_density_sweep() {
    for n in [2, 3, 4, 6] {
        let s = maze::build(n, false);
        let r = review(&s, &global(), || true, |_| {}).unwrap();
        let stats = r.optimization.as_ref().unwrap();
        assert!(stats.sampled_cells > 0 && stats.bottlenecks > 0);
        assert_eq!(r.completed, n as usize, "{stats:?} {:?}", r.remaining);
        let mut engine = Engine::new(s);
        engine.execute(engine.revision(), r.command()).unwrap();
        assert!(checks::drc(engine.snapshot()).is_empty());
    }
}

#[test]
fn global_optimization_preserves_existing_generated_copper() {
    let mut s = maze::build(3, false);
    s.pcb.board.fixed_copper.clear();
    let mut req = global();
    req.scope.nets = vec![s.pcb.nets[0].id];
    let mut engine = Engine::new(s);
    let r = review(engine.snapshot(), &req, || true, |_| {}).unwrap();
    engine.execute(engine.revision(), r.command()).unwrap();
    let initial = engine.snapshot().pcb.tracks.clone();
    assert_eq!(initial.len(), 1);
    let r = review(engine.snapshot(), &global(), || true, |_| {}).unwrap();
    assert_eq!(r.completed, 2);
    engine.execute(engine.revision(), r.command()).unwrap();
    assert!(engine.snapshot().pcb.tracks.starts_with(&initial));
    assert!(checks::drc(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: engine.undo_tip().unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, initial);
}

#[test]
fn optimization_shortens_the_dense_bank_and_respects_cleanup_switch() {
    let s = maze::build(6, false);
    let plain = review(
        &s,
        &Request {
            cleanup: false,
            ..global()
        },
        || true,
        |_| {},
    )
    .unwrap();
    let polished = review(&s, &global(), || true, |_| {}).unwrap();
    assert_eq!(plain.optimization.unwrap().optimized, 0);
    assert_eq!((plain.completed, polished.completed), (6, 6));
    assert!(polished.optimization.unwrap().optimized > 0);
    assert!(polished.length_mm < plain.length_mm);
}

use maze::signals as high_speed;

#[test]
fn automatic_pairs_require_both_lanes_and_replay_as_one() {
    let s = high_speed::build(2, true);
    let mut req = global();
    req.scope.nets = vec![s.pcb.nets[0].id];
    let single = review(&s, &req, || true, |_| {}).unwrap();
    assert!(single.proposals.is_empty());
    req.scope.nets.clear();
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(
        (r.completed, r.pairs, r.tracks.len()),
        (2, 1, 2),
        "{:?}",
        r.remaining
    );
    let mut e = Engine::new(s);
    let mut bad = review(e.snapshot(), &req, || true, |_| {}).unwrap();
    bad.proposals.pop();
    assert!(e.execute(e.revision(), bad.command()).is_err());
    e.execute(e.revision(), r.command()).unwrap();
    assert!(checks::drc(e.snapshot()).is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(e.snapshot().pcb.tracks.is_empty());
}
#[test]
fn automatic_length_match_and_impedance() {
    use eda_model::timing::{Leg, Path, Profile};
    let mut s = high_speed::build(2, false);
    let lanes = high_speed::bundle(&s).lanes;
    let plan = &mut s.pcb.board.timing;
    for (i, l) in lanes.iter().enumerate() {
        plan.paths.push(Path {
            name: format!("D{i}"),
            legs: vec![Leg {
                start: l.start,
                end: l.end,
            }],
            profile: "fab".into(),
            group: "Data".into(),
            skew_um: Some(10),
            min_um: Some(if i == 0 {
                eda_model::Microns::whole(42000)
            } else {
                eda_model::Microns::whole(40000)
            }),
            max_um: Some(eda_model::Microns::whole(42100)),
            max_vias: Some(0),
            ..Default::default()
        });
    }
    plan.profiles.push(Profile {
        name: "fab".into(),
        layer: Layer::TopCopper,
        reference: None,
        reference_net: None,
        fs_mm: Some(6000),
        ohms: Some(50),
        width_um: Some(350),
        gap_um: None,
    });
    let r = review(&s, &global(), || true, |_| {}).unwrap();
    assert_eq!((r.completed, r.timed), (2, 2), "{:?}", r.remaining);
    assert!(r.tracks.iter().all(|t| t.width == u(350)));
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), r.command()).unwrap();
    for m in eda_engine::signals::timing::reports(e.snapshot()) {
        assert!(
            (m.signal_mm.unwrap() - 42.).abs() < 0.01 && m.issues.is_empty(),
            "{m:?}"
        );
    }
    // D0 needs 42 mm, but D1 cannot reach it within the 10 µm group limit.
    let mut impossible = s.clone();
    impossible.pcb.board.timing.paths[1].max_um = Some(eda_model::Microns::whole(41000));
    let rejected = review(&impossible, &global(), || true, |_| {}).unwrap();
    assert_eq!((rejected.completed, rejected.timed), (0, 0));
    assert!(rejected.proposals.is_empty());
    let p = &mut s.pcb.board.timing.profiles[0];
    p.reference = Some(Layer::BottomCopper);
    p.reference_net = Some(s.pcb.nets[1].id);
    assert_eq!(review(&s, &global(), || true, |_| {}).unwrap().completed, 0);
}
#[test]
fn power_limits_apply_to_each_attempt() {
    let s = maze::via_board();
    let net = s.pcb.nets[0].id;
    let mut req = global();
    req.scope.nets = vec![net];
    req.layers.push(Layer::BottomCopper);
    req.power = vec![Power {
        net,
        load_ma: 600,
        width_um: 450,
        rated_ma: 500,
        via_ma: 0,
        min_drill_um: 100,
    }];
    assert!(review(&s, &req, || true, |_| {}).is_err());
    req.power[0].rated_ma = 800;
    assert_eq!(review(&s, &req, || true, |_| {}).unwrap().completed, 0);
    req.power[0].via_ma = 700;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 1, "{:?}", r.remaining);
    assert_eq!(r.vias.len(), 2);
    assert!(r.tracks.iter().all(|t| t.width >= u(450)));
}

#[test]
fn custom_retries_and_analysis_are_revision_free() {
    let s = choke();
    let mut req = global();
    req.layers.push(Layer::BottomCopper);
    req.max_vias = 0;
    req.analysis_only = true;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.passes, 0);
    assert!(r.proposals.is_empty() && r.optimization.unwrap().sampled_cells > 0);
    req.analysis_only = false;
    req.retries.push(Retry {
        fallback_um: None,
        grid_um: 500,
        max_nodes: 25000,
        reverse: true,
        displace: false,
        via_miser: true,
    });
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!((r.passes, r.completed), (2, 1));
    req.retries.push(Retry {
        displace: true,
        reverse: false,
        max_nodes: 100000,
        ..req.retries[0].clone()
    });
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(
        (r.passes, r.completed),
        (3, 2),
        "{:?} {:?}",
        r.remaining,
        r.optimization
    );
    req.retries[0].grid_um = 0;
    assert!(review(&s, &req, || true, |_| {}).is_err());
}

#[test]
fn ball_grid_center_escape_on_two_four_and_six_layers() {
    use eda_engine::library::packages::Family;
    let mut spec = Family::Bga.preset();
    spec.rows = 3;
    spec.columns = 3;
    spec.pitch_um = 1500;
    for layers in [2, 4, 6] {
        let mut s = high_speed::grid(spec.clone(), false);
        s.pcb.board.stack = eda_model::stack::preset(layers);
        s.pcb.board.copper_layers = layers;
        let center = s
            .pcb
            .pads
            .iter()
            .find(|p| p.number == "B2")
            .unwrap()
            .net_id
            .unwrap();
        maze::wall(&mut s, Layer::TopCopper, 24500, 350, 29650);
        let mut req = global();
        req.scope.nets = vec![center];
        req.layers.push(if layers == 2 {
            Layer::BottomCopper
        } else {
            Layer::Inner(layers - 2)
        });
        req.grid_um = 500;
        req.max_nodes = 50000;
        let r = review(&s, &req, || true, |_| {}).unwrap();
        assert_eq!(
            (r.completed, r.vias.len()),
            (1, 2),
            "{layers} {:?}",
            r.remaining
        );
        assert!(r.tracks.iter().any(|t| t.layer == req.layers[1]));
        let mut e = Engine::new(s);
        e.execute(e.revision(), r.command()).unwrap();
        assert!(
            checks::drc(e.snapshot())
                .iter()
                .all(|f| f.rule_id == "DRC_UNROUTED")
        );
    }
}

#[test]
fn explicit_retry_width_only_for_missing_rules() {
    let mut s = maze::via_board();
    s.pcb.board.fixed_copper.clear();
    let footprint = s.pcb.components[0].footprint_id;
    let f = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == footprint)
        .unwrap();
    for (i, p) in f.pads.iter_mut().enumerate() {
        p.width = u(200);
        p.height = u(200);
        p.position = Point::new(0, if i == 0 { -u(200) } else { u(200) });
    }
    s.pcb.board.pours.imported_rules = Some(eda_model::pcb::BoardRules {
        minima: None,
        internal: Default::default(),
        clearance: u(200),
        edge: u(250),
        hole: u(250),
        min_track: 0,
    });
    let mut req = global();
    req.scope.nets = vec![s.pcb.nets[0].id];
    assert_eq!(review(&s, &req, || true, |_| {}).unwrap().completed, 0);
    let analysis = review(
        &s,
        &Request {
            analysis_only: true,
            ..req.clone()
        },
        || true,
        |_| {},
    )
    .unwrap();
    assert!(
        analysis.remaining[0]
            .nearby
            .iter()
            .any(|label| label.contains("nominal 250") && label.contains("175.")),
        "{:?}",
        analysis.remaining
    );
    req.retries = vec![Retry {
        grid_um: 500,
        max_nodes: 8000,
        reverse: false,
        displace: false,
        via_miser: false,
        fallback_um: Some(180),
    }];
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 1, "{:?}", r.remaining);
    assert_eq!(r.tracks[0].width, u(180));
    s.pcb.board.pours.imported_rules.as_mut().unwrap().min_track = u(250);
    assert_eq!(review(&s, &req, || true, |_| {}).unwrap().completed, 0);
}

fn layout(s: &eda_model::ProjectState) -> Request {
    Request {
        placement: Some(Intent {
            groups: vec![vec![s.pcb.components[0].id]],
            ..Default::default()
        }),
        propagate: true,
        ..global()
    }
}
#[test]
fn reviewed_placement_is_atomic_and_round_trips() {
    let s = maze::signals::build(6, false);
    let req = layout(&s);
    let report = review(&s, &req, || true, |_| {}).unwrap();
    let comparison = report.placement.as_ref().unwrap();
    assert_eq!(comparison.moves.len(), 1);
    assert_eq!(comparison.selected, 1);
    assert_eq!(report.completed, 6);
    assert!(report.length_mm < comparison.trials[0].length_mm - 5.9);
    let mut engine = Engine::new(s.clone());
    let rev = engine.revision();
    engine.execute(rev, report.command()).unwrap();
    assert!(engine.execute(rev, report.command()).is_err());
    assert!(ratsnest(engine.snapshot()).is_empty());
    assert!(checks::drc(engine.snapshot()).is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Placement.edaproj");
    eda_format::project_io::save_all(&file, engine.snapshot()).unwrap();
    let saved = eda_format::project_io::load_project(&file).unwrap();
    assert_eq!(saved.pcb, engine.snapshot().pcb);
    let again = review(&saved, &req, || true, |_| {}).unwrap();
    assert_eq!(again.placement.unwrap().fixed.len(), 1);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: engine.undo_tip().unwrap(),
            },
        )
        .unwrap();
    let mut restored = engine.snapshot().pcb.clone();
    assert!(restored.revision > s.pcb.revision);
    restored.revision = s.pcb.revision;
    assert_eq!(restored, s.pcb);
}
#[test]
fn placement_rotation_reduces_crossings_and_respects_locks() {
    let mut s = maze::signals::build(4, false);
    s.pcb.components[0].rotation = 180.into();
    let mut req = layout(&s);
    req.analysis_only = true;
    req.placement.as_mut().unwrap().rotate = true;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert!(r.proposals.is_empty());
    let c = r.placement.as_ref().unwrap();
    assert!(c.trials[0].estimate.crossings > 0);
    assert_eq!(c.trials[c.selected].estimate.crossings, 0);
    let mut engine = Engine::new(s.clone());
    engine.execute(engine.revision(), r.command()).unwrap();
    assert!(engine.snapshot().pcb.tracks.is_empty());
    let id = s.pcb.components[0].id;
    s.pcb.board.placement.locked.push(id);
    let mut engine = Engine::new(s.clone());
    assert!(engine.execute(engine.revision(), r.command()).is_err());
    assert_eq!(engine.snapshot().pcb, s.pcb);
    let c = review(&s, &req, || true, |_| {})
        .unwrap()
        .placement
        .unwrap();
    assert!(c.moves.is_empty());
    assert_eq!(c.fixed.len(), 1);
}
#[test]
fn placement_constraints_and_scope_fail_closed() {
    let mut s = maze::signals::build(2, false);
    let [a, b] = [s.pcb.components[0].id, s.pcb.components[1].id];
    let mut req = layout(&s);
    req.analysis_only = true;
    let intent = req.placement.as_mut().unwrap();
    intent.proximity = vec![(a, b, 39000)];
    assert!(review(&s, &req, || true, |_| {}).is_err());
    req.placement.as_mut().unwrap().proximity[0].2 = 41000;
    req.placement.as_mut().unwrap().groups = vec![vec![a, b]];
    s.pcb.board.placement.locked.push(b);
    let r = review(&s, &req, || true, |_| {})
        .unwrap()
        .placement
        .unwrap();
    assert_eq!(r.fixed.len(), 2);
    req.placement.as_mut().unwrap().groups.push(vec![a]);
    assert!(review(&s, &req, || true, |_| {}).is_err());
    req.placement.as_mut().unwrap().groups = vec![vec![a]];
    req.scope.nets.push(s.pcb.nets[0].id);
    assert!(review(&s, &req, || true, |_| {}).is_err());
    req.scope.nets.clear();
    s.pcb
        .board
        .placement
        .rooms
        .push(eda_model::placement::Room {
            locked: false,
            members_locked: false,
            placement_only: false,
            name: "Keep".into(),
            members: vec![a],
            exclude_others: false,
            max_height_um: 0,
            outline: eda_engine::placement::enclose(&s, &[a], 250),
        });
    let r = review(&s, &req, || true, |_| {})
        .unwrap()
        .placement
        .unwrap();
    assert!(r.moves.is_empty());
    assert_eq!(r.rejected, 8);
}
#[test]
fn propagation_reserves_congested_cells_and_rescans_nearby_escapes() {
    let mut s = maze::build(4, false);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.position.y = p.position.y * 4 / 5;
        }
    }
    let req = Request {
        propagate: true,
        ..global()
    };
    let r = review(&s, &req, || true, |_| {}).unwrap();
    let metrics = r.optimization.unwrap();
    assert!(metrics.reserved > 0 && metrics.rescanned > 0, "{metrics:?}");
}

#[test]
fn impossible_barrier_keeps_original_after_refinement() {
    let s = maze::build(2, true);
    let req = Request {
        passes: 1,
        max_nodes: 100,
        max_vias: 0,
        ..layout(&s)
    };
    let r = review(&s, &req, || true, |_| {}).unwrap();
    let c = r.placement.unwrap();
    assert_eq!(c.trials.len(), 3);
    assert_eq!(c.selected, 0);
    assert!(c.moves.is_empty());
    assert_eq!(r.completed, 0);
}
#[test]
fn partial_group_recovery_keeps_the_legal_move() {
    let mut s = maze::signals::build(2, false);
    let left = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J1")
        .unwrap()
        .id;
    let right = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J2")
        .unwrap()
        .id;
    maze::wall(&mut s, Layer::TopCopper, 6100, 10000, 20000);
    let mut req = layout(&s);
    req.placement.as_mut().unwrap().groups = vec![vec![left], vec![right]];
    req.analysis_only = true;
    let report = review(&s, &req, || true, |_| {}).unwrap();
    let c = report.placement.as_ref().unwrap();
    assert!(c.rejected > 0);
    assert_eq!(c.moves.len(), 1);
    assert_eq!(c.moves[0].id, right);
    let mut engine = Engine::new(s);
    engine.execute(engine.revision(), report.command()).unwrap();
    assert!(engine.snapshot().pcb.tracks.is_empty());
}

#[test]
fn batch_rejects_altered_legal_routes_and_rendered_copper() {
    let s = high_speed::build(2, false);
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let mut r = review(&s, &top(), || true, |_| {}).unwrap();
    let good = r.command();
    // Reversing a free straight route is legal, but was not reviewed.
    r.proposals[0].legs[0].vertices.reverse();
    assert!(e.execute(rev, r.command()).is_err());
    r.proposals[0].legs[0].vertices.reverse();
    r.tracks[0].width += 1;
    assert!(e.execute(rev, r.command()).is_err());
    // Independently test transport corruption after the review.
    let mut encoded = serde_json::to_value(&good).unwrap();
    let mut trimmed = encoded.clone();
    for key in ["tracks", "proposals"] {
        trimmed["args"]["review"][key].as_array_mut().unwrap().pop();
    }
    assert!(
        e.execute(rev, serde_json::from_value(trimmed).unwrap())
            .is_err()
    );
    encoded["args"]["review"]["tracks"][0]["width"] = 1.into();
    assert!(
        e.execute(rev, serde_json::from_value(encoded).unwrap())
            .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    assert_eq!(e.revision(), rev);
    assert!(e.undo_tip().is_none());
    e.execute(rev, good.clone()).unwrap();
    assert!(e.execute(e.revision(), good).is_err());
}

#[test]
fn batch_class_union_is_bounded_and_specific_scopes_fail_closed() {
    use eda_model::routing::NetClass;
    let mut s = high_speed::build(3, false);
    for (i, name) in ["A", "B"].into_iter().enumerate() {
        s.pcb.board.routing.classes.push(NetClass {
            name: name.into(),
            nets: vec![s.pcb.nets[i].id],
        });
    }
    let mut req = top();
    req.scope.classes = vec!["A".into(), "B".into()];
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!((r.requested, r.completed), (2, 2));
    req.scope.classes.push("Removed".into());
    assert!(review(&s, &req, || true, |_| {}).is_err());
    req.scope.classes.clear();
    req.scope.between = true;
    assert!(review(&s, &req, || true, |_| {}).is_err());
    req.scope.between = false;
    req.scope.connection = Some([eda_model::Id::nil(); 2]);
    assert!(review(&s, &req, || true, |_| {}).is_err());
}

#[test]
fn strict_global_with_polish_and_off_grid_tails() {
    let mut s = maze::build(2, false);
    s.pcb.components[1].position.y += u(83);
    let mut req = global();
    req.strict_orthogonal = true;
    req.via_miser = true;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert!(r.completed > 0);
    assert!(r.tracks.iter().all(|t| {
        t.vertices
            .windows(2)
            .all(|w| w[0].x == w[1].x || w[0].y == w[1].y)
    }));
    let retry = Retry {
        grid_um: 250,
        max_nodes: 500,
        reverse: false,
        displace: true,
        via_miser: false,
        fallback_um: None,
    };
    req.retries = vec![retry.clone(); 7];
    req.validate_strategy().unwrap();
    req.retries.push(retry);
    assert!(req.validate_strategy().is_err());
    req.retries.pop();
    req.strategy = Strategy::ViaMiser;
    assert!(req.validate_strategy().is_err());
}

#[test]
fn batch_existing_vias_consume_board_limit_independently_of_search_budget() {
    use eda_model::timing::{Leg, Path};
    let mut s = maze::via_board();
    let lane = &high_speed::bundle(&s).lanes[0];
    let net = s.pcb.nets[0].id;
    let mut req = Request {
        passes: 1,
        max_nodes: 50000,
        ..Default::default()
    };
    req.scope.nets.push(net);
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.vias.len(), 2);
    let mut via = r.vias[0].clone();
    via.position = Point::new(u(5000), u(5000));
    s.pcb.vias.push(via);
    s.pcb.board.timing.paths.push(Path {
        name: "limited".into(),
        legs: vec![Leg {
            start: lane.start,
            end: lane.end,
        }],
        max_vias: Some(2),
        ..Default::default()
    });
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert!(r.vias.len() <= 1);
}

#[test]
fn displacement_chain_accepts_eight_and_rolls_back_ninth() {
    use eda_model::{
        Id, Net,
        primitive::{Face, Primitive},
    };
    for count in [8, 9] {
        let mut s = eda_engine::fixture::empty_project("Crossing lanes");
        for i in 0..count {
            let id = Id::new_v4();
            let mut net = Net {
                id,
                name: format!("L{i}"),
                member_pad_ids: vec![],
                color: None,
                preserve_loops: false,
            };
            let plan = s.pcb.board.routing.planning.nets.entry(id).or_default();
            let ends = if i == 0 {
                plan.allowed = vec![Layer::TopCopper];
                [(25000, 2000), (25000, 28000)]
            } else {
                plan.priority = 50;
                [(1000, 3000 + 2500 * i), (49000, 3000 + 2500 * i)]
            };
            for (x, y) in ends {
                let pad = Id::new_v4();
                s.pcb.board.primitives.push(Primitive {
                    id: pad,
                    points: vec![Point::new(u(x), u(y))],
                    net_id: Some(id),
                    width: u(1100),
                    height: u(1100),
                    face: Face::Multi,
                    drill: u(500),
                    ..Default::default()
                });
                net.member_pad_ids.push(pad);
            }
            s.pcb.nets.push(net);
        }
        let req = Request {
            max_vias: 0,
            passes: 2,
            cleanup: false,
            layers: vec![Layer::TopCopper, Layer::BottomCopper],
            ..global()
        };
        let r = review(&s, &req, || true, |_| {}).unwrap();
        let m = r.optimization.as_ref().unwrap();
        assert_eq!(r.completed, 8, "{m:?} {:?}", r.remaining);
        if count == 8 {
            assert_eq!((m.displaced, m.recovered), (7, 1), "{m:?}");
        } else {
            assert_eq!((m.displaced, m.rollbacks), (0, 1), "{m:?}");
            assert!(r.tracks.iter().all(|t| t.layer == Layer::TopCopper));
        }
    }
}

#[test]
fn batch_reference_void_only_clipping_track_edge_is_reported() {
    use eda_model::{
        pcb::{Polygon, Zone},
        timing::{Leg, Path, Profile},
    };
    let mut s = high_speed::build(2, false);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.layer_mask = 1;
            p.drill = 0;
        }
    }
    let lane = &high_speed::bundle(&s).lanes[0];
    let net = s.pcb.nets[1].id;
    s.pcb.board.stack[2].plane = Some(net);
    s.pcb.board.timing.paths.push(Path {
        name: "clock".into(),
        profile: "outer".into(),
        legs: vec![Leg {
            start: lane.start,
            end: lane.end,
        }],
        ..Default::default()
    });
    s.pcb.board.timing.profiles.push(Profile {
        name: "outer".into(),
        layer: Layer::TopCopper,
        reference: Some(Layer::Inner(2)),
        reference_net: Some(net),
        width_um: Some(300),
        gap_um: None,
        fs_mm: None,
        ohms: None,
    });
    let mut req = top();
    req.scope.nets.push(s.pcb.nets[0].id);
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 1, "{:?}", r.remaining);
    let y = r.tracks[0].vertices[0].y;
    let mut engine = Engine::new(s);
    engine.execute(engine.revision(), r.command()).unwrap();
    let mut board = engine.snapshot().clone();
    assert!(
        eda_engine::signals::timing::reports(&board)[0]
            .issues
            .is_empty()
    );
    board.pcb.board.pours.polygons.push(Polygon::new(
        Layer::Inner(2),
        Zone::Cutout,
        [(24000, 100), (26000, 100), (26000, 600), (24000, 600)]
            .map(|(x, dy)| Point::new(u(x), y + u(dy)))
            .to_vec(),
    ));
    assert!(
        eda_engine::signals::timing::reports(&board)[0]
            .issues
            .iter()
            .any(|i| i.contains("reference copper"))
    );
}

#[test]
fn component_scope_follows_partial_stubs_on_selected_pads() {
    use eda_engine::planning::Graph;
    let mut s = high_speed::build(2, false);
    let mut req = top();
    let mut stub = review(&s, &req, || true, |_| {}).unwrap().tracks.remove(0);
    let net = s.pcb.nets.iter().find(|n| n.id == stub.net_id).unwrap();
    let graph = Graph::build(&s, net);
    let pad = graph
        .terminals
        .iter()
        .find(|t| t.position == stub.vertices[0])
        .unwrap();
    let owner = s
        .pcb
        .pads
        .iter()
        .find(|p| p.id == pad.id)
        .unwrap()
        .component_id;
    stub.vertices[1].x = u(18000);
    s.pcb.tracks.push(stub);
    req.scope.components.push(owner);
    for between in [false, true] {
        if between {
            req.scope.between = true;
            req.scope.components = s.pcb.components.iter().map(|c| c.id).collect();
        }
        let r = review(&s, &req, || true, |_| {}).unwrap();
        assert_eq!((r.requested, r.completed), (2, 2));
    }
}

#[test]
fn staged_progress_counts_the_entire_validated_group() {
    use eda_model::timing::{Leg, Path};
    for pair in [true, false] {
        let mut s = high_speed::build(2, pair);
        if !pair {
            for (i, lane) in high_speed::bundle(&s).lanes.iter().enumerate() {
                s.pcb.board.timing.paths.push(Path {
                    name: format!("D{i}"),
                    legs: vec![Leg {
                        start: lane.start,
                        end: lane.end,
                    }],
                    min_um: Some(eda_model::Microns::whole(42000)),
                    max_um: Some(eda_model::Microns::whole(42100)),
                    group: "test".into(),
                    skew_um: Some(10),
                    ..Default::default()
                });
            }
        }
        for req in [top(), global()] {
            let mut updates = vec![];
            let r = review(&s, &req, || true, |v| updates.push(v)).unwrap();
            assert_eq!(r.completed, 2);
            assert_eq!(updates.last().unwrap().completed, 2);
            assert!(updates.iter().all(|v| v.completed != 1));
            assert!(
                s.pcb
                    .nets
                    .iter()
                    .all(|n| updates.iter().any(|v| v.net.contains(&n.name)))
            );
        }
    }
}
