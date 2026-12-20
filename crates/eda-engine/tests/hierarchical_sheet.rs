use eda_engine::{Command, Coordinate, Engine, checks, connectivity, eco};
use eda_format::project_io::{load_project, save_all, save_documents};
use eda_model::schematic::PortDirection;
use eda_model::{Id, Unit};
use std::path::Path;

fn mm(x: i32, y: i32) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Millimeter,
    }
}
fn run(e: &mut Engine, c: Command) -> eda_engine::CommandResult {
    e.execute(e.revision(), c).unwrap()
}

#[test]
fn split_routed_power_io_repair_interface_and_reopen() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let manifest = temp.path().join("power_io.edaproj");
    save_all(&manifest, &original).unwrap();
    let board = temp.path().join("power_io.edapcb");
    let original_bytes = std::fs::read(&board).unwrap();
    let u2 = original
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap()
        .id;
    let root_path = temp.path().join("power_io.edasch");
    let mut raw = eda_format::cfb::read(&root_path).unwrap();
    let extension = eda_format::cfb::Field {
        id: 500,
        wire_type: 5,
        required: false,
        bytes: b"extension".to_vec(),
    };
    raw.streams
        .get_mut("Main")
        .unwrap()
        .iter_mut()
        .find(|r| r.id == u2)
        .unwrap()
        .fields
        .push(extension.clone());
    eda_format::cfb::write(&root_path, &raw).unwrap();
    let parent = original.schematic.sheets[0].id;
    let root = original.schematic.id;
    let mut e = Engine::new(original.clone());
    let added = run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "IO".into(),
            position: mm(30, 126),
        },
    );
    let child = added.changed_object_ids[0];
    let file = e
        .snapshot()
        .schematic
        .sheets
        .iter()
        .find(|p| p.id == child)
        .unwrap()
        .file
        .unwrap()
        .0;
    assert_eq!(added.changed_document_ids.len(), 3);
    assert_eq!(e.related_documents(&[file]).len(), 3);
    // Save from the new child tab, then edit an identical coordinate in both files.
    let group = e.related_documents(&[file]);
    save_documents(&manifest, e.snapshot(), Some(&group)).unwrap();
    e.mark_saved(&group);
    assert!(e.dirty_documents().is_empty());
    let at = mm(20, 20);
    for sheet in [parent, child] {
        run(
            &mut e,
            Command::PlaceNetLabel {
                sheet_id: sheet,
                name: "LOCAL".into(),
                position: at.clone(),
            },
        );
    }
    let nets = connectivity::compile(e.snapshot());
    assert_eq!(nets.iter().filter(|n| n.names == ["LOCAL"]).count(), 2);
    for _ in 0..2 {
        let transaction_id = e.undo_tip().unwrap();
        run(&mut e, Command::Undo { transaction_id });
    }
    assert!(e.dirty_documents().is_empty());
    let symbol = e.snapshot().schematic.sheets[0].symbols[0].id;
    for owner in [symbol, child] {
        run(
            &mut e,
            Command::PlaceSheetTerminal {
                facing: None,
                owner,
                position: at.clone(),
                name: "TEST_PORT".into(),
                io: PortDirection::Bidirectional,
            },
        );
    }
    assert!(eda_engine::hierarchy::interface_findings(e.snapshot()).is_empty());
    for _ in 0..2 {
        let transaction_id = e.undo_tip().unwrap();
        run(&mut e, Command::Undo { transaction_id });
    }
    let src = &original.schematic;
    let mut ids: Vec<_> = src
        .components
        .iter()
        .filter(|c| matches!(c.designator.as_str(), "U2" | "TP4"))
        .map(|c| c.id)
        .collect();
    let in_block = |p: eda_model::Point| {
        p.x < mm(106, 0).to_native().unwrap().x && p.y > mm(0, 109).to_native().unwrap().y
    };
    ids.extend(
        src.wires
            .iter()
            .filter(|w| w.vertices.iter().all(|p| in_block(*p)))
            .map(|w| w.id),
    );
    ids.extend(
        src.labels
            .iter()
            .filter(|l| in_block(l.position))
            .map(|l| l.id),
    );
    let moved = run(
        &mut e,
        Command::TransferToSheet {
            child,
            objects: ids,
        },
    );
    assert_eq!(moved.changed_document_ids.len(), 2);
    assert_eq!(
        e.related_documents(&[root])
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        [root, file].into_iter().collect()
    );
    let tx = moved.transaction_id.unwrap();
    run(&mut e, Command::Undo { transaction_id: tx });
    assert!(e.dirty_documents().is_empty());
    run(&mut e, Command::Redo { transaction_id: tx });
    let applied = e.snapshot();
    assert_eq!(applied.pcb, original.pcb);
    assert_eq!(applied.schematic.bindings, original.schematic.bindings);
    assert!(
        checks::erc(applied).is_empty(),
        "{:?}",
        checks::erc(applied)
    );
    assert!(eco::propose(applied, e.revision()).rows.is_empty());
    let port = applied
        .schematic
        .sheets
        .iter()
        .flat_map(|s| &s.ports)
        .find(|p| p.name == "IO_IN")
        .unwrap()
        .id;
    let entry = applied
        .schematic
        .sheets
        .iter()
        .flat_map(|s| &s.symbols)
        .flat_map(|sym| &sym.entries)
        .find(|p| p.name == "IO_IN")
        .unwrap()
        .id;
    run(
        &mut e,
        Command::EditSheetTerminal {
            facing: None,
            terminal: port,
            name: "SENSE".into(),
            io: PortDirection::Input,
        },
    );
    assert_eq!(
        checks::erc(e.snapshot())
            .iter()
            .filter(|f| f.rule_id == "ERC_SHEET_INTERFACE")
            .count(),
        2
    );
    assert!(
        eco::propose(e.snapshot(), e.revision())
            .rows
            .iter()
            .any(|row| !row.valid)
    );
    run(
        &mut e,
        Command::SynchronizeSheetTerminals {
            source: entry,
            target: port,
        },
    );
    let dirty: Vec<_> = e.dirty_documents().iter().copied().collect();
    save_documents(&manifest, e.snapshot(), Some(&dirty)).unwrap();
    e.mark_saved(&dirty);
    let reopened = load_project(&manifest).unwrap();
    let child_doc = reopened.schematic.document(file).unwrap();
    assert_eq!(child_doc.components.len(), 2);
    assert_eq!(
        eda_engine::queries::object_get(&reopened, u2)
            .unwrap()
            .document_id,
        file
    );
    assert!(
        eda_engine::queries::objects(&reopened, root)
            .unwrap()
            .iter()
            .all(|o| o.id != u2)
    );
    assert!(
        eda_format::cfb::read(&temp.path().join("IO.edasch"))
            .unwrap()
            .streams["Main"]
            .iter()
            .find(|r| r.id == u2)
            .unwrap()
            .fields
            .contains(&extension)
    );
    assert!(
        reopened
            .schematic
            .document(root)
            .unwrap()
            .components
            .iter()
            .all(|c| c.designator != "U2")
    );
    assert!(checks::erc(&reopened).is_empty());
    assert!(eco::propose(&reopened, e.revision()).rows.is_empty());
    assert_eq!(reopened.pcb, original.pcb);
    assert_eq!(std::fs::read(board).unwrap(), original_bytes);
    let edit = run(
        &mut e,
        Command::EditSheetTerminal {
            facing: None,
            terminal: port,
            name: "SENSE".into(),
            io: PortDirection::Output,
        },
    );
    assert_eq!(edit.changed_document_ids, [file]);
    assert_eq!(
        e.dirty_documents().iter().copied().collect::<Vec<Id>>(),
        [file]
    );
    run(
        &mut e,
        Command::Undo {
            transaction_id: edit.transaction_id.unwrap(),
        },
    );
    assert!(e.dirty_documents().is_empty());
}

#[test]
fn edit_sheet_edges_ports_and_move_tp4_between_siblings() {
    use eda_model::Point;
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let mut e = Engine::new(original.clone());
    let sch = &original.schematic;
    let parent = &sch.sheets[0];
    let sym = &parent.symbols[0];
    let child = sch.sheets.iter().find(|p| p.id == sym.child).unwrap();
    let entry = sym.entries.iter().find(|t| t.name == "IO_OUT").unwrap();
    let pin = child.ports.iter().find(|t| t.name == "IO_IN").unwrap();
    let coord = |p: Point| Coordinate {
        x: p.x.to_string(),
        y: p.y.to_string(),
        unit: Unit::Native,
    };
    let at = mm(50, 100).to_native().unwrap();
    let dims = mm(42, 42).to_native().unwrap();
    run(
        &mut e,
        Command::SetSheetGeometry {
            object: sym.id,
            position: coord(at),
            size: None,
        },
    );
    run(
        &mut e,
        Command::SetSheetGeometry {
            object: sym.id,
            position: coord(at),
            size: Some(coord(dims)),
        },
    );
    // A resize around stationary entries preserves their world coordinates.
    let left_entry = e.snapshot().schematic.sheets[0].symbols[0].entries[0].position;
    assert_eq!(left_entry.x, at.x);
    let revision = e.revision();
    assert!(
        e.execute(
            revision,
            Command::SetSheetGeometry {
                object: sym.id,
                position: coord(Point::new(at.x - 2_000_000, at.y)),
                size: Some(coord(dims))
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), revision);
    let right = Point::new(at.x + dims.x, at.y + 8_000_000);
    run(
        &mut e,
        Command::SetSheetGeometry {
            object: entry.id,
            position: coord(right),
            size: None,
        },
    );
    let new_sym = &e.snapshot().schematic.sheets[0].symbols[0];
    assert_eq!(new_sym.dimensions(), dims);
    assert_eq!(
        new_sym
            .entries
            .iter()
            .find(|t| t.id == entry.id)
            .unwrap()
            .position,
        right
    );
    let occupied = new_sym.entries[0].position;
    let revision = e.revision();
    assert!(
        e.execute(
            revision,
            Command::SetSheetGeometry {
                object: entry.id,
                position: coord(occupied),
                size: None
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), revision);
    let shifted = Point::new(pin.position.x, pin.position.y + 2_000_000);
    run(
        &mut e,
        Command::SetSheetGeometry {
            object: pin.id,
            position: coord(shifted),
            size: None,
        },
    );
    let tp = sch
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap();
    let sibling = run(
        &mut e,
        Command::AddChildSheet {
            parent: parent.id,
            name: "Test".into(),
            position: mm(170, 85),
        },
    )
    .changed_object_ids[0];
    let files: Vec<_> = e.dirty_documents().iter().copied().collect();
    e.mark_saved(&files);
    let move_to = |source, target, x, y| Command::RefactorToSheet {
        source,
        target,
        objects: vec![tp.id],
        position: mm(x, y),
    };
    let tx = run(&mut e, move_to(child.id, sibling, 85, 90))
        .transaction_id
        .unwrap();
    let moved = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.id == tp.id)
        .unwrap();
    assert_eq!(
        (moved.sheet_id, moved.position),
        (sibling, mm(85, 90).to_native().unwrap())
    );
    assert_eq!(e.related_documents(&[child.file.unwrap().0]).len(), 3);
    assert!(
        checks::erc(e.snapshot()).is_empty(),
        "{:?}",
        checks::erc(e.snapshot())
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    run(&mut e, Command::Undo { transaction_id: tx });
    assert!(e.dirty_documents().is_empty());
    run(&mut e, Command::Redo { transaction_id: tx });
    run(&mut e, move_to(sibling, parent.id, 106, 107));
    assert!(
        checks::erc(e.snapshot()).is_empty(),
        "{:?}",
        checks::erc(e.snapshot())
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("power_io.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let reopened = load_project(&file).unwrap();
    let symbol = reopened
        .schematic
        .sheets
        .iter()
        .flat_map(|p| &p.symbols)
        .find(|s| s.id == sym.id)
        .unwrap();
    assert_eq!(symbol.size, Some(dims));
    assert_eq!(
        symbol
            .entries
            .iter()
            .find(|t| t.id == entry.id)
            .unwrap()
            .position,
        right
    );
    assert!(checks::erc(&reopened).is_empty());
    assert!(eco::propose(&reopened, e.revision()).rows.is_empty());
    assert_eq!(reopened.pcb, original.pcb);
    let ordered = |mut bindings: Vec<eda_model::PinBinding>| {
        bindings.sort_by_key(|b| b.id);
        bindings
    };
    assert_eq!(
        ordered(reopened.schematic.bindings),
        ordered(original.schematic.bindings)
    );
}

#[test]
fn five_channels_share_one_editor_and_keep_independent_pcb_links() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let root = original
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    let source = original
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap()
        .id;
    let mut engine = Engine::new(original.clone());
    for index in 1..=4 {
        let command = Command::PlaceSheetInstance {
            parent,
            child,
            name: format!("Zone{index}"),
            position: mm(index * 36, 205),
        };
        let added = run(&mut engine, command.clone());
        assert_eq!(added.changed_document_ids, [original.schematic.id]);
        assert!(engine.execute(engine.revision(), command).is_err());
    }
    // Tie only the supplies through explicitly named parent stubs.
    let entries: Vec<_> = engine
        .snapshot()
        .schematic
        .instances(child)
        .skip(1)
        .flat_map(|sym| &sym.entries)
        .filter(|e| matches!(e.name.as_str(), "+5V" | "GND"))
        .cloned()
        .collect();
    assert_eq!(entries.len(), 8);
    for entry in entries {
        let at = |dx: i64| Coordinate {
            x: (entry.position.x + dx).to_string(),
            y: entry.position.y.to_string(),
            unit: Unit::Native,
        };
        run(
            &mut engine,
            Command::PlaceWire {
                sheet_id: parent,
                vertices: vec![at(-500000), at(0)],
            },
        );
        run(
            &mut engine,
            Command::PlaceNetLabel {
                sheet_id: parent,
                name: entry.name,
                position: at(-500000),
            },
        );
    }
    let state = engine.snapshot();
    assert_eq!(state.schematic.components, original.schematic.components);
    assert_eq!(state.schematic.sheets.len(), 2);
    let sheet = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == child)
        .unwrap();
    for sym in state.schematic.instances(child).skip(1) {
        assert_eq!(sym.entries.len(), sheet.ports.len());
        for (entry, port) in sym.entries.iter().zip(&sheet.ports) {
            assert_eq!((&entry.name, entry.io), (&port.name, port.io));
            assert_ne!(entry.id, port.id);
        }
    }
    let nets = connectivity::compile(state);
    for power in ["+5V", "GND"] {
        let original_count = connectivity::compile(&original)
            .into_iter()
            .find(|n| n.names == [power])
            .unwrap()
            .pins
            .len();
        assert_eq!(
            nets.iter().find(|n| n.names == [power]).unwrap().pins.len(),
            original_count + 4
        );
    }
    let mut ids = std::collections::HashSet::new();
    for index in 1..=4 {
        let input = nets
            .iter()
            .find(|n| n.names == [format!("IO_IN_Zone{index}")])
            .unwrap();
        assert_eq!(input.pins.len(), 2);
        for pin in &input.pins {
            assert!(ids.insert(pin.component_id));
        }
    }
    assert!(
        !checks::erc(state)
            .iter()
            .any(|f| f.rule_id == "ERC_SHEET_INTERFACE")
    );
    let proposal = eco::propose(state, engine.revision());
    assert!(
        proposal.rows.iter().all(|r| r.valid),
        "{:?}",
        proposal
            .rows
            .iter()
            .filter_map(|r| r.reason.as_ref())
            .collect::<Vec<_>>()
    );
    run(
        &mut engine,
        Command::ApplyEco {
            enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
            proposal,
        },
    );
    let board = engine.snapshot().pcb.clone();
    assert_eq!(board.components.len(), original.pcb.components.len() + 8);
    assert_eq!(board.tracks, original.pcb.tracks);
    assert!(
        original
            .pcb
            .components
            .iter()
            .all(|c| board.components.contains(c))
    );
    run(
        &mut engine,
        Command::SetComponentValues {
            component_ids: vec![source],
            value: "Shared gate".into(),
        },
    );
    let temp = tempfile::tempdir().unwrap();
    let manifest = temp.path().join("power_io.edaproj");
    save_all(&manifest, engine.snapshot()).unwrap();
    let reopened = Engine::new(load_project(&manifest).unwrap());
    let state = reopened.snapshot();
    assert_eq!(state.pcb, board);
    assert_eq!(connectivity::compile(state), nets);
    assert!(eco::propose(state, reopened.revision()).rows.is_empty());
    let bom = eda_engine::assembly::bill_of_materials(state);
    let gates = bom.iter().find(|r| r.value == "Shared gate").unwrap();
    assert_eq!(
        gates.designators,
        ["U2", "U2_Zone1", "U2_Zone2", "U2_Zone3", "U2_Zone4"]
    );
    assert_eq!(
        eda_engine::assembly::placements(state)
            .iter()
            .filter(|p| p.value == "Shared gate")
            .count(),
        5
    );
}

#[test]
fn channel_undo_and_navigator_follow_physical_identity() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let root = original
        .schematic
        .sheets
        .iter()
        .find(|s| s.file.is_none())
        .unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    let mut e = Engine::new(original.clone());
    let added = run(
        &mut e,
        Command::PlaceSheetInstance {
            parent,
            child,
            name: "Zone1".into(),
            position: mm(60, 150),
        },
    );
    let instance = added.changed_object_ids[0];
    let nets = connectivity::compile(e.snapshot());
    let input = nets.iter().find(|n| n.names == ["IO_IN_Zone1"]).unwrap();
    let view = eda_engine::channels::display_channel(e.snapshot(), instance).unwrap();
    assert!(view.labels.iter().any(|l| l.name == "IO_IN_Zone1"));
    for pin in &input.pins {
        let (part, channel, name) =
            eda_engine::channels::locate(&e.snapshot().schematic, pin.component_id).unwrap();
        assert_eq!(channel, Some(instance));
        assert!(
            view.components
                .iter()
                .any(|c| c.id == part.id && c.designator == name)
        );
    }
    let nested = run(
        &mut e,
        Command::AddChildSheet {
            parent: child,
            name: "Nested".into(),
            position: mm(12, 13),
        },
    );
    assert_eq!(
        eda_engine::channels::views(&e.snapshot().schematic, nested.changed_object_ids[0]).len(),
        2
    );
    run(
        &mut e,
        Command::Undo {
            transaction_id: nested.transaction_id.unwrap(),
        },
    );
    let transaction_id = added.transaction_id.unwrap();
    run(&mut e, Command::Undo { transaction_id });
    assert_eq!(
        connectivity::compile(e.snapshot()),
        connectivity::compile(&original)
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    run(&mut e, Command::Redo { transaction_id });
    assert_eq!(connectivity::compile(e.snapshot()), nets);
}

#[test]
fn rotating_a_port_preserves_hotspot_and_pin_map_on_disk() {
    use eda_model::schematic::PortFacing::*;
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let s = load_project(&path).unwrap();
    let net = connectivity::compile(&s);
    let t = s
        .schematic
        .sheets
        .iter()
        .flat_map(|s| &s.ports)
        .next()
        .unwrap()
        .clone();
    let mut e = Engine::new(s);
    let temp = tempfile::tempdir().unwrap();
    let dst = temp.path().join("power_io.edaproj");
    for facing in [Left, Right, Up, Down, Auto] {
        run(
            &mut e,
            Command::EditSheetTerminal {
                terminal: t.id,
                name: t.name.clone(),
                io: t.io,
                facing: Some(facing),
            },
        );
        save_all(&dst, e.snapshot()).unwrap();
        let new = load_project(&dst).unwrap();
        let port = new
            .schematic
            .sheets
            .iter()
            .flat_map(|s| &s.ports)
            .find(|p| p.id == t.id)
            .unwrap();
        assert_eq!((port.facing, port.position), (facing, t.position));
        assert_eq!(connectivity::compile(&new), net);
    }
}

#[path = "support/controller.rs"]
mod controller;
#[test]
fn two_banks_four_drivers_revive_the_same_eight_channels() {
    let s = controller::build();
    assert_eq!(checks::erc(&s), []);
    let driver = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap();
    let source = driver.id;
    let views = eda_engine::channels::views(&s.schematic, driver.sheet_id);
    assert_eq!(views.len(), 8);
    let nets = connectivity::compile(&s);
    for name in ["D0", "D1", "D2", "D3", "MOSI", "MISO", "SCLK", "CS"] {
        assert!(
            nets.iter().any(|n| n.names == [name] && n.pins.len() == 2),
            "{name}"
        );
    }
    let mut ids = std::collections::HashSet::new();
    for (view, _) in &views {
        let drawing = eda_engine::channels::display_channel(&s, *view).unwrap();
        let part = drawing.components.iter().find(|c| c.id == source).unwrap();
        let id = if part.designator == "U2" {
            source
        } else {
            eda_engine::channels::scoped(*view, source)
        };
        assert!(ids.insert(id));
        assert_eq!(
            eda_engine::channels::locate(&s.schematic, id).unwrap().2,
            part.designator
        );
        assert!(
            nets.iter()
                .any(|n| n.pins.iter().any(|p| p.component_id == id))
        );
    }
    for rail in ["+5V", "GND"] {
        assert!(nets.iter().any(|net| {
            net.names == [rail]
                && net
                    .pins
                    .iter()
                    .filter(|p| ids.contains(&p.component_id))
                    .count()
                    == 8
        }));
    }
    let port = &s
        .schematic
        .sheets
        .iter()
        .find(|p| p.id == driver.sheet_id)
        .unwrap()
        .ports[0];
    let target = s
        .schematic
        .instances(driver.sheet_id)
        .next()
        .unwrap()
        .entries[0]
        .id;
    let mut e = Engine::new(s.clone());
    run(
        &mut e,
        Command::EditSheetTerminal {
            terminal: port.id,
            name: "NewPort".into(),
            facing: None,
            io: port.io,
        },
    );
    let result = run(
        &mut e,
        Command::SynchronizeChannelEntries {
            source: port.id,
            target,
        },
    );
    assert_eq!(result.changed_object_ids.len(), 4);
    assert!(
        !checks::erc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_SHEET_INTERFACE")
    );
    let mut e = Engine::new(s.clone());
    let proposal = eco::propose(&s, e.revision());
    assert!(
        proposal.rows.iter().all(|r| r.valid),
        "{:?}",
        proposal
            .rows
            .iter()
            .filter_map(|r| r.reason.as_ref())
            .collect::<Vec<_>>()
    );
    run(
        &mut e,
        Command::ApplyEco {
            enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
            proposal,
        },
    );
    // Revise both reused interfaces after their footprint links exist.
    let trunks: Vec<_> = s
        .schematic
        .sheets
        .iter()
        .flat_map(|p| &p.buses)
        .filter(|b| !b.entry)
        .map(|b| b.id)
        .collect();
    assert_eq!(trunks.len(), 2);
    for id in trunks {
        run(
            &mut e,
            Command::RepositionSchematicSelection {
                object_ids: vec![id],
                keep_connections: true,
                transform: eda_engine::schematic_selection::Transform {
                    anchor: eda_model::Point::default(),
                    destination: eda_model::Point::new(1_000_000, 1_000_000),
                    rotation: 0,
                },
            },
        );
        assert_eq!(checks::erc(e.snapshot()), []);
        assert_eq!(connectivity::compile(e.snapshot()), nets);
    }
    run(
        &mut e,
        Command::SetComponentValues {
            component_ids: vec![source],
            value: "Revised driver".into(),
        },
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("controller.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = Engine::new(load_project(&path).unwrap());
    let state = reopened.snapshot();
    assert_eq!(connectivity::compile(state), nets);
    assert_eq!(state.pcb.tracks, s.pcb.tracks);
    assert_eq!(
        eda_engine::assembly::bill_of_materials(state)
            .iter()
            .find(|r| r.value == "Revised driver")
            .unwrap()
            .designators
            .len(),
        8
    );
    assert!(eco::propose(state, reopened.revision()).rows.is_empty());
}

#[test]
fn rename_child_keeps_wiring_dirty_edits_and_history() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("power.edaproj");
    let mut e = Engine::new(
        load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap(),
    );
    let parent = e.snapshot().schematic.sheets[0].id;
    run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "IO".into(),
            position: mm(30, 126),
        },
    );
    let id = e
        .snapshot()
        .schematic
        .sheets
        .last()
        .unwrap()
        .file
        .unwrap()
        .0;
    save_all(&path, e.snapshot()).unwrap();
    e.mark_saved(&e.related_documents(&[id]));
    let original = e.saved_snapshot().clone();
    let tx = run(
        &mut e,
        Command::PlaceNetLabel {
            sheet_id: parent,
            name: "LOCAL".into(),
            position: mm(20, 20),
        },
    )
    .transaction_id
    .unwrap();
    let dirty = e.dirty_documents().clone();
    let rev = e.revision();
    std::fs::write(temp.path().join("taken.edasch"), "keep").unwrap();
    for name in ["../unsafe", "CON", "power_io", "taken", ""] {
        assert!(e.rename_document(&path, id, name).is_err());
    }
    assert_eq!(e.revision(), rev);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("taken.edasch")).unwrap(),
        "keep"
    );
    e.rename_document(&path, id, "Interface").unwrap();
    assert_eq!(&dirty, e.dirty_documents());
    assert!(!temp.path().join("IO.edasch").exists());
    assert!(temp.path().join("Interface.edasch").is_file());
    let reopened = load_project(&path).unwrap();
    assert_eq!(reopened.schematic, original.schematic);
    assert_eq!(
        connectivity::compile(&reopened),
        connectivity::compile(&original)
    );
    run(&mut e, Command::Undo { transaction_id: tx });
    assert_eq!(
        eda_format::manifest::write_project(&e.snapshot().manifest).unwrap(),
        eda_format::manifest::write_project(&reopened.manifest).unwrap()
    );
    assert!(e.dirty_documents().is_empty());
    run(&mut e, Command::Redo { transaction_id: tx });
    assert_eq!(
        eda_format::manifest::write_project(&e.snapshot().manifest).unwrap(),
        eda_format::manifest::write_project(&reopened.manifest).unwrap()
    );
}
