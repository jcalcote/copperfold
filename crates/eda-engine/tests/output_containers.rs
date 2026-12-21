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
