use eda_model::ProjectState;
fn power() -> ProjectState {
    let dir = tempfile::tempdir().unwrap();
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_routed");
    for file in std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .filter(|f| f.path().is_file())
    {
        std::fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    eda_format::project_io::load_project(&dir.path().join("power_io.edaproj")).unwrap()
}
use eda_engine::exchange::*;
use eda_model::{Id, Point, ProjectRevision};
use std::fs;

#[test]
fn electrical_review() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.cvg");
    let revision = ProjectRevision::new_session();
    let state = power();
    let r = export(&state, revision, &path, Settings::default()).unwrap();
    assert_eq!(r.coincident_drills, 2);
    assert_eq!(r.resolution, "0.000001 mm");
    assert_eq!(r.project_revision, revision);
    let xml = fs::read_to_string(&path).unwrap();
    assert_eq!(xml.matches("<Hole ").count(), 19);
    assert_eq!(xml.matches("<Line ").count(), 69);
    assert_eq!(xml.matches("padUsage=\"VIA\"").count(), 16);
    assert!(export(&state, revision, &path, Settings::default()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), xml);
    let other = tmp.path().join("other.cvg");
    export(
        &state,
        ProjectRevision::new_session(),
        &other,
        Settings::default(),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&other).unwrap(), xml);
}

#[test]
fn refusal_leaves_no_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.cvg");
    let reject = |state: &ProjectState, g: Settings| {
        assert!(export(state, ProjectRevision::new_session(), &path, g).is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    };
    let state = power();
    for precision in [0, 2, 5, 7, 255] {
        reject(
            &state,
            Settings {
                units: Units::Mm,
                precision,
            },
        );
    }
    for precision in 3..=6 {
        reject(
            &state,
            Settings {
                units: Units::Inch,
                precision,
            },
        );
    }
    for value in [
        i64::MIN,
        -4_000_000_000_000_000_000,
        -1,
        10_000_000_001,
        i64::MAX,
    ] {
        for change in [
            (|s: &mut ProjectState, v| s.pcb.tracks[0].width = v) as fn(&mut ProjectState, i64),
            |s, v| s.pcb.vias[0].drill = v,
            |s, v| s.pcb.vias[0].diameter = v,
            |s, v| s.footprints.footprints[0].pads[0].drill = v,
            |s, v| s.footprints.footprints[2].pads[0].width = v,
            |s, v| s.footprints.footprints[2].pads[0].height = v,
            |s, v| s.footprints.footprints[2].pads[0].corner_radius = Some(v),
        ] {
            let mut copy = state.clone();
            change(&mut copy, value);
            reject(&copy, Settings::default());
        }
    }
    for change in [
        (|s: &mut ProjectState| s.pcb.components[0].position.x = i64::MAX) as fn(&mut ProjectState),
        |s| s.footprints.footprints[0].pads[0].position.y = i64::MIN,
        (|s: &mut ProjectState| s.pcb.nets[0].member_pad_ids.clear()) as fn(&mut ProjectState),
        |s| {
            s.pcb.nets[0].member_pad_ids.pop();
        },
        |s| s.pcb.pads[0].number = "bad".into(),
        |s| s.pcb.pads[0].component_id = Id::nil(),
        |s| s.pcb.tracks[0].net_id = Id::nil(),
        |s| s.pcb.tracks[0].layer = eda_model::Layer::Inner(1),
        |s| s.pcb.tracks[0].width = 0,
        |s| s.pcb.vias[0].drill = s.pcb.vias[0].diameter,
        |s| s.pcb.vias[0].layer_mask = 1,
        |s| s.pcb.components[0].rotation = 45.into(),
        |s| s.pcb.components[0].footprint_id = Id::nil(),
        |s| s.pcb.board.copper_layers = 4,
        |s| s.pcb.board.outline.swap(0, 1),
        |s| {
            s.pcb
                .board
                .primitives
                .push(eda_model::primitive::Primitive {
                    kind: eda_model::primitive::Kind::Arc,
                    ..Default::default()
                })
        },
        |s| s.output_job.variant_id = Some(Id::nil()),
        |s| {
            s.pcb
                .board
                .mounting_holes
                .push(eda_model::pcb::MountingHole {
                    id: Id::new_v4(),
                    position: Point::default(),
                    diameter: 10000,
                    mask_open: [true; 2],
                })
        },
        |s| {
            s.footprints.footprints[0]
                .holes
                .push(eda_model::schematic::FootprintHole {
                    films: Default::default(),
                    position: Point::default(),
                    diameter: 10000,
                    clearance: None,
                    mask_expansion: None,
                })
        },
    ] {
        let mut copy = state.clone();
        change(&mut copy);
        reject(&copy, Settings::default());
    }
}

// Opt-in so workspace tests do not require Python, libxml or a third-party schema.
#[test]
#[ignore = "set IPC2581_XSD to archived revision A v2 schema"]
fn independent_reader() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = power();
    for (label, units, precision) in [
        ("base", Units::Mm, 6),
        ("revised", Units::Inch, 6),
        ("coarse", Units::Mm, 4),
    ] {
        if label == "revised" {
            // Move the one-native-unit bend away from its endpoint.
            let track = s
                .pcb
                .tracks
                .iter_mut()
                .find(|t| t.vertices.contains(&Point::new(4330709, 4724410)))
                .unwrap();
            track.vertices[1] = Point::new(4350709, 4744410);
            s.pcb.nets[0].name = "A+B".into();
            s.pcb.nets[1].name = "A_B".into();
            s.pcb.nets[2].name = "é&<電>".into();
            s.pcb.board.stack = eda_model::stack::preset(2);
            s.pcb.board.stack[0].material = "A&B <test> \"FR\"".into();
            let f = &mut s.footprints.footprints[2];
            f.pads[1].number = "P1".into();
            f.pads[0].shape = eda_model::PadShape::Rectangle;
            f.pads[0].corner_radius = None;
            for pad in &mut s.pcb.pads {
                if pad.footprint_pad_id == f.pads[1].id {
                    pad.number = "P1".into();
                }
            }
            let c = s
                .pcb
                .components
                .iter_mut()
                .find(|c| c.footprint_id == f.id)
                .unwrap();
            c.rotation = 90.into();
            c.bottom = true;
            s.footprints.footprints[3].name = f.name.clone();
        }
        let path = tmp.path().join(format!("{label}.cvg"));
        let snapshot = tmp.path().join("snapshot.json");
        fs::write(&snapshot, serde_json::to_vec(&s).unwrap()).unwrap();
        export(
            &s,
            ProjectRevision::new_session(),
            &path,
            Settings { units, precision },
        )
        .unwrap();
        assert!(
            std::process::Command::new("xmllint")
                .args(["--noout", "--schema"])
                .arg(std::env::var("IPC2581_XSD").unwrap())
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let mut check = std::process::Command::new("python3");
        check
            .arg("../../scripts/check_ipc2581.py")
            .arg(&snapshot)
            .arg(&path)
            .arg(precision.to_string())
            .arg("--power-io");
        assert!(check.status().unwrap().success());
        let original = fs::read_to_string(&path).unwrap();
        for (before, after) in [
            (r#"platingStatus="PLATED""#, r#"platingStatus="NONPLATED""#),
            (r#"polarity="POSITIVE""#, r#"polarity="NEGATIVE""#),
            (r#"<Set "#, r#"<Set polarity="NEGATIVE" "#),
        ] {
            fs::write(&path, original.replacen(before, after, 1)).unwrap();
            let result = check.output().unwrap();
            assert!(
                !result.status.success()
                    && String::from_utf8_lossy(&result.stderr).contains("AssertionError")
            );
        }
    }
}
