#[path = "support/signals.rs"]
mod fixture;
use eda_engine::{Command, Engine, checks, eco, signals::*};
use eda_model::{signals::Rule, stack::native_um as u, *};
use fixture::*;
fn reopen(s: &ProjectState) -> ProjectState {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Signals.edaproj");
    eda_format::project_io::save_all(&path, s).unwrap();
    let r = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(s.pcb, r.pcb);
    assert_eq!(s.schematic, r.schematic);
    r
}
#[test]
fn intent_and_rename() {
    let mut s = build(2, true);
    assert_eq!(s.pcb.board.signals.pairs.len(), 1);
    let pair = s.pcb.board.signals.pairs[0].clone();
    assert_eq!(pair.name, "USB0");
    s.schematic.labels[0].name = "USB_DP_TEST".into();
    let mut e = Engine::new(s);
    update(&mut e);
    let s = reopen(e.snapshot());
    assert_eq!(s.pcb.board.signals.pairs[0], pair);
    assert_eq!(
        s.pcb
            .nets
            .iter()
            .find(|n| n.id == pair.positive)
            .unwrap()
            .name,
        "USB_DP_TEST"
    );
    run(
        &mut e,
        Action::Directives {
            sheet: s.schematic.sheets[0].id,
            pairs: vec![],
        },
    );
    update(&mut e);
    assert!(e.snapshot().pcb.board.signals.pairs.is_empty());
}
#[test]
fn route_pair_and_bus() {
    for (n, paired) in [(2, true), (8, false)] {
        let s = build(n, paired);
        let mut route = bundle(&s);
        route.offset_um = 1500;
        route.exit = Some(Layer::Inner(1));
        let mut e = Engine::new(s);
        run(
            &mut e,
            Action::Route {
                bundle: route.clone(),
            },
        );
        let s = reopen(e.snapshot());
        assert_eq!(s.pcb.vias.len(), n as usize);
        assert_eq!(s.pcb.tracks.len(), n as usize * 2);
        let drc = checks::drc(&s);
        assert!(drc.is_empty(), "{:?}", drc.first());
        assert!(eco::propose(&s, e.revision()).rows.is_empty());
        if paired {
            let r = &reports(&s)[0];
            assert!(r.coupled_mm[0] > 25.);
            assert!(r.skew_mm < 0.001, "{r:?}");
        }
        route.replace = true;
        route.offset_um = -1200;
        run(
            &mut e,
            Action::Route {
                bundle: route.clone(),
            },
        );
        assert_ne!(s.pcb.tracks, e.snapshot().pcb.tracks);
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
        let rev = e.revision();
        route.lanes[0].end = route.lanes[1].end;
        assert!(
            e.execute(
                rev,
                Command::SignalTools {
                    spec: Action::Route { bundle: route }
                }
            )
            .is_err()
        );
        assert_eq!(rev, e.revision());
    }
}
#[test]
fn limits_and_skew() {
    let mut s = build(2, true);
    let r = Rule {
        name: "USB".into(),
        class: "USB".into(),
        gap_um: Some(eda_model::Microns::whole(350)),
        min_gap_um: Some(eda_model::Microns::whole(300)),
        max_gap_um: Some(eda_model::Microns::whole(400)),
        skew_um: Some(50),
        ..Default::default()
    };
    s.pcb.board.signals.rules = vec![r];
    let mut route = bundle(&s);
    route.gap_um = Some(eda_model::Microns::whole(50));
    assert!(
        preview(
            &s,
            &Action::Route {
                bundle: route.clone()
            }
        )
        .is_err()
    );
    route.gap_um = None;
    let mut s = preview(&s, &Action::Route { bundle: route }).unwrap();
    let bad = |s: &ProjectState| {
        checks::drc(s)
            .iter()
            .any(|f| f.rule_id == "DRC_DIFFERENTIAL_PAIR")
    };
    assert!(!bad(&s), "{:?}", reports(&s));
    s.pcb.tracks[0].vertices.last_mut().unwrap().x += u(300);
    assert!(bad(&s));
}
#[test]
fn reviewed_exchange() {
    let s = build(4, true);
    let groups: Vec<Vec<_>> = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .map(|p| {
            p.nets()
                .into_iter()
                .map(|n| terminals(&s, n, None).unwrap().start)
                .collect()
        })
        .collect();
    let swap = |reviewed| Action::Swap {
        first: groups[0].clone(),
        second: groups[1].clone(),
        reviewed,
    };
    assert!(preview(&s, &swap(false)).is_err());
    let mut e = Engine::new(s);
    run(&mut e, swap(true));
    let s = reopen(e.snapshot());
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
}
#[test]
fn imported_rules() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    let tmp = tempfile::tempdir().unwrap();
    for p in std::fs::read_dir(root).unwrap() {
        let path = p.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, tmp.path().join(path.file_name().unwrap())).unwrap();
        }
    }
    let file = tmp.path().join("Dual.kicad_pro");
    let mut j: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let class = &mut j["net_settings"]["classes"][1];
    class["diff_pair_width"] = 0.265.into();
    class["diff_pair_gap"] = 0.338.into();
    std::fs::write(&file, j.to_string()).unwrap();
    let (s, _) = eda_engine::kicad_project::convert_project(&file).unwrap();
    let plan = reopen(&s).pcb.board.signals;
    assert!(plan.pairs.is_empty());
    let r = &plan.rules[0];
    assert_eq!(
        (&*r.net_class, r.width_um, r.gap_um),
        (
            "Supplies",
            Some(eda_model::Microns::whole(265)),
            Some(eda_model::Microns::whole(338))
        )
    );
}
#[test]
fn walk_and_lock() {
    let mut s = build(4, true);
    let mut b = bundle(&s);
    let foreign = s.pcb.board.signals.pairs[1].positive;
    s.pcb.tracks.push(Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: foreign,
        locked: true,
        width: u(250),
        layer: Layer::TopCopper,
        vertices: vec![
            Point::new(u(24000), u(17000)),
            Point::new(u(26000), u(17000)),
        ],
    });
    let route = |b: &Bundle| Action::Route { bundle: b.clone() };
    assert!(preview(&s, &route(&b)).is_err());
    b.mode = Mode::Walk;
    let mut next = preview(&s, &route(&b)).unwrap();
    assert_eq!(s.pcb.tracks[0], next.pcb.tracks[0]);
    next.pcb.tracks[1].locked = true;
    b.replace = true;
    assert!(preview(&next, &route(&b)).is_err());
}
#[test]
fn discover_and_validate() {
    let mut s = build(2, true);
    let d = s.schematic.sheets[0].pairs[0].clone();
    s.pcb.board.signals.pairs.clear();
    assert_eq!(discover(&s.pcb, "_P", "_N").len(), 1);
    s.schematic.sheets[0].pairs[0].positive = d.negative;
    let e = Engine::new(s);
    assert!(
        eco::propose(e.snapshot(), e.revision())
            .rows
            .iter()
            .any(|r| !r.valid)
    );
    let s = build(8, false);
    let mut b = bundle(&s);
    b.gap_um = None;
    b.offset_um = 1500;
    let next = preview(&s, &Action::Route { bundle: b.clone() }).unwrap();
    assert!(checks::drc(&next).is_empty());
    let l = &mut b.lanes[0];
    std::mem::swap(&mut l.start, &mut l.end);
    assert!(preview(&s, &Action::Route { bundle: b }).is_err());
}
#[test]
fn repeated_pair() {
    let mut s = build(2, true);
    let mut root = s.schematic.sheets[0].clone();
    let child = root.id;
    s.schematic.sheets[0].file = Some((Id::new_v4(), 0));
    root.name = "Root".into();
    root.id = Id::new_v4();
    root.pairs.clear();
    for channel in [None, Some("B".into())] {
        root.symbols.push(eda_model::schematic::SheetSymbol {
            id: Id::new_v4(),
            child,
            channel,
            entries: vec![],
            annotations: Default::default(),
            position: Point::default(),
            size: None,
        });
    }
    s.schematic.sheets.insert(0, root);
    let mut e = Engine::new(s);
    update(&mut e);
    let pairs = &e.snapshot().pcb.board.signals.pairs;
    assert_eq!(pairs.len(), 2);
    assert_eq!(pairs[1].name, "USB0_B");
    assert!(
        pairs[0]
            .nets()
            .iter()
            .all(|id| !pairs[1].nets().contains(id))
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}
#[test]
fn via_bank_and_single_lane_review() {
    let s = build(2, true);
    let mut b = bundle(&s);
    b.exit = Some(Layer::BottomCopper);
    b.via_offset_um = 2000;
    let mut next = preview(&s, &Action::Route { bundle: b.clone() }).unwrap();
    assert!(
        next.pcb
            .vias
            .iter()
            .all(|v| v.position.x.abs_diff(u(27000)) <= 1)
    );
    b.via_offset_um = -2000;
    b.replace = true;
    next = preview(&next, &Action::Route { bundle: b }).unwrap();
    assert!(
        next.pcb
            .vias
            .iter()
            .all(|v| v.position.x.abs_diff(u(23000)) <= 1)
    );
    let original = next.pcb.vias[0].layer_mask;
    next.pcb.vias[0].layer_mask = 1 | Layer::Inner(1).bit();
    let mismatch = |s: &ProjectState| {
        checks::drc(s).iter().any(|f| {
            f.rule_id == "DRC_DIFFERENTIAL_PAIR" && f.explanation.contains("different layer spans")
        })
    };
    assert!(mismatch(&next));
    let check_links = |s: &ProjectState, message: &str| {
        let finding = checks::drc(s)
            .into_iter()
            .find(|f| f.rule_id == "DRC_DIFFERENTIAL_PAIR" && f.explanation.contains(message))
            .unwrap();
        let via_ids = s.pcb.vias.iter().map(|v| v.id).collect::<Vec<_>>();
        assert!(!via_ids.is_empty());
        assert!(finding.object_ids.starts_with(&via_ids), "{finding:?}");
        assert!(
            s.pcb
                .tracks
                .iter()
                .all(|t| finding.object_ids.contains(&t.id))
        );
    };
    check_links(&next, "different layer spans");
    let mut isolated = next.clone();
    isolated.pcb.tracks.clear();
    check_links(&isolated, "different layer spans");
    isolated.pcb.vias.pop();
    check_links(&isolated, "via counts");
    next.pcb.vias[0].layer_mask = original;
    assert!(!mismatch(&next));
    next.pcb.vias.remove(0);
    check_links(&next, "via counts");
    assert!(
        reports(&next)[0]
            .problems
            .iter()
            .any(|x| x.contains("via counts"))
    );
    let s = build(2, false);
    let pads: Vec<_> = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == s.pcb.components[0].id)
        .map(|p| p.id)
        .collect();
    let mut e = Engine::new(s);
    run(
        &mut e,
        Action::Swap {
            first: vec![pads[0]],
            second: vec![pads[1]],
            reviewed: true,
        },
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}
#[test]
fn ordered_bounds() {
    let mut s = build(2, true);
    let plan = &mut s.pcb.board.signals;
    plan.rules.insert(
        0,
        Rule {
            name: "Upper".into(),
            layer: Some(Layer::TopCopper),
            pair: "USB0".into(),
            min_width_um: Some(eda_model::Microns::whole(220)),
            max_width_um: Some(eda_model::Microns::whole(310)),
            width_um: Some(eda_model::Microns::whole(275)),
            ..Default::default()
        },
    );
    let mut b = bundle(&s);
    b.exit = Some(Layer::Inner(1));
    let s2 = preview(&s, &Action::Route { bundle: b.clone() }).unwrap();
    assert_eq!(s2.pcb.tracks[0].width, u(275));
    assert_eq!(s2.pcb.tracks[1].width, u(250));
    b.width_um = Some(eda_model::Microns::whole(330));
    assert!(preview(&s, &Action::Route { bundle: b }).is_err());
    s.pcb.board.signals.rules[0].uncoupled_um = Some(eda_model::Microns::whole(5));
    assert!(preview(&s, &Action::Route { bundle: bundle(&s) }).is_err());
}
#[test]
fn shove_neighbor() {
    let mut s = build(4, false);
    let mut b = bundle(&s);
    b.lanes = (0..2)
        .map(|i| {
            terminals(
                &s,
                s.pcb
                    .nets
                    .iter()
                    .find(|n| n.name == format!("D{i}"))
                    .unwrap()
                    .id,
                None,
            )
            .unwrap()
        })
        .collect();
    b.gap_um = Some(eda_model::Microns::whole(350));
    let foreign = s.pcb.nets.iter().find(|n| n.name == "D2").unwrap().id;
    s.pcb.tracks.push(Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: foreign,
        locked: false,
        width: u(250),
        layer: Layer::TopCopper,
        vertices: vec![
            Point::new(u(5000), u(14000)),
            Point::new(u(10000), u(14000)),
            Point::new(u(10000) + u(2310), u(14000) + u(2310)),
            Point::new(u(40000) - u(2310), u(14000) + u(2310)),
            Point::new(u(40000), u(14000)),
            Point::new(u(45000), u(14000)),
        ],
    });
    let route = |b: &Bundle| Action::Route { bundle: b.clone() };
    assert!(preview(&s, &route(&b)).is_err());
    b.mode = Mode::Push;
    let next = preview(&s, &route(&b)).unwrap();
    assert_ne!(s.pcb.tracks[0], next.pcb.tracks[0]);
    assert!(
        !checks::drc(&next)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE")
    );
}

fn permission(s: &ProjectState, pairs: bool) -> Action {
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|v| v.id == s.schematic.components[0].symbol_id)
        .unwrap();
    let mut g = eda_model::signals::SwapGroups::default();
    for p in &sym.pins {
        let row = g.pins.entry(p.id).or_default();
        if pairs {
            row.pair = "Links".into()
        } else {
            row.pin = "Bus".into()
        }
    }
    Action::SwapGroups {
        symbol: sym.id,
        instance: None,
        groups: Some(g),
    }
}
#[test]
fn declared_swaps_require_permission_review_and_fresh_revision() {
    for pairs in [false, true] {
        let mut s = build(4, pairs);
        let component = s.pcb.components[0].id;
        s.pcb.components[0].rotation = 180.into();
        let config = permission(&s, pairs);
        let mut e = Engine::new(s);
        run(&mut e, config);
        assert!(suggestions(e.snapshot(), component).is_err());
        run(
            &mut e,
            Action::EnableSwapping {
                component,
                enabled: true,
            },
        );
        let s = reopen(e.snapshot());
        assert_eq!(s.symbols.swap_groups, e.snapshot().symbols.swap_groups);
        let result = suggestions(&s, component).unwrap();
        let best = &result[0];
        assert!(best.after_crossings < best.before_crossings);
        assert!(best.after_mm < best.before_mm);
        assert_eq!(best.changes.len(), if pairs { 4 } else { 2 });
        assert!(preview(&s, &best.action).is_err());
        let mut approved = best.action.clone();
        let Action::ApproveSwap { reviewed, .. } = &mut approved else {
            panic!()
        };
        *reviewed = true;
        for change_target in [false, true] {
            let mut altered = approved.clone();
            if let Action::ApproveSwap {
                first, component, ..
            } = &mut altered
            {
                if change_target {
                    *component = s.pcb.components[1].id;
                } else {
                    first[0] = s.pcb.pads.iter().find(|p| p.id != first[0]).unwrap().id;
                }
            }
            assert!(preview(&s, &altered).is_err());
        }
        let rev = e.revision();
        run(&mut e, approved.clone());
        assert!(
            e.execute(
                rev,
                Command::SignalTools {
                    spec: approved.clone()
                }
            )
            .is_err()
        );
        let after = reopen(e.snapshot());
        assert!(eco::propose(&after, e.revision()).rows.is_empty());
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(e.snapshot().pcb.pads, s.pcb.pads);
        assert_eq!(e.snapshot().schematic.bindings, s.schematic.bindings);
        run(
            &mut e,
            Action::EnableSwapping {
                component,
                enabled: false,
            },
        );
        assert!(preview(e.snapshot(), &approved).is_err());
        assert!(suggestions(e.snapshot(), component).is_err());
    }
}
#[test]
fn instance_can_exclude_pins_without_changing_siblings() {
    let mut s = build(2, false);
    let (a, b) = (s.pcb.components[0].clone(), s.pcb.components[1].clone());
    s.pcb.components[0].rotation = 180.into();
    let symbol = s.schematic.components[0].symbol_id;
    let mut e = Engine::new(s.clone());
    run(&mut e, permission(&s, false));
    for c in [&a, &b] {
        run(
            &mut e,
            Action::EnableSwapping {
                component: c.id,
                enabled: true,
            },
        );
    }
    let instance = Some(a.source_component_id);
    run(
        &mut e,
        Action::SwapGroups {
            symbol,
            instance,
            groups: Some(Default::default()),
        },
    );
    let saved = reopen(e.snapshot());
    assert!(suggestions(&saved, a.id).is_err());
    assert_eq!(suggestions(&saved, b.id).unwrap().len(), 1);
    run(
        &mut e,
        Action::SwapGroups {
            symbol,
            instance,
            groups: None,
        },
    );
    assert_eq!(suggestions(e.snapshot(), a.id).unwrap().len(), 1);
}

#[test]
fn crossed_bank_replans_after_each_review_then_routes() {
    use eda_engine::planning::batch;
    let mut s = build(4, false);
    let component = s.pcb.components[0].id;
    s.pcb.components[0].rotation = 180.into();
    let cfg = permission(&s, false);
    let mut e = Engine::new(s);
    run(&mut e, cfg);
    run(
        &mut e,
        Action::EnableSwapping {
            component,
            enabled: true,
        },
    );
    for expected in [1, 0] {
        let candidate = suggestions(e.snapshot(), component).unwrap().remove(0);
        assert_eq!(candidate.after_crossings, expected);
        let mut action = candidate.action;
        let Action::ApproveSwap { reviewed, .. } = &mut action else {
            panic!()
        };
        *reviewed = true;
        run(&mut e, action);
        assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    }
    assert!(suggestions(e.snapshot(), component).unwrap().is_empty());
    let request = batch::Request {
        layers: vec![Layer::TopCopper],
        max_vias: 0,
        strategy: batch::Strategy::GloballyOptimizedMain,
        ..Default::default()
    };
    let r = batch::review(e.snapshot(), &request, || true, |_| {}).unwrap();
    assert_eq!((r.completed, r.bends, r.vias.len()), (4, 0, 0));
    e.execute(e.revision(), r.command()).unwrap();
    assert!(checks::drc(&reopen(e.snapshot())).is_empty());
}

#[test]
fn partial_pair_gap_excess_is_not_masked_by_a_good_run() {
    let mut s = build(2, true);
    let nets = s.pcb.board.signals.pairs[0].nets();
    s.pcb.board.signals.rules.push(Rule {
        name: "gap".into(),
        uncoupled_um: Some(eda_model::Microns::whole(1000)),
        max_gap_um: Some(eda_model::Microns::whole(400)),
        ..Default::default()
    });
    let track = |net_id, x, length, y| Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id,
        width: u(250),
        layer: Layer::TopCopper,
        locked: false,
        vertices: vec![Point::new(u(x), u(y)), Point::new(u(x + length), u(y))],
    };
    s.pcb.tracks = vec![
        track(nets[0], 10000, 20000, 15000),
        track(nets[1], 10000, 10000, 15600),
        track(nets[1], 20000, 10000, 15800),
    ];
    let bad = |s: &ProjectState| {
        checks::drc(s).iter().any(|f| {
            f.rule_id == "DRC_DIFFERENTIAL_PAIR" && f.explanation.contains("Uncoupled length")
        })
    };
    assert!(bad(&s));
    s.pcb.tracks[2] = track(nets[1], 20000, 10000, 15600);
    assert!(!bad(&s));
}

#[test]
fn preferred_gap_respects_clearance_and_via_modes_keep_full_banks() {
    let mut s = build(2, true);
    let mut b = bundle(&s);
    b.gap_um = None;
    s.pcb.board.signals.rules[0].gap_um = Some(eda_model::Microns::whole(5));
    assert!(dimensions(&s, &b).is_err());
    s.pcb.board.signals.rules[0].gap_um = Some(eda_model::Microns::whole(350));
    let d = dimensions(&s, &b).unwrap();
    assert_eq!(d.pitch - d.width, u(350));
    b.exit = Some(Layer::Inner(1));
    for mode in [
        checks::via::SizeMode::Minimum,
        checks::via::SizeMode::Maximum,
    ] {
        b.via_size = mode;
        let next = preview(&s, &Action::Route { bundle: b.clone() }).unwrap();
        assert_eq!(next.pcb.vias.len(), 2);
        assert!(checks::drc(&next).is_empty());
    }
}

#[test]
fn swap_rejects_stale_membership_ambiguous_bindings_and_package_timing() {
    let s = build(2, false);
    let a = s.pcb.pads[0].id;
    let b = s.pcb.pads[1].id;
    let swap = Action::Swap {
        first: vec![a],
        second: vec![b],
        reviewed: true,
    };
    assert!(preview(&s, &swap).is_ok());
    let mut stale = s.clone();
    for net in &mut stale.pcb.nets {
        net.member_pad_ids.retain(|id| *id != a);
    }
    assert!(preview(&stale, &swap).is_err());
    let mut ambiguous = s.clone();
    ambiguous
        .schematic
        .bindings
        .extend(s.schematic.bindings.clone());
    assert!(preview(&ambiguous, &swap).is_err());
    let mut timed = s.clone();
    timed.pcb.board.timing.pins.insert(a, 300);
    assert!(preview(&timed, &swap).is_err());
}

#[test]
fn bus_clearance_and_reversed_lane() {
    let s = build(8, false);
    let mut b = bundle(&s);
    let d = dimensions(&s, &b).unwrap();
    b.gap_um = Some(eda_model::Microns::whole(
        (d.minimum as f64 * 0.00254).round() as u32,
    ));
    b.offset_um = -1500;
    let next = preview(&s, &Action::Route { bundle: b.clone() }).unwrap();
    assert!(checks::drc(&next).is_empty());
    let lane = &mut b.lanes[2];
    std::mem::swap(&mut lane.start, &mut lane.end);
    assert!(preview(&s, &Action::Route { bundle: b }).is_err());
}

#[test]
fn pair_planning_follows_bindings_after_review_but_contact_vetoes_both_legs() {
    let mut s = build(4, true);
    let component = s.pcb.components[0].id;
    s.pcb.components[0].rotation = 180.into();
    s.pcb.components[0].swap_enabled = Some(true);
    let mut s = preview(&s, &permission(&s, true)).unwrap();
    let net = s.pcb.board.signals.pairs[0].negative;
    let [a, b] = [0, 1].map(|i| {
        s.pcb
            .pads
            .iter()
            .find(|p| p.net_id == Some(net) && p.component_id == s.pcb.components[i].id)
            .unwrap()
            .id
    });
    let intent = s.pcb.board.routing.planning.nets.entry(net).or_default();
    intent.roles.insert(a, eda_model::planning::Role::Source);
    intent.order = vec![a, b];
    intent.from_to = vec![[a, b]];
    let mut action = suggestions(&s, component).unwrap().remove(0).action;
    let Action::ApproveSwap { reviewed, .. } = &mut action else {
        panic!()
    };
    *reviewed = true;
    let mut blocked = s.clone();
    let c = eda_engine::geometry::lands(&s)
        .into_iter()
        .find(|p| p.object_id == a)
        .unwrap()
        .shape
        .center();
    blocked.pcb.tracks.push(Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: net,
        locked: false,
        layer: Layer::TopCopper,
        width: u(150),
        vertices: vec![c, Point::new(c.x + u(1200), c.y)],
    });
    assert!(preview(&blocked, &action).is_err());
    assert!(suggestions(&blocked, component).is_err());
    let next = reopen(&preview(&s, &action).unwrap());
    let new = next
        .pcb
        .pads
        .iter()
        .find(|p| p.net_id == Some(net) && p.component_id == component)
        .unwrap()
        .id;
    assert_ne!(a, new);
    let intent = &next.pcb.board.routing.planning.nets[&net];
    assert_eq!(intent.order, vec![new, b]);
    assert_eq!(intent.from_to, vec![[new, b]]);
    assert_eq!(intent.roles[&new], eda_model::planning::Role::Source);
    assert!(
        eco::propose(&next, ProjectRevision::new_session())
            .rows
            .is_empty()
    );
}

#[test]
fn pair_coupling_unions_near_runs_per_lane_and_checks_short_escapes() {
    let mut s = build(2, true);
    let [a, b] = s.pcb.board.signals.pairs[0].nets();
    s.pcb.board.signals.rules[0] = Rule {
        name: "window".into(),
        min_gap_um: Some(eda_model::Microns::whole(200)),
        gap_um: Some(eda_model::Microns::whole(300)),
        max_gap_um: Some(eda_model::Microns::whole(400)),
        uncoupled_um: Some(eda_model::Microns::whole(2000)),
        ..Default::default()
    };
    let track = |net_id, start, end, y| Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id,
        width: u(250),
        layer: Layer::TopCopper,
        locked: false,
        vertices: [start, end].map(|x| Point::new(u(x), u(y))).to_vec(),
    };
    s.pcb.tracks = vec![
        track(a, 0, 10000, 10000),
        track(b, 8000, 0, 10600),
        track(b, 8000, 10000, 11000),
    ];
    let check = |s: &ProjectState, expected: [f64; 2], bad| {
        let r = &reports(s)[0];
        for (actual, want) in r.uncoupled_mm.iter().zip(expected) {
            assert!((actual - want).abs() < 0.00001, "{r:?}");
        }
        assert_eq!(
            r.problems.iter().any(|p| p.contains("Uncoupled length")),
            bad
        );
    };
    check(&s, [2., 2.], false);
    s.pcb.board.signals.rules[0].uncoupled_um = Some(eda_model::Microns::whole(1999));
    check(&s, [2., 2.], true);
    s.pcb.tracks.push(track(b, 10000, 7000, 9400));
    check(&s, [0., 2.], true);
    let pair = &mut s.pcb.board.signals.pairs[0];
    std::mem::swap(&mut pair.positive, &mut pair.negative);
    check(&s, [2., 0.], true);
    s.pcb.tracks[3].layer = Layer::BottomCopper;
    check(&s, [5., 2.], true);
    s.pcb.tracks.push(track(b, 0, 50, 10400));
    assert!(
        reports(&s)[0]
            .problems
            .iter()
            .any(|p| p.contains("Spacing below"))
    );
    s.pcb.tracks = vec![track(a, 0, 10000, 10000), track(b, 0, 10000, 11000)];
    assert!(
        reports(&s)[0]
            .problems
            .iter()
            .any(|p| p.contains("No parallel run"))
    );
}
