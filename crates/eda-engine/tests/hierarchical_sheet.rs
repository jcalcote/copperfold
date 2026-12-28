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
        eda_format::cfb::read(&temp.path().join("IO.cfsch"))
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
    for channel in engine.snapshot().schematic.instances(child).skip(1) {
        let package = eda_engine::channels::scoped(channel.id, source);
        let part = board
            .components
            .iter()
            .find(|c| c.source_component_id == package)
            .unwrap();
        let pad = board
            .pads
            .iter()
            .find(|p| p.component_id == part.id && p.number == "2")
            .unwrap();
        let (id, instance, _) =
            eco::reference_target(engine.snapshot(), package, Some(pad.footprint_pad_id)).unwrap();
        assert_eq!((id, instance), (source, Some(channel.id)));
    }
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
    let mut conflict = e.snapshot().clone();
    let entry = &mut conflict
        .schematic
        .sheets
        .iter_mut()
        .flat_map(|page| &mut page.symbols)
        .find(|sym| sym.id == instance)
        .unwrap()
        .entries[0];
    entry.io = if entry.io == PortDirection::Input {
        PortDirection::Bidirectional
    } else {
        PortDirection::Input
    };
    let port = view.sheets[0]
        .ports
        .iter()
        .find(|p| p.name == entry.name)
        .unwrap();
    let findings = checks::erc(&conflict);
    let targets = findings
        .iter()
        .filter(|f| f.rule_id == "ERC_SHEET_INTERFACE")
        .flat_map(|f| &f.targets)
        .collect::<Vec<_>>();
    assert_eq!(targets.len(), 2);
    let target = targets.iter().find(|t| t.document_id == view.id).unwrap();
    assert_eq!(
        eda_engine::channels::locate_terminal(
            &conflict.schematic,
            target.sheet_id,
            target.object_id
        ),
        Some((port.id, instance))
    );
    assert_eq!(target.document_id, view.id);
    let locate = |t: &eda_model::rules::FindingTarget| {
        eda_engine::channels::locate_target(&conflict.schematic, t)
    };
    assert_eq!(locate(target), Some((port.id, Some(instance))));
    let mut wrong = (*target).clone();
    wrong.document_id = conflict.schematic.id;
    assert_eq!(locate(&wrong), None);
    let mut other = (*target).clone();
    for label in &view.labels {
        other.object_id = eda_engine::channels::scoped(instance, label.id);
        assert_eq!(locate(&other), Some((label.id, Some(instance))));
    }
    for pin in &input.pins {
        other.object_id = pin.component_id;
        other.pin_id = Some(pin.symbol_pin_id);
        assert_eq!(locate(&other).unwrap().1, Some(instance));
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
    std::fs::write(temp.path().join("taken.cfsch"), "keep").unwrap();
    for name in ["../unsafe", "CON", "power_io", "taken", ""] {
        assert!(e.rename_document(&path, id, name).is_err());
    }
    assert_eq!(e.revision(), rev);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("taken.cfsch")).unwrap(),
        "keep"
    );
    e.rename_document(&path, id, "Interface").unwrap();
    assert_eq!(&dirty, e.dirty_documents());
    assert!(!temp.path().join("IO.cfsch").exists());
    assert!(temp.path().join("Interface.cfsch").is_file());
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

#[test]
fn paired_population_group_edit_and_subtree_transfer() {
    use eda_engine::hierarchy::Edit;
    use eda_model::{Point, schematic::PortFacing};
    let mut e = Engine::new(eda_engine::fixture::empty_project("Hierarchy"));
    let root = e.snapshot().schematic.sheets[0].id;
    let mut add = |parent, name: &str, x| {
        run(
            &mut e,
            Command::AddChildSheet {
                parent,
                name: name.into(),
                position: mm(x, 40),
            },
        )
        .changed_object_ids[0]
    };
    let left = add(root, "Left", 25);
    let right = add(root, "Right", 90);
    let nested = add(left, "Grandchild", 60);
    let symbol = e.snapshot().schematic.instances(left).next().unwrap().id;
    let edit = |edit| Command::Hierarchy {
        edit: Box::new(edit),
    };
    let mut ids = vec![];
    for (i, name) in ["A", "B"].iter().enumerate() {
        ids.push(
            run(
                &mut e,
                Command::PlaceSheetTerminal {
                    owner: symbol,
                    name: name.to_string(),
                    io: PortDirection::Input,
                    facing: None,
                    position: mm(25, 42 + 4 * i as i32),
                },
            )
            .changed_object_ids[0],
        );
    }
    let existing = run(
        &mut e,
        edit(Edit::Port {
            off_sheet: false,
            owner: left,
            at: Point::new(900, 700),
            name: "Existing".into(),
            io: PortDirection::Output,
            facing: PortFacing::Down,
            length: Some(6_000_000),
        }),
    )
    .changed_object_ids[0];
    let populate = edit(Edit::Populate { symbol });
    let added = run(&mut e, populate.clone()).changed_object_ids;
    assert_eq!(added.len(), 2);
    assert!(e.execute(e.revision(), populate).is_err());
    let page = |s: &eda_model::ProjectState| {
        s.schematic
            .sheets
            .iter()
            .find(|p| p.id == left)
            .unwrap()
            .clone()
    };
    assert_eq!(page(e.snapshot()).ports[0].id, existing);
    assert_eq!(page(e.snapshot()).ports[0].length, Some(6_000_000));
    run(
        &mut e,
        edit(Edit::Entries {
            owner: symbol,
            ids: ids.clone(),
            offset: Point::default(),
            reverse: true,
            opposite: true,
            toggle: true,
        }),
    );
    assert_eq!(
        eda_engine::hierarchy::interface_findings(e.snapshot()).len(),
        5
    );
    let pairs = ids.into_iter().zip(added).collect();
    run(&mut e, edit(Edit::Pair { pairs }));
    assert_eq!(
        eda_engine::hierarchy::interface_findings(e.snapshot()).len(),
        1
    );
    let transfer = |target| Command::RefactorToSheet {
        source: root,
        target,
        position: mm(100, 100),
        objects: vec![symbol],
    };
    let rev = e.revision();
    assert!(e.execute(rev, transfer(nested)).is_err());
    assert_eq!(e.revision(), rev);
    run(&mut e, transfer(right));
    assert!(
        e.snapshot()
            .schematic
            .sheets
            .iter()
            .find(|p| p.id == right)
            .unwrap()
            .symbols
            .iter()
            .any(|s| s.id == symbol)
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Test.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let saved = load_project(&path).unwrap();
    assert_eq!(page(&saved), page(e.snapshot()));
    let transaction_id = e.undo_tip().unwrap();
    run(&mut e, Command::Undo { transaction_id });
    assert_eq!(e.snapshot().schematic.sheets[0].symbols[0].id, symbol);
}

#[test]
fn reparent_routed_child_without_touching_board_or_descendant_file() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let mut e = Engine::new(original.clone());
    let top = &original.schematic.sheets[0];
    let old = &top.symbols[0];
    let target = run(
        &mut e,
        Command::AddChildSheet {
            parent: top.id,
            name: "Middle".into(),
            position: mm(170, 85),
        },
    )
    .changed_object_ids[0];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    e.mark_saved(&e.dirty_documents().iter().copied().collect::<Vec<_>>());
    let pcb = dir.path().join("power_io.edapcb");
    let bytes = std::fs::read(&pcb).unwrap();
    let tx = run(
        &mut e,
        Command::RefactorToSheet {
            source: top.id,
            target,
            objects: vec![old.id],
            position: mm(85, 85),
        },
    );
    let group = e.related_documents(&[original.schematic.id]);
    assert_eq!(group.len(), 2);
    assert_eq!(tx.changed_document_ids.len(), 2);
    save_documents(&path, e.snapshot(), Some(&group)).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(std::fs::read(pcb).unwrap(), bytes);
    assert_eq!(
        original.schematic.sheets[1],
        reopened
            .schematic
            .sheets
            .iter()
            .find(|p| p.id == old.child)
            .unwrap()
            .clone()
    );
    assert!(
        checks::erc(&reopened).is_empty(),
        "{:?}",
        checks::erc(&reopened)
    );
    assert!(eco::propose(&reopened, e.revision()).rows.is_empty());
}

#[test]
fn unicode_terminal_names_match_the_native_validator() {
    let mut e = Engine::new(eda_engine::fixture::empty_project("Unicode"));
    let parent = e.snapshot().schematic.sheets[0].id;
    let child = run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "IO".into(),
            position: mm(20, 20),
        },
    )
    .changed_object_ids[0];
    let symbol = e.snapshot().schematic.instances(child).next().unwrap().id;
    let terminal = |owner, name: &str, y| Command::PlaceSheetTerminal {
        owner,
        position: mm(20, y),
        name: name.into(),
        io: PortDirection::Input,
        facing: None,
    };
    let first = run(&mut e, terminal(child, "Ä", 20)).changed_object_ids[0];
    let entry = run(&mut e, terminal(symbol, "ä", 21)).changed_object_ids[0];
    assert!(eda_engine::hierarchy::interface_findings(e.snapshot()).is_empty());
    assert!(
        connectivity::compile(e.snapshot())
            .iter()
            .any(|n| n.drawing_ids.contains(&first) && n.drawing_ids.contains(&entry))
    );
    let other = run(&mut e, terminal(child, "Other", 40)).changed_object_ids[0];
    let rename = |name: &str| Command::EditSheetTerminal {
        terminal: other,
        name: name.into(),
        io: PortDirection::Output,
        facing: None,
    };
    let before = e.snapshot().clone();
    let rev = e.revision();
    for cmd in [
        terminal(child, "ä", 30),
        terminal(symbol, "Ä", 24),
        rename("ä"),
        rename(" "),
        Command::SynchronizeSheetTerminals {
            source: entry,
            target: other,
        },
    ] {
        assert!(e.execute(rev, cmd).is_err());
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot(), &before);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Unicode.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    assert_eq!(load_project(&path).unwrap().schematic, before.schematic);
}

#[test]
fn nested_entries_do_not_short_flat_siblings() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let root = original.schematic.sheets[0].id;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    save_all(&path, &original).unwrap();
    let mut e = Engine::new(original);
    let other = e
        .add_document(
            &path,
            eda_model::DocumentKind::Schematic,
            Some("Other"),
            None,
        )
        .unwrap();
    e.resolve_pending(&path, &[other.id], &[], &Default::default())
        .unwrap();
    let mut child = |parent, name: &str, y| {
        run(
            &mut e,
            Command::AddChildSheet {
                parent,
                name: name.into(),
                position: mm(30, y),
            },
        )
        .changed_object_ids[0]
    };
    let mid = child(root, "MID", 125);
    let leaf = child(mid, "LEAF", 30);
    let sym = e.snapshot().schematic.instances(leaf).next().unwrap().id;
    let coord = |x: i64, y: i64| Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Native,
    };
    let port = |owner, name: &str, position| Command::PlaceSheetTerminal {
        owner,
        position,
        name: name.into(),
        io: PortDirection::Input,
        facing: None,
    };
    run(&mut e, port(root, "IO_IN", coord(31102362, 49212598)));
    run(&mut e, port(root, "IO_OUT", coord(47244094, 49212598)));
    run(&mut e, port(leaf, "IO_OUT", mm(10, 10)));
    let entry = run(&mut e, port(sym, "IO_OUT", mm(30, 32))).changed_object_ids[0];
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    assert!(
        connectivity::compile(e.snapshot())
            .iter()
            .any(|n| n.drawing_ids.contains(&entry) && n.names.is_empty())
    );
    let at = e
        .snapshot()
        .schematic
        .instances(leaf)
        .next()
        .unwrap()
        .entries[0]
        .position;
    let added = run(&mut e, port(mid, "IO_IN", coord(at.x, at.y))).changed_object_ids[0];
    assert!(
        connectivity::compile(e.snapshot())
            .iter()
            .any(|n| n.drawing_ids.contains(&entry)
                && n.drawing_ids.contains(&added)
                && n.names == ["IO_IN"]
                && !n.pins.is_empty())
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    assert!(!checks::erc(e.snapshot()).iter().any(|f| matches!(
        f.rule_id.as_str(),
        "ERC_MULTIPLE_ROOTS" | "ERC_MULTIPLE_NET_NAMES"
    )));
}

#[test]
fn wire_entry_nested_named_occupied_and_unnamed() {
    let mut e = Engine::new(eda_engine::fixture::empty_project("Test"));
    let root = e.snapshot().schematic.sheets[0].id;
    let add = |parent, name: &str| Command::AddChildSheet {
        parent,
        name: name.into(),
        position: mm(60, 40),
    };
    let mid = run(&mut e, add(root, "MID")).changed_object_ids[0];
    let leaf = run(&mut e, add(mid, "LEAF")).changed_object_ids[0];
    run(
        &mut e,
        Command::PlaceSheetTerminal {
            owner: leaf,
            position: mm(30, 20),
            name: "SIGNAL".into(),
            io: PortDirection::Input,
            facing: None,
        },
    );
    run(
        &mut e,
        Command::PlaceNetLabel {
            sheet_id: mid,
            name: "SIGNAL".into(),
            position: mm(20, 42),
        },
    );
    let wire = |x, y| Command::PlaceInterfaceWire {
        sheet_id: mid,
        vertices: vec![mm(x, y), mm(60, y)],
        split: true,
    };
    let before = e.snapshot().schematic.clone();
    let changes = run(&mut e, wire(20, 42));
    assert_eq!(changes.changed_document_ids.len(), 1);
    let sheet = &e.snapshot().schematic.sheets;
    assert!(sheet[0].symbols[0].entries.is_empty());
    let t = &sheet[1].symbols[0].entries[0];
    assert_eq!(t.name, "SIGNAL");
    assert_eq!(t.io, PortDirection::Input);
    assert_eq!(t.position, mm(60, 42).to_native().unwrap());
    let transaction_id = e.undo_tip().unwrap();
    run(&mut e, Command::Undo { transaction_id });
    assert_eq!(e.snapshot().schematic.wires, before.wires);
    assert_eq!(
        e.snapshot().schematic.sheets[1].symbols,
        before.sheets[1].symbols
    );
    run(&mut e, Command::Redo { transaction_id });
    run(&mut e, wire(10, 42));
    assert_eq!(e.snapshot().schematic.sheets[1].symbols[0].entries.len(), 1);
    run(&mut e, wire(20, 43));
    assert_eq!(
        e.snapshot().schematic.sheets[1].symbols[0].entries[1].name,
        "Net1"
    );
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("Test.edaproj");
    save_all(&manifest, e.snapshot()).unwrap();
    let reopened = load_project(&manifest).unwrap();
    for sheet in &e.snapshot().schematic.sheets {
        assert!(reopened.schematic.sheets.contains(sheet));
    }
    run(
        &mut e,
        Command::PlaceNetLabel {
            sheet_id: mid,
            name: "SIGNAL".into(),
            position: mm(10, 41),
        },
    );
    let before = e.snapshot().schematic.clone();
    assert!(e.execute(e.revision(), wire(10, 41)).is_err());
    assert_eq!(e.snapshot().schematic, before);
    run(
        &mut e,
        Command::PlaceNetLabel {
            sheet_id: mid,
            name: "SECOND".into(),
            position: mm(20, 41),
        },
    );
    let before = e.snapshot().schematic.clone();
    assert!(
        e.execute(e.revision(), wire(10, 41))
            .unwrap_err()
            .to_string()
            .contains("unambiguous")
    );
    assert_eq!(e.snapshot().schematic, before);
    run(&mut e, add(mid, "OTHER"));
    let before = e.snapshot().schematic.clone();
    assert!(e.execute(e.revision(), wire(10, 41)).is_err());
    assert_eq!(e.snapshot().schematic, before);
}

#[test]
fn entry_drag_expands_top_and_left_but_never_detaches_another_entry() {
    use eda_engine::hierarchy::Edit;
    use eda_model::Point;
    for top in [true, false] {
        let mut e = Engine::new(eda_engine::fixture::empty_project("Expand"));
        let parent = e.snapshot().schematic.sheets[0].id;
        run(
            &mut e,
            Command::AddChildSheet {
                parent,
                name: "Child".into(),
                position: mm(40, 40),
            },
        );
        let owner = e.snapshot().schematic.sheets[0].symbols[0].id;
        let axis = |along, across| {
            if top {
                mm(across, along)
            } else {
                mm(along, across)
            }
        };
        let place = |name: &str, position| Command::PlaceSheetTerminal {
            owner,
            position,
            name: name.into(),
            io: PortDirection::Input,
            facing: None,
        };
        let id = run(&mut e, place("A", axis(42, 40))).changed_object_ids[0];
        let drag = Command::Hierarchy {
            edit: Box::new(Edit::Entries {
                owner,
                ids: vec![id],
                offset: if top {
                    Point::new(0, -2_000_000)
                } else {
                    Point::new(-2_000_000, 0)
                },
                reverse: false,
                opposite: false,
                toggle: false,
            }),
        };
        let original = e.snapshot().schematic.sheets[0].symbols[0].clone();
        run(&mut e, drag.clone());
        let grown = &e.snapshot().schematic.sheets[0].symbols[0];
        assert_eq!(grown.position, grown.entries[0].position);
        assert!(grown.position.x < original.position.x || grown.position.y < original.position.y);
        let transaction_id = e.undo_tip().unwrap();
        run(&mut e, Command::Undo { transaction_id });
        run(&mut e, place("BLOCK", axis(40, 42)));
        let before = e.snapshot().schematic.clone();
        assert!(e.execute(e.revision(), drag).is_err());
        assert_eq!(before, e.snapshot().schematic);
    }
}

#[test]
fn channel_name_collisions_are_safe_on_creation_and_rename() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let mut state = load_project(&path).unwrap();
    let root = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    let insert = |name: &str| Command::PlaceSheetInstance {
        parent,
        child,
        name: name.into(),
        position: mm(60, 150),
    };
    let taken = state
        .schematic
        .components
        .iter_mut()
        .find(|c| c.sheet_id == parent)
        .unwrap();
    taken.designator = "u2_io2".into();
    let mut e = Engine::new(state.clone());
    let previous = e.revision();
    let error = e.execute(previous, insert("IO2")).unwrap_err();
    assert!(
        error.to_string().contains("Duplicate physical designator"),
        "{error}"
    );
    assert_eq!(e.revision(), previous);
    run(&mut e, insert("Spare"));
    let symbol = e
        .snapshot()
        .schematic
        .instances(child)
        .find(|s| s.channel.is_some())
        .unwrap();
    let rename = Command::Hierarchy {
        edit: Box::new(eda_engine::hierarchy::Edit::Symbol {
            symbol: symbol.id,
            designator: "IO2".into(),
            at: symbol.position,
            size: symbol.dimensions(),
        }),
    };
    let previous = e.revision();
    assert!(
        e.execute(previous, rename)
            .unwrap_err()
            .to_string()
            .contains("Duplicate physical designator")
    );
    assert_eq!(e.revision(), previous);

    let mut state = load_project(&path).unwrap();
    for l in &mut state.schematic.labels {
        if l.sheet_id == parent && l.name == "IO_IN" {
            l.name = "IO_IN_IO2".into();
        }
    }
    let mut e = Engine::new(state);
    run(&mut e, insert("IO2"));
    let nets = connectivity::compile(e.snapshot());
    let matches: Vec<_> = nets.iter().filter(|n| n.names == ["IO_IN_IO2"]).collect();
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().all(|n| !n.pins.is_empty()));
    assert!(
        eco::propose(e.snapshot(), e.revision())
            .rows
            .iter()
            .any(|row| !row.valid
                && row
                    .reason
                    .as_ref()
                    .is_some_and(|r| r.contains("Separate schematic nets")))
    );
}

#[test]
fn channel_sync_individual_and_all_preserve_contacts_and_history() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let state = load_project(&path).unwrap();
    let root = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    let mut e = Engine::new(state.clone());
    let insert = |parent, name: &str| Command::PlaceSheetInstance {
        parent,
        child,
        name: name.into(),
        position: mm(60, 150),
    };
    let second = run(&mut e, insert(parent, "IO2")).changed_object_ids[0];
    let last = e.undo_tip();
    let rev = e.revision();
    for invalid in [
        insert(parent, "iO2"),
        insert(child, "Self"),
        Command::DeleteSchematicSelection {
            object_ids: vec![second],
        },
    ] {
        assert!(e.execute(rev, invalid).is_err());
    }
    for (source, target, id) in [
        (parent, child, second),
        (
            parent,
            child,
            state
                .schematic
                .components
                .iter()
                .find(|c| c.sheet_id == parent)
                .unwrap()
                .id,
        ),
        (
            child,
            parent,
            state
                .schematic
                .components
                .iter()
                .find(|c| c.sheet_id == child)
                .unwrap()
                .id,
        ),
    ] {
        assert!(
            e.execute(
                rev,
                Command::RefactorToSheet {
                    source,
                    target,
                    objects: vec![id],
                    position: mm(100, 100)
                }
            )
            .is_err()
        );
    }
    assert_eq!((e.revision(), e.undo_tip()), (rev, last));
    let page = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.id == child)
        .unwrap();
    let port = &page.ports[0];
    let entries: Vec<_> = e
        .snapshot()
        .schematic
        .instances(child)
        .map(|s| {
            s.entries
                .iter()
                .find(|t| t.named(&port.name))
                .unwrap()
                .clone()
        })
        .collect();
    let io = if port.io == PortDirection::Input {
        PortDirection::Output
    } else {
        PortDirection::Input
    };
    let edit = |name: String| Command::EditSheetTerminal {
        terminal: port.id,
        name,
        io,
        facing: None,
    };
    let findings = |e: &Engine| eda_engine::hierarchy::interface_findings(e.snapshot()).len();
    run(&mut e, edit(port.name.clone()));
    assert_eq!(findings(&e), 4);
    for (entry, count) in [(&entries[1], 2), (&entries[0], 0)] {
        run(
            &mut e,
            Command::SynchronizeSheetTerminals {
                source: port.id,
                target: entry.id,
            },
        );
        assert_eq!(findings(&e), count);
    }
    run(&mut e, edit("SharedPort".into()));
    run(
        &mut e,
        Command::SynchronizeChannelEntries {
            source: port.id,
            target: entries[1].id,
        },
    );
    assert_eq!(findings(&e), 0);
    for (sym, before) in e.snapshot().schematic.instances(child).zip(entries) {
        assert!(
            sym.entries.iter().any(|t| t.id == before.id
                && t.name == "SharedPort"
                && t.position == before.position)
        );
    }
    let added = run(
        &mut e,
        Command::PlaceSheetTerminal {
            owner: child,
            position: mm(80, 130),
            io,
            name: "Extra".into(),
            facing: None,
        },
    )
    .changed_object_ids[0];
    assert_eq!(findings(&e), 2);
    run(
        &mut e,
        Command::DeleteSchematicSelection {
            object_ids: vec![added],
        },
    );
    assert_eq!(findings(&e), 0);
    assert_eq!(e.snapshot().schematic.wires, state.schematic.wires);
}

#[test]
fn partial_save_cannot_publish_duplicate_channel_references() {
    use eda_engine::{assembly, export};
    use eda_model::outputs::Generator;
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let state = load_project(&src).unwrap();
    let root = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let mut e = Engine::new(state.clone());
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("power_io.edaproj");
    save_all(&manifest, &state).unwrap();
    run(
        &mut e,
        Command::PlaceSheetInstance {
            parent: root.id,
            child: root.symbols[0].child,
            name: "IO2".into(),
            position: mm(60, 150),
        },
    );
    let rename = |old: &str, new: &str| Command::SetComponent {
        component_id: state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == old)
            .unwrap()
            .id,
        designator: Some(new.into()),
        value: None,
        footprint_id: None,
    };
    run(&mut e, rename("U2", "U4"));
    run(&mut e, rename("J1", "U2_IO2"));
    assert!(assembly::review(e.snapshot(), Generator::Bom).is_ok());
    save_documents(&manifest, e.snapshot(), Some(&[state.schematic.id])).unwrap();
    let mut reopened = Engine::new(load_project(&manifest).unwrap());
    let dir = dir.path().join("reports");
    let report = export::DirectReport {
        generator: Generator::Bom,
        report: Default::default(),
        flags: vec![],
        variant: None,
    };
    for g in [
        Generator::Bom,
        Generator::Consolidated,
        Generator::PickPlace,
    ] {
        let error = assembly::review(reopened.snapshot(), g).unwrap_err();
        assert!(
            error.contains("Duplicate physical designator U2_IO2"),
            "{error}"
        );
    }
    let error = report
        .generate(reopened.snapshot(), reopened.revision(), &dir)
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .contains("Duplicate physical designator U2_IO2"),
        "{error}"
    );
    assert!(!dir.exists());
    run(&mut reopened, rename("U2", "U4"));
    report
        .generate(reopened.snapshot(), reopened.revision(), &dir)
        .unwrap();
}

#[test]
fn moving_sheet_symbol_with_selected_entries_translates_once() {
    use eda_engine::schematic_selection::Transform;
    use eda_model::Point;
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let original = load_project(&src).unwrap();
    let mut e = Engine::new(original.clone());
    let sym = &original.schematic.sheets[0].symbols[0];
    let child = original
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == sym.child)
        .unwrap();
    assert!(sym.entries.len() >= 2);
    let ids: Vec<_> = std::iter::once(sym.id)
        .chain(sym.entries.iter().map(|t| t.id))
        .collect();
    let move_by = |object_ids, rotation, dx| Command::RepositionSchematicSelection {
        object_ids,
        transform: Transform {
            anchor: Point::default(),
            destination: Point::new(dx, 0),
            rotation,
        },
        keep_connections: true,
    };
    let rev = e.revision();
    for cmd in [
        move_by(ids.clone(), 90, 0),
        move_by(vec![sym.id, child.ports[0].id], 0, 1),
        move_by(vec![sym.id, Id::new_v4()], 0, 1),
    ] {
        assert!(e.execute(rev, cmd).is_err());
        assert_eq!(e.snapshot(), &original);
    }
    let delta = 200_003;
    let result = run(&mut e, move_by(ids.clone(), 0, delta));
    let moved = &e.snapshot().schematic.sheets[0].symbols[0];
    for (entry, old) in moved.entries.iter().zip(&sym.entries) {
        assert_eq!(
            entry.position,
            Point::new(old.position.x + delta, old.position.y)
        );
        assert_eq!(
            result
                .changed_object_ids
                .iter()
                .filter(|id| **id == entry.id)
                .count(),
            1
        );
    }
    assert_eq!(
        e.snapshot().schematic.sheets[1..],
        original.schematic.sheets[1..]
    );
    assert_eq!(e.snapshot().schematic.bindings, original.schematic.bindings);
    run(&mut e, move_by(ids.into_iter().rev().collect(), 0, -delta));
    let mut restored = e.snapshot().schematic.clone();
    restored.revision = original.schematic.revision;
    assert_eq!(restored, original.schematic);
}

#[test]
fn nested_batch_preflights_every_sibling_and_preserves_all_connections() {
    let state = controller::build();
    let leaf = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "IO")
        .unwrap();
    let port = leaf.ports.iter().find(|t| t.named("IO_OUT")).unwrap();
    let entries: Vec<_> = state
        .schematic
        .instances(leaf.id)
        .map(|s| s.entries.iter().find(|e| e.named(&port.name)).unwrap().id)
        .collect();
    let bank = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "Bank")
        .unwrap();
    let unrelated = state.schematic.instances(bank.id).next().unwrap().entries[0].id;
    let batch = |target| Command::SynchronizeChannelEntries {
        source: port.id,
        target,
    };
    let edit = |terminal, name: &str, io| Command::EditSheetTerminal {
        terminal,
        name: name.into(),
        io,
        facing: None,
    };
    let mut e = Engine::new(state.clone());
    let stale = e.revision();
    run(&mut e, edit(port.id, "TEST_OUT", port.io));
    let before = e.snapshot().clone();
    for (rev, target) in [(stale, entries[0]), (e.revision(), unrelated)] {
        assert!(e.execute(rev, batch(target)).is_err());
        assert_eq!(*e.snapshot(), before);
    }
    for id in [
        entries[3],
        bank.symbols[3]
            .entries
            .iter()
            .find(|t| t.named("IO_IN"))
            .unwrap()
            .id,
    ] {
        let result = run(&mut e, edit(id, "TEST_OUT", port.io));
        let previous = e.snapshot().clone();
        let tip = e.undo_tip();
        let rev = e.revision();
        let err = e.execute(rev, batch(entries[0])).unwrap_err().to_string();
        assert!(
            err.contains("Zone4") && err.contains("individually"),
            "{err}"
        );
        assert_eq!((e.revision(), e.undo_tip()), (rev, tip));
        assert_eq!(*e.snapshot(), previous);
        run(
            &mut e,
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        );
    }
    let connections = |s: &eda_model::ProjectState| {
        connectivity::compile(s)
            .into_iter()
            .map(|n| n.pins)
            .collect::<Vec<_>>()
    };
    for io in [port.io, PortDirection::Output] {
        if io != port.io {
            run(&mut e, edit(port.id, "TEST_OUT", io));
        }
        let result = run(&mut e, batch(entries[1]));
        assert_eq!(result.changed_object_ids, entries);
        let transaction_id = result.transaction_id.unwrap();
        run(&mut e, Command::Undo { transaction_id });
        assert!(!eda_engine::hierarchy::interface_findings(e.snapshot()).is_empty());
        run(&mut e, Command::Redo { transaction_id });
        assert_eq!(checks::erc(e.snapshot()), []);
        assert_eq!(e.snapshot().schematic.wires, state.schematic.wires);
        assert_eq!(connections(e.snapshot()), connections(&state));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("controller.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(checks::erc(&reopened), []);
    assert_eq!(connections(&reopened), connections(&state));
}

#[test]
fn nested_channel_budget_counts_additional_sheets_only() {
    let mut e = Engine::new(eda_engine::fixture::empty_project("Budget"));
    let root = e.snapshot().schematic.sheets[0].id;
    let mut add = |parent, name: &str| {
        run(
            &mut e,
            Command::AddChildSheet {
                parent,
                name: name.into(),
                position: mm(20, 20),
            },
        )
        .changed_object_ids[0]
    };
    let bank = add(root, "Bank");
    let leaf = add(bank, "Leaf");
    let mut state = e.snapshot().clone();
    // Six banks with 682 leaves each. Two originals and 4096 additional sheets.
    for (id, count) in [(root, 6), (bank, 682)] {
        let page = state
            .schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap();
        for i in 1..count {
            page.symbols.push(eda_model::schematic::SheetSymbol {
                id: Id::new_v4(),
                channel: Some(format!("{}_{i}", page.name)),
                ..page.symbols[0].clone()
            });
        }
    }
    eda_format::project_io::validate_project(&state).unwrap();
    assert_eq!(
        eda_engine::channels::views(&state.schematic, leaf).len(),
        4092
    );
    let mut e = Engine::new(state.clone());
    let rev = e.revision();
    let error = e
        .execute(
            rev,
            Command::PlaceSheetInstance {
                parent: bank,
                child: leaf,
                name: "More".into(),
                position: mm(80, 80),
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("4096"), "{error}");
    assert_eq!(e.revision(), rev);
    assert_eq!(e.undo_tip(), None);
    assert_eq!(*e.snapshot(), state);
    let page = state
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == bank)
        .unwrap();
    page.symbols.push(eda_model::schematic::SheetSymbol {
        id: Id::new_v4(),
        channel: Some("More".into()),
        ..page.symbols[0].clone()
    });
    assert!(
        eda_format::project_io::validate_project(&state)
            .unwrap_err()
            .to_string()
            .contains("Too many repeated sheets")
    );
}

#[test]
fn nested_generated_reference_cannot_be_shadowed_by_a_sibling() {
    let state = controller::build();
    let leaf = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "IO")
        .unwrap();
    let bank = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "Bank")
        .unwrap();
    let mut engine = Engine::new(state.clone());
    let rev = engine.revision();
    let error = engine
        .execute(
            rev,
            Command::PlaceSheetInstance {
                parent: bank.id,
                child: leaf.id,
                name: "bankb_zone4".into(),
                position: mm(220, 80),
            },
        )
        .unwrap_err();
    assert!(
        error.to_string().contains("Duplicate physical designator"),
        "{error}"
    );
    assert_eq!(engine.revision(), rev);
    assert_eq!(engine.undo_tip(), None);
    assert_eq!(engine.snapshot(), &state);
}

#[test]
fn nested_empty_channels_reject_new_aliases_and_allow_legacy_repair() {
    let state = controller::build();
    let bank = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "Bank")
        .unwrap()
        .id;
    let mut e = Engine::new(state);
    let child = run(
        &mut e,
        Command::AddChildSheet {
            parent: bank,
            name: "Probe".into(),
            position: mm(50, 65),
        },
    )
    .changed_object_ids[0];
    let place = |name: &str| Command::PlaceSheetInstance {
        parent: bank,
        child,
        name: name.into(),
        position: mm(50, 85),
    };
    let rev = e.revision();
    let tip = e.undo_tip();
    let before = e.snapshot().clone();
    for name in ["BankB_Probe", "bankb_probe"] {
        let err = e.execute(rev, place(name)).unwrap_err();
        assert!(
            err.to_string().contains("Duplicate physical channel"),
            "{err}"
        );
        assert_eq!((e.revision(), e.undo_tip()), (rev, tip));
        assert_eq!(e.snapshot(), &before);
    }
    let symbol = run(&mut e, place("Spare")).changed_object_ids[0];
    let mut legacy = e.snapshot().clone();
    let sym = legacy
        .schematic
        .sheets
        .iter_mut()
        .flat_map(|p| &mut p.symbols)
        .find(|s| s.id == symbol)
        .unwrap();
    sym.channel = Some("BankB_Probe".into());
    let rename = |name: &str| Command::Hierarchy {
        edit: Box::new(eda_engine::hierarchy::Edit::Symbol {
            symbol,
            designator: name.into(),
            at: sym.position,
            size: sym.dimensions(),
        }),
    };
    let fix = rename("Spare");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("controller.edaproj");
    save_all(&path, &legacy).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    run(&mut e, place("Probe3"));
    run(&mut e, fix);
    let views = eda_engine::channels::views(&e.snapshot().schematic, child);
    assert_eq!(views.iter().filter(|(_, n)| n == "BankB_Probe").count(), 1);
    assert_eq!(views.len(), 6);
}
