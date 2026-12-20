//! Project-owned four-layer import and negative variants. No KiCad install needed.
use eda_engine::{checks, kicad_project::convert_project, pours};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Layer,
    pcb::{Hatch, PourMode},
    primitive::{Face, Kind},
    stack::native_um,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules/Dual.kicad_pro")
}
fn copy(dir: &Path) -> PathBuf {
    for f in fs::read_dir(source().parent().unwrap()).unwrap() {
        let f = f.unwrap();
        fs::copy(f.path(), dir.join(f.file_name())).unwrap();
    }
    dir.join("Dual.kicad_pro")
}
#[test]
fn four_layer_copper_and_priority_survive_import_and_native_roundtrip() {
    let (s, report) = convert_project(&source()).unwrap();
    assert_eq!(
        (
            report.matching_groups,
            report.schematic_groups,
            report.pcb_groups
        ),
        (1, 1, 1)
    );
    let b = &s.pcb.board;
    assert_eq!(b.layers().len(), 4);
    assert_eq!(s.pcb.vias[0].layer_mask, 5);
    let arc = b.primitives.iter().find(|o| o.kind == Kind::Arc).unwrap();
    let path = arc.path();
    assert!(arc.locked && arc.clockwise);
    assert_eq!(path[0], s.pcb.tracks[0].vertices[1]);
    assert_eq!(path.last().unwrap(), &s.pcb.tracks[1].vertices[0]);
    assert!(path.iter().any(|p| p.y.abs_diff(native_um(11000)) <= 2));
    assert_eq!(arc.net_id, Some(s.pcb.nets[0].id));
    assert_eq!(b.pours.polygons.len(), 2);
    assert_eq!(b.fixed_copper.len(), 1);
    let drop = &b.fixed_copper[0];
    assert_eq!(drop.kind, eda_model::pcb::CopperKind::Teardrop);
    assert_eq!(drop.net_id, arc.net_id);
    assert_eq!(drop.vertices[2].x, native_um(12490));
    for z in &b.pours.polygons {
        assert_eq!(
            (z.pattern.mode, z.pattern.hatch),
            (PourMode::Hatched, Hatch::Grid45)
        );
        assert_eq!(
            (z.pattern.track_width, z.pattern.grid_size),
            (native_um(250), native_um(1000))
        );
    }
    let ko: Vec<_> = b.primitives.iter().filter(|p| p.keepout()).collect();
    assert_eq!(
        (ko.len(), ko[0].face, ko[1].face),
        (2, Face::Top, Face::Bottom)
    );
    assert!(
        ko.iter()
            .all(|p| p.restrictions == [true, false, true, true, true])
    );
    let islands = pours::fill(&s);
    assert!(islands.iter().any(|i| i.bit == 1) && islands.iter().any(|i| i.bit == 4));
    let net = s.pcb.nets[0].id;
    assert_eq!(b.routing.classes.len(), 2);
    assert!(b.routing.classes.iter().all(|c| c.nets == [net]));
    assert_eq!(b.routing.profile().unwrap().ring, 100);
    assert!(
        report
            .notices
            .iter()
            .any(|s| s.contains("Unsupported pair"))
    );
    assert!(!b.routing.rules.iter().any(|r| r.name == "Unsupported pair"));
    let r = checks::physical::resolve(&s, net, 1, &checks::constraints(&s));
    let v = r.settings;
    assert_eq!(v.copper_clearance, native_um(305));
    assert_eq!(v.default_track_width, native_um(150));
    assert_eq!(v.preferred_track_width, Some(native_um(400)));
    assert_eq!(v.maximum_track_width, Some(native_um(650)));
    assert_eq!(
        r.sources[0].map(|n| b.routing.rules[n.unwrap()].name.as_str()),
        ["Route envelope", "KiCad · Local", "Route envelope"]
    );
    assert_eq!(
        v.via_diameter,
        [Some(native_um(500)), Some(native_um(800)), None]
    );
    assert_eq!(
        v.via_drill,
        [Some(native_um(200)), Some(native_um(300)), None]
    );
    assert_eq!(
        checks::physical::settings(&s, net, 2).copper_clearance,
        native_um(270)
    );
    assert!(checks::drc(&s).is_empty());
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("Dual.edaproj");
    save_all(&out, &s).unwrap();
    let after = load_project(&out).unwrap();
    assert_eq!(after.pcb, s.pcb);
    assert!(checks::drc(&after).is_empty());
    let mut broken = after;
    broken.pcb.board.primitives.retain(|p| !p.arc());
    assert!(
        checks::drc(&broken)
            .iter()
            .any(|f| f.rule_id == "DRC_UNROUTED")
    );
}
#[test]
fn preferences_do_not_become_drc_limits_and_partial_rules_stay_scoped() {
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let dru = pro.with_extension("kicad_dru");
    fs::write(
        &dru,
        r#"(version 1)
# (rule "Commented" (constraint track_width (min 4mm)))
(rule "Inner" (layer inner) (constraint track_width (min 0.3mm)))
(rule "Ignored" (condition "A.NetName == 'MISSING'") (constraint clearance (min 1mm)))"#,
    )
    .unwrap();
    let (s, report) = convert_project(&pro).unwrap();
    assert!(report.notices.iter().any(|r| r.contains("Ignored")));
    let n = s.pcb.nets[0].id;
    let settings = |l: Layer| checks::physical::settings(&s, n, l.bit());
    let top = settings(Layer::TopCopper);
    assert_eq!(top.copper_clearance, native_um(150));
    assert_eq!(top.maximum_track_width, None);
    assert_eq!(top.preferred_track_width, Some(native_um(400)));
    assert_eq!(top.default_track_width, native_um(100));
    assert_eq!(
        settings(Layer::Inner(2)).default_track_width,
        native_um(300)
    );
    let findings = checks::drc(&s);
    assert_eq!(findings.len(), 1);
    let f = &findings[0];
    assert_eq!(f.rule_id, "DRC_TRACK_WIDTH");
    assert_eq!(
        (f.measured, f.required),
        (Some(native_um(250)), Some(native_um(300)))
    );
    assert_eq!(f.object_ids, [s.pcb.board.pours.polygons[1].id]);
    assert!(f.explanation.contains("Inner · inner_1"));
}
#[test]
fn unsupported_geometry_does_not_turn_into_solid_or_unrestricted_copper() {
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    let data = fs::read_to_string(&pcb).unwrap();
    for (old, new, msg) in [
        (
            "hatch_orientation 45",
            "hatch_orientation 30",
            "Hatch angle",
        ),
        ("mid 55 49", "mid 55 51", "Degenerate"),
        (
            "layers F.Cu B.Cu",
            "layers F.Cu In9.Cu",
            "outside layer stack",
        ),
        ("tracks not_allowed", "tracks maybe", "Invalid keepout"),
        ("net_name VCC", "net_name OTHER", "disagree"),
    ] {
        fs::write(&pcb, data.replace(old, new)).unwrap();
        let err = convert_project(&pro).err().expect("must block");
        assert!(format!("{err:#}").contains(msg), "{err:#}");
    }
    fs::write(
        &pcb,
        data.replace("hatch_orientation 45", "hatch_orientation 0")
            .replace("mid 55 49", "mid 55 53"),
    )
    .unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    assert_eq!(s.pcb.board.pours.polygons[0].pattern.hatch, Hatch::Grid90);
    assert!(
        !s.pcb
            .board
            .primitives
            .iter()
            .find(|p| p.arc())
            .unwrap()
            .clockwise
    );
}

#[test]
fn explicit_through_only_source_preserves_incompatible_copper_for_review() {
    let dir = tempfile::tempdir().unwrap();
    let file = copy(dir.path());
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let rules = &mut data["board"]["design_settings"]["rules"];
    rules["allow_microvias"] = false.into();
    rules["allow_blind_buried_vias"] = false.into();
    fs::write(&file, data.to_string()).unwrap();
    let (s, report) = convert_project(&file).unwrap();
    assert_eq!(s.pcb.vias[0].layer_mask, 5);
    assert!(
        report
            .notices
            .iter()
            .any(|s| s.contains("DRC_FABRICATION_SPAN"))
    );
}

#[test]
fn nearby_label_is_not_a_direct_pin_attachment() {
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let sheet = tmp.path().join("Channel.kicad_sch");
    let text = fs::read_to_string(&sheet).unwrap();
    assert!(text.contains("(at 53 50 0)"));
    fs::write(sheet, text.replace("(at 53 50 0)", "(at 53.000001 50 0)")).unwrap();
    if let Ok((_, report)) = convert_project(&pro) {
        assert_eq!(report.matching_groups, 0);
    }
}

#[test]
fn preflight_preserves_import_warnings_and_protects_existing_copper() {
    let tmp = tempfile::tempdir().unwrap();
    let (s, _) = convert_project(&copy(tmp.path())).unwrap();
    let file = tmp.path().join("Review.edaproj");
    save_all(&file, &s).unwrap();
    let reopened = load_project(&file).unwrap();
    let r = eda_engine::planning::preflight(&reopened, &Default::default()).unwrap();
    assert!(!r.import_notes.is_empty());
    assert_eq!(r.import_notes, s.pcb.board.routing.import_notes);
    assert!(r.rows.iter().all(|r| r.replaceable.is_empty()));
    for id in s
        .pcb
        .vias
        .iter()
        .map(|v| v.id)
        .chain(s.pcb.tracks.iter().map(|t| t.id))
    {
        assert!(r.rows.iter().any(|r| r.protected.contains(&id)));
    }
}

#[test]
fn guided_bridge_preserves_imported_fanout_and_locked_arc() {
    use eda_engine::{
        Command, Engine,
        planning::{guided::Request, ratsnest},
    };
    let tmp = tempfile::tempdir().unwrap();
    let file = copy(tmp.path());
    let pcb = file.with_extension("kicad_pcb");
    let text = fs::read_to_string(&pcb)
        .unwrap()
        .replace("(end 53 51)", "(end 52 51)");
    fs::write(pcb, text).unwrap();
    let (s, _) = convert_project(&file).unwrap();
    let spec = Request {
        connections: ratsnest(&s),
        layers: vec![Layer::TopCopper],
        guide: vec![],
        width_um: 0,
    };
    assert_eq!(spec.connections.len(), 1);
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), Command::ApplyGuidedRoutes { spec })
        .unwrap();
    let native = tmp.path().join("Bridge.edaproj");
    save_all(&native, e.snapshot()).unwrap();
    let result = load_project(&native).unwrap();
    assert!(ratsnest(&result).is_empty());
    assert_eq!(result.pcb.board.primitives, s.pcb.board.primitives);
    assert_eq!(result.pcb.vias, s.pcb.vias);
    assert!(result.pcb.tracks.starts_with(&s.pcb.tracks));
    assert_eq!(result.pcb.tracks.len(), s.pcb.tracks.len() + 1);
    assert_eq!(result.pcb.board.routing.generated.len(), 1);
}

#[test]
fn excluded_net_scope_never_becomes_a_global_override() {
    let dir = tempfile::tempdir().unwrap();
    let file = copy(dir.path());
    fs::write(
        file.with_extension("kicad_dru"),
        r#"(version 1)
(rule "Exclude supply" (condition "A.NetName != 'VCC'") (constraint track_width (min 2mm)))
(rule "Unknown exclusion" (condition "A.NetName != 'absent'") (constraint track_width (min 3mm)))"#,
    )
    .unwrap();
    let (s, report) = convert_project(&file).unwrap();
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("Unknown exclusion"))
    );
    let path = dir.path().join("reopen.edaproj");
    save_all(&path, &s).unwrap();
    let s = load_project(&path).unwrap();
    let id = s.pcb.nets[0].id;
    assert_eq!(
        s.pcb
            .board
            .routing
            .rules
            .iter()
            .find(|r| r.name == "Exclude supply")
            .unwrap()
            .exclude_nets,
        [id]
    );
    assert!(checks::physical::settings(&s, id, 1).default_track_width < native_um(2000));
}

#[test]
fn only_a_single_global_angle_minimum_can_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let file = copy(dir.path());
    let global = r#"(version 1)(rule "Angle" (constraint track_angle (min 90)))"#;
    for (extra, expected) in [
        ("", Some(90)),
        (
            r#"(rule "Exception" (condition "A.NetName == 'VCC'") (constraint track_angle (min 45)))"#,
            None,
        ),
    ] {
        fs::write(file.with_extension("kicad_dru"), format!("{global}{extra}")).unwrap();
        let (s, report) = convert_project(&file).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let path = dest.path().join("angle.edaproj");
        save_all(&path, &s).unwrap();
        assert_eq!(
            load_project(&path)
                .unwrap()
                .pcb
                .board
                .routing
                .planning
                .min_angle_deg,
            expected
        );
        if expected.is_none() {
            assert!(report.notices.iter().any(|n| n.contains("track_angle")));
        }
    }
}

#[test]
fn exact_pair_clearance_import_preserves_scope_and_reports_unsupported_pairs() {
    let dir = tempfile::tempdir().unwrap();
    let file = copy(dir.path());
    fs::write(file.with_extension("kicad_dru"),r#"(version 1)
 (rule "PV" (condition "A.Type == 'Via' && B.Type == 'Pad'") (constraint clearance (min 0.42mm)))
 (rule "Unmapped" (condition "A.Type == 'Via' && B.Type == 'Text'") (constraint clearance (min 2mm)))"#).unwrap();
    let (s, report) = convert_project(&file).unwrap();
    let path = dir.path().join("pairs.edaproj");
    save_all(&path, &s).unwrap();
    let policy = load_project(&path).unwrap().pcb.board.routing;
    let rule = policy.rules.iter().find(|r| r.name == "PV").unwrap();
    assert_eq!(rule.pair_um["pad_via"], 420);
    assert!(rule.clearance.is_none());
    assert!(report.notices.iter().any(|n| n.contains("Unmapped")));
}

#[test]
fn plot_options_and_aux_origin_do_not_move_board() {
    let d = tempfile::tempdir().unwrap();
    let path = copy(d.path());
    let board = path.with_extension("kicad_pcb");
    let before = convert_project(&path).unwrap().0.pcb;
    fs::write(
        &board,
        fs::read_to_string(&board).unwrap().replace(
            "(setup",
            "(setup(aux_axis_origin 80.7 -22)(pcbplotparams(useauxorigin yes))",
        ),
    )
    .unwrap();
    let (state, report) = convert_project(&path).unwrap();
    assert!(report.notices.iter().any(|n| n.contains("drill origin")));
    assert!(state.output_job.registration.is_none());
    let native = d.path().join("dual.edaproj");
    save_all(&native, &state).unwrap();
    let after = load_project(&native).unwrap().pcb;
    assert_eq!(state.pcb, after);
    assert_eq!(before.board.outline, after.board.outline);
    assert_eq!(before.vias[0].position, after.vias[0].position);
    assert_eq!(before.tracks[0].vertices, after.tracks[0].vertices);
}

#[test]
fn reject_ambiguous_via_drills_and_spans() {
    let d = tempfile::tempdir().unwrap();
    let path = copy(d.path());
    let board = path.with_extension("kicad_pcb");
    let data = fs::read_to_string(&board).unwrap();
    for (field, bad, reason) in [
        (
            "(layers F.Cu In1.Cu)",
            "(layers F.Cu In1.Cu B.Cu)",
            "two copper",
        ),
        ("(layers F.Cu In1.Cu)", "(layers F.Cu B.Cu)", "Blind via"),
        ("(drill 0.3)", "(drill 0.3 0.5)", "round drill"),
        ("(drill 0.3)", "(drill 0.3)(drill 0.4)", "ambiguous drill"),
        ("(drill 0.3)", "(drill 0.3 (offset 0.1 0))", "round drill"),
    ] {
        fs::write(&board, data.replacen(field, bad, 1)).unwrap();
        let err = convert_project(&path)
            .err()
            .expect("ambiguous via imported");
        assert!(err.to_string().contains(reason), "{err}");
    }
}
