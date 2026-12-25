use eda_engine::{
    Command, Engine,
    export::{direct, generate},
    outputs::{Edit, profile},
};
use eda_format::{
    manifest::{parse_output_job, write_output_job},
    project_io::{load_project, save_all},
};
use eda_model::{
    Id, Layer, Point, ProjectState,
    outputs::{Generator, Grid, Registration},
    primitive::{Face, Kind, Primitive},
    schematic::PlatedSlot,
    stack::{ViaType, preset},
};
use std::{fs, path::Path};
const SRC: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/power_io_routed"
);
fn fixture() -> ProjectState {
    load_project(&Path::new(SRC).join("power_io.edaproj")).unwrap()
}
fn apply(e: &mut Engine, edit: Edit) {
    e.execute(e.revision(), Command::EditOutputs { edit })
        .unwrap();
}
#[test]
fn legacy_and_separate_direct_profiles() {
    let e = Engine::new(fixture());
    let temp = tempfile::tempdir().unwrap();
    let s = e.snapshot();
    let root = temp.path();
    let out = generate(s, e.revision(), root).unwrap();
    assert!(out.fabrication.is_none());
    for file in out
        .files
        .iter()
        .filter(|f| f.path.ends_with(".gbr") || f.path.ends_with(".drl"))
    {
        if file.path == "top_silkscreen.gbr" {
            // f864ec5 includes export clipping added after the original golden.
            assert_eq!(
                file.sha256,
                "f7348722e224db5fe0e7f115deadb124e8906460d3e7e21d478d66161c0915aa"
            );
            continue;
        }
        assert_eq!(
            fs::read(root.join(&file.path)).unwrap(),
            fs::read(Path::new(SRC).join("outputs").join(&file.path)).unwrap(),
            "{}",
            file.path
        );
    }
    let a = Registration {
        format: Grid::Mm44,
        origin_nm: [12_345_678, -123456],
        x2: true,
        ..Default::default()
    };
    let b = Registration {
        format: Grid::Inch25,
        ..Default::default()
    };
    let layers = vec!["bottom_copper".into()];
    let run =
        |name: &str, r, drill| direct(s, e.revision(), &root.join(name), r, layers.clone(), drill);
    let first = run("a", a, false).unwrap();
    assert_eq!(first.validation_status, "not_checked");
    assert_eq!(first.files.len(), 1);
    let next = run("b", b, true).unwrap();
    assert_eq!(next.fabrication.unwrap().registration, b);
    assert!(run("a", b, true).is_err());
    assert!(
        first.files[0]
            .inspect(&root.join("a"))
            .unwrap()
            .matches_manifest
    );
    assert_eq!(
        run("c", a, false).unwrap().files[0].sha256,
        first.files[0].sha256
    );
    assert_eq!(e.snapshot(), &fixture());
}
#[test]
fn configuration_and_stack_identity_survive_history_and_reopen() {
    let mut e = Engine::new(fixture());
    let original = profile(e.snapshot()).id;
    let stack = |e: &mut Engine, stack| e.execute(e.revision(), Command::SetStack { stack });
    stack(&mut e, preset(4)).unwrap();
    apply(
        &mut e,
        Edit::DuplicateJob {
            name: "Inner".into(),
        },
    );
    let inner = profile(e.snapshot()).id;
    let registration = Registration {
        format: Grid::Inch24,
        x2: true,
        origin_nm: [1234, -555],
        ..Default::default()
    };
    let edit = Edit::ConfigurePlots {
        registration,
        layers: vec![Layer::Inner(1).gerber()],
    };
    let stale = e.revision();
    apply(&mut e, edit.clone());
    assert!(e.execute(stale, Command::EditOutputs { edit }).is_err());
    apply(
        &mut e,
        Edit::AddJob {
            name: "Drill".into(),
        },
    );
    apply(
        &mut e,
        Edit::Add {
            generator: Generator::Drill,
        },
    );
    apply(
        &mut e,
        Edit::SetLinks {
            links: vec![Generator::Drill],
        },
    );
    apply(
        &mut e,
        Edit::ConfigurePlots {
            registration: Default::default(),
            layers: vec![],
        },
    );
    let mut six = preset(6);
    six.swap(1, 3);
    stack(&mut e, six).unwrap();
    assert!(e.snapshot().output_job.gerber_layers.is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let generated = generate(e.snapshot(), e.revision(), &tmp.path().join("drill")).unwrap();
    assert!(!generated.files.iter().any(|f| f.path.ends_with("gbr")));
    assert!(stack(&mut e, preset(2)).is_err());
    let path = tmp.path().join("x.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    apply(&mut e, Edit::SelectJob { id: original });
    assert!(
        e.snapshot()
            .output_job
            .gerber_layers
            .contains(&Layer::Inner(4).gerber())
    );
    apply(&mut e, Edit::SelectJob { id: inner });
    let j = &e.snapshot().output_job;
    assert_eq!(j.gerber_layers, [Layer::Inner(1).gerber()]);
    assert_eq!(j.registration, Some(registration));
    let txt = write_output_job(j).unwrap();
    assert!(parse_output_job(&txt.replace("inch24", "inch99")).is_err());
    let root = tmp.path().join("plots");
    generate(e.snapshot(), e.revision(), &root).unwrap();
    assert!(
        fs::read_to_string(root.join("inner_1_copper.gbr"))
            .unwrap()
            .contains("Copper,L4,Inr")
    );
    assert!(
        fs::read_to_string(root.join("stackup.csv"))
            .unwrap()
            .contains("L4,inner_1_copper")
    );
    stack(&mut e, preset(4)).unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.board.layers().len(), 6);
}
fn reject(s: &ProjectState, message: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let dst = tmp.path().join("failed");
    let r = Registration {
        format: Grid::Inch23,
        ..Default::default()
    };
    let err = direct(
        s,
        eda_model::ProjectRevision::new_session(),
        &dst,
        r,
        vec!["board_outline".into()],
        false,
    )
    .unwrap_err();
    assert!(err.to_string().contains(message), "{err}");
    assert!(!dst.exists());
}
#[test]
fn reject_features_that_vanish_on_the_grid() {
    let mut s = fixture();
    s.pcb.vias[0].drill = 1;
    reject(&s, "diameter");
    let mut s = fixture();
    s.pcb.vias[0].diameter = s.pcb.vias[0].drill + 1;
    reject(&s, "Annular");
    let mut s = fixture();
    s.pcb.vias[0].position.x = 1_000_000_000;
    reject(&s, "range");
    let mut s = fixture();
    let cut = Primitive {
        id: Id::new_v4(),
        kind: Kind::Cutout,
        face: Face::Mechanical,
        width: 40000,
        points: vec![
            Point::new(100000, 100000),
            Point::new(103937, 100000),
            Point::new(103937, 200000),
            Point::new(100000, 200000),
        ],
        ..Default::default()
    };
    assert!(cut.valid());
    s.pcb.board.primitives.push(cut);
    reject(&s, "perimeter");
    let mut s = fixture();
    let c = &mut s.pcb.components[0];
    c.rotation = 0.into();
    c.position = Point::new(1000000, 2000000);
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == c.footprint_id)
        .unwrap();
    let pad = &mut fp.pads[0];
    pad.position = Point::default();
    pad.drill = 100000;
    pad.layer_mask = 3;
    pad.width = 300000;
    pad.height = 300000;
    fp.details.slots.push(PlatedSlot {
        pad: pad.id,
        width: 103937,
        height: 100000,
    });
    reject(&s, "G85");
    s.footprints
        .footprints
        .iter_mut()
        .find(|f| !f.details.slots.is_empty())
        .unwrap()
        .details
        .slots[0]
        .width = 99999;
    reject(&s, "Invalid footprint");
}
#[test]
fn drill_technology_follows_stack_unless_explicit() {
    let mut s = fixture();
    s.pcb.board.stack = preset(4);
    s.pcb.board.copper_layers = 4;
    s.pcb.vias[0].layer_mask = 5;
    s.pcb.vias[0].micro = None;
    let temp = tempfile::tempdir().unwrap();
    let output = |s: &ProjectState, name: &str| {
        direct(
            s,
            eda_model::ProjectRevision::new_session(),
            &temp.path().join(name),
            Registration::default(),
            vec![],
            true,
        )
        .unwrap()
        .fabrication
        .unwrap()
        .programs
    };
    assert!(output(&s, "a").contains_key("plated-L1-L2.drl"));
    s.pcb.board.stack[0].via_types.push(ViaType {
        end: Layer::Inner(1),
        micro: true,
        lands_um: vec![],
    });
    assert!(output(&s, "b").contains_key("micro-L1-L2.drl"));
    s.pcb.vias[0].micro = Some(false);
    assert!(output(&s, "c").contains_key("plated-L1-L2.drl"));
    s.pcb.vias[0].micro = Some(true);
    s.pcb.vias[0].layer_mask = 13;
    reject(&s, "span");
    s.pcb.vias[0].layer_mask = 17;
    reject(&s, "span");
}
#[test]
fn direct_settings_are_isolated_even_on_project_copies() {
    use eda_engine::export::direct_settings_name;
    let id = fixture().manifest.id;
    let name = |id, dir: &str| direct_settings_name(id, &Path::new(dir).join("power_io.edaproj"));
    assert_ne!(name(id, "A"), name(id, "B"));
    assert_ne!(name(id, "A"), name(Id::new_v4(), "A"));
    assert_eq!(name(id, "A"), name(id, "A"));
}

#[test]
fn collapsed_positive_fill_blocks_publication() {
    use eda_model::pcb::{CopperKind, FixedCopper};
    let mut s = fixture();
    s.pcb.board.fixed_copper.push(FixedCopper {
        id: Id::new_v4(),
        kind: CopperKind::Fill,
        layer: Layer::TopCopper,
        net_id: None,
        vertices: FixedCopper::rectangle(
            Point::new(1_000_000, 2_000_000),
            Point::new(1_003_937, 2_200_000),
        ),
        locked: false,
    });
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cam");
    let run = |format| {
        direct(
            &s,
            eda_model::ProjectRevision::new_session(),
            &path,
            Registration {
                format,
                ..Default::default()
            },
            vec!["top_copper".into()],
            false,
        )
    };
    assert!(
        run(Grid::Inch23)
            .unwrap_err()
            .to_string()
            .contains("region")
    );
    assert!(!path.exists());
    run(Grid::Inch25).unwrap();
}

#[test]
fn odd_native_slot_length_preserves_both_endpoints_through_rotation_and_reflection() {
    let mut s = fixture();
    let c = &mut s.pcb.components[0];
    c.position = Point::new(1_000_001, 1_000_001);
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == c.footprint_id)
        .unwrap();
    let p = &mut fp.pads[0];
    p.position = Point::default();
    p.drill = 100000;
    p.layer_mask = 3;
    p.width = 300000;
    p.height = 300000;
    fp.details.slots.push(PlatedSlot {
        pad: p.id,
        width: 100103,
        height: 100000,
    });
    s.output_job.registration = Some(Registration {
        format: Grid::Inch25,
        ..Default::default()
    });
    s.output_job.set_fabrication_enabled(
        eda_model::project::FabricationOutput::DrillCoordinates,
        true,
    );
    for (rotation, bottom, endpoints) in [
        (0, false, "X9999Y10000G85X10001Y10000"),
        (0, true, "X10001Y10000G85X9999Y10000"),
        (90, false, "X10000Y9999G85X10000Y10001"),
        (90, true, "X10000Y10001G85X10000Y9999"),
    ] {
        s.pcb.components[0].rotation = rotation.into();
        s.pcb.components[0].bottom = bottom;
        let tmp = tempfile::tempdir().unwrap();
        generate(&s, eda_model::ProjectRevision::new_session(), tmp.path()).unwrap();
        assert!(
            fs::read_to_string(tmp.path().join("plated.drl"))
                .unwrap()
                .contains(endpoints)
        );
        assert!(
            fs::read_to_string(tmp.path().join("drill-coordinates.csv"))
                .unwrap()
                .contains(",0.2540000,2.5400000,2.5400000")
        );
    }
}

#[test]
fn unresolved_placed_pads_never_silently_drop_lands_or_drills() {
    let mut broken = fixture();
    for p in &mut broken.pcb.pads {
        p.footprint_pad_id = Id::new_v4()
    }
    let mut none = fixture();
    none.footprints.footprints.clear();
    let mut empty = fixture();
    empty.pcb.pads.clear();
    let mut partial = fixture();
    partial.pcb.pads.pop();
    for (s, message) in [
        (broken, "PCB pad source"),
        (none, "Missing placed footprint"),
        (empty, "PCB pad missing"),
        (partial, "PCB pad missing"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cam");
        let rev = eda_model::ProjectRevision::new_session();
        for drill in [true, false] {
            let result = direct(
                &s,
                rev,
                &path,
                Registration::default(),
                vec!["top_copper".into()],
                drill,
            );
            assert!(result.unwrap_err().to_string().contains(message));
            assert!(!path.exists());
        }
        assert!(
            generate(&s, rev, &path)
                .unwrap_err()
                .to_string()
                .contains(message)
        );
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}
