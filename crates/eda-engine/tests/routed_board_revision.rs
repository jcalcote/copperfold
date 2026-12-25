use eda_engine::{Command, Coordinate, Engine, checks, eco};
use eda_model::{Layer, Unit};
use std::path::Path;

fn mm(x: &str, y: &str) -> Coordinate {
    Coordinate {
        x: x.into(),
        y: y.into(),
        unit: Unit::Millimeter,
    }
}

#[test]
fn adding_a_surface_test_point_keeps_every_original_route_and_placement() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = eda_format::project_io::load_project(&path).unwrap();
    let tp4 = original
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap();
    let net = original
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "IO_IN")
        .unwrap();
    let mut engine = Engine::new(original.clone());

    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                sheet_id: tp4.sheet_id,
                symbol_id: tp4.symbol_id,
                footprint_id: tp4.footprint_id,
                designator: "TP6".into(),
                value: "IO_IN".into(),
                rotation: 90,
                position: mm("84", "100"),
            },
        )
        .unwrap();
    let pin = eda_engine::connectivity::compile(engine.snapshot())
        .into_iter()
        .flat_map(|n| n.pins)
        .find(|pin| pin.component_id == engine.snapshot().schematic.components.last().unwrap().id)
        .unwrap();
    engine
        .execute(
            engine.revision(),
            Command::PlaceWire {
                sheet_id: tp4.sheet_id,
                vertices: vec![
                    Coordinate {
                        x: pin.position.x.to_string(),
                        y: pin.position.y.to_string(),
                        unit: Unit::Native,
                    },
                    mm("84", "125"),
                ],
            },
        )
        .unwrap();
    assert!(checks::erc(engine.snapshot()).is_empty());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(proposal.rows.len(), 2);
    assert!(proposal.rows.iter().all(|row| row.valid));
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
                proposal,
            },
        )
        .unwrap();
    let tp6 = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "TP6")
        .unwrap()
        .id;
    let location = mm("44", "15");
    engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: tp6,
                position: location.clone(),
                rotation: 0.into(),
                bottom: false,
            },
        )
        .unwrap();
    let open = checks::drc(engine.snapshot());
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].rule_id, "DRC_UNROUTED");
    assert_eq!(open[0].position, Some(location.to_native().unwrap()));
    let route = engine
        .execute(
            engine.revision(),
            Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                net_id: net.id,
                layer: Layer::TopCopper,
                width: "0.25".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![location, mm("44", "13.08")],
                push_vias: false,
                push_obstacles: true,
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    let revised = engine.snapshot().pcb.clone();
    assert!(checks::drc(engine.snapshot()).is_empty());
    assert!(
        eco::propose(engine.snapshot(), engine.revision())
            .rows
            .is_empty()
    );
    assert_eq!(revised.vias, original.pcb.vias);
    assert_eq!(revised.board, original.pcb.board);
    assert_eq!(
        revised.applied_constraints,
        original.pcb.applied_constraints
    );
    assert_eq!(
        &revised.components[..revised.components.len() - 1],
        original.pcb.components
    );
    assert_eq!(&revised.pads[..revised.pads.len() - 1], original.pcb.pads);
    assert_eq!(
        &revised.tracks[..revised.tracks.len() - 1],
        original.pcb.tracks
    );
    let pad = revised.pads.last().unwrap();
    assert_eq!(pad.component_id, tp6);
    assert_eq!(pad.net_id, Some(net.id));
    let mut expected_nets = original.pcb.nets.clone();
    let members = &mut expected_nets
        .iter_mut()
        .find(|n| n.id == net.id)
        .unwrap()
        .member_pad_ids;
    members.push(pad.id);
    members.sort();
    assert_eq!(revised.nets, expected_nets);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: route,
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, original.pcb.tracks);
    assert_eq!(checks::drc(engine.snapshot()), open);
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: route,
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, revised.tracks);
    assert!(checks::drc(engine.snapshot()).is_empty());
}
