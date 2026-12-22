#[path = "support/signals.rs"]
mod fixture;
use eda_engine::{
    Command, Engine, checks,
    signals::{Action, Tune, preview, timing::reports, tuning_targets},
};
use eda_model::{
    stack::native_um as u,
    timing::{Leg, Path, Plan, Profile},
    *,
};
use fixture::*;
fn routed(via: bool) -> ProjectState {
    let s = build(2, true);
    let mut b = bundle(&s);
    if via {
        b.exit = Some(Layer::Inner(1))
    }
    let mut plan = Plan::default();
    for (i, l) in b.lanes.iter().enumerate() {
        plan.paths.push(Path {
            name: format!("D{i}"),
            legs: vec![Leg {
                start: l.start,
                end: l.end,
            }],
            group: "data".into(),
            skew_um: Some(10),
            point_to_point: true,
            ..Default::default()
        })
    }
    let mut e = Engine::new(s);
    run(&mut e, Action::Route { bundle: b });
    run(&mut e, Action::Timing { plan });
    e.snapshot().clone()
}
fn tune(s: &ProjectState) -> Tune {
    Tune {
        track: s.pcb.tracks[0].id,
        segment: 2,
        added_um: 2001,
        lobes: 2,
        flat_um: 1500,
        paired: true,
        reverse: false,
        offset_um: 0,
    }
}
#[test]
fn timing_and_tuning() {
    let mut s = routed(false);
    let old = reports(&s);
    assert!(old.iter().all(|r| r.issues.is_empty()), "{old:?}");
    s.pcb.board.timing.paths[1].min_um = Some(42580);
    assert!(tuning_targets(&s, s.pcb.tracks[0].id).is_empty());
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_HIGH_SPEED")
    );
    let t = tune(&s);
    let mut e = Engine::new(s.clone());
    run(&mut e, Action::Tune { tune: t.clone() });
    let next = e.snapshot();
    assert!(checks::drc(next).is_empty(), "{:?}", checks::drc(next));
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("delay.edaproj");
    eda_format::project_io::save_all(&file, next).unwrap();
    let new = eda_format::project_io::load_project(&file).unwrap();
    assert_eq!(new.pcb, next.pcb);
    for (a, b) in old.iter().zip(reports(&new)) {
        assert!((b.path_mm - a.path_mm - 2.001).abs() < 0.00001, "{b:?}")
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    let solo = Tune {
        paired: false,
        reverse: true,
        ..t.clone()
    };
    let single = preview(&s, &Action::Tune { tune: solo }).unwrap();
    assert!(reports(&single)[0].mismatch_mm.unwrap() > 1.99);
    s.pcb.tracks[1].locked = true;
    assert!(preview(&s, &Action::Tune { tune: t }).is_err());
}
#[test]
fn via_delay_and_return() {
    let mut s = routed(true);
    let plan = &mut s.pcb.board.timing;
    let p = &mut plan.paths[0];
    p.profile = "50R".into();
    p.max_vias = Some(0);
    p.max_ps = Some(300);
    p.return_um = Some(100);
    plan.pins.insert(p.legs[0].start, 1000);
    for layer in [Layer::TopCopper, Layer::Inner(1)] {
        plan.profiles.push(Profile {
            name: "50R".into(),
            layer,
            fs_mm: Some(6000),
            width_um: Some(250),
            ohms: Some(50),
            reference: Some(Layer::Inner(2)),
            reference_net: Some(s.pcb.nets[1].id),
            gap_um: None,
        });
    }
    let r = &reports(&s)[0];
    assert_eq!(r.vias, 1);
    assert!(r.delay_ps.is_none());
    assert!(r.via_mm > 0.5 && r.via_mm < 0.6);
    for msg in ["reference copper", "return via", "budget", "propagation"] {
        assert!(r.issues.iter().any(|i| i.contains(msg)), "{r:?}")
    }
    s.pcb.board.timing.barrel_fs_mm = Some(7000);
    s.pcb.board.timing.package_fs_mm = Some(5000);
    let r = &reports(&s)[0];
    assert!((r.delay_ps.unwrap() - r.path_mm * 6. - r.via_mm * 7. - 5.).abs() < 1e-6);
}
#[test]
fn branch_loop_and_parallel() {
    let mut s = routed(false);
    let t = &s.pcb.tracks[0];
    let q = Point::new(u(25000), t.vertices[2].y);
    let stub = Track {
        id: Id::new_v4(),
        vertices: vec![q, Point::new(q.x, q.y + u(1200))],
        ..t.clone()
    };
    s.pcb.tracks.push(stub.clone());
    let r = &reports(&s)[1];
    assert!((r.routed_mm - r.path_mm - 1.2).abs() < 0.0001);
    assert!(r.issues.iter().any(|m| m.contains("Branch")));
    s.pcb.tracks.push(Track {
        id: Id::new_v4(),
        ..stub
    });
    assert!(reports(&s)[1].signal_mm.is_none());
    let mut s = routed(false);
    s.pcb.board.signals.pairs.clear();
    let p = &mut s.pcb.board.timing.paths[0];
    p.proximity_um = Some(450);
    p.parallel_um = Some(10000);
    let before = reports(&s)[0].parallel_mm;
    assert!(before > 30.);
    let net = reports(&s)[0].nets[0];
    for t in s.pcb.tracks.iter_mut().filter(|t| t.net_id != net) {
        let old = t.vertices.clone();
        t.vertices.clear();
        for w in old.windows(2) {
            t.vertices.push(w[0]);
            if w[0].y == w[1].y {
                t.vertices.push(Point::new((w[0].x + w[1].x) / 2, w[0].y));
            }
        }
        t.vertices.push(*old.last().unwrap());
    }
    assert!((reports(&s)[0].parallel_mm - before).abs() < 0.0001);
}
#[test]
fn import_path_limits() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    let tmp = tempfile::tempdir().unwrap();
    for p in std::fs::read_dir(root).unwrap() {
        let path = p.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, tmp.path().join(path.file_name().unwrap())).unwrap();
        }
    }
    let path = tmp.path().join("Dual.kicad_dru");
    let mut data = std::fs::read_to_string(&path).unwrap();
    data.push_str(r#"
(rule "VCC length" (condition "A.NetName == 'VCC'") (constraint length (min 10mm)(max 30mm))(constraint via_count (max 2)))
(rule "Other" (condition "A.NetName == 'VCC' && B.NetName == 'GND'")(constraint length (max 1mm)))"#);
    std::fs::write(path, data).unwrap();
    let (s, _) =
        eda_engine::kicad_project::convert_project(&tmp.path().join("Dual.kicad_pro")).unwrap();
    let paths = &s.pcb.board.timing.paths;
    assert_eq!(paths.len(), 1);
    assert_eq!(
        (paths[0].min_um, paths[0].max_um, paths[0].max_vias),
        (Some(10000), Some(30000), Some(2))
    );
}
#[test]
fn reference_plane_and_series() {
    let mut s = routed(false);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.drill = 0;
            p.layer_mask = 1;
        }
    }
    let net = s.pcb.tracks[0].net_id;
    s.pcb.board.stack[2].plane = Some(net);
    let plan = &mut s.pcb.board.timing;
    plan.paths[0].profile = "Outer".into();
    plan.profiles.push(Profile {
        name: "Outer".into(),
        layer: Layer::TopCopper,
        fs_mm: Some(6100),
        width_um: Some(250),
        ohms: Some(50),
        reference: Some(Layer::Inner(2)),
        reference_net: Some(net),
        gap_um: Some(350),
    });
    let r = &reports(&s)[0];
    assert!(r.issues.is_empty(), "{r:?}");
    assert!((r.delay_ps.unwrap() - r.signal_mm.unwrap() * 6.1).abs() < 1e-6);
    let mut plan = s.pcb.board.timing.clone();
    let l = plan.paths.pop().unwrap().legs[0].clone();
    let p = &mut plan.paths[0];
    p.group.clear();
    p.skew_um = None;
    p.legs.push(Leg {
        start: l.end,
        end: l.start,
    });
    let s = preview(&s, &Action::Timing { plan: plan.clone() }).unwrap();
    assert!((reports(&s)[0].path_mm - r.path_mm * 2.).abs() < 0.001);
    plan.paths[0].legs[1] = l;
    assert!(preview(&s, &Action::Timing { plan }).is_err());
}

#[test]
fn return_reference_detects_a_split_in_positive_copper() {
    use eda_model::pcb::{Polygon, Zone};
    let mut s = routed(false);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.drill = 0;
            p.layer_mask = 1;
        }
    }
    let net = s.pcb.tracks[0].net_id;
    s.pcb.board.stack[2].plane = Some(net);
    let plan = &mut s.pcb.board.timing;
    plan.paths[0].profile = "Outer".into();
    plan.profiles.push(Profile {
        name: "Outer".into(),
        layer: Layer::TopCopper,
        reference: Some(Layer::Inner(2)),
        reference_net: Some(net),
        width_um: None,
        gap_um: None,
        fs_mm: None,
        ohms: None,
    });
    assert!(reports(&s)[0].issues.is_empty());
    let mut same = Polygon::new(
        Layer::Inner(2),
        Zone::Pour(net),
        [(0, 0), (24, 0), (24, 30), (0, 30)]
            .map(|(x, y)| Point::new(u(1000 * x), u(1000 * y)))
            .to_vec(),
    );
    same.remove_dead = false;
    s.pcb.board.pours.polygons.push(same);
    assert!(reports(&s)[0].issues.is_empty());
    s.pcb.board.pours.polygons.push(Polygon::new(
        Layer::Inner(2),
        Zone::Cutout,
        [(23, 0), (25, 0), (25, 30), (23, 30)]
            .map(|(x, y)| Point::new(u(1000 * x), u(1000 * y)))
            .to_vec(),
    ));
    assert!(
        reports(&s)[0]
            .issues
            .iter()
            .any(|v| v.contains("reference copper"))
    );
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_HIGH_SPEED")
    );
}

#[test]
fn nearby_return_via_needs_real_contact() {
    use eda_model::pcb::{Polygon, Zone};
    let mut s = routed(true);
    let signal = s
        .pcb
        .tracks
        .iter()
        .find(|t| t.vertices.contains(&s.pcb.vias[0].position))
        .unwrap()
        .net_id;
    let net = s.pcb.nets.iter().find(|n| n.id != signal).unwrap().id;
    let mut v = s.pcb.vias[0].clone();
    v.id = Id::new_v4();
    v.net_id = net;
    v.layer_mask = 3;
    v.position.y += u(3000);
    let at = v.position;
    s.pcb.vias.push(v);
    s.pcb.board.stack[2].plane = Some(net);
    let plan = &mut s.pcb.board.timing;
    for p in &mut plan.paths {
        p.profile = "ref".into();
        p.return_um = Some(3200);
    }
    for layer in [Layer::TopCopper, Layer::Inner(1)] {
        plan.profiles.push(Profile {
            name: "ref".into(),
            layer,
            reference: Some(Layer::Inner(2)),
            reference_net: Some(net),
            width_um: None,
            gap_um: None,
            fs_mm: None,
            ohms: None,
        });
    }
    let missing = |s: &ProjectState| {
        reports(s)
            .iter()
            .filter(|r| r.issues.iter().any(|i| i.contains("return via")))
            .count()
    };
    let before = missing(&s);
    let gap = u(1200);
    s.pcb.board.pours.polygons.push(Polygon::new(
        Layer::Inner(2),
        Zone::Cutout,
        [(-gap, -gap), (gap, -gap), (gap, gap), (-gap, gap)]
            .map(|(x, y)| Point::new(at.x + x, at.y + y))
            .to_vec(),
    ));
    assert_eq!(missing(&s), before + 1);
}

#[test]
fn automatic_match_intersects_limits_and_requires_rates() {
    use eda_engine::signals::automatic_target;
    let mut s = routed(false);
    let id = s.pcb.tracks[0].id;
    assert!(automatic_target(&s, id, false).is_err());
    s.pcb.board.timing.paths[1].min_um = Some(42580);
    assert_eq!(automatic_target(&s, id, true).unwrap().added_um, 2001);
    assert!(
        automatic_target(&s, id, false).is_err(),
        "group skew alone blocks solo tuning"
    );
    for p in &mut s.pcb.board.timing.paths {
        p.skew_um = None;
    }
    s.pcb.board.signals.rules[0].skew_um = Some(10);
    assert!(
        automatic_target(&s, id, false).is_err(),
        "pair skew alone blocks solo tuning"
    );
    assert!(automatic_target(&s, id, true).is_ok());
    s.pcb.board.signals.rules[0].skew_um = None;
    s.pcb.board.timing.paths[0].max_um = Some(42000);
    assert!(automatic_target(&s, id, true).is_err());
    assert!(automatic_target(&s, id, false).is_ok());
    s.pcb.board.timing.paths[1].max_ps = Some(250);
    assert!(automatic_target(&s, id, false).is_err());
    s.pcb.board.timing.paths[1].profile = "fast".into();
    s.pcb.board.timing.profiles.push(Profile {
        name: "fast".into(),
        layer: Layer::TopCopper,
        fs_mm: Some(6000),
        width_um: None,
        ohms: None,
        reference: None,
        reference_net: None,
        gap_um: None,
    });
    assert!(automatic_target(&s, id, false).is_err());
    s.pcb.board.timing.paths[1].max_ps = Some(260);
    assert!(automatic_target(&s, id, false).is_ok());
    s.pcb.board.timing.paths[1].max_um = Some(42580);
    assert!(
        automatic_target(&s, id, false).is_err(),
        "rounding up exceeds the exact maximum"
    );
}

#[test]
fn manual_increment_keeps_pair_skew_finding_and_shorter_lane_target() {
    use eda_engine::signals::automatic_target;
    let mut s = routed(false);
    s.pcb.board.signals.rules[0].skew_um = Some(100);
    let mut t = tune(&s);
    t.reverse = true;
    t.paired = false;
    t.added_um = 2000;
    let next = preview(&s, &Action::Tune { tune: t.clone() }).unwrap();
    assert!(
        checks::drc(&next)
            .iter()
            .any(|f| f.rule_id == "DRC_DIFFERENTIAL_PAIR" && f.explanation.contains("skew"))
    );
    assert!(automatic_target(&next, t.track, false).is_err());
    let other = next.pcb.tracks[1].id;
    let goal = automatic_target(&next, other, false).unwrap();
    assert!((1999..=2001).contains(&goal.added_um));
    t.track = other;
    t.reverse = false;
    t.added_um = goal.added_um;
    let matched = preview(&next, &Action::Tune { tune: t }).unwrap();
    assert!(reports(&matched)[0].mismatch_mm.unwrap() < 0.002);
    assert!(checks::drc(&matched).is_empty());
}

#[test]
fn stale_membership_withholds_measurement_and_fails_group() {
    let mut s = routed(false);
    let start = s.pcb.board.timing.paths[0].legs[0].start;
    let mut duplicate = s.clone();
    duplicate
        .pcb
        .nets
        .iter_mut()
        .find(|n| !n.member_pad_ids.contains(&start))
        .unwrap()
        .member_pad_ids
        .push(start);
    let row = &reports(&duplicate)[0];
    assert!(row.signal_mm.is_none() && row.delay_ps.is_none());
    assert!(
        checks::drc(&duplicate)
            .iter()
            .any(|f| f.rule_id == "DRC_HIGH_SPEED")
    );
    for net in &mut s.pcb.nets {
        net.member_pad_ids.retain(|id| *id != start);
    }
    let rows = reports(&s);
    assert!(rows[0].signal_mm.is_none() && rows[0].delay_ps.is_none());
    assert!(rows[0].issues.iter().any(|i| i.contains("stale")));
    assert!(rows[1].issues.iter().any(|i| i.contains("incomplete")));
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_HIGH_SPEED")
    );
}

#[test]
fn paired_match_projects_each_layer_rate_before_accepting_delay_skew() {
    use eda_engine::signals::automatic_target;
    let mut s = routed(false);
    let t = tune(&s);
    let plan = &mut s.pcb.board.timing;
    for (i, p) in plan.paths.iter_mut().enumerate() {
        p.skew_um = None;
        p.skew_ps = Some(1);
        p.profile = format!("P{i}");
        p.min_um = Some(42580);
        plan.profiles.push(Profile {
            name: p.profile.clone(),
            layer: Layer::TopCopper,
            fs_mm: Some(6000 + i as u32 * 1000),
            width_um: None,
            ohms: None,
            reference: None,
            reference_net: None,
            gap_um: None,
        });
    }
    plan.pins.insert(plan.paths[0].legs[0].start, 2010);
    plan.package_fs_mm = Some(20189);
    assert!(reports(&s)[0].mismatch_ps.unwrap() < 0.0001);
    assert!(
        automatic_target(&s, t.track, true)
            .unwrap_err()
            .to_string()
            .contains("Projected group delay")
    );
    s.pcb.board.timing.paths[0].skew_ps = Some(3);
    assert!(automatic_target(&s, t.track, true).is_err());
    s.pcb.board.timing.paths[1].skew_ps = Some(3);
    let target = automatic_target(&s, t.track, true).unwrap();
    assert_eq!(target.added_um, 2001);
    let next = preview(
        &s,
        &Action::Tune {
            tune: Tune {
                added_um: target.added_um,
                ..t
            },
        },
    )
    .unwrap();
    let skew = reports(&next)[0].mismatch_ps.unwrap();
    assert!((2.0..2.01).contains(&skew));
    assert!(checks::drc(&next).is_empty());
}
