#[path = "support/controller.rs"]
mod controller;
use eda_engine::{Command, Engine, channels, numbering::*, publishing};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, ProjectState, parameters::Parameter};

fn settings(s: &ProjectState) -> Numbering {
    load(&s.manifest, &s.schematic).unwrap()
}
fn apply(settings: Numbering, documents: impl IntoIterator<Item = (Id, String)>) -> Command {
    Command::NumberSheets {
        edit: Box::new(Edit {
            settings,
            documents: documents.into_iter().collect(),
        }),
    }
}
#[test]
fn occurrence_chain_survives_reorder_rename_reopen_but_not_replacement() {
    let mut s = controller::build();
    let mut n = settings(&s);
    let rows = rows(&n, &s.manifest, &s.schematic, true).unwrap();
    assert_eq!(rows.len(), 12);
    let driver = rows.iter().find(|r| r.level == 2).unwrap().sheet;
    let occurrences: Vec<_> = rows.iter().filter(|r| r.sheet == driver).collect();
    for r in &occurrences {
        assert!(
            channels::views(&s.schematic, driver)
                .iter()
                .any(|(id, _)| Some(*id) == r.tab)
        );
    }
    let a = occurrences[3];
    let b = occurrences[7];
    assert!(a.path.ends_with("\\Zone4") && b.path.ends_with("\\Zone4"));
    n.numbers.insert(driver, "Logical".into());
    n.compiled.insert(a.id, "A.4".into());
    n.compiled.insert(b.id, "".into());
    n.compiled_order.reverse();
    n.order.reverse();
    s.schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == driver)
        .unwrap()
        .page
        .title = "=SheetNumber".into();
    let mut engine = Engine::new(s.clone());
    let rev = engine.revision();
    let command = apply(n.clone(), []);
    let tx = engine
        .execute(rev, command.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(engine.execute(rev, command.clone()).is_err());
    assert_eq!(engine.snapshot().pcb, s.pcb);
    assert_eq!(engine.snapshot().schematic, s.schematic);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert!(engine.dirty_documents().is_empty());
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert!(
        engine
            .execute(engine.revision(), command)
            .unwrap()
            .transaction_id
            .is_none()
    );
    let mut saved = engine.snapshot().clone();
    let bank = saved
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.name == "Bank")
        .unwrap();
    bank.name = "NewBank".into();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("demo.cfproj");
    save_all(&file, &saved).unwrap();
    let mut reopened = load_project(&file).unwrap();
    assert_eq!(settings(&reopened), n);
    let sheet = reopened
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == driver)
        .unwrap();
    for (tab, expected) in [
        (a.tab, "A.4"),
        (b.tab, ""),
        (None, "Logical"),
        (occurrences[0].tab, "Logical"),
    ] {
        assert_eq!(
            title(
                &reopened.manifest,
                &reopened.schematic,
                sheet,
                "file",
                (1, 1),
                tab
            )
            .page
            .title,
            expected
        );
    }
    let bank = reopened
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.name == "NewBank")
        .unwrap();
    let zone = bank.symbols.pop().unwrap();
    assert!(settings(&reopened).compiled.is_empty());
    let bank = reopened
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.name == "NewBank")
        .unwrap();
    let mut new = zone;
    new.id = Id::new_v4();
    bank.symbols.push(new);
    assert!(settings(&reopened).compiled.is_empty());
}
#[test]
fn mixed_numbers_atomic_save_and_legacy_fallback() {
    let mut s = controller::build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo.cfproj");
    s.manifest
        .set_parameters(&[Parameter {
            name: "SheetNumber".into(),
            value: "Legacy".into(),
        }])
        .unwrap();
    let sheet = &mut s.schematic.sheets[0];
    let id = sheet.id;
    sheet.page.title = "=SheetNumber".into();
    sheet.page.revision = "=SheetTotal".into();
    sheet.page.drawn_by = "=DocumentNumber".into();
    sheet.page.title_block = true;
    let rendered = |s: &ProjectState| {
        let page = s.schematic.sheets.iter().find(|p| p.id == id).unwrap();
        title(&s.manifest, &s.schematic, page, "file", (1, 1), None)
    };
    assert_eq!(rendered(&s).page.title, "Legacy");
    assert_eq!(rendered(&s).page.document_number, "file");
    save_all(&path, &s).unwrap();
    let original = std::fs::read(&path).unwrap();
    let mut n = settings(&s);
    n.automatic = true;
    n.order.retain(|i| *i != id);
    n.order.push(id);
    n.refresh();
    let mut e = Engine::new(s.clone());
    let other = n.order[0];
    let bad = apply(n.clone(), [(id, "OK".into()), (other, "bad\n".into())]);
    assert!(e.execute(e.revision(), bad).is_err());
    assert_eq!(e.snapshot(), &s);
    e.execute(
        e.revision(),
        apply(n, [(id, String::new()), (other, "PCB.101/3".into())]),
    )
    .unwrap();
    let docs = e.related_documents(&[s.manifest.id]);
    assert_eq!(docs.len(), 3);
    assert!(
        e.publish_documents(&path, &[s.manifest.id], true, false)
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(e.dirty_documents().len(), 3);
    e.publish_documents(&path, &docs, false, false).unwrap();
    let reopened = load_project(&path).unwrap();
    let fields = rendered(&reopened);
    assert_eq!(fields.pagination, "4 / 4");
    assert_eq!(fields.page.title, "4");
    assert_eq!(fields.page.revision, "4");
    assert_eq!(fields.page.document_number, "");
    assert_eq!(fields.page.drawn_by, "");
    let pages = publishing::schematics(
        &reopened,
        &publishing::Print {
            sheets: vec![id],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(pages[0].svg.contains("4 / 4"));
    let sheet = e
        .snapshot()
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == id)
        .unwrap()
        .clone();
    let mut page = sheet.page.clone();
    page.document_number = "D-1".into();
    e.execute(
        e.revision(),
        Command::SetSchematicPage {
            sheet_id: id,
            width_native: sheet.width,
            height_native: sheet.height,
            page,
        },
    )
    .unwrap();
    assert_eq!(rendered(e.snapshot()).page.drawn_by, "D-1");
    let mut n = settings(e.snapshot());
    n.automatic = false;
    e.execute(e.revision(), apply(n, [])).unwrap();
    assert_eq!(rendered(e.snapshot()).pagination, "4 / 4");
    let mut broken = e.snapshot().clone();
    broken
        .schematic
        .sheets
        .iter_mut()
        .find_map(|p| p.symbols.first_mut())
        .unwrap()
        .child = Id::new_v4();
    assert!(load(&broken.manifest, &broken.schematic).is_err());
}

#[test]
fn numbering_hierarchy_history_and_electrical_results() {
    let mut s = controller::build();
    let root = s
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let bank = s
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "Bank")
        .unwrap();
    let driver = s.schematic.sheets.iter().find(|p| p.name == "IO").unwrap();
    let interface = s
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "Interfaces")
        .unwrap();
    let order = [root.id, bank.id, driver.id, interface.id];
    s.manifest.addition_order = [root, bank, driver, interface]
        .map(|p| s.schematic.file_id(p))
        .to_vec();
    let mut n = settings(&s);
    let mut logical = rows(&n, &s.manifest, &s.schematic, false).unwrap();
    logical.sort_by_key(|r| r.depth);
    assert_eq!(logical.iter().map(|r| r.id).collect::<Vec<_>>(), order);
    logical.sort_by_key(|r| r.level);
    assert_eq!(
        logical.iter().map(|r| r.id).collect::<Vec<_>>(),
        [order[0], order[1], order[3], order[2]]
    );
    let bank_id = s.schematic.file_id(bank);
    let mut page = s.schematic.document(bank_id).unwrap();
    let removed = page.sheets[0].symbols.pop().unwrap();
    let key = rows(&n, &s.manifest, &s.schematic, true)
        .unwrap()
        .iter()
        .find(|r| r.tab == Some(removed.id))
        .unwrap()
        .id;
    n.compiled.insert(key, "#removed".into());
    n.automatic = true;
    n.refresh();
    let mut e = Engine::new(s.clone());
    let mut proposal = eda_engine::eco::propose(&s, e.revision());
    e.execute(e.revision(), apply(n, [])).unwrap();
    assert_eq!(
        eda_engine::connectivity::compile(&s),
        eda_engine::connectivity::compile(e.snapshot())
    );
    // Regenerate the comparison using the same proposal nonce and the new revision.
    proposal.project_revision = e.revision();
    proposal.constraint_revision = e.snapshot().manifest.revision;
    eda_engine::eco::verify(e.snapshot(), &proposal).unwrap();
    assert_eq!(
        eda_engine::checks::erc(&s),
        eda_engine::checks::erc(e.snapshot())
    );
    let tx = e
        .execute(
            e.revision(),
            Command::RestoreSchematic {
                schematic: Box::new(page),
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(settings(e.snapshot()).compiled.is_empty());
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(settings(e.snapshot()).compiled[&key], "#removed");
    let add = e
        .execute(
            e.revision(),
            Command::AddChildSheet {
                parent: order[0],
                name: "New".into(),
                position: eda_engine::Coordinate {
                    x: "134".into(),
                    y: "173".into(),
                    unit: eda_model::Unit::Millimeter,
                },
            },
        )
        .unwrap();
    assert_eq!(settings(e.snapshot()).total.as_deref(), Some("5"));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: add.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(settings(e.snapshot()).total.as_deref(), Some("4"));
    let mut malformed = e.snapshot().clone();
    malformed
        .manifest
        .extensions
        .get_mut(SECTION)
        .unwrap()
        .insert("data".into(), "0".into());
    assert!(publishing::schematics(&malformed, &Default::default()).is_err());
}

#[test]
fn shared_source_uses_the_first_visit_of_each_traversal() {
    let mut s = controller::build();
    let pages = &mut s.schematic.sheets;
    let shared = pages
        .iter_mut()
        .find(|p| p.name == "Bank")
        .unwrap()
        .symbols
        .pop()
        .unwrap();
    pages
        .iter_mut()
        .find(|p| p.file.is_none())
        .unwrap()
        .symbols
        .push(shared);
    let order = ["Power IO", "Bank", "IO", "Interfaces"]
        .map(|name| s.schematic.sheets.iter().find(|p| p.name == name).unwrap());
    s.manifest.addition_order = order.map(|p| s.schematic.file_id(p)).to_vec();
    let n = settings(&s);
    for compiled in [false, true] {
        let mut rows = rows(&n, &s.manifest, &s.schematic, compiled).unwrap();
        for breadth in [true, false] {
            rows.sort_by_key(|row| if breadth { row.breadth } else { row.depth });
            let mut seen = std::collections::HashSet::new();
            let first: Vec<_> = rows
                .iter()
                .map(|row| row.sheet)
                .filter(|id| seen.insert(*id))
                .collect();
            assert_eq!(first, order.map(|p| p.id));
        }
    }
}
