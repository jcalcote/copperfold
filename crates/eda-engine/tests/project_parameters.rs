use eda_engine::{Command, Engine, eco, fixture, publishing};
use eda_format::{
    manifest::{parse_project, write_project},
    project_io::{load_project, save_all},
};
use eda_model::{ProjectState, parameters::Parameter};
use std::{fs, path::Path};

fn row(name: &str, value: &str) -> Parameter {
    Parameter {
        name: name.into(),
        value: value.into(),
    }
}

#[test]
fn parameter_boundaries_and_extension_integrity() {
    let boundary = "β".repeat(255);
    let long = "β".repeat(256);
    Parameter::validate(&[row(&boundary, &boundary), row("Other", "")]).unwrap();
    let mut manifest = fixture::empty_project("Starter").manifest;
    manifest.extensions.insert(
        "extension.third_party".into(),
        [("extra".into(), r#""retained""#.into())].into(),
    );
    let original = manifest.clone();
    for rows in [
        vec![row("", "")],
        vec![row(" A", "")],
        vec![row("A ", "")],
        vec![row("X\tY", "")],
        vec![row("X", "Y\n")],
        vec![row(&long, "")],
        vec![row("X", &long)],
        vec![row("Éd", "1"), row("éd", "2")],
    ] {
        assert!(manifest.set_parameters(&rows).is_err());
        assert_eq!(manifest, original);
    }
    let rows = [row("=\" Maker α", "  北 = \"α\"  "), row("B", "")];
    manifest.set_parameters(&rows).unwrap();
    let encoded = write_project(&manifest).unwrap();
    let mut decoded = parse_project(&encoded).unwrap();
    assert_eq!(decoded.parameters().unwrap(), rows);
    decoded.set_parameters(&[]).unwrap();
    assert_eq!(decoded, original);
    let mut bad = manifest;
    let section = bad
        .extensions
        .get_mut("extension.copperfold.parameters")
        .unwrap();
    let duplicate = serde_json::to_string(&[row("A", ""), row("a", "")]).unwrap();
    let value = serde_json::to_string(&duplicate).unwrap();
    let old = section.insert("rows".into(), value.clone()).unwrap();
    assert!(parse_project(&encoded.replace(&old, &value)).is_err());
    assert!(write_project(&bad).is_err());
}

fn render(state: &ProjectState, expected: &str) -> Vec<u8> {
    let pages = publishing::schematics(state, &Default::default()).unwrap();
    assert_eq!(pages.len(), state.schematic.sheets.len());
    for (sheet, page) in state.schematic.sheets.iter().zip(&pages) {
        assert_eq!(sheet.page.drawn_by, "=Designer");
        let fields = state.manifest.resolved_page(&sheet.page);
        assert_eq!(fields.drawn_by, expected);
        assert_eq!(
            fields.title,
            if expected == "=Designer" {
                "=DESIGNER"
            } else {
                expected
            }
        );
        assert_eq!(fields.document_number, "literal =Designer");
        assert_eq!(fields.revision, "=Missing");
        assert!(page.svg.contains(expected));
    }
    publishing::pdf(&pages).unwrap()
}

#[test]
fn parameter_command_revises_only_manifest_and_reresolves_live_title_blocks() {
    for fixture in ["power_io_routed", "power_io_hierarchical"] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(fixture);
        let tmp = tempfile::tempdir().unwrap();
        for file in fs::read_dir(source).unwrap() {
            let file = file.unwrap();
            if file.path().is_file() {
                fs::copy(file.path(), tmp.path().join(file.file_name())).unwrap();
            }
        }
        let path = tmp.path().join("power_io.edaproj");
        let mut state = load_project(&path).unwrap();
        if fixture == "power_io_hierarchical" {
            assert_eq!(state.schematic.sheets.len(), 2);
        }
        for s in &mut state.schematic.sheets {
            s.page.title_block = true;
            s.page.drawn_by = "=Designer".into();
            s.page.title = "=DESIGNER".into();
            s.page.document_number = "literal =Designer".into();
            s.page.revision = "=Missing".into();
        }
        let old = render(&state, "=Designer");
        let mut long = state.clone();
        let value = "W  WW".repeat(51);
        long.manifest
            .set_parameters(&[row("Designer", &value)])
            .unwrap();
        let pages = publishing::schematics(&long, &Default::default()).unwrap();
        for page in &pages {
            for (width, max_size) in [(56., 3.), (20., 2.4)] {
                let (lines, _) = publishing::title_lines(&value, width, 6., max_size);
                assert_eq!(lines.concat(), value);
                assert!(lines.len() > 1);
                assert!(lines.iter().all(|line| page.svg.contains(line)));
            }
        }
        assert!(publishing::pdf(&pages).unwrap().starts_with(b"%PDF"));
        let mut engine = Engine::new(state.clone());
        let rev = engine.revision();
        let cmd = |parameters| Command::SetProjectParameters { parameters };
        let set = |name, value| cmd(vec![row(name, value), row("Other", "no recursion")]);
        let noop = engine.execute(rev, cmd(vec![])).unwrap();
        assert!(noop.transaction_id.is_none());
        assert!(
            engine
                .execute(rev, cmd(vec![row("X", ""), row("x", "1")]))
                .is_err()
        );
        assert_eq!(engine.revision(), rev);
        assert!(engine.dirty_documents().is_empty());
        let edit = engine.execute(rev, set("designer", "=Other")).unwrap();
        assert_eq!(edit.changed_document_ids, [state.manifest.id]);
        assert!(edit.pending_eco_row_ids.is_empty());
        assert_eq!(engine.dirty_documents(), &[state.manifest.id].into());
        assert_eq!(engine.snapshot().schematic, state.schematic);
        assert_eq!(engine.snapshot().pcb, state.pcb);
        assert_eq!(
            eco::propose(engine.snapshot(), engine.revision())
                .rows
                .len(),
            eco::propose(&state, rev).rows.len()
        );
        assert!(engine.execute(rev, set("Designer", "stale")).is_err());
        let current = engine.revision();
        assert!(
            engine
                .execute(current, set("designer", "=Other"))
                .unwrap()
                .transaction_id
                .is_none()
        );
        let pdf = render(engine.snapshot(), "=Other");
        assert_ne!(old, pdf);
        for (name, value, expected) in [
            ("Designer", "Jean", "Jean"),
            ("Renamed", "Jean", "=Designer"),
        ] {
            let result = engine.execute(engine.revision(), set(name, value)).unwrap();
            save_all(&path, engine.snapshot()).unwrap();
            let reopened = load_project(&path).unwrap();
            render(&reopened, expected);
            let transaction_id = result.transaction_id.unwrap();
            engine
                .execute(engine.revision(), Command::Undo { transaction_id })
                .unwrap();
            render(
                engine.snapshot(),
                if name == "Renamed" { "Jean" } else { "=Other" },
            );
            engine
                .execute(engine.revision(), Command::Redo { transaction_id })
                .unwrap();
            render(engine.snapshot(), expected);
        }
    }
}
