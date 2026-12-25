//! Width, bearing and layer changes are part of the same routing transaction.
use eda_engine::{
    Command, Coordinate, Engine, RouteLeg, RouteVia,
    checks::{
        self,
        via::{self, SizeMode},
    },
    commands::preview_route_tracks,
};
use eda_model::{Id, Layer, ProjectState, Unit, project::Constraint, units::parse_length};
use std::path::Path;

fn board() -> ProjectState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    eda_format::project_io::load_project(&path).unwrap()
}

fn rule(s: &mut ProjectState, name: &str, value: &str) {
    s.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        rule_id: name.into(),
        scope_kind: "project".into(),
        scope_id: s.manifest.id,
        value: value.into(),
        unit: "mm".into(),
    });
}

fn mm(s: &str) -> i64 {
    parse_length(s, Unit::Millimeter).unwrap()
}

#[test]
fn via_size_modes_and_existing_copper_use_the_same_limits() {
    let mut s = board();
    let w = mm("0.25");
    let style = |s: &ProjectState, mode| via::size(&checks::constraints(s), w, mode).unwrap();
    assert_eq!(style(&s, SizeMode::Preferred), (mm("0.6"), mm("0.3")));
    for (k, v) in via::RULES
        .into_iter()
        .zip(["0.6", "0.8", "1.2", "0.3", "0.4", "0.5"])
    {
        rule(&mut s, k, v);
    }
    assert_eq!(style(&s, SizeMode::Minimum), (mm("0.6"), mm("0.3")));
    assert_eq!(style(&s, SizeMode::Preferred), (mm("0.8"), mm("0.4")));
    assert_eq!(style(&s, SizeMode::Maximum), (mm("1.2"), mm("0.5")));
    let hits = |s: &ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_ROUTING_VIA_STYLE")
            .collect::<Vec<_>>()
    };
    assert!(hits(&s).is_empty());
    let v = &mut s.pcb.vias[0];
    v.diameter = mm("1.2") + 1;
    let id = v.id;
    let f = hits(&s);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].object_ids, [id]);
    assert_eq!(f[0].required, Some(mm("1.2")));
    s.pcb.vias[0].diameter = mm("1.2");
    s.pcb.vias[0].drill = mm("0.3") - 1;
    assert_eq!(hits(&s)[0].required, Some(mm("0.3")));
    rule(&mut s, "DRC_ANNULAR_RING", "0.2");
    assert!(via::validate(&checks::constraints(&s), mm("0.6"), mm("0.3")).is_err());
}

fn route(net_id: Id) -> Command {
    let point = |x: i32, y: i32| Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Millimeter,
    };
    let via = |d: &str, h: &str| {
        Some(RouteVia {
            diameter: d.into(),
            drill: h.into(),
            unit: Unit::Millimeter,
        })
    };
    Command::CommitRouteWithVias {
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        loop_removal: Default::default(),
        walkaround: true,
        push_vias: false,
        push_obstacles: false,
        net_id,
        width: "0.5".into(),
        width_unit: Unit::Millimeter,
        legs: vec![
            RouteLeg {
                width: None,
                layer: Layer::TopCopper,
                vertices: vec![point(10, 2), point(15, 4)],
                via: via("0.7", "0.3"),
            },
            RouteLeg {
                width: None,
                layer: Layer::BottomCopper,
                vertices: vec![point(15, 4), point(20, 4)],
                via: via("1", "0.4"),
            },
            RouteLeg {
                width: None,
                layer: Layer::TopCopper,
                vertices: vec![point(20, 4), point(22, 5)],
                via: None,
            },
        ],
    }
}

#[test]
fn mixed_vias_and_free_bearings_preview_commit_reopen_and_undo() {
    let mut s = board();
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let cmd = route(s.pcb.nets[0].id);
    let mut e = Engine::new(s.clone());
    let (_, preview) = preview_route_tracks(&s, cmd.clone()).unwrap();
    let transaction_id = e
        .execute(e.revision(), cmd.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    let pcb = &e.snapshot().pcb;
    assert_eq!(pcb.tracks.len(), 3);
    for (actual, shown) in pcb.tracks.iter().zip(preview) {
        assert_eq!(actual.vertices, shown.vertices);
        assert_eq!(actual.vertices.len(), 2);
    }
    assert_eq!(
        pcb.vias
            .iter()
            .map(|v| (v.diameter, v.drill))
            .collect::<Vec<_>>(),
        [(mm("0.7"), mm("0.3")), (mm("1"), mm("0.4"))]
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let reopened = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(reopened.pcb.vias, pcb.vias);
    assert_eq!(reopened.pcb.tracks, pcb.tracks);
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert!(e.snapshot().pcb.vias.is_empty() && e.snapshot().pcb.tracks.is_empty());
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    e.execute(e.revision(), cmd).unwrap();
    assert_eq!(e.snapshot().pcb.vias, reopened.pcb.vias);
}

#[test]
fn invalid_second_transition_is_atomic_and_legacy_legs_still_decode() {
    let mut s = board();
    rule(&mut s, "VIA_DRILL_MAX", "0.35");
    let cmd = route(s.pcb.nets[0].id);
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(e.execute(rev, cmd).is_err());
    assert_eq!(rev, e.revision());
    assert_eq!(&s, e.snapshot());
    let leg: RouteLeg = serde_json::from_str(r#"{"layer":"top_copper","vertices":[]}"#).unwrap();
    assert_eq!(leg.via, None);
}

#[test]
fn same_layer_neck_downs_keep_widths_without_extra_holes() {
    let mut s = board();
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let mut cmd = route(s.pcb.nets[0].id);
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[1].layer = Layer::TopCopper;
    legs[2].layer = Layer::BottomCopper;
    legs[1].width = Some("0.25".into());
    // A via on a same-layer seam must never silently punch a hole.
    assert!(preview_route_tracks(&s, cmd.clone()).is_err());
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[0].via = None;
    let (_, preview) = preview_route_tracks(&s, cmd.clone()).unwrap();
    let mut engine = Engine::new(s);
    engine.execute(engine.revision(), cmd.clone()).unwrap();
    let pcb = &engine.snapshot().pcb;
    assert_eq!(pcb.vias.len(), 1);
    assert_eq!(pcb.vias[0].position, pcb.tracks[2].vertices[0]);
    let widths =
        |tracks: &[eda_model::pcb::Track]| tracks.iter().map(|t| t.width).collect::<Vec<_>>();
    assert_eq!(widths(&pcb.tracks), [mm("0.5"), mm("0.25"), mm("0.5")]);
    assert_eq!(widths(&preview), widths(&pcb.tracks));
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[1].width = Some("-1".into());
    assert!(preview_route_tracks(engine.snapshot(), cmd).is_err());
}

#[test]
fn net_antennae_measure_an_open_branch_through_bends_and_a_terminal_via() {
    use eda_model::{Point, Via};
    let mut s = board();
    assert!(checks::drc(&s).is_empty());
    let mut stub = s.pcb.tracks[0].clone();
    let root = stub.vertices[0];
    let bend = Point::new(root.x - mm("1.5"), root.y);
    let tip = Point::new(bend.x, root.y - mm("1"));
    stub.id = Id::new_v4();
    stub.locked = true;
    stub.vertices = vec![root, bend];
    let mut end = stub.clone();
    end.width = mm("0.25");
    stub.width = mm("0.5");
    end.id = Id::new_v4();
    end.vertices = vec![tip, bend];
    s.pcb.tracks.extend([stub.clone(), end.clone()]);
    let rule_id = "DRC_NET_ANTENNAE";
    let findings = |s: &ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == rule_id)
            .collect::<Vec<_>>()
    };
    let first = findings(&s);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].object_ids, [end.id, stub.id]);
    assert_eq!(first[0].position, Some(tip));
    let length = mm("1.5") + mm("1");
    assert_eq!(first[0].measured, Some(length));
    let via = Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        id: Id::new_v4(),
        locked: false,
        net_id: stub.net_id,
        position: tip,
        diameter: mm("0.6"),
        drill: mm("0.3"),
        layer_mask: 3,
        tented: [false; 2],
        testpoints: [false; 4],
    };
    s.pcb.vias.push(via.clone());
    let terminated = findings(&s);
    assert_eq!(terminated.len(), 1);
    assert_eq!(terminated[0].object_ids, [via.id, end.id, stub.id]);
    assert!(terminated[0].explanation.contains("via-ended"));
    let mut copy = via.clone();
    copy.id = Id::new_v4();
    s.pcb.vias.push(copy.clone());
    let stacked = findings(&s);
    assert_eq!(stacked.len(), 1);
    assert_eq!(stacked[0].object_ids, [via.id, copy.id, end.id, stub.id]);
    s.pcb.vias.pop();
    rule(&mut s, rule_id, "2.49");
    assert_eq!(findings(&s)[0].required, Some(mm("2.49")));
    s.pcb.applied_constraints.pop();
    rule(&mut s, rule_id, "2.50");
    assert!(findings(&s).is_empty());
    s.pcb.applied_constraints.pop();
    let mut bottom = end;
    bottom.id = Id::new_v4();
    bottom.layer = Layer::BottomCopper;
    let other = Point::new(tip.x + mm("0.8"), tip.y);
    bottom.vertices = vec![tip, other];
    s.pcb.tracks.push(bottom);
    let continued = findings(&s);
    assert_eq!(continued.len(), 1);
    assert_eq!(continued[0].position, Some(other));
    assert_eq!(continued[0].measured, Some(mm("0.8")));
}

#[test]
fn antenna_limit_is_nonnegative_and_changes_only_through_eco() {
    let mut e = Engine::new(board());
    let project = e.snapshot().manifest.id;
    let tolerance = |value: &str| Command::SetConstraint {
        scope_kind: "project".into(),
        scope_id: project,
        rule_id: "DRC_NET_ANTENNAE".into(),
        value: value.into(),
        unit: Unit::Millimeter,
    };
    assert!(e.execute(e.revision(), tolerance("-0.25")).is_err());
    for value in ["1.5", "0"] {
        let old = checks::constraints(e.snapshot()).antenna_tolerance;
        e.execute(e.revision(), tolerance(value)).unwrap();
        assert_eq!(checks::constraints(e.snapshot()).antenna_tolerance, old);
        let proposal = eda_engine::eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
        assert_eq!(
            checks::constraints(e.snapshot()).antenna_tolerance,
            mm(value)
        );
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("checked.edaproj");
        eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
        let reopened = eda_format::project_io::load_project(&file).unwrap();
        assert_eq!(checks::constraints(&reopened).antenna_tolerance, mm(value));
    }
}

#[test]
fn blind_and_buried_route_is_drilled_by_physical_span() {
    use eda_engine::{export, geometry};
    use eda_model::stack::{ViaType, preset};
    let mut s = board();
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let mut stack = preset(4);
    stack[0].via_types.push(ViaType {
        end: Layer::Inner(1),
        micro: true,
        lands_um: vec![(Layer::Inner(1), 800)],
    });
    stack[1].via_types.push(ViaType {
        end: Layer::Inner(2),
        micro: false,
        lands_um: vec![],
    });
    let mut cmd = route(s.pcb.nets[0].id);
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[1].layer = Layer::Inner(1);
    legs[2].layer = Layer::Inner(2);
    let mut restricted = s.clone();
    restricted.pcb.board.routing.active = Some("Mechanical".into());
    restricted
        .pcb
        .board
        .routing
        .profiles
        .push(eda_model::routing::Profile {
            mechanical_drill_only: false,
            name: "Mechanical".into(),
            width: eda_model::Microns::whole(100),
            clearance: eda_model::Microns::whole(100),
            drill: eda_model::Microns::whole(200),
            ring: eda_model::Microns::whole(100),
            build: eda_model::routing::Build::ThroughOnly,
        });
    let mut blocked = Engine::new(restricted);
    blocked
        .execute(
            blocked.revision(),
            Command::SetStack {
                stack: stack.clone(),
            },
        )
        .unwrap();
    let reason = blocked
        .execute(blocked.revision(), cmd.clone())
        .unwrap_err();
    assert!(
        reason.to_string().contains("fabrication profile"),
        "{reason}"
    );
    assert!(blocked.snapshot().pcb.vias.is_empty());
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::SetStack { stack })
        .unwrap();
    e.execute(e.revision(), cmd).unwrap();
    let s = e.snapshot();
    assert_eq!(
        s.pcb.vias.iter().map(|v| v.layer_mask).collect::<Vec<_>>(),
        [5, 12]
    );
    use eda_engine::publishing::{Drawing, Kind, Object, features};
    let openings = |state: &ProjectState, bottom: bool| {
        let mut drawing = Drawing::new(state, "Visible openings");
        let mut view = Object::new(Kind::Fabrication, [10., 20.]);
        view.bottom = bottom;
        for via in &state.pcb.vias {
            let targets = features(state);
            let f = targets
                .iter()
                .find(|f| f.key == via.id.to_string())
                .unwrap();
            assert_eq!(
                f.target(&view, Kind::Diameter).is_some(),
                !bottom && via.layer_mask == 5
            );
        }
        drawing.sheets[0].items.push(view);
        let page = drawing.render(state, 0).unwrap();
        assert!(page.warnings.is_empty());
        page.svg.matches(r#"stroke-width="0.05""#).count()
    };
    let mut baseline = s.clone();
    baseline.pcb.vias.clear();
    assert_eq!(openings(s, true), openings(&baseline, true));
    assert_eq!(openings(s, false), openings(&baseline, false) + 1);
    let mut drawing = Drawing::new(s, "All spans");
    drawing.sheets[0]
        .items
        .push(Object::new(Kind::DrillTable, [10., 20.]));
    let table = drawing.render(s, 0).unwrap();
    assert!(table.svg.contains("micro-L1-L2") && table.svg.contains("plated-L2-L3"));
    let lands = geometry::lands(s);
    let via = s.pcb.vias[0].id;
    assert!(
        lands
            .iter()
            .filter(|c| c.object_id == via)
            .all(|c| c.layers & !5 == 0)
    );
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Demo.edaproj");
    eda_format::project_io::save_all(&path, s).unwrap();
    let fresh = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(fresh.pcb, s.pcb);
    let out = tmp.path().join("cam");
    export::generate(&fresh, e.revision(), &out).unwrap();
    for f in [
        "micro-L1-L2.drl",
        "plated-L2-L3.drl",
        "inner_1_copper.gbr",
        "inner_2_copper.gbr",
        "stackup.csv",
    ] {
        assert!(out.join(f).exists(), "{f}");
    }
    assert!(
        std::fs::read_to_string(out.join("inner_1_copper.gbr"))
            .unwrap()
            .contains("C,0.800")
    );
    assert!(
        e.execute(e.revision(), Command::SetStack { stack: preset(2) })
            .is_err()
    );
}
#[test]
fn scoped_route_limits_control_preview_and_via_defaults_atomically() {
    use eda_model::routing::Rule;
    let mut s = board();
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let n = s.pcb.nets[0].id;
    let mut cmd = route(n);
    if let Command::CommitRouteWithVias { legs, .. } = &mut cmd {
        for leg in legs {
            leg.via = None;
        }
    }
    s.pcb.board.routing.rules.push(Rule {
        name: "Bottom".into(),
        net: Some(n),
        layer: Some(Layer::BottomCopper),
        width: Some([550, 600, 750].map(|x| Some(eda_model::Microns::whole(x)))),
        diameter: Some([600, 800, 900].map(|x| Some(eda_model::Microns::whole(x)))),
        drill: Some([200, 350, 400].map(|x| Some(eda_model::Microns::whole(x)))),
        ..Default::default()
    });
    assert!(preview_route_tracks(&s, cmd.clone()).is_err());
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(e.execute(rev, cmd.clone()).is_err());
    assert_eq!(rev, e.revision());
    assert!(e.snapshot().pcb.tracks.is_empty());
    s.pcb.board.routing.rules[0].width =
        Some([300, 400, 500].map(|x| Some(eda_model::Microns::whole(x))));
    let mut e = Engine::new(s);
    e.execute(e.revision(), cmd).unwrap();
    assert_eq!(e.snapshot().pcb.vias.len(), 2);
    assert!(
        e.snapshot()
            .pcb
            .vias
            .iter()
            .all(|v| (v.diameter, v.drill) == (mm("0.8"), mm("0.35")))
    );
}

#[test]
fn applied_net_width_bounds_control_preview_and_commit_without_board_rules() {
    for (name, limit, blocked) in [
        ("DRC_TRACK_WIDTH_MAX", "0.499", true),
        ("DRC_TRACK_WIDTH_MAX", "0.5", false),
        ("DRC_TRACK_WIDTH", "0.501", true),
        ("DRC_TRACK_WIDTH", "0.5", false),
    ] {
        let mut s = board();
        s.pcb.tracks.clear();
        s.pcb.vias.clear();
        let net = s.pcb.nets[0].id;
        s.pcb.applied_constraints.push(Constraint {
            id: Id::new_v4(),
            rule_id: name.into(),
            scope_kind: "net".into(),
            scope_id: net,
            value: limit.into(),
            unit: "mm".into(),
        });
        assert_eq!(preview_route_tracks(&s, route(net)).is_err(), blocked);
        let mut e = Engine::new(s);
        let rev = e.revision();
        assert_eq!(e.execute(rev, route(net)).is_err(), blocked);
        assert_eq!(e.revision() == rev, blocked);
    }
}

#[test]
fn via_push_is_explicit_for_every_routing_and_drag_request() {
    let id = Id::new_v4();
    let point = Coordinate {
        x: "1".into(),
        y: "1".into(),
        unit: Unit::Millimeter,
    };
    let decode = |value| serde_json::from_value::<Command>(value).unwrap();
    for command in [
        route(id),
        Command::CommitRoute {
            net_id: id,
            layer: Layer::TopCopper,
            vertices: vec![
                point.clone(),
                Coordinate {
                    x: "2".into(),
                    ..point.clone()
                },
            ],
            width: "0.5".into(),
            width_unit: Unit::Millimeter,
            walkaround: false,
            push_obstacles: true,
            push_vias: false,
            loop_removal: Default::default(),
            auto_neck: false,
            radius_um: None,
            remove_antennas: false,
        },
        Command::DragVia {
            via_id: id,
            position: point.clone(),
            push_obstacles: true,
            push_vias: false,
        },
        Command::DragRouteJunction {
            track_id: id,
            origin: point.clone(),
            position: point.clone(),
            push_obstacles: true,
            push_vias: false,
        },
        Command::SlideTrackSegment {
            track_id: id,
            segment_index: 0,
            offset: point,
            hug_at: None,
            push_first: false,
            zero_miter: false,
            push_obstacles: true,
            push_vias: false,
        },
    ] {
        let mut value = serde_json::to_value(&command).unwrap();
        assert_eq!(decode(value.clone()), command);
        let args = value["args"].as_object_mut().unwrap();
        args.remove("push_vias");
        args.remove("loop_removal");
        assert_eq!(decode(value.clone()), command);
        value["args"]["push_vias"] = true.into();
        assert_ne!(decode(value), command);
    }
}

#[test]
fn antenna_tolerance_compares_the_complete_split_chain_once() {
    let mut s = board();
    let mut t = s.pcb.tracks[0].clone();
    let tip = t.vertices[0];
    let mut pos = tip;
    for _ in 0..2 {
        t.id = Id::new_v4();
        let next = eda_model::Point::new(pos.x, pos.y - mm("1"));
        t.vertices = vec![pos, next];
        s.pcb.tracks.push(t.clone());
        pos = next;
    }
    s.pcb
        .nets
        .iter_mut()
        .find(|n| n.id == t.net_id)
        .unwrap()
        .preserve_loops = true;
    let rule_id = "DRC_NET_ANTENNAE";
    for (value, violations) in [("1.999999", 1), ("2", 0), ("2.000003", 0)] {
        rule(&mut s, rule_id, value);
        let hits: Vec<_> = checks::drc(&s)
            .into_iter()
            .filter(|f| f.rule_id == rule_id)
            .collect();
        assert_eq!(hits.len(), violations, "{value} {hits:?}");
        if let Some(hit) = hits.first() {
            assert_eq!(hit.measured, Some(mm("2")));
            assert_eq!(hit.required, Some(mm("2") - 1));
        }
        s.pcb.applied_constraints.pop();
    }
}

#[test]
fn short_final_records_do_not_terminate_their_own_antenna() {
    use eda_model::Point;
    for last in [20_000, 100_000, 200_000, 400_000] {
        let mut s = board();
        let mut arm = s.pcb.tracks[0].clone();
        let start = arm.vertices[0];
        let tip = Point::new(start.x, start.y - 800_000);
        let joint = Point::new(tip.x, tip.y + last);
        for vertices in [vec![start, joint], vec![joint, tip]] {
            arm.id = Id::new_v4();
            arm.vertices = vertices;
            s.pcb.tracks.push(arm.clone());
        }
        for via in [false, true] {
            if via {
                let mut v = s.pcb.vias[0].clone();
                v.id = Id::new_v4();
                v.net_id = arm.net_id;
                v.position = tip;
                s.pcb.vias.push(v);
            }
            let hits: Vec<_> = checks::drc(&s)
                .into_iter()
                .filter(|f| f.rule_id == "DRC_NET_ANTENNAE")
                .collect();
            assert_eq!(hits.len(), 1, "{last} {via}");
            assert_eq!(hits[0].measured, Some(800_000));
            assert_eq!(hits[0].object_ids.len(), 2 + usize::from(via));
        }
    }
}

#[test]
fn off_center_pad_terminates_the_stub_before_the_connected_span() {
    let mut s = board();
    let t = &mut s.pcb.tracks[0];
    let pad = t.vertices[1];
    t.vertices[1] = eda_model::Point::new(pad.x + 800_000, pad.y + 100_000);
    let hits = checks::drc(&s);
    assert!(!hits.iter().any(|f| f.rule_id == "DRC_UNROUTED"));
    let f = hits
        .iter()
        .find(|f| f.rule_id == "DRC_NET_ANTENNAE")
        .unwrap();
    assert!((800_000..810_000).contains(&f.measured.unwrap()));
}
