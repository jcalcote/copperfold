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
            position: mm(30, 154),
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
