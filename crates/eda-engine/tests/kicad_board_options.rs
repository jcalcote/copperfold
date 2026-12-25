//! M7. Synthetic repeated channels and a connected two-site test coupon.
use eda_engine::{
    checks::{self, physical},
    kicad_project::{PcbOptions, convert_project},
    legend,
    publishing::{CaptionPosition, Drawing, Kind, Object, pdf},
    signals,
    testpoints::{self, Stage},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Layer, ProjectState, stack::native_um as u};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/kicad_board_options")
        .join(name)
}
fn dual(dir: &Path, pair: bool) -> PathBuf {
    let source = fixture("../kicad_rules");
    for file in ["Dual.kicad_pro", "Dual.kicad_sch"] {
        fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    for file in ["Channel.kicad_sch", "Dual.kicad_pcb"] {
        let mut text = fs::read_to_string(fixture(file)).unwrap();
        if pair {
            text = text.replace("VCC", "CLK_P").replace("GND", "CLK_N");
        }
        fs::write(dir.join(file), text).unwrap();
    }
    dir.join("Dual.kicad_pro")
}
fn reopen(s: &ProjectState) -> ProjectState {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Board.cfproj");
    save_all(&path, s).unwrap();
    let after = load_project(&path).unwrap();
    assert_eq!(after.pcb, s.pcb);
    after
}

#[test]
fn exact_testpoints_are_stage_face_and_instance_specific() {
    let (base, report) = convert_project(&fixture("Probe.kicad_pcb")).unwrap();
    let mut s = base.clone();
    let mut r = report.clone();
    let mut opts = PcbOptions {
        names: " TP1 ;tp1;TP1;UNKNOWN".into(),
        condensed: true,
        ..Default::default()
    };
    opts.configure(&mut s, &mut r).unwrap();
    let s = reopen(&s);
    let notes = r.pcb_effects.join("\n");
    for label in [
        "TP1-1 · assigned",
        "tp1 · unknown",
        "TP1 · duplicate",
        "UNKNOWN · unknown",
    ] {
        assert!(notes.contains(label), "{notes}");
    }
    let rows = testpoints::report_rows(&s, Stage::Fabrication);
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].bottom);
    assert_eq!(rows[0].site, "TP1-1");
    assert!(testpoints::report_rows(&s, Stage::Assembly).is_empty());
    let extent = |s: &ProjectState, name: &str| {
        let c = s
            .pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap();
        let lines = legend::designator(c);
        let lo = lines.iter().map(|l| l.from.x).fold(f64::INFINITY, f64::min);
        let hi = lines
            .iter()
            .map(|l| l.to.x)
            .fold(f64::NEG_INFINITY, f64::max);
        hi - lo
    };
    assert!(extent(&s, "TP1") < extent(&base, "TP1") * 0.8);
    assert_eq!(extent(&s, "TP10"), extent(&base, "TP10"));
    let mut blocked = base.clone();
    opts.stage = Stage::Assembly;
    let mut r = report.clone();
    opts.configure(&mut blocked, &mut r).unwrap();
    assert_eq!(base.pcb, blocked.pcb);
    assert!(r.pcb_effects.join(" ").contains("Component mounting face"));
    let mut both = s;
    opts.names = "TP1;TP10".into();
    for p in &mut both.pcb.pads {
        p.assembly_accessible = true;
    }
    opts.configure(&mut both, &mut report.clone()).unwrap();
    let both = reopen(&both);
    assert_eq!(testpoints::report_rows(&both, Stage::Assembly).len(), 2);
    assert_eq!(testpoints::report_rows(&both, Stage::Fabrication).len(), 1);
    let mut back = base.clone();
    for c in &mut back.pcb.components {
        c.bottom = true;
        c.legend.as_mut().unwrap().visible = false;
    }
    opts.stage = Stage::Fabrication;
    opts.configure(&mut back, &mut report.clone()).unwrap();
    let rows = testpoints::report_rows(&reopen(&back), Stage::Fabrication);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.bottom));
    assert!(
        back.pcb
            .components
            .iter()
            .all(|c| legend::designator(c).is_empty())
    );
    let mut ambiguous = base;
    for c in &mut ambiguous.pcb.components {
        c.designator = "TP1".into();
    }
    let mut r = report;
    opts.configure(&mut ambiguous, &mut r).unwrap();
    assert!(r.pcb_effects.join(" ").contains("ambiguous reference"));
    assert!(testpoints::report_rows(&ambiguous, Stage::Fabrication).is_empty());
}

#[test]
fn binary_scope_priority_and_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), false);
    let rules = path.with_extension("kicad_dru");
    let original = fs::read_to_string(fixture("../kicad_rules/Dual.kicad_dru"))
        .unwrap()
        .replace("inNetClass", "hasNetclass");
    fs::write(&rules, &original).unwrap();
    let s = reopen(&convert_project(&path).unwrap().0);
    let [a, b, c] = s.pcb.tracks.as_slice() else {
        panic!()
    };
    for (first, second) in [(a, b), (b, a)] {
        let limits = physical::pair_limits(&s, first.id, second.id);
        assert_eq!(limits[0].required, u(3000));
        assert!(limits[0].matrix.is_some());
        assert!((limits[0].gap - u(1800)).abs() <= 2);
        assert!(
            physical::route_boundaries(&s, first.net_id, Layer::TopCopper, false)
                .iter()
                .any(|(_, d)| *d == u(3000))
        );
    }
    assert_eq!(physical::pair_limits(&s, a.id, c.id)[0].required, u(305));
    assert_eq!(physical::pair_limits(&s, b.id, c.id)[0].required, u(200));
    let drc = checks::drc(&s);
    assert!(
        drc.iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE" && f.required == Some(u(3000)))
    );
    assert!(!drc.iter().any(|f| f.object_ids.contains(&c.id)));
    fs::write(&rules,format!(r#"{original}
(rule "smaller" (layer "F.Cu") (condition "B.NetName == 'VCC' && A.NetName == 'GND'") (constraint clearance (min 0.14mm)))
(rule "mixed" (condition "A.NetName == 'VCC' && B.NetName == 'GND' && A.Type == 'Via'") (constraint clearance (min 4mm)))
(rule "broken" (condition "A.NetName == 'VCC' && B.NetName == 'GND'") (constraint clearance (min 4mm junk)))"#)).unwrap();
    let (mut s, r) = convert_project(&path).unwrap();
    for name in ["mixed", "broken"] {
        assert!(r.notices.iter().any(|n| n.contains(name)));
    }
    let a = s.pcb.tracks[0].id;
    let b = s.pcb.tracks[1].id;
    let required = |s: &ProjectState| physical::pair_limits(s, a, b)[0].required;
    assert_eq!(required(&s), u(140));
    assert!(checks::drc(&s).is_empty());
    let row = &mut s.pcb.board.routing.rules[0];
    row.pair_um.values_mut().for_each(|d| *d = 100);
    assert_eq!(required(&s), u(120));
    s.pcb.board.routing.rules[0].disabled = true;
    assert_eq!(required(&s), u(3000));
}

#[test]
fn imported_pair_has_separate_gap_and_length_checks() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), true);
    let rules = path.with_extension("kicad_dru");
    let read = |gap: &str, length: u32| {
        fs::write(&rules,format!(r#"(version 1)
(rule "old" (condition "A.inDiffPair('CLK')")(constraint diff_pair_gap(min 0.1mm)(opt 0.2mm)(max 0.3mm)))
(rule "window" (condition "A.inDiffPair('CLK')")(layer "F.Cu")(constraint diff_pair_gap {gap}))
(rule "budget" (condition "A.inDiffPair('CLK')")(layer "F.Cu")(constraint diff_pair_uncoupled(max {length}mm)))
(rule "wildcard" (condition "A.inDiffPair('CLK*')")(constraint diff_pair_gap(min 4mm)))"#)).unwrap();
        let (s, r) = convert_project(&path).unwrap();
        assert!(r.notices.iter().any(|n| n.contains("wildcard")));
        assert!(!r.layers.locks.is_empty());
        reopen(&s)
    };
    let mut s = read("(min 1.6mm)(opt 1.8mm)(max 2mm)", 1);
    let plan = &s.pcb.board.signals;
    assert_eq!(plan.pairs.len(), 1);
    let rule = signals::effective(&s.pcb, plan, &plan.pairs[0], Layer::TopCopper);
    assert_eq!(
        (
            rule.min_gap_um,
            rule.gap_um,
            rule.max_gap_um,
            rule.uncoupled_um
        ),
        (Some(1600), Some(1800), Some(2000), Some(1000))
    );
    assert!(checks::drc(&s).is_empty());
    assert_eq!(signals::reports(&s)[0].uncoupled_mm, [0.; 2]);
    s.pcb.tracks[1].vertices[1].y += u(1000);
    let report = &signals::reports(&s)[0];
    assert!((report.uncoupled_mm[1] - 10.0499).abs() < 0.0001);
    assert!(report.problems.iter().any(|p| p.contains("Uncoupled")));
    for t in &mut s.pcb.tracks {
        t.layer = Layer::BottomCopper;
    }
    assert!(signals::reports(&s)[0].problems.is_empty());
    for gap in ["(max 1.6mm)", "(min 1.9mm)"] {
        for length in [1, 11] {
            let s = read(gap, length);
            let report = &signals::reports(&s)[0];
            assert_eq!(report.coupled_mm, [0.; 2]);
            assert!(report.problems.iter().any(|p| p.contains("gap")));
            assert_eq!(
                report.problems.iter().any(|p| p.contains("Uncoupled")),
                length == 1
            );
            assert!(
                checks::drc(&s)
                    .iter()
                    .all(|f| f.rule_id == "DRC_DIFFERENTIAL_PAIR")
            );
        }
    }
}

#[test]
fn assembly_captions_use_placement_coordinates() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), false);
    let mut s = reopen(&convert_project(&path).unwrap().0);
    let render = |s: &ProjectState, bottom| {
        let mut d = Drawing::new(s, "Assembly");
        let mut v = Object::new(Kind::Assembly, [35., 40.]);
        v.captions.defaults.position = CaptionPosition::Assembly;
        v.bottom = bottom;
        v.scale = Some(2.);
        d.sheets[0].items.push(v);
        d.render(s, 0).unwrap()
    };
    let page = render(&s, false);
    for (name, angle, dy) in [("D1", 90, -2.), ("D2", 180, -4.)] {
        let cap = page.captions.iter().find(|c| c.name == name).unwrap();
        assert_eq!(cap.rotation, angle);
        assert!((cap.at[0] - cap.center[0] - 4.).abs() < 0.00001);
        assert!((cap.at[1] - cap.center[1] - dy).abs() < 0.00001);
    }
    assert!(pdf(&[page]).unwrap().starts_with(b"%PDF"));
    let c = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "D2")
        .unwrap();
    c.rotation = 180;
    c.bottom = true;
    c.position.x += u(2000);
    c.designator = "D9".into();
    let page = render(&s, true);
    let cap = page.captions.iter().find(|c| c.name == "D9").unwrap();
    assert_eq!(cap.rotation, 270);
    assert!((cap.at[0] - cap.center[0] + 4.).abs() < 0.00001);
    assert!((cap.at[1] - cap.center[1] + 4.).abs() < 0.00001);
    assert!(pdf(&[page]).unwrap().starts_with(b"%PDF"));
}

#[test]
fn one_rule_can_supply_both_pair_constraints_and_a_preference_is_not_a_limit() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), true);
    let rules = path.with_extension("kicad_dru");
    fs::write(
        rules,
        r#"(version 1)
(rule "clock" (condition "A.inDiffPair('CLK')")(layer F.Cu)
 (constraint diff_pair_gap(opt 1.5mm))(constraint diff_pair_uncoupled(max 1mm)))"#,
    )
    .unwrap();
    let (s, _) = convert_project(&path).unwrap();
    let plan = &s.pcb.board.signals;
    let pair = &plan.pairs[0];
    let bundle = signals::Bundle {
        pair: Some(pair.name.clone()),
        lanes: signals::pair_lanes(&s, pair, None).unwrap(),
        ..Default::default()
    };
    let section = signals::dimensions(&s, &bundle).unwrap();
    assert_eq!(section.pitch - section.width, u(1500));
    assert!(section.minimum < u(1500));
    assert!(signals::reports(&s)[0].problems.is_empty());
    assert!(checks::drc(&s).is_empty());
}

#[test]
fn hidden_and_absent_assembly_captions_remain_distinct() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), false);
    let pcb = path.with_extension("kicad_pcb");
    let source = fs::read_to_string(&pcb).unwrap();
    let marker =
        r#"(fp_text user "${REFERENCE}" (at 2 2 180)(layer F.Fab)(effects(font(size 1 1))))"#;
    assert!(source.contains(marker));
    for replacement in [
        String::new(),
        marker.replace("(effects", "(hide yes)(effects"),
    ] {
        fs::write(&pcb, source.replace(marker, &replacement)).unwrap();
        let s = reopen(&convert_project(&path).unwrap().0);
        let mut d = Drawing::new(&s, "Assembly");
        let mut view = Object::new(Kind::Assembly, [35., 40.]);
        view.captions.defaults.position = CaptionPosition::Assembly;
        d.sheets[0].items.push(view);
        let page = d.render(&s, 0).unwrap();
        assert!(
            !page
                .captions
                .iter()
                .find(|c| c.name == "D2")
                .unwrap()
                .visible
        );
        assert_eq!(
            page.warnings
                .iter()
                .any(|n| n.contains("D2 has no assembly")),
            replacement.is_empty()
        );
        d.sheets[0].items[0].captions.defaults.position = CaptionPosition::Silkscreen;
        assert!(d.render(&s, 0).unwrap().captions.iter().all(|c| c.visible));
    }
}

#[test]
fn effective_pair_limit_tracks_route_preview_drc_and_repour() {
    use eda_model::{
        Point,
        pcb::{Polygon, Zone},
    };
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), false);
    fs::write(path.with_extension("kicad_dru"),r#"(version 1)
(rule "default high" (condition "A.NetName == 'VCC'")(constraint clearance(min 0.8mm)))
(rule "specific" (condition "A.NetName == 'VCC' && B.NetName == 'GND'")(layer "F.Cu")(constraint clearance(min 0.5mm)))"#).unwrap();
    let mut s = convert_project(&path).unwrap().0;
    let first = s.pcb.tracks[0].clone();
    let second = s.pcb.tracks[1].clone();
    let start = second.vertices[0];
    for delta in [-1, 0, 1] {
        let y = start.y - (first.width + second.width) / 2 - u(500) - delta;
        let line = [
            Point::new(start.x + u(3000), y),
            Point::new(start.x + u(7000), y),
        ];
        let warning = checks::route_preview_warning(
            &s,
            first.net_id,
            first.layer,
            first.width,
            line[0],
            &line[1..],
        );
        assert_eq!(warning.is_some(), delta < 0, "{delta} {warning:?}");
        s.pcb.tracks[0].vertices = line.to_vec();
        assert_eq!(
            checks::drc(&s).iter().any(|f| f.rule_id == "DRC_CLEARANCE"
                && [first.id, second.id]
                    .iter()
                    .all(|id| f.object_ids.contains(id))),
            delta < 0
        );
    }
    s.pcb.tracks[0] = first.clone();
    let mut pour = Polygon::new(
        first.layer,
        Zone::Pour(first.net_id),
        s.pcb.board.outline.clone(),
    );
    pour.remove_dead = false;
    let id = pour.id;
    s.pcb.board.pours.polygons.push(pour);
    for gap in [500, 3000] {
        s.pcb.board.routing.rules[0]
            .pair_um
            .values_mut()
            .for_each(|v| *v = gap);
        let p = &physical::pair_limits(&s, id, second.id)[0];
        assert_eq!(p.required, u(gap));
        assert!((p.gap - p.required).abs() < u(10), "{}", p.gap);
    }
}

#[test]
fn exact_decimal_limits_never_silently_relax_a_connected_dogleg() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), true);
    let pcb = path.with_extension("kicad_pcb");
    let src = fs::read_to_string(&pcb).unwrap();
    fs::write(&pcb,src.replace("(start 50 49)(end 60 49)","(start 50 49)(end 55 48.5)(layer F.Cu)(width 0.2)(net 2))(segment (start 55 48.5)(end 60 49)")).unwrap();
    let rules = path.with_extension("kicad_dru");
    for (kind, bound, raw) in [
        ("diff_pair_uncoupled", "max", "10.0496mm"),
        ("diff_pair_uncoupled", "max", "395.66mil"),
        ("diff_pair_gap", "min", "1.8001mm"),
        ("diff_pair_gap", "max", "70.86mil"),
        ("diff_pair_gap", "opt", "12mil"),
    ] {
        fs::write(
            &rules,
            format!(
                r#"(version 1)
(rule "exact" (condition "A.inDiffPair('CLK')")(layer F.Cu)(constraint {kind} ({bound} {raw})))
(rule "round" (condition "A.NetName == 'CLK_P'")(constraint clearance(min 0.20001mm)))"#
            ),
        )
        .unwrap();
        let (s, r) = convert_project(&path).unwrap();
        assert!(s.pcb.board.signals.empty());
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("exact") && n.contains(raw) && n.contains("whole µm"))
        );
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("round") && n.contains("201 µm"))
        );
        assert_eq!(s.pcb.board.routing.rules[0].clearance, Some(201));
    }
    for (raw, expected) in [
        ("0mm", 0),
        ("0.000mm", 0),
        ("0.0mil", 0),
        ("395mil", 10033),
        ("10.049mm", 10049),
    ] {
        fs::write(&rules,format!(r#"(version 1)
(rule "exact" (condition "A.inDiffPair('CLK')")(layer F.Cu)(constraint diff_pair_uncoupled(max {raw})))"#)).unwrap();
        let s = reopen(&convert_project(&path).unwrap().0);
        assert_eq!(s.pcb.board.signals.rules[0].uncoupled_um, Some(expected));
        let report = &signals::reports(&s)[0];
        assert!((report.uncoupled_mm[1] - 10.0499).abs() < 0.0001);
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.contains("Uncoupled length"))
        );
        assert!(
            checks::drc(&s)
                .iter()
                .all(|f| f.rule_id == "DRC_DIFFERENTIAL_PAIR")
        );
    }
}

#[test]
fn default_membership_is_the_source_class_fallback_on_existing_nets_only() {
    let temp = tempfile::tempdir().unwrap();
    let path = dual(temp.path(), false);
    let mut project: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for pattern in project["net_settings"]["netclass_patterns"]
        .as_array_mut()
        .unwrap()
    {
        pattern["pattern"] = "*".into();
    }
    for scope in ["A.hasNetclass('Default')", "A.NetClass == 'Default'"] {
        fs::write(
            path.with_extension("kicad_dru"),
            format!(
                r#"(version 1)
(rule "fallback" (condition "{scope}")(constraint clearance(min 3mm)))"#
            ),
        )
        .unwrap();
        for complete in [false, true] {
            let mut settings = project.clone();
            if complete {
                let local = &mut settings["net_settings"]["classes"][2];
                for field in [
                    "via_drill",
                    "diff_pair_width",
                    "diff_pair_gap",
                    "microvia_drill",
                    "microvia_diameter",
                    "wire_width",
                    "bus_width",
                ] {
                    local[field] = 0.2.into();
                }
                // Supplies provides the missing via diameter.
            }
            fs::write(&path, serde_json::to_vec(&settings).unwrap()).unwrap();
            let (s, r) = convert_project(&path).unwrap();
            assert!(!r.notices.iter().any(|n| n.contains("unresolved class")));
            let s = reopen(&s);
            let class = s
                .pcb
                .board
                .routing
                .classes
                .iter()
                .find(|c| c.name == "Default")
                .unwrap();
            assert_eq!(class.nets.len(), if complete { 0 } else { 3 });
            let hits = checks::drc(&s)
                .into_iter()
                .filter(|f| f.rule_id == "DRC_CLEARANCE")
                .count();
            assert_eq!(hits == 0, complete);
            assert!(physical::floor(&s.pcb, Some(eda_model::Id::new_v4()), 1).0 < u(3000));
        }
    }
}
