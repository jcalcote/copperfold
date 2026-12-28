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
        bindings: vec![],
        assets: vec![],
        missing: false,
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
    assert!(approx.is_empty());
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
    c.rotation = 90.into();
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
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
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
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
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
        "(model box.stp (opacity 1.01))",
        "(model box.stp(scale(xyz 1 0 1)))",
        "(model box.stp(offset(xyz 1 2)))",
        "(model box.stp(rotate(xyz 1 NaN 3)))",
        r#"(model box.stp (offset (xyz 0 1 "2))(offset (xyz 77 66 55")))"#,
        "(model box.stp(offset(xyz 1 2 3))(offset(xyz 1 2 3)))",
        "(model box.stp (hide maybe))",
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
    fs::write(&file, "not STEP").unwrap();
    assert!(convert_project(&pro).is_err());
    let open = model.contents.replace("CLOSED_SHELL(", "OPEN_SHELL(");
    fs::write(&file, &open).unwrap();
    let (surface, report) = convert_project(&pro).unwrap();
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("2 placements") && n.contains("cannot be rendered"))
    );
    let surface_path = tmp.path().join("surface/Surface.cfproj");
    save_all(&surface_path, &surface).unwrap();
    fs::remove_file(&file).unwrap();
    let surface = load_project(&surface_path).unwrap();
    let body = linked(&surface, surface.pcb.components[0].footprint_id).unwrap();
    assert_eq!(body.contents, open);
    assert_eq!(body.additional_placements.len(), 1);
    assert_eq!(Scene::build(&surface, None).unwrap().missing(), 2);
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
    s.pcb.components[1].rotation = 0.into();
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
    assert!(
        resolve("other/box.stp")
            .unwrap()
            .symbol
            .import
            .unwrap()
            .step_model
            .unwrap()
            .assets[0]
            .contents
            .is_none()
    );
    assert!(
        resolve("box.stp")
            .unwrap()
            .notices
            .iter()
            .any(|s| s.contains("2 occurrences"))
    );
    fs::write(root.join("box.stp"), sample().contents).unwrap();
    assert!(
        resolve("other/box.stp")
            .unwrap()
            .symbol
            .import
            .unwrap()
            .step_model
            .unwrap()
            .assets[0]
            .contents
            .is_none()
    );
    fs::create_dir(root.join("unrelated")).unwrap();
    fs::write(root.join("unrelated/case.step"), sample().contents).unwrap();
    for reference in ["${KIPRJMOD}/case.step", "./case.step", "case.step"] {
        let model = resolve(reference)
            .unwrap()
            .symbol
            .import
            .unwrap()
            .step_model
            .unwrap();
        assert!(model.assets[0].contents.is_none());
    }
    let model = resolve("box.stp")
        .unwrap()
        .symbol
        .import
        .unwrap()
        .step_model
        .unwrap();
    assert_eq!(model.additional_placements, ["(offset (xyz 2 0 0))"]);
}

#[test]
fn embedded_library_body_survives_two_overrides_and_reopen() {
    use eda_engine::mechanical::linked;
    let mut s = board();
    let fp = s.pcb.components[0].footprint_id;
    let original = sample();
    let library = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == fp)
        .unwrap();
    library.details.step = Some(original.clone());
    let name = library.name.clone();
    let unrelated = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id != fp)
        .unwrap();
    unrelated.name = name;
    unrelated.details.step = Some(original.clone());
    let other = unrelated.id;
    let mut engine = Engine::new(s);
    let stale = engine.revision();
    for z in [2, 3] {
        let model = StepModel {
            placement: format!("(offset (xyz 0 0 {z}))"),
            ..original.clone()
        };
        engine
            .execute(
                engine.revision(),
                Command::SetStepModel {
                    footprint: fp,
                    model: Some(model.clone()),
                },
            )
            .unwrap();
        assert_eq!(linked(engine.snapshot(), fp), Some(&model));
        assert_eq!(linked(engine.snapshot(), other), Some(&original));
    }
    let revert = || Command::SetStepModel {
        footprint: fp,
        model: None,
    };
    assert!(engine.execute(stale, revert()).is_err());
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let mut engine = Engine::new(load_project(&path).unwrap());
    assert_ne!(linked(engine.snapshot(), fp), Some(&original));
    engine.execute(engine.revision(), revert()).unwrap();
    assert_eq!(linked(engine.snapshot(), fp), Some(&original));
    // A second Revert must not delete the restored asset.
    let _ = engine.execute(engine.revision(), revert());
    assert_eq!(linked(engine.snapshot(), fp), Some(&original));
}

#[test]
fn unavailable_alternate_does_not_export_base_geometry() {
    let mut s = board();
    let c = &s.pcb.components[0];
    let fp = c.footprint_id;
    s.footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == fp)
        .unwrap()
        .details
        .step = Some(sample());
    let id = Id::new_v4();
    s.manifest.variants.insert(
        id,
        AssemblyVariant {
            name: "Alternate".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                c.source_component_id,
                PartVariation {
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
                    alternate: Some(eda_model::project::Alternate {
                        design: Id::new_v4(),
                        manufacturer: "Example".into(),
                        mpn: "ABC".into(),
                        source: "test".into(),
                    }),
                    not_fitted: false,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    let scene = Scene::build(&s, Some(id)).unwrap();
    assert!(scene.parts[0].fitted);
    assert!(scene.parts[0].bounds.is_none());
    assert!(scene.parts[0].model.contains("ABC"));
    assert!(
        !scene
            .step(&s)
            .unwrap()
            .0
            .contains(&format!("'{}'", c.designator))
    );
}

#[test]
fn step_output_never_replaces_files_or_leaves_temporary_siblings() {
    use eda_engine::mechanical::save_new;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.step");
    save_new(&path, "original").unwrap();
    assert!(save_new(&path, "changed").is_err());
    assert!(save_new(&dir.path().join("missing/test.stp"), "changed").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
#[test]
fn repeat_revert_with_primitive() {
    use eda_engine::{library::authoring as lib, mechanical::linked};
    let mut part = lib::blank();
    let fp = part.footprint.id;
    part.symbol
        .import
        .as_mut()
        .unwrap()
        .bodies
        .push(lib::body());
    let initial = sample();
    part.footprint.details.step = Some(initial.clone());
    lib::validate(&part).unwrap();
    let mut s = board();
    s.symbols.symbols.push(part.symbol);
    s.footprints.footprints.push(part.footprint);
    let mut e = Engine::new(s);
    let change = |model| Command::SetStepModel {
        footprint: fp,
        model,
    };
    e.execute(
        e.revision(),
        change(Some(StepModel {
            placement: String::new(),
            ..initial.clone()
        })),
    )
    .unwrap();
    e.execute(e.revision(), change(None)).unwrap();
    assert!(linked(e.snapshot(), fp) == Some(&initial));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    assert!(linked(e.snapshot(), fp) == Some(&initial));
    let _ = e.execute(e.revision(), change(None));
    assert!(
        linked(e.snapshot(), fp) == Some(&initial),
        "second revert deleted embedded model"
    );
}
#[test]
fn copy_then_override() {
    use eda_engine::{library::authoring as lib, mechanical::linked};
    let mut part = lib::blank();
    let fp = part.footprint.id;
    let initial = sample();
    part.footprint.details.step = Some(initial.clone());
    let id = part.symbol.id;
    let mut s = board();
    s.symbols.symbols.push(part.symbol);
    s.footprints.footprints.push(part.footprint);
    let mut e = Engine::new(s);
    let change = |footprint, model| Command::SetStepModel { footprint, model };
    e.execute(
        e.revision(),
        change(
            fp,
            Some(StepModel {
                placement: String::new(),
                ..initial.clone()
            }),
        ),
    )
    .unwrap();
    let mut copy = lib::owned(e.snapshot(), id).unwrap();
    lib::duplicate(&mut copy);
    assert!(copy.footprint.details.step_before_override.is_none());
    copy.symbol.name = "NewCopy".into();
    let new = copy.footprint.id;
    let edited = StepModel {
        placement: "(offset (xyz 3 0 0))".into(),
        ..initial.clone()
    };
    copy.footprint.details.step = Some(edited.clone());
    lib::check_save(e.snapshot(), &copy, None).unwrap();
    e.execute(
        e.revision(),
        Command::SaveCustomPart {
            part: Box::new(copy),
            previous: None,
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        change(
            new,
            Some(StepModel {
                placement: "(offset (xyz 4 0 0))".into(),
                ..initial.clone()
            }),
        ),
    )
    .unwrap();
    e.execute(e.revision(), change(new, None)).unwrap();
    assert_eq!(
        linked(e.snapshot(), new).unwrap().placement,
        edited.placement
    );
}

#[test]
fn replacing_or_removing_an_authored_model_resets_its_override_history() {
    use eda_engine::{library::authoring as lib, mechanical::linked};
    let mut part = lib::blank();
    let fp = part.footprint.id;
    let id = part.symbol.id;
    let model = sample();
    part.footprint.details.step = Some(model.clone());
    let mut s = board();
    s.symbols.symbols.push(part.symbol);
    s.footprints.footprints.push(part.footprint);
    let mut e = Engine::new(s);
    let change = |model| Command::SetStepModel {
        footprint: fp,
        model,
    };
    for replacement in [
        Some(StepModel {
            placement: "(offset (xyz 7 0 0))".into(),
            ..model.clone()
        }),
        None,
    ] {
        e.execute(
            e.revision(),
            change(Some(StepModel {
                placement: String::new(),
                ..model.clone()
            })),
        )
        .unwrap();
        let mut part = lib::owned(e.snapshot(), id).unwrap();
        let previous = part.symbol.import.as_ref().unwrap().revision.clone();
        part.footprint.details.step = replacement.clone();
        e.execute(
            e.revision(),
            Command::SaveCustomPart {
                part: Box::new(part),
                previous: Some(previous),
            },
        )
        .unwrap();
        assert!(e.execute(e.revision(), change(None)).is_err());
        e.execute(e.revision(), change(Some(model.clone())))
            .unwrap();
        e.execute(e.revision(), change(None)).unwrap();
        assert_eq!(linked(e.snapshot(), fp), replacement.as_ref());
    }
}

#[test]
fn isometric_uses_drawing_variant_face_and_linear_paper_scale() {
    use eda_engine::publishing::{Drawing, Kind, Object, pdf};
    let mut s = board();
    let part = s
        .pcb
        .components
        .iter()
        .find(|p| p.designator == "J1")
        .unwrap()
        .clone();
    let variant = Id::new_v4();
    s.manifest.variants.insert(
        variant,
        AssemblyVariant {
            name: "Skip J1".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                part.source_component_id,
                PartVariation {
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
                    alternate: None,
                    not_fitted: true,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    let mut engine = Engine::new(s);
    let mut model = sample();
    model.placement = "(offset (xyz 0 0 6.4))(scale (xyz 1 1 3))(rotate (xyz 0 0 0))".into();
    engine
        .execute(
            engine.revision(),
            Command::SetStepModel {
                footprint: part.footprint_id,
                model: Some(model),
            },
        )
        .unwrap();
    let mut s = engine.snapshot().clone();
    s.output_job.variant_id = Some(variant);
    let mut d = Drawing::new(&s, "Assembly");
    d.variant = None;
    d.refresh(&s);
    let mut o = Object::new(Kind::Isometric, [50., 40.]);
    let id = o.id;
    o.title.template = Some("=ViewSide · =ViewVariantName · =ViewScale".into());
    o.scale = Some(1.);
    d.sheets[0].items.push(o);
    let page = d.render(&s, 0).unwrap();
    let extent = |p: &eda_engine::publishing::Page| {
        let [lo, hi] = p.board_extents[&id];
        [hi[0] - lo[0], hi[1] - lo[1] - 5.]
    };
    let front = extent(&page);
    assert!(page.svg.contains("Front · Base design · 1.000 : 1"));
    assert!(page.svg.contains("missing models"));
    let image = |p: &eda_engine::publishing::Page| {
        p.svg
            .split("base64,")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_string()
    };
    let first = image(&page);
    let (editor, _) = d.editor_layers(&s, 0).unwrap();
    assert_eq!(first, image(&editor));
    assert_eq!(front, extent(&editor));
    let data = pdf(&[page]).unwrap();
    assert_eq!(data, pdf(&[d.render(&s, 0).unwrap()]).unwrap());
    d.sheets[0].items[0].scale = Some(2.);
    let p = d.render(&s, 0).unwrap();
    for (u, v) in front.into_iter().zip(extent(&p)) {
        assert!((2. * u - v).abs() < 1e-6);
    }
    d.sheets[0].items[0].scale = Some(1.);
    d.sheets[0].items[0].iso_variant = Some(variant);
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("Front · Skip J1 · 1.000 : 1"));
    assert_ne!(image(&p), first);
    d.sheets[0].items[0].upright = true;
    let top = d.render(&s, 0).unwrap();
    assert!(top.svg.contains("Top · Skip J1"));
    assert!(extent(&top)[1] > extent(&p)[1]);
    assert!(extent(&top)[0] < extent(&p)[0]);
    d.sheets[0].items[0].iso_variant = Some(Id::new_v4());
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
}

fn sheet() -> StepModel {
    StepModel {
        contents: include_str!("../../../fixtures/mechanical/sheet.step").into(),
        name: "sheet.step".into(),
        placement: String::new(),
        additional_placements: vec!["(offset (xyz 0 0 2))".into()],
        ..Default::default()
    }
}

#[test]
fn trimmed_sheet_is_never_a_solid() {
    let model = sheet();
    let mesh = decode(&model).unwrap();
    assert!(mesh.preview_only() && mesh.solids.is_empty());
    assert!(mesh.package_step("sheet").is_err());
    assert_eq!(mesh.surface_faces, 1);
    assert_eq!(mesh.bounds(), [[-3., -2., 1.], [3., 2., 1.]]);
    let area: f64 = mesh
        .meshes()
        .flatten()
        .map(|[a, b, c]| ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) / 2.)
        .sum();
    assert!((area - 20.).abs() < 1e-6);
    let changed = |from: &str, to: &str| StepModel {
        contents: model.contents.replace(from, to),
        ..model.clone()
    };
    assert_eq!(
        decode(&changed(".MILLI.", ".CENTI.")).unwrap().bounds(),
        [[-30., -20., 10.], [30., 20., 10.]]
    );
    assert!(
        decode(&changed("OPEN_SHELL", "CLOSED_SHELL"))
            .unwrap()
            .preview_only()
    );
    for bad in [
        changed("OPEN_SHELL", "UNSUPPORTED_SHELL"),
        changed("(#7)", "(#7,#7)"),
        changed("(#7)", "(#404)"),
        changed("FACE_BOUND(", "UNSUPPORTED_BOUND("),
        changed("DATA;", "DATA;#1000=MANIFOLD_SOLID_BREP('',#6);"),
        changed("DATA;", "DATA;#1000=ADVANCED_FACE('',(#8),#10,.T.);"),
    ] {
        assert!(decode(&bad).is_err());
    }
    let mut mixed = sample();
    mixed.contents = mixed.contents.replace(
        "DATA;",
        "DATA;#999999=SHELL_BASED_SURFACE_MODEL('',(#999998));",
    );
    assert!(decode(&mixed).is_err());
}

#[test]
fn repeated_sheet_migration_and_alignment_history() {
    use eda_engine::{
        kicad_project::convert_project,
        mechanical::{linked, measure::closest},
    };
    use std::{fs, path::Path};
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("input");
    fs::create_dir(&src).unwrap();
    for f in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))
        .unwrap()
    {
        let f = f.unwrap();
        fs::copy(f.path(), src.join(f.file_name())).unwrap();
    }
    let pro = src.join("Dual.kicad_pro");
    let pcb = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&pcb).unwrap();
    let write = |models: &str| {
        fs::write(&pcb, template.replace("(pad A", &format!("{models}(pad A"))).unwrap()
    };
    fs::write(src.join("sheet.step"), sheet().contents).unwrap();
    fs::write(src.join("solid.step"), sample().contents).unwrap();
    for bad in [
        "(model sheet.step hide (hide no))",
        "(model sheet.step (opacity -1))",
        "(model solid.step)(model sheet.step (opacity NaN))(model missing.step)",
    ] {
        write(bad);
        assert!(convert_project(&pro).is_err());
    }
    write("(model sheet.step)(model sheet.step(offset(xyz 0 0 2)))");
    let (state, review) = convert_project(&pro).unwrap();
    for reference in ["D1", "D2"] {
        assert!(
            review
                .notices
                .iter()
                .any(|n| n.contains(reference) && n.contains("Surface preview only")),
            "{:?}",
            review.notices
        );
    }
    let path = tmp.path().join("native/Panel.cfproj");
    save_all(&path, &state).unwrap();
    fs::remove_dir_all(src).unwrap();
    let moved = tmp.path().join("moved");
    fs::rename(path.parent().unwrap(), &moved).unwrap();
    let path = moved.join("Panel.cfproj");
    let state = load_project(&path).unwrap();
    let fp = state.pcb.components[0].footprint_id;
    let original = linked(&state, fp).unwrap().clone();
    assert_eq!(original, sheet());
    let scene = Scene::build(&state, None).unwrap();
    let report = scene.report();
    assert_eq!(report["preview_only"], 2);
    assert_eq!(report["preview_only_occurrences"], 4);
    assert_eq!(report["solid_components"], 0);
    assert_eq!(report["solid_coverage_complete"], false);
    assert_eq!(scene.missing(), 0);
    let bodies = scene
        .surfaces
        .iter()
        .filter(|s| s.layer == Layer::Body)
        .collect::<Vec<_>>();
    let [a, b] = closest(&bodies[0].triangles, &bodies[1].triangles).unwrap();
    assert!((b[2] - a[2] - 2.).abs() < 0.001);
    let mut engine = Engine::new(state);
    let apply = |e: &mut Engine, model| {
        e.execute(
            e.revision(),
            Command::SetStepModel {
                footprint: fp,
                model,
            },
        )
    };
    assert!(apply(&mut engine, Some(sample())).is_err());
    let mut aligned = original.clone();
    aligned.placement = "(offset (xyz 1 0 5))(scale (xyz 2 1 1))(rotate (xyz 0 0 90))".into();
    apply(&mut engine, Some(aligned.clone())).unwrap();
    let tx = engine.undo_tip().unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(linked(engine.snapshot(), fp), Some(&original));
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert_eq!(linked(engine.snapshot(), fp), Some(&aligned));
    save_all(&path, engine.snapshot()).unwrap();
    let state = load_project(&path).unwrap();
    assert_eq!(linked(&state, fp), Some(&aligned));
    let revised = Scene::build(&state, None).unwrap();
    for (was, now) in scene.parts.iter().zip(&revised.parts) {
        assert_eq!(was.occurrences[1], now.occurrences[1]);
        let [lo, hi] = now.occurrences[0];
        assert!(
            (hi[0] - lo[0] - 12.).abs() < 0.001
                && (hi[1] - lo[1] - 4.).abs() < 0.001
                && (hi[2] - 6.).abs() < 0.001
        );
    }
    apply(&mut engine, None).unwrap();
    assert_eq!(linked(engine.snapshot(), fp), Some(&original));
}

#[test]
fn sheets_are_omitted_even_when_scaled_and_mounted_on_back() {
    let mut state = board();
    let mut c = state.pcb.components[0].clone();
    let mut fp = state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == c.footprint_id)
        .unwrap()
        .clone();
    state.pcb.components.truncate(1);
    let mut preview = sheet();
    preview.placement = "(scale (xyz 2 1 1))".into();
    fp.id = Id::new_v4();
    fp.details.step = Some(preview);
    c.footprint_id = fp.id;
    c.id = Id::new_v4();
    c.designator = "Sheet1".into();
    c.bottom = true;
    state.footprints.footprints.push(fp.clone());
    state.pcb.components.push(c.clone());
    fp.id = Id::new_v4();
    fp.details.step = Some(sample());
    c.footprint_id = fp.id;
    c.id = Id::new_v4();
    c.designator = "Solid1".into();
    state.footprints.footprints.push(fp);
    state.pcb.components.push(c);
    for _ in 0..2 {
        state.pcb.components.reverse();
        let scene = Scene::build(&state, None).unwrap();
        assert_eq!(scene.missing(), 1);
        assert_eq!(scene.report()["solid_components"], 1);
        let preview = scene.previews().next().unwrap();
        assert_eq!(preview.bounds.unwrap()[0][2], -scene.rules[0] - 3.);
        let (contents, facets) = scene.step(&state).unwrap();
        assert!(scene.export_summary(facets.len()).contains("Sheet1 ×2"));
        assert!(
            scene
                .export_summary(facets.len())
                .contains("Omitted 2 preview-only surface placements (")
        );
        assert!(!contents.contains("Sheet1") && !contents.contains("SHELL_BASED_SURFACE_MODEL"));
        assert_eq!(
            decode(&StepModel {
                contents,
                ..sample()
            })
            .unwrap()
            .solids
            .len(),
            2
        );
    }
}

#[test]
fn surface_in_geometric_set_blocks_sheet_preview_and_solid_export() {
    for (mut asset, representation, axis) in [
        (sheet(), "MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(", "#11"),
        (sample(), "ADVANCED_BREP_SHAPE_REPRESENTATION('',(", "#12"),
    ] {
        assert!(asset.contents.contains(representation));
        let base = asset
            .contents
            .replace(representation, &format!("{representation}#999,"));
        let with_member = |member: &str| {
            base.replace(
                "DATA;",
                &format!(
                    "DATA;
#999=GEOMETRIC_SET('',(#998));
#998={member};
#997=PLANE('',{axis});
#996=CARTESIAN_POINT('',(0.,0.,0.));
#995=CARTESIAN_POINT('',(1.,0.,0.));
#994=POLYLINE('',(#996,#995));
#993=COMPOSITE_CURVE_SEGMENT(.CONTINUOUS.,.T.,#994);"
                ),
            )
        };
        asset.contents = with_member("COMPOSITE_CURVE('',(#993),.F.)");
        let model = decode(&asset).unwrap();
        assert_eq!(model.preview_only(), axis == "#11");
        asset.contents =
            with_member("RECTANGULAR_TRIMMED_SURFACE('',#997,100.,110.,200.,220.,.T.,.T.)");
        let error = decode(&asset).err().unwrap().to_string();
        assert!(
            error.contains("RECTANGULAR_TRIMMED_SURFACE") && error.contains("geometric set"),
            "{error}"
        );
        let mut state = board();
        state.pcb.components.truncate(1);
        let fp = state.pcb.components[0].footprint_id;
        state
            .footprints
            .footprints
            .iter_mut()
            .find(|f| f.id == fp)
            .unwrap()
            .details
            .step = Some(asset);
        let scene = Scene::build(&state, None).unwrap();
        assert_eq!(scene.report()["solid_coverage_complete"], false);
        assert_eq!(scene.missing(), 1);
        let (contents, faceted) = scene.step(&state).unwrap();
        assert!(faceted.is_empty());
        assert_eq!(
            decode(&StepModel {
                contents,
                ..sample()
            })
            .unwrap()
            .solids
            .len(),
            1
        );
    }
}

fn embedded_step(name: &str, text: &str) -> String {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD
        .encode(zstd::stream::encode_all(text.as_bytes(), 1).unwrap());
    format!(
        "(file(name {name})(type model)(data |{}\n {}|)(checksum abc))",
        &encoded[..20],
        &encoded[20..]
    )
}

#[test]
fn mixed_bodies_offline_edit_export_and_visibility() {
    use eda_engine::{kicad_project::convert_project, mechanical::linked};
    use std::{fs, path::Path};
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("src");
    for sub in ["a", "b"] {
        fs::create_dir_all(input.join(sub)).unwrap();
    }
    for file in
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))
            .unwrap()
    {
        let f = file.unwrap();
        fs::copy(f.path(), input.join(f.file_name())).unwrap();
    }
    let pro = input.join("Dual.kicad_pro");
    let pcb = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&pcb).unwrap();
    fs::write(input.join("a/case.step"), sample().contents).unwrap();
    fs::write(input.join("b/case.step"), sheet().contents).unwrap();
    let declarations = r#"(model missing.stp(offset(xyz -4 1 2)))
        (model a/case.step(opacity 0.5))
        (model b/case.step(opacity 0.3))
        (model b/case.step(opacity 0.8)(offset(xyz 0 0 2)))
        (model a/case.step hide(opacity 0.5)(offset(xyz 5 0 1)))
        (model kicad-embed://case.step(hide yes)(opacity 0))
        (embedded_files(file(name case.step)(type model)(checksum abc)))"#;
    let embedded = embedded_step("case.step", &sample().contents);
    let extra = "(file(name ignored.step)(type model)(data |invalid|))";
    let text = template
        .replace("(pad A", &format!("{declarations}(pad A"))
        .replacen(
            "(kicad_pcb",
            &format!("(kicad_pcb (embedded_files {embedded} {extra})"),
            1,
        );
    fs::write(&pcb, text.replacen("(checksum abc)", "(checksum xyz)", 1)).unwrap();
    assert!(convert_project(&pro).is_err());
    fs::write(&pcb, &text).unwrap();
    let (state, review) = convert_project(&pro).unwrap();
    assert!(
        review
            .notices
            .iter()
            .any(|n| n.contains("D2") && n.contains("Hidden"))
    );
    let (loose, _) = convert_project(&pcb).unwrap();
    assert_eq!(
        Scene::build(&loose, None).unwrap().report()["solid_occurrences"],
        2
    );
    let path = dir.path().join("project/Dual.cfproj");
    save_all(&path, &state).unwrap();
    fs::remove_dir_all(input).unwrap();
    let state = load_project(&path).unwrap();
    let fp = state.pcb.components[0].footprint_id;
    let original = linked(&state, fp).unwrap().clone();
    assert_eq!(original.count(), 6);
    assert_eq!(original.assets.len(), 3);
    assert!(original.missing);
    assert_eq!(
        original.assets[2].contents.as_ref().unwrap(),
        &sample().contents
    );
    let scene = Scene::build(&state, None).unwrap();
    let report = scene.report();
    for (key, n) in [
        ("attachments", 3),
        ("declared_occurrences", 12),
        ("missing", 2),
        ("hidden_occurrences", 4),
        ("solid_occurrences", 2),
        ("preview_only_occurrences", 4),
        ("preview_only", 0),
        ("components_with_previews", 2),
        ("partial_solid_components", 2),
    ] {
        assert_eq!(report[key], n, "{key}");
    }
    assert_eq!(report["solid_coverage_complete"], false);
    let export = |s: &ProjectState| {
        let (contents, _) = Scene::build(s, None).unwrap().step(s).unwrap();
        assert!(!contents.contains("SHELL_BASED_SURFACE_MODEL"));
        decode(&StepModel {
            contents,
            ..sample()
        })
        .unwrap()
        .solids
        .len()
    };
    assert_eq!(export(&state), 3);
    let summary = scene.export_summary(0);
    assert!(summary.contains("Omitted 4 preview-only surface placements"));
    assert!(summary.contains("D1 ×2") && summary.contains("D2 ×2"));
    assert!(!summary.contains("preview-only component"));
    for part in &scene.parts {
        let b = &part.bodies;
        assert_eq!(b[0].placement.offset, [-4., 1., 2.]);
        assert_eq!(b[1].name, "a/case.step");
        assert_eq!(b[2].name, "b/case.step");
        assert_eq!((b[2].opacity, b[3].opacity), (0.3, 0.8));
        assert_eq!(b[1].asset, b[4].asset);
        assert!(b[4].hidden && b[4].bounds.is_some());
        assert_eq!(b[5].opacity, 0.);
        assert!(part.missing());
    }
    let mut engine = Engine::new(state);
    let apply = |e: &mut Engine, model| {
        e.execute(
            e.revision(),
            Command::SetStepModel {
                footprint: fp,
                model,
            },
        )
    };
    assert!(apply(&mut engine, Some(sample())).is_err());
    let mut draft = original.clone();
    draft.binding_mut(4).hidden = false;
    draft.binding_mut(5).hidden = false;
    draft.additional_placements[2] = "(offset (xyz 3 1 2))".into();
    draft.replace_asset(0, sample());
    draft.replace_asset(3, sample());
    assert_ne!(draft.binding(3).asset, draft.binding(2).asset);
    apply(&mut engine, Some(draft.clone())).unwrap();
    let tx = engine.undo_tip().unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(linked(engine.snapshot(), fp), Some(&original));
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    save_all(&path, engine.snapshot()).unwrap();
    let state = load_project(&path).unwrap();
    assert_eq!(linked(&state, fp), Some(&draft));
    assert_eq!(export(&state), 11);
    for part in Scene::build(&state, None).unwrap().parts {
        assert_eq!(part.bodies[4].opacity, 0.5);
        assert_eq!(part.bodies[3].placement.offset, [3., 1., 2.]);
        assert_eq!(part.bodies[2].placement.offset, [0.; 3]);
        assert_eq!(part.previews(), 1);
    }
    for i in 0..draft.count() {
        draft.binding_mut(i).hidden = true;
    }
    apply(&mut engine, Some(draft)).unwrap();
    let hidden = Scene::build(engine.snapshot(), None).unwrap();
    assert!(
        hidden
            .parts
            .iter()
            .all(|p| p.bounds.is_none() && !p.missing())
    );
    assert_eq!(hidden.report()["solid_coverage_complete"], false);
    assert_eq!(hidden.report()["hidden_occurrences"], 12);
    assert_eq!(export(engine.snapshot()), 1);
    apply(&mut engine, None).unwrap();
    assert_eq!(linked(engine.snapshot(), fp), Some(&original));
}

#[test]
fn library_embedded_scope_and_disallowed_paths() {
    use eda_engine::kicad_project::convert_selection;
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Test.pretty");
    fs::create_dir(&root).unwrap();
    let path = root.join("CF-AXIAL.kicad_mod");
    let template =
        include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-AXIAL.kicad_mod");
    let outside = dir.path().join("secret.step");
    fs::write(&outside, sample().contents).unwrap();
    fs::write(root.join("case.step"), sample().contents).unwrap();
    let convert = |files: &str| {
        fs::write(&path,template.replacen("(pad",&format!("(model kicad-embed://case.step)(model case.step)(model \"{}\")(embedded_files {files})(pad",outside.display().to_string().replace('\\', r"\\")),1)).unwrap();
        convert_selection(None, false, std::slice::from_ref(&path))
    };
    let embedded = embedded_step("case.step", &sheet().contents);
    assert!(convert(&embedded.repeat(2)).is_err());
    let oversized = embedded_step("case.step", &" ".repeat(32 * 1024 * 1024 + 1));
    assert!(convert(&oversized).is_err());
    assert!(convert("(file(name case.step)(type model)(data |KLUv|))").is_err());
    let (s, r) = convert(&embedded).unwrap();
    let m = s.footprints.footprints[0].details.step.as_ref().unwrap();
    assert_eq!(m.contents, sheet().contents);
    assert_eq!(m.assets[0].contents, Some(sample().contents));
    assert!(m.assets[1].contents.is_none());
    assert!(!format!("{:?}", r.notices).contains(dir.path().to_str().unwrap()));
}

#[test]
fn legacy_bindings_and_aggregate_step_limits() {
    use eda_engine::mechanical::step_bodies;
    let old = sheet();
    let json = serde_json::to_value(&old).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 4);
    let mut m: StepModel = serde_json::from_value(json).unwrap();
    for b in step_bodies(&m).unwrap() {
        assert!(b.opacity == 1. && !b.hidden && b.asset == 0);
    }
    m.replace_asset(0, sample());
    assert_eq!(m.binding(1).asset, 0);
    assert_eq!(m.asset(0).unwrap().1, Some(old.contents.as_str()));
    m.assets[0].contents = Some(" ".repeat(32 * 1024 * 1024));
    m.binding_mut(0).hidden = true;
    assert!(
        step_bodies(&m)
            .err()
            .unwrap()
            .to_string()
            .contains("32 MiB")
    );
    m.assets[0].contents = None;
    m.binding_mut(1).asset = 4;
    assert!(step_bodies(&m).is_err());
}

#[test]
fn legacy_8bit_step_preserves_exact_bytes_without_guessing_text_encoding() {
    use eda_engine::mechanical::{linked, read, step_bytes};
    let input = tempfile::tempdir().unwrap();
    let path = input.path().join("vendor.step");
    let mut original = sample().contents.into_bytes();
    let at = original.windows(5).position(|s| s == b"'PCB'").unwrap() + 1;
    original[at] = 0xf9;
    std::fs::write(&path, &original).unwrap();
    let m = read(&path).unwrap();
    let mut state = board();
    let id = state.pcb.components[0].footprint_id;
    state
        .footprints
        .footprints
        .iter_mut()
        .find(|fp| fp.id == id)
        .unwrap()
        .details
        .step = Some(m);
    let native = input.path().join("saved/Board.cfproj");
    save_all(&native, &state).unwrap();
    std::fs::remove_file(&path).unwrap();
    let state = load_project(&native).unwrap();
    assert_eq!(
        step_bytes(&linked(&state, id).unwrap().contents)
            .unwrap()
            .as_ref(),
        original
    );
    let scene = Scene::build(&state, None).unwrap();
    assert_eq!(scene.parts[0].solids(), 1);
    let (contents, approximated) = scene.step(&state).unwrap();
    let instances = scene.parts.iter().filter(|p| p.footprint == id).count();
    assert_eq!(approximated.len(), instances);
    assert_eq!(
        decode(&StepModel {
            contents,
            ..sample()
        })
        .unwrap()
        .solids
        .len(),
        instances + 1
    );
}

fn wrl(nodes: &str) -> StepModel {
    StepModel {
        name: "scene.wrl".into(),
        contents: format!("#VRML V2.0 utf8\n{nodes}"),
        ..Default::default()
    }
}

#[test]
fn vrml_geometry_transforms_materials_and_winding() {
    let source = wrl(r#"Group { children [
        DEF part Shape { appearance Appearance { material DEF matte Material { diffuseColor 1 0 0 transparency 0.25 } }
            geometry Box {size 2 1 1} }
        Transform { translation 3 0 0 children Transform { center 1 0 0 scale 2 1 1 rotation 0 0 1 1.5707963267948966 children USE part } }
        Shape { appearance Appearance { material USE matte }
            geometry IndexedFaceSet { ccw FALSE colorPerVertex FALSE
            color Color { color [0 1 0,0 0 1] } colorIndex [1 0]
            coord Coordinate {point [0 0 0,1 0 0,1 1 0,0 1 0,2 0 0]}
            coordIndex [0 1 2 3 -1,1 4 2] }}
    ]}"#);
    let decoded = decode(&source).unwrap();
    assert!(decoded.preview_only() && decoded.solids.is_empty());
    assert_eq!(
        decoded.meshes().map(Vec::len).collect::<Vec<_>>(),
        [24, 2, 1]
    );
    assert_eq!(decoded.style(0), (Some([255, 0, 0]), 0.75));
    assert_eq!(decoded.style(1), (Some([0, 0, 255]), 0.75));
    assert_eq!(decoded.style(2), (Some([0, 255, 0]), 0.75));
    let bounds = decoded.bounds();
    assert!((bounds[1][0] - 4.5 * 2.54).abs() < 1e-9);
    assert!((bounds[0][1] + 4. * 2.54).abs() < 1e-9);
    for &[a, b, c] in decoded.meshes().skip(1).flatten() {
        assert!((b[0] - a[0]) * (c[1] - a[1]) < (c[0] - a[0]) * (b[1] - a[1]));
    }
    let concave = wrl(
        "Shape {geometry IndexedFaceSet { convex FALSE coord Coordinate {point [0 0 0,2 0 0,2 2 0,1 1 0,0 2 0]} coordIndex [0 1 2 3 4 -1] }}",
    );
    assert_eq!(decode(&concave).unwrap().meshes().next().unwrap().len(), 3);
    for (kind, n) in [
        ("Box", 12),
        ("Sphere", 960),
        ("Cone", 64),
        ("Cylinder", 128),
    ] {
        let shape = wrl(&format!("Shape {{ geometry {kind} {{}} }}"));
        let mesh = decode(&shape).unwrap();
        assert_eq!(mesh.meshes().next().unwrap().len(), n);
        assert_eq!(mesh.bounds(), [[-2.54; 3], [2.54; 3]]);
    }
}

#[test]
fn vrml_invalid_scenes_and_expansion_limits() {
    for bad in [
        "Group {children [USE missing]}",
        "DEF x Group {children [USE x]}",
        "Shape {geometry Box {size NaN 1 1}}",
        "Shape {geometry IndexedFaceSet {coord Coordinate {point [0 0 0,1 1 0,2 2 0]} coordIndex [0 1 2]}}",
        "Shape {geometry IndexedFaceSet {coord Coordinate {point [0 0 0]} coordIndex [0 0 0 0]}}",
        "Shape {geometry IndexedFaceSet {coord Coordinate {point [0 0 0]} coordIndex [0 1 2]}}",
        "Shape {geometry Sphere { radius -1 }}",
        "Shape {geometry Box {}} Script {url \"javascript:ignored\"}",
        "Shape {geometry Box {}} Inline {url \"https://invalid.test/body\"}",
        "Shape {geometry Box {}} Shape {geometry Cylinder {",
    ] {
        assert!(decode(&wrl(bad)).is_err(), "{bad}");
    }
    let deep = format!(
        "{}Shape {{geometry Box {{}}}}{}",
        "Group {children ".repeat(48),
        "}".repeat(48)
    );
    assert!(
        decode(&wrl(&deep))
            .err()
            .unwrap()
            .to_string()
            .contains("depth")
    );
    let mut medium = wrl(&format!(
        "DEF x Shape {{geometry Sphere {{}}}} {}",
        "USE x ".repeat(9)
    ));
    medium.additional_placements = vec![String::new(); 51];
    assert!(decode(&medium).is_ok());
    medium.additional_placements.push(String::new());
    assert!(
        decode(&medium)
            .err()
            .unwrap()
            .to_string()
            .contains("mesh limit")
    );
    let big = wrl(&format!(
        "DEF x Shape {{geometry Sphere {{}}}} {}",
        "USE x ".repeat(208)
    ));
    assert!(
        decode(&big)
            .err()
            .unwrap()
            .to_string()
            .contains("triangle count")
    );
}

#[test]
fn vrml_authorized_local_embedded_missing_and_offline_exchange() {
    use eda_engine::{
        kicad_project::convert_project,
        mechanical::{linked, step_bodies},
    };
    use std::{fs, path::Path};
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("src");
    fs::create_dir(&input).unwrap();
    for file in
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))
            .unwrap()
    {
        let f = file.unwrap();
        fs::copy(f.path(), input.join(f.file_name())).unwrap();
    }
    let pro = input.join("Dual.kicad_pro");
    let board = pro.with_extension("kicad_pcb");
    let source = wrl(
        "Shape { appearance Appearance {material Material {diffuseColor 0 1 0 transparency 0.5} texture ImageTexture {url \"other.png\"}} geometry Box {}}",
    );
    let invalid = wrl("Shape {geometry Box {}} Shape {geometry Extrusion {}}");
    fs::write(input.join("case.wrl"), &source.contents).unwrap();
    fs::write(input.join("case.step"), sample().contents).unwrap();
    fs::write(input.join("unsupported.wrl"), &invalid.contents).unwrap();
    let mut extra = embedded_step(
        "case.wrl",
        &wrl("Shape { geometry Sphere { radius 2 }}").contents,
    );
    extra = format!(
        r#"(model case.wrl(opacity 0.5)(scale(xyz 2 1 1))(rotate(xyz 0 0 90)))
        (model case.wrl hide)
        (model kicad-embed://case.wrl)
        (model missing.wrl)
        (model https://invalid.test/no.wrl)
        (model unsupported.wrl)
        (embedded_files {extra})"#
    );
    let template = fs::read_to_string(&board)
        .unwrap()
        .replace("(pad A", &format!("{extra}(pad A"));
    fs::write(&board, template).unwrap();
    let (state, report) = convert_project(&pro).unwrap();
    assert!(report.notices.iter().any(|n| n.contains("Extrusion")));
    let id = state.pcb.components[0].footprint_id;
    let old = linked(&state, id).unwrap().clone();
    let original = step_bodies(&old).unwrap();
    assert_eq!(old.contents, source.contents);
    assert_eq!(
        old.assets.last().unwrap().contents.as_deref(),
        Some(invalid.contents.as_str())
    );
    assert!(
        original[0]
            .note
            .as_deref()
            .unwrap()
            .contains("textures ignored")
    );
    assert_eq!(original[1].asset, 0);
    assert!(original[1].hidden);
    assert_eq!(
        original[2].model.as_ref().unwrap().bounds(),
        [[-5.08; 3], [5.08; 3]]
    );
    assert_eq!(original[3].disposition, "missing");
    assert_eq!(original[4].disposition, "location denied");
    assert!(original[5].model.is_none());
    fs::write(
        input.join("case.wrl"),
        wrl("Shape {geometry Cone {}}").contents,
    )
    .unwrap();
    let changed = convert_project(&board).unwrap().0;
    let other =
        step_bodies(linked(&changed, changed.pcb.components[0].footprint_id).unwrap()).unwrap();
    assert_ne!(original[0].sha256, other[0].sha256);
    let path = dir.path().join("offline/Dual.cfproj");
    save_all(&path, &state).unwrap();
    fs::remove_dir_all(input).unwrap();
    let s = load_project(&path).unwrap();
    assert_eq!(linked(&s, id), Some(&old));
    let scene = Scene::build(&s, None).unwrap();
    assert!(
        scene
            .parts
            .iter()
            .all(|p| p.solids() == 0 && p.previews() == 2 && p.missing())
    );
    assert!(!scene.report().to_string().contains("#VRML"));
    let surf = scene
        .surfaces
        .iter()
        .find(|s| s.layer == Layer::Body)
        .unwrap();
    assert_eq!((surf.opacity, surf.color), (0.25, Some([0, 255, 0])));
    let [lo, hi] = scene.parts[0].bodies[0].bounds.unwrap();
    assert!((hi[1] - lo[1] - 10.16).abs() < 1e-8 || (hi[0] - lo[0] - 10.16).abs() < 1e-8);
    assert!(!scene.step(&s).unwrap().0.contains("case.wrl"));
    let mut replacement = old.clone();
    replacement.replace_asset(0, sample());
    let mut engine = Engine::new(s);
    engine
        .execute(
            engine.revision(),
            Command::SetStepModel {
                footprint: id,
                model: Some(replacement),
            },
        )
        .unwrap();
    let scene = Scene::build(engine.snapshot(), None).unwrap();
    assert_eq!(scene.parts[0].solids(), 1);
    assert!(scene.parts[0].bodies[1].hidden && scene.parts[0].bodies[1].preview_only);
}

#[test]
fn shell_occurrences_are_complete_and_bounded() {
    let mut model = sheet();
    model.contents = model.contents.replace("(#6)", "(#6,#6)");
    let m = decode(&model).unwrap();
    assert_eq!((m.surface_faces, m.meshes().count()), (2, 2));
    model.contents = model.contents.replace("(#6,#6)", "(#6,#777)");
    assert!(decode(&model).is_err());
}

#[test]
fn vrml_library_selection_retains_raw_bytes_and_reports_denied_content() {
    use eda_engine::{
        kicad_project::convert_selection,
        mechanical::{step_bodies, step_bytes},
    };
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Connector.pretty");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("CF-AXIAL.kicad_mod");
    let template =
        include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-AXIAL.kicad_mod");
    let source = wrl("Shape {geometry Box {size 1 2 4}}");
    fs::write(dir.join("case.WRL"), &source.contents).unwrap();
    fs::write(dir.join("case.step"), sample().contents).unwrap();
    fs::write(dir.join("bad.wrl"), [0, 255, 3]).unwrap();
    fs::write(tmp.path().join("case.WRL"), &source.contents).unwrap();
    fs::write(
        &file,
        template.replacen(
            "(pad",
            "(model case.WRL)(model ../case.WRL)(model bad.wrl)(pad",
            1,
        ),
    )
    .unwrap();
    let (s, _) = convert_selection(None, false, &[file]).unwrap();
    let native = tmp.path().join("saved/Library.cfproj");
    save_all(&native, &s).unwrap();
    fs::remove_dir_all(dir).unwrap();
    let restored = load_project(&native).unwrap();
    let model = restored.footprints.footprints[0]
        .details
        .step
        .as_ref()
        .unwrap();
    let bodies = step_bodies(model).unwrap();
    assert_eq!(model.contents, source.contents);
    assert!(bodies[0].preview_only);
    assert_eq!(bodies[1].source_status, "location denied");
    assert_eq!(bodies[2].source_status, "invalid");
    assert_eq!(
        step_bytes(model.asset(2).unwrap().1.unwrap())
            .unwrap()
            .as_ref(),
        [0, 255, 3]
    );
}

#[test]
fn vrml_roundoff_poles_and_type_sensitive_cache() {
    use eda_engine::mechanical::step_bodies;
    let mut model = wrl(
        "Shape {geometry IndexedFaceSet {coord Coordinate {point [0 0 0,1 0 0,0 1 0,0 0 1,1e-15 0 1,0 1e-15 1,-1e-15 0 1]} coordIndex [0 1 2 -1 3 4 5 6]}}",
    );
    let body = step_bodies(&model).unwrap().remove(0);
    assert_eq!(body.surface_faces, 1);
    assert!(body.note.unwrap().contains("1 zero-area pole"));
    model.name = "wrong.step".into();
    assert!(decode(&model).is_err());
    model.name = "scene.wrl".into();
    model.contents = model.contents.replace("3 4 5 6", "3 3 3 3");
    assert!(decode(&model).is_err());
}

#[test]
fn vrml_counts_parents_after_nested_children() {
    let groups = |n| {
        wrl(&format!(
            "DEF root Group {{ children [{} Shape {{ geometry Box {{}} }}] }} USE root",
            "Group {} ".repeat(n)
        ))
    };
    assert!(decode(&groups(32_765)).is_ok());
    assert!(
        decode(&groups(32_766))
            .err()
            .unwrap()
            .to_string()
            .contains("node count")
    );
}

#[test]
fn placed_mesh_must_survive_output_precision() {
    for mut source in [sample(), sheet(), wrl("Shape { geometry Box {} }")] {
        source.placement = "(scale (xyz 0.02 0.02 0.02))".into();
        assert!(decode(&source).is_ok());
        for scale in [
            "1e-10 1e-10 1e-10",
            "1e-20 1e-20 1e-20",
            "1e-12 1 1",
            "1e-320 1e-320 1e-320",
        ] {
            source.placement = format!("(scale (xyz {scale}))");
            assert!(
                decode(&source)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("degenerate")
            );
        }
    }
    let mut source = decode(&sample()).unwrap();
    let mesh = std::sync::Arc::make_mut(&mut source);
    for bad in [[2., 2., 1e-12], [2., 2., 0.], [f64::NAN, 2., 1.]] {
        mesh.solids[0][0] = [[0.; 3], [1., 1., 0.], bad];
        assert!(mesh.package_step("invalid").is_err());
    }
    mesh.solids[0][0] = [[0.; 3], [1., 1., 0.], [2., 2., 1e-10]];
    // The decimal triangle is resolvable, but changing it alone breaks the indexed solid.
    assert!(mesh.package_step("inconsistent").is_err());
}

#[test]
fn repeated_channel_owns_its_installed_bodies_offline() -> anyhow::Result<()> {
    use eda_engine::{eco, kicad_project::convert_project, mechanical::linked};
    use std::fs;
    let tmp = tempfile::tempdir()?;
    let src = tmp.path().join("source");
    fs::create_dir(&src)?;
    for f in fs::read_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/kicad_rules"
    ))? {
        let f = f?;
        fs::copy(f.path(), src.join(f.file_name()))?;
    }
    let pcb = src.join("Dual.kicad_pcb");
    let pro = src.join("Dual.kicad_pro");
    let first = "(model a.step(offset(xyz 0 2 1.6)))(model b.step hide(offset(xyz -1 0 1.6)))";
    let second = (0..8)
        .map(|i| format!("(model b.step(offset(xyz {i} 0 1.6))(opacity 0.5))"))
        .collect::<String>();
    let text = fs::read_to_string(&pcb)?
        .replace(
            "(property Reference D1",
            &format!("{first}(property Reference D1"),
        )
        .replace(
            "(property Reference D2",
            &format!("{second}(property Reference D2"),
        );
    fs::write(&pcb, text)?;
    let (absent, _) = convert_project(&pro)?;
    let scene = Scene::build(&absent, None)?;
    assert_eq!(scene.report()["missing_occurrences"], 10);
    let bytes = sample().contents;
    fs::write(src.join("a.step"), &bytes)?;
    fs::write(src.join("b.step"), format!("{bytes}\n"))?;
    let (s, _) = convert_project(&pro)?;
    assert_eq!(s.schematic.components.len(), 1);
    let installed = |name: &str| {
        s.pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap()
            .footprint_id
    };
    let (a, b) = (installed("D1"), installed("D2"));
    assert_ne!(a, b);
    let file = tmp.path().join("offline/Dual.cfproj");
    save_all(&file, &s)?;
    fs::remove_dir_all(src)?;
    let mut e = Engine::new(load_project(&file)?);
    let left = linked(e.snapshot(), a).unwrap().clone();
    let right = linked(e.snapshot(), b).unwrap().clone();
    assert_eq!(left.contents, bytes);
    assert!(left.binding(1).hidden);
    assert_eq!(right.contents, format!("{bytes}\n"));
    assert_eq!((left.count(), right.count()), (2, 8));
    let scene = Scene::build(e.snapshot(), None)?;
    assert_eq!(scene.report()["hidden_occurrences"], 1);
    assert_eq!(scene.report()["solid_occurrences"], 9);
    let before = scene.parts.iter().find(|p| p.footprint == b).unwrap();
    assert_ne!(before.bodies[0].bounds, before.bodies[1].bounds);
    assert_eq!(before.bodies[1].opacity, 0.5);
    let mut change = right.clone();
    change.binding_mut(1).hidden = true;
    let tx = e
        .execute(
            e.revision(),
            Command::SetStepModel {
                footprint: b,
                model: Some(change.clone()),
            },
        )?
        .transaction_id
        .unwrap();
    assert_eq!(
        Scene::build(e.snapshot(), None)?.report()["hidden_occurrences"],
        2
    );
    assert_eq!(linked(e.snapshot(), a), Some(&left));
    e.execute(e.revision(), Command::Undo { transaction_id: tx })?;
    assert_eq!(linked(e.snapshot(), b), Some(&right));
    e.execute(e.revision(), Command::Redo { transaction_id: tx })?;
    save_all(&file, e.snapshot())?;
    let reopened = Engine::new(load_project(&file)?);
    assert_eq!(linked(reopened.snapshot(), a), Some(&left));
    assert_eq!(linked(reopened.snapshot(), b), Some(&change));
    assert!(
        eco::propose(reopened.snapshot(), reopened.revision())
            .rows
            .is_empty()
    );
    Ok(())
}
