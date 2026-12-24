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
