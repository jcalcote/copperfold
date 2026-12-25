use eda_engine::{
    Command, Coordinate, Engine, EngineError, checks, connectivity, eco, unroute, wire_insert,
};
use eda_model::{Id, Layer, Point, ProjectState, Track, Unit, Via};
use std::path::Path;

fn routed() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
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
fn mm(x: f64) -> i64 {
    (x * 50_000_000. / 127.).round() as i64
}
fn point(x: f64, y: f64) -> Point {
    Point::new(mm(x), mm(y))
}
fn move_label(state: &mut ProjectState) -> Point {
    let label = state
        .schematic
        .labels
        .iter_mut()
        .filter(|l| l.name == "IO_IN")
        .max_by_key(|l| l.position.x)
        .unwrap();
    let wire = state
        .schematic
        .wires
        .iter_mut()
        .find(|w| w.vertices.contains(&label.position))
        .unwrap();
    label.position.x = mm(125.);
    *wire.vertices.last_mut().unwrap() = label.position;
    label.position
}
#[test]
fn inserted_resistor_splits_only_the_connector_and_undo_restores_wire() {
    let mut state = routed();
    let anchor = move_label(&mut state);
    let part = state
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap();
    let symbol = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == part.symbol_id)
        .unwrap();
    let plan = wire_insert::candidate(
        &state,
        part.sheet_id,
        symbol,
        point(145., 127.5),
        90,
        mm(0.25),
    )
    .unwrap();
    let plan = plan.unwrap();
    assert_eq!(plan.origin.y, anchor.y);
    let sheet = part.sheet_id;
    let cmd = Command::AddComponent {
        catalog_part: None,
        package_id: None,
        mirrored: false,
        cut_wire: Some(plan.wire_id),
        sheet_id: sheet,
        symbol_id: symbol.id,
        footprint_id: part.footprint_id,
        position: coord(plan.origin),
        rotation: 90,
        designator: "R2".into(),
        value: "1k".into(),
    };
    let mut blocked = state.clone();
    blocked
        .schematic
        .labels
        .iter_mut()
        .find(|l| l.position == anchor)
        .unwrap()
        .position = plan.origin;
    let mut blocked = Engine::new(blocked);
    assert!(matches!(
        blocked.execute(blocked.revision(), cmd.clone()),
        Err(EngineError::WireInsertion(_))
    ));
    assert!(blocked.undo_tip().is_none());
    let mut engine = Engine::new(state.clone());
    let tx = engine
        .execute(engine.revision(), cmd)
        .unwrap()
        .transaction_id
        .unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().schematic.wires, state.schematic.wires);
    assert_eq!(
        engine.snapshot().schematic.components,
        state.schematic.components
    );
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    engine
        .execute(
            engine.revision(),
            Command::PlaceNetLabel {
                sheet_id: sheet,
                name: "IO_IN_RAW".into(),
                position: coord(Point::new(mm(161.), anchor.y)),
            },
        )
        .unwrap();
    let snapshot = engine.snapshot();
    assert!(checks::erc(snapshot).is_empty());
    let nets = connectivity::compile(snapshot);
    for (name, expected) in [
        ("IO_IN", vec!["R2-2", "TP4-1", "U2-2"]),
        ("IO_IN_RAW", vec!["J3-3", "R2-1"]),
    ] {
        let net = nets
            .iter()
            .find(|n| n.names.iter().any(|x| x == name))
            .unwrap();
        let mut members: Vec<_> = net
            .pins
            .iter()
            .map(|p| {
                format!(
                    "{}-{}",
                    snapshot
                        .schematic
                        .components
                        .iter()
                        .find(|c| c.id == p.component_id)
                        .unwrap()
                        .designator,
                    p.number
                )
            })
            .collect();
        members.sort();
        assert_eq!(members, expected);
    }
    let proposal = eco::propose(snapshot, engine.revision());
    let ids: Vec<_> = proposal.rows.iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), 2);
    assert!(eco::validate_rows(&proposal, &ids).iter().all(|r| r.valid));
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids: ids,
            },
        )
        .unwrap();
    let snapshot = engine.snapshot();
    let io = state.pcb.nets.iter().find(|n| n.name == "IO_IN").unwrap();
    for t in state.pcb.tracks.iter().filter(|t| t.net_id == io.id) {
        let plan = unroute::connection(snapshot, t.id, t.vertices[1], t.layer).unwrap();
        assert_eq!(plan.track_count(), 1);
        assert!(plan.intervals.iter().all(|e| e.track == t.id));
    }
}

fn track(net: Id, layer: Layer, points: &[(f64, f64)]) -> Track {
    Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id: net,
        layer,
        width: mm(0.2),
        vertices: points.iter().map(|&(x, y)| point(x, y)).collect(),
    }
}

#[test]
fn branch_tap_preserves_trunk_and_partial_trunk_keeps_identity() {
    let mut s = routed();
    let net = s.pcb.nets[0].id;
    let top = Layer::TopCopper;
    let trunk = track(net, top, &[(4., 3.), (17., 3.)]);
    let tap = track(net, top, &[(10., 3.), (10., 5.)]);
    s.pcb.tracks = vec![trunk.clone(), tap.clone()];
    s.pcb.vias.clear();
    s.pcb.pads.clear();
    let from_tap = unroute::connection(&s, tap.id, point(10., 4.), top).unwrap();
    assert!(from_tap.intervals.iter().all(|e| e.track == tap.id));
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(
            e.revision(),
            Command::UnrouteConnection {
                include_locked: None,
                object_id: trunk.id,
                position: coord(point(6., 3.)),
                layer: top,
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks[0].id, trunk.id);
    assert_eq!(
        e.snapshot().pcb.tracks[0].vertices,
        vec![point(10., 3.), point(17., 3.)]
    );
    assert_eq!(e.snapshot().pcb.tracks[1], tap);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
}

#[test]
fn through_via_follows_both_layers_until_a_branch_appears() {
    let mut s = routed();
    s.pcb.pads.clear();
    let net = s.pcb.nets[0].id;
    let v = Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        locked: false,
        id: Id::new_v4(),
        net_id: net,
        position: point(10., 3.),
        diameter: mm(0.6),
        drill: mm(0.3),
        layer_mask: 3,
        testpoints: Default::default(),
        tented: Default::default(),
    };
    s.pcb.vias = vec![v.clone()];
    s.pcb.tracks = vec![
        track(net, Layer::TopCopper, &[(4., 3.), (10., 3.)]),
        track(net, Layer::BottomCopper, &[(10., 3.), (10., 6.)]),
    ];
    let plan = unroute::connection(&s, v.id, v.position, Layer::BottomCopper).unwrap();
    assert_eq!(plan.track_count(), 2);
    assert_eq!(plan.vias, vec![v.id]);
    s.pcb
        .tracks
        .push(track(net, Layer::TopCopper, &[(10., 3.), (17., 3.)]));
    let plan = unroute::connection(&s, v.id, v.position, Layer::BottomCopper).unwrap();
    assert!(plan.intervals.iter().all(|e| e.track == s.pcb.tracks[1].id));
    assert!(plan.vias.is_empty());
}

#[test]
fn unroute_from_plated_pad_prefers_active_layer() {
    let mut s = routed();
    let j3 = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J3")
        .unwrap()
        .id;
    let pad = s
        .pcb
        .pads
        .iter()
        .find(|p| p.component_id == j3 && p.number == "3")
        .unwrap();
    let p = eda_engine::geometry::lands(&s)
        .iter()
        .find(|l| l.object_id == pad.id)
        .unwrap()
        .shape
        .center();
    let bottom = Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id: pad.net_id.unwrap(),
        width: mm(0.25),
        layer: Layer::BottomCopper,
        vertices: vec![p, Point::new(p.x + mm(1.), p.y)],
    };
    s.pcb.tracks.push(bottom.clone());
    let plan = unroute::connection(&s, pad.id, p, Layer::BottomCopper).unwrap();
    assert!(plan.intervals.iter().all(|e| e.track == bottom.id));
    // J3.3 has two top arms. Picking the pad cannot choose between them.
    assert!(unroute::connection(&s, pad.id, p, Layer::TopCopper).is_none());
    let arm = s
        .pcb
        .tracks
        .iter()
        .position(|t| t.layer == Layer::TopCopper && t.vertices.first() == Some(&p))
        .unwrap();
    s.pcb.tracks.remove(arm);
    let plan = unroute::connection(&s, pad.id, p, Layer::TopCopper).unwrap();
    assert_eq!(plan.track_count(), 1);
    assert!(plan.intervals.iter().all(|e| e.layer == Layer::TopCopper));
}

#[test]
fn redundant_wire_vertices_are_cut_but_ambiguous_wires_are_rejected() {
    let mut s = routed();
    let anchor = move_label(&mut s);
    let part = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .clone();
    let symbol = s
        .symbols
        .symbols
        .iter()
        .find(|v| v.id == part.symbol_id)
        .unwrap()
        .clone();
    let origin = Point::new(mm(145.), anchor.y);
    let w = s
        .schematic
        .wires
        .iter_mut()
        .find(|w| w.vertices.contains(&anchor))
        .unwrap();
    w.vertices.insert(1, origin);
    let wire = w.clone();
    let pick = |s: &ProjectState| wire_insert::candidate(s, part.sheet_id, &symbol, origin, 90, 0);
    assert!(pick(&s).unwrap().is_some());
    let mut engine = Engine::new(s.clone());
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: Some(wire.id),
                sheet_id: part.sheet_id,
                symbol_id: part.symbol_id,
                footprint_id: part.footprint_id,
                position: coord(origin),
                rotation: 90,
                designator: "R2".into(),
                value: "1k".into(),
            },
        )
        .unwrap();
    assert!(
        engine
            .snapshot()
            .schematic
            .wires
            .iter()
            .all(|w| !w.vertices.contains(&origin))
    );
    s.schematic.wires.push(eda_model::Wire {
        id: Id::new_v4(),
        ..wire
    });
    assert!(matches!(pick(&s), Err(EngineError::WireInsertion(_))));
}

#[test]
fn crossing_without_a_pickable_branch_node_preserves_copper() {
    let mut s = routed();
    let net = s.pcb.nets[0].id;
    let top = Layer::TopCopper;
    let trunk = track(net, top, &[(4., 3.), (16., 3.)]);
    s.pcb.tracks = vec![trunk.clone(), track(net, top, &[(10., 2.), (10., 5.)])];
    s.pcb.vias.clear();
    s.pcb.pads.clear();
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::UnrouteConnection {
                include_locked: None,
                object_id: trunk.id,
                position: coord(point(6., 3.)),
                layer: top
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn component_unroute_stops_mid_record_at_a_remote_pad_and_retains_the_tail() {
    let mut s = routed();
    let j1 = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J1")
        .unwrap()
        .id;
    s.pcb.tracks.truncate(1);
    s.pcb.vias.clear();
    let t = &mut s.pcb.tracks[0];
    let id = t.id;
    let [start, pad] = [t.vertices[0], t.vertices[1]];
    let tip = Point::new(pad.x + mm(2.), pad.y);
    t.vertices[1] = tip;
    let plan = unroute::component(&s, j1).unwrap();
    assert_eq!(plan.intervals.len(), 1);
    assert_eq!(plan.intervals[0].ends, [start, pad]);
    let mut engine = Engine::new(s.clone());
    let tx = engine
        .execute(
            engine.revision(),
            Command::UnrouteComponent {
                component_id: j1,
                include_locked: false,
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    let result = &engine.snapshot().pcb;
    assert_eq!(result.tracks.len(), 1);
    assert_eq!(result.tracks[0].id, id);
    assert_eq!(result.tracks[0].vertices, [pad, tip]);
    assert_eq!(result.pads, s.pcb.pads);
    assert_eq!(result.nets, s.pcb.nets);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, s.pcb.tracks);
}

#[test]
fn component_unroute_follows_a_branched_via_and_respects_locked_objects() {
    let mut s = routed();
    let j1 = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J1")
        .unwrap()
        .id;
    let net = s.pcb.tracks[0].net_id;
    let mut via = s.pcb.vias[0].clone();
    via.net_id = net;
    via.position = point(5., 12.);
    via.locked = true;
    s.pcb.vias = vec![via.clone()];
    let mut arm = track(net, Layer::BottomCopper, &[(5., 12.), (5., 7.)]);
    arm.locked = true;
    s.pcb.tracks = vec![
        track(net, Layer::TopCopper, &[(3., 12.), (8., 12.)]),
        arm.clone(),
    ];
    let plan = unroute::component(&s, j1).unwrap();
    assert_eq!(plan.intervals.len(), 3);
    assert_eq!(plan.vias, [via.id]);
    assert_eq!(plan.locked_count(&s.pcb), 2);
    let mut engine = Engine::new(s.clone());
    let cmd = |include_locked| Command::UnrouteComponent {
        component_id: j1,
        include_locked,
    };
    let tx = engine
        .execute(engine.revision(), cmd(false))
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, [arm]);
    assert_eq!(engine.snapshot().pcb.vias, [via]);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    engine.execute(engine.revision(), cmd(true)).unwrap();
    assert!(engine.snapshot().pcb.tracks.is_empty());
    assert!(engine.snapshot().pcb.vias.is_empty());
}

#[test]
fn locked_connection_requires_explicit_authorization() {
    let mut s = routed();
    s.pcb.tracks[0].locked = true;
    let t = &s.pcb.tracks[0];
    let cmd = |include_locked| Command::UnrouteConnection {
        object_id: t.id,
        layer: t.layer,
        position: coord(t.vertices[0]),
        include_locked,
    };
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(e.execute(rev, cmd(None)).is_err());
    assert!(
        e.execute(rev, cmd(Some(false)))
            .unwrap()
            .transaction_id
            .is_none()
    );
    assert_eq!(e.revision(), rev);
    let tx = e
        .execute(rev, cmd(Some(true)))
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks[1..]);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
}

#[test]
fn every_power_io_package_has_a_scoped_component_unroute_preview() {
    let s = routed();
    let mut failed = Vec::new();
    for c in &s.pcb.components {
        let nets: std::collections::HashSet<_> = s
            .pcb
            .pads
            .iter()
            .filter(|p| p.component_id == c.id)
            .filter_map(|p| p.net_id)
            .collect();
        let Ok(plan) = unroute::component(&s, c.id) else {
            failed.push(&c.designator);
            continue;
        };
        if plan.intervals.is_empty() {
            failed.push(&c.designator);
            continue;
        }
        let mut engine = Engine::new(s.clone());
        let tx = engine
            .execute(
                engine.revision(),
                Command::UnrouteComponent {
                    component_id: c.id,
                    include_locked: false,
                },
            )
            .unwrap()
            .transaction_id
            .unwrap();
        for t in s.pcb.tracks.iter().filter(|t| !nets.contains(&t.net_id)) {
            assert!(engine.snapshot().pcb.tracks.contains(t));
        }
        for v in s.pcb.vias.iter().filter(|v| !nets.contains(&v.net_id)) {
            assert!(engine.snapshot().pcb.vias.contains(v));
        }
        engine
            .execute(engine.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(engine.snapshot().pcb.tracks, s.pcb.tracks);
        assert_eq!(engine.snapshot().pcb.vias, s.pcb.vias);
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn component_unroute_includes_the_last_bend_into_a_pad_without_following_other_arms() {
    let s = routed();
    let id = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "U1")
        .unwrap()
        .id;
    let plan = unroute::component(&s, id).unwrap();
    // U1's ground leg touches C1's land at its elbow, then runs to its
    // center. Both intervals belong to U1, the other GND arms stay.
    let ground = s.pcb.tracks[19].id;
    assert_eq!(
        plan.intervals.iter().filter(|e| e.track == ground).count(),
        2
    );
    for t in [&s.pcb.tracks[17], &s.pcb.tracks[18]] {
        assert!(!plan.intervals.iter().any(|e| e.track == t.id));
    }
}

#[test]
fn unroute_includes_diagonal_approach_and_rejects_foreign_pad_seed() {
    let mut s = routed();
    let id = s.pcb.tracks[0].id;
    let p = point(3., 12.);
    s.pcb.tracks[0].vertices = vec![p, point(3.5, 12.5), point(7.5, 12.5), point(8., 12.)];
    let plan = unroute::connection(&s, id, point(5., 12.5), Layer::TopCopper).unwrap();
    assert_eq!(plan.intervals.len(), 3);
    let pad = eda_engine::geometry::lands(&s)
        .into_iter()
        .find(|l| l.shape.center() == p)
        .unwrap();
    s.pcb.tracks[0].net_id = Id::new_v4();
    assert!(unroute::connection(&s, pad.object_id, p, Layer::TopCopper).is_none());
}

#[test]
fn component_unroute_stops_at_changed_net_pad() {
    let mut s = routed();
    let component = |name: &str| {
        s.pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap()
            .id
    };
    let j = component("J1");
    let f = component("F1");
    let other = s.pcb.tracks[1].net_id;
    let t = &mut s.pcb.tracks[0];
    let pad = t.vertices[1];
    let tip = Point::new(pad.x + 800000, pad.y);
    t.vertices.push(tip);
    let id = t.id;
    let p = s
        .pcb
        .pads
        .iter_mut()
        .find(|p| p.component_id == f && p.net_id == Some(t.net_id))
        .unwrap();
    p.net_id = Some(other);
    for n in &mut s.pcb.nets {
        n.member_pad_ids.retain(|x| *x != p.id);
        if n.id == other {
            n.member_pad_ids.push(p.id);
        }
    }
    assert!(
        !unroute::component(&s, f)
            .unwrap()
            .intervals
            .iter()
            .any(|r| r.track == id)
    );
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::UnrouteComponent {
            component_id: j,
            include_locked: false,
        },
    )
    .unwrap();
    let tail = e.snapshot().pcb.tracks.iter().find(|t| t.id == id).unwrap();
    assert_eq!(tail.vertices, [pad, tip]);
}
