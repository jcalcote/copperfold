use eda_engine::commands::move_schematic_wire_segment as slide;
use eda_engine::{Command, Coordinate, Engine, EngineError, checks, connectivity, fixture};
use eda_format::project_io::load_project;
use eda_model::{Id, NetLabel, Point, Unit, Wire};

fn mm(value: &str) -> i64 {
    eda_model::units::parse_length(value, Unit::Millimeter).unwrap()
}

#[test]
fn slide_power_rail_carries_four_tees_and_restores_exact_geometry() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = load_project(&manifest).unwrap();
    let sheet = &original.schematic;
    let label = sheet
        .labels
        .iter()
        .find(|l| l.name == "+5V" && l.position.y == mm("35"))
        .unwrap();
    let net = connectivity::compile(&original)
        .into_iter()
        .find(|n| n.drawing_ids.contains(&label.id))
        .unwrap();
    let rail = sheet
        .wires
        .iter()
        .find(|w| {
            net.drawing_ids.contains(&w.id)
                && w.vertices.len() == 2
                && w.vertices.iter().all(|p| p.y == label.position.y)
        })
        .unwrap();
    let arms: Vec<_> = sheet
        .wires
        .iter()
        .filter(|w| {
            w.id != rail.id && w.vertices[0].y == mm("35") && net.drawing_ids.contains(&w.id)
        })
        .collect();
    assert_eq!(arms.len(), 4);
    let dots: Vec<_> = sheet
        .junctions
        .iter()
        .filter(|j| arms.iter().any(|arm| arm.vertices[0] == j.position))
        .collect();
    assert_eq!(dots.len(), 4);
    let mut engine = Engine::new(original.clone());
    let y = label.position.y + sheet.sheets[0].snap_grid_native;
    let action = engine
        .execute(
            engine.revision(),
            Command::MoveSchematicWireSegment {
                wire_id: rail.id,
                segment_index: 0,
                target: Coordinate {
                    x: "0".into(),
                    y: y.to_string(),
                    unit: Unit::Native,
                },
            },
        )
        .unwrap();
    let moved = engine.snapshot();
    assert_eq!(action.changed_object_ids.len(), 10);
    for arm in arms {
        assert!(action.changed_object_ids.contains(&arm.id));
        let path = &moved
            .schematic
            .wires
            .iter()
            .find(|w| w.id == arm.id)
            .unwrap()
            .vertices;
        assert_eq!(
            path.as_slice(),
            [Point::new(arm.vertices[0].x, y), arm.vertices[1]]
        );
    }
    for dot in dots {
        assert!(
            moved
                .schematic
                .junctions
                .iter()
                .any(|j| j.id == dot.id && j.position == Point::new(dot.position.x, y))
        );
    }
    assert!(
        moved
            .schematic
            .labels
            .iter()
            .any(|l| l.id == label.id && l.position == Point::new(label.position.x, y))
    );
    assert_eq!(
        connectivity::compile(&original),
        connectivity::compile(moved)
    );
    assert!(checks::erc(moved).is_empty());
    let mut returned = moved.clone();
    slide(&mut returned, rail.id, 1, label.position).unwrap();
    assert_eq!(returned.schematic.wires, sheet.wires);
    assert_eq!(returned.schematic.junctions, sheet.junctions);
    assert_eq!(returned.schematic.labels, sheet.labels);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: action.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().schematic.wires, sheet.wires);
    assert_eq!(engine.snapshot().schematic.junctions, sheet.junctions);
    assert_eq!(engine.snapshot().schematic.labels, sheet.labels);

    let mut blocked = original.clone();
    let j2 = sheet
        .components
        .iter()
        .find(|c| c.designator == "J2")
        .unwrap();
    let ground_pin = connectivity::compile(&original)
        .into_iter()
        .flat_map(|n| n.pins)
        .find(|p| p.component_id == j2.id && p.number == "2")
        .unwrap();
    for y in [mm("43"), mm("60")] {
        let error = slide(&mut blocked, rail.id, 0, Point::new(0, y)).unwrap_err();
        assert_eq!(
            error,
            EngineError::SchematicPinConflict {
                pin: "J2-2".into(),
                position: ground_pin.position
            }
        );
        assert_eq!(blocked, original);
    }
}

#[test]
fn vertical_rail_carries_implicit_tee_without_merging_separate_same_named_runs() {
    let mut s = fixture::empty_project("Vertical rail");
    let sheet_id = s.schematic.sheets[0].id;
    let wire = |a, b| Wire {
        width_um: None,
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id,
        vertices: vec![a, b],
    };
    let rail = wire(Point::new(0, 100), Point::new(0, 0));
    let arm = wire(Point::new(-80, 40), Point::new(0, 40));
    let separate = wire(Point::new(20, 20), Point::new(90, 20));
    let name = |position| NetLabel {
        style: Default::default(),
        color: Default::default(),
        power: None,
        global: false,
        id: Id::new_v4(),
        sheet_id,
        position,
        name: "COMMON".into(),
    };
    s.schematic.wires = vec![rail.clone(), arm, separate];
    s.schematic.labels = vec![name(Point::new(0, 60)), name(Point::new(50, 20))];
    let before = s.clone();
    slide(&mut s, rail.id, 0, Point::new(10, 0)).unwrap();
    assert_eq!(s.schematic.wires[1].vertices[1], Point::new(10, 40));
    assert!(connectivity::schematic_junctions(&s).contains(&(sheet_id, Point::new(10, 40))));
    assert!(s.schematic.junctions.is_empty());
    let moved = s.clone();
    assert_eq!(
        slide(&mut s, rail.id, 1, Point::new(20, 0)),
        Err(EngineError::ConnectivityChanged)
    );
    assert_eq!(s, moved);
    slide(&mut s, rail.id, 1, Point::new(0, 0)).unwrap();
    assert_eq!(s, before);
}
