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
                object_id: trunk.id,
                position: coord(point(6., 3.)),
                layer: top
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot().pcb, s.pcb);
}
