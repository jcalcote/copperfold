#[path = "support/controller.rs"]
mod controller;
use eda_engine::{
    Command, Engine,
    cross_references::{Index, Kind, child},
    numbering, outputs,
    publishing::*,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, outputs::Generator};

#[test]
fn occurrence_print_retains_independent_expansions_and_exact_order() -> anyhow::Result<()> {
    let mut s = controller::build();
    let mut n = numbering::load(&s.manifest, &s.schematic)?;
    let rows = numbering::rows(&n, &s.manifest, &s.schematic, true)?;
    let last = rows.iter().rev().find(|r| r.level == 2).unwrap();
    let leaf = s
        .schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == last.sheet)
        .unwrap();
    leaf.page.title_block = true;
    leaf.page.title = "=SheetNumber".into();
    leaf.page.document_number = "=SheetNumber".into();
    leaf.page.drawn_by = "=DocumentNumber".into();
    leaf.page.revision = "=SheetTotal".into();
    n.compiled.insert(last.id, "B".into());
    n.numbers.insert(last.sheet, "L".into());
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::NumberSheets {
            edit: Box::new(numbering::Edit {
                settings: n,
                documents: Default::default(),
            }),
        },
    )?;
    let s = e.snapshot();
    assert_eq!(schematics(s, &Default::default())?.len(), 4);
    let mut p = Print {
        physical: Some(Expansions::default()),
        ..Default::default()
    };
    assert_eq!(schematics(s, &p)?.len(), 12);
    p.sheets = vec![last.id, rows[0].id];
    for sheet in [false, true] {
        for document in [false, true] {
            p.physical = Some(Expansions {
                sheet,
                document,
                ..Default::default()
            });
            let page = schematic_page(s, &p, 0)?;
            assert_eq!(page.title, last.path);
            let number = if sheet { "B" } else { "L" };
            let doc = if document { "B" } else { "L" };
            assert!(page.svg.contains(&format!(">{number} / 2<")));
            assert!(page.svg.matches(&format!(">{doc}<")).count() >= 2);
        }
    }
    let mut wrong = p.clone();
    wrong.sheets[1] = Id::new_v4();
    assert!(schematics(s, &wrong).is_err());
    let settings = PrintSettings::Schematic(p);
    let cmd = Command::EditOutputs {
        edit: outputs::Edit::AddSchematic {
            settings: serde_json::json!(settings),
        },
    };
    e.execute(e.revision(), cmd)?;
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("Channel Demo.cfproj");
    save_all(&path, e.snapshot())?;
    let saved = load_project(&path)?;
    let replay = print_settings(&outputs::profile(&saved), Generator::SchematicPrints)?;
    assert_eq!(replay, settings);
    let pages = print_output(&saved, Generator::SchematicPrints, &replay)?;
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].title, last.path);
    assert!(pdf(&pages)?.starts_with(b"%PDF"));
    Ok(())
}
#[test]
fn each_nested_entry_reaches_only_its_child_and_respects_exact_case() -> anyhow::Result<()> {
    let mut s = controller::build();
    let n = numbering::load(&s.manifest, &s.schematic)?;
    let index = Index::build(&s, &n)?;
    let mut hits = 0;
    for t in index.terminals.iter().filter(|t| t.kind == Kind::Entry) {
        let owner = index.row(t.page);
        let symbol = s
            .schematic
            .sheets
            .iter()
            .find(|p| p.id == owner.sheet)
            .unwrap()
            .symbols
            .iter()
            .find(|v| v.entries.iter().any(|e| e.id == t.id))
            .unwrap();
        let dst = index.targets(t).collect::<Vec<_>>();
        assert_eq!(dst.len(), 1);
        assert_eq!(dst[0].page, child(t.page, symbol));
        hits += 1;
    }
    assert!(hits >= 8);
    let t = index
        .terminals
        .iter()
        .find(|t| t.kind == Kind::Entry)
        .unwrap();
    let port = index.targets(t).next().unwrap().id;
    s.schematic
        .sheets
        .iter_mut()
        .flat_map(|p| &mut p.ports)
        .find(|p| p.id == port)
        .unwrap()
        .name
        .make_ascii_lowercase();
    s.manifest
        .extensions
        .entry("extension.schematic_connectivity".into())
        .or_default()
        .insert("mode".into(), "2".into());
    let changed = Index::build(&s, &n)?;
    assert_eq!(changed.targets(changed.get(t.drawing)).count(), 0);
    Ok(())
}

#[test]
fn references_distinguish_multiple_targets_and_omit_unprinted_links() -> anyhow::Result<()> {
    use eda_engine::cross_references::{Location, Ports, Settings, SheetStyle};
    let mut s = controller::build();
    let n = numbering::load(&s.manifest, &s.schematic)?;
    let index = Index::build(&s, &n)?;
    let port = index
        .terminals
        .iter()
        .find(|t| t.kind == Kind::Port && t.name == "GND" && index.row(t.page).level == 2)
        .unwrap();
    let entry = index.targets(port).find(|t| t.kind == Kind::Entry).unwrap();
    let numbers = index
        .pages
        .iter()
        .map(|r| (r.id, String::from("DUP")))
        .collect();
    let mut options = Settings {
        automatic: true,
        ..Default::default()
    };
    options.format.sheet = SheetStyle::Number;
    options.format.location = Location::Coordinates;
    for scope in [Ports::None, Ports::Entries, Ports::Ports, Ports::Both] {
        options.ports = scope;
        options.store(&mut s.manifest);
        let labels = index.captions(&s, true, &numbers);
        let targets = labels.get(&(port.page, port.id)).map_or(0, Vec::len);
        let peers = index.targets(port).filter(|d| d.kind == Kind::Port).count();
        assert_eq!(
            targets,
            match scope {
                Ports::None => 0,
                Ports::Entries => 1,
                Ports::Ports => peers,
                Ports::Both => peers + 1,
            }
        );
        assert!(
            labels[&(entry.page, entry.id)][0]
                .1
                .contains(&index.row(port.page).path)
        );
    }
    options.ports = Ports::Entries;
    options.entries = false;
    options.store(&mut s.manifest);
    let mut print = Print {
        physical: Some(Expansions::default()),
        sheets: vec![port.page],
        ..Default::default()
    };
    let no_link = pdf(&schematics(&s, &print)?)?;
    assert!(!no_link.windows(5).any(|b| b == b"/GoTo"));
    print.sheets.push(entry.page);
    let pages = schematics(&s, &print)?;
    assert!(pages[0].svg.contains(">2["));
    assert!(pdf(&pages)?.windows(4).any(|b| b == b"/XYZ"));
    print.sheets.reverse();
    let reversed = schematics(&s, &print)?;
    assert!(reversed[1].svg.contains(">1["));
    let before = reversed[1].svg.clone();
    let terminal = s
        .schematic
        .sheets
        .iter_mut()
        .flat_map(|p| &mut p.symbols)
        .flat_map(|sym| &mut sym.entries)
        .find(|t| t.id == entry.id)
        .unwrap();
    terminal.position.y += 1_000_000;
    assert_ne!(schematic_page(&s, &print, 1)?.svg, before);
    Ok(())
}
