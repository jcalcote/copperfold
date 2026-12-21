use eda_engine::{
    Command, Engine,
    library::authoring::mm,
    mechanical::{Layer, Placement, Scene, decode},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, Point, ProjectState,
    project::{AssemblyVariant, PartVariation},
    schematic::StepModel,
};
fn board() -> ProjectState {
    load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn sample() -> StepModel {
    let mut s = eda_engine::fixture::empty_project("Model");
    s.pcb.board.outline = [(0., 0.), (2., 0.), (2., 1.), (0., 1.)]
        .map(|(x, y)| Point::new(mm(x), mm(y)))
        .to_vec();
    let scene = Scene::build(&s, None).unwrap();
    let (contents, _) = scene.step(&s).unwrap();
    StepModel {
        additional_placements: vec![],
        name: "box.stp".into(),
        contents,
        placement: "(offset (xyz 0 0 1.6))(scale (xyz 1 1 1))(rotate (xyz 0 0 0))".into(),
    }
}
#[test]
fn board_solid_roundtrip_and_bad_model_rollback() {
    let model = sample();
    let decoded = decode(&model).unwrap();
    assert_eq!(decoded.solids.len(), 1);
    let mut e = Engine::new(board());
    let fp = e.snapshot().pcb.components[0].footprint_id;
    let rev = e.revision();
    let mut bad = model.clone();
    bad.contents = "broken".into();
    assert!(
        e.execute(
            rev,
            Command::SetStepModel {
                footprint: fp,
                model: Some(bad)
            }
        )
        .is_err()
    );
    assert_eq!(rev, e.revision());
    e.execute(
        rev,
        Command::SetStepModel {
            footprint: fp,
            model: Some(model.clone()),
        },
    )
    .unwrap();
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert!(eda_engine::mechanical::linked(e.snapshot(), fp).is_none());
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    e.execute(
        e.revision(),
        Command::MechanicalRules {
            thickness_um: 2000,
            height_um: 1000,
            clearance_um: 50,
        },
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let s = load_project(&path).unwrap();
    assert_eq!(eda_engine::mechanical::linked(&s, fp), Some(&model));
    let scene = Scene::build(&s, None).unwrap();
    assert_eq!(scene.rules, [2., 1., 0.05]);
    assert_eq!(scene.bounds[0][2], -2.);
    assert!(scene.issues.iter().any(|v| v.contains("height")));
    assert!(
        scene
            .surfaces
            .iter()
            .any(|surf| surf.layer == Layer::Silk && !surf.triangles.is_empty())
    );
    let (exported, approx) = scene.step(&s).unwrap();
    assert!(!approx.is_empty());
    let out = decode(&StepModel {
        additional_placements: vec![],
        contents: exported,
        placement: String::new(),
        ..model
    })
    .unwrap();
    assert_eq!(
        out.solids.len(),
        1 + s
            .pcb
            .components
            .iter()
            .filter(|c| c.footprint_id == fp)
            .count()
    );
}
#[test]
fn rotation_bottom_and_variant_follow_board() {
    let mut s = board();
    let p = Placement::parse("(at (xyz 1 0 0))(rotate (xyz 0 0 90))").unwrap();
    let mut c = s.pcb.components[0].clone();
    c.position = Point::default();
    c.rotation = 90;
    c.bottom = true;
    let [x, y, z] = p.mounted(&c, 1.6, [2., 0., 3.]);
    assert!((x - 2.).abs() < 1e-8 && (y + 25.4).abs() < 1e-8 && (z + 4.6).abs() < 1e-8);
    assert!(Placement::parse("(scale (xyz 1 0 1))").is_err());
    let id = Id::new_v4();
    s.manifest.variants.insert(
        id,
        AssemblyVariant {
            name: "DNP".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                c.source_component_id,
                PartVariation {
                    alternate: None,
                    not_fitted: true,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    let scene = Scene::build(&s, Some(id)).unwrap();
    assert!(!scene.parts[0].fitted);
    assert_eq!(scene.missing() + 1, s.pcb.components.len());
}

#[test]
fn model_checks_report_overlaps_and_omit_unfitted_bodies() {
    let mut s = board();
    let mut c = s.pcb.components[0].clone();
    let fp = c.footprint_id;
    s.footprints
        .footprints
        .iter_mut()
        .find(|x| x.id == fp)
        .unwrap()
        .details
        .step = Some(sample());
    c.designator = "Stacked".into();
    c.id = Id::new_v4();
    c.source_component_id = Id::new_v4();
    s.pcb.components.push(c.clone());
    let scene = Scene::build(&s, None).unwrap();
    assert!(
        scene
            .issues
            .iter()
            .any(|message| message.contains("Stacked"))
    );
    let v = Id::new_v4();
    s.manifest.variants.insert(
        v,
        AssemblyVariant {
            name: "A".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                c.source_component_id,
                PartVariation {
                    alternate: None,
                    not_fitted: true,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    let scene = Scene::build(&s, Some(v)).unwrap();
    assert!(!scene.surfaces.iter().any(|f| f.owner == Some(c.id)));
    assert!(!scene.step(&s).unwrap().0.contains("Stacked"));
    let report = scene.report();
    assert_eq!(
        scene.missing(),
        report["missing_by_package"]
            .as_object()
            .unwrap()
            .values()
            .map(|v| v.as_array().unwrap().len())
            .sum::<usize>()
    );
}

#[test]
fn repeated_step_bodies_roundtrip_clearance_and_export() {
    use eda_engine::{
        kicad_project::convert_project,
        mechanical::{bounds, linked},
    };
    use std::{fs, path::Path};
    let tmp = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for f in fs::read_dir(src).unwrap() {
        let f = f.unwrap();
        fs::copy(f.path(), tmp.path().join(f.file_name())).unwrap();
    }
    let pro = tmp.path().join("Dual.kicad_pro");
    let pcb = pro.with_extension("kicad_pcb");
    let file = tmp.path().join("box.stp");
    let template = fs::read_to_string(&pcb).unwrap();
    let first = "(model box.stp(offset(xyz -4 0 1.6))(rotate(xyz 0 0 90)))";
    let second = "(model box.stp(offset(xyz 4 0 1.6))(rotate(xyz 0 0 90)))";
    let write = |last: &str| {
        fs::write(
            &pcb,
            template.replace("(pad A", &format!("{first}{last}(pad A")),
        )
        .unwrap()
    };
    for bad in [
        "(model other/box.stp)",
        "(model box.stp(scale(xyz 1 0 1)))",
        "(model box.stp(offset(xyz 1 2)))",
        "(model box.stp(rotate(xyz 1 NaN 3)))",
        r#"(model box.stp (offset (xyz 0 1 "2))(offset (xyz 77 66 55")))"#,
        "(model box.stp(offset(xyz 1 2 3))(offset(xyz 1 2 3)))",
        "(model box.stp hide)",
        &second.repeat(64),
    ] {
        write(bad);
        assert!(convert_project(&pro).is_err(), "{bad}");
    }
    write(second);
    let (missing, report) = convert_project(&pro).unwrap();
    assert!(report.notices.iter().any(|n| n.contains("2 occurrences")));
    assert_eq!(Scene::build(&missing, None).unwrap().missing(), 2);
    let model = sample();
    fs::write(&file, &model.contents).unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    let path = tmp.path().join("Native.edaproj");
    save_all(&path, &s).unwrap();
    fs::remove_file(file).unwrap();
    let mut s = load_project(&path).unwrap();
    let fp = s.pcb.components[0].footprint_id;
    let step = linked(&s, fp).unwrap();
    assert_eq!(step.contents, model.contents);
    assert_eq!(step.additional_placements.len(), 1);
    let scene = Scene::build(&s, None).unwrap();
    assert!(scene.issues.is_empty());
    let surfaces: Vec<_> = scene
        .surfaces
        .iter()
        .filter(|s| s.layer == Layer::Body)
        .collect();
    assert_eq!(surfaces.len(), 4);
    let boxes: Vec<_> = surfaces
        .iter()
        .map(|s| bounds(s.triangles.iter().flatten().copied()))
        .collect();
    assert!((boxes[1][0][1] - boxes[0][0][1] - 8.).abs() < 1e-5);
    let (assembly, _) = scene.step(&s).unwrap();
    let result = decode(&StepModel {
        contents: assembly,
        ..sample()
    })
    .unwrap();
    assert_eq!(result.solids.len(), 5);
    for b in &boxes {
        assert!(result.solids.iter().any(|solid| {
            let a = bounds(solid.iter().flatten().copied());
            a.iter()
                .flatten()
                .zip(b.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-5)
        }));
    }
    s.pcb.components[1].bottom = true;
    let flipped = Scene::build(&s, None).unwrap();
    assert!(flipped.parts[1].bounds.unwrap()[1][2] < -1.);
    // A separate single-body neighbor in the gap, then over occurrence two.
    let mut other = s
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == fp)
        .unwrap()
        .clone();
    other.id = Id::new_v4();
    other.details.step = Some(model);
    s.pcb.components[1].footprint_id = other.id;
    s.footprints.footprints.push(other);
    s.pcb.components[1].bottom = false;
    s.pcb.components[1].rotation = 0;
    s.pcb.components[1].position = s.pcb.components[0].position;
    assert!(Scene::build(&s, None).unwrap().issues.is_empty());
    s.pcb.components[1].position.y += mm(4.);
    assert_eq!(Scene::build(&s, None).unwrap().issues.len(), 1);
    let mut engine = Engine::new(s);
    assert!(
        engine
            .execute(
                engine.revision(),
                Command::SetStepModel {
                    footprint: fp,
                    model: None
                }
            )
            .is_err()
    );
}

#[test]
fn repeated_step_in_standalone_package() {
    use std::{fs, path::Path};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/libraries/copperfold-kicad-sample");
    fs::copy(source.join("CF-D2.kicad_sym"), root.join("CF-D2.kicad_sym")).unwrap();
    let name = "CF-AXIAL.kicad_mod";
    let template = fs::read_to_string(source.join(name)).unwrap();
    let resolve = |second: &str| {
        let fields = format!("(model box.stp)(model {second}(offset(xyz 2 0 0)))");
        fs::write(
            root.join(name),
            template.replacen("(pad", &format!("{fields}(pad"), 1),
        )
        .unwrap();
        eda_engine::library::open_source("kicad", root.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
    };
    assert!(resolve("other/box.stp").is_err());
    assert!(
        resolve("box.stp")
            .unwrap()
            .notices
            .iter()
            .any(|s| s.contains("2 occurrences"))
    );
    fs::write(root.join("box.stp"), sample().contents).unwrap();
    assert!(resolve("other/box.stp").is_err());
    let model = resolve("box.stp")
        .unwrap()
        .symbol
        .import
        .unwrap()
        .step_model
        .unwrap();
    assert_eq!(model.additional_placements, ["(offset (xyz 2 0 0))"]);
}
