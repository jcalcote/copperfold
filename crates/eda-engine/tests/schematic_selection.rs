use eda_engine::{
    Command, Coordinate, Engine,
    commands::SchematicWiring,
    connectivity,
    schematic_selection::{Block, Transform},
};
use eda_model::{Id, Point, ProjectState, Unit};
use std::path::Path;

fn project() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn branch(s: &ProjectState) -> Vec<Id> {
    let led = connectivity::compile(s)
        .into_iter()
        .find(|net| net.names == ["LED_A"])
        .unwrap();
    led.drawing_ids
        .into_iter()
        .chain(led.pins.iter().map(|p| p.component_id))
        .collect()
}
fn at(p: Point) -> Coordinate {
    Coordinate {
        x: p.x.to_string(),
        y: p.y.to_string(),
        unit: Unit::Native,
    }
}

#[test]
fn mirrored_symbol_maps_the_same_numbered_pins_through_save_and_undo() {
    let s = project();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap();
    let origin = Point::new(5_000_000, 6_000_000);
    let symbol = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == c.symbol_id)
        .unwrap();
    let mut engine = Engine::new(s.clone());
    for rotation in [0, 90, 180, 270] {
        let result = engine
            .execute(
                engine.revision(),
                Command::TransformSchematicComponent {
                    component_id: c.id,
                    position: at(origin),
                    rotation,
                    mirrored: true,
                    wiring: SchematicWiring::Move,
                    snap_grid_native: 196850,
                },
            )
            .unwrap();
        let changed = engine.snapshot();
        assert_eq!(s.schematic.bindings, changed.schematic.bindings);
        assert_eq!(s.schematic.wires, changed.schematic.wires);
        let doc = eda_format::model_codec::encode_schematic(&changed.schematic).unwrap();
        let read = eda_format::model_codec::decode_schematic(&doc).unwrap();
        assert_eq!(read, changed.schematic);
        let pins: Vec<_> = connectivity::compile(changed)
            .into_iter()
            .flat_map(|net| net.pins)
            .filter(|p| p.component_id == c.id)
            .collect();
        for pin in &symbol.pins {
            let (x, y) = (-pin.position.x, pin.position.y);
            let (dx, dy) = match rotation {
                0 => (x, y),
                90 => (-y, x),
                180 => (-x, -y),
                _ => (y, -x),
            };
            let actual = pins.iter().find(|p| p.symbol_pin_id == pin.id).unwrap();
            assert_eq!(actual.position, Point::new(origin.x + dx, origin.y + dy));
            assert_eq!(actual.number, pin.number);
        }
        engine
            .execute(
                engine.revision(),
                Command::Undo {
                    transaction_id: result.transaction_id.unwrap(),
                },
            )
            .unwrap();
        assert_eq!(
            s.schematic.components,
            engine.snapshot().schematic.components
        );
    }
}

#[test]
fn drag_moves_a_whole_wired_branch_and_rejects_a_short_atomically() {
    let s = project();
    let ids = branch(&s);
    assert_eq!(ids.len(), 4);
    let t = Transform {
        anchor: Point::default(),
        destination: Point::new(3_149_600, 0),
        rotation: 0,
    };
    let mut engine = Engine::new(s.clone());
    let cmd = |transform| Command::RepositionSchematicSelection {
        object_ids: ids.clone(),
        transform,
        keep_connections: true,
    };
    let result = engine.execute(engine.revision(), cmd(t)).unwrap();
    assert_eq!(branch(engine.snapshot()), ids);
    assert_eq!(
        s.schematic.wires.len(),
        engine.snapshot().schematic.wires.len()
    );
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(s.schematic.wires, engine.snapshot().schematic.wires);
    let led = s
        .schematic
        .labels
        .iter()
        .find(|x| x.name == "LED_A")
        .unwrap();
    let other = s.schematic.labels.iter().find(|x| x.name == "GND").unwrap();
    let revision = engine.revision();
    assert!(
        engine
            .execute(
                revision,
                cmd(Transform {
                    anchor: led.position,
                    destination: other.position,
                    rotation: 0
                })
            )
            .is_err()
    );
    assert_eq!(engine.revision(), revision);
    assert_eq!(
        s.schematic.components,
        engine.snapshot().schematic.components
    );
    assert_eq!(s.schematic.wires, engine.snapshot().schematic.wires);
}

#[test]
fn pasted_branch_rekeys_parts_and_bindings_but_preserves_named_net_and_clipboard_values() {
    let mut s = project();
    let ids = branch(&s);
    let block = Block::capture(&s, &ids).unwrap();
    let anchor = block.anchor().unwrap();
    let original = block.components[0].clone();
    s.schematic
        .components
        .iter_mut()
        .find(|c| c.id == original.id)
        .unwrap()
        .value = "changed after copy".into();
    let mut engine = Engine::new(s.clone());
    let sheet = s.schematic.sheets[0].id;
    let result = engine
        .execute(
            engine.revision(),
            Command::PasteSchematicSelection {
                sheet_id: sheet,
                block: Box::new(block.clone()),
                transform: Transform {
                    anchor,
                    destination: Point::new(2_000_000, 4_000_000),
                    rotation: 90,
                },
                reset_designators: true,
            },
        )
        .unwrap();
    let after = engine.snapshot();
    let copies = &after.schematic.components[s.schematic.components.len()..];
    assert_eq!(copies.len(), 2);
    assert_eq!(copies[0].value, original.value);
    for (src, dst) in block.components.iter().zip(copies) {
        assert_ne!(src.id, dst.id);
        assert!(dst.designator.ends_with('?'));
        assert_eq!(dst.footprint_id, src.footprint_id);
        let bindings = |id| {
            after
                .schematic
                .bindings
                .iter()
                .filter(|b| b.component_id == id)
                .map(|b| (b.symbol_pin_id, b.footprint_pad_id))
                .collect::<Vec<_>>()
        };
        assert_eq!(bindings(src.id), bindings(dst.id));
    }
    let net = connectivity::compile(after)
        .into_iter()
        .find(|n| n.names == ["LED_A"])
        .unwrap();
    assert_eq!(net.pins.len(), 4);
    let copied = after.schematic.clone();
    let tx = result.transaction_id.unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(
        engine.snapshot().schematic.components,
        s.schematic.components
    );
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().schematic.bindings, copied.bindings);
    assert_eq!(engine.snapshot().schematic.components, copied.components);
}
