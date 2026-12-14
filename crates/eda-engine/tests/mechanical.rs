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
