use eda_engine::{
    Command, Engine,
    export::generate,
    outputs::{
        Edit::{self, *},
        profile,
    },
};
use eda_format::{
    manifest::{parse_output_job, write_output_job},
    project_io::{load_project, save_all},
};
use eda_model::{Id, outputs::Generator::*};
use std::{fs, path::Path};

fn fixture() -> Engine {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    Engine::new(load_project(&src).unwrap())
}
fn apply(e: &mut Engine, edit: Edit) {
    e.execute(e.revision(), Command::EditOutputs { edit })
        .unwrap();
}
fn reject(e: &mut Engine, edit: Edit) {
    let before = e.snapshot().clone();
    let rev = e.revision();
    assert!(e.execute(rev, Command::EditOutputs { edit }).is_err());
    assert_eq!(e.snapshot(), &before);
    assert_eq!(e.revision(), rev);
}
#[test]
fn blank_copy_switch_and_restore() {
    let mut e = fixture();
    let original = profile(e.snapshot());
    let dir = tempfile::tempdir().unwrap();
    let legacy = generate(e.snapshot(), e.revision(), &dir.path().join("legacy")).unwrap();
    assert!(legacy.container.is_none());
    assert!(legacy.files.iter().any(|f| f.path == "plated.drl"));
    e.execute(
        e.revision(),
        Command::CreateVariant {
            name: "Build".into(),
            description: String::new(),
            copy_from: None,
        },
    )
    .unwrap();
    let id = *e.snapshot().manifest.variants.keys().next().unwrap();
    e.execute(
        e.revision(),
        Command::SetOutputVariant {
            variant_id: Some(id),
        },
    )
    .unwrap();
    let stale = e.revision();
    apply(
        &mut e,
        AddJob {
            name: "Assembly".into(),
        },
    );
    assert!(
        e.execute(
            stale,
            Command::EditOutputs {
                edit: Add { generator: Bom }
            }
        )
        .is_err()
    );
    assert!(
        e.execute(e.revision(), Command::DeleteVariant { variant_id: id })
            .is_err()
    );
    let p = profile(e.snapshot());
    assert!(p.rows.is_empty() && p.folder().unwrap().links.is_empty());
    assert_ne!(p.id, original.id);
    assert_eq!(e.snapshot().output_job.variant_id, None);
    reject(
        &mut e,
        RenameJob {
            name: "fabrication".into(),
        },
    );
    for generator in [Bom, PickPlace, Drill] {
        apply(&mut e, Add { generator });
    }
    apply(
        &mut e,
        SetLinks {
            links: vec![PickPlace, Bom],
        },
    );
    apply(
        &mut e,
        DuplicateJob {
            name: "Copy".into(),
        },
    );
    let copy = profile(e.snapshot());
    assert_ne!(copy.selected, p.selected);
    apply(&mut e, DeleteJob { id: copy.id });
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(profile(e.snapshot()), copy);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    if profile(e.snapshot()).id != original.id {
        apply(&mut e, SelectJob { id: original.id });
    }
    assert_eq!(profile(e.snapshot()), original);
    assert_eq!(e.snapshot().output_job.variant_id, Some(id));
    apply(&mut e, SelectJob { id: p.id });
    let path = dir.path().join("native.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let saved = load_project(&path).unwrap();
    assert_eq!(saved.output_job, e.snapshot().output_job);
    let out = generate(&saved, e.revision(), &dir.path().join("assembly")).unwrap();
    assert_eq!(out.job_id, p.id);
    assert_eq!(out.validation_status, "not_checked");
    assert_eq!(out.container.unwrap().sequence, [PickPlace, Bom]);
    assert_eq!(
        out.files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        ["bill-of-materials.csv", "pick-place.csv"]
    );
}
#[test]
fn folders_fail_closed_and_publish_in_order() {
    let mut e = fixture();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("out");
    apply(
        &mut e,
        ChangeFolder {
            name: "Fab".into(),
            child: "Fab".into(),
        },
    );
    let fab = profile(e.snapshot()).selected;
    apply(
        &mut e,
        SetLinks {
            links: vec![Drc, Gerber],
        },
    );
    let result = generate(e.snapshot(), e.revision(), &root).unwrap();
    assert_eq!(result.validation_status, "passed");
    assert_eq!(result.container.unwrap().sequence, [Drc, Gerber]);
    assert!(!root.join("Fab/plated.drl").exists());
    fs::write(root.join("Fab/sentinel"), "safe").unwrap();
    let next = generate(e.snapshot(), e.revision(), &root)
        .unwrap()
        .container
        .unwrap()
        .directory;
    assert!(next.starts_with("Fab") && root.join(next).join("drc.json").exists());
    assert_eq!(
        fs::read_to_string(root.join("Fab/sentinel")).unwrap(),
        "safe"
    );
    for child in [
        "fab",
        "../x",
        "/x",
        r"C:\folder",
        "C:drive",
        "x/y",
        r"x\y",
        "LPT1.txt",
        "NUL",
        "CON .log",
        "folder.",
        "a:b",
        "..",
        " x",
        "x ",
        "a\n",
    ] {
        reject(
            &mut e,
            AddFolder {
                name: "Bad".into(),
                child: child.into(),
            },
        );
    }
    reject(&mut e, SelectFolder { id: Id::new_v4() });
    reject(
        &mut e,
        SetLinks {
            links: vec![Drc, Drc],
        },
    );
    reject(&mut e, SetLinks { links: vec![Bom] });
    reject(&mut e, DeleteFolder { id: fab });
    apply(
        &mut e,
        DuplicateFolder {
            name: "Review".into(),
            child: "Review".into(),
        },
    );
    assert_eq!(profile(e.snapshot()).folder().unwrap().links, [Drc, Gerber]);
    apply(&mut e, SetLinks { links: vec![] });
    assert!(generate(e.snapshot(), e.revision(), &root).is_err());
    assert!(!root.join("Review").exists());
    apply(
        &mut e,
        SetLinks {
            links: vec![Drill, Gerber],
        },
    );
    let mut state = e.snapshot().clone();
    let result = generate(&state, e.revision(), &root).unwrap();
    assert_eq!(result.validation_status, "not_checked");
    assert!(root.join("Review/plated.drl").exists());
    assert!(!root.join("Review/drc.json").exists());
    let text = write_output_job(&state.output_job).unwrap();
    assert!(parse_output_job(&text.replace("format_version = 2", "format_version = 3")).is_err());
    assert!(parse_output_job(text.split("[layout]").next().unwrap()).is_err());
    let l = state.output_job.layout.as_mut().unwrap();
    l.active.selected = Id::new_v4();
    assert!(generate(&state, e.revision(), &root).is_err());
    apply(&mut e, SetLinks { links: vec![Drill] });
    let mut stale = e.snapshot().clone();
    stale.output_job.gerber_layers.push("inner_1_copper".into());
    generate(&stale, e.revision(), &root).unwrap();
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let another = dir.path().join("other");
        fs::create_dir(&another).unwrap();
        std::os::unix::fs::symlink(outside.path(), another.join("Review")).unwrap();
        assert!(generate(e.snapshot(), e.revision(), &another).is_err());
        assert_eq!(outside.path().read_dir().unwrap().count(), 0);
    }
}
#[test]
fn drawing_documents_are_shared_and_inactive_selection_is_protected() {
    use eda_engine::publishing::{Book, Drawing};
    let mut e = fixture();
    let d = Drawing::new(e.snapshot(), "Fab");
    let mut book = Book::default();
    book.documents.push(d.clone());
    book.drawing_pdf = true;
    book.drawing_output.selected = vec![d.id];
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )
    .unwrap();
    let p = profile(e.snapshot());
    apply(&mut e, AddJob { name: "New".into() });
    assert_eq!(Book::read(e.snapshot()).unwrap().documents, [d]);
    assert!(
        e.execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(Book::default())
            }
        )
        .unwrap_err()
        .to_string()
        .contains("Fabrication")
    );
    apply(&mut e, SelectJob { id: p.id });
    assert_eq!(Book::read(e.snapshot()).unwrap(), book);
}

#[test]
fn conflicting_enable_flags_and_empty_drill_are_rejected() {
    let mut e = fixture();
    apply(
        &mut e,
        ChangeFolder {
            name: "Fab".into(),
            child: "review".into(),
        },
    );
    apply(
        &mut e,
        SetLinks {
            links: vec![Gerber],
        },
    );
    let text = write_output_job(&e.snapshot().output_job).unwrap();
    for section in ["drill", "drc"] {
        let conflict = text.replace(
            &format!("[{section}]\nenabled = 0"),
            &format!("[{section}]\nenabled = 1"),
        );
        assert_ne!(conflict, text);
        assert!(parse_output_job(&conflict).is_err());
    }
    let bad = format!("{text}\n[extension.assembly]\npick_place = 1\n");
    assert!(parse_output_job(&bad).is_err());
    apply(
        &mut e,
        Add {
            generator: PickPlace,
        },
    );
    apply(
        &mut e,
        SetLinks {
            links: vec![PickPlace],
        },
    );
    let linked = write_output_job(&e.snapshot().output_job).unwrap();
    let missing = linked.replace("[extension.assembly]\npick_place = 1\n", "");
    assert_ne!(missing, linked);
    assert!(parse_output_job(&missing).is_err());
    e.execute(
        e.revision(),
        Command::SetAssemblyOutput {
            output: eda_model::project::AssemblyOutput::PickPlace,
            enabled: false,
        },
    )
    .unwrap();
    assert!(profile(e.snapshot()).folder().unwrap().links.is_empty());
    apply(&mut e, SetLinks { links: vec![Drill] });
    let mut s = e.snapshot().clone();
    s.pcb.components.clear();
    s.pcb.pads.clear();
    for net in &mut s.pcb.nets {
        net.member_pad_ids.clear();
    }
    s.pcb.vias.clear();
    s.pcb.board.mounting_holes.clear();
    let dir = tempfile::tempdir().unwrap();
    let err = generate(&s, e.revision(), dir.path()).unwrap_err();
    assert!(err.to_string().contains("no holes"));
    assert!(!dir.path().join("review").exists());
    apply(
        &mut e,
        AddJob {
            name: "Other".into(),
        },
    );
    let mut j = e.snapshot().output_job.clone();
    j.layout.as_mut().unwrap().inactive[0].1.drill_enabled = false;
    assert!(write_output_job(&j).is_err());
}

#[test]
fn separate_populations_and_layouts_survive_switch_and_reopen() {
    use eda_model::{outputs::Report, project::AssemblyOutput as A};
    let mut e = fixture();
    let id = e
        .execute(
            e.revision(),
            Command::CreateVariant {
                name: "Alternate".into(),
                description: String::new(),
                copy_from: None,
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let r = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap()
        .id;
    e.execute(
        e.revision(),
        Command::VaryComponents {
            variant_id: id,
            component_ids: vec![r],
            change: eda_engine::variants::VariationEdit::NotFitted(true),
        },
    )
    .unwrap();
    apply(
        &mut e,
        AddJob {
            name: "Assembly".into(),
        },
    );
    for generator in [Bom, PickPlace] {
        apply(&mut e, Add { generator })
    }
    apply(
        &mut e,
        SetLinks {
            links: vec![Bom, PickPlace],
        },
    );
    apply(&mut e, SetSeparate { separate: true });
    apply(
        &mut e,
        SetPopulation {
            generator: Bom,
            variant_id: Some(id),
        },
    );
    let report = Report {
        designators: vec!["R1".into()],
        ..Default::default()
    };
    apply(
        &mut e,
        ConfigureReport {
            generator: Bom,
            report: Report {
                flat: true,
                ..report.clone()
            },
            flags: vec![A::BomNotFitted],
        },
    );
    reject(
        &mut e,
        ConfigureReport {
            generator: PickPlace,
            report: Report {
                omit_csv: true,
                ..report.clone()
            },
            flags: vec![],
        },
    );
    apply(
        &mut e,
        ConfigureReport {
            generator: PickPlace,
            report: Report {
                text: true,
                show_units: true,
                space: true,
                ..report
            },
            flags: vec![A::PlacementMils, A::PlacementPadOne],
        },
    );
    let original = profile(e.snapshot());
    apply(
        &mut e,
        DuplicateJob {
            name: "Copy".into(),
        },
    );
    assert_eq!(profile(e.snapshot()).publication, original.publication);
    apply(&mut e, SetSeparate { separate: false });
    apply(&mut e, SelectJob { id: original.id });
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut s = load_project(&path).unwrap();
    assert_eq!(profile(&s), original);
    let dir = tmp.path().join("export");
    let manifest = generate(&s, e.revision(), &dir).unwrap();
    assert_eq!(manifest.populations[0].applied, Some(id));
    assert_eq!(manifest.populations[1].applied, None);
    let bom = fs::read_to_string(dir.join("bill-of-materials.csv")).unwrap();
    assert_eq!(bom.lines().count(), 2);
    assert!(bom.contains("0,R1,") && bom.contains("Not Fitted"));
    let txt = fs::read_to_string(dir.join("pick-place.txt")).unwrap();
    assert!(txt.contains("R1\t") && txt.contains(" mil\t"));
    assert!(dir.join("pick-place.csv").exists());
    s.manifest.variants.clear();
    let failed = tmp.path().join("failed");
    assert!(
        generate(&s, e.revision(), &failed)
            .unwrap_err()
            .to_string()
            .contains("Bom")
    );
    assert!(!failed.exists());
}

#[test]
fn explicit_coordinate_columns_require_their_flags() {
    use eda_model::{outputs::Report, project::AssemblyOutput as A};
    let mut e = fixture();
    apply(
        &mut e,
        AddJob {
            name: "Reports".into(),
        },
    );
    apply(
        &mut e,
        Add {
            generator: PickPlace,
        },
    );
    let report = Report {
        columns: [
            "Designator",
            "Footprint ID",
            "Center X",
            "Center Y",
            "Pad X",
            "Pad Y",
        ]
        .map(str::to_owned)
        .to_vec(),
        ..Default::default()
    };
    for flags in [vec![], vec![A::PlacementCenters], vec![A::PlacementPadOne]] {
        let direct = eda_engine::export::DirectReport {
            generator: PickPlace,
            report: report.clone(),
            flags: flags.clone(),
            variant: None,
        };
        assert!(direct.snapshot(e.snapshot()).is_err());
        reject(
            &mut e,
            ConfigureReport {
                generator: PickPlace,
                report: report.clone(),
                flags,
            },
        );
    }
    apply(
        &mut e,
        ConfigureReport {
            generator: PickPlace,
            report: report.clone(),
            flags: vec![A::PlacementCenters, A::PlacementPadOne],
        },
    );
    let t = eda_engine::assembly::placement_table(e.snapshot());
    assert_eq!(t.columns.len(), 6);
    assert!(t.rows.iter().all(|(_, row)| row.len() == 6));
}
#[test]
fn ordered_pdf_and_safe_split() {
    use eda_engine::publishing::{Book, Drawing};
    use eda_model::outputs::PdfSettings;
    let mut e = fixture();
    let legacy = profile(e.snapshot());
    assert!(legacy.folders.iter().all(|f| f.pdf.is_none()));
    apply(
        &mut e,
        AddJob {
            name: "Manual".into(),
        },
    );
    let p = profile(e.snapshot());
    let pdf = p.folders.iter().find(|f| f.pdf.is_some()).unwrap();
    assert_eq!(pdf.pdf.as_ref().unwrap(), &PdfSettings::default());
    apply(&mut e, SelectFolder { id: pdf.id });
    for generator in [Bom, Draftsman, SchematicPrints, PcbPrints] {
        apply(&mut e, Add { generator });
    }
    reject(
        &mut e,
        SetLinks {
            links: vec![Gerber],
        },
    );
    for filename in [
        "../escape.pdf",
        "CON.pdf",
        "{VariantName}.pdf",
        "{OutputName}.pdf",
        "{DataSource}.pdf",
        "x.txt",
        "A/B.pdf",
    ] {
        reject(
            &mut e,
            ChangePdf {
                name: "Manual".into(),
                child: String::new(),
                settings: PdfSettings {
                    filename: filename.into(),
                    ..Default::default()
                },
            },
        );
    }
    let cfg = PdfSettings {
        filename: "Assembly.PDF".into(),
        release_managed: false,
        separate: false,
    };
    apply(
        &mut e,
        ChangePdf {
            name: "Assembly".into(),
            child: "Books".into(),
            settings: cfg.clone(),
        },
    );
    reject(
        &mut e,
        DuplicatePdf {
            name: "Copy".into(),
            child: "books".into(),
            settings: PdfSettings {
                filename: "assembly.pdf".into(),
                ..cfg.clone()
            },
        },
    );
    apply(&mut e, MoveContainer { position: 1 });
    assert_eq!(profile(e.snapshot()).folders[0].id, pdf.id);
    let mut d = Drawing::standard(e.snapshot());
    let set = |e: &mut Engine, d: &Drawing| {
        let b = Book {
            documents: vec![d.clone()],
            ..Default::default()
        };
        e.execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(b),
            },
        )
        .unwrap();
    };
    set(&mut e, &d);
    let order = vec![Bom, Draftsman, PcbPrints, SchematicPrints];
    apply(
        &mut e,
        SetLinks {
            links: order.clone(),
        },
    );
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("copied.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let restored = load_project(&file).unwrap();
    assert_eq!(profile(&restored), profile(e.snapshot()));
    let root = tmp.path().join("out");
    let first = generate(&restored, e.revision(), &root).unwrap();
    assert_eq!(first.container.unwrap().sequence, order);
    assert_eq!(first.files.len(), 1);
    assert_eq!(first.files[0].path, "Assembly.PDF");
    let again = generate(&restored, e.revision(), &root).unwrap();
    assert_eq!(again.files[0].sha256, first.files[0].sha256);
    assert_ne!(again.container.unwrap().directory, Path::new("Books"));
    apply(
        &mut e,
        ChangePdf {
            name: "Assembly".into(),
            child: "Split".into(),
            settings: PdfSettings {
                separate: true,
                ..cfg
            },
        },
    );
    apply(
        &mut e,
        SetLinks {
            links: vec![Bom, Draftsman],
        },
    );
    d.source.clear();
    set(&mut e, &d);
    assert!(generate(e.snapshot(), e.revision(), &root).is_err());
    assert!(!root.join("Split").exists());
    assert!(root.join("Books/Assembly.PDF").exists());
    apply(&mut e, SetLinks { links: vec![Bom] });
    generate(e.snapshot(), e.revision(), &root).unwrap();
    d.refresh(e.snapshot());
    set(&mut e, &d);
    apply(
        &mut e,
        SetLinks {
            links: vec![Bom, Draftsman],
        },
    );
    let split = generate(e.snapshot(), e.revision(), &root).unwrap();
    assert_eq!(
        split
            .files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        ["Bill of Materials.pdf", "Draftsman.pdf"]
    );
    apply(
        &mut e,
        DuplicatePdf {
            name: "Copy".into(),
            child: "New".into(),
            settings: Default::default(),
        },
    );
    let copy = profile(e.snapshot());
    assert_ne!(copy.selected, pdf.id);
    assert_eq!(copy.folder().unwrap().links, [Bom, Draftsman]);
    apply(&mut e, DeleteFolder { id: copy.selected });
    apply(&mut e, SelectJob { id: legacy.id });
    assert_eq!(profile(e.snapshot()), legacy);
}

#[test]
fn explicit_sheet_ids_and_continuation_sets() {
    use eda_engine::publishing::*;
    use serde_json::json;
    let mut e = fixture();
    let mut d = Drawing::new(e.snapshot(), "Schedules");
    d.sheets.push(DrawingSheet::blank("Continuation"));
    for (i, sh) in d.sheets.iter_mut().enumerate() {
        let mut table = Object::new(Kind::Bom, [10., 25.]);
        table.table_id = 1;
        table.start = i;
        table.rows = 1 - i;
        sh.items.push(table);
    }
    let save = |e: &mut Engine, d: &Drawing| {
        let b = Book {
            documents: vec![d.clone()],
            ..Default::default()
        };
        e.execute(e.revision(), Command::SetDocumentation { book: json!(b) })
            .unwrap();
    };
    save(&mut e, &d);
    apply(
        &mut e,
        AddPdf {
            name: "Book".into(),
            child: String::new(),
            settings: Default::default(),
        },
    );
    apply(
        &mut e,
        Add {
            generator: Draftsman,
        },
    );
    let config = |ids: Vec<Id>| ConfigurePrint {
        generator: Draftsman,
        settings: json!({"drawing":{"document":d.id,"sheets":ids,"margin":0.}}),
    };
    let a = d.sheets[0].id;
    let b = d.sheets[1].id;
    reject(&mut e, config(vec![a]));
    apply(&mut e, config(vec![b, a]));
    let settings = print_settings(&profile(e.snapshot()), Draftsman).unwrap();
    d.sheets.swap(0, 1);
    save(&mut e, &d);
    let pages = print_output(e.snapshot(), Draftsman, &settings).unwrap();
    assert!(pages[0].title.contains("Continuation"));
    d.sheets.pop();
    d.sheets[0].items.clear();
    save(&mut e, &d);
    assert!(print_output(e.snapshot(), Draftsman, &settings).is_err());
    apply(&mut e, config(vec![]));
    apply(
        &mut e,
        Add {
            generator: PcbPrints,
        },
    );
    for setup in [
        json!({"paper":[297,210],"layers":["inner_1_copper"]}),
        json!({"paper":[297,210],"scale":100}),
        json!({"paper":[297,210],"margin":300}),
        json!({"paper":[297,210],"layers":[]}),
    ] {
        reject(
            &mut e,
            ConfigurePrint {
                generator: PcbPrints,
                settings: json!({"board":[{"name":"Composite","setup":setup}]}),
            },
        );
    }
}
#[test]
fn repeated_bom_headings_and_unsupported_font() {
    let mut s = fixture().snapshot().clone();
    for n in 0..100 {
        let mut part = s.schematic.components[0].clone();
        part.id = Id::new_v4();
        part.designator = format!("EX{n}");
        part.value = format!("Row {n}");
        s.schematic.components.push(part);
    }
    let pages = eda_engine::publishing::bom_pages(&s).unwrap();
    assert!(pages.len() > 1);
    assert!(
        pages
            .iter()
            .all(|p| p.svg.contains("Quantity") && p.svg.contains("Designators"))
    );
    assert!(pages.iter().any(|p| p.svg.contains("EX99")));
    s.schematic.components.last_mut().unwrap().value = "🟢".into();
    assert!(eda_engine::publishing::bom_pages(&s).is_err());
}
#[test]
fn mixed_book_does_not_inherit_bom_population_in_drawing() {
    use eda_engine::publishing::{Book, Drawing, bom_pages, print_output, print_settings};
    use eda_model::{
        outputs::{PdfSettings, Report},
        project::AssemblyOutput,
    };
    let mut e = fixture();
    let id = e
        .execute(
            e.revision(),
            Command::CreateVariant {
                name: "Alternate".into(),
                description: String::new(),
                copy_from: None,
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let r = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap()
        .id;
    e.execute(
        e.revision(),
        Command::VaryComponents {
            variant_id: id,
            component_ids: vec![r],
            change: eda_engine::variants::VariationEdit::NotFitted(true),
        },
    )
    .unwrap();
    let book = Book {
        documents: vec![Drawing::standard(e.snapshot())],
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )
    .unwrap();
    apply(
        &mut e,
        AddJob {
            name: "Book".into(),
        },
    );
    let pdf = profile(e.snapshot()).folders[1].id;
    apply(&mut e, SelectFolder { id: pdf });
    for generator in [Bom, Draftsman] {
        apply(&mut e, Add { generator });
    }
    apply(
        &mut e,
        SetLinks {
            links: vec![Bom, Draftsman],
        },
    );
    apply(&mut e, SetSeparate { separate: true });
    apply(
        &mut e,
        SetPopulation {
            generator: Bom,
            variant_id: Some(id),
        },
    );
    apply(
        &mut e,
        ConfigureReport {
            generator: Bom,
            report: Report {
                columns: eda_engine::assembly::required(Bom)
                    .iter()
                    .map(|c| c.to_string())
                    .collect(),
                designators: vec!["R1".into()],
                flat: true,
                ..Default::default()
            },
            flags: vec![AssemblyOutput::BomNotFitted],
        },
    );
    let pages = bom_pages(e.snapshot()).unwrap();
    for text in [">0<", ">R1<", "Not Fitted", "Alternate"] {
        assert!(pages[0].svg.contains(text));
    }
    assert!(!pages[0].svg.contains(">C1<"));
    let cfg = print_settings(&profile(e.snapshot()), Draftsman).unwrap();
    let drawing = print_output(e.snapshot(), Draftsman, &cfg).unwrap();
    assert!(drawing[1].svg.contains("Base design"));
    assert!(!drawing[1].svg.contains("data-fitted=\"false\""));
    let tmp = tempfile::tempdir().unwrap();
    // M9 keeps individual previews independent, but refuses to distribute a
    // packet that would instruct assembly using two different populations.
    let err = generate(e.snapshot(), e.revision(), tmp.path()).unwrap_err();
    assert!(err.to_string().contains("Match Bill of Materials"));
    assert!(fs::read_dir(tmp.path()).unwrap().next().is_none());
    apply(
        &mut e,
        ChangePdf {
            name: "Book".into(),
            child: String::new(),
            settings: PdfSettings {
                separate: true,
                ..Default::default()
            },
        },
    );
    let result = generate(e.snapshot(), e.revision(), tmp.path()).unwrap();
    assert!(result.assembly_variant.is_none());
    assert_eq!(result.populations[0].applied, Some(id));
    assert_eq!(result.populations[1].applied, None);
    reject(
        &mut e,
        ChangePdf {
            name: "Book".into(),
            child: "{VariantName}".into(),
            settings: PdfSettings {
                separate: true,
                ..Default::default()
            },
        },
    );
    apply(
        &mut e,
        SetPopulation {
            generator: Draftsman,
            variant_id: Some(id),
        },
    );
    assert!(generate(e.snapshot(), e.revision(), tmp.path()).is_err());
}

#[test]
fn legacy_sheet_replacement_cannot_retarget_extract() {
    use eda_engine::publishing::*;
    use serde_json::json;
    let mut e = fixture();
    let mut drawing = Drawing::standard(e.snapshot());
    for sh in &mut drawing.sheets {
        sh.id = Id::nil();
    }
    let mut b = Book {
        documents: vec![drawing],
        ..Default::default()
    };
    let set = |e: &mut Engine, b: &Book| {
        e.execute(e.revision(), Command::SetDocumentation { book: json!(b) })
            .unwrap();
    };
    set(&mut e, &b);
    let d = Book::read(e.snapshot()).unwrap().documents.remove(0);
    let first = d.sheets[0].id;
    assert_eq!(
        e.snapshot().drawings[&d.id].content["sheets"][0]["id"],
        json!(first)
    );
    let settings = |sheets| PrintSettings::Drawing {
        document: Some(d.id),
        sheets,
        paper: None,
        margin: 0.,
        scale: Some(1.),
    };
    let extract = settings(vec![first]);
    let page = print_output(e.snapshot(), Draftsman, &extract)
        .unwrap()
        .remove(0);
    assert!(page.svg.contains(">EXTRACT<"));
    let complete = settings(d.sheets.iter().map(|sh| sh.id).collect());
    let full = print_output(e.snapshot(), Draftsman, &complete).unwrap();
    assert!(!full[0].svg.contains(">EXTRACT<"));
    assert_eq!(page.size, full[0].size);
    assert!(
        page.svg
            .starts_with(full[0].svg.strip_suffix("</svg>").unwrap())
    );
    b.documents[0].sheets.remove(0);
    set(&mut e, &b);
    assert_ne!(
        Book::read(e.snapshot()).unwrap().documents[0].sheets[0].id,
        first
    );
    assert!(print_output(e.snapshot(), Draftsman, &extract).is_err());
}

#[test]
fn publication_requires_supported_glyphs_and_actual_marks() {
    use eda_engine::publishing::*;
    let mut e = fixture();
    let board = |holes| {
        PrintSettings::Board(vec![BoardPage {
            name: "Mechanical".into(),
            setup: Print {
                holes,
                layers: vec!["mechanical_1".into()],
                ..Book::default().board
            },
        }])
    };
    assert!(
        print_output(e.snapshot(), PcbPrints, &board(false))
            .err()
            .unwrap()
            .to_string()
            .contains("blank")
    );
    assert!(print_output(e.snapshot(), PcbPrints, &board(true)).is_ok());
    let mut d = Drawing::new(e.snapshot(), "Board");
    d.sheets[0].name = "Fabrication 测试".into();
    let b = Book {
        documents: vec![d],
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(b),
        },
    )
    .unwrap();
    let cfg = print_settings(&profile(e.snapshot()), Draftsman).unwrap();
    assert!(
        print_output(e.snapshot(), Draftsman, &cfg)
            .err()
            .unwrap()
            .to_string()
            .contains("U+6D4B")
    );
}

#[test]
fn removing_a_row_clears_every_mapping_and_population_but_disabling_retains_them() {
    let mut e = fixture();
    e.execute(
        e.revision(),
        Command::CreateVariant {
            name: "Economy".into(),
            description: String::new(),
            copy_from: None,
        },
    )
    .unwrap();
    let id = *e.snapshot().manifest.variants.keys().next().unwrap();
    apply(&mut e, SetSeparate { separate: true });
    apply(
        &mut e,
        SetPopulation {
            generator: Gerber,
            variant_id: Some(id),
        },
    );
    apply(
        &mut e,
        DuplicateFolder {
            name: "Copy".into(),
            child: "copy".into(),
        },
    );
    apply(&mut e, SetLinks { links: vec![Drill] });
    assert!(
        e.execute(e.revision(), Command::DeleteVariant { variant_id: id })
            .is_err()
    );
    apply(&mut e, Remove { generator: Gerber });
    let p = profile(e.snapshot());
    assert!(!p.rows.contains(&Gerber));
    assert!(p.folders.iter().all(|f| !f.links.contains(&Gerber)));
    assert!(!p.publication.variants.contains_key(&Gerber));
    e.execute(e.revision(), Command::DeleteVariant { variant_id: id })
        .unwrap();
    apply(&mut e, Add { generator: Gerber });
    apply(
        &mut e,
        SetLinks {
            links: vec![Gerber],
        },
    );
    assert_eq!(e.snapshot().output_job.population(Gerber), None);
}

#[test]
fn no_stencil_still_records_requested_variant_and_rejects_missing_choice() {
    let mut e = fixture();
    e.execute(
        e.revision(),
        Command::CreateVariant {
            name: "dim".into(),
            description: String::new(),
            copy_from: None,
        },
    )
    .unwrap();
    let id = *e.snapshot().manifest.variants.keys().next().unwrap();
    apply(&mut e, SetSeparate { separate: true });
    apply(
        &mut e,
        SetPopulation {
            generator: Gerber,
            variant_id: Some(id),
        },
    );
    apply(
        &mut e,
        SetLinks {
            links: vec![Gerber],
        },
    );
    let dir = tempfile::tempdir().unwrap();
    let mut s = e.snapshot().clone();
    let result = generate(&s, e.revision(), &dir.path().join("plots")).unwrap();
    assert_eq!(result.populations[0].requested, Some(id));
    assert_eq!(result.populations[0].applied, None);
    s.manifest.variants.clear();
    assert!(
        generate(&s, e.revision(), &dir.path().join("bad"))
            .unwrap_err()
            .to_string()
            .contains("missing")
    );
}

#[test]
fn erc_only_does_not_grant_board_validation() {
    let mut e = fixture();
    apply(&mut e, Add { generator: Erc });
    apply(&mut e, SetLinks { links: vec![Erc] });
    let dir = tempfile::tempdir().unwrap();
    let result = generate(e.snapshot(), e.revision(), dir.path()).unwrap();
    assert_eq!(result.checks["erc"], "passed");
    assert!(!result.checks.contains_key("drc"));
    assert_eq!(result.validation_status, "not_checked");
    let mut old = serde_json::to_value(result).unwrap();
    old.as_object_mut().unwrap().remove("checks");
    assert!(
        serde_json::from_value::<eda_engine::export::OutputManifest>(old)
            .unwrap()
            .checks
            .is_empty()
    );
}

#[test]
fn child_only_edits_pin_each_physical_file_once_in_reports_and_manifest() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let mut e = Engine::new(load_project(&source).unwrap());
    for generator in [Bom, Erc] {
        apply(&mut e, Add { generator });
    }
    apply(
        &mut e,
        SetLinks {
            links: vec![Bom, Drc, Erc],
        },
    );
    let sch = &e.snapshot().schematic;
    let root = sch.sheets.iter().find(|s| s.file.is_none()).unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    let (file, rev) = sch
        .sheets
        .iter()
        .find(|s| s.id == child)
        .unwrap()
        .file
        .unwrap();
    let tp4 = sch
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap()
        .id;
    let tmp = tempfile::tempdir().unwrap();
    let inspect = |e: &Engine, folder: &str| {
        let dir = tmp.path().join(folder);
        let m = generate(e.snapshot(), e.revision(), &dir).unwrap();
        for name in ["output_manifest.json", "drc.json", "erc.json"] {
            let report: serde_json::Value =
                serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap();
            assert_eq!(
                report["document_revisions"],
                serde_json::json!(m.document_revisions)
            );
        }
        m.document_revisions
    };
    let mut expected = inspect(&e, "original");
    assert_eq!(expected[&file.to_string()], rev);
    let edit = e
        .execute(
            e.revision(),
            Command::DeleteSchematicComponent { component_id: tp4 },
        )
        .unwrap();
    assert_eq!(edit.changed_document_ids, [file]);
    expected.insert(file.to_string(), rev + 1);
    assert_eq!(inspect(&e, "child"), expected);
    e.execute(
        e.revision(),
        Command::PlaceSheetInstance {
            parent,
            child,
            name: "Zone1".into(),
            position: eda_engine::Coordinate {
                x: "36".into(),
                y: "205".into(),
                unit: eda_model::Unit::Millimeter,
            },
        },
    )
    .unwrap();
    let root = &e.snapshot().schematic;
    assert_eq!(root.instances(child).count(), 2);
    expected.insert(root.id.to_string(), root.revision);
    assert_eq!(inspect(&e, "reused"), expected);
}

#[test]
fn membership_keeps_active_and_inactive_drawing_and_print_selections() {
    use eda_engine::{
        commands::attachments::{Change, Removal},
        publishing::{Book, Drawing},
    };
    use serde_json::json;
    for print in [false, true] {
        let mut e = fixture();
        let a = Drawing::new(e.snapshot(), "A");
        let b = Drawing::new(e.snapshot(), "B");
        let mut book = Book {
            documents: vec![a.clone(), b.clone()],
            ..Default::default()
        };
        if !print {
            book.drawing_output.selected = vec![a.id];
        }
        e.execute(
            e.revision(),
            Command::SetDocumentation { book: json!(book) },
        )
        .unwrap();
        if print {
            apply(
                &mut e,
                Add {
                    generator: Draftsman,
                },
            );
            apply(
                &mut e,
                ConfigurePrint {
                    generator: Draftsman,
                    settings: json!({"drawing":{"document":a.id,"sheets":[],"margin":0.}}),
                },
            );
        }
        for inactive in [false, true] {
            if inactive {
                apply(
                    &mut e,
                    AddJob {
                        name: "Other".into(),
                    },
                );
            }
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("Files.edaproj");
            save_all(&path, e.snapshot()).unwrap();
            let mut owner = Engine::new(load_project(&path).unwrap());
            let remove = |id| Change::Remove {
                items: vec![Removal::review(&path, e.snapshot(), id).unwrap()],
                delete: false,
            };
            let before = fs::read(&path).unwrap();
            for delete in [false, true] {
                let mut change = remove(a.id);
                if let Change::Remove { delete: flag, .. } = &mut change {
                    *flag = delete;
                }
                let err = owner
                    .save_membership(&path, change, |_| Ok(()))
                    .unwrap_err();
                assert!(err.to_string().contains("Fabrication"), "{err:#}");
                assert_eq!(before, fs::read(&path).unwrap());
                assert!(load_project(&path).unwrap().drawings.contains_key(&a.id));
            }
            owner
                .save_membership(&path, remove(b.id), |_| Ok(()))
                .unwrap();
            let reopened = load_project(&path).unwrap();
            assert_eq!(
                Book::read(&reopened).unwrap().documents,
                std::slice::from_ref(&a)
            );
            assert_eq!(reopened.output_job, e.snapshot().output_job);
        }
    }
}

fn scoped(id: Id, edit: Edit) -> Command {
    Command::ForOutputJob {
        job_id: id,
        operation: Box::new(Command::EditOutputs { edit }),
    }
}
#[test]
fn separate_job_files_preserve_identity_and_partial_saves() -> anyhow::Result<()> {
    use eda_engine::commands::attachments::{Addition, Change, Removal};
    let mut e = fixture();
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let path = root.join("local.cfproj");
    save_all(&path, e.snapshot())?;
    let a = e.snapshot().output_job.id;
    let b = e
        .add_document(&path, eda_model::DocumentKind::OutputJob, None, None)?
        .id;
    let name = e.snapshot().output_job.name.clone();
    let stale = e.revision();
    e.execute(
        stale,
        scoped(
            a,
            RenameJob {
                name: "Unsaved".into(),
            },
        ),
    )?;
    assert!(
        e.execute(stale, scoped(b, RenameJob { name: name.clone() }))
            .is_err()
    );
    e.execute(e.revision(), scoped(b, RenameJob { name: name.clone() }))?;
    e.execute(e.revision(), scoped(b, Add { generator: Bom }))?;
    e.execute(e.revision(), scoped(b, SetLinks { links: vec![Bom] }))?;
    e.resolve_pending(&path, &[b], &[], &[(b, "Assembly".into())].into())?;
    assert_eq!(e.dirty_documents().iter().copied().collect::<Vec<_>>(), [a]);
    let saved = load_project(&path)?;
    assert_eq!(saved.output_job.name, name);
    assert_eq!(saved.job(b).unwrap().name, name);
    assert_eq!(saved.manifest.primary_job(), Some(a));
    let view = saved.job_view(b).unwrap();
    assert_eq!(view.jobs().count(), 2);
    assert_eq!(view.job(a), saved.job(a));
    let output = generate(&view, e.revision(), &root.join("output"))?;
    assert_eq!(output.job_file_id, b);
    assert_eq!(output.files[0].path, "PDF.pdf");
    let tip = e.undo_tip().unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tip,
        },
    )?;
    assert!(e.dirty_documents().contains(&b));
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: tip,
        },
    )?;
    assert!(!e.dirty_documents().contains(&b));
    assert_eq!(e.snapshot().output_job.name, "Unsaved");
    let original = fs::read(root.join("Assembly.cfoutjob"))?;
    let mut e = Engine::new(saved);
    e.save_document_as(&path, b, "Packet")?;
    assert_eq!(fs::read(root.join("Assembly.cfoutjob"))?, original);
    let duplicate = Addition::review(&path, root.join("Assembly.cfoutjob"))?;
    assert!(
        e.save_membership(&path, Change::Add(vec![duplicate.clone()]), |_| Ok(()))
            .is_err()
    );
    let remove = |e: &mut Engine, id| -> anyhow::Result<()> {
        let item = Removal::review(&path, e.snapshot(), id)?;
        e.save_membership(
            &path,
            Change::Remove {
                items: vec![item],
                delete: false,
            },
            |_| Ok(()),
        )?;
        Ok(())
    };
    assert!(remove(&mut e, a).is_err());
    remove(&mut e, b)?;
    assert!(
        e.execute(e.revision(), scoped(b, Add { generator: Bom }))
            .is_err()
    );
    e.save_membership(&path, Change::Add(vec![duplicate]), |_| Ok(()))?;
    let mut copy = load_project(&path)?;
    assert_eq!(copy.job(b).unwrap().name, name);
    copy.manifest.documents.reverse();
    save_all(&path, &copy)?;
    assert_eq!(load_project(&path)?.output_job.id, a);
    let mut wrong = copy.job(b).unwrap().clone();
    wrong.id = Id::new_v4();
    let file = root.join("Conflict.cfoutjob");
    fs::write(&file, write_output_job(&wrong)?)?;
    let mut e = Engine::new(load_project(&path)?);
    assert!(
        e.save_membership(
            &path,
            Change::Add(vec![Addition::review(&path, file)?]),
            |_| Ok(())
        )
        .is_err()
    );
    Ok(())
}
#[test]
fn report_template_is_validated_before_install_and_travels_with_the_job() -> anyhow::Result<()> {
    use eda_engine::publishing::bom_pages;
    use eda_model::outputs::{Report, ReportTemplate};
    let mut e = fixture();
    apply(
        &mut e,
        AddJob {
            name: "Assembly".into(),
        },
    );
    apply(&mut e, Add { generator: Bom });
    let template = ReportTemplate {
        source: "Batch.json".into(),
        content: serde_json::from_str(include_str!("../../../docs/examples/assembly-bom.json"))?,
    };
    let report = |t| ConfigureReport {
        generator: Bom,
        report: Report {
            pdf: true,
            template: Some(t),
            designators: vec!["R1".into()],
            ..Default::default()
        },
        flags: vec![],
    };
    apply(&mut e, report(template.clone()));
    let roundtrip = parse_output_job(&write_output_job(&e.snapshot().output_job)?)?;
    assert_eq!(
        roundtrip.report(Bom).unwrap().template.as_ref(),
        Some(&template)
    );
    let pages = bom_pages(e.snapshot())?;
    let svg = &pages[0].svg;
    for expected in [
        "Power IO assembly",
        "Revision: A3",
        "References",
        "Qty",
        "R1",
        "Base design",
    ] {
        assert!(svg.contains(expected), "{expected}");
    }
    assert!(svg.find("References") < svg.find("Qty"));
    assert!(!svg.contains(">C1<"));
    let mut bad = template.clone();
    bad.content.columns[2].field = "Other".into();
    reject(&mut e, report(bad));
    let mut bad = template.clone();
    bad.content.columns.clear();
    reject(&mut e, report(bad));
    let mut bad = template.clone();
    bad.content.title = "A".repeat(65);
    reject(&mut e, report(bad));
    let mut bad = template.clone();
    bad.content.columns[0].heading = "中".into();
    reject(&mut e, report(bad));
    assert_eq!(bom_pages(e.snapshot())?[0].svg, *svg);
    Ok(())
}

#[test]
fn conflicting_secondary_is_quarantined_and_exhaustion_cannot_publish() -> anyhow::Result<()> {
    let mut e = fixture();
    let dir = tempfile::tempdir()?;
    let project = dir.path().join("demo.cfproj");
    save_all(&project, e.snapshot())?;
    let primary = e.snapshot().output_job.id;
    let id = e
        .add_document(
            &project,
            eda_model::DocumentKind::OutputJob,
            Some("Assembly"),
            None,
        )?
        .id;
    e.resolve_pending(&project, &[id], &[], &Default::default())?;
    let mut job = e.snapshot().job(id).unwrap().clone();
    let file = dir.path().join("Assembly.cfoutjob");
    job.layout.as_mut().unwrap().active.id = profile(e.snapshot()).id;
    fs::write(&file, write_output_job(&job)?)?;
    let quarantined = load_project(&project)?;
    assert!(quarantined.unavailable_jobs[&id].contains("Duplicate"));
    assert!(quarantined.job_view(id).is_err());
    assert_eq!(quarantined.output_job.id, primary);
    generate(&quarantined, e.revision(), &dir.path().join("primary"))?;
    let mut full = e.snapshot().clone();
    full.other_jobs.get_mut(&id).unwrap().revision = u64::MAX - 1;
    full.output_job.revision = u64::MAX - 1;
    let mut exhausted = Engine::new(full.clone());
    for job in [primary, id] {
        assert!(
            exhausted
                .execute(
                    exhausted.revision(),
                    scoped(job, RenameJob { name: "End".into() })
                )
                .is_err()
        );
        assert_eq!(exhausted.snapshot(), &full);
    }
    let primary_path = full
        .manifest
        .documents
        .iter()
        .find(|d| d.id == primary)
        .unwrap();
    fs::remove_file(dir.path().join(&primary_path.path))?;
    let missing = load_project(&project)?;
    let report = eda_engine::export::DirectReport {
        generator: Bom,
        report: Default::default(),
        variant: None,
        flags: vec![],
    };
    let direct = report.generate(&missing, e.revision(), &dir.path().join("direct"))?;
    assert!(!direct.job_file_id.is_nil());
    assert_ne!(direct.job_file_id, id);
    Ok(())
}
