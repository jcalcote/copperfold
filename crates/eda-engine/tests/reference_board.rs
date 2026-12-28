use eda_engine::{Command, Coordinate, Engine, RouteLeg, eco, export};
use eda_engine::{checks, connectivity, fixture};
use eda_format::project_io::{SaveEntry, SaveIntent, inspect_save_intent};
use eda_format::project_io::{load_project, save_all};
use eda_model::Id;
use eda_model::{Layer, Point, Unit};
use sha2::{Digest, Sha256};

fn copy_golden_project(fixture: &str) -> std::path::PathBuf {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(fixture);
    let folder = std::env::temp_dir().join(format!("eda-golden-{}", Id::new_v4()));
    std::fs::create_dir(&folder).expect("create fixture copy");
    let checksums = std::fs::read_to_string(source.join("SHA256SUMS")).expect("golden hashes");
    for line in checksums.lines() {
        let (expected, name) = line.split_once("  ").expect("sha256sum line");
        let bytes = std::fs::read(source.join(name)).expect("golden file");
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected, "{name}");
        std::fs::write(folder.join(name), bytes).expect("copy golden file");
    }
    folder
}

#[test]
fn preview_0_1_0_project_survives_save_and_reopen() {
    let folder = copy_golden_project("compat/0.1.0");
    let manifest = folder.join("power_io.edaproj");
    for _ in 0..2 {
        let engine = Engine::new(load_project(&manifest).expect("open 0.1.0 project"));
        let state = engine.snapshot();
        assert_eq!(state.schematic.components.len(), 17);
        assert_eq!(state.schematic.bindings.len(), 35);
        assert_eq!(state.pcb.components.len(), 17);
        assert_eq!(state.pcb.pads.len(), 35);
        assert_eq!(state.pcb.nets.len(), 7);
        assert!(eco::propose(state, engine.revision()).rows.is_empty());
        save_all(&manifest, state).expect("save compatible project");
    }
    std::fs::remove_dir_all(folder).expect("remove compatibility test copy");
}

#[test]
fn checked_in_native_fixture_reopens_and_matches_frozen_bytes() {
    let folder = copy_golden_project("power_io");
    let manifest = folder.join("power_io.edaproj");
    let state = load_project(&manifest).expect("open checked-in fixture");
    assert_eq!(state.schematic.components.len(), 17);
    assert_eq!(state.schematic.bindings.len(), 35);
    assert!(state.schematic.wires.iter().all(|wire| {
        wire.vertices
            .windows(2)
            .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
    }));
    let component_x = |name: &str| {
        state
            .schematic
            .components
            .iter()
            .find(|component| component.designator == name)
            .expect("fixture part")
            .position
            .x
    };
    assert!(
        component_x("J1") < component_x("F1")
            && component_x("F1") < component_x("U1")
            && component_x("U1") < component_x("J2")
    );
    assert_eq!(
        connectivity::compile(&state)
            .iter()
            .filter(|net| !net.names.is_empty())
            .count(),
        7
    );
    let before: Vec<_> = state
        .manifest
        .documents
        .iter()
        .map(|document| std::fs::read(folder.join(&document.path)).expect("read document"))
        .collect();
    save_all(&manifest, &state).expect("no-edit save");
    let after: Vec<_> = state
        .manifest
        .documents
        .iter()
        .map(|document| std::fs::read(folder.join(&document.path)).expect("read saved document"))
        .collect();
    assert_eq!(before, after, "no-edit save changed golden bytes");
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn schematic_grid_setting_survives_save_reopen_and_undo() {
    let state = fixture::empty_project("Grid Settings");
    let sheet_id = state.schematic.sheets[0].id;
    let mut engine = Engine::new(state);
    let folder = std::env::temp_dir().join(format!("eda-grid-{}", Id::new_v4()));
    let project = folder.join("design.edaproj");
    save_all(&project, engine.snapshot()).expect("save default grid");
    let edit = engine
        .execute(
            engine.revision(),
            Command::SetSchematicGrid {
                sheet_id,
                snap_grid_native: 393_701,
                visible_grid: false,
            },
        )
        .expect("change grid");
    save_all(&project, engine.snapshot()).expect("save changed grid");
    let loaded = load_project(&project).expect("reopen changed grid");
    assert_eq!(loaded.schematic.sheets[0].snap_grid_native, 393_701);
    assert!(!loaded.schematic.sheets[0].visible_grid);
    let mut reopened = Engine::new(loaded);
    reopened
        .execute(
            reopened.revision(),
            Command::SetSchematicGrid {
                sheet_id,
                snap_grid_native: 196_850,
                visible_grid: true,
            },
        )
        .expect("restore default grid");
    save_all(&project, reopened.snapshot()).expect("save default again");
    let restored = load_project(&project).expect("reopen default grid");
    assert_eq!(restored.schematic.sheets[0].snap_grid_native, 196_850);
    assert!(restored.schematic.sheets[0].visible_grid);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: edit.transaction_id.expect("undo item"),
            },
        )
        .expect("undo grid change");
    assert_eq!(
        engine.snapshot().schematic.sheets[0].snap_grid_native,
        196_850
    );
    assert!(engine.snapshot().schematic.sheets[0].visible_grid);
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn routed_golden_board_reopens_with_clean_checks_and_stable_native_bytes() {
    let folder = copy_golden_project("power_io_routed");
    let manifest = folder.join("power_io.edaproj");
    let state = load_project(&manifest).expect("reopen routed board");
    assert_eq!(state.pcb.components.len(), 17);
    assert_eq!(state.pcb.pads.len(), 35);
    assert_eq!(state.pcb.nets.len(), 7);
    assert_eq!(state.pcb.tracks.len(), 35);
    assert_eq!(state.pcb.vias.len(), 8);
    assert!(
        state
            .pcb
            .tracks
            .iter()
            .all(|track| track.vertices.windows(2).all(|pair| {
                let dx = (pair[0].x - pair[1].x).abs();
                let dy = (pair[0].y - pair[1].y).abs();
                dx <= 50 || dy <= 50 || (dx - dy).abs() <= 50
            }))
    );
    assert!(checks::erc(&state).is_empty());
    assert!(checks::drc(&state).is_empty());
    let pcb_before = std::fs::read(folder.join("power_io.edapcb")).expect("read PCB");
    save_all(&manifest, &state).expect("no-edit routed save");
    assert_eq!(
        pcb_before,
        std::fs::read(folder.join("power_io.edapcb")).expect("re-read PCB"),
        "no-edit save changed routed PCB bytes"
    );
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn reference_circuit_round_trips_with_expected_nets() {
    let state = fixture::power_io();
    assert!(
        checks::erc(&state).is_empty(),
        "fixture ERC findings: {:?}",
        checks::erc(&state)
    );
    let mut named_nets: Vec<_> = connectivity::compile(&state)
        .into_iter()
        .filter(|net| !net.names.is_empty())
        .map(|net| (net.names[0].clone(), net.pins.len()))
        .collect();
    named_nets.sort();
    assert_eq!(
        named_nets,
        vec![
            ("+5V".into(), 8),
            ("GND".into(), 11),
            ("IO_IN".into(), 3),
            ("IO_OUT".into(), 3),
            ("LED_A".into(), 2),
            ("VIN12".into(), 2),
            ("VIN_FUSED".into(), 5)
        ]
    );
    let folder = std::env::temp_dir().join(format!("eda-fixture-{}", Id::new_v4()));
    let manifest = folder.join("power_io.edaproj");
    save_all(&manifest, &state).expect("save project");
    let loaded = load_project(&manifest).expect("load project");
    assert_eq!(loaded.manifest, state.manifest, "manifest changed");
    assert_eq!(loaded.schematic, state.schematic, "schematic changed");
    assert_eq!(loaded.pcb, state.pcb, "PCB changed");
    assert_eq!(loaded.symbols, state.symbols, "symbols changed");
    assert_eq!(loaded.footprints, state.footprints, "footprints changed");
    assert_eq!(loaded.output_job, state.output_job, "output job changed");
    let before: Vec<_> = state
        .manifest
        .documents
        .iter()
        .map(|doc| std::fs::read(folder.join(&doc.path)).expect("read golden bytes"))
        .collect();
    save_all(&manifest, &state).expect("unchanged save");
    let after: Vec<_> = state
        .manifest
        .documents
        .iter()
        .map(|doc| std::fs::read(folder.join(&doc.path)).expect("read unchanged bytes"))
        .collect();
    assert!(
        before == after,
        "no-edit save changed native document bytes"
    );
    let mut engine = Engine::new(loaded);
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled: Vec<_> = proposal.rows.iter().map(|row| row.id).collect();
    let result = engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids: enabled,
            },
        )
        .expect("apply ECO");
    assert!(result.pending_eco_row_ids.is_empty());
    assert_eq!(engine.snapshot().pcb.components.len(), 17);
    assert_eq!(engine.snapshot().pcb.pads.len(), 35);
    assert_eq!(engine.snapshot().pcb.nets.len(), 7);
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn moving_a_placed_schematic_part_stretches_its_pin_wires_and_undoes() {
    let mut engine = Engine::new(fixture::power_io());
    let before = engine.snapshot().clone();
    let component = &before.schematic.components[0];
    let symbol = before
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.id == component.symbol_id)
        .expect("fixture symbol");
    let pin = &symbol.pins[0];
    let old_pin = Point::new(
        component.position.x + pin.position.x,
        component.position.y + pin.position.y,
    );
    let old_wire = before
        .schematic
        .wires
        .iter()
        .find(|wire| wire.vertices.contains(&old_pin))
        .expect("attached fixture wire");
    let old_nets = connectivity::compile(&before);
    let destination = Point::new(
        component.position.x + 1_000_000,
        component.position.y + 500_000,
    );
    let result = engine
        .execute(
            engine.revision(),
            Command::MoveSchematicComponent {
                component_id: component.id,
                position: Coordinate {
                    x: destination.x.to_string(),
                    y: destination.y.to_string(),
                    unit: Unit::Native,
                },
                rotation: 0,
                snap_grid_native: None,
            },
        )
        .expect("drag placed part");
    assert!(result.changed_object_ids.contains(&old_wire.id));
    let new_wire = engine
        .snapshot()
        .schematic
        .wires
        .iter()
        .find(|wire| wire.id == old_wire.id)
        .expect("same wire");
    let new_pin = Point::new(old_pin.x + 1_000_000, old_pin.y + 500_000);
    assert!(new_wire.vertices.contains(&new_pin));
    assert!(!new_wire.vertices.contains(&old_pin));
    assert!(
        new_wire
            .vertices
            .windows(2)
            .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
    );
    assert_eq!(
        connectivity::compile(engine.snapshot()).len(),
        old_nets.len()
    );
    assert!(checks::erc(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.expect("undo item"),
            },
        )
        .expect("undo drag");
    let mut restored = engine.snapshot().clone();
    restored.schematic.revision = before.schematic.revision;
    assert_eq!(restored, before);
}

#[test]
fn multipin_schematic_move_retains_nets_and_orthogonal_wires() {
    let mut engine = Engine::new(fixture::power_io());
    let before = engine.snapshot().clone();
    let component = before
        .schematic
        .components
        .iter()
        .find(|component| component.designator == "U1")
        .expect("regulator");
    let moved = Point::new(
        component.position.x + 1_000_000,
        component.position.y - 2_000_000,
    );
    for position in [moved, component.position] {
        engine
            .execute(
                engine.revision(),
                Command::MoveSchematicComponent {
                    component_id: component.id,
                    position: Coordinate {
                        x: position.x.to_string(),
                        y: position.y.to_string(),
                        unit: Unit::Native,
                    },
                    rotation: 0,
                    snap_grid_native: None,
                },
            )
            .expect("move regulator");
    }
    assert!(checks::erc(engine.snapshot()).is_empty());
    assert!(engine.snapshot().schematic.wires.iter().all(|wire| {
        wire.vertices
            .windows(2)
            .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
    }));
    let signature = |state: &eda_model::ProjectState| {
        let mut nets: Vec<_> = connectivity::compile(state)
            .into_iter()
            .map(|net| {
                let mut pins: Vec<_> = net
                    .pins
                    .into_iter()
                    .map(|pin| (pin.component_id, pin.number))
                    .collect();
                pins.sort();
                (net.names, pins)
            })
            .collect();
        nets.sort();
        nets
    };
    assert_eq!(signature(engine.snapshot()), signature(&before));
    assert_eq!(engine.snapshot().schematic.wires, before.schematic.wires);
}

#[test]
fn moving_j3_vertically_keeps_four_distinct_wire_lanes_and_round_trips() {
    let mut engine = Engine::new(fixture::power_io());
    let before = engine.snapshot().clone();
    let j3 = before
        .schematic
        .components
        .iter()
        .find(|component| component.designator == "J3")
        .expect("J3");
    let symbol = before
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.id == j3.symbol_id)
        .expect("J3 symbol");
    let wire_ids: Vec<_> = symbol
        .pins
        .iter()
        .map(|pin| {
            let position = Point::new(
                j3.position.x + pin.position.x,
                j3.position.y + pin.position.y,
            );
            before
                .schematic
                .wires
                .iter()
                .find(|wire| wire.vertices.contains(&position))
                .expect("J3 attached wire")
                .id
        })
        .collect();
    let moved = Point::new(j3.position.x, j3.position.y - 8_000_000);
    let partly_returned = Point::new(j3.position.x, j3.position.y - 4_000_000);
    let moved_down = Point::new(j3.position.x, j3.position.y + 8_000_000);
    for position in [moved, partly_returned, j3.position, moved_down, j3.position] {
        engine
            .execute(
                engine.revision(),
                Command::MoveSchematicComponent {
                    component_id: j3.id,
                    position: Coordinate {
                        x: position.x.to_string(),
                        y: position.y.to_string(),
                        unit: Unit::Native,
                    },
                    rotation: 0,
                    snap_grid_native: None,
                },
            )
            .expect("move J3");
        if position != j3.position {
            assert!(engine.snapshot().schematic.wires.iter().all(|wire| {
                wire.vertices
                    .windows(2)
                    .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
            }));
            let attached: Vec<_> = engine
                .snapshot()
                .schematic
                .wires
                .iter()
                .filter(|wire| wire_ids.contains(&wire.id))
                .collect();
            let near_connector = j3.position.x + symbol.pins[0].position.x;
            let fanout_boundary =
                eda_model::units::parse_length("160", Unit::Millimeter).expect("fixture anchor");
            for wire in &attached {
                for edge in wire.vertices.windows(2) {
                    if edge[0].x == edge[1].x
                        && edge[0].y != edge[1].y
                        && edge[0].x > fanout_boundary
                        && edge[0].x < near_connector
                    {
                        assert_eq!(edge[0].x.rem_euclid(196_850), 0);
                    }
                }
            }
            for (index, a) in attached.iter().enumerate() {
                for b in attached.iter().skip(index + 1) {
                    for ab in a.vertices.windows(2) {
                        for cd in b.vertices.windows(2) {
                            let vertical_overlap = ab[0].x == ab[1].x
                                && cd[0].x == cd[1].x
                                && ab[0].x == cd[0].x
                                && ab[0].y.min(ab[1].y).max(cd[0].y.min(cd[1].y))
                                    < ab[0].y.max(ab[1].y).min(cd[0].y.max(cd[1].y));
                            let horizontal_overlap = ab[0].y == ab[1].y
                                && cd[0].y == cd[1].y
                                && ab[0].y == cd[0].y
                                && ab[0].x.min(ab[1].x).max(cd[0].x.min(cd[1].x))
                                    < ab[0].x.max(ab[1].x).min(cd[0].x.max(cd[1].x));
                            assert!(
                                !(vertical_overlap || horizontal_overlap),
                                "J3 wires overlap: {a:?} and {b:?}"
                            );
                        }
                    }
                }
            }
            assert!(checks::erc(engine.snapshot()).is_empty());
        }
    }
    assert_eq!(engine.snapshot().schematic.wires, before.schematic.wires);
}

#[test]
fn moved_connector_fanout_clears_fixed_net_label_text() {
    let mut state = fixture::power_io();
    let before = state.clone();
    let j3 = before
        .schematic
        .components
        .iter()
        .find(|component| component.designator == "J3")
        .expect("J3");
    let boundary = eda_model::units::parse_length("160", Unit::Millimeter).expect("boundary");
    let reserve = before
        .schematic
        .labels
        .iter()
        .filter(|label| label.position.x == boundary)
        .map(|label| label.name.chars().count() as i64 * 393_701 + 196_850)
        .max()
        .expect("J3 fixed net labels");
    let old_pin_y: Vec<_> = before
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.id == j3.symbol_id)
        .expect("J3 symbol")
        .pins
        .iter()
        .map(|pin| j3.position.y + pin.position.y)
        .collect();
    let moved = Point::new(j3.position.x + 4_000_000, j3.position.y - 8_000_000);
    let pin_x = moved.x
        + before
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == j3.symbol_id)
            .expect("J3 symbol")
            .pins[0]
            .position
            .x;
    eda_engine::commands::move_schematic_component_with_grid(&mut state, j3.id, moved, 0, 196_850)
        .expect("drag J3");
    let mut lanes = Vec::new();
    for wire in &state.schematic.wires {
        if !wire
            .vertices
            .iter()
            .any(|point| point.x == pin_x && old_pin_y.iter().any(|y| point.y == y - 8_000_000))
        {
            continue;
        }
        for edge in wire.vertices.windows(2) {
            if edge[0].x == edge[1].x
                && edge[0].y != edge[1].y
                && edge[0].x > boundary
                && edge[0].x < pin_x
            {
                lanes.push(edge[0].x);
            }
        }
    }
    assert_eq!(lanes.len(), 4);
    assert!(lanes.iter().all(|x| *x > boundary + reserve));
    assert!(checks::erc(&state).is_empty());
    eda_engine::commands::move_schematic_component_with_grid(
        &mut state,
        j3.id,
        j3.position,
        0,
        196_850,
    )
    .expect("return J3");
    assert_eq!(state.schematic.wires, before.schematic.wires);
}

#[test]
fn rejected_schematic_drag_restores_the_preview_state() {
    let mut state = fixture::power_io();
    let before = state.clone();
    let j3 = before
        .schematic
        .components
        .iter()
        .find(|component| component.designator == "J3")
        .expect("J3");
    let x = eda_model::units::parse_length("160", Unit::Millimeter).expect("x");
    let y = eda_model::units::parse_length("122.46", Unit::Millimeter).expect("y");
    let result = eda_engine::commands::move_schematic_component_with_grid(
        &mut state,
        j3.id,
        Point::new(x, y),
        0,
        196_850,
    );
    assert_eq!(result, Err(eda_engine::EngineError::ConnectivityChanged));
    assert_eq!(state, before, "failed drag mutated the preview state");
}

#[test]
fn selected_wire_segment_drag_adds_orthogonal_jogs_and_undoes() {
    let mut engine = Engine::new(fixture::power_io());
    let before = engine.snapshot().clone();
    let wire = before
        .schematic
        .wires
        .iter()
        .find(|wire| {
            wire.vertices.len() == 2
                && wire.vertices[0].y == wire.vertices[1].y
                && wire.vertices[0].y
                    == eda_model::units::parse_length("127.54", Unit::Millimeter).expect("y")
                && wire.vertices[0].x.max(wire.vertices[1].x)
                    == eda_model::units::parse_length("167.46", Unit::Millimeter).expect("x")
        })
        .expect("J3 IO_IN stub");
    let target = Point::new(
        wire.vertices[0].x,
        wire.vertices[0].y - eda_model::units::parse_length("2", Unit::Millimeter).expect("2mm"),
    );
    let result = engine
        .execute(
            engine.revision(),
            Command::MoveSchematicWireSegment {
                wire_id: wire.id,
                segment_index: 0,
                target: Coordinate {
                    x: target.x.to_string(),
                    y: target.y.to_string(),
                    unit: Unit::Native,
                },
            },
        )
        .expect("drag wire segment");
    let moved = engine
        .snapshot()
        .schematic
        .wires
        .iter()
        .find(|item| item.id == wire.id)
        .expect("wire retained");
    assert_eq!(moved.vertices.first(), wire.vertices.first());
    assert_eq!(moved.vertices.last(), wire.vertices.last());
    assert_eq!(moved.vertices.len(), 4);
    assert!(
        moved
            .vertices
            .windows(2)
            .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
    );
    assert!(checks::erc(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.expect("wire move transaction"),
            },
        )
        .expect("undo segment drag");
    assert_eq!(engine.snapshot().schematic.wires, before.schematic.wires);
}

#[test]
fn segment_slide_carries_its_net_labels_in_both_axes_and_undoes_together() {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = load_project(&project).unwrap();
    for (name, x_mm, y_mm, horizontal) in
        [("IO_IN", "79", "125", true), ("LED_A", "135", "89", false)]
    {
        let coord = |s| eda_model::units::parse_length(s, Unit::Millimeter).unwrap();
        let anchor = Point::new(coord(x_mm), coord(y_mm));
        let wire = original
            .schematic
            .wires
            .iter()
            .find(|w| {
                let [a, b] = w.vertices.as_slice() else {
                    return false;
                };
                if horizontal {
                    a.y == anchor.y
                        && b.y == anchor.y
                        && (a.x.min(b.x)..a.x.max(b.x)).contains(&anchor.x)
                } else {
                    a.x == anchor.x
                        && b.x == anchor.x
                        && (a.y.min(b.y)..a.y.max(b.y)).contains(&anchor.y)
                }
            })
            .unwrap();
        let label = original
            .schematic
            .labels
            .iter()
            .find(|l| l.position == anchor && l.name == name)
            .unwrap();
        for offset in [-coord("1"), coord("1")] {
            let target = if horizontal {
                Point::new(anchor.x, anchor.y + offset)
            } else {
                Point::new(anchor.x + offset, anchor.y)
            };
            let mut engine = Engine::new(original.clone());
            let command = Command::MoveSchematicWireSegment {
                wire_id: wire.id,
                segment_index: 0,
                target: Coordinate {
                    x: target.x.to_string(),
                    y: target.y.to_string(),
                    unit: Unit::Native,
                },
            };
            let edit = engine.execute(engine.revision(), command).unwrap();
            assert!(edit.changed_object_ids.contains(&label.id));
            assert!(edit.changed_object_ids.contains(&wire.id));
            let moved = engine.snapshot();
            for (before, after) in original
                .schematic
                .labels
                .iter()
                .zip(&moved.schematic.labels)
            {
                let mut expected = before.clone();
                if before.id == label.id {
                    expected.position = target;
                }
                assert_eq!(after, &expected);
            }
            let path = &moved
                .schematic
                .wires
                .iter()
                .find(|w| w.id == wire.id)
                .unwrap()
                .vertices;
            assert_eq!(path.first(), wire.vertices.first());
            assert_eq!(path.last(), wire.vertices.last());
            assert!(connectivity::valid_wire(path));
            assert_eq!(
                connectivity::compile(moved),
                connectivity::compile(&original)
            );
            assert!(checks::erc(moved).is_empty());
            let mut returned = moved.clone();
            eda_engine::commands::move_schematic_wire_segment(&mut returned, wire.id, 1, anchor)
                .unwrap();
            assert_eq!(returned.schematic.wires, original.schematic.wires);
            assert_eq!(returned.schematic.labels, original.schematic.labels);
            engine
                .execute(
                    engine.revision(),
                    Command::Undo {
                        transaction_id: edit.transaction_id.unwrap(),
                    },
                )
                .unwrap();
            assert_eq!(engine.snapshot().schematic.wires, original.schematic.wires);
            assert_eq!(
                engine.snapshot().schematic.labels,
                original.schematic.labels
            );
        }
    }
}

#[test]
fn dragged_wire_vertex_keeps_orthogonal_edges_and_fixed_label_anchor() {
    let state = fixture::power_io();
    let anchor = Point::new(
        eda_model::units::parse_length("160", Unit::Millimeter).expect("x"),
        eda_model::units::parse_length("127.54", Unit::Millimeter).expect("y"),
    );
    let wire = state
        .schematic
        .wires
        .iter()
        .find(|wire| wire.vertices.len() == 2 && wire.vertices.last() == Some(&anchor))
        .expect("J3 IO_IN stub");
    let target = Point::new(wire.vertices[0].x, wire.vertices[0].y - 393_701);
    let path = eda_engine::commands::orthogonal_wire_vertex_path(&wire.vertices, 0, target)
        .expect("orthogonal endpoint drag");
    assert_eq!(path.first(), Some(&target));
    assert_eq!(path.last(), Some(&anchor));
    assert!(
        path.windows(2)
            .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
    );
    let returned = eda_engine::commands::orthogonal_wire_vertex_path(&path, 0, wire.vertices[0])
        .expect("return endpoint");
    assert_eq!(returned, wire.vertices);
}

#[test]
fn schematic_fanout_uses_the_requested_snap_grid() {
    let mut engine = Engine::new(fixture::power_io());
    let before = engine.snapshot().clone();
    let j3 = before
        .schematic
        .components
        .iter()
        .find(|component| component.designator == "J3")
        .expect("J3");
    let symbol = before
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.id == j3.symbol_id)
        .expect("J3 symbol");
    let pin_x = j3.position.x + symbol.pins[0].position.x;
    let boundary = eda_model::units::parse_length("160", Unit::Millimeter).expect("fixture anchor");
    let moved = Point::new(j3.position.x, j3.position.y - 8_000_000);
    engine
        .execute(
            engine.revision(),
            Command::MoveSchematicComponent {
                component_id: j3.id,
                position: Coordinate {
                    x: moved.x.to_string(),
                    y: moved.y.to_string(),
                    unit: Unit::Native,
                },
                rotation: 0,
                snap_grid_native: Some(393_701),
            },
        )
        .expect("move J3 on 1 mm grid");
    let mut lanes = Vec::new();
    for wire in &engine.snapshot().schematic.wires {
        for edge in wire.vertices.windows(2) {
            if edge[0].x == edge[1].x
                && edge[0].y != edge[1].y
                && edge[0].x > boundary
                && edge[0].x < pin_x
            {
                lanes.push(edge[0].x);
                assert_eq!(edge[0].x.rem_euclid(393_701), 0);
            }
        }
    }
    lanes.sort();
    lanes.dedup();
    assert_eq!(lanes.len(), 4);
    assert!(checks::erc(engine.snapshot()).is_empty());
}

#[test]
fn schematic_wire_can_be_reshaped_deleted_and_restored() {
    let mut engine = Engine::new(fixture::power_io());
    let original = engine.snapshot().schematic.wires[0].clone();
    let start = original.vertices[0];
    let end = *original.vertices.last().expect("wire end");
    let first_bend = Point::new(start.x, start.y + 250_000);
    let second_bend = Point::new(end.x, end.y + 250_000);
    let coordinate = |point: Point| Coordinate {
        x: point.x.to_string(),
        y: point.y.to_string(),
        unit: Unit::Native,
    };
    let duplicate = engine.execute(
        engine.revision(),
        Command::SetWireVertices {
            wire_id: original.id,
            vertices: vec![coordinate(start), coordinate(start), coordinate(end)],
        },
    );
    assert_eq!(duplicate, Err(eda_engine::EngineError::InvalidGeometry));
    assert_eq!(engine.snapshot().schematic.wires[0], original);
    engine
        .execute(
            engine.revision(),
            Command::SetWireVertices {
                wire_id: original.id,
                vertices: vec![
                    coordinate(start),
                    coordinate(first_bend),
                    coordinate(second_bend),
                    coordinate(end),
                ],
            },
        )
        .expect("reshape wire");
    assert_eq!(
        engine.snapshot().schematic.wires[0].vertices,
        vec![start, first_bend, second_bend, end]
    );
    let deleted = engine
        .execute(
            engine.revision(),
            Command::DeleteSchematicWire {
                wire_id: original.id,
            },
        )
        .expect("delete wire");
    assert!(
        engine
            .snapshot()
            .schematic
            .wires
            .iter()
            .all(|wire| wire.id != original.id)
    );
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: deleted.transaction_id.expect("delete undo item"),
            },
        )
        .expect("restore wire");
    assert_eq!(
        engine.snapshot().schematic.wires[0].vertices,
        vec![start, first_bend, second_bend, end]
    );
}

#[test]
fn deleting_a_schematic_component_removes_bindings_and_undo_restores_them() {
    let mut engine = Engine::new(fixture::power_io());
    let original = engine.snapshot().clone();
    let component_id = original.schematic.components[0].id;
    let binding_ids: Vec<_> = original
        .schematic
        .bindings
        .iter()
        .filter(|binding| binding.component_id == component_id)
        .map(|binding| binding.id)
        .collect();
    assert!(!binding_ids.is_empty());
    let result = engine
        .execute(
            engine.revision(),
            Command::DeleteSchematicComponent { component_id },
        )
        .expect("delete component");
    assert!(result.changed_object_ids.contains(&component_id));
    for id in binding_ids {
        assert!(result.changed_object_ids.contains(&id));
    }
    assert_eq!(engine.snapshot().schematic.components.len(), 16);
    assert!(
        engine
            .snapshot()
            .schematic
            .bindings
            .iter()
            .all(|binding| binding.component_id != component_id)
    );
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.expect("undo item"),
            },
        )
        .expect("undo deletion");
    let mut restored = engine.snapshot().clone();
    restored.schematic.revision = original.schematic.revision;
    assert_eq!(restored, original);
}

#[test]
fn rename_eco_keeps_board_identity_placement_and_route() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let rows = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids: rows,
            },
        )
        .expect("initial ECO");
    let source = engine.snapshot().schematic.components[0].id;
    let board = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|item| item.source_component_id == source)
        .expect("board component")
        .clone();
    let net = engine.snapshot().pcb.nets[0].id;
    let coordinate = |x: &str, y: &str| Coordinate {
        x: x.into(),
        y: y.into(),
        unit: Unit::Millimeter,
    };
    engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: board.id,
                position: coordinate("10", "10"),
                rotation: 90.into(),
                bottom: false,
            },
        )
        .expect("place");
    engine
        .execute(
            engine.revision(),
            Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id: net,
                layer: Layer::TopCopper,
                width: "0.5".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![coordinate("5", "5"), coordinate("6", "5")],
            },
        )
        .expect("route");
    let route_id = engine.snapshot().pcb.tracks[0].id;
    engine
        .execute(
            engine.revision(),
            Command::SetComponent {
                component_id: source,
                designator: Some("J99".into()),
                value: None,
                footprint_id: None,
            },
        )
        .expect("rename schematic");
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(
        proposal.rows.len(),
        1,
        "rename should not recreate unrelated objects"
    );
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("rename ECO");
    let same = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|item| item.id == board.id)
        .expect("same board object");
    assert_eq!(same.designator, "J99");
    assert_eq!(
        same.position,
        Point::new(
            eda_model::units::parse_length("10", Unit::Millimeter).expect("10 mm"),
            eda_model::units::parse_length("10", Unit::Millimeter).expect("10 mm")
        )
    );
    assert_eq!(same.rotation, 90.into());
    assert_eq!(engine.snapshot().pcb.tracks[0].id, route_id);
}

#[test]
fn footprint_eco_preserves_pad_identity_and_blocks_routed_change() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("initial ECO");
    let source = engine
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|item| item.designator == "R1")
        .expect("R1")
        .id;
    let board = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|item| item.source_component_id == source)
        .expect("board R1")
        .clone();
    let before_pads: Vec<_> = engine
        .snapshot()
        .pcb
        .pads
        .iter()
        .filter(|pad| pad.component_id == board.id)
        .map(|pad| (pad.number.clone(), pad.id))
        .collect();
    let replacement = engine
        .snapshot()
        .footprints
        .footprints
        .iter()
        .find(|item| item.name == "LED_0603")
        .expect("LED footprint")
        .id;
    engine
        .execute(
            engine.revision(),
            Command::SetComponent {
                component_id: source,
                designator: None,
                value: None,
                footprint_id: Some(Some(replacement)),
            },
        )
        .expect("change binding");
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(proposal.rows.len(), 1);
    assert!(proposal.rows[0].valid);
    assert!(matches!(
        proposal.rows[0].operation,
        eco::EcoOperation::UpdateFootprint { .. }
    ));
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("footprint ECO");
    let changed = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|item| item.id == board.id)
        .expect("same PCB component");
    assert_eq!(changed.footprint_id, replacement);
    let after_pads: Vec<_> = engine
        .snapshot()
        .pcb
        .pads
        .iter()
        .filter(|pad| pad.component_id == board.id)
        .map(|pad| (pad.number.clone(), pad.id))
        .collect();
    assert_eq!(after_pads, before_pads);
    for (_, id) in &before_pads {
        assert!(
            engine
                .snapshot()
                .pcb
                .nets
                .iter()
                .any(|net| net.member_pad_ids.contains(id))
        );
    }
    let net_id = engine
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "+5V")
        .expect("+5V")
        .id;
    let point = |x: &str| Coordinate {
        x: x.into(),
        y: "1".into(),
        unit: Unit::Millimeter,
    };
    engine
        .execute(
            engine.revision(),
            Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id,
                layer: Layer::TopCopper,
                width: "0.5".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![point("1"), point("2")],
            },
        )
        .expect("unrelated route");
    let wider = engine
        .snapshot()
        .footprints
        .footprints
        .iter()
        .find(|item| item.name == "PTC_1206")
        .expect("PTC footprint")
        .id;
    engine
        .execute(
            engine.revision(),
            Command::SetComponent {
                component_id: source,
                designator: None,
                value: None,
                footprint_id: Some(Some(wider)),
            },
        )
        .expect("change binding to wider footprint");
    let safe = eco::propose(engine.snapshot(), engine.revision());
    assert!(
        safe.rows[0].valid,
        "a distant route on the same net is unaffected"
    );
    let pad_x =
        board.position.x + eda_model::units::parse_length("1.6", Unit::Millimeter).expect("pitch");
    let pad_y = board.position.y;
    let route_point = |y: i64| Coordinate {
        x: pad_x.to_string(),
        y: y.to_string(),
        unit: Unit::Native,
    };
    let local_net = engine
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "LED_A")
        .expect("LED_A")
        .id;
    engine
        .execute(
            engine.revision(),
            Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id: local_net,
                layer: Layer::TopCopper,
                width: "0.25".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![
                    route_point(pad_y),
                    route_point(
                        pad_y
                            - eda_model::units::parse_length("1", Unit::Millimeter)
                                .expect("length"),
                    ),
                ],
            },
        )
        .expect("route attached to old pad");
    let blocked = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(blocked.rows.len(), 1);
    assert!(!blocked.rows[0].valid);
    assert!(
        matches!(&blocked.rows[0].operation, eco::EcoOperation::UpdateFootprint { affected_route_ids, .. } if affected_route_ids.len() == 1)
    );
}

#[test]
fn explicit_junction_connects_crossing_wires() {
    let state = fixture::empty_project("Junction Test");
    let sheet_id = state.schematic.sheets[0].id;
    let mut engine = Engine::new(state);
    let at = |x: &str, y: &str| Coordinate {
        x: x.into(),
        y: y.into(),
        unit: Unit::Millimeter,
    };
    for vertices in [
        vec![at("0", "5"), at("10", "5")],
        vec![at("5", "0"), at("5", "10")],
    ] {
        engine
            .execute(engine.revision(), Command::PlaceWire { sheet_id, vertices })
            .expect("wire");
    }
    for (name, position) in [("A", at("0", "5")), ("B", at("5", "0"))] {
        engine
            .execute(
                engine.revision(),
                Command::PlaceNetLabel {
                    sheet_id,
                    position,
                    name: name.into(),
                },
            )
            .expect("label");
    }
    assert!(
        !checks::erc(engine.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_MULTIPLE_NET_NAMES")
    );
    let before = connectivity::compile(engine.snapshot());
    assert!(before.iter().any(|net| net.names == ["A"]));
    assert!(before.iter().any(|net| net.names == ["B"]));
    engine
        .execute(
            engine.revision(),
            Command::PlaceJunction {
                sheet_id,
                position: at("5", "5"),
            },
        )
        .expect("junction");
    let after = connectivity::compile(engine.snapshot());
    assert!(after.iter().any(|net| net.names == ["A", "B"]));
    assert!(
        !after
            .iter()
            .any(|net| net.names == ["A"] || net.names == ["B"])
    );
    let conflicts: Vec<_> = checks::erc(engine.snapshot())
        .into_iter()
        .filter(|f| f.rule_id == "ERC_MULTIPLE_NET_NAMES")
        .collect();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].object_ids.len(), 2);
    assert!(conflicts[0].position.is_some());
    let junction_id = engine.snapshot().schematic.junctions[0].id;
    for command in [
        Command::MoveJunction {
            junction_id,
            position: at("4", "5"),
        },
        Command::DeleteJunction { junction_id },
    ] {
        let change = engine.execute(engine.revision(), command).unwrap();
        assert!(
            connectivity::compile(engine.snapshot())
                .iter()
                .any(|n| n.names == ["A"])
        );
        engine
            .execute(
                engine.revision(),
                Command::Undo {
                    transaction_id: change.transaction_id.unwrap(),
                },
            )
            .unwrap();
        assert!(
            connectivity::compile(engine.snapshot())
                .iter()
                .any(|n| n.names == ["A", "B"])
        );
    }
}

#[test]
fn drc_rejects_track_crossing_outline_with_midpoint_inside() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("ECO");
    assert!(
        !checks::drc(engine.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_OUTSIDE_BOARD")
    );
    let state = engine.snapshot();
    let outside = checks::drc(state)
        .into_iter()
        .filter(|f| f.rule_id == "DRC_BOARD_EDGE" && f.explanation.contains("outside"))
        .collect::<Vec<_>>();
    assert_eq!(outside.len(), 35);
    for issue in outside {
        assert_eq!(issue.measured, None);
        let pad = eda_engine::geometry::lands(state)
            .into_iter()
            .find(|p| issue.object_ids == [p.object_id])
            .unwrap();
        assert_eq!(issue.position, Some(pad.shape.center()));
    }
    let net_id = engine
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "IO_IN")
        .expect("IO_IN")
        .id;
    let point = |x: &str| Coordinate {
        x: x.into(),
        y: "15".into(),
        unit: Unit::Millimeter,
    };
    engine
        .execute(
            engine.revision(),
            Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id,
                layer: Layer::TopCopper,
                width: "0.25".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![point("-1"), point("3")],
            },
        )
        .expect("crossing route");
    let track_id = engine.snapshot().pcb.tracks.last().expect("track").id;
    assert!(
        checks::drc(engine.snapshot())
            .iter()
            .any(|finding| finding.rule_id == "DRC_OUTSIDE_BOARD"
                && finding.object_ids == [track_id])
    );
}

#[test]
fn schematic_constraint_reaches_pcb_only_through_eco() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("initial ECO");
    let net_id = engine
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "IO_IN")
        .expect("IO_IN")
        .id;
    let at = |x: &str| Coordinate {
        x: x.into(),
        y: "15".into(),
        unit: Unit::Millimeter,
    };
    engine
        .execute(
            engine.revision(),
            Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id,
                layer: Layer::TopCopper,
                width: "0.3".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![at("10"), at("11")],
            },
        )
        .expect("route");
    let track_id = engine.snapshot().pcb.tracks[0].id;
    let narrow = |engine: &Engine| {
        checks::drc(engine.snapshot())
            .iter()
            .any(|item| item.rule_id == "DRC_TRACK_WIDTH" && item.object_ids == [track_id])
    };
    assert!(!narrow(&engine));
    engine
        .execute(
            engine.revision(),
            Command::SetConstraint {
                scope_kind: "project".into(),
                scope_id: engine.snapshot().manifest.id,
                rule_id: "DRC_TRACK_WIDTH".into(),
                value: "0.5".into(),
                unit: Unit::Millimeter,
            },
        )
        .expect("set schematic rule");
    assert!(!narrow(&engine), "PCB retains its previously applied rule");
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(proposal.rows.len(), 1);
    assert!(matches!(
        proposal.rows[0].operation,
        eco::EcoOperation::UpsertConstraint { .. }
    ));
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("constraint ECO");
    assert!(narrow(&engine));
    assert_eq!(engine.snapshot().pcb.applied_constraints.len(), 1);
    let folder = std::env::temp_dir().join(format!("eda-rule-{}", Id::new_v4()));
    let path = folder.join("rule.edaproj");
    save_all(&path, engine.snapshot()).expect("save rule");
    let loaded = load_project(&path).expect("load rule");
    assert_eq!(
        loaded.pcb.applied_constraints,
        engine.snapshot().pcb.applied_constraints
    );
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn track_width_rule_distinguishes_below_and_at_threshold() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids: ids,
            },
        )
        .expect("ECO");
    let net = engine
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "IO_IN")
        .expect("IO_IN")
        .id;
    let coordinate = |x: &str| Coordinate {
        x: x.into(),
        y: "1".into(),
        unit: Unit::Millimeter,
    };
    for (width, end) in [("0.249", "2"), ("0.250", "3")] {
        engine
            .execute(
                engine.revision(),
                Command::CommitRoute {
                    radius_um: None,
                    auto_neck: false,
                    remove_antennas: false,
                    loop_removal: Default::default(),
                    walkaround: false,
                    push_vias: false,
                    push_obstacles: false,
                    net_id: net,
                    layer: Layer::TopCopper,
                    width: width.into(),
                    width_unit: Unit::Millimeter,
                    vertices: vec![coordinate("1"), coordinate(end)],
                },
            )
            .expect("route");
    }
    let narrow = engine.snapshot().pcb.tracks[0].id;
    let exact = engine.snapshot().pcb.tracks[1].id;
    let width_findings: Vec<_> = checks::drc(engine.snapshot())
        .into_iter()
        .filter(|item| item.rule_id == "DRC_TRACK_WIDTH")
        .collect();
    assert!(
        width_findings
            .iter()
            .any(|item| item.object_ids == [narrow])
    );
    assert!(!width_findings.iter().any(|item| item.object_ids == [exact]));
}

#[test]
fn blank_project_template_opens_with_editable_documents() {
    let state = fixture::empty_project("New PCB Project");
    assert!(state.schematic.components.is_empty());
    assert!(state.pcb.components.is_empty());
    for (name, prefix, footprint) in [
        ("1k", "R", "R_0603"),
        ("0.1uF 10V", "C", "C_0603"),
        ("LED", "D", "LED_0603"),
        ("POWER IO", "J", "HDR_4P_2.54_THT"),
    ] {
        let symbol = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.name == name)
            .unwrap();
        let model = symbol.import.as_ref().unwrap();
        assert_eq!(model.prefix, prefix);
        assert_eq!(
            model.footprint_id,
            state
                .footprints
                .footprints
                .iter()
                .find(|f| f.name == footprint)
                .unwrap()
                .id
        );
    }
    let folder = std::env::temp_dir().join(format!("eda-blank-{}", Id::new_v4()));
    let manifest = folder.join("design.edaproj");
    save_all(&manifest, &state).expect("save blank project");
    let loaded = load_project(&manifest).expect("reopen blank project");
    assert_eq!(loaded, state);
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn eco_stages_packages_by_their_extents_beyond_a_translated_board() {
    let mut state = fixture::power_io();
    for p in &mut state.pcb.board.outline {
        p.x += 50_000_000;
        p.y -= 8_000_000;
    }
    // A long, asymmetric legend projects beyond the header's lands.
    let header = state.schematic.components[0].footprint_id.unwrap();
    let fp = state
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == header)
        .unwrap();
    fp.legend.push(eda_model::schematic::LegendLine {
        bottom: false,
        id: Id::new_v4(),
        width: 200_000,
        vertices: vec![
            Point::new(-2_000_000, -5_000_000),
            Point::new(4_000_000, 5_000_000),
        ],
    });
    let added = |state: &eda_model::ProjectState| {
        eco::propose(state, eda_model::ProjectRevision::new_session())
            .rows
            .into_iter()
            .filter_map(|row| match row.operation {
                eco::EcoOperation::AddComponent { component, .. } => Some(component),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let staged = added(&state);
    let right = state.pcb.board.outline.iter().map(|p| p.x).max().unwrap();
    let mut boxes = Vec::new();
    for c in &staged {
        let fp = state
            .footprints
            .footprints
            .iter()
            .find(|fp| fp.id == c.footprint_id)
            .unwrap();
        let (lo, hi) = eda_engine::geometry::footprint_bounds(fp);
        let (left, right_edge) = (c.position.x + lo.x, c.position.x + hi.x);
        let (bottom, top) = (c.position.y + lo.y, c.position.y + hi.y);
        assert!(left > right);
        assert!(
            boxes
                .iter()
                .all(|&(l, r, b, t)| right_edge < l || left > r || top < b || bottom > t)
        );
        boxes.push((left, right_edge, bottom, top));
    }
    assert_eq!(boxes.len(), state.schematic.components.len());
    // Only the first addition was executed, then the user rotated and moved it.
    let mut existing = *staged[0].clone();
    existing.rotation = 90.into();
    existing.position.x += 20_000_000;
    let occupied_right = existing.position.x + 5_100_000;
    state.pcb.components.push(existing);
    let remaining = added(&state);
    assert_eq!(remaining.len(), staged.len() - 1);
    for c in remaining {
        let fp = state
            .footprints
            .footprints
            .iter()
            .find(|fp| fp.id == c.footprint_id)
            .unwrap();
        assert!(c.position.x + eda_engine::geometry::footprint_bounds(fp).0.x > occupied_right);
    }
}

#[test]
fn interrupted_save_is_diagnosed_before_writable_open() {
    use sha2::{Digest, Sha256};
    let state = fixture::empty_project("Recovery Test");
    let folder = std::env::temp_dir().join(format!("eda-recovery-{}", Id::new_v4()));
    let manifest = folder.join("design.edaproj");
    save_all(&manifest, &state).expect("initial save");
    let reference = &state.manifest.documents[0];
    let hash = Sha256::digest(std::fs::read(folder.join(&reference.path)).expect("read document"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let entry = SaveEntry {
        document_id: reference.id,
        path: reference.path.clone(),
        prior_revision: Some(0),
        target_revision: 1,
        prior_hash: Some(hash.clone()),
        target_hash: "0".repeat(64),
    };
    let intent = SaveIntent {
        operation: Id::new_v4(),
        entries: vec![entry],
    };
    let intent_path = folder.join(".eda/save-all.intent");
    std::fs::write(
        &intent_path,
        serde_json::to_vec(&intent).expect("serialize intent"),
    )
    .expect("write intent");
    assert_eq!(
        inspect_save_intent(&manifest)
            .expect("inspect")
            .expect("intent")[0]
            .state,
        "prior"
    );
    assert!(
        load_project(&manifest).is_err(),
        "mixed revision set must not open writable"
    );
    let mut complete = intent;
    complete.entries[0].target_hash = hash;
    std::fs::write(
        &intent_path,
        serde_json::to_vec(&complete).expect("serialize intent"),
    )
    .expect("write complete intent");
    assert!(inspect_save_intent(&manifest).is_err());
    assert!(load_project(&manifest).is_err());
    std::fs::remove_file(&intent_path).unwrap();
    assert!(load_project(&manifest).is_ok());
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn populated_board_exports_copper_silkscreen_drill_and_revision_report() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let ids = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids: ids,
            },
        )
        .expect("ECO");
    // ECO stages components outside the outline. Place one before checking its ink.
    engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: engine.snapshot().pcb.components[0].id,
                position: Coordinate {
                    x: "10".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0.into(),
                bottom: false,
            },
        )
        .unwrap();
    let folder = std::env::temp_dir().join(format!("eda-output-{}", Id::new_v4()));
    let manifest =
        export::generate(engine.snapshot(), engine.revision(), &folder).expect("generate");
    assert!(
        manifest
            .files
            .iter()
            .any(|file| file.path == "top_copper.gbr" && file.size > 100)
    );
    let silk = std::fs::read_to_string(folder.join("top_silkscreen.gbr")).expect("silkscreen");
    assert!(
        silk.contains("D01*"),
        "designators should create silkscreen geometry"
    );
    let drill = std::fs::read_to_string(folder.join("plated.drl")).expect("drill");
    assert!(drill.starts_with("M48\n"));
    assert!(drill.contains("METRIC,TZ\n;FILE_FORMAT=4:3\nFMAT,2\nG90\n"));
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder.join("drc.json")).expect("DRC report"))
            .expect("valid JSON");
    assert_eq!(
        report["project_revision"]["sequence"],
        engine.revision().sequence
    );
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn missing_footprint_stays_editable_and_ecos_partial_valid_rows() {
    let mut engine = Engine::new(fixture::power_io());
    assert!(
        !checks::erc(engine.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_MISSING_FOOTPRINT")
    );
    let source = engine
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|component| component.designator == "D2")
        .expect("LED")
        .id;
    engine
        .execute(
            engine.revision(),
            Command::SetComponent {
                component_id: source,
                designator: None,
                value: None,
                footprint_id: Some(None),
            },
        )
        .expect("clear footprint");
    assert!(
        checks::erc(engine.snapshot())
            .iter()
            .any(|finding| finding.rule_id == "ERC_MISSING_FOOTPRINT"
                && finding.object_ids.contains(&source))
    );
    let folder = std::env::temp_dir().join(format!("eda-partial-{}", Id::new_v4()));
    let manifest = folder.join("power_io.edaproj");
    save_all(&manifest, engine.snapshot()).expect("save editable incomplete state");
    assert!(
        load_project(&manifest).is_ok(),
        "incomplete design remains writable"
    );
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert!(proposal.rows.iter().any(|row| !row.valid));
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    let result = engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .expect("partial ECO");
    assert!(!result.pending_eco_row_ids.is_empty());
    assert_eq!(engine.snapshot().pcb.components.len(), 16);
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn output_job_settings_control_generated_files() {
    let mut engine = Engine::new(fixture::empty_project("Outputs"));
    engine
        .execute(
            engine.revision(),
            Command::SetOutputJob {
                gerber_layers: vec!["board_outline".into()],
                drill_enabled: false,
                drc_enabled: false,
            },
        )
        .expect("set output job");
    let folder = std::env::temp_dir().join(format!("eda-job-{}", Id::new_v4()));
    let project = folder.join("design.edaproj");
    save_all(&project, engine.snapshot()).expect("save");
    let reopened = load_project(&project).expect("reopen");
    assert_eq!(reopened.output_job.gerber_layers, ["board_outline"]);
    let output = folder.join("outputs");
    let result = export::generate(&reopened, engine.revision(), &output).expect("generate");
    assert_eq!(result.validation_status, "not_checked");
    assert_eq!(
        result
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        ["board_outline.gbr"]
    );
    assert!(!output.join("drc.json").exists());
    assert!(!output.join("plated.drl").exists());
    std::fs::remove_dir_all(folder).expect("cleanup");
}

#[test]
fn two_layer_route_commits_tracks_and_via_as_one_undo_item() {
    let mut engine = Engine::new(fixture::power_io());
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let rows = proposal.rows.iter().map(|row| row.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids: rows,
            },
        )
        .expect("ECO");
    let net_id = engine.snapshot().pcb.nets[0].id;
    let point = |x: &str, y: &str| Coordinate {
        x: x.into(),
        y: y.into(),
        unit: Unit::Millimeter,
    };
    let command = Command::CommitRouteWithVias {
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        loop_removal: Default::default(),
        walkaround: false,
        push_vias: false,
        push_obstacles: false,
        net_id,
        width: "0.5".into(),
        width_unit: Unit::Millimeter,
        legs: vec![
            RouteLeg {
                width: None,
                via: None,
                layer: Layer::TopCopper,
                vertices: vec![point("10", "10"), point("12", "10")],
            },
            RouteLeg {
                width: None,
                via: None,
                layer: Layer::BottomCopper,
                vertices: vec![point("12", "10"), point("14", "10")],
            },
        ],
    };
    let result = engine
        .execute(engine.revision(), command.clone())
        .expect("two-layer route");
    assert_eq!(result.changed_object_ids.len(), 3);
    assert_eq!(engine.snapshot().pcb.tracks.len(), 2);
    assert_eq!(engine.snapshot().pcb.vias.len(), 1);
    assert_eq!(engine.snapshot().pcb.vias[0].layer_mask, 3);
    let existing = engine.snapshot().pcb.vias.clone();
    let branch = engine.execute(engine.revision(), command).unwrap();
    assert_eq!(branch.changed_object_ids.len(), 2);
    assert_eq!(existing, engine.snapshot().pcb.vias);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: branch.transaction_id.unwrap(),
            },
        )
        .unwrap();

    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.expect("transaction"),
            },
        )
        .expect("undo route");
    assert!(engine.snapshot().pcb.tracks.is_empty());
    assert!(engine.snapshot().pcb.vias.is_empty());
}

#[test]
fn pcb_route_preview_checks_the_active_layer_and_rule_width() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&source).unwrap();
    let vin = state
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "VIN12")
        .unwrap()
        .id;
    let rules = checks::constraints(&state);
    let width = checks::route_width(&state, vin, &rules);
    assert_eq!(
        width,
        eda_model::units::parse_length("0.5", Unit::Millimeter).unwrap()
    );

    let point = |x: &str, y: &str| {
        let mm = |value| eda_model::units::parse_length(value, Unit::Millimeter).unwrap();
        Point::new(mm(x), mm(y))
    };
    let preview = |layer, a, b| checks::route_preview_warning(&state, vin, layer, width, a, &[b]);
    assert_eq!(
        preview(Layer::TopCopper, point("3", "12"), point("8", "12")),
        None
    );
    assert_eq!(
        preview(Layer::TopCopper, point("3", "12"), point("3", "14.54")),
        Some("Copper clearance")
    );
    assert_eq!(
        preview(Layer::TopCopper, point("10", "7"), point("11", "7")),
        Some("Copper clearance")
    );
    assert_eq!(
        preview(Layer::BottomCopper, point("10", "7"), point("11", "7")),
        None
    );
    assert_eq!(
        preview(Layer::BottomCopper, point("10", "7"), point("10", "0")),
        Some("Board edge clearance")
    );
}

#[test]
fn rounded_pad_clearance_uses_the_corner_arc() {
    use eda_engine::geometry::{P, Shape, separation};
    let lo = P { x: 0.0, y: 0.0 };
    let hi = P { x: 80.0, y: 100.0 };
    let rounded = Shape::RoundedRect(lo, hi, 20.0);
    let corner = Shape::Circle(lo, 0.0);
    assert_eq!(separation(Shape::Rect(lo, hi), corner), 0.0);
    assert!((separation(rounded, corner) - 20.0 * (2.0_f64.sqrt() - 1.0)).abs() < 1e-9);
    assert_eq!(
        separation(rounded, Shape::Circle(P { x: 0.0, y: 50.0 }, 0.0)),
        0.0
    );
}

#[test]
fn gloss_collapses_a_staircase_and_preserves_a_branch_and_undo() {
    let mut state = fixture::power_io();
    let net = Id::new_v4();
    let point = |x: i64, y: i64| Point::new(x * 100_000, y * 100_000);
    let track = |vertices| eda_model::pcb::Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id: net,
        layer: Layer::TopCopper,
        width: 10_000,
        vertices,
    };
    state.pcb.tracks.push(track(vec![
        point(10, 10),
        point(20, 10),
        point(20, 20),
        point(30, 20),
        point(30, 30),
        point(40, 30),
        point(40, 40),
    ]));
    let branch = track(vec![point(20, 10), point(20, 5)]);
    state.pcb.tracks.push(branch.clone());
    let before = state.pcb.tracks.clone();
    let mut engine = Engine::new(state);
    let result = engine
        .execute(engine.revision(), Command::GlossTracks)
        .unwrap();
    let after = &engine.snapshot().pcb.tracks;
    assert_eq!(
        after[0].vertices,
        vec![point(10, 10), point(20, 10), point(40, 30), point(40, 40)]
    );
    assert_eq!(after[1], branch);
    assert!(
        engine
            .execute(engine.revision(), Command::GlossTracks)
            .unwrap()
            .transaction_id
            .is_none()
    );
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, before);
}

#[test]
fn routed_power_io_reports_exact_faults_and_clears_after_repair() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = load_project(&path).unwrap();
    assert!(checks::erc(&state).is_empty());
    assert!(checks::drc(&state).is_empty());
    let pad = |name: &str, pin: &str| {
        let component = state
            .pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap();
        state
            .pcb
            .pads
            .iter()
            .find(|p| p.component_id == component.id && p.number == pin)
            .unwrap()
            .id
    };
    let r1_pad = pad("R1", "1");
    let tp_pad = pad("TP4", "1");
    let led_net = state
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "LED_A")
        .unwrap()
        .id;
    let led = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.net_id == led_net)
        .unwrap();
    let track_id = state.pcb.tracks[led].id;
    let original_vertices = state.pcb.tracks[led].vertices.clone();
    let mm = |s| eda_model::units::parse_length(s, Unit::Millimeter).unwrap();
    state.pcb.tracks[led].vertices.extend([
        Point::new(mm("30.35"), mm("11.75")),
        Point::new(mm("29.625"), mm("11.75")),
    ]);
    let revision = eda_model::ProjectRevision::new_session();
    let root = std::env::temp_dir().join(format!("eda-gate5-{}", Id::new_v4()));
    let report = |name, state: &eda_model::ProjectState, status| {
        let dir = root.join(name);
        let result = export::generate(state, revision, &dir).unwrap();
        assert_eq!(result.validation_status, status);
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("drc.json")).unwrap()).unwrap();
        assert_eq!(report["project_revision"], serde_json::json!(revision));
        serde_json::from_value::<Vec<eda_model::Finding>>(report["findings"].clone()).unwrap()
    };
    let clearance = report("clearance", &state, "validation_failed");
    // The clearance fault extends the track past its intended pad.
    assert_eq!(clearance.len(), 2, "{clearance:?}");
    assert_eq!(clearance[1].rule_id, "DRC_NET_ANTENNAE");
    assert_eq!(clearance[1].object_ids, [track_id]);
    assert_eq!(
        clearance[1].position,
        Some(Point::new(mm("29.625"), mm("11.75")))
    );
    assert_eq!(clearance[0].rule_id, "DRC_CLEARANCE");
    assert_eq!(clearance[0].object_ids, [r1_pad, track_id]);
    state.pcb.tracks[led].vertices = original_vertices;
    assert!(checks::drc(&state).is_empty());

    // The branch from J3.3 to TP4.1 is separate from the trunk to U2.2.
    let tp = state
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap()
        .position;
    let index = state
        .pcb
        .tracks
        .iter()
        .position(|t| t.vertices.last() == Some(&tp))
        .unwrap();
    let branch = state.pcb.tracks.remove(index);
    let disconnected = report("open", &state, "validation_failed");
    assert_eq!(disconnected.len(), 1);
    assert_eq!(disconnected[0].rule_id, "DRC_UNROUTED");
    let trunk = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == branch.net_id)
        .unwrap();
    let mut expected = [tp_pad, trunk.id];
    expected.sort();
    assert_eq!(disconnected[0].object_ids, expected);
    state.pcb.tracks.insert(index, branch);
    assert!(report("repaired", &state, "passed").is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn mounting_hole_checks_copper_and_failed_drill_leaves_no_output_set() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = load_project(&path).unwrap();
    let via = &state.pcb.vias[0];
    let hole = eda_model::pcb::MountingHole {
        mask_open: [false; 2],
        id: Id::new_v4(),
        position: via.position,
        diameter: via.drill,
    };
    let pair = [hole.id, via.id];
    state.pcb.board.mounting_holes.push(hole);
    assert!(
        checks::drc(&state)
            .iter()
            .any(|f| f.rule_id == "DRC_DRILL_COPPER" && f.object_ids == pair)
    );

    // All six Gerbers and the plated drill finish staging before the invalid
    // mechanical drill is encountered.
    state.pcb.board.mounting_holes[0].position.x = i64::MAX;
    let root = std::env::temp_dir().join(format!("eda-output-failure-{}", Id::new_v4()));
    let destination = root.join("output");
    let revision = eda_model::ProjectRevision::new_session();
    assert!(matches!(
        export::generate(&state, revision, &destination),
        Err(export::ExportError::CoordinateRange)
    ));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir(&root).unwrap();
}

#[test]
fn catalog_track_slide_preserves_contacts_and_rejects_collisions() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let state = load_project(&path).unwrap();
    let net = state.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    let track = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == net)
        .unwrap()
        .clone();
    let original = state.pcb.tracks.clone();
    let slide = |i, y: &str| Command::SlideTrackSegment {
        push_first: false,
        hug_at: None,
        zero_miter: false,
        push_vias: false,
        push_obstacles: false,
        track_id: track.id,
        segment_index: i,
        offset: Coordinate {
            x: "0".into(),
            y: y.into(),
            unit: Unit::Millimeter,
        },
    };
    let mut engine = Engine::new(state);
    let revision = engine.revision();
    // The lower row of signal lands sits 2.54 mm below the selected rail.
    assert!(engine.execute(revision, slide(0, "-2.54")).is_err());
    assert_eq!(engine.revision(), revision);
    assert_eq!(engine.snapshot().pcb.tracks, original);
    assert!(
        engine
            .execute(revision, slide(0, "0"))
            .unwrap()
            .transaction_id
            .is_none()
    );
    let transaction = engine
        .execute(revision, slide(0, "3"))
        .unwrap()
        .transaction_id
        .unwrap();
    let edited = engine
        .snapshot()
        .pcb
        .tracks
        .iter()
        .find(|t| t.id == track.id)
        .unwrap();
    assert_eq!(edited.vertices.len(), 4);
    assert_eq!(edited.vertices.first(), track.vertices.first());
    assert_eq!(edited.vertices.last(), track.vertices.last());
    assert!(checks::drc(engine.snapshot()).is_empty());
    let middle = &edited.vertices[1..3];
    assert_eq!(middle[0].y, middle[1].y);
    for pair in [&edited.vertices[0..2], &edited.vertices[2..4]] {
        assert_eq!(pair[0].x.abs_diff(pair[1].x), pair[0].y.abs_diff(pair[1].y));
    }
    assert_eq!(
        eda_engine::slide_vertices(
            engine.snapshot(),
            track.id,
            1,
            Point::new(0, track.vertices[0].y - middle[0].y)
        )
        .unwrap(),
        track.vertices
    );
    // Sliding a diagonal shoulder also keeps the terminal positions fixed.
    let diagonal =
        eda_engine::slide_vertices(engine.snapshot(), track.id, 0, Point::new(0, 100_000)).unwrap();
    assert_ne!(diagonal, edited.vertices);
    assert_eq!(diagonal.first(), track.vertices.first());
    assert_eq!(diagonal.last(), track.vertices.last());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: transaction,
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, original);

    // A same-net branch landing at the midpoint cannot be orphaned by a slide.
    let mut branched = engine.snapshot().clone();
    let mut branch = track.clone();
    branch.id = Id::new_v4();
    let mid = Point::new(
        (track.vertices[0].x + track.vertices[1].x) / 2,
        track.vertices[0].y,
    );
    branch.vertices = vec![mid, Point::new(mid.x, mid.y - 200_000)];
    branched.pcb.tracks.push(branch);
    assert!(eda_engine::slide_vertices(&branched, track.id, 0, Point::new(0, 900_000)).is_err());
}

#[test]
fn sliding_led_a_past_its_pad_row_reverses_the_shoulders() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let state = load_project(&manifest).unwrap();
    let net = state
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "LED_A")
        .unwrap()
        .id;
    let track = state.pcb.tracks.iter().find(|t| t.net_id == net).unwrap();
    let [left, right] = track.vertices[..] else {
        panic!("expected a straight fixture trace")
    };
    for push in [false, true] {
        let mut engine = Engine::new(state.clone());
        let step = 196_850; // The desktop's 0.5 mm grid in native units.
        // Cross the row without stopping on it. Cross back again, then land exactly on it.
        for (index, delta, height) in [(0, -4, -4_i64), (1, 5, 1), (1, -3, -2), (1, 2, 0)] {
            engine
                .execute(
                    engine.revision(),
                    Command::SlideTrackSegment {
                        push_first: false,
                        hug_at: None,
                        zero_miter: false,
                        track_id: track.id,
                        segment_index: index,
                        push_vias: false,
                        push_obstacles: push,
                        offset: Coordinate {
                            x: "0".into(),
                            y: (delta * step).to_string(),
                            unit: Unit::Native,
                        },
                    },
                )
                .unwrap();
            let mut expected = vec![left];
            if height != 0 {
                expected.push(Point::new(
                    left.x + height.abs() * step,
                    left.y + height * step,
                ));
                expected.push(Point::new(
                    right.x - height.abs() * step,
                    right.y + height * step,
                ));
            }
            expected.push(right);
            let mut all_tracks = state.pcb.tracks.clone();
            all_tracks
                .iter_mut()
                .find(|t| t.id == track.id)
                .unwrap()
                .vertices = expected;
            assert_eq!(engine.snapshot().pcb.tracks, all_tracks);
            assert!(checks::drc(engine.snapshot()).is_empty());
        }
    }
}

#[test]
fn crossing_the_anchor_line_matches_a_fresh_slide_in_each_orientation() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let mut state = load_project(&manifest).unwrap();
    // Exercise all octilinear directions in an empty region of the fixture.
    let a = Point::new(8_000_000, 4_000_000);
    let id = state.pcb.tracks[0].id;
    for (dx, dy) in [
        (1, 0),
        (0, 1),
        (1, 1),
        (1, -1),
        (-1, 0),
        (0, -1),
        (-1, -1),
        (-1, 1),
    ] {
        let b = Point::new(a.x + 1_000_000 * dx, a.y + 1_000_000 * dy);
        state.pcb.tracks[0].vertices = vec![a, b];
        let normal = |step| Point::new(-dy * step, dx * step);
        let above = eda_engine::slide_vertices(&state, id, 0, normal(100_000)).unwrap();
        state.pcb.tracks[0].vertices =
            eda_engine::slide_vertices(&state, id, 0, normal(-200_000)).unwrap();
        assert_eq!(
            eda_engine::slide_vertices(&state, id, 1, normal(200_000)).unwrap(),
            [a, b]
        );
        assert_eq!(
            eda_engine::slide_vertices(&state, id, 1, normal(300_000)).unwrap(),
            above
        );
    }
}

#[test]
fn catalog_shove_propagates_and_undo_restores_every_track() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let mut state = load_project(&path).unwrap();
    let mm = |n: &str| eda_model::units::parse_length(n, Unit::Millimeter).unwrap();
    let by_net = |name: &str| state.pcb.nets.iter().find(|n| n.name == name).unwrap().id;
    let led = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == by_net("LED_A"))
        .unwrap()
        .clone();
    let rail = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == by_net("+5V"))
        .unwrap()
        .clone();
    let mut third = rail.clone();
    third.net_id = by_net("GND");
    third.id = Id::new_v4();
    third.vertices = vec![
        Point::new(mm("5"), mm("22")),
        Point::new(mm("44"), mm("22")),
    ];
    let mut bottom = third.clone();
    bottom.id = Id::new_v4();
    bottom.layer = Layer::BottomCopper;
    state.pcb.tracks.extend([third.clone(), bottom.clone()]);
    let baseline = state.pcb.tracks.clone();
    let expected_findings = checks::drc(&state);
    let mut engine = Engine::new(state);
    let command = Command::SlideTrackSegment {
        push_first: false,
        hug_at: None,
        zero_miter: false,
        track_id: led.id,
        segment_index: 0,
        push_vias: false,
        push_obstacles: true,
        offset: Coordinate {
            x: "0".into(),
            y: "4.5".into(),
            unit: Unit::Millimeter,
        },
    };
    let moved = engine.execute(engine.revision(), command).unwrap();
    for id in [led.id, rail.id, third.id] {
        assert!(moved.changed_object_ids.contains(&id));
    }
    assert_eq!(moved.changed_object_ids.len(), 3);
    for (old, new) in baseline.iter().zip(&engine.snapshot().pcb.tracks) {
        assert_eq!(new.vertices.first(), old.vertices.first());
        assert_eq!(new.vertices.last(), old.vertices.last());
        assert_eq!(
            (new.id, new.net_id, new.layer, new.width),
            (old.id, old.net_id, old.layer, old.width)
        );
    }
    assert_eq!(engine.snapshot().pcb.tracks.last(), Some(&bottom));
    // Only the displaced free-ended track gets longer. No new violation.
    let mut after = checks::drc(engine.snapshot());
    let index = expected_findings
        .iter()
        .position(|f| f.rule_id == "DRC_NET_ANTENNAE" && f.object_ids == [third.id])
        .unwrap();
    assert!(after[index].measured > expected_findings[index].measured);
    after[index].measured = expected_findings[index].measured;
    assert_eq!(after, expected_findings);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: moved.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, baseline);
    assert_eq!(checks::drc(engine.snapshot()), expected_findings);
    // Reverse the gesture: the supply rail would pass fixed LED and resistor pads.
    let revision = engine.revision();
    let blocked = Command::SlideTrackSegment {
        push_first: false,
        hug_at: None,
        zero_miter: false,
        track_id: rail.id,
        segment_index: 0,
        push_vias: false,
        push_obstacles: true,
        offset: Coordinate {
            x: "0".into(),
            y: "-5".into(),
            unit: Unit::Millimeter,
        },
    };
    assert!(engine.execute(revision, blocked).is_err());
    assert_eq!(engine.revision(), revision);
    assert_eq!(engine.snapshot().pcb.tracks, baseline);
}

#[test]
fn route_preview_and_commit_displace_the_same_catalog_track() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let mut state = load_project(&path).unwrap();
    let net = state
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "LED_A")
        .unwrap()
        .id;
    let led = state
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == net)
        .unwrap()
        .clone();
    state.pcb.tracks.retain(|t| t.id != led.id);
    let start = led.vertices[0];
    let end = *led.vertices.last().unwrap();
    let d = eda_model::units::parse_length("3.25", Unit::Millimeter).unwrap();
    let points = [
        start,
        Point::new(start.x + d, start.y + d),
        Point::new(end.x - d, end.y + d),
        end,
    ];
    let route = Command::CommitRoute {
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        loop_removal: Default::default(),
        walkaround: false,
        net_id: net,
        layer: led.layer,
        width: led.width.to_string(),
        width_unit: Unit::Native,
        push_vias: false,
        push_obstacles: true,
        vertices: points
            .map(|p| Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: Unit::Native,
            })
            .to_vec(),
    };
    let preview = eda_engine::commands::preview_route_shove(&state, route.clone()).unwrap();
    assert_eq!(preview.len(), 1);
    let mut engine = Engine::new(state);
    let applied = engine.execute(engine.revision(), route).unwrap();
    assert_eq!(applied.changed_object_ids.len(), 2);
    assert!(engine.snapshot().pcb.tracks.contains(&preview[0]));
    assert!(checks::drc(engine.snapshot()).is_empty());
    let folder = std::env::temp_dir().join(format!("eda-shove-{}", Id::new_v4()));
    let saved = folder.join("design.edaproj");
    save_all(&saved, engine.snapshot()).unwrap();
    assert_eq!(
        load_project(&saved).unwrap().pcb.tracks,
        engine.snapshot().pcb.tracks
    );
    std::fs::remove_dir_all(folder).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: applied.transaction_id.unwrap(),
            },
        )
        .unwrap();

    // Put both layer changes directly on the old supply centerline. The supply
    // must clear the larger annuli as well as both new top-side approaches.
    let d = eda_model::units::parse_length("2.54", Unit::Millimeter).unwrap();
    let v1 = Point::new(start.x + d, start.y + d);
    let v2 = Point::new(end.x - d, end.y + d);
    let legs = [
        (Layer::TopCopper, [start, v1]),
        (Layer::BottomCopper, [v1, v2]),
        (Layer::TopCopper, [v2, end]),
    ]
    .into_iter()
    .map(|(layer, pair)| RouteLeg {
        width: None,
        via: None,
        layer,
        vertices: pair
            .map(|p| Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: Unit::Native,
            })
            .to_vec(),
    })
    .collect();
    let layered = Command::CommitRouteWithVias {
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        loop_removal: Default::default(),
        walkaround: false,
        push_vias: false,
        push_obstacles: true,
        net_id: net,
        width: led.width.to_string(),
        width_unit: Unit::Native,
        legs,
    };
    let preview =
        eda_engine::commands::preview_route_shove(engine.snapshot(), layered.clone()).unwrap();
    assert_eq!(preview.len(), 1);
    engine.execute(engine.revision(), layered).unwrap();
    assert!(engine.snapshot().pcb.tracks.contains(&preview[0]));
    assert_eq!(engine.snapshot().pcb.vias.len(), 2);
    assert!(checks::drc(engine.snapshot()).is_empty());
}

#[test]
fn shrinking_the_j3_u2_diagonal_holds_the_corner_through_overtravel() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&manifest).unwrap();
    let id = Id::parse_str("3604b32e-4e7b-468f-a3b3-3d9abbc1bba0").unwrap();
    let track = state.pcb.tracks.iter().find(|t| t.id == id).unwrap();
    let [start, a, b, next, finish] = track.vertices[..] else {
        panic!("expected the routed J3–U2 trace");
    };
    let corner = Point::new(a.x, b.y);
    let span = b.x - a.x;
    for push in [false, true] {
        for zero_miter in [false, true] {
            let minimum = if zero_miter { 0 } else { track.width / 2 };
            let threshold = (span - minimum + 1) / 2;
            for travel in [
                threshold - 10,
                threshold,
                threshold + 500_000,
                threshold + 100_000_000,
            ] {
                let mut engine = Engine::new(state.clone());
                let result = engine
                    .execute(
                        engine.revision(),
                        Command::SlideTrackSegment {
                            push_first: false,
                            hug_at: None,
                            track_id: id,
                            segment_index: 1,
                            push_vias: false,
                            push_obstacles: push,
                            zero_miter,
                            offset: Coordinate {
                                x: (-travel).to_string(),
                                y: (-travel).to_string(),
                                unit: Unit::Native,
                            },
                        },
                    )
                    .unwrap();
                let setback = (span - 2 * travel).max(minimum);
                let mut expected = vec![
                    start,
                    Point::new(corner.x, corner.y + setback),
                    Point::new(corner.x + setback, corner.y),
                    next,
                    finish,
                ];
                expected.dedup();
                assert_eq!(result.changed_object_ids, vec![id]);
                assert_eq!(
                    engine
                        .snapshot()
                        .pcb
                        .tracks
                        .iter()
                        .find(|t| t.id == id)
                        .unwrap()
                        .vertices,
                    expected
                );
                assert!(checks::drc(engine.snapshot()).is_empty());
                engine
                    .execute(
                        engine.revision(),
                        Command::Undo {
                            transaction_id: result.transaction_id.unwrap(),
                        },
                    )
                    .unwrap();
                assert_eq!(engine.snapshot().pcb.tracks, state.pcb.tracks);
            }
        }
    }
}

#[test]
fn sheet_page_edit_roundtrips_and_undo_restores_the_original_drawing() {
    use eda_model::schematic::{PageStyle, ZoneOrigin};
    let state = fixture::power_io();
    let sheet = state.schematic.sheets[0].clone();
    let style = PageStyle {
        appearance: Default::default(),
        columns: 6,
        rows: 5,
        origin: ZoneOrigin::BottomRight,
        margins: [1_000_000, 2_000_000, 1_200_000, 2_500_000],
        show_zones: false,
        title_block: true,
        title: "Power distribution".into(),
        document_blank: false,
        document_number: "P-24".into(),
        revision: "C".into(),
        drawn_by: "EE".into(),
    };
    let mut engine = Engine::new(state.clone());
    let command = |w| Command::SetSchematicPage {
        sheet_id: sheet.id,
        width_native: w,
        height_native: 82_677_165,
        page: style.clone(),
    };
    let rev = engine.revision();
    assert!(engine.execute(rev, command(2_000_000)).is_err());
    assert_eq!(engine.revision(), rev);
    let edit = engine.execute(rev, command(116_929_134)).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(
        reopened.schematic.sheets,
        engine.snapshot().schematic.sheets
    );
    assert_eq!(reopened.schematic.sheets[0].page, style);
    assert_eq!(reopened.schematic.components, state.schematic.components);
    assert_eq!(reopened.schematic.wires, state.schematic.wires);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: edit.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().schematic.sheets[0], sheet);
}

#[test]
fn deleting_routed_copper_is_atomic_and_keeps_pad_membership() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let board = eda_format::project_io::load_project(&fixture).unwrap();
    let mut engine = eda_engine::Engine::new(board.clone());
    let track = board.pcb.tracks[0].id;
    let via = board.pcb.vias[0].id;
    for invalid in [
        vec![track, track],
        vec![track, board.pcb.pads[0].id],
        vec![],
    ] {
        assert!(
            engine
                .execute(
                    engine.revision(),
                    eda_engine::Command::DeleteRoutedCopper {
                        object_ids: invalid
                    }
                )
                .is_err()
        );
        assert_eq!(engine.snapshot(), &board);
    }
    let result = engine
        .execute(
            engine.revision(),
            eda_engine::Command::DeleteRoutedCopper {
                object_ids: vec![track, via],
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.nets, board.pcb.nets);
    assert!(!engine.snapshot().pcb.vias.iter().any(|v| v.id == via));
    engine
        .execute(
            engine.revision(),
            eda_engine::Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, board.pcb.tracks);
    assert_eq!(engine.snapshot().pcb.vias, board.pcb.vias);
}

#[test]
fn editing_net_labels_preserves_identity_and_checks_the_local_anchor() {
    let mut state = fixture::empty_project("Labels");
    let sheet_id = state.schematic.sheets[0].id;
    for y in [0, 1_000] {
        state.schematic.wires.push(eda_model::Wire {
            width_um: None,
            color: Default::default(),
            id: Id::new_v4(),
            sheet_id,
            vertices: vec![Point::new(0, y), Point::new(1_000, y)],
        });
        state.schematic.labels.push(eda_model::NetLabel {
            style: Default::default(),
            color: Default::default(),
            power: None,
            global: false,
            id: Id::new_v4(),
            sheet_id,
            position: Point::new(500, y),
            name: if y == 0 { "Sense" } else { "sense" }.into(),
        });
    }
    assert_eq!(connectivity::compile(&state).len(), 1);
    let original = state.schematic.labels[1].clone();
    let mut engine = Engine::new(state);
    engine
        .execute(
            engine.revision(),
            Command::SetNetLabel {
                label_id: original.id,
                name: Some("Return".into()),
                position: None,
            },
        )
        .unwrap();
    assert_eq!(connectivity::compile(engine.snapshot()).len(), 2);
    let floating = Coordinate {
        x: "5".into(),
        y: "4".into(),
        unit: Unit::Millimeter,
    };
    engine
        .execute(
            engine.revision(),
            Command::SetNetLabel {
                label_id: original.id,
                name: Some("sense".into()),
                position: Some(floating.clone()),
            },
        )
        .unwrap();
    let findings = checks::erc(engine.snapshot());
    assert_eq!(findings.len(), 3);
    assert!(findings[1..].iter().all(|f|f.rule_id=="ERC_FLOATING_WIRE" && f.severity==eda_model::Severity::Warning));
    assert_eq!(findings[0].rule_id, "ERC_FLOATING_NET_LABEL");
    assert_eq!(findings[0].position, Some(floating.to_native().unwrap()));
    assert_eq!(findings[0].object_ids, vec![original.id]);
    let deletion = engine
        .execute(
            engine.revision(),
            Command::DeleteNetLabel {
                label_id: original.id,
            },
        )
        .unwrap();
    assert_eq!(checks::erc(engine.snapshot()), findings[1..]);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: deletion.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(checks::erc(engine.snapshot()), findings);
}

#[test]
fn explicit_power_net_width_overrides_the_fixture_default_only_after_transfer() {
    let mut state = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let id = state
        .pcb
        .nets
        .iter()
        .find(|net| net.name == "+5V")
        .unwrap()
        .id;
    let rules = checks::constraints(&state);
    let default = checks::route_width(&state, id, &rules);
    let override_rule = eda_model::Constraint {
        id: Id::new_v4(),
        scope_kind: "net".into(),
        scope_id: id,
        rule_id: "DRC_TRACK_WIDTH".into(),
        value: "0.6".into(),
        unit: "mm".into(),
    };
    state.manifest.constraints.push(override_rule.clone());
    assert_eq!(checks::route_width(&state, id, &rules), default);
    state.pcb.applied_constraints.push(override_rule);
    assert_eq!(
        checks::route_width(&state, id, &rules),
        eda_model::units::parse_length("0.6", Unit::Millimeter).unwrap()
    );
}

#[test]
fn deleting_a_sheet_selection_is_atomic_and_undo_restores_bindings() {
    let original = fixture::power_io();
    let mut e = Engine::new(original.clone());
    let parts = &original.schematic.components;
    let ids = vec![parts[0].id, parts[1].id, original.schematic.wires[0].id];
    let mut invalid = ids.clone();
    invalid.push(Id::new_v4());
    assert!(
        e.execute(
            e.revision(),
            Command::DeleteSchematicSelection {
                object_ids: invalid
            }
        )
        .is_err()
    );
    assert_eq!(&original, e.snapshot());
    let result = e
        .execute(
            e.revision(),
            Command::DeleteSchematicSelection {
                object_ids: ids.clone(),
            },
        )
        .unwrap();
    let s = &e.snapshot().schematic;
    assert_eq!(s.components.len(), parts.len() - 2);
    assert_eq!(s.wires.len(), original.schematic.wires.len() - 1);
    assert!(!s.bindings.iter().any(|b| ids.contains(&b.component_id)));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    let s = &e.snapshot().schematic;
    assert_eq!(s.components, *parts);
    assert_eq!(s.wires, original.schematic.wires);
    assert_eq!(s.bindings, original.schematic.bindings);
}

#[test]
fn board_graphics_persist_plot_on_the_selected_layer_and_check_clearance() {
    use eda_model::pcb::{BoardGraphic, GraphicMaterial::*};
    let folder = copy_golden_project("power_io_routed");
    let project = folder.join("power_io.edaproj");
    let mut engine = Engine::new(load_project(&project).unwrap());
    let a = Point::new(3_000_000, 9_000_000);
    let make = |material, bottom| BoardGraphic {
        locked: false,
        id: Id::new_v4(),
        material,
        bottom,
        triangles: vec![[
            a,
            Point::new(a.x + 200_000, a.y),
            Point::new(a.x, a.y + 200_000),
        ]],
    };
    let mut insert = |g: BoardGraphic| {
        engine
            .execute(
                engine.revision(),
                Command::SetBoardGraphic {
                    previous: None,
                    graphic: Some(g),
                },
            )
            .unwrap()
    };
    insert(make(Overlay, false));
    insert(make(SolderMask, true));
    let copper = make(Copper, true);
    let edit = insert(copper.clone());
    // A stale edit can arrive with a fresh session revision after a refresh.
    let mut stale = copper.clone();
    stale.triangles[0][0].x += 1;
    let mut collapsed = copper.clone();
    collapsed.triangles[0][0] = collapsed.triangles[0][1];
    for (before, after) in [(stale, None), (copper.clone(), Some(collapsed))] {
        let revision = engine.revision();
        assert!(
            engine
                .execute(
                    revision,
                    Command::SetBoardGraphic {
                        previous: Some(before),
                        graphic: after,
                    }
                )
                .is_err()
        );
        assert_eq!(engine.revision(), revision);
        assert_eq!(engine.snapshot().pcb.board.graphics.last(), Some(&copper));
    }
    assert!(checks::drc(engine.snapshot()).is_empty());
    let out = folder.join("new-output");
    export::generate(engine.snapshot(), engine.revision(), &out).unwrap();
    let regions = |layer: &str| {
        std::fs::read_to_string(out.join(format!("{layer}.gbr")))
            .unwrap()
            .matches("G36*")
            .count()
    };
    assert_eq!(regions("bottom_copper"), 1);
    assert_eq!(regions("bottom_mask"), 1);
    assert_eq!(regions("top_mask"), 0);
    assert_eq!(regions("top_copper"), 0);
    assert!(regions("top_silkscreen") > 0);
    save_all(&project, engine.snapshot()).unwrap();
    let mut state = load_project(&project).unwrap();
    assert_eq!(
        state.pcb.board.graphics,
        engine.snapshot().pcb.board.graphics
    );
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: edit.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.board.graphics.len(), 2);
    state.pcb.board.graphics.push(make(Copper, true));
    assert!(
        checks::drc(&state)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE" && f.object_ids.contains(&copper.id))
    );
    state.pcb.board.graphics.pop();
    let track = &state.pcb.tracks[0];
    let p = track.vertices[0];
    let g = &mut state.pcb.board.graphics[2];
    g.bottom = track.layer == Layer::BottomCopper;
    g.triangles[0] = [
        p,
        Point::new(p.x + 100000, p.y),
        Point::new(p.x, p.y + 100000),
    ];
    assert!(
        checks::drc(&state)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE" && f.object_ids.contains(&track.id))
    );
    state.pcb.board.graphics[2].triangles[0][0] = Point::new(-1000, 0);
    assert!(
        checks::drc(&state)
            .iter()
            .any(|f| f.rule_id == "DRC_BOARD_EDGE" && f.object_ids.contains(&copper.id))
    );
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn released_projects_retain_edits_and_routing_after_two_saves() {
    // power_io_routed is the frozen Power IO example distributed with v0.2.0.
    // power_io_preview matches the native documents in the v0.3.0 Linux package.
    for fixture in ["compat/0.1.0", "power_io_routed", "power_io_preview"] {
        let folder = copy_golden_project(fixture);
        let manifest = folder.join("power_io.edaproj");
        let mut engine = Engine::new(load_project(&manifest).unwrap());
        let before = engine.snapshot().clone();
        let part = before
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap();
        engine
            .execute(
                engine.revision(),
                Command::SetComponent {
                    component_id: part.id,
                    designator: None,
                    value: Some("22k".into()),
                    footprint_id: None,
                },
            )
            .unwrap();
        for _ in 0..2 {
            save_all(&manifest, engine.snapshot()).unwrap();
            let state = load_project(&manifest).unwrap();
            assert_eq!(
                state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.id == part.id)
                    .unwrap()
                    .value,
                "22k"
            );
            assert_eq!(state.schematic.bindings, before.schematic.bindings);
            assert_eq!(state.schematic.wires, before.schematic.wires);
            assert_eq!(state.pcb.tracks, before.pcb.tracks);
            assert_eq!(state.pcb.nets, before.pcb.nets);
            assert_eq!(state.pcb.vias, before.pcb.vias);
            engine = Engine::new(state);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
