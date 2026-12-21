use anyhow::Result;
use eda_engine::{
    Command, Engine,
    export::generate,
    fixture,
    job_default::{profiles, read, validate},
    outputs::{Edit, profile},
};
use eda_format::{
    manifest::write_output_job,
    project_io::{load_project, save_all},
};
use eda_model::{
    DocumentKind, Id, OutputJob,
    outputs::{Folder, Generator::*, Grid, Registration},
    project::{AssemblyOutput, FabricationOutput},
    stack::preset,
};
use std::{fs, path::Path};

const LEGACY: &[u8] = include_bytes!("../../../fixtures/power_io_routed/fabrication.edaoutjob");

fn edit(e: &mut Engine, edit: Edit) -> Result<()> {
    e.execute(e.revision(), Command::EditOutputs { edit })?;
    Ok(())
}

fn source() -> Result<OutputJob> {
    let mut j = read(LEGACY)?;
    let mut review = j.clone();
    let mut p = review.layout.take().unwrap().active;
    review.name = "Manufacturing review".into();
    review.drc_enabled = false;
    review.registration = Some(Registration {
        format: Grid::Mm44,
        x2: true,
        ..Default::default()
    });
    review.set_fabrication_enabled(FabricationOutput::DrillGuide, true);
    review.set_assembly_enabled(AssemblyOutput::PlacementMils, true);
    p.rows.push(PickPlace);
    p.publication.reports.insert(PickPlace, Default::default());
    p.id = Id::new_v4();
    p.selected = Id::new_v4();
    p.folders[0].id = p.selected;
    p.folders[0].links = vec![Drill, Gerber];
    let l = j.layout.as_mut().unwrap();
    l.active.folders.push(Folder {
        id: Id::new_v4(),
        name: "Checks".into(),
        manual: true,
        child: "Checks".into(),
        links: vec![Drc],
        pdf: None,
    });
    l.inactive.push((p, review));
    read(write_output_job(&j)?.as_bytes())
}

#[test]
fn detached_adoption_rekeys_all_profiles_and_rebinds_outputs() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("test.edaproj");
    let mut s = load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    s.output_job = Default::default();
    s.manifest
        .documents
        .retain(|d| d.kind != DocumentKind::OutputJob);
    s.manifest.update_membership();
    save_all(&path, &s)?;
    let mut e = Engine::new(s);
    let mut j = source()?;
    let l = j.layout.as_mut().unwrap();
    l.active.all_copper = Some(true);
    assert!(e.add_job_default(&path, j.clone()).is_err());
    assert!(e.pending().is_empty());
    j.layout.as_mut().unwrap().inactive[0].0.all_copper = Some(false);
    let id = e.add_job_default(&path, j.clone())?.id;
    assert_ne!(id, j.id);
    let names = [(id, "Fabrication".into())].into();
    assert!(
        e.resolve_pending(&path, &[id], &[], &Default::default())
            .is_err()
    );
    e.resolve_pending(&path, &[id], &[], &names)?;
    let mut e = Engine::new(load_project(&path)?);
    for ((old, _), (new, job)) in profiles(&j).zip(profiles(&e.snapshot().output_job)) {
        assert_eq!(job.id, id);
        assert_ne!(old.id, new.id);
        assert_ne!(old.selected, new.selected);
        assert_eq!(old.rows, new.rows);
        for (a, b) in old.folders.iter().zip(&new.folders) {
            assert_ne!(a.id, b.id);
            assert_eq!(a.manual, b.manual);
            assert_eq!(a.links, b.links);
            assert_eq!(a.child, b.child);
        }
    }
    let other = e.snapshot().output_job.layout.as_ref().unwrap().inactive[0]
        .0
        .id;
    edit(&mut e, Edit::SelectJob { id: other })?;
    let active = &e.snapshot().output_job;
    assert_eq!(
        active.registration,
        j.layout.as_ref().unwrap().inactive[0].1.registration
    );
    assert!(active.fabrication_enabled(FabricationOutput::DrillGuide));
    assert!(active.assembly_enabled(AssemblyOutput::PlacementMils));
    let out = root.path().join("out");
    fs::create_dir(&out)?;
    fs::write(out.join("sentinel"), b"keep")?;
    let result = generate(e.snapshot(), e.revision(), &out)?;
    assert_eq!(result.validation_status, "not_checked");
    let c = result.container.unwrap();
    assert_eq!(c.sequence, [Drill, Gerber]);
    assert!(out.join(&c.directory).join("plated.drl").is_file());
    assert!(out.join(&c.directory).join("top_copper.gbr").is_file());
    assert_eq!(fs::read(out.join("sentinel"))?, b"keep");
    Ok(())
}

#[test]
fn explicit_and_complete_survive_before_board_then_stack_and_history() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("test.edaproj");
    let mut e = Engine::new(fixture::project_only("Job first"));
    save_all(&path, e.snapshot())?;
    let mut j = source()?;
    let l = j.layout.as_mut().unwrap();
    l.active.all_copper = Some(false);
    l.inactive[0].0.all_copper = Some(true);
    let id = e.add_job_default(&path, j)?.id;
    let out = root.path().join("missing");
    assert_eq!(
        generate(e.snapshot(), e.revision(), &out)
            .unwrap_err()
            .to_string(),
        "Add a PCB to this project first."
    );
    assert!(!out.exists());
    e.resolve_pending(&path, &[id], &[], &[(id, "Fabrication".into())].into())?;
    let mut e = Engine::new(load_project(&path)?);
    edit(
        &mut e,
        Edit::DuplicateJob {
            name: "Copy".into(),
        },
    )?;
    assert_eq!(profile(e.snapshot()).all_copper, Some(false));
    let pcb = e
        .add_document(&path, DocumentKind::Pcb, Some("Board"), None)?
        .id;
    e.resolve_pending(&path, &[pcb], &[], &Default::default())?;
    assert!(e.dirty_documents().contains(&id));
    e.execute(e.revision(), Command::SetStack { stack: preset(4) })?;
    let four = e.snapshot().output_job.clone();
    for (p, j) in profiles(&four) {
        assert_eq!(p.all_copper, Some(j.name == "Manufacturing review"));
        assert_eq!(
            j.gerber_layers
                .iter()
                .filter(|s| s.starts_with("inner_"))
                .count(),
            if j.name == "Manufacturing review" {
                2
            } else {
                0
            }
        );
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )?;
    assert!(
        profiles(&e.snapshot().output_job)
            .all(|(_, j)| !j.gerber_layers.iter().any(|s| s.starts_with("inner_")))
    );
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )?;
    assert_eq!(e.snapshot().output_job.layout, four.layout);
    let subset = root.path().join("subset");
    generate(e.snapshot(), e.revision(), &subset)?;
    assert!(!subset.join("inner_1_copper.gbr").exists());
    let other = profiles(&four)
        .find(|(_, j)| j.name == "Manufacturing review")
        .unwrap()
        .0
        .id;
    edit(&mut e, Edit::SelectJob { id: other })?;
    let full = root.path().join("full");
    generate(e.snapshot(), e.revision(), &full)?;
    assert!(full.join("inner_1_copper.gbr").exists());
    Ok(())
}

#[test]
fn nested_references_and_malformed_settings_cannot_hide_in_inactive_job() -> Result<()> {
    for i in 0..10 {
        let mut j = source()?;
        let (p, other) = &mut j.layout.as_mut().unwrap().inactive[0];
        match i {
            0 => p.copies.push("local.txt".into()),
            1 => other.variant_id = Some(Id::new_v4()),
            2 => {
                p.publication.variants.insert(Gerber, Some(Id::new_v4()));
            }
            3 => p
                .publication
                .reports
                .get_mut(&PickPlace)
                .unwrap()
                .designators
                .push("R1".into()),
            4 => {
                other.extensions.insert(
                    "extension.future".into(),
                    [("include".into(), "1".into())].into(),
                );
            }
            5 => {
                p.rows.push(PcbPrints);
                p.prints.insert(PcbPrints,serde_json::json!({"board":[{"name":"PCB","setup":{"paper":[297,210],"unknown":true}}]}));
            }
            6 => {
                p.rows.push(Draftsman);
                p.prints.insert(
                    Draftsman,
                    serde_json::json!({"drawing":{"document":Id::new_v4(),"sheets":[],"margin":0}}),
                );
            }
            7 => {
                p.rows.push(SchematicPrints);
                p.prints.insert(
                    SchematicPrints,
                    serde_json::json!({"schematic":{"sheets":[Id::new_v4()]}}),
                );
            }
            8 => p.folders.push(Folder {
                manual: false,
                id: Id::new_v4(),
                name: "Hidden".into(),
                child: "../outside".into(),
                links: vec![],
                pdf: Some(Default::default()),
            }),
            _ => p
                .publication
                .reports
                .get_mut(&PickPlace)
                .unwrap()
                .columns
                .push("Bad".into()),
        }
        assert!(read(write_output_job(&j)?.as_bytes()).is_err(), "case {i}");
    }
    let mut j = source()?;
    let p = &mut j.layout.as_mut().unwrap().inactive[0].0;
    p.rows.push(PcbPrints);
    p.prints.insert(PcbPrints,serde_json::json!({"board":[{"name":"PCB","setup":{"paper":[297,210],"layers":["inner_1_copper"]}}]}));
    let raw = write_output_job(&j)?;
    assert!(validate(&read(raw.as_bytes())?, Some(&fixture::project_only("X"))).is_err());
    let duplicate = raw.replace(
        r#"\"reports\":{}"#,
        r#"\"reports\":{\"bom\":{\"designators\":[\"R1\"]}},\"reports\":{}"#,
    );
    assert_ne!(duplicate, raw);
    assert!(read(duplicate.as_bytes()).is_err());
    Ok(())
}

#[test]
fn selected_print_links_only_require_their_actual_source() -> Result<()> {
    for (kind, linked, missing, reason) in [
        (DocumentKind::Schematic, SchematicPrints, PcbPrints, "PCB"),
        (DocumentKind::Pcb, PcbPrints, SchematicPrints, "schematic"),
    ] {
        let root = tempfile::tempdir()?;
        let path = root.path().join("test.edaproj");
        let mut e = Engine::new(fixture::project_only("Default"));
        save_all(&path, e.snapshot())?;
        e.add_document(&path, kind, None, None)?;
        let mut j = read(LEGACY)?;
        j.drill_enabled = false;
        j.drc_enabled = false;
        let p = &mut j.layout.as_mut().unwrap().active;
        p.all_copper = Some(false);
        p.rows.extend([SchematicPrints, PcbPrints, Draftsman]);
        p.selected = Id::new_v4();
        p.folders.push(Folder {
            manual: false,
            id: p.selected,
            name: "Review".into(),
            child: "Printed".into(),
            links: vec![linked],
            pdf: Some(Default::default()),
        });
        e.add_job_default(&path, j)?;
        let out = root.path().join("out");
        generate(e.snapshot(), e.revision(), &out)?;
        let pdf = out.join("Printed/Review.pdf");
        let original = fs::read(&pdf)?;
        assert!(original.starts_with(b"%PDF"));
        for (g, expected) in [(missing, reason), (Draftsman, "drawing")] {
            edit(&mut e, Edit::SetLinks { links: vec![g] })?;
            let error = generate(e.snapshot(), e.revision(), &out)
                .unwrap_err()
                .to_string();
            if g == Draftsman {
                assert!(error.contains(expected), "{error}");
            } else {
                assert_eq!(error, format!("Add a {expected} to this project first."));
            }
            assert_eq!(fs::read(&pdf)?, original);
            assert_eq!(fs::read_dir(out.join("Printed"))?.count(), 2);
        }
    }
    Ok(())
}

#[test]
fn documentation_extensions_check_even_disabled_print_settings() -> Result<()> {
    let mut j = source()?;
    for (raw, expected) in [
        (
            r#"{"drawing_output":{"paper":[100,100],"margin":60},"drawing_pdf":true}"#,
            "Reduce print margins",
        ),
        (
            r#"{"drawing_output":{"paper":[100,100],"margin":50}}"#,
            "Reduce print margins",
        ),
        (
            r#"{"schematic":{"mirror":true,"holes":false,"layers":["top_mask"]}}"#,
            "Remove board settings",
        ),
        (r#"{"board":{"margin":110}}"#, "Reduce print margins"),
        (r#"{"schematic":{"future":true}}"#, "unknown field"),
    ] {
        j.layout.as_mut().unwrap().inactive[0].1.extensions.insert(
            "extension.documentation".into(),
            [("book".into(), serde_json::to_string(raw)?)].into(),
        );
        let error = read(write_output_job(&j)?.as_bytes()).unwrap_err();
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
    Ok(())
}
