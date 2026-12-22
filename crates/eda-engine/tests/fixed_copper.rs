use eda_engine::{Command, Coordinate, Engine, checks, eco, geometry, pours};
use eda_format::model_codec::{decode_pcb, encode_pcb};
use eda_model::{
    Id, Layer, Point, ProjectState, Unit,
    pcb::{CopperKind, Polygon, Zone},
};

fn mm(x: f64, y: f64) -> Point {
    let native = |n: f64| (n * 1_000_000. / 2.54).round() as i64;
    Point::new(native(x), native(y))
}
fn power_io() -> ProjectState {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = eda_format::project_io::load_project(&project).unwrap();
    let bridge = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.vertices == [mm(3., 12.), mm(8., 12.)])
        .unwrap();
    state.pcb.tracks.remove(bridge);
    assert!(open(&state));
    state
}
fn open(s: &ProjectState) -> bool {
    checks::drc(s).iter().any(|f| f.rule_id == "DRC_UNROUTED")
}
fn set(id: Option<Id>, points: Vec<Point>, net: Option<Id>, auto: bool) -> Command {
    Command::SetFixedCopper {
        object_id: id,
        kind: if points.len() == 2 {
            CopperKind::Fill
        } else {
            CopperKind::Region
        },
        layer: Layer::TopCopper,
        vertices: points,
        net_id: net,
        auto_net: auto,
        locked: false,
    }
}
fn place(engine: &mut Engine, cmd: Command) -> Id {
    engine
        .execute(engine.revision(), cmd)
        .unwrap()
        .changed_object_ids[0]
}
fn bridge() -> Vec<Point> {
    vec![mm(3., 11.5), mm(8., 12.5)]
}
#[test]
fn power_io_bridge_resize_and_native_round_trip() {
    for points in [
        bridge(),
        vec![
            mm(3., 11.5),
            mm(8., 11.5),
            mm(8., 13.),
            mm(5., 13.),
            mm(5., 12.5),
            mm(3., 12.5),
        ],
    ] {
        let state = power_io();
        let mut e = Engine::new(state.clone());
        let id = place(&mut e, set(None, points, None, true));
        let copper = &e.snapshot().pcb.board.fixed_copper[0];
        let net = copper.net_id.unwrap();
        assert!(
            state
                .pcb
                .nets
                .iter()
                .any(|n| n.name == "VIN12" && n.id == net)
        );
        assert!(checks::drc(e.snapshot()).is_empty());
        assert_eq!(state.pcb.components, e.snapshot().pcb.components);
        assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
        assert_eq!(state.schematic, e.snapshot().schematic);
        let pcb = &e.snapshot().pcb;
        assert_eq!(&decode_pcb(&encode_pcb(pcb).unwrap()).unwrap(), pcb);
        let mut shortened = copper.vertices.clone();
        for v in &mut shortened {
            v.x = v.x.min(mm(6., 0.).x);
        }
        place(&mut e, set(Some(id), shortened, Some(net), false));
        assert!(open(e.snapshot()));
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
        assert!(!open(e.snapshot()));
        e.execute(
            e.revision(),
            Command::Redo {
                transaction_id: e.redo_tip().unwrap(),
            },
        )
        .unwrap();
        assert!(open(e.snapshot()));
    }
}

#[test]
fn invalid_shapes_conflicting_nets_and_locks_reject_without_edits() {
    let mut e = Engine::new(power_io());
    let revision = e.revision();
    for cmd in [
        set(None, vec![mm(3., 11.), mm(8., 15.)], None, true),
        set(None, vec![mm(3., 11.), mm(8., 11.)], None, true),
        set(
            None,
            vec![mm(3., 11.), mm(8., 15.), mm(3., 15.), mm(8., 11.)],
            None,
            true,
        ),
        set(None, bridge(), Some(Id::new_v4()), false),
        set(None, vec![Point::new(i64::MIN, 0), mm(1., 1.)], None, true),
    ] {
        assert!(e.execute(revision, cmd).is_err());
        assert_eq!(e.revision(), revision);
        assert_eq!(e.undo_tip(), None);
    }
    let mut cmd = set(None, bridge(), None, true);
    if let Command::SetFixedCopper { locked, .. } = &mut cmd {
        *locked = true;
    }
    let id = place(&mut e, cmd);
    let rev = e.revision();
    assert!(
        e.execute(rev, Command::RemoveFixedCopper { object_id: id })
            .is_err()
    );
    assert!(
        e.execute(
            rev,
            set(Some(id), vec![mm(5., 11.5), mm(8., 12.5)], None, false)
        )
        .is_err()
    );
    assert_eq!(e.revision(), rev);
    let net = e.snapshot().pcb.board.fixed_copper[0].net_id;
    place(&mut e, set(Some(id), bridge(), net, false));
    place(&mut e, Command::RemoveFixedCopper { object_id: id });
    assert!(open(e.snapshot()));
}

#[test]
fn same_net_chain_joins_pads_and_pours_without_crossing_layers() {
    let mut e = Engine::new(power_io());
    let left = place(
        &mut e,
        set(None, vec![mm(3., 11.5), mm(5., 12.5)], None, true),
    );
    let right = place(
        &mut e,
        set(None, vec![mm(6., 11.5), mm(8., 12.5)], None, true),
    );
    let net = e.snapshot().pcb.board.fixed_copper[0].net_id.unwrap();
    let middle = vec![mm(4.8, 11.75), mm(6.2, 12.25)];
    let mut cmd = set(None, middle.clone(), Some(net), false);
    if let Command::SetFixedCopper { layer, .. } = &mut cmd {
        *layer = Layer::BottomCopper;
    }
    let id = place(&mut e, cmd);
    assert!(open(e.snapshot()));
    place(&mut e, set(Some(id), middle, Some(net), false));
    assert!(!open(e.snapshot()));
    assert!(geometry::connected_copper(e.snapshot(), left).contains(&right));
    place(&mut e, Command::RemoveFixedCopper { object_id: id });
    let original = e.snapshot().pcb.board.fixed_copper.clone();
    let mut poly = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(net),
        vec![
            mm(4.8, 11.75),
            mm(6.2, 11.75),
            mm(6.2, 12.25),
            mm(4.8, 12.25),
        ],
    );
    poly.same_net = Some(eda_model::pcb::SameNet::All);
    poly.neck = 0;
    place(
        &mut e,
        Command::SetPolygons {
            polygons: vec![poly],
        },
    );
    pours::invalidate();
    assert!(!open(e.snapshot()));
    assert_eq!(e.snapshot().pcb.board.fixed_copper, original);
    e.execute(e.revision(), Command::SetPolygons { polygons: vec![] })
        .unwrap();
    assert!(open(e.snapshot()));
}

#[test]
fn unassigned_metal_clearance_and_explicit_short_are_distinct() {
    let mut e = Engine::new(power_io());
    let id = place(&mut e, set(None, bridge(), None, false));
    assert!(open(e.snapshot()));
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE" && f.object_ids.contains(&id))
    );
    place(&mut e, set(Some(id), bridge(), None, true));
    let other = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .unwrap()
        .id;
    let mark = |id, y| set(id, vec![mm(5., y), mm(6., 13.)], Some(other), false);
    let foreign = place(&mut e, mark(None, 12.55));
    let check = |e: &Engine| {
        checks::drc(e.snapshot())
            .into_iter()
            .find(|f| {
                f.rule_id == "DRC_CLEARANCE"
                    && f.object_ids.contains(&id)
                    && f.object_ids.contains(&foreign)
            })
            .unwrap()
    };
    assert!(check(&e).measured.unwrap() > 0);
    place(&mut e, mark(Some(foreign), 12.4));
    assert_eq!(check(&e).measured, Some(0));
    assert!(check(&e).explanation.contains("Short"));
}

#[test]
fn pushed_route_cannot_cross_or_hide_inside_a_foreign_fill() {
    let mut e = Engine::new(power_io());
    place(&mut e, set(None, bridge(), None, true));
    let gnd = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .unwrap()
        .id;
    let rev = e.revision();
    for (a, b) in [("10", "13"), ("11.9", "12.1")] {
        let at = |y: &str| Coordinate {
            x: "5".into(),
            y: y.into(),
            unit: Unit::Millimeter,
        };
        let cmd = Command::CommitRoute {
            net_id: gnd,
            vertices: vec![at(a), at(b)],
            layer: Layer::TopCopper,
            width: "0.25".into(),
            width_unit: Unit::Millimeter,
            push_obstacles: true,
            push_vias: false,
            loop_removal: Default::default(),
            radius_um: None,
            auto_neck: false,
            remove_antennas: false,
            walkaround: false,
        };
        let error = e.execute(rev, cmd).unwrap_err();
        assert!(error.to_string().contains("Fixed copper"), "{error}");
        assert_eq!(rev, e.revision());
    }
}

#[test]
fn assigned_islands_require_real_connections_before_a_track_is_added() {
    let mut e = Engine::new(power_io());
    place(&mut e, set(None, bridge(), None, true));
    let net = e.snapshot().pcb.board.fixed_copper[0].net_id;
    let shape = vec![mm(4., 7.), mm(5., 7.5)];
    let id = place(&mut e, set(None, shape.clone(), None, false));
    assert!(!open(e.snapshot()));
    place(&mut e, set(Some(id), shape, net, false));
    let findings = checks::drc(e.snapshot());
    let issue = findings
        .iter()
        .find(|f| f.rule_id == "DRC_UNROUTED")
        .unwrap();
    assert!(issue.object_ids.contains(&id));
    place(
        &mut e,
        set(None, vec![mm(4.2, 7.25), mm(4.8, 11.75)], net, false),
    );
    assert!(!open(e.snapshot()));
}

#[test]
fn ordered_rotated_fill_round_trips_and_rejects_skew_or_fold() {
    let mut e = Engine::new(power_io());
    let points = vec![
        Point::new(1000000, 1000000),
        Point::new(1800000, 1600000),
        Point::new(1680000, 1760000),
        Point::new(880000, 1160000),
    ];
    let fill = |id, vertices| Command::SetFixedCopper {
        object_id: id,
        kind: CopperKind::Fill,
        layer: Layer::TopCopper,
        vertices,
        net_id: None,
        auto_net: false,
        locked: false,
    };
    let id = place(&mut e, fill(None, points.clone()));
    let pcb = &e.snapshot().pcb;
    let saved = decode_pcb(&encode_pcb(pcb).unwrap()).unwrap();
    assert_eq!(saved.board.fixed_copper[0].vertices, points);
    let mut skew = points.clone();
    skew[2].x += 100;
    skew[3].x += 100;
    let mut fold = points.clone();
    fold.swap(2, 3);
    let rev = e.revision();
    let tip = e.undo_tip();
    for bad in [skew, fold, points[0..3].to_vec()] {
        assert!(e.execute(rev, fill(Some(id), bad)).is_err());
        assert_eq!(rev, e.revision());
        assert_eq!(tip, e.undo_tip());
    }
    assert!(e.execute(rev, fill(Some(Id::new_v4()), points)).is_err());
    place(&mut e, fill(Some(id), bridge()));
    assert!(
        e.execute(rev, Command::RemoveFixedCopper { object_id: id })
            .is_err()
    );
}
