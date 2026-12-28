//! Regenerate all STEP inputs from disposable, independently dimensioned outlines.
use eda_engine::{
    Command, Engine,
    fixture::empty_project,
    library::authoring::mm,
    mechanical::{Scene, free_body, free_model},
};
use eda_format::{
    model_codec::{decode_pcb, encode_pcb},
    project_io::{load_project, save_all},
};
use eda_model::{
    Id, Point, ProjectState,
    mechanical::{Clearance, FreeBody, Scope},
};
fn point(x: f64, y: f64) -> Point {
    Point::new(mm(x), mm(y))
}
fn board() -> ProjectState {
    let mut s = empty_project("Housing");
    s.pcb.board.outline = vec![
        point(0., 0.),
        point(20., 0.),
        point(20., 20.),
        point(0., 20.),
    ];
    s
}
fn prism(name: &str, outline: &[(f64, f64)], h: u32) -> FreeBody {
    let mut s = board();
    s.pcb.board.outline = outline.iter().map(|&(x, y)| point(x, y)).collect();
    s.manifest
        .extensions
        .entry("extension.mechanical".into())
        .or_default()
        .insert("ThicknessUm".into(), h.to_string());
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join(format!("{name}.step"));
    std::fs::write(&path, Scene::build(&s, None).unwrap().step(&s).unwrap().0).unwrap();
    free_body(&path, Point::default()).unwrap()
}
fn block(w: f64, d: f64, h: u32) -> FreeBody {
    let (x, y) = (w * 0.5, d * 0.5);
    prism("Plug", &[(-x, -y), (x, -y), (x, y), (-x, y)], h)
}
fn case() -> FreeBody {
    let mut b = prism(
        "Case",
        &[
            (-4., 0.),
            (4., 0.),
            (4., 5.),
            (3., 5.),
            (3., 1.),
            (-3., 1.),
            (-3., 5.),
            (-4., 5.),
        ],
        6000,
    );
    b.rotation_mdeg[0] = 90000;
    b.position.y = mm(-3.);
    b
}
fn rule(limit: i32) -> Clearance {
    Clearance {
        name: "Fit".into(),
        horizontal_um: limit,
        vertical_um: limit,
        ..Default::default()
    }
}
fn scene(s: &ProjectState) -> Scene {
    Scene::build(s, None).unwrap()
}
#[test]
fn slot_contact_crossing_limits_containment_and_overhang() {
    let mut s = board();
    for (a, b, z, x, d, expected) in [
        (case(), block(4., 2., 2000), 2000, 0., 900, "Clear"),
        (case(), block(4., 2., 2000), 2000, 0., 1000, "Clear"),
        (case(), block(4., 2., 2000), 2000, 0., 1100, "Violation"),
        (case(), block(4., 2., 2000), 2000, 1., 0, "Clear"),
        (
            case(),
            block(4., 2., 2000),
            2000,
            1.1,
            0,
            "Violation · overlap",
        ),
        (
            case(),
            block(6.4, 2., 2000),
            2000,
            0.,
            0,
            "Violation · overlap",
        ),
        (
            block(2., 2., 2000),
            block(0.4, 0.4, 400),
            800,
            0.,
            0,
            "Violation · overlap",
        ),
    ] {
        s.pcb.board.assembly.bodies = vec![a, b];
        s.pcb.board.assembly.bodies[1].standoff_um = z;
        s.pcb.board.assembly.bodies[1].position.x = mm(x);
        s.pcb.board.assembly.rules = vec![rule(d)];
        let sc = scene(&s);
        let check = &sc.checks[0];
        assert_eq!(check.result, expected, "{check:?}");
        assert!(check.witness.is_some());
    }
    s.pcb.board.assembly.bodies = vec![case(), block(4., 2., 2000)];
    s.pcb.board.assembly.bodies[1].standoff_um = 2000;
    assert_eq!(scene(&s).checks[0].result, "Clear");
    s.pcb.board.assembly.rules[0].boundary = true;
    assert!(scene(&s).checks[0].annotation().contains("Boundary"));
    assert_eq!(scene(&s).checks[0].result, "Violation · overlap");
    s.pcb.board.assembly.rules[0] = rule(1000);
    s.pcb.board.assembly.bodies[1].standoff_um = 6000;
    s.pcb.board.assembly.bodies[1].position.x = mm(2.);
    assert_eq!(scene(&s).checks[0].result, "Clear");
    s.pcb.board.assembly.rules[0].infinite = true;
    s.pcb.board.assembly.rules[0].vertical_um = -1000;
    assert_eq!(scene(&s).checks[0].result, "Violation");
}
#[test]
fn scopes_stale_ids_exclusions_and_exact_diagonal() {
    let mut s = board();
    let a = block(2., 2., 2000);
    let mut b = block(2., 2., 2000);
    b.position = point(2.3, 2.4);
    b.opacity = 0;
    let c = block(1., 1., 1000);
    let mut exception = rule(-1);
    exception.name = "Exception".into();
    exception.scopes = [Scope::Occurrence(c.id), Scope::Occurrence(a.id)];
    s.pcb.board.assembly.bodies = vec![a, b, c];
    s.pcb.board.assembly.rules = vec![exception, rule(500)];
    let sc = scene(&s);
    assert_eq!(sc.checks[0].result, "Clear");
    assert_eq!(sc.checks[1].result, "Disabled");
    s.pcb.board.assembly.rules[1] = rule(501);
    assert_eq!(scene(&s).checks[0].result, "Violation");
    s.pcb.board.assembly.bodies[2].id = Id::new_v4();
    let sc = scene(&s);
    assert_eq!(sc.checks[1].result, "Violation · overlap");
    assert!(sc.issues.iter().any(|m| m.contains("unresolved")));
    s.pcb.board.assembly.bodies[2].hidden = true;
    assert_eq!(scene(&s).checks[1].result, "Excluded");
    s.pcb.board.assembly.bodies[1].bottom = true;
    assert_eq!(scene(&s).checks[0].result, "Clear");
}
#[test]
fn free_ownership_dirty_history_offline_exchange_and_required_record() -> anyhow::Result<()> {
    let mut e = Engine::new(board());
    let mut b = case();
    b.linked = true;
    b.mirror = [true, false];
    b.bottom = true;
    b.standoff_um = 500;
    for _ in 0..2 {
        e.execute(
            e.revision(),
            Command::FreeBody {
                id: Id::nil(),
                value: Some(Box::new(b.clone())),
            },
        )?;
    }
    let s = e.snapshot();
    assert_eq!(
        e.dirty_documents().iter().copied().collect::<Vec<_>>(),
        vec![s.pcb.id]
    );
    assert!(s.pcb.components.is_empty() && s.pcb.pads.is_empty() && s.pcb.nets.is_empty());
    let id = s.pcb.board.assembly.bodies[0].id;
    assert_ne!(id, s.pcb.board.assembly.bodies[1].id);
    let mut first = s.pcb.board.assembly.bodies[0].clone();
    first.position = point(2., 3.);
    e.execute(
        e.revision(),
        Command::FreeBody {
            id,
            value: Some(Box::new(first.clone())),
        },
    )?;
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })?;
    assert_eq!(
        e.snapshot().pcb.board.assembly.bodies[0].position,
        b.position
    );
    e.execute(e.revision(), Command::Redo { transaction_id })?;
    assert_eq!(
        e.snapshot().pcb.board.assembly.bodies[1].position,
        b.position
    );
    let d = tempfile::tempdir()?;
    let path = d.path().join("assembly.edaproj");
    save_all(&path, e.snapshot())?;
    let s = load_project(&path)?;
    assert_eq!(s.pcb.board.assembly, e.snapshot().pcb.board.assembly);
    let sc = scene(&s);
    let [lo, hi] = sc.parts[0].bounds.unwrap();
    assert!((lo[2] + 7.1).abs() < 0.00001 && (hi[2] + 2.1).abs() < 0.00001);
    for (skip, count) in [(false, 3), (true, 1)] {
        let mut output = b.clone();
        output.contents = sc.step_options(&s, skip)?.0;
        assert_eq!(free_model(&output)?.solids.len(), count);
    }
    let mut doc = encode_pcb(&s.pcb)?;
    let f = doc.streams.get_mut("Board/Data").unwrap()[0]
        .fields
        .iter_mut()
        .find(|f| f.id == 31)
        .unwrap();
    assert!(f.required);
    f.required = false;
    assert!(decode_pcb(&doc).is_err());
    let rev = e.revision();
    first.contents = "invalid".into();
    assert!(
        e.execute(
            rev,
            Command::FreeBody {
                id,
                value: Some(Box::new(first))
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), rev);
    Ok(())
}
#[test]
fn missing_fallback_and_dnp_scope() -> anyhow::Result<()> {
    let mut s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    let c = &s.pcb.components[0];
    let id = c.id;
    let source = c.source_component_id;
    let mut b = block(6., 6., 3000);
    b.position = c.position;
    b.bottom = c.bottom;
    let mut r = rule(0);
    r.scopes = [Scope::Occurrence(b.id), Scope::Occurrence(id)];
    s.pcb.board.assembly.bodies.push(b);
    s.pcb.board.assembly.rules.push(r);
    assert_eq!(scene(&s).checks[0].result, "Unverified");
    s.pcb.board.assembly.rules[0].exclude_missing = true;
    assert_eq!(scene(&s).checks[0].result, "Excluded");
    s.pcb.board.assembly.rules[0].exclude_missing = false;
    s.pcb.board.placement.heights_um.insert(id, 2500);
    let sc = scene(&s);
    assert_eq!(sc.checks[0].result, "Violation · overlap");
    assert!(sc.checks[0].coverage.contains("fallback"));
    assert!(sc.checks[0].annotation().contains("fallback"));
    let v = Id::new_v4();
    s.manifest.variants.insert(
        v,
        eda_model::project::AssemblyVariant {
            name: "Not fitted".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                source,
                eda_model::project::PartVariation {
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
                    not_fitted: true,
                    alternate: None,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    assert!(Scene::build(&s, Some(v))?.checks.is_empty());
    Ok(())
}
#[test]
fn stale_rules_lock_and_skipped_pairs_are_local() -> anyhow::Result<()> {
    let mut s = board();
    let mut a = block(2., 2., 2000);
    let id = a.id;
    let mut exception = rule(-10);
    exception.name = "Disabled for one".into();
    exception.scopes[0] = Scope::Occurrence(id);
    a.locked = true;
    s.pcb.board.assembly.bodies = vec![a.clone(), block(3., 3., 3000), block(1., 1., 1000)];
    let mut e = Engine::new(s);
    let rev = e.revision();
    assert!(
        e.execute(rev, Command::FreeBody { id, value: None })
            .is_err()
    );
    assert_eq!(e.revision(), rev);
    e.execute(
        rev,
        Command::ComponentClearance {
            rules: vec![exception, rule(0)],
        },
    )?;
    let old = scene(e.snapshot());
    assert_eq!(
        old.checks.iter().filter(|c| c.result == "Disabled").count(),
        2
    );
    assert_eq!(old.checks[2].result, "Violation · overlap");
    assert_eq!(old.report()["fitted"], 0);
    assert_eq!(
        old.report()["free_occurrences"].as_array().unwrap().len(),
        3
    );
    a.locked = false;
    e.execute(
        e.revision(),
        Command::FreeBody {
            id,
            value: Some(Box::new(a.clone())),
        },
    )?;
    e.execute(e.revision(), Command::FreeBody { id, value: None })?;
    let transaction_id = e.undo_tip().unwrap();
    assert!(old.step(e.snapshot()).is_err());
    let reopen = decode_pcb(&encode_pcb(&e.snapshot().pcb)?)?;
    assert_eq!(
        reopen.board.assembly.rules[0].scopes[0],
        Scope::Occurrence(id)
    );
    assert!(
        scene(e.snapshot())
            .issues
            .iter()
            .any(|e| e.contains("unresolved"))
    );
    e.execute(e.revision(), Command::Undo { transaction_id })?;
    assert_eq!(scene(e.snapshot()).checks[0].result, "Disabled");
    e.execute(e.revision(), Command::Redo { transaction_id })?;
    e.execute(
        e.revision(),
        Command::FreeBody {
            id: Id::nil(),
            value: Some(Box::new(a)),
        },
    )?;
    assert!(
        scene(e.snapshot())
            .checks
            .iter()
            .all(|c| c.result.starts_with("Violation"))
    );
    Ok(())
}

#[test]
fn independent_zero_axes_and_rotated_crossing() {
    let mut s = board();
    let a = block(8., 1., 1000);
    let mut b = block(8., 1., 1000);
    b.rotation_mdeg[2] = 45000;
    let set = &mut s.pcb.board.assembly;
    set.bodies = vec![a, b];
    set.rules = vec![rule(0)];
    assert_eq!(scene(&s).checks[0].result, "Violation · overlap");
    s.pcb.board.assembly.bodies[1].standoff_um = 1200;
    s.pcb.board.assembly.rules[0].vertical_um = 200;
    assert_eq!(scene(&s).checks[0].result, "Clear");
    s.pcb.board.assembly.rules[0].vertical_um = 201;
    assert_eq!(scene(&s).checks[0].result, "Violation");
    s.pcb.board.assembly.rules[0].vertical_um = 0;
    s.pcb.board.assembly.rules[0].horizontal_um = 500;
    s.pcb.board.assembly.bodies[1].standoff_um = 1000;
    assert_eq!(scene(&s).checks[0].result, "Clear");
    s.pcb.board.assembly.bodies[1].standoff_um = 999;
    assert_eq!(scene(&s).checks[0].result, "Violation · overlap");
}

#[test]
fn stale_scene_rejects_manifest_thickness_variant_and_library_edits() -> anyhow::Result<()> {
    let mut s = board();
    let mut b = block(2., 2., 1000);
    b.bottom = true;
    s.pcb.board.assembly.bodies.push(b);
    let mut e = Engine::new(s);
    let old = scene(e.snapshot());
    let pcb_revision = e.snapshot().pcb.revision;
    e.execute(
        e.revision(),
        Command::MechanicalRules {
            thickness_um: 3000,
            height_um: 0,
            clearance_um: 0,
        },
    )?;
    assert_eq!(pcb_revision, e.snapshot().pcb.revision);
    assert!(old.step(e.snapshot()).is_err());
    assert!(old.step_options(e.snapshot(), true).is_err());
    let fresh = scene(e.snapshot());
    let [lo, hi] = fresh.parts[0].bounds.unwrap();
    assert!((lo[2] + 4.).abs() < 1e-6 && (hi[2] + 3.).abs() < 1e-6);
    fresh.step(e.snapshot())?;

    let mut s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    let v = Id::new_v4();
    s.manifest.variants.insert(
        v,
        eda_model::project::AssemblyVariant {
            name: "Housing".into(),
            description: String::new(),
            vary_paste: false,
            parts: Default::default(),
        },
    );
    let old = Scene::build(&s, Some(v))?;
    s.manifest.variants.get_mut(&v).unwrap().parts.insert(
        s.pcb.components[0].source_component_id,
        eda_model::project::PartVariation {
            not_fitted: true,
            ..Default::default()
        },
    );
    assert!(old.step(&s).is_err());
    let old = scene(&s);
    let id = s.pcb.components[0].footprint_id;
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == id)
        .unwrap();
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("case.step");
    std::fs::write(&file, case().contents)?;
    fp.details.step = Some(eda_engine::mechanical::read(&file)?);
    assert!(old.step(&s).is_err());
    Ok(())
}
