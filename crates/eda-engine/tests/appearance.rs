use eda_engine::{
    Command, Engine,
    appearance::{self, Edit},
    eco, fixture,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::schematic::LocalColors;
fn apply(e: &mut Engine, edits: Vec<Edit>) {
    e.execute(e.revision(), Command::SetSchematicAppearance { edits })
        .unwrap();
}
#[test]
fn drawing_overrides_roundtrip_without_electrical_effects() {
    let state = fixture::power_io();
    let mut engine = Engine::new(state.clone());
    let colors = LocalColors {
        fill: [255, 255, 175],
        lines: [128, 0, 0],
        pins: [0, 0, 0],
    };
    let wire = state.schematic.wires[0].id;
    let edits = vec![
        Edit::Component {
            id: state.schematic.components[0].id,
            colors: Some(colors),
        },
        Edit::Primitive {
            id: wire,
            color: Some([1, 2, 3]),
        },
        Edit::Primitive {
            id: state.schematic.labels[0].id,
            color: Some([3, 4, 5]),
        },
        Edit::Net {
            wire_id: wire,
            color: Some([6, 7, 8]),
        },
    ];
    apply(&mut engine, edits);
    let moved = engine.snapshot();
    assert_eq!(appearance::resolved(moved)[&wire], [6, 7, 8]);
    assert_eq!(moved.pcb, state.pcb);
    assert_eq!(moved.schematic.bindings, state.schematic.bindings);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("colors.edaproj");
    save_all(&path, moved).unwrap();
    assert_eq!(load_project(&path).unwrap().schematic, moved.schematic);
    let txn = engine.undo_tip().unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: txn,
            },
        )
        .unwrap();
    assert!(appearance::resolved(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: txn,
            },
        )
        .unwrap();
    apply(&mut engine, vec![Edit::ClearNets]);
    assert!(appearance::resolved(engine.snapshot()).is_empty());
    assert_eq!(engine.snapshot().schematic.wires[0].color, Some([1, 2, 3]));
}

#[test]
#[ignore = "requires disposable native project and KiCad source copies"]
fn restore_library_from_original() {
    let path = std::path::PathBuf::from(std::env::var("CF_TEST_PROJECT").unwrap());
    let source = std::env::var("CF_TEST_SOURCE").unwrap();
    let state = load_project(&path).unwrap();
    let mut engine = Engine::new(state.clone());
    let edits = appearance::recover(&state, &source).unwrap();
    println!(
        "Recovered {} areas in {} symbols on {} sheets",
        edits.len(),
        state.symbols.symbols.len(),
        state.schematic.sheets.len()
    );
    assert!(!edits.is_empty());
    apply(&mut engine, edits);
    let result = engine.snapshot();
    assert_eq!(result.schematic, state.schematic);
    assert_eq!(result.pcb, state.pcb);
    assert!(appearance::recover(result, &source).unwrap().is_empty());
    assert_eq!(
        eco::propose(result, engine.revision()).rows.len(),
        eco::propose(&state, engine.revision()).rows.len()
    );
    let target = tempfile::tempdir().unwrap();
    let saved = target.path().join(path.file_name().unwrap());
    save_all(&saved, result).unwrap();
    let reopened = load_project(&saved).unwrap();
    assert!(reopened.symbols == result.symbols);
}

#[test]
fn only_net_color_crosses_eco_and_clear_round_trips() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&root).unwrap();
    let mut engine = Engine::new(state.clone());
    let supply = eda_engine::connectivity::compile(&state)
        .into_iter()
        .find(|n| n.names == ["+5V"])
        .unwrap();
    let wires: Vec<_> = state
        .schematic
        .wires
        .iter()
        .filter(|w| supply.drawing_ids.contains(&w.id))
        .collect();
    assert!(wires.len() > 1);
    let wire = wires[0].id;
    let id = state.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    for color in [Some([201, 22, 5]), None] {
        apply(
            &mut engine,
            vec![Edit::Net {
                wire_id: wire,
                color,
            }],
        );
        let tint = appearance::resolved(engine.snapshot());
        for w in &wires {
            assert_eq!(tint.get(&w.id).copied(), color);
        }
        let proposal = eco::propose(engine.snapshot(), engine.revision());
        assert_eq!(proposal.rows.len(), 1);
        let mut copy = engine.snapshot().clone();
        eco::execute(&mut copy, &proposal, &[proposal.rows[0].id]);
        let mut expected = state.pcb.clone();
        expected.nets.iter_mut().find(|n| n.id == id).unwrap().color = color;
        assert_eq!(copy.pcb, expected);
        let target = tempfile::tempdir().unwrap();
        let path = target.path().join("power_io.edaproj");
        save_all(&path, &copy).unwrap();
        let reopened = load_project(&path).unwrap();
        assert_eq!(reopened.pcb, expected);
        engine = Engine::new(reopened);
        assert!(
            eco::propose(engine.snapshot(), engine.revision())
                .rows
                .is_empty()
        );
    }
}

#[test]
fn legacy_fill_recovery_requires_source_and_geometry_match() {
    use std::fs;
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/libraries/copperfold-kicad-sample");
    let dir = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let f = entry.unwrap();
        if f.path().is_file() {
            fs::copy(f.path(), dir.path().join(f.file_name())).unwrap();
        }
    }
    let file = dir.path().join("CF-D2.kicad_sym");
    let read = fs::read_to_string(&file)
        .unwrap()
        .replace("(type none)", "(type background)");
    fs::write(&file, &read).unwrap();
    let locator = dir.path().to_str().unwrap();
    let source = eda_engine::library::open_source("kicad", locator)
        .unwrap()
        .resolve("CF-D2")
        .unwrap();
    let mut engine = Engine::new(fixture::empty_project("test"));
    engine
        .execute(
            engine.revision(),
            Command::ImportLibraryPart {
                part: Box::new(source),
            },
        )
        .unwrap();
    let mut state = engine.snapshot().clone();
    let g = &mut state.symbols.symbols.last_mut().unwrap().artwork[0];
    assert!(g.ink.background && g.filled);
    g.ink = Default::default();
    g.filled = false;
    let mut legacy = Engine::new(state.clone());
    let edits = appearance::recover(&state, locator).unwrap();
    assert_eq!(edits.len(), 1);
    apply(&mut legacy, edits);
    assert!(
        appearance::recover(legacy.snapshot(), locator)
            .unwrap()
            .is_empty()
    );
    let saved = dir.path().join("native/test.edaproj");
    save_all(&saved, legacy.snapshot()).unwrap();
    assert_eq!(
        load_project(&saved).unwrap().symbols,
        legacy.snapshot().symbols
    );
    fs::write(&file, format!("{read}\n")).unwrap();
    assert!(appearance::recover(&state, locator).unwrap().is_empty());
    fs::write(&file, read).unwrap();
    state.symbols.symbols.last_mut().unwrap().artwork[0].vertices[0].x += 1;
    assert!(appearance::recover(&state, locator).unwrap().is_empty());
}

#[test]
fn same_child_wire_can_be_colored_in_just_one_channel() {
    use eda_engine::{Coordinate, channels::scoped, connectivity::compile};
    let mut state = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let parent = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let child = parent.symbols[0].child;
    let command = Command::PlaceSheetInstance {
        parent: parent.id,
        child,
        name: "Zone1".into(),
        position: Coordinate {
            x: "36".into(),
            y: "205".into(),
            unit: eda_model::Unit::Millimeter,
        },
    };
    let mut engine = Engine::new(state.clone());
    engine.execute(engine.revision(), command).unwrap();
    state = engine.snapshot().clone();
    let channel = state
        .schematic
        .instances(child)
        .find(|i| i.channel.is_some())
        .unwrap()
        .id;
    let nets = compile(&state);
    let input = nets.iter().find(|n| n.names == ["IO_IN_Zone1"]).unwrap();
    let wire = state
        .schematic
        .wires
        .iter()
        .find(|w| input.drawing_ids.contains(&scoped(channel, w.id)))
        .unwrap();
    let physical = scoped(channel, wire.id);
    let shade = [172, 34, 88];
    apply(
        &mut engine,
        vec![Edit::Net {
            wire_id: physical,
            color: Some(shade),
        }],
    );
    let overrides = appearance::resolved(engine.snapshot());
    assert_eq!(overrides[&physical], shade);
    assert!(!overrides.contains_key(&wire.id));
    assert!(overrides.keys().all(|id| input.drawing_ids.contains(id)));
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert!(proposal.rows.iter().any(|r|matches!(&r.operation,eco::EcoOperation::UpsertNet{net} if net.name=="IO_IN_Zone1"&&net.color==Some(shade))));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(appearance::resolved(&reopened), overrides);
    assert_eq!(compile(&reopened), nets);
}
#[test]
fn pasted_drawing_preserves_component_and_wire_ink() {
    use eda_engine::schematic_selection::{Block, Transform};
    let state = fixture::power_io();
    let mut engine = Engine::new(state.clone());
    let component = &state.schematic.components[0];
    let wire = &state.schematic.wires[0];
    let palette = LocalColors {
        fill: [243, 240, 174],
        lines: [150, 0, 0],
        pins: [0, 0, 0],
    };
    apply(
        &mut engine,
        vec![
            Edit::Component {
                id: component.id,
                colors: Some(palette),
            },
            Edit::Primitive {
                id: wire.id,
                color: Some([23, 44, 200]),
            },
        ],
    );
    let block = Block::capture(engine.snapshot(), &[component.id, wire.id]).unwrap();
    let mut target = engine.snapshot().clone();
    let t = Transform {
        anchor: component.position,
        destination: eda_model::Point::new(100_000_000, 100_000_000),
        rotation: 90,
    };
    block
        .paste(&mut target, component.sheet_id, t, true)
        .unwrap();
    assert_eq!(
        target
            .schematic
            .components
            .last()
            .unwrap()
            .part_options
            .local_colors,
        Some(palette)
    );
    assert_eq!(
        target.schematic.wires.last().unwrap().color,
        Some([23, 44, 200])
    );
}
