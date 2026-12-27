//! Synthetic deep-stack controls. To retain a fresh native desktop fixture,
//! set COPPERFOLD_DEEP_FIXTURE to a nonexistent directory and run native_depths.
use eda_engine::{Command, Engine, checks, exchange, export};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id,
    Layer::{self, *},
    Microns, Point, ProjectState,
    outputs::Registration,
    stack::{ViaType, native_um as um, preset},
};
use std::{fs, path::Path};

fn legacy() -> ProjectState {
    load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}

fn board(depth: u8) -> ProjectState {
    let mut e = Engine::new(legacy());
    let mut stack = preset(depth);
    if depth == 64 {
        stack.swap(58, 62);
        stack[58].name = "Sense return high".into();
        stack[58].copper_um = Microns::whole(18);
        stack[58].material = "Prepreg 1080".into();
        stack[58].dielectric_um = Microns::whole(85);
        stack[57].plane = Some(
            e.snapshot()
                .pcb
                .nets
                .iter()
                .find(|n| n.name == "GND")
                .unwrap()
                .id,
        );
        for (i, j, micro) in [
            (0, 2, false),
            (1, 3, false),
            (56, 58, false),
            (62, 63, true),
        ] {
            let end = stack[j].layer;
            stack[i].via_types.push(ViaType {
                end,
                micro,
                lands_um: if i == 0 {
                    vec![(TopCopper, 850), (Inner(1), 720)]
                } else {
                    vec![]
                },
            });
        }
    }
    e.execute(e.revision(), Command::SetStack { stack })
        .unwrap();
    let mut s = e.snapshot().clone();
    if depth == 64 {
        let b = &s.pcb.board;
        for (i, j, x) in [(0, 2, 5), (56, 58, 10), (62, 63, 15)] {
            let mut via = s.pcb.vias[0].clone();
            via.id = Id::new_v4();
            via.position = Point::new(um(x * 1000), um(26000));
            via.layer_mask = b.span(b.stack[i].layer, b.stack[j].layer).unwrap();
            s.pcb.vias.push(via);
        }
        let mut track = s.pcb.tracks[0].clone();
        track.id = Id::new_v4();
        track.net_id = s.pcb.vias[0].net_id;
        track.layer = Inner(62);
        track.vertices = vec![
            Point::new(um(10000), um(26000)),
            Point::new(um(12345), um(26000)),
        ];
        s.pcb.tracks.push(track);
    }
    s
}

#[test]
fn native_depths() -> anyhow::Result<()> {
    for n in [4, 32, 34, 64] {
        let s = board(n);
        assert!(s.pcb.valid_stack());
        assert_eq!(s.pcb.board.mask(), u64::MAX >> (64 - n));
        let d = tempfile::tempdir()?;
        let path = d.path().join("Deep.edaproj");
        save_all(&path, &s)?;
        let read = load_project(&path)?;
        assert_eq!(read.pcb, s.pcb);
        if n == 64
            && let Some(dir) = std::env::var_os("COPPERFOLD_DEEP_FIXTURE")
        {
            fs::create_dir(&dir)?;
            save_all(&Path::new(&dir).join("Deep.edaproj"), &s)?;
        }
    }
    Ok(())
}

#[test]
fn high_foil_edits_queries_history_and_rejected_changes() -> anyhow::Result<()> {
    let mut s = board(64);
    let buried = &s.pcb.vias[s.pcb.vias.len() - 2];
    let track = s.pcb.tracks.last().unwrap();
    let mask = (1u64 << 57) | (1u64 << 58) | (1u64 << 63);
    assert_eq!(buried.layer_mask, mask);
    assert_eq!(track.net_id, buried.net_id);
    assert_eq!(s.pcb.board.terminals(mask), Some([Inner(56), Inner(62)]));
    assert_eq!(s.pcb.board.expand(3), u64::MAX);
    assert_eq!(s.pcb.vias.last().unwrap().layer_mask, (1u64 << 59) | 2);
    let mut other = s.clone();
    other.pcb.tracks.last_mut().unwrap().net_id =
        s.pcb.nets.iter().find(|n| n.id != track.net_id).unwrap().id;
    let short = |s: &ProjectState| {
        checks::drc(s)
            .iter()
            .any(|f| f.object_ids.contains(&buried.id) && f.object_ids.contains(&track.id))
    };
    assert!(short(&other));
    other.pcb.tracks.last_mut().unwrap().layer = Inner(59);
    assert!(!short(&other));
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Sense rule".into(),
        net: Some(track.net_id),
        layer: Some(Inner(62)),
        clearance: Some(Microns::whole(250)),
        ..Default::default()
    });
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let mut stack = s.pcb.board.stack.clone();
    stack.swap(60, 61);
    stack[58].name = "New sense".into();
    stack[58].dielectric_um = Microns::whole(175);
    stack[1].via_types[0].end = Inner(4);
    let cmd = Command::PublishStack {
        stack: stack.clone(),
        details: s.pcb.board.stack_details.clone(),
    };
    e.execute(rev, cmd.clone())?;
    let after = e.snapshot().clone();
    assert_eq!(after.pcb.board.stack, stack);
    assert_eq!(after.pcb.board.routing, s.pcb.board.routing);
    assert_eq!(after.pcb.vias, s.pcb.vias);
    assert!(after.pcb.board.laser(after.pcb.vias.last().unwrap()));
    assert_eq!(
        eda_engine::filter::matching(&after, s.pcb.id, "IsTrack And OnLayer('New sense')").unwrap(),
        [track.id]
    );
    assert!(
        eda_engine::filter::matching(&after, s.pcb.id, "IsVia And ExistsOnLayer('New sense')")
            .unwrap()
            .contains(&buried.id)
    );
    let tip = e.undo_tip().unwrap();
    let current = e.revision();
    assert!(e.execute(rev, cmd).is_err());
    for i in 0..9 {
        let mut bad = stack.clone();
        match i {
            0 => bad.clear(),
            1 => bad.push(stack[2].clone()),
            2 => bad[60].layer = Inner(60),
            3 => bad.swap(57, 59),
            4 => {
                bad.remove(58);
            }
            5 => bad[0].via_types[0].lands_um[0].1 = 0,
            6 => bad[1].via_types[0].micro = true,
            7 => bad[58].copper_um = Microns::MAX,
            _ => bad[62].via_types[0].micro = false,
        }
        assert!(
            e.execute(current, Command::SetStack { stack: bad })
                .is_err(),
            "{i}"
        );
        assert_eq!(e.revision(), current);
        assert_eq!(e.undo_tip(), Some(tip));
        assert_eq!(e.snapshot(), &after);
    }
    e.execute(
        current,
        Command::Undo {
            transaction_id: tip,
        },
    )?;
    assert_eq!(e.snapshot().pcb.board, s.pcb.board);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: tip,
        },
    )?;
    assert_eq!(e.snapshot().pcb.board, after.pcb.board);
    let d = tempfile::tempdir()?;
    let file = d.path().join("Revised.edaproj");
    save_all(&file, e.snapshot())?;
    let saved = load_project(&file)?;
    assert_eq!(saved.pcb, e.snapshot().pcb);
    assert_eq!(
        saved
            .output_job
            .gerber_layers
            .iter()
            .filter_map(|l| Layer::from_plot(l))
            .collect::<Vec<_>>(),
        saved.pcb.board.layers()
    );
    plots(&saved, &d.path().join("revised"))?;
    Ok(())
}

fn plots(s: &ProjectState, dir: &Path) -> anyhow::Result<()> {
    use eda_engine::cam::{self, Input, Snapshot};
    let reg = Registration {
        format: eda_model::outputs::Grid::Mm43,
        x2: true,
        ..Default::default()
    };
    let rev = Engine::new(s.clone()).revision();
    let layers = s.pcb.board.layers();
    let files = layers.iter().map(|l| l.gerber()).collect::<Vec<_>>();
    let out = export::direct(s, rev, dir, reg, files.clone(), false)?;
    assert_eq!(
        out.files
            .iter()
            .filter(|f| f.path.ends_with(".gbr"))
            .count(),
        layers.len()
    );
    let mut names = std::collections::HashSet::new();
    for (i, name) in files.iter().enumerate() {
        let file = format!("{name}.gbr");
        assert!(names.insert(file.clone()));
        let text = fs::read_to_string(dir.join(file))?;
        assert!(text.contains(&format!("%TF.FileFunction,Copper,L{},", i + 1)));
        assert_eq!(
            text.contains("X12345000Y26000000D01*"),
            name == "inner_62_copper"
        );
        assert_eq!(text.contains("X5000000Y26000000D03*"), i <= 2);
        assert_eq!(
            text.contains("X10000000Y26000000D03*"),
            (56..=58).contains(&i)
        );
        assert_eq!(text.contains("X15000000Y26000000D03*"), i >= 62);
    }
    let report = export::drill_report(s)?;
    let drills = dir.join("nc");
    export::direct(s, rev, &drills, reg, files.clone(), true)?;
    for (name, x) in [
        ("plated-L1-L3", 5000),
        ("plated-L57-L59", 10000),
        ("micro-L63-L64", 15000),
    ] {
        assert!(report.contains(name));
        let data = fs::read_to_string(drills.join(format!("{name}.drl")))?;
        assert!(data.contains(&format!("X{x}Y26000")), "{data}");
        assert!(data.contains("C0.300"));
        assert_eq!(data.lines().filter(|l| l.starts_with('X')).count(), 1);
    }
    assert!(drills.join("plated.drl").exists());
    assert_eq!(
        fs::read_dir(&drills)?
            .flatten()
            .filter(|p| p.path().extension().is_some_and(|x| x == "drl"))
            .count(),
        4
    );
    let mut paths = cam::plan(dir)?;
    paths.extend(cam::plan(&drills)?);
    let cam = Snapshot::load(
        &paths,
        Input::Folder {
            gerber: true,
            drill: true,
        },
        None,
    )?;
    let assignments = cam.assignments();
    let issues = cam.issues(&assignments);
    assert!(issues.is_empty(), "{issues:?}");
    assert!(cam.extract(&assignments).is_err()); // CAM electrical extraction is limited to two foils.

    assert_eq!(assignments.iter().filter(|a| a.role.foil()).count(), 64);
    assert!(
        assignments
            .iter()
            .any(|a| a.role == cam::Role::Laser && (a.first, a.last) == (63, 64))
    );
    assert!(
        assignments
            .iter()
            .any(|a| a.role == cam::Role::Plated && (a.first, a.last) == (57, 59))
    );
    assert!(export::direct(s, rev, dir, reg, files, false).is_err());
    assert!(
        out.files
            .iter()
            .all(|f| f.inspect(dir).unwrap().matches_manifest)
    );
    Ok(())
}

#[test]
fn fabrication_and_legacy_control() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let s = board(64);
    plots(&s, &d.path().join("deep"))?;
    let rev = Engine::new(s.clone()).revision();
    let path = d.path().join("ipc.cvg");
    assert!(exchange::export(&s, rev, &path, Default::default()).is_err());
    assert!(!path.exists());
    let two = legacy();
    exchange::export(&two, rev, &path, Default::default())?;
    assert_eq!(fs::read_to_string(path)?.matches("<Hole ").count(), 19);
    let dest = d.path().join("legacy");
    export::generate(&two, rev, &dest)?;
    for file in ["top_copper.gbr", "bottom_copper.gbr", "plated.drl"] {
        assert_eq!(
            fs::read(dest.join(file))?,
            fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/power_io_routed/outputs")
                    .join(file)
            )?
        );
    }
    Ok(())
}

#[test]
fn deep_kicad_board_preserves_foil_zone_and_drill() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("Deep.kicad_pcb");
    let mut layers = String::new();
    let mut stack = String::new();
    for i in 1..=62 {
        let class = if i == 61 { "power" } else { "signal" };
        layers.push_str(&format!("({} In{i}.Cu {class})", 2 * i + 2));
        stack.push_str(&format!(r#"(layer "dielectric {i}" (thickness 0.050)(material "FR4"))(layer In{i}.Cu (thickness 0.018))"#));
    }
    let source = format!(
        r#"(kicad_pcb (version 20241229)(generator "copperfold")
    (layers (0 F.Cu signal){layers}(2 B.Cu signal))
    (setup(stackup(layer F.Cu (thickness 0.035)){stack}(layer "dielectric 63" (thickness 0.110))(layer B.Cu(thickness 0.035))))
    (net 1 VCC)
    (gr_rect(start 40 40)(end 70 60)(stroke(width 0.05)(type default))(fill no)(layer Edge.Cuts))
    (segment(start 50 51)(end 60 51)(layer In62.Cu)(width 0.4)(net 1))
    (via blind (at 58 51)(size 0.7)(drill 0.3)(layers In62.Cu B.Cu)(net 1))
    (zone (net 1)(net_name VCC)(layer In62.Cu)(name Return)
        (hatch edge 0.5)(connect_pads yes (clearance 0.2))(min_thickness 0.1)
        (fill yes (thermal_gap 0.25)(thermal_bridge_width 0.3)(island_removal_mode 1))
        (polygon(pts(xy 43 50)(xy 65 50)(xy 65 58)(xy 43 58)))))"#
    );
    fs::write(&path, &source)?;
    let (s, report) = eda_engine::kicad_project::convert_project(&path)?;
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("In61.Cu is marked power"))
    );
    fs::remove_file(path)?;
    let file = d.path().join("native/Deep.edaproj");
    save_all(&file, &s)?;
    let saved = load_project(&file)?;
    assert_eq!(saved.pcb, s.pcb);
    let p = &saved.pcb;
    let b = &p.board;
    assert_eq!(b.stack.len(), 64);
    assert_eq!(b.stack[62].layer, Inner(62));
    assert_eq!(b.stack[62].dielectric_um, Microns::whole(110));
    assert_eq!(b.stack[62].copper_um, Microns::whole(18));
    assert!(b.stack[61].plane.is_none());
    let net = p.nets.iter().find(|n| n.name == "VCC").unwrap().id;
    assert_eq!(p.tracks[0].layer, Inner(62));
    assert_eq!(p.tracks[0].net_id, net);
    assert_eq!(p.tracks[0].width, um(400));
    assert_eq!(p.vias[0].net_id, net);
    assert_eq!(p.vias[0].layer_mask, (1 << 63) | 2);
    assert_eq!(
        b.terminals(p.vias[0].layer_mask),
        Some([Inner(62), BottomCopper])
    );
    assert_eq!(b.pours.polygons[0].bit(), 1 << 63);
    let rev = Engine::new(saved.clone()).revision();
    let layers = b
        .layers()
        .into_iter()
        .map(Layer::gerber)
        .collect::<Vec<_>>();
    let dest = d.path().join("cam");
    export::direct(
        &saved,
        rev,
        &dest,
        Default::default(),
        layers.clone(),
        false,
    )?;
    export::direct(
        &saved,
        rev,
        &d.path().join("nc"),
        Default::default(),
        layers,
        true,
    )?;
    assert!(d.path().join("nc/plated-L63-L64.drl").exists());
    let read = |n| fs::read_to_string(dest.join(format!("inner_{n}_copper.gbr"))).unwrap();
    assert_eq!(
        export::used_layers(&saved, &[Inner(61).gerber(), Inner(62).gerber()])?,
        [Inner(62).gerber()]
    );
    assert!(!read(61).lines().any(|l| l.starts_with('X')));
    assert!(read(62).contains("G36*"));
    Ok(())
}
