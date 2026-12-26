//! M8S, synthetic native round trips with disposable KiCad 4/5 inputs.
use eda_engine::{checks, connectivity, eco, kicad_project::*};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Point, ProjectRevision, stack::native_um};
use std::{
    fs,
    path::{Path, PathBuf},
};

const LIB: &str = r#"EESchema-LIBRARY Version 2.4
DEF Audit_R R 0 0 N Y 1 F N
F0 "R" 0 100 50 H V C CNN
F1 "R" 0 -100 50 H V C CNN
ALIAS Audit_Test
DRAW
S -50 30 50 -30 0 1 10 N
X ~ 1 -100 0 50 R 50 50 1 1 P
X ~ 2 100 0 50 L 50 50 1 1 P I
ENDDRAW
ENDDEF
#End Library
"#;
const HEADER: &str = "EESchema Schematic File Version 4\nLIBS:Pair-cache\nEELAYER 29 0\nEELAYER END\n$Descr A4 11693 8268\nSheet 1 1\n$EndDescr\n";
fn part(i: i32, x: i32) -> String {
    format!(
        r#"$Comp
L Audit:R R{i}
U 1 1 6000000{i}
P {x} 2000
F 0 "R{i}" H {x} 1900 50 0000 C CNN
F 1 "1k" H {x} 2100 50 0000 C CNN
F 2 "Audit:Pair" H {x} 2000 50 0001 C CNN
1 {x} 2000
1 0 0 -1
$EndComp
"#
    )
}
fn sheet() -> String {
    format!(
        "{HEADER}{}{}NoConn ~ 1900 2000\nNoConn ~ 3100 2000\nWire Wire Line\n2100 2000 2900 2000\nText Label 2100 2000 0 50 ~ 0\nLINK\n$EndSCHEMATC\n",
        part(1, 2000),
        part(2, 3000)
    )
}
const BOARD: &str = r#"(kicad_pcb(version 20171130)(host pcbnew 5)
(layers(0 top_cu signal)(31 bottom_cu signal))
(setup(trace_min 0.2)(trace_clearance 0.4)(via_min_size 0.8)(via_min_drill 0.5))
(net 0 "")(net 1 LINK)
(net_class Default ""(clearance 0.4)(trace_width 0.8)(via_dia 1.2)(via_drill 0.6))
(net_class Return ""(clearance 0.6)(trace_width 1.0)(add_net LINK))
(gr_rect(start 40 40)(end 70 60)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))
(segment(start 51 50)(end 59 50)(layer top_cu)(width 0.3)(net 1))
(segment(start 54 50)(end 54 50)(layer top_cu)(width 0.3)(net 1))
(module Audit:Pair(layer top_cu)(tstamp 50000001)(at 50 50)
(path /60000001)(fp_text reference R1(layer F.SilkS))
(pad 1 smd rect(at -1 0)(size 1 1)(layers top_cu F.Mask F.Paste))
(pad 2 smd rect(at 1 0)(size 1 1)(layers top_cu F.Mask F.Paste)(net 1 LINK)))
(module Audit:Pair(layer top_cu)(tstamp 50000002)(at 60 50)
(path /60000002)(fp_text reference R2(layer F.SilkS))
(pad 1 smd rect(at -1 0)(size 1 1)(layers top_cu F.Mask F.Paste)(net 1 LINK))
(pad 2 smd rect(at 1 0)(size 1 1)(layers top_cu F.Mask F.Paste))))"#;

fn design(root: &Path) -> PathBuf {
    let p = root.join("Pair.PRO");
    fs::write(
        &p,
        "[general]\nRootSch=Pair.sch\nBoardNm=Pair.brd\n[eeschema]\nversion=1\n",
    )
    .unwrap();
    fs::write(root.join("Pair.SCH"), sheet()).unwrap();
    fs::write(root.join("Pair-cache.LIB"), LIB).unwrap();
    fs::write(root.join("Pair.KICAD_PCB"), BOARD).unwrap();
    p
}

#[test]
fn project_and_inline_policy_are_editable_offline() -> anyhow::Result<()> {
    for loose in [false, true] {
        let src = tempfile::tempdir()?;
        let mut p = design(src.path());
        if loose {
            p.set_extension("KICAD_PCB");
        }
        let (s, r) = convert_project(&p)?;
        r.verify_sources()?;
        assert!(
            r.notices
                .iter()
                .any(|s| s.contains("Normalized zero-length"))
        );
        assert_eq!(s.pcb.tracks.len(), 1);
        assert_eq!(s.pcb.components.len(), 2);
        let target = tempfile::tempdir()?;
        let manifest = target.path().join("Pair.cfproj");
        save_all(&manifest, &s)?;
        src.close()?;
        let s = load_project(&manifest)?;
        let net = s.pcb.nets.iter().find(|n| n.name == "LINK").unwrap().id;
        let settings = checks::physical::settings(&s, net, 1);
        assert_eq!(settings.copper_clearance, native_um(600));
        assert_eq!(settings.preferred_track_width, Some(native_um(1000)));
        assert_eq!(settings.default_track_width, native_um(200));
        assert_eq!(
            settings.via_diameter,
            [Some(native_um(800)), Some(native_um(1200)), None]
        );
        assert_eq!(
            settings.via_drill,
            [Some(native_um(500)), Some(native_um(600)), None]
        );
        assert_eq!(s.pcb.board.routing.classes[0].nets, [net]);
        assert_eq!(r.drc_count, 0);
        if !loose {
            assert!(r.notices.iter().any(|s| s.contains("Pair.brd")));
            assert_eq!(r.matching_groups, 1);
            assert_eq!(
                r.nets[1],
                [("R1".into(), "2".into()), ("R2".into(), "1".into())]
            );
            let nets = connectivity::compile(&s);
            let mut pins = nets
                .iter()
                .find(|n| n.names.contains(&"LINK".to_owned()))
                .unwrap()
                .pins
                .iter()
                .map(|p| p.position)
                .collect::<Vec<_>>();
            pins.sort_by_key(|p| p.x);
            assert_eq!(
                pins,
                [
                    Point::new(21_000_000, 20_000_000),
                    Point::new(29_000_000, 20_000_000)
                ]
            );
            assert!(s.schematic.components.iter().all(|c| c.value == "1k"));
            assert!(
                eco::propose(&s, ProjectRevision::new_session())
                    .rows
                    .is_empty()
            );
        }
    }
    Ok(())
}
#[test]
fn conflicting_or_uncovered_copper_is_never_silently_normalized() {
    let src = tempfile::tempdir().unwrap();
    let p = design(src.path()).with_extension("KICAD_PCB");
    for invalid in [
        BOARD.replace("54 50", "54 51"),
        BOARD.replace("0.4)(via_min", "0.5)(via_min"),
        BOARD.replace("(trace_width 0.8)", "(trace_width 0.8)(add_net LINK)"),
        BOARD.replace("(net 1 LINK)))", "(net 1 OTHER)))"),
        BOARD.replace("31 bottom_cu", "31 top_cu"),
    ] {
        fs::write(&p, invalid).unwrap();
        assert!(convert_project(&p).is_err())
    }
}
#[test]
fn supplied_alias_and_header_recovery() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let p = design(src.path());
    let cache = src.path().join("Pair-cache.LIB");
    let other = tempfile::tempdir()?;
    let lib = other.path().join("Audit.LIB");
    fs::rename(&cache, &lib)?;
    assert!(convert_project(&p).is_err());
    let sch = p.with_extension("SCH");
    fs::write(
        &sch,
        sheet()
            .replace("Audit:R", "Audit:Test")
            .replace("Version 4", "Version 2"),
    )?;
    let (s, r) = convert_selection(Some(&sch), false, std::slice::from_ref(&lib))?;
    assert_eq!(s.schematic.components.len(), 2);
    r.verify_sources()?;
    fs::write(
        &lib,
        LIB.replace("ALIAS Audit_Test", "ALIAS Audit_Test Audit_R"),
    )?;
    assert!(r.verify_sources().is_err());
    assert!(convert_selection(None, false, std::slice::from_ref(&lib)).is_err());
    fs::write(&lib, ".model R test")?;
    assert!(library_kind(&lib).is_err());
    fs::write(&sch, "(other_vendor)")?;
    assert!(convert_project(&sch).is_err());
    Ok(())
}
#[test]
fn unsafe_and_changed_sources_stop_publication() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let p = design(src.path());
    let (_, r) = convert_project(&p)?;
    let sch = p.with_extension("SCH");
    fs::write(&sch, sheet().replace("2100 2000", "999999999 2000"))?;
    assert!(r.verify_sources().is_err());
    assert!(convert_project(&p).is_err());
    fs::write(&p, "[eeschema]\nRootSch=../Pair.sch")?;
    assert!(companions(&p).is_err());
    let p = design(src.path());
    fs::write(p.with_extension("kicad_sch"), "other generation")?;
    assert!(convert_project(&p).is_err());
    Ok(())
}
#[test]
fn repeated_child_uses_full_ar_paths_and_mirrored_geometry() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let root = design(src.path()).with_extension("SCH");
    let mut data = HEADER.to_owned();
    for i in 1..=2 {
        data.push_str(&format!("$Sheet\nS {i}000 2000 500 500\nU A000000{i}\nF0 \"Channel{i}\" 50\nF1 \"Channel.sch\" 50\n$EndSheet\n"));
    }
    fs::write(&root, data + "$EndSCHEMATC\n")?;
    assert!(convert_project(&root).is_err());
    let child = src.path().join("Channel.sch");
    let instance = part(1, 2000).replace("1 0 0 -1", "-1 0 0 -1").replace(
        "F 0",
        r#"AR Path="/A0000001/60000001" Ref="R1" Part="1"
AR Path="/A0000002/60000001" Ref="R2" Part="1"
F 0"#,
    );
    fs::write(&child, format!("{HEADER}{instance}$EndSCHEMATC\n"))?;
    let (s, r) = convert_project(&root)?;
    assert_eq!(r.occurrences, 3);
    assert_eq!(r.documents, 2);
    assert!(s.schematic.components[0].mirrored);
    assert!(r.nets.iter().flatten().any(|(r, _)| r == "R2"));
    Ok(())
}

#[test]
fn alternate_body_shared_pins_and_blank_package_hints() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let p = design(src.path()).with_extension("SCH");
    let cache = src.path().join("Pair-cache.LIB");
    let library = LIB
        .replace("Version 2.4", "Version 2.3")
        .replace("1 F N", "2 L N")
        .replace(
            "X ~ 1 -100 0 50 R 50 50 1 1 P",
            "X VDD 3 0 100 50 D 50 50 0 0 W N\nX A 1 -100 0 50 R 50 50 1 0 I",
        )
        .replace(
            "X ~ 2 100 0 50 L 50 50 1 1 P I",
            "X Q 2 100 0 50 L 50 50 2 1 O\nX Q 2 100 0 50 L 50 50 2 2 O I",
        );
    fs::write(&cache, library)?;
    let (lib, _) = convert_selection(None, false, &[cache])?;
    let group = lib
        .symbols
        .symbols
        .iter()
        .filter(|s| s.name == "Audit_R")
        .collect::<Vec<_>>();
    assert_eq!(group.len(), 4);
    assert!(group.iter().all(|s| {
        s.pins
            .iter()
            .any(|p| p.number == "3" && p.shared && p.hidden)
    }));
    assert!(group.iter().any(|s| {
        s.pins
            .iter()
            .any(|p| p.number == "2" && p.inversion.is_some())
    }));
    let second = part(2, 3000)
        .replace("R2", "R1")
        .replace("U 1 1", "U 2 2")
        .replace("1 3000 2000\n1 0 0 -1", "2 3000 2000\n0 -1 -1 0");
    let source = format!(
        "{HEADER}{}{second}$EndSCHEMATC\n",
        part(1, 2000).replace("Audit:Pair", "")
    );
    fs::write(&p, &source)?;
    let inspected = inspect(&p)?;
    assert!(
        inspected
            .symbols
            .values()
            .all(|s| s.footprint == "Audit:Pair")
    );
    let (s, _) = convert_project(&p)?;
    assert_eq!(s.schematic.components[1].rotation, 270);
    fs::write(&p, source.replacen("F 2 \"\"", "F 2 \"Different\"", 1))?;
    assert!(convert_project(&p).is_err());
    Ok(())
}

#[test]
fn verify_path_bounds_and_source_identity() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let p = design(src.path());
    let cache = src.path().join("Pair-cache.LIB");
    let external = tempfile::tempdir()?;
    fs::rename(&cache, external.path().join("Pair-cache.LIB"))?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(external.path().join("Pair-cache.LIB"), &cache)?;
        assert!(convert_project(&p).is_err());
        fs::remove_file(&cache)?;
    }
    fs::File::create(&cache)?.set_len((8 << 20) + 1)?;
    assert!(convert_project(&p).is_err());
    fs::write(&cache, LIB)?;
    let (_, r) = convert_project(&p)?;
    fs::write(&cache, LIB.replace("P I", "P"))?;
    assert!(r.verify_sources().is_err());
    Ok(())
}

#[test]
fn attached_legacy_models_remain_owned_after_retirement() -> anyhow::Result<()> {
    const MODEL: &str = "#VRML V2.0 utf8\nShape { geometry Box { size 1 2 3 } }\n";
    for loose in [false, true] {
        let src = tempfile::tempdir()?;
        let project = design(src.path());
        let pcb = project.with_extension("KICAD_PCB");
        let model = src.path().join("Part.wrl");
        fs::write(&model, MODEL)?;
        let data=BOARD.replace("(path /60000001)",r#"(path /60000001)
          (model "${KIPRJMOD}/Part.wrl" (at (xyz 1 -0.5 0.25))(scale (xyz 1 1 1))(rotate (xyz 0 0 90)))
          (model "Absent.wrl" (at (xyz 0 0 1)))"#);
        fs::write(&pcb, data)?;
        let (s, r) = convert_project(if loose { &pcb } else { &project })?;
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("Absent.wrl") && n.contains("unavailable"))
        );
        assert!(!r.notices.iter().any(|n| n.contains("autoplace_cost")
            || n.contains("silk flag")
            || n.contains("status flags")));
        r.verify_sources()?;
        let dst = tempfile::tempdir()?;
        let path = dst.path().join("Pair.cfproj");
        save_all(&path, &s)?;
        fs::write(&model, MODEL.replace("1 2 3", "2 3 4"))?;
        assert!(r.verify_sources().is_err());
        src.close()?;
        let s = load_project(&path)?;
        let attached = if loose {
            s.footprints
                .footprints
                .iter()
                .find_map(|f| f.details.step.as_ref())
        } else {
            s.symbols
                .symbols
                .iter()
                .filter_map(|s| s.import.as_ref())
                .find_map(|o| o.step_model.as_ref())
        }
        .unwrap();
        assert_eq!(attached.contents, MODEL);
        let bodies = eda_engine::mechanical::step_bodies(attached)?;
        assert!(bodies[0].model.is_some() && bodies[1].missing);
        assert_eq!(bodies[0].placement.offset, [25.4, -12.7, 6.35]);
        assert_eq!(bodies[0].placement.rotation[2], -90.);
    }
    Ok(())
}

#[test]
fn value_disagreement_and_nominal_stack_are_visible_on_both_generations() -> anyhow::Result<()> {
    for modern in [false, true] {
        let src = tempfile::tempdir()?;
        let project = if modern {
            let p = src.path().join("Pair.kicad_pro");
            fs::write(
                &p,
                include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro"),
            )?;
            fs::write(
                p.with_extension("kicad_sch"),
                include_str!("../../../fixtures/kicad_names/Pair.kicad_sch"),
            )?;
            p
        } else {
            design(src.path())
        };
        let (mut data, pcb) = if modern {
            (include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb").replacen("(pad ",r#"(property "Value" "10K" (layer F.Fab)(at 1 1)(effects(font(size 1 1))))(pad "#,1),project.with_extension("kicad_pcb"))
        } else {
            (
                BOARD.replacen(
                    "(pad ",
                    r#"(fp_text value 10K (layer F.SilkS)(at 1 1)(effects(font(size 1 1))))(pad "#,
                    1,
                ),
                project.with_extension("KICAD_PCB"),
            )
        };
        data = data.replacen("(layers", "(general(thickness 1.6002))(layers", 1);
        for (mm, nm) in [("1.6002", 1_600_200), ("3.2", 3_200_000)] {
            fs::write(&pcb, data.replace("1.6002", mm))?;
            for p in [&project, &pcb] {
                let (state, review) = convert_project(p)?;
                assert!(
                    review
                        .notices
                        .iter()
                        .any(|n| n.contains("Estimated stack") && n.contains(mm))
                );
                if p == &project {
                    let warning = review
                        .notices
                        .iter()
                        .find(|n| n.contains("Value disagreement"))
                        .unwrap();
                    assert!(
                        warning.contains("R1") && warning.contains("10K") && warning.contains("1k")
                    );
                    assert_eq!(review.notice_sources[warning].len(), 2);
                }
                let dst = tempfile::tempdir()?;
                let path = dst.path().join("Pair.cfproj");
                save_all(&path, &state)?;
                let reopened = load_project(&path)?;
                assert_eq!(reopened.pcb.board.stack[0].dielectric_um.nm(), nm - 70_000);
                assert!(
                    (eda_engine::mechanical::rules(&reopened)[0] - nm as f64 / 1e6).abs() < 1e-9
                );
            }
        }
        fs::write(&pcb, data.replace("1.6002", "0.05"))?;
        assert!(convert_project(&pcb).is_err());
    }
    Ok(())
}

#[test]
fn ambiguous_underscore_cache_key_across_child_sheets_is_rejected() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let p = design(src.path()).with_extension("SCH");
    fs::write(
        src.path().join("Pair-cache.LIB"),
        LIB.replace("Audit_R", "Audit_One_R"),
    )?;
    let mut root = HEADER.to_owned();
    for (index, name) in [(1, "Audit_One:R"), (2, "Audit:One_R")] {
        root.push_str(&format!("$Sheet\nS {index}000 2000 500 500\nU A600000{index}\nF0 \"Channel{index}\" 50\nF1 \"Part{index}.sch\" 50\n$EndSheet\n"));
        let instance = part(index, 2000).replace("Audit:R", name);
        fs::write(
            src.path().join(format!("Part{index}.sch")),
            format!("{HEADER}{instance}$EndSCHEMATC\n"),
        )?;
    }
    fs::write(&p, root + "$EndSCHEMATC\n")?;
    let error = convert_project(&p).err().unwrap();
    let message = format!("{error:#}");
    for expected in ["Audit_One:R", "Audit:One_R", "Part1.sch", "Part2.sch"] {
        assert!(message.contains(expected), "{message}");
    }
    Ok(())
}

#[test]
fn sheet_title_note_orientation_and_physical_payload_lines() -> anyhow::Result<()> {
    use eda_model::schematic::TextAnchor::{End, Start};
    let src = tempfile::tempdir()?;
    let p = src.path().join("Memo.sch");
    let header = HEADER.replace(
        "Sheet 1 1",
        r#"Sheet 2 3
Title " New title "
Date "2026-12-25"
Rev "A1"
Comp "House"
Comment1 "Signed off""#,
    );
    let mut notes = String::new();
    for i in 0..4 {
        notes.push_str(&format!(
            "Text Notes 1000 {i}500 {i} 50 Italic 5\n  Dir{i}\\ncontinued  \n"
        ));
    }
    for body in ["", &notes] {
        fs::write(&p, format!("{header}{body}$EndSCHEMATC\n"))?;
        let (s, _) = convert_project(&p)?;
        let target = tempfile::tempdir()?;
        let manifest = target.path().join("Memo.cfproj");
        save_all(&manifest, &s)?;
        let opened = load_project(&manifest)?;
        let page = &opened.schematic.sheets[0];
        assert_eq!(page.page.title, " New title ");
        assert_eq!(page.page.revision, "A1");
        let fields = &page.text_variables[&page.id];
        for (name, value) in [
            ("TITLE", " New title "),
            ("ISSUE_DATE", "2026-12-25"),
            ("REVISION", "A1"),
            ("COMPANY", "House"),
            ("COMMENT1", "Signed off"),
            ("#", "2"),
            ("##", "3"),
        ] {
            assert_eq!(fields[name], value);
        }
        assert_eq!(page.notes.len(), if body.is_empty() { 0 } else { 4 });
        for (i, t) in page.notes.iter().enumerate() {
            assert_eq!(t.value, format!("  Dir{i}\ncontinued  "));
            assert_eq!(t.rotation, if i % 2 == 0 { 0 } else { 270 });
            assert_eq!(t.horizontal, if i < 2 { Start } else { End });
            assert_eq!(t.vertical, End);
            assert!(t.italic && t.bold);
            assert_eq!(t.sheet.as_ref().unwrap().thickness, native_um(127));
        }
    }
    for invalid in [
        "Sheet bad data",
        "Sheet 0 1",
        "Sheet 3 2",
        "Sheet 1 2 3",
        "",
        "Sheet 1 1\nSheet 1 1",
    ] {
        fs::write(
            &p,
            format!("{}$EndSCHEMATC\n", header.replace("Sheet 2 3", invalid)),
        )?;
        assert!(convert_project(&p).is_err(), "{invalid}");
    }
    fs::write(
        &p,
        format!(
            "{header}Text Notes 100 100 0 50 ~ 0\n\nWire Wire Line\n100 100 200 100\n$EndSCHEMATC\n"
        ),
    )?;
    let err = convert_project(&p).err().unwrap();
    assert!(format!("{err:#}").contains("Empty payload"), "{err:#}");
    Ok(())
}

#[test]
fn board_silk_curves_both_faces_and_legacy_arc_cuts() -> anyhow::Result<()> {
    for old in [true, false] {
        let src = tempfile::tempdir()?;
        let path = src.path().join("Art.kicad_pcb");
        let mut art = String::new();
        for face in ["F.SilkS", "B.SilkS"] {
            let stroke = if old {
                "(width 0.2)"
            } else {
                "(stroke(width 0.2)(type solid))"
            };
            let controls = if old {
                "(start 50 45)(end 51.27 45)(angle 90)"
            } else {
                "(start 51.27 45)(mid 50.898026 45.898026)(end 50 46.27)"
            };
            art.push_str(&format!("(gr_line(start 50 45)(end 51.27 45)(layer {face}){stroke})(gr_arc{controls}(layer {face}){stroke})(gr_circle(center 50 45)(end 51.27 45)(layer {face}){stroke})"));
        }
        let board = if old {
            art.push_str("(gr_arc(start 60 45)(end 62 45)(angle 180)(layer Edge.Cuts)(width 0.25))(gr_line(start 58 45)(end 62 45)(layer Edge.Cuts)(width 0.25))");
            BOARD
        } else {
            include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb")
        };
        let data = board.replacen("(gr_rect", &format!("{art}(gr_rect"), 1);
        fs::write(&path, &data)?;
        let (s, r) = convert_project(&path)?;
        assert!(r.notices.iter().any(|n| n.contains("legend polylines")));
        assert!(
            !r.notices
                .iter()
                .any(|n| n.contains("Omitted") && n.contains("gr_"))
        );
        let dst = tempfile::tempdir()?;
        let manifest = dst.path().join("Art.cfproj");
        save_all(&manifest, &s)?;
        let reopened = load_project(&manifest)?;
        let b = &reopened.pcb.board;
        assert_eq!(b.legend.len(), 6);
        for bottom in [false, true] {
            let marks = b
                .legend
                .iter()
                .filter(|m| m.bottom == bottom)
                .collect::<Vec<_>>();
            assert_eq!(marks.len(), 3);
            assert!(marks.iter().all(|m| m.width == native_um(200)));
            let center = marks[0].vertices[0];
            let first = marks[0].vertices[1];
            assert_eq!(first.x - center.x, native_um(1270));
            let arc = &marks[1].vertices;
            let circle = &marks[2].vertices;
            assert_eq!(arc.first(), Some(&first));
            assert_eq!(
                arc.last(),
                Some(&Point::new(center.x, center.y - native_um(1270)))
            );
            assert_eq!(circle.first(), Some(&first));
            assert_eq!(circle.last(), Some(&first));
            for path in [arc, circle] {
                for edge in path.windows(2) {
                    let u = (edge[0].x + edge[1].x - 2 * center.x) as f64 / 2.;
                    let v = (edge[0].y + edge[1].y - 2 * center.y) as f64 / 2.;
                    assert!((u.hypot(v) - native_um(1270) as f64).abs() < native_um(1) as f64);
                }
            }
        }
        if old {
            let cut = b.primitives.iter().find(|p| p.cut()).unwrap();
            assert_eq!(cut.profile.len(), 2);
            assert!(cut.profile.iter().all(|s| s.width == Some(native_um(250))));
            assert!(cut.profile.iter().any(|s| s.mid.is_some()));
            for bad in ["(angle 0)", "(angle 370)", "(angle 90)(mid 50 46)"] {
                fs::write(&path, data.replacen("(angle 90)", bad, 1))?;
                assert!(convert_project(&path).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn page_style_accepts_literal_titles_and_keeps_fallbacks() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let p = src.path().join("Book.kicad_sch");
    let source = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
    fs::write(&p, source)?;
    let (original, _) = convert_project(&p)?;
    let default_page = &original.schematic.sheets[0].page;
    for (title, rev, literal) in [
        ("Amplifier", "B", true),
        (" ", "", false),
        ("${TITLE}", "=Rev", false),
    ] {
        let header = format!(r#"(kicad_sch (title_block(title "{title}")(rev "{rev}"))"#);
        fs::write(&p, source.replacen("(kicad_sch", &header, 1))?;
        let (book, _) = convert_project(&p)?;
        let page = &book.schematic.sheets[0].page;
        assert_eq!(
            page.title,
            if literal { title } else { &default_page.title }
        );
        assert_eq!(
            page.revision,
            if literal { rev } else { &default_page.revision }
        );
    }
    Ok(())
}

#[test]
fn cache_references_survive_retirement_and_explicit_clears() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let root = src.path();
    let pro = design(root);
    let source = b".model X R(R=10)\r\n";
    fs::write(root.join("guide.pdf"), b"%PDF-legacy")?;
    fs::write(root.join("r.lib"), source)?;
    let cache = root.join("Pair-cache.LIB");
    fs::write(&cache,LIB.replace("ALIAS", "F3 \"guide.pdf\" 0 0 50 H I C CNN\nF4 \"r.lib\" 0 0 50 H I C CNN \"Spice_Lib_File\"\nALIAS"))?;
    let sch = root.join("Pair.SCH");
    fs::write(
        &sch,
        sheet().replace(
            "1 3000 2000\n1 0",
            "F 3 \"~\" H 3000 2000 50 0001 C CNN\n1 3000 2000\n1 0",
        ),
    )?;
    for path in [pro, sch, cache] {
        let (s, _) = if path.extension().unwrap() == "LIB" {
            convert_selection(None, false, &[path])?
        } else {
            convert_project(&path)?
        };
        let dst = tempfile::tempdir()?;
        let project = dst.path().join(format!("{}.cfproj", s.manifest.name));
        save_all(&project, &s)?;
        let s = load_project(&project)?;
        let symbols = s
            .symbols
            .symbols
            .iter()
            .filter(|sym| {
                s.schematic.components.is_empty()
                    || s.schematic.components.iter().any(|c| c.symbol_id == sym.id)
            })
            .collect::<Vec<_>>();
        assert_eq!(symbols.len(), 2);
        for sym in symbols {
            let o = sym.import.as_ref().unwrap();
            let clear = s
                .schematic
                .components
                .iter()
                .any(|c| c.symbol_id == sym.id && c.designator == "R2");
            assert_eq!(o.datasheet_pdf.is_empty(), clear);
            assert_eq!(o.references.links.last().unwrap().source, source);
            assert!(o.spice_models.is_empty());
        }
    }
    Ok(())
}
