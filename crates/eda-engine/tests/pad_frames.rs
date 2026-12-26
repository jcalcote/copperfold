use eda_engine::{
    Command, Coordinate, Engine, cam, eco, export,
    geometry::{self, P, Shape},
    kicad_project::convert_project,
    library::authoring::{length, mm, placed_copy},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Point, Unit};
use std::fs;

fn pair() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let mut sch = String::from(
        r#"(kicad_sch(version 20250114)(uuid "bcf23f73-767f-4a02-97d2-c6a70ad58f00")(paper A4)
    (lib_symbols(symbol "Pair:R"(property Reference R)(property Value R)(property Footprint "Pair:P")
    (symbol R_1_1(rectangle(start -1 -1)(end 1 1)(stroke(width 0.25))(fill(type none)))
    (pin passive line(at -2.54 0 0)(length 1.27)(name "~")(number "1"))
    (pin passive line(at 2.54 0 180)(length 1.27)(name "~")(number "2")))))"#,
    );
    let mut pcb = String::from(
        r#"(kicad_pcb(version 20241229)
    (layers(0 "F.Cu" signal)(31 "B.Cu" signal)(38 "B.Mask" user)(39 "F.Mask" user)(44 "Edge.Cuts" user))
    (setup(tenting front back))(net 1 "LINK")
    (gr_rect(start 40 40)(end 70 60)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))
    (segment(start 51 50)(end 57 50)(layer "F.Cu")(width 0.2)(net 1))"#,
    );
    for (i, x, y) in [(1, 50.8, 50), (2, 76.2, 60)] {
        let id = eda_model::Id::new_v4();
        sch += &format!(
            r#"(symbol(lib_id "Pair:R")(at {x} 50.8 0)(unit 1)(uuid "{id}")(on_board yes)
            (property Reference R{i})(property Value 1k)(property Footprint "Pair:P")
            (instances(project Pair(path "/bcf23f73-767f-4a02-97d2-c6a70ad58f00"(reference R{i})(unit 1)))))"#
        );
        let net = |n| if i == n { "" } else { "(net 1 LINK)" };
        pcb += &format!(
            r#"(footprint "Pair:P"(layer F.Cu)(uuid "{}")(at {y} 50)
            (path "/{id}")(property Reference R{i}(layer F.SilkS))
            (pad "1" thru_hole oval(at -3 0 306)(size 2.03 3.05)(drill oval 1.02 2.03)(layers "*.Cu" "*.Mask"){})
            (pad "2" thru_hole rect(at 1 0 17.5)(size 1.1 1.8)(drill 0.75(offset 0 0.4))(layers "*.Cu" "*.Mask"){}))"#,
            eda_model::Id::new_v4(),
            net(1),
            net(2)
        );
    }
    sch += "(no_connect(at 48.26 50.8))(no_connect(at 78.74 50.8))(wire(pts(xy 53.34 50.8)(xy 73.66 50.8)))(label LINK(at 53.34 50.8 0)))";
    pcb += ")";
    for (ext, data) in [("pro",r#"{"net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.25,"via_diameter":0.6,"via_drill":0.3}]}}"#.to_string()), ("sch", sch), ("pcb", pcb)] {
        fs::write(d.path().join(format!("Pair.kicad_{ext}")), data).unwrap();
    }
    d
}

#[test]
fn paired_and_loose_keep_anchor_output_and_independent_edit() {
    let src = pair();
    let out = tempfile::tempdir().unwrap();
    for ext in ["pcb", "pro"] {
        let (s, _) = convert_project(&src.path().join(format!("Pair.kicad_{ext}"))).unwrap();
        let native = out.path().join(ext).join("Pair.cfproj");
        save_all(&native, &s).unwrap();
        let s = load_project(&native).unwrap();
        let c = s
            .pcb
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap();
        let id = s
            .pcb
            .pads
            .iter()
            .find(|p| p.component_id == c.id && p.number == "2")
            .unwrap()
            .id;
        let lands = geometry::lands(&s);
        let l = lands.iter().find(|l| l.object_id == id).unwrap();
        assert_eq!(l.anchor(), s.pcb.tracks[0].vertices[0]);
        assert!((length(l.shape.center().x) - 11.120282).abs() < 0.00001);
        assert!((length(l.shape.center().y) - 9.618513).abs() < 0.00001);
        let (p, r) = l.drill.unwrap();
        assert!((l.shape.annulus(Shape::Circle(p, r)) - mm(0.125) as f64).abs() < 2.);
        let mut strict = s.clone();
        strict.pcb.applied_constraints.push(eda_model::Constraint {
            id: eda_model::Id::new_v4(),
            rule_id: "DRC_ANNULAR_RING".into(),
            scope_id: s.manifest.id,
            scope_kind: "project".into(),
            value: "0.15".into(),
            unit: "mm".into(),
        });
        assert!(
            eda_engine::checks::drc(&strict)
                .iter()
                .any(|f| f.rule_id == "DRC_ANNULAR_RING"
                    && f.object_ids == [id]
                    && f.measured.is_some_and(|m| m.abs_diff(mm(0.125)) < 3))
        );
        if ext == "pcb" {
            continue;
        }
        let mut e = Engine::new(s.clone());
        let folder = out.path().join("plots");
        export::generate(&s, e.revision(), &folder).unwrap();
        let snap = cam::Snapshot::load(
            &cam::plan(&folder).unwrap(),
            cam::Input::Folder {
                gerber: true,
                drill: true,
            },
            None,
        )
        .unwrap();
        for name in ["top_copper.gbr", "bottom_copper.gbr", "top_mask.gbr"] {
            let film = snap.layers.iter().find(|l| l.name == name).unwrap();
            let flash = film
                .features
                .iter()
                .find(|f| {
                    f.kind.center().0.abs_diff(11_120_282_000) < 5000
                        && f.kind.center().1.abs_diff(9_618_513_000) < 5000
                })
                .unwrap();
            assert_eq!(film.tools[&flash.tool].angle, 17.5);
            assert!(flash.contains(film, cam::Point(11_790_000_000, 9_138_000_000)));
            assert!(!flash.contains(film, cam::Point(11_640_000_000, 10_438_000_000)));
        }
        let roles = snap.assignments();
        let issues = snap.issues(&roles);
        assert_eq!(issues.len(), 4, "{issues:?}");
        assert!(issues.iter().all(|i| i.reason.contains("Eccentric lands")));
        let message = snap.extract(&roles).err().unwrap().to_string();
        assert!(
            message.contains("slot unsupported for electrical extraction"),
            "{message}"
        );
        let drill = snap.layers.iter().find(|l| l.name == "plated.drl").unwrap();
        assert!(drill.features.iter().any(|f| matches!(
            f.kind,
            cam::Kind::Slot(
                cam::Point(x1,y1), cam::Point(x2,y2)) if x1.abs_diff(6_591_446_000)<5000 && x2.abs_diff(7_408_554_000)<5000 && y1.abs_diff(9_703_168_000)<5000 && y2.abs_diff(10_296_832_000)<5000) && drill.tools[&f.tool].width.abs_diff(1_020_000_000)<2000));
        let mut part = placed_copy(&s, c.id).unwrap();
        let edited = part
            .footprint
            .pads
            .iter_mut()
            .find(|p| p.number == "2")
            .unwrap();
        edited.frame.offset.y = mm(-0.1);
        let symbol_id = part.symbol.id;
        let fp_id = part.footprint.id;
        e.execute(
            e.revision(),
            Command::SaveCustomPart {
                part: Box::new(part),
                previous: None,
            },
        )
        .unwrap();
        assert_eq!(s.pcb, e.snapshot().pcb);
        e.execute(
            e.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: None,
                sheet_id: s.schematic.sheets[0].id,
                symbol_id,
                position: Coordinate {
                    x: "120".into(),
                    y: "80".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                designator: "R3".into(),
                value: "1k".into(),
            },
        )
        .unwrap();
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
        assert!(
            e.snapshot()
                .pcb
                .components
                .iter()
                .any(|c| c.designator == "R3" && c.footprint_id == fp_id)
        );
        let transaction_id = e.undo_tip().unwrap();
        e.execute(e.revision(), Command::Undo { transaction_id })
            .unwrap();
        let mut restored = e.snapshot().pcb.clone();
        restored.revision = s.pcb.revision;
        assert_eq!(s.pcb, restored);
        e.execute(e.revision(), Command::Redo { transaction_id })
            .unwrap();
        save_all(&native, e.snapshot()).unwrap();
        let after = load_project(&native).unwrap();
        assert_eq!(after.footprints, e.snapshot().footprints);
        assert!(
            s.pcb
                .components
                .iter()
                .all(|c| after.pcb.components.contains(c))
        );
    }
}

#[test]
fn eccentric_slot_rotates_about_fixed_anchor_on_both_sides() {
    let mut part = eda_engine::library::authoring::blank();
    let p = &mut part.footprint.pads[0];
    p.shape = eda_model::PadShape::Obround;
    p.width = mm(3.);
    p.height = mm(4.);
    p.drill = mm(0.8);
    p.frame.offset = Point::new(mm(0.2), mm(0.3));
    let slot = eda_model::schematic::PlatedSlot {
        pad: p.id,
        width: p.drill,
        height: mm(1.6),
    };
    let c = P { x: 0., y: 0. };
    for angle in [37, 45, 90] {
        p.frame.rotation = angle * 1_000_000;
        for bottom in [true, false] {
            for tilt in [0, 90_000_000] {
                p.frame.hole_rotation = tilt;
                let land = geometry::placed_land(p, c, 90, bottom);
                let bore = geometry::placed_bore(p, Some(&slot), c, 90, bottom);
                assert_eq!(bore.center(), Point::default());
                let expected = if tilt == 0 {
                    1.1 - 0.2f64.hypot(0.2)
                } else {
                    0.5
                };
                assert!((land.annulus(bore) - mm(expected) as f64).abs() < 3.);
                let (lo, hi) = land.bounds();
                assert!(geometry::separation(land, Shape::Circle(lo, 0.)) > 0.);
                assert_eq!(geometry::separation(land, Shape::Capsule(lo, hi, 0.)), 0.);
            }
        }
    }
}

#[test]
fn independent_library_and_reflected_board_use_the_same_frame() {
    use eda_engine::kicad_project::convert_selection;
    let src = pair();
    let library = src.path().join("Frame.kicad_mod");
    fs::write(&library,r#"(footprint "Frame"(layer F.Cu)
        (pad "1" thru_hole oval(at 3 0 37)(size 3 4)(drill oval 0.8 1.6(offset 0.2 -0.3))(layers "*.Cu" "*.Mask"))
        (pad "2" smd roundrect(at -2 0 -17.5)(size 2 1)(layers F.Cu F.Mask F.Paste)(roundrect_rratio 0.2)))"#).unwrap();
    let (s, _) = convert_selection(None, false, &[library]).unwrap();
    let fp = &s.footprints.footprints[0];
    assert_eq!(fp.pads[0].frame.rotation, 37_000_000);
    assert_eq!(fp.pads[1].frame.rotation, 342_500_000);
    let board = src.path().join("Pair.kicad_pcb");
    let original = fs::read_to_string(&board).unwrap();
    let bottom = original
        .replacen("Pair:P\"(layer F.Cu)", "Pair:P\"(layer B.Cu)", 1)
        .replace("(at 50 50)", "(at 50 50 90)")
        .replacen("(layer F.SilkS)", "(layer B.SilkS)", 1)
        .replacen(
            "(at -3 0 306)(size 2.03 3.05)(drill oval 1.02 2.03)",
            "(at -3 0 53)(size 3 4)(drill oval 0.8 1.6(offset -0.2 -0.3))",
            1,
        );
    fs::write(&board, &bottom).unwrap();
    let (s, _) = convert_project(&board).unwrap();
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    assert!(c.bottom);
    let actual = s
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == c.footprint_id)
        .unwrap();
    assert_eq!(actual.pads[0].frame, fp.pads[0].frame);
    assert_eq!(actual.pads[0].position, fp.pads[0].position);
    let id = s
        .pcb
        .pads
        .iter()
        .find(|p| p.component_id == c.id && p.number == "1")
        .unwrap()
        .id;
    let land = geometry::lands(&s)
        .into_iter()
        .find(|l| l.object_id == id)
        .unwrap();
    let (a, _) = land.drill.unwrap();
    let q = land.shape.midpoint();
    let (sin, cos) = 53f64.to_radians().sin_cos();
    assert!(((q.x - a.x) * 0.00000254 + 0.2 * cos + 0.3 * sin).abs() < 0.00001);
    assert!(((q.y - a.y) * 0.00000254 + 0.2 * sin - 0.3 * cos).abs() < 0.00001);
    let Shape::Capsule(a, b, _) = geometry::placed_slots(&s)[&id] else {
        panic!()
    };
    assert!(((b.x - a.x) * 0.00000254 + 0.8 * sin).abs() < 0.00001);
    assert!(((b.y - a.y) * 0.00000254 - 0.8 * cos).abs() < 0.00001);
    for invalid in [
        "(offset 0 0)(offset 0 1)",
        "(offset 0)",
        "(offset nan 0)",
        "(offset 0 0 0)",
        "(offset 0 3)",
        "(unknown 0 0)",
    ] {
        fs::write(&board, bottom.replace("(offset -0.2 -0.3)", invalid)).unwrap();
        assert!(convert_project(&board).is_err(), "{invalid}");
    }
}

#[test]
fn smd_mask_and_stencil_follow_signed_angles_and_local_corners() {
    let src = pair();
    let pcb = src.path().join("Pair.kicad_pcb");
    let data=fs::read_to_string(&pcb).unwrap().replace(r#"thru_hole rect(at 1 0 17.5)(size 1.1 1.8)(drill 0.75(offset 0 0.4))(layers "*.Cu" "*.Mask")"#,"smd roundrect(at 1 0 -45)(size 1 2)(roundrect_rratio 0.2)(layers F.Cu F.Mask F.Paste)");
    fs::write(&pcb, data).unwrap();
    let (s, _) = convert_project(&src.path().join("Pair.kicad_pro")).unwrap();
    let lands = geometry::lands(&s);
    let paste = eda_engine::solder_mask::paste_openings(&s, &lands, 1, 0);
    assert_eq!(paste.len(), 2);
    let mask = eda_engine::solder_mask::openings(&s, &lands, 1, 0);
    for a in paste {
        assert!(matches!(a.shape,Shape::Oriented(_,_,r,315.) if (r-mm(0.2)as f64).abs()<2.));
        assert!(
            mask.iter()
                .any(|m| m.object_id == a.object_id && m.shape == a.shape)
        );
        assert!(
            lands
                .iter()
                .any(|m| m.object_id == a.object_id && m.shape == a.shape)
        );
    }
    assert!(eda_engine::solder_mask::paste_openings(&s, &lands, 2, 0).is_empty());
    let out = tempfile::tempdir().unwrap();
    export::generate(&s, Engine::new(s.clone()).revision(), out.path()).unwrap();
    let snap = cam::Snapshot::load(
        &cam::plan(out.path()).unwrap(),
        cam::Input::Folder {
            gerber: true,
            drill: true,
        },
        None,
    )
    .unwrap();
    let paste = snap
        .layers
        .iter()
        .find(|f| f.name == "top_paste.gbr")
        .unwrap();
    assert!(
        paste
            .tools
            .values()
            .any(|t| t.angle == 315. && t.radius == 200_000_000)
    );
}

#[test]
fn registration_preserves_submicron_contacts_and_gaps() {
    use eda_model::outputs::{Grid, Registration};
    for (angle, start, connected, coarse_ok) in [
        ("17.5", "51.681480", true, true),
        ("17.5", "51.681520", true, false),
        ("17.5", "51.681570", false, true),
        ("37", "51.814200", false, false),
    ] {
        let src = pair();
        let board = src.path().join("Pair.kicad_pcb");
        let data = fs::read_to_string(&board)
            .unwrap()
            .replace("(start 51 50)", &format!("(start {start} 50)"))
            .replace("1 0 17.5", &format!("1 0 {angle}"));
        fs::write(board, data).unwrap();
        let (mut state, _) = convert_project(&src.path().join("Pair.kicad_pro")).unwrap();
        assert_eq!(state.output_job.registration.unwrap().format, Grid::Mm46);
        let rev = Engine::new(state.clone()).revision();
        let folder = src.path().join("fine");
        let manifest = export::generate(&state, rev, &folder).unwrap();
        assert_eq!(manifest.fabrication.unwrap().grid_nm, 1);
        let snap = cam::Snapshot::load(
            &cam::plan(&folder).unwrap(),
            cam::Input::Folder {
                gerber: true,
                drill: true,
            },
            None,
        )
        .unwrap();
        let film = snap
            .layers
            .iter()
            .find(|l| l.name == "top_copper.gbr")
            .unwrap();
        let flash=film.features.iter().find(|f|matches!(f.kind,cam::Kind::Flash(p) if p.0>11_000_000_000 && p.0<12_000_000_000)).unwrap();
        let track = film
            .features
            .iter()
            .find(|f| matches!(f.kind, cam::Kind::Stroke(..)))
            .unwrap();
        let cam::Kind::Stroke(a, b) = track.kind else {
            panic!()
        };
        let end = if a.0 < b.0 { a } else { b };
        let center = flash.kind.center();
        let tool = &film.tools[&flash.tool];
        let (sin, cos) = tool.angle.to_radians().sin_cos();
        let gap = (end.0 - center.0) as f64 * cos + (end.1 - center.1) as f64 * sin
            - (tool.width + film.tools[&track.tool].width) as f64 / 2.;
        assert_eq!(gap <= 0., connected, "{start} gap {gap} pm");
        state.output_job.registration = Some(Registration::default());
        let coarse = src.path().join("coarse");
        let result = export::generate(&state, rev, &coarse);
        assert_eq!(result.is_ok(), coarse_ok, "{start}");
        if let Err(err) = result {
            assert!(err.to_string().contains("changes a pad contact"), "{err}");
            assert!(!coarse.exists());
        }
    }
}

#[test]
fn physical_tenting_and_process_overrides_survive_offline_batch_reset() -> anyhow::Result<()> {
    let src = pair();
    let path = src.path().join("Pair.kicad_pcb");
    let mut pcb = fs::read_to_string(&path)?
        .replace("20241229", "20250228")
        .replace(
            "(tenting front back)",
            "(tenting(front yes)(back no))(plugging(back yes))(capping yes)(pad_to_mask_clearance 0.05)",
        )
        .replacen(
            "(pad \"1\" thru_hole oval",
            "(pad \"1\" thru_hole oval(tenting(front yes)(back none))",
            1,
        );
    pcb.pop();
    pcb.push_str("(via(at 53 50)(layers F.Cu B.Cu)(free yes)(net 1)(size 0.8)(drill 0.4)(capping no))
        (via(at 55 50)(layers B.Cu F.Cu)(net 1)(size 0.8)(drill 0.4)(tenting(front yes)(back yes))(filling yes)))");
    fs::write(&path, &pcb)?;
    for ext in ["pro", "pcb"] {
        let (s, report) = convert_project(&path.with_extension(format!("kicad_{ext}")))?;
        assert!(report.notices.iter().any(|n| n.contains("via-process.csv")));
        let pad = s
            .pcb
            .pads
            .iter()
            .find(|p| p.source_tenting.is_some())
            .unwrap();
        assert_eq!(pad.source_tenting, Some([Some(true), None]));
        for face in [1, 2] {
            assert!(
                eda_engine::solder_mask::openings(&s, &geometry::lands(&s), face, 0)
                    .iter()
                    .any(|c| c.object_id == pad.id)
            );
        }
        let before = s.pcb.vias.clone();
        assert_eq!(before[0].protection.inherit_tenting, [true, true]);
        assert_eq!(before[1].protection.inherit_tenting, [false, false]);
        assert_eq!(before[0].tented, [true, false]);
        let ids = before.iter().map(|v| v.id).collect::<Vec<_>>();
        let mut engine = Engine::new(s);
        let revision = engine.revision();
        let reset = || Command::ResetViaTenting {
            via_ids: ids.clone(),
            bottom: false,
        };
        let mut locked = engine.snapshot().clone();
        locked.pcb.vias[1].locked = true;
        let mut blocked = Engine::new(locked.clone());
        assert!(blocked.execute(blocked.revision(), reset()).is_err());
        assert_eq!(blocked.snapshot().pcb, locked.pcb);
        let tx = engine.execute(revision, reset())?.transaction_id.unwrap();
        assert!(engine.execute(revision, reset()).is_err());
        assert_eq!(
            engine.snapshot().pcb.vias[1].protection.inherit_tenting,
            [true, false]
        );
        assert_eq!(engine.snapshot().pcb.vias[1].tented, [true, true]);
        engine.execute(engine.revision(), Command::Undo { transaction_id: tx })?;
        assert_eq!(engine.snapshot().pcb.vias, before);
        engine.execute(engine.revision(), Command::Redo { transaction_id: tx })?;
        let out = tempfile::tempdir()?;
        let file = out.path().join("Pair.cfproj");
        save_all(&file, engine.snapshot())?;
        let saved = load_project(&file)?;
        assert_eq!(saved.pcb, engine.snapshot().pcb);
        let destination = out.path().join("cam");
        let manifest = export::generate(&saved, engine.revision(), &destination)?;
        assert!(manifest.files.iter().any(|f| f.path == "via-process.csv"));
        let schedule = fs::read_to_string(destination.join("via-process.csv"))?;
        assert!(schedule.contains(
            "15.000000,10.000000,0.400000,L1-L2,Mechanical,Span,Filling,Explicit,On,Required"
        ));
        assert_eq!(schedule.matches("Capping,Board,On,Required").count(), 1);
        assert_eq!(
            schedule
                .matches("Bottom,Plugging,Board,On,Required")
                .count(),
            2
        );
    }
    Ok(())
}

fn custom_pair() -> tempfile::TempDir {
    let src = pair();
    let file = src.path().join("Pair.kicad_pcb");
    let mut text = fs::read_to_string(&file).unwrap();
    let i = text.find("(segment").unwrap();
    let j = text.find("(footprint").unwrap();
    text.replace_range(i..j, "");
    let i = text.find("(pad").unwrap();
    let j = text[i..].find("(footprint").unwrap() + i;
    text.replace_range(i..j,r#"
 (attr smd exclude_from_bom)(zone_connect 1)
 (fp_rect(start -1.225 0.75)(end 1.225 -0.75)(layer F.Mask)(stroke(width 0)(type default))(fill yes))
 (pad 1 smd custom(at -0.725 0)(size 0.3 0.3)(layers F.Cu F.Mask)
 (thermal_bridge_angle 45)(zone_connect 2)
 (options(anchor rect)(clearance outline))
 (primitives(gr_poly(pts(xy 1 0)(xy 0.5 -0.75)(xy -0.5 -0.75)(xy -0.5 0.75)(xy 0.5 0.75))(width 0)(fill yes))))
 (pad 2 smd custom(at 0.725 0)(size 0.3 0.3)(layers F.Cu F.Mask)
 (net 1 LINK)(options(anchor rect)(clearance convexhull))
 (primitives(gr_poly(pts(xy 0.5 -0.75)(xy -0.65 -0.75)(xy -0.15 0)(xy -0.65 0.75)(xy 0.5 0.75))(width 0)(fill yes)))))"#);
    fs::write(file, text).unwrap();
    src
}

#[test]
fn custom_contours_and_mask_survive_copy_rotation_and_source_retirement() {
    use eda_engine::{custom_land, filter, solder_mask};
    let src = custom_pair();
    let pro = src.path().join("Pair.kicad_pro");
    let (state, _) = convert_project(&pro).unwrap();
    let native = tempfile::tempdir().unwrap();
    let file = native.path().join("pair.cfproj");
    save_all(&file, &state).unwrap();
    drop(src);
    let mut state = load_project(&file).unwrap();
    assert_eq!(state.footprints, load_project(&file).unwrap().footprints);
    let first = state
        .pcb
        .components
        .iter()
        .position(|c| c.designator == "R1")
        .unwrap();
    let owner = state.pcb.components[first].id;
    let pad = state
        .pcb
        .pads
        .iter()
        .find(|p| p.component_id == owner && p.number == "2")
        .unwrap()
        .id;
    let mut copy = placed_copy(&state, owner).unwrap();
    let fp = &mut copy.footprint;
    assert_eq!(fp.details.zone_connect, Some(1));
    assert!(fp.details.exclude_from_bom && !fp.details.allow_soldermask_bridges);
    assert_eq!(fp.pads[0].zone_connect, Some(2));
    assert_eq!(fp.pads[0].thermal_angle.as_deref(), Some("45"));
    assert_eq!(
        fp.pads[1].custom,
        Some(eda_model::schematic::CustomClearance::ConvexHull)
    );
    let original = fp.clone();
    for shape in [
        vec![(1., 1.), (2., 1.), (2., 2.)],
        vec![(-0.2, -0.2), (0.2, 0.2), (-0.2, 0.2), (0.2, -0.2)],
    ] {
        let v: Vec<_> = shape
            .iter()
            .map(|&(x, y)| Point::new(mm(x), mm(y)))
            .collect();
        assert!(custom_land::replace(fp, 0, &v).is_err());
        assert_eq!(*fp, original);
    }
    let v = [
        (-0.4, -0.4),
        (0.5, -0.4),
        (0.55, 0.),
        (0.5, 0.4),
        (-0.4, 0.4),
    ]
    .map(|(x, y)| Point::new(mm(x), mm(y)));
    custom_land::replace(fp, 0, &v).unwrap();
    let p = fp.pads[0].clone();
    fp.pads[0].frame.rotation = 90_000_000;
    custom_land::reposition(fp, &p);
    assert_eq!(fp.mask_artwork, original.mask_artwork);
    assert_eq!(custom_land::contours(fp, &fp.pads[0], 0)[0].len(), 5);
    let q = |s: &eda_model::ProjectState, text| filter::matching(s, s.pcb.id, text).unwrap();
    assert_eq!(q(&state, "IsCustomShapePad").len(), 2);
    for bottom in [false, true] {
        state.pcb.components[first].bottom = bottom;
        let bit = if bottom { 2 } else { 1 };
        let top = q(&state, "IsCustomPadShapeOnLayer('Top Layer')");
        assert_eq!(top.contains(&pad), !bottom);
        let point =
            |x: f64, y: f64| Point::new(mm(if bottom { 10. - x } else { 10. + x }), mm(10. + y));
        assert!(custom_land::hits(&state, point(0.2, 0.7)).contains(&pad));
        assert!(
            custom_land::hits(&state, point(0.2, 0.))
                .is_disjoint(&std::collections::HashSet::from([pad]))
        );
        assert_eq!(
            solder_mask::process_artwork(&state, bit, false, None).len(),
            3
        );
        assert!(solder_mask::process_artwork(&state, bit, true, None).is_empty());
        assert!(solder_mask::process_artwork(&state, bit ^ 3, false, None).is_empty());
    }
}

#[test]
fn custom_mask_permission_never_clears_foreign_track() {
    use eda_engine::checks::drc;
    let src = custom_pair();
    let file = src.path().join("Pair.kicad_pcb");
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace("(net 1 \"LINK\")", "(net 1 \"LINK\")(net 2 \"OTHER\")")
        .replace("(pad 1 smd custom", "(pad 1 smd custom(net 2 OTHER)");
    for (owner, global) in [(false, false), (true, false), (false, true), (true, true)] {
        let pcb = text
            .replace(
                "(setup",
                &format!(
                    "(setup(allow_soldermask_bridges_in_footprints {})",
                    if global { "yes" } else { "no" }
                ),
            )
            .replace(
                "(attr smd",
                if owner {
                    "(attr smd allow_soldermask_bridges"
                } else {
                    "(attr smd"
                },
            );
        fs::write(&file, &pcb).unwrap();
        let (s, _) = convert_project(&file).unwrap();
        let issue = |s: &eda_model::ProjectState| {
            drc(s).into_iter().any(|f| f.rule_id == "DRC_MASK_BRIDGE")
        };
        assert_eq!(issue(&s), !(owner || global));
        if !owner && !global {
            let mut allowed = s.clone();
            allowed.pcb.board.allow_soldermask_bridges_in_footprints = true;
            assert!(!issue(&allowed));
        }
        fs::write(
            &file,
            pcb.replacen(
                "(footprint",
                "(segment(start 50.2 50)(end 57 50)(layer F.Cu)(width 0.1)(net 1))(footprint",
                1,
            ),
        )
        .unwrap();
        let (s, _) = convert_project(&file).unwrap();
        assert!(issue(&s));
        assert!(
            drc(&s)
                .iter()
                .any(|f| f.rule_id == "DRC_CLEARANCE" && f.measured == Some(0))
        );
    }
}

#[test]
fn custom_import_rejects_invalid_options_and_ambiguous_geometry() {
    let src = custom_pair();
    let file = src.path().join("Pair.kicad_pcb");
    let text = fs::read_to_string(&file).unwrap();
    for (from, to) in [
        ("clearance outline", "clearance invalid"),
        ("anchor rect", "anchor wrong"),
        ("(anchor rect)", "(anchor rect)(anchor circle)"),
        ("(options(anchor rect)(clearance outline))", ""),
        ("(layers F.Cu F.Mask)", "(layers F.Cu B.Mask)"),
        ("(xy 1 0)", "(xy 1 0 90)"),
        ("(xy 1 0)", "(xy -1 0)"),
        ("(width 0)(fill yes)", "(width -0.1)(fill yes)"),
        (
            "(primitives",
            "(primitives(gr_poly(pts(xy 5 0)(xy 6 0)(xy 6 1))(width 0)(fill yes))",
        ),
        (
            "(layers F.Cu F.Mask)",
            "(layers F.Cu F.Mask)(solder_mask_margin -1)",
        ),
    ] {
        let invalid = text.replacen(from, to, 1);
        assert_ne!(invalid, text);
        fs::write(&file, invalid).unwrap();
        assert!(convert_project(&file).is_err(), "{from} -> {to}");
    }
}

#[test]
fn rotated_mask_edits_require_coordinates_or_explicit_deletion() {
    use eda_engine::custom_land::{Change, Edit, rectangle};
    for bad in [
        r#"{"action":"mask_rectangle","artwork_index":0}"#,
        r#"{"action":"mask_rectangle","artwork_index":0,"corners":null}"#,
    ] {
        assert!(serde_json::from_str::<Change>(bad).is_err());
    }
    let src = custom_pair();
    let (mut state, _) = convert_project(&src.path().join("Pair.kicad_pro")).unwrap();
    let owner = state
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .id;
    let path = state
        .footprints
        .footprints
        .iter_mut()
        .find_map(|fp| fp.mask_artwork.first_mut())
        .unwrap();
    for point in &mut path.vertices {
        *point = geometry::rotate(*point, 90, false);
    }
    assert!(rectangle(path));
    let copy = |change| {
        Edit {
            copy_from: Some(owner),
            symbol_id: None,
            change,
        }
        .command(&state)
        .unwrap()
    };
    let corners = [Point::new(mm(-0.5), mm(-1.)), Point::new(mm(0.5), mm(1.))];
    let Command::SaveCustomPart { part, .. } = copy(Change::MaskRectangle {
        artwork_index: 0,
        corners,
    }) else {
        unreachable!()
    };
    let out = &part.footprint.mask_artwork[0];
    assert!(rectangle(out));
    assert_eq!([out.vertices[0], out.vertices[2]], corners);
    let Command::SaveCustomPart { part, .. } =
        copy(Change::DeleteMaskRectangle { artwork_index: 0 })
    else {
        unreachable!()
    };
    assert!(part.footprint.mask_artwork.is_empty());
    assert_eq!(
        placed_copy(&state, owner)
            .unwrap()
            .footprint
            .mask_artwork
            .len(),
        1
    );
}

#[test]
fn mask_bridge_follows_transitive_opening_across_drawings_and_pads() {
    let src = custom_pair();
    let file = src.path().join("Pair.kicad_pcb");
    let input = fs::read_to_string(&file).unwrap();
    let original = input.lines().find(|l| l.contains("fp_rect")).unwrap();
    let window = |a: f64, b: f64| {
        format!(
            "(fp_rect(start {a} 0.05)(end {b} -0.05)(layer F.Mask)(stroke(width 0)(type default))(fill yes))"
        )
    };
    for (gap, assigned, permission, expected) in [
        (0., true, false, true),
        (0.001, true, false, false),
        (0., false, false, false),
        (0., true, true, false),
    ] {
        let end = if gap == 0. { 0.42 } else { 0.4 - gap };
        let windows = window(-1.225, 0.33) + &window(0.32, end) + &window(0.4, 1.225);
        let mut text = input.replace(original, &windows);
        if assigned {
            text = text
                .replace("(net 1 \"LINK\")", "(net 1 \"LINK\")(net 2 \"OTHER\")")
                .replace("(pad 1 smd custom", "(pad 1 smd custom(net 2 OTHER)");
        }
        if permission {
            text = text.replace("(attr smd", "(attr smd allow_soldermask_bridges");
        }
        fs::write(&file, text).unwrap();
        let (mut s, _) = convert_project(&file).unwrap();
        for bottom in [false, true] {
            s.pcb
                .components
                .iter_mut()
                .find(|c| c.designator == "R1")
                .unwrap()
                .bottom = bottom;
            assert_eq!(
                eda_engine::checks::drc(&s)
                    .iter()
                    .any(|f| f.rule_id == "DRC_MASK_BRIDGE"),
                expected,
                "gap {gap}, assigned {assigned}, permission {permission}, bottom {bottom}"
            );
        }
    }
}

#[test]
fn detached_stencil_copy_keeps_annotated_source_and_hairline() {
    let src = pair();
    let project = src.path().join("Pair.kicad_pro");
    let sheet = project.with_extension("kicad_sch");
    let board = project.with_extension("kicad_pcb");
    fs::write(
        &sheet,
        fs::read_to_string(&sheet)
            .unwrap()
            .replacen("(property Reference R)", "(property Reference R1)", 1)
            .replace("(width 0.25)", "(width 0)"),
    )
    .unwrap();
    fs::write(
        &board,
        fs::read_to_string(&board).unwrap().replace(
            "(pad \"1\"",
            r#"
        (pad "" smd rect(at 0 1)(size 0.65 0.85)(layers F.Paste))
        (pad "1""#,
        ),
    )
    .unwrap();
    let (s, _) = convert_project(&project).unwrap();
    drop(src);
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let mut copy = placed_copy(&s, c.id).unwrap();
    let origin = s
        .schematic
        .components
        .iter()
        .find(|x| x.physical_id() == c.source_component_id)
        .unwrap();
    let original = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == origin.symbol_id)
        .unwrap();
    assert_eq!(original.import.as_ref().unwrap().prefix, "R1");
    assert_eq!(copy.symbol.import.as_ref().unwrap().prefix, "R");
    assert!(copy.symbol.artwork.iter().any(|line| line.width == 0));
    let id = copy.footprint.id;
    let source = c.footprint_id;
    assert_ne!(id, source);
    let window = &mut copy.footprint.process_windows[0];
    let width = window.width;
    window.width = 0;
    let mut e = Engine::new(s.clone());
    let save = |part| Command::SaveCustomPart {
        part: Box::new(part),
        previous: None,
    };
    assert!(e.execute(e.revision(), save(copy.clone())).is_err());
    copy.footprint.process_windows[0].width = width + 1;
    e.execute(e.revision(), save(copy)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Pair.cfproj");
    save_all(&file, e.snapshot()).unwrap();
    let native = load_project(&file).unwrap();
    assert_eq!(s.pcb, native.pcb);
    for (fp, w) in [(id, width + 1), (source, width)] {
        let fp = native
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == fp)
            .unwrap();
        assert_eq!(fp.process_windows[0].width, w);
    }
}
