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
    s.pcb.board.timing.paths[1].min_um = Some(eda_model::Microns::whole(42580));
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
        (
            Some(eda_model::Microns::whole(10000)),
            Some(eda_model::Microns::whole(30000)),
            Some(2)
        )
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
    s.pcb.board.timing.paths[1].min_um = Some(eda_model::Microns::whole(42580));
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
    s.pcb.board.timing.paths[0].max_um = Some(eda_model::Microns::whole(42000));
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
    s.pcb.board.timing.paths[1].max_um = Some(eda_model::Microns::whole(42580));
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
        p.min_um = Some(eda_model::Microns::whole(42580));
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

#[test]
fn parallel_exposure_unions_offsets_and_separates_opponents_and_series_legs() {
    use eda_engine::signals::timing::ParallelStatus;
    let mut s = build(4, true);
    let pairs = std::mem::take(&mut s.pcb.board.signals.pairs);
    let [a, b] = pairs[0].nets();
    let [c, d] = pairs[1].nets();
    let lands = eda_engine::geometry::lands(&s);
    let mut legs = Vec::new();
    let mut starts = Vec::new();
    for net in [a, b] {
        let mut points: Vec<_> = lands
            .iter()
            .filter(|l| l.net_id == Some(net))
            .map(|l| (l.shape.center(), l.object_id))
            .collect();
        points.sort_by_key(|(p, _)| p.x);
        let start = points[0].0;
        starts.push(start);
        legs.push(Leg {
            start: points[0].1,
            end: points[1].1,
        });
        s.pcb.tracks.push(Track {
            width_nm: None,
            id: Id::new_v4(),
            net_id: net,
            layer: Layer::TopCopper,
            locked: false,
            width: u(250),
            vertices: vec![start, Point::new(start.x + u(5000), start.y), points[1].0],
        });
    }
    let offset = u(500) + u(250);
    let run = |net_id, lane: usize, from, to, dy| {
        let p = starts[lane];
        Track {
            width_nm: None,
            id: Id::new_v4(),
            net_id,
            layer: Layer::TopCopper,
            locked: false,
            width: u(250),
            vertices: [from, to]
                .map(|x| Point::new(p.x + u(x), p.y + dy))
                .to_vec(),
        }
    };
    s.pcb.board.timing.paths.push(Path {
        name: "series".into(),
        legs: vec![legs[0].clone()],
        ..Default::default()
    });
    let result = |s: &ProjectState| reports(s).remove(0);
    assert_eq!(result(&s).parallel_status, ParallelStatus::Disabled);
    let path = &mut s.pcb.board.timing.paths[0];
    path.parallel_um = Some(10000);
    path.proximity_um = Some(500);
    let mut skew = run(d, 0, 0, 30000, offset);
    skew.vertices[1].y += 1;
    let mut lower = run(d, 0, 0, 30000, offset);
    lower.layer = Layer::BottomCopper;
    // Translate an identical interval for a true tie. Rounding endpoints
    // separately at 10 and 16 mm would make this run one native unit longer.
    let mut equal = run(d, 0, 2000, 8000, offset);
    for p in &mut equal.vertices {
        p.x += u(8000);
    }
    s.pcb.tracks.extend([
        run(c, 0, 2000, 8000, offset),
        run(c, 0, 8000, 4000, -offset),
        equal,
        run(d, 0, 18000, 30000, offset + 1),
        skew,
        lower,
    ]);
    let r = result(&s);
    assert!(
        (r.parallel_mm - 6.).abs() < 0.00001 && r.issues.is_empty(),
        "{r:?}"
    );
    assert_eq!(r.parallel_opposing_net, Some(c.min(d)));
    s.pcb.tracks[4].net_id = c;
    let r = result(&s);
    assert!(
        (r.parallel_mm - 12.).abs() < 0.00001 && r.issues.len() == 1,
        "{r:?}"
    );
    assert_eq!(
        (r.parallel_measured_net, r.parallel_opposing_net),
        (Some(a), Some(c))
    );
    for track in &mut s.pcb.tracks {
        track.vertices.reverse();
    }
    s.pcb.tracks.reverse();
    let leg = &mut s.pcb.board.timing.paths[0].legs[0];
    std::mem::swap(&mut leg.start, &mut leg.end);
    assert!((result(&s).parallel_mm - 12.).abs() < 0.00001);
    s.pcb.board.timing.paths[0].parallel_um = Some(12000);
    assert!(result(&s).issues.is_empty());
    s.pcb.board.signals.pairs.push(pairs[1].clone());
    assert_eq!(result(&s).parallel_status, ParallelStatus::Measured);
    assert_eq!(result(&s).parallel_mm, 0.);
    s.pcb.board.signals.pairs = vec![pairs[0].clone()];
    assert_eq!(result(&s).parallel_status, ParallelStatus::PairExcluded);
    s.pcb.board.signals.pairs.clear();
    s.pcb.tracks.retain(|t| [a, b].contains(&t.net_id));
    s.pcb
        .tracks
        .extend([run(c, 0, 1000, 7000, offset), run(c, 1, 1000, 7000, offset)]);
    let p = &mut s.pcb.board.timing.paths[0];
    p.parallel_um = Some(10000);
    p.legs.push(legs[1].clone());
    let r = result(&s);
    assert!(
        (r.parallel_mm - 6.).abs() < 0.00001 && r.issues.is_empty(),
        "{r:?}"
    );
    assert_eq!(r.parallel_measured_net, Some(a.min(b)));
    s.pcb.tracks.retain(|t| t.net_id != b);
    let r = result(&s);
    assert_eq!(r.parallel_status, ParallelStatus::Unavailable);
    assert!(r.parallel_measured_net.is_none() && r.parallel_mm == 0.);
}

#[test]
fn usb_exposure_recomputes_after_pair_eco_and_undo() {
    let s = build(2, true);
    let mut b = bundle(&s);
    b.offset_um = 1500;
    let mut plan = Plan::default();
    for lane in &b.lanes {
        plan.paths.push(Path {
            name: format!("USB{}", plan.paths.len()),
            legs: vec![Leg {
                start: lane.start,
                end: lane.end,
            }],
            parallel_um: Some(37000),
            proximity_um: Some(500),
            ..Default::default()
        });
    }
    let sheet = s.schematic.sheets[0].id;
    let mut e = Engine::new(s);
    run(&mut e, Action::Route { bundle: b });
    run(&mut e, Action::Timing { plan });
    let count = |s: &ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_HIGH_SPEED")
            .count()
    };
    assert_eq!(count(e.snapshot()), 0);
    run(
        &mut e,
        Action::Directives {
            sheet,
            pairs: vec![],
        },
    );
    assert_eq!(count(e.snapshot()), 0);
    update(&mut e);
    assert_eq!(count(e.snapshot()), 2);
    for row in reports(e.snapshot()) {
        assert!((row.parallel_mm - 37.749).abs() < 0.001, "{row:?}");
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(count(e.snapshot()), 0);
}

#[test]
fn persistent_tuning_unions_revise_explode_and_restore() {
    use eda_model::tuning::{Profile as Geometry, Shape, Style};
    let s = routed(false);
    for shape in [Shape::Accordion, Shape::Trombone, Shape::Sawtooth] {
        for style in [Style::MiteredLines, Style::MiteredArcs, Style::Rounded] {
            let target_um = if shape == Shape::Trombone {
                16000
            } else {
                2000
            };
            let profile = Geometry {
                shape,
                style,
                target_um,
                lobes: if shape == Shape::Trombone { 1 } else { 2 },
                ..Default::default()
            };
            let spec = Action::PlacePattern {
                tune: tune(&s),
                profile,
            };
            let next = preview(&s, &spec).unwrap_or_else(|e| panic!("{shape:?}, {style:?} {e}"));
            let g = &next.pcb.board.patterns[0];
            assert_eq!(g.lanes.len(), 2);
            assert!(next.pcb.valid_patterns());
            for (a, b) in reports(&s).iter().zip(reports(&next)) {
                assert!(
                    (b.path_mm - a.path_mm - target_um as f64 / 1000.).abs() < 0.0001,
                    "{shape:?} {style:?} {b:?}"
                );
            }
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join("pattern.cfproj");
            eda_format::project_io::save_all(&file, &next).unwrap();
            let restored = eda_format::project_io::load_project(&file).unwrap();
            assert_eq!(restored.pcb, next.pcb);
            let mut updated = g.profile.clone();
            updated.offset_um += 200;
            let revised = preview(
                &restored,
                &Action::RevisePattern {
                    id: g.id,
                    profile: updated,
                    layer: None,
                },
            )
            .unwrap();
            assert_ne!(revised.pcb.tracks, next.pcb.tracks);
            let free = preview(&revised, &Action::ExplodePattern { id: g.id }).unwrap();
            assert!(free.pcb.board.patterns.is_empty());
            assert_eq!(free.pcb.tracks, revised.pcb.tracks);
            let removed = preview(&revised, &Action::RemovePattern { id: g.id }).unwrap();
            assert_eq!(removed.pcb.tracks, s.pcb.tracks);
            let mut stale = next.clone();
            stale.pcb.tracks[0].vertices[0].x += 1;
            assert!(preview(&stale, &Action::RemovePattern { id: g.id }).is_err());
            assert!(eda_format::project_io::save_all(&file, &stale).is_err());
        }
    }
}

#[test]
fn follow_up_single_on_pair_tail_survives_removal() {
    use eda_model::tuning::Profile as Geometry;
    let s = routed(false);
    let p = preview(
        &s,
        &Action::PlacePattern {
            tune: tune(&s),
            profile: Geometry::default(),
        },
    )
    .unwrap();
    let mut t = tune(&s);
    t.paired = false;
    let mut answer = None;
    for reverse in [false, true] {
        let profile = Geometry {
            reverse,
            ..Default::default()
        };
        match preview(
            &p,
            &Action::PlacePattern {
                tune: t.clone(),
                profile,
            },
        ) {
            Ok(next) => {
                answer = Some(next);
                break;
            }
            Err(e) => eprintln!("{e}"),
        }
    }
    let next = answer.expect("free lead");
    assert_eq!(next.pcb.board.patterns.len(), 2);
    assert!(next.pcb.valid_patterns());
    let old = reports(&s);
    let after = reports(&next);
    let delta = after[0].path_mm + after[1].path_mm - old[0].path_mm - old[1].path_mm;
    assert!((delta - 6.).abs() < 0.0001, "{after:?}");
    let removed = preview(
        &next,
        &Action::RemovePattern {
            id: p.pcb.board.patterns[0].id,
        },
    )
    .unwrap();
    assert_eq!(removed.pcb.board.patterns.len(), 1);
    assert!(removed.pcb.valid_patterns());
}

#[test]
fn pattern_absolute_target_clip_and_reference_recheck() {
    use eda_model::tuning::{Goal, Profile as Geometry};
    let mut s = routed(false);
    let initial = reports(&s)[0].signal_mm.unwrap();
    let manual = Geometry {
        goal: Goal::Manual,
        target_um: ((initial + 1.) * 1000.).round() as u32,
        ..Default::default()
    };
    let place = |s: &ProjectState, p: Geometry| {
        preview(
            s,
            &Action::PlacePattern {
                tune: tune(s),
                profile: p,
            },
        )
    };
    let next = place(&s, manual.clone()).unwrap();
    for row in reports(&next) {
        assert!((row.signal_mm.unwrap() - manual.target_um as f64 / 1000.).abs() < 0.00001);
    }
    assert!(
        place(
            &s,
            Geometry {
                clip: false,
                ..manual.clone()
            }
        )
        .is_err()
    );
    s.pcb.board.timing.paths[0].max_um = Some(Microns::whole(manual.target_um - 1));
    assert!(place(&s, manual.clone()).is_err());
    s.pcb.board.timing.paths[0].max_um = None;
    s.pcb.board.timing.paths[1].min_ps = Some(1);
    assert!(place(&s, manual).is_err());
    s.pcb.board.timing.paths[1].min_ps = None;
    let reference = s.pcb.tracks[0].net_id;
    let mut t = tune(&s);
    t.paired = false;
    t.reverse = true;
    let next = preview(&s, &Action::Tune { tune: t.clone() }).unwrap();
    t.track = s.pcb.tracks[1].id;
    let matched = preview(
        &next,
        &Action::PlacePattern {
            tune: t,
            profile: Geometry {
                goal: Goal::FromNet,
                reference: Some(reference),
                ..Default::default()
            },
        },
    )
    .unwrap();
    assert!(reports(&matched)[0].mismatch_mm.unwrap() < 0.00001);
}

#[test]
fn switchbacks_centered_teeth_and_rule_choice() {
    use eda_engine::signals::pattern::rule_rows;
    use eda_model::tuning::{Goal, Profile as Geometry, Shape, Style};
    let mut s = routed(false);
    let pick = tune(&s);
    let place = |s: &ProjectState, profile| {
        preview(
            s,
            &Action::PlacePattern {
                tune: pick.clone(),
                profile,
            },
        )
    };
    let t = Geometry {
        shape: Shape::Trombone,
        lobes: 1,
        single_side: false,
        ..Default::default()
    };
    let err = place(&s, t.clone()).unwrap_err();
    assert!(err.to_string().contains("at least"), "{err}");
    for style in [Style::MiteredLines, Style::MiteredArcs, Style::Rounded] {
        let next = place(
            &s,
            Geometry {
                style,
                target_um: 16_000,
                ..t.clone()
            },
        )
        .unwrap_or_else(|e| panic!("{style:?}: {e}"));
        let l = &next.pcb.board.patterns[0].lanes[0];
        let [a, b] = l.leg();
        let dir = b.x - a.x;
        assert!(
            l.tracks[0]
                .vertices
                .windows(2)
                .any(|w| (w[1].x - w[0].x).signum() != dir.signum()
                    && w[0].x.abs_diff(w[1].x) > u(500) as u64)
        );
    }
    let tooth = Geometry {
        shape: Shape::Sawtooth,
        lobes: 1,
        ..Default::default()
    };
    let single = place(&s, tooth.clone()).unwrap();
    let both = place(
        &s,
        Geometry {
            single_side: false,
            ..tooth
        },
    )
    .unwrap();
    assert_ne!(single.pcb.tracks, both.pcb.tracks);
    let l = &both.pcb.board.patterns[0].lanes[0];
    let axis = l.leg()[0].y;
    assert!(l.tracks[0].vertices.iter().any(|v| v.y > axis + u(300)));
    assert!(l.tracks[0].vertices.iter().any(|v| v.y < axis - u(300)));
    let rows = rule_rows(&s, pick.track, true);
    let m = rows
        .iter()
        .find(|r| r.name.starts_with("Matched Lengths"))
        .unwrap();
    assert!((m.max.unwrap() - m.min.unwrap() - 0.020).abs() < 0.000001);
    let target = ((reports(&s)[0].signal_mm.unwrap() + 2.) * 1000.).round() as u32;
    s.pcb.board.timing.paths[0].min_um = Some(Microns::whole(target));
    let choice = rule_rows(&s, pick.track, true)
        .into_iter()
        .find(|r| r.name.starts_with("Length"))
        .unwrap();
    let p = Geometry {
        goal: Goal::FromRules,
        rule: Some(choice.name),
        ..Default::default()
    };
    let next = place(&s, p.clone()).unwrap();
    assert_eq!(next.pcb.board.patterns[0].profile.target_um, target);
    s.pcb.board.timing.paths[0].min_um = None;
    assert!(place(&s, p).is_err());
}

#[test]
fn short_trombone_returns_can_be_reproduced_by_length() {
    use eda_model::tuning::{Goal, Profile as Geometry, Shape, Style};
    let s = routed(false);
    for (single_side, expected) in [(false, 5638), (true, 6282)] {
        let mut p = Geometry {
            shape: Shape::Trombone,
            style: Style::MiteredArcs,
            goal: Goal::Height,
            lobes: 1,
            single_side,
            height_um: 1000,
            ..Default::default()
        };
        let place = |profile| {
            preview(
                &s,
                &Action::PlacePattern {
                    tune: tune(&s),
                    profile,
                },
            )
            .unwrap()
        };
        let delta =
            |next: &ProjectState| (reports(next)[0].path_mm - reports(&s)[0].path_mm) * 1000.;
        let by_height = place(p.clone());
        assert_eq!(delta(&by_height).round() as u32, expected);
        p.goal = Goal::Increment;
        p.target_um = expected;
        let solved = place(p);
        assert!((delta(&solved) - expected as f64).abs() < 0.01);
        assert_eq!(solved.pcb.board.patterns[0].profile.height_um, 1000);
    }
}

#[test]
fn shift_paired_trombone_preserves_both_tangents_and_solved_length() {
    use eda_model::tuning::{Goal, Profile as Geometry, Shape, Style};
    let s = routed(false);
    let base = reports(&s);
    let next = preview(
        &s,
        &Action::PlacePattern {
            tune: tune(&s),
            profile: Geometry {
                shape: Shape::Trombone,
                style: Style::Rounded,
                lobes: 1,
                target_um: 16000,
                offset_um: -469,
                ..Default::default()
            },
        },
    )
    .unwrap();
    let g = &next.pcb.board.patterns[0];
    let revise = |profile| {
        preview(
            &next,
            &Action::RevisePattern {
                id: g.id,
                profile,
                layer: None,
            },
        )
    };
    for goal in [Goal::Increment, Goal::Height] {
        for shift_um in [-2000, -1000, 1000, 2000] {
            let mut p = g.profile.clone();
            p.goal = goal;
            p.shift_um = shift_um;
            let moved = revise(p).unwrap_or_else(|e| panic!("{goal:?} {shift_um}: {e}"));
            assert!(checks::drc(&moved).is_empty());
            let deltas: Vec<_> = reports(&moved)
                .iter()
                .zip(&base)
                .map(|(a, b)| a.path_mm - b.path_mm)
                .collect();
            assert_eq!(deltas.len(), 2);
            assert!((deltas[0] - deltas[1]).abs() < 0.00001, "{deltas:?}");
            if goal == Goal::Increment {
                assert!(
                    deltas.iter().all(|d| (d - 16.).abs() < 0.00001),
                    "{deltas:?}"
                );
            }
        }
    }
    let mut impossible = g.profile.clone();
    impossible.shift_um = 2000;
    impossible.target_um = 200;
    assert!(revise(impossible).is_err());
}
