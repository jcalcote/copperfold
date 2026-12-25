//! Save disposable M10 test inputs. Output expectations belong in the Python reader.
use eda_engine::{
    Command, Engine,
    active_bom::{self as bom, Edit},
    assembly,
    outputs::Edit::*,
    testpoints::{self, Stage},
    variants,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, ProjectState,
    outputs::Generator::*,
    project::{AssemblyOutput as A, AssemblyVariant, FabricationOutput as F, PartVariation},
};
use std::{env, fs, path::Path};

fn save(root: &Path, name: &str, s: &ProjectState) -> anyhow::Result<()> {
    let dir = root.join(name);
    fs::create_dir(&dir)?;
    let file = dir.join("power_io.cfproj");
    save_all(&file, s)?;
    assert_eq!(load_project(&file)?, *s);
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let dir = env::args_os().nth(1).expect("new scratch folder");
    let root = Path::new(&dir);
    fs::create_dir(root)?;
    let mut s = load_project(Path::new("fixtures/power_io_routed/power_io.edaproj"))?;
    let nets = s.pcb.nets.iter().map(|n| n.id).collect::<Vec<_>>();
    for (stage, bottom) in [(Stage::Fabrication, false), (Stage::Assembly, true)] {
        testpoints::manage(&mut s, &nets, stage, bottom, true)?;
    }
    s.pcb.revision += 1;
    for flag in [A::FabricationTestpoints, A::AssemblyTestpoints] {
        s.output_job.set_assembly_enabled(flag, true);
    }
    for flag in [
        F::DrillDrawingTop,
        F::DrillDrawingBottom,
        F::DrillGuide,
        F::DrillCoordinates,
        F::DrillImperial,
        F::TestCoverage,
        F::IpcNetlist,
    ] {
        s.output_job.set_fabrication_enabled(flag, true);
    }
    save(root, "probe", &s)?;
    for (net, name) in s
        .pcb
        .nets
        .iter_mut()
        .zip(["N/C", "NNAME1", "Long name with spaces"])
    {
        net.name = name.to_owned();
    }
    s.output_job.drc_enabled = false;
    s.pcb.revision += 1;
    save(root, "aliases", &s)?;

    let mut s = load_project(Path::new("fixtures/power_io_routed/power_io.edaproj"))?;
    // A physical bottom part, deliberately unrouted after the move. Assembly only.
    let part = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    part.bottom = true;
    part.rotation = 90.into();
    s.pcb.revision += 1;
    s.output_job.drc_enabled = false;
    s.output_job
        .gerber_layers
        .extend(["top_paste", "bottom_paste"].map(str::to_owned));
    for flag in [
        A::PickPlace,
        A::BillOfMaterials,
        A::BomNotFitted,
        A::PlacementMils,
        A::PlacementCenters,
        A::PlacementPadOne,
        A::FlipBottomY,
        A::AssemblyDrawings,
    ] {
        s.output_job.set_assembly_enabled(flag, true);
    }
    let line = assembly::bill_of_materials(&s)
        .into_iter()
        .find(|l| l.designators.iter().any(|d| d == "R1"))
        .unwrap();
    let mut engine = Engine::new(s.clone());
    for index in 0..2 {
        let mut choice = bom::blank(&line);
        choice.part.manufacturer = "Fixture".into();
        choice.part.mpn = format!("P{}", index + 1);
        choice.part.document = "Test drawing".into();
        choice.part.pin_map_checked = true;
        choice.part.fit_checked = true;
        for edit in [
            Edit::Save {
                index: None,
                choice: Box::new(choice),
            },
            Edit::Approve { index },
        ] {
            engine.execute(
                engine.revision(),
                Command::EditSolutions {
                    design_id: bom::design_id(&line),
                    edit: Box::new(edit),
                },
            )?;
        }
    }
    let mut s = engine.snapshot().clone();
    let find = |n: &str| {
        s.schematic
            .components
            .iter()
            .find(|p| p.designator == n)
            .unwrap()
    };
    let r = find("R1");
    let parts = [
        (
            r.physical_id(),
            PartVariation {
                alternate: Some(variants::alternatives(&s, None, r)[1].clone()),
                ..Default::default()
            },
        ),
        (
            find("D2").physical_id(),
            PartVariation {
                not_fitted: true,
                ..Default::default()
            },
        ),
    ];
    let id = Id::new_v4();
    s.manifest.variants.insert(
        id,
        AssemblyVariant {
            name: "alt".into(),
            description: String::new(),
            parts: parts.into(),
            vary_paste: false,
        },
    );
    let full = Id::new_v4();
    s.manifest.variants.insert(
        full,
        AssemblyVariant {
            name: "full".into(),
            description: String::new(),
            parts: Default::default(),
            vary_paste: true,
        },
    );
    save(root, "base", &s)?;
    s.output_job.variant_id = Some(id);
    s.output_job.revision += 1;
    save(root, "fixed", &s)?;
    s.manifest.variants.get_mut(&id).unwrap().vary_paste = true;
    s.manifest.revision += 1;
    save(root, "alt", &s)?;
    let folder = eda_engine::outputs::profile(&s).selected;
    let mut e = Engine::new(s);
    for edit in [
        Add {
            generator: CopyFiles,
        },
        ConfigureReport {
            generator: PickPlace,
            report: Default::default(),
            flags: vec![
                A::PlacementMils,
                A::PlacementCenters,
                A::PlacementPadOne,
                A::FlipBottomY,
            ],
        },
        ConfigureCopies {
            files: vec!["notes/fab.txt".into()],
        },
        SetLinks {
            links: vec![CopyFiles, Gerber, Drill, Bom, PickPlace],
        },
        AddFolder {
            name: "Manual".into(),
            child: "Manual".into(),
        },
        SetLinks { links: vec![Bom] },
        ManageFolder {
            release_managed: false,
        },
        SelectFolder { id: folder },
    ] {
        e.execute(e.revision(), Command::EditOutputs { edit })?;
    }
    save(root, "job", e.snapshot())?;
    fs::create_dir(root.join("job/notes"))?;
    fs::write(root.join("job/notes/fab.txt"), "Test only")?;
    println!(
        "{}",
        serde_json::json!({"variant":id,"full":full,"job":eda_engine::outputs::profile(e.snapshot()).id})
    );
    Ok(())
}
