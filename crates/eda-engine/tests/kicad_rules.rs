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
    assert_eq!(
        b.routing.profile().unwrap().ring,
        eda_model::Microns::whole(100)
    );
    assert!(
        report
            .notices
            .iter()
            .any(|s| s.contains("Unsupported pair"))
    );
    assert!(!b.routing.rules.iter().any(|r| r.name == "Unsupported pair"));
    let r = checks::physical::resolve(&s, net, 1, &checks::constraints(&s));
    let v = r.settings;
    assert_eq!(v.copper_clearance, 120_000);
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
            "hatch_orientation NaN",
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
        seed_tracks: vec![],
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
    let channel = dir.path().join("Channel.kicad_sch");
    let pcb = file.with_extension("kicad_pcb");
    fs::write(
        &channel,
        fs::read_to_string(&channel)
            .unwrap()
            .replace("(no_connect (at 47 50))", "(global_label RET (at 47 50 0))"),
    )
    .unwrap();
    fs::write(
        &pcb,
        fs::read_to_string(&pcb)
            .unwrap()
            .replacen("(net 1 VCC)", "(net 1 VCC)(net 2 RET)", 1)
            .replace("(size 2 1)", "(size 2 1)(net 2 RET)"),
    )
    .unwrap();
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
    assert_eq!(s.pcb.board.layers().len(), 4);
    let net = |name: &str| s.pcb.nets.iter().find(|n| n.name == name).unwrap().id;
    let id = net("VCC");
    assert!(
        !s.pcb
            .board
            .routing
            .rules
            .iter()
            .any(|r| r.name == "Unknown exclusion")
    );
    assert_eq!(
        checks::physical::settings(&s, net("RET"), 1).default_track_width,
        native_um(2000)
    );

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
    let scoped =
        r#"(rule "Exception" (condition "A.NetName == 'VCC'") (constraint track_angle (min 45)))"#;
    for (rules, expected) in [
        (global.to_owned(), Some(90)),
        (global.replace("90", "60deg"), Some(60)),
        (format!("{global}{scoped}"), None),
        (format!("(version 1){scoped}"), None),
        (global.replace("90", "90.1"), None),
        (global.replace("90", "181"), None),
        (global.replace("90)", "90)(max 120)"), None),
        (
            global.replace(r#""Angle""#, r#"(condition "A.NetName == 3")"#),
            None,
        ),
    ] {
        fs::write(file.with_extension("kicad_dru"), rules).unwrap();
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
 (rule "VP" (layer "F.Cu") (condition "A.Type == 'Pad' && B.Type == 'Via'") (constraint clearance (min 0.38mm)))
 (rule "Fraction" (condition "A.Type == 'Via' && B.Type == 'Via'") (constraint clearance (min 0.2002mm)))
 (rule "Mixed" (condition "A.Type == 'Pad' && B.Type == 'Via' && A.NetName == 'GND'") (constraint clearance (min 1mm)))
 (rule "Unmapped" (condition "A.Type == 'Via' && B.Type == 'Text'") (constraint clearance (min 2mm)))"#).unwrap();
    let (s, report) = convert_project(&file).unwrap();
    let path = dir.path().join("pairs.edaproj");
    save_all(&path, &s).unwrap();
    let mut reopened = load_project(&path).unwrap();
    let policy = &reopened.pcb.board.routing;
    let rule = policy.rules.iter().find(|r| r.name == "PV").unwrap();
    assert_eq!(rule.pair_um["pad_via"], eda_model::Microns::whole(420));
    assert!(rule.clearance.is_none());
    assert_eq!(rule.layer, None);
    let pairs = policy
        .rules
        .iter()
        .filter(|r| !r.pair_um.is_empty())
        .collect::<Vec<_>>();
    assert_eq!(pairs.len(), 3);
    assert_eq!(pairs[0].pair_um["via_via"].nm(), 200200);
    assert_eq!(pairs[1].layer, Some(Layer::TopCopper));
    assert_eq!(pairs[1].pair_um["pad_via"], eda_model::Microns::whole(380));
    assert_eq!(pairs[2], rule);
    for name in ["Mixed", "Unmapped"] {
        assert!(!policy.rules.iter().any(|r| r.name == name));
        assert!(report.notices.iter().any(|n| n.contains(name)));
    }

    let pad = eda_model::Id::new_v4();
    let via = reopened.pcb.vias[0].id;
    reopened.pcb.vias[0].layer_mask = 3;
    reopened
        .pcb
        .board
        .primitives
        .push(eda_model::primitive::Primitive {
            id: pad,
            kind: Kind::Pad,
            face: Face::Multi,
            points: vec![eda_model::Point::new(0, 0)],
            width: native_um(600),
            height: native_um(600),
            drill: native_um(300),
            ..Default::default()
        });
    for scalar in [200, 450] {
        reopened.pcb.board.routing.rules.insert(
            0,
            eda_model::routing::Rule {
                name: format!("Floor {scalar}"),
                clearance: Some(eda_model::Microns::whole(scalar)),
                ..Default::default()
            },
        );
        for (a, b) in [(pad, via), (via, pad)] {
            let limits = checks::physical::pair_limits(&reopened, a, b);
            for (layer, pair) in [(Layer::TopCopper, 380), (Layer::BottomCopper, 420)] {
                let p = limits.iter().find(|p| p.layer == layer).unwrap();
                assert_eq!(p.required, native_um(pair.max(scalar)));
                assert_eq!(p.matrix.is_some(), pair > scalar);
            }
        }
    }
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
    assert!(
        state
            .output_job
            .registration
            .is_some_and(|r| !r.absolute && r.origin_nm[0] != 0)
    );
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

const LOCATORS: &str = r#"
    (solder_mask_margin 0.05)
    (pad "" np_thru_hole circle(at -3 -2)(size 0.65 0.65)(drill 0.65)(layers "F&B.Cu" "*.Mask"))
    (pad "" np_thru_hole circle(at 3 -2)(size 0.65 0.65)(drill 0.65)(layers "*.Mask" "*.Cu")(solder_mask_margin 0.08))
    (pad K thru_hole oval(at -3 3 90)(size 1 2)(drill oval 0.6 1.6)(net 1 VCC)(layers *.Cu *.Mask F.Paste)(property pad_prop_heatsink)(solder_paste_margin -0.03))
    (pad K thru_hole oval(at 3 3 90)(size 1 2)(drill oval 0.6 1.6)(net 1 VCC)(layers *.Cu *.Mask F.Paste))
    (pad K thru_hole circle(at 4 0)(size 1 1)(drill 0.5)(net 1 VCC)(layers *.Cu *.Mask))
"#;

#[test]
fn locating_holes_and_front_stencils_follow_linked_footprint() {
    use eda_engine::{
        Engine, export,
        geometry::{Shape, lands, nonplated_holes},
        solder_mask::{openings, paste_openings, variant_paste_openings},
    };
    use eda_model::{
        Point,
        project::{AssemblyVariant, PartVariation},
    };
    use std::collections::HashSet;
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    // Use independent child sheets so the second placement keeps its original package.
    let root = pro.with_extension("kicad_sch");
    fs::write(
        tmp.path().join("Right.kicad_sch"),
        fs::read_to_string(tmp.path().join("Channel.kicad_sch"))
            .unwrap()
            .replacen(
                "78a13ac9-fe0a-44a2-9fa3-e3c402515dbb",
                &eda_model::Id::new_v4().to_string(),
                1,
            ),
    )
    .unwrap();
    fs::write(
        &root,
        fs::read_to_string(&root)
            .unwrap()
            .replacen("Channel.kicad_sch", "Right.kicad_sch", 1),
    )
    .unwrap();
    let pcb = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&pcb).unwrap();
    let write = |fields: &str| {
        fs::write(
            &pcb,
            template.replacen("(pad A", &format!("{fields} (pad A"), 1),
        )
        .unwrap()
    };
    write(LOCATORS);
    let (state, report) = convert_project(&pro).unwrap();
    assert!(report.board_summary.unwrap().contains("Holes 2 "));
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("pad_prop_heatsink"))
    );
    let path = tmp.path().join("test.edaproj");
    save_all(&path, &state).unwrap();
    let mut s = load_project(&path).unwrap();
    assert_eq!(s.pcb.pads.len(), 7);
    let parent = s
        .pcb
        .components
        .iter()
        .position(|c| c.designator == "D1")
        .unwrap();
    let c = &s.pcb.components[parent];
    let repeated: Vec<_> = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == c.id && p.number == "K")
        .collect();
    assert_eq!(repeated.len(), 4);
    assert_eq!(
        repeated
            .iter()
            .map(|p| p.footprint_pad_id)
            .collect::<HashSet<_>>()
            .len(),
        4
    );
    let ids: HashSet<_> = repeated.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 4);
    assert!(repeated.iter().all(
        |p| p.net_id == Some(s.pcb.nets[0].id) && s.pcb.nets[0].member_pad_ids.contains(&p.id)
    ));
    let omit = AssemblyVariant {
        name: "omit".into(),
        description: String::new(),
        vary_paste: true,
        parts: [(
            c.source_component_id,
            PartVariation {
                not_fitted: true,
                ..Default::default()
            },
        )]
        .into(),
    };
    let mm = |n| native_um(n * 1000u32);
    for bottom in [false, true] {
        let c = &mut s.pcb.components[parent];
        c.bottom = bottom;
        assert_eq!(c.rotation, 90.into());
        let origin = c.position;
        let holes = nonplated_holes(&s);
        assert_eq!(holes.len(), 2);
        let copper = lands(&s);
        for (hole, (dx, margin)) in holes.iter().zip([(-mm(3), 50), (mm(3), 80)]) {
            assert_eq!(
                hole.position,
                Point::new(origin.x - mm(2), origin.y + if bottom { -dx } else { dx })
            );
            assert_eq!(hole.diameter, native_um(650));
            assert!(copper.iter().all(|p| p.object_id != hole.id));
            for face in [1, 2] {
                let mask = openings(&s, &copper, face, 0);
                let mark = mask.iter().find(|m| m.object_id == hole.id).unwrap();
                assert_eq!(mark.shape.center(), hole.position);
                assert!(
                    matches!(mark.shape, Shape::Circle(_,r) if 2.*r==(hole.diameter+2*native_um(margin)) as f64)
                );
                assert!(
                    paste_openings(&s, &copper, face, 0)
                        .iter()
                        .all(|p| p.object_id != hole.id)
                );
            }
        }
        for face in [1, 2] {
            let mask = openings(&s, &copper, face, 0);
            for land in copper
                .iter()
                .filter(|p| ids.contains(&p.object_id) && p.drill.is_some())
            {
                assert_eq!(land.layers & 3, 3);
                let opening = mask.iter().find(|m| m.object_id == land.object_id).unwrap();
                assert_eq!(opening.shape.center(), land.shape.center());
                if let Shape::RoundedRect(a, b, r) = opening.shape {
                    assert_eq!(b.x - a.x, (mm(2) + 2 * native_um(50)) as f64);
                    assert_eq!(b.y - a.y, (mm(1) + 2 * native_um(50)) as f64);
                    assert_eq!(b.y - a.y, 2. * r);
                } else {
                    assert!(matches!(land.shape, Shape::Circle(..)));
                }
            }
            let paste = paste_openings(&s, &copper, face, 0);
            let shields: Vec<_> = paste
                .iter()
                .filter(|p| {
                    ids.contains(&p.object_id)
                        && copper
                            .iter()
                            .any(|l| l.object_id == p.object_id && l.drill.is_some())
                })
                .collect();
            assert_eq!(shields.len(), if bottom == (face == 2) { 2 } else { 0 });
            for p in shields {
                let pad = s.pcb.pads.iter().find(|pad| pad.id == p.object_id).unwrap();
                let d = pad.paste_expansion.unwrap_or_default();
                assert!(
                    matches!(p.shape,Shape::RoundedRect(a,b,r) if b.x-a.x==(mm(2)+2*d) as f64 && b.y-a.y==2.*r && 2.*r==(mm(1)+2*d) as f64)
                );
            }
            assert!(
                variant_paste_openings(&s, &copper, face, 0, Some(&omit))
                    .iter()
                    .all(|p| !ids.contains(&p.object_id))
            );
        }
    }
    let out = tmp.path().join("cam");
    // This test flips a package outside the engine. A stale attached
    // contour must block publication until the host is restored.
    assert!(export::generate(&s, Engine::new(s.clone()).revision(), &out).is_err());
    s.pcb.components[parent].bottom = false;
    export::generate(&s, Engine::new(s.clone()).revision(), &out).unwrap();
    let read = |f: &str| fs::read_to_string(out.join(f)).unwrap();
    assert_eq!(read("plated.drl").matches("G85").count(), 2);
    assert!(read("nonplated.drl").contains("C0.650"));
    write(r#"(pad "" np_thru_hole circle(at 3 -2)(size 0.65 0.65)(drill 0.65)(layers "*.Mask"))"#);
    let (legacy, _) = convert_project(&pro).unwrap();
    let holes = nonplated_holes(&legacy);
    assert_eq!(holes.len(), 1);
    let bore = &holes[0];
    assert_eq!(bore.diameter, native_um(650));
    let copper = lands(&legacy);
    assert!(copper.iter().all(|p| p.object_id != bore.id));
    for face in [1, 2] {
        assert!(
            openings(&legacy, &copper, face, 0)
                .iter()
                .any(|p| p.object_id == bore.id && p.shape.center() == bore.position)
        );
    }
    let output = tmp.path().join("legacy");
    export::generate(&legacy, Engine::new(legacy.clone()).revision(), &output).unwrap();
    let drills = fs::read_to_string(output.join("nonplated.drl")).unwrap();
    assert_eq!(
        drills.lines().filter(|line| line.starts_with('X')).count(),
        1
    );
    assert!(drills.contains("C0.650"));
    for (old, new) in [
        ("solder_mask_margin 0.05", "solder_mask_margin -0.4"),
        ("solder_mask_margin 0.08", "solder_mask_margin -0.4"),
        ("solder_mask_margin 0.08", "solder_mask_margin 5000"),
        ("F&B.Cu", "F.Cu"),
        ("F&B.Cu", "*.Cu F&B.Cu"),
        ("(at -3 -2)", "(at -3)"),
        ("(at -3 -2)", "(at -3 -2 (bad))"),
        ("(at -3 -2)", "(at -3 -2 0 0)"),
        ("\"*.Mask\"", "*.Mask *.Mask"),
        ("(drill 0.65)", "(drill 0.65(offset 0 1))"),
        ("(drill 0.65)", "(drill oval 0.65 1)"),
        ("(drill 0.65)", "(drill 0.5)"),
        ("(drill 0.65)", "(drill 0)"),
        ("(drill 0.65)", "(drill 0.65)(net 1 VCC)"),
        (
            "(solder_mask_margin 0.08)",
            "(solder_mask_margin 0.08)(solder_mask_margin 0.1)",
        ),
        ("F.Paste", "B.Paste"),
        ("F.Paste", "F.Paste B.Paste"),
        ("F.Paste", "*.Paste"),
    ] {
        write(&LOCATORS.replacen(old, new, 1));
        assert!(convert_project(&pro).is_err(), "{old} -> {new}");
    }
}

#[test]
fn repeated_channel_cannot_discard_holes_or_stencils() {
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&pcb).unwrap();
    let both = template.replace("(pad A", &format!("{LOCATORS} (pad A"));
    fs::write(&pcb, &both).unwrap();
    let (state, _) = convert_project(&pro).unwrap();
    assert_eq!(eda_engine::geometry::nonplated_holes(&state).len(), 4);
    for changed in [
        String::new(),
        LOCATORS.replace("F&B.Cu", "B.Cu"),
        LOCATORS.replace(" F.Paste", ""),
        LOCATORS.replace("1.6", "1.5"),
    ] {
        fs::write(&pcb, both.replacen(LOCATORS, &changed, 1)).unwrap();
        if changed.contains("B.Cu") && !changed.contains("F&B.Cu") {
            assert!(convert_project(&pro).is_err());
        } else {
            let (s, _) = convert_project(&pro).unwrap();
            assert_ne!(
                s.pcb.components[0].footprint_id,
                s.pcb.components[1].footprint_id
            );
            assert_eq!(
                eda_engine::geometry::nonplated_holes(&s).len(),
                if changed.is_empty() { 2 } else { 4 }
            );
        }
    }
}

const BORE: &str = r#"(pad "" np_thru_hole circle(at 4 0)(size 1.27 1.27)(drill 1.27)(layers "*.Mask" "*.Cu")(solder_mask_margin 0.08))"#;

#[test]
fn bore_clearance_inheritance_and_rejection() {
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    let original = fs::read_to_string(&pcb).unwrap();
    let board = |default: &str, fields: &str| {
        let pad = BORE.replace("(drill", &format!("{fields}(drill"));
        original.replace("(pad A", &format!("{default}{pad}(pad A"))
    };
    for (version, fields, expected) in [
        ("20241229", "", 1700),
        ("20241229", "(clearance 0)", 0),
        ("20240108", "(clearance 0)", 1700),
        ("20241229", "(clearance 0.4)", 400),
    ] {
        fs::write(
            &pcb,
            board("(clearance 1.7)", fields).replace("20241229", version),
        )
        .unwrap();
        let (s, _) = convert_project(&pro).unwrap();
        assert_eq!(
            s.footprints
                .footprints
                .iter()
                .flat_map(|f| &f.holes)
                .next()
                .unwrap()
                .clearance,
            Some(native_um(expected))
        );
    }
    for bad in [
        "(clearance -0.001)",
        "(clearance 0.0000001)",
        "(clearance 1e9)",
        "(clearance nan)",
        "(clearance 1 2)",
        "(clearance)",
        "(clearance 1)(clearance 2)",
    ] {
        for data in [board(bad, ""), board("", bad)] {
            fs::write(&pcb, data).unwrap();
            assert!(convert_project(&pro).is_err(), "{bad}");
        }
    }
    for (fp, pad) in [("(clearance 1)", ""), ("", "(clearance 1)")] {
        let hole = BORE.replace("(at 4 0)", &format!("(at 0 0){pad}"));
        fs::write(&pcb,original.replace("(gr_rect",&format!(r#"(footprint "Hole" (layer F.Cu)(uuid 304fc99a-e966-424a-aa18-8f4ed2a59e09)(at 43 43)(property Reference H1){fp}{hole})(gr_rect"#))).unwrap();
        let err = convert_project(&pro).err().unwrap();
        assert!(
            format!("{err:#}").contains("unsupported local clearance"),
            "{err:#}"
        );
    }
}

#[test]
fn bore_clearance_controls_copper_only() {
    use eda_engine::{
        Engine, export,
        geometry::{Shape, lands, nonplated_holes},
        route_nodes, solder_mask,
    };
    use eda_model::Point;
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    fs::write(
        &pcb,
        fs::read_to_string(&pcb)
            .unwrap()
            .replace("(pad A", &format!("(clearance 1.7){BORE}(pad A")),
    )
    .unwrap();
    let (s, report) = convert_project(&pro).unwrap();
    assert!(report.notices.iter().any(|n| n.contains("drill-to-copper")));
    let file = tmp.path().join("Bores.edaproj");
    save_all(&file, &s).unwrap();
    let mut s = load_project(&file).unwrap();
    let holes = nonplated_holes(&s);
    assert_eq!(holes.len(), 2);
    let h = &holes[0];
    assert_ne!(h.id, holes[1].id);
    assert_eq!(h.diameter, 500000);
    let mask = solder_mask::openings(&s, &lands(&s), 1, 0);
    assert!(mask.iter().any(|o| o.object_id == h.id
        && matches!(o.shape,Shape::Circle(_,r) if r==250000.+native_um(80) as f64)));
    let out = tmp.path().join("cam");
    export::generate(&s, Engine::new(s.clone()).revision(), &out).unwrap();
    assert!(
        fs::read_to_string(out.join("nonplated.drl"))
            .unwrap()
            .contains("C1.270")
    );
    let mut legacy = serde_json::to_value(
        s.footprints
            .footprints
            .iter()
            .flat_map(|f| &f.holes)
            .next()
            .unwrap(),
    )
    .unwrap();
    legacy.as_object_mut().unwrap().remove("clearance");
    assert_eq!(
        serde_json::from_value::<eda_model::schematic::FootprintHole>(legacy)
            .unwrap()
            .clearance,
        None
    );

    let via = s.pcb.vias[0].id;
    s.pcb.vias[0].position = Point::new(native_um(3000), native_um(3000));
    let before = s.clone();
    let target = Point::new(h.position.x + native_um(2000), h.position.y);
    let err = route_nodes::drag_via(&mut s, via, target).unwrap_err();
    assert!(err.to_string().contains("Mounting hole clearance"), "{err}");
    assert_eq!(s, before);
    s.pcb.vias[0].position = target;
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.object_ids == [h.id, via] && f.required == Some(native_um(1700)))
    );
    let mut near_pad = s.clone();
    let component = near_pad.pcb.components[0].id;
    let pad = near_pad
        .pcb
        .pads
        .iter()
        .find(|p| p.component_id == component && p.number == "A")
        .unwrap();
    let pad_id = pad.id;
    near_pad
        .footprints
        .footprints
        .iter_mut()
        .flat_map(|fp| &mut fp.holes)
        .next()
        .unwrap()
        .position = Point::new(native_um(4000) - native_um(1000), 0);
    assert!(
        checks::drc(&near_pad)
            .iter()
            .any(|f| f.object_ids == [h.id, pad_id] && f.required == Some(native_um(1700)))
    );
    for floor in [200, 2000] {
        s.pcb.board.pours.imported_rules.as_mut().unwrap().hole = native_um(floor);
        let limit = native_um(1700.max(floor));
        for delta in [-1, 0, 1] {
            let track = &mut s.pcb.tracks[0];
            track.layer = Layer::Inner(2);
            track.width = 100000;
            let x = h.position.x + 300000 + limit + delta;
            track.vertices = vec![
                Point::new(x, h.position.y - 100000),
                Point::new(x, h.position.y + 100000),
            ];
            let id = track.id;
            let violation = checks::drc(&s)
                .into_iter()
                .find(|f| f.object_ids == [h.id, id]);
            assert_eq!(
                violation.map(|f| (f.measured, f.required)),
                (delta < 0).then_some((Some(limit + delta), Some(limit)))
            );
        }
    }
}

#[test]
fn package_lengths_seed_matching_pads_once() {
    use eda_engine::{eco, signals::timing::reports};
    use eda_model::{ProjectRevision, timing};
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&pcb).unwrap();
    let board =
        |fields: &str| template.replace("(pad K smd rect", &format!("(pad K smd rect{fields}"));
    for bad in [
        "(die_length 0.0001)",
        "(die_length 1.000000000000001)",
        "(die_length 4294967.296)",
        "(die_length -1)",
        "(die_length)",
        "(die_length bad)",
        "(die_length 1 2)",
        "(die_length 0)(die_length 1)",
    ] {
        fs::write(&pcb, board(bad)).unwrap();
        let err = convert_project(&pro).err().unwrap();
        assert!(format!("{err:#}").contains("die_length"), "{err:#}");
    }
    fs::write(
        &pcb,
        template.replacen("(pad K smd rect", "(pad K smd rect(die_length 0.01)", 1),
    )
    .unwrap();
    assert!(convert_project(&pro).is_err());
    fs::write(
        &pcb,
        board("(die_length 0.01)").replace("(pad A smd rect", "(pad A smd rect(die_length 0)"),
    )
    .unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    let file = tmp.path().join("Timing.edaproj");
    save_all(&file, &s).unwrap();
    let mut s = load_project(&file).unwrap();
    let pads = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.number == "K")
        .map(|p| (p.id, p.component_id))
        .collect::<Vec<_>>();
    assert_eq!(s.pcb.board.timing.pins.len(), 2);
    for &(id, _) in &pads {
        assert_eq!(s.pcb.board.timing.pins[&id], 10);
    }
    assert!(s.pcb.board.timing.package_fs_mm.is_none());
    // A straight route makes the package contribution independently measurable.
    s.pcb.board.primitives.clear();
    s.pcb.tracks.truncate(1);
    s.pcb.tracks[0].vertices[1] = s.pcb.tracks[0].vertices[0];
    s.pcb.tracks[0].vertices[1].x = native_um(20000);
    s.pcb.vias.clear();
    s.pcb.board.timing.paths.push(timing::Path {
        name: "Supply".into(),
        legs: vec![timing::Leg {
            start: pads[0].0,
            end: pads[1].0,
        }],
        ..Default::default()
    });
    let row = &reports(&s)[0];
    assert_eq!(row.package_mm, 0.02);
    assert!((row.signal_mm.unwrap() - 10.02).abs() < 0.00001, "{row:?}");
    assert_eq!(row.delay_ps, None);
    s.pcb.board.timing.paths.clear();
    s.pcb.board.timing.pins.insert(pads[0].0, 123);
    // Retire one occurrence by severing just its schematic link.
    s.pcb
        .components
        .iter_mut()
        .find(|c| c.id == pads[1].1)
        .unwrap()
        .source_component_id = eda_model::Id::new_v4();
    let proposal = eco::propose(&s, ProjectRevision::new_session());
    let row=proposal.rows.iter().find(|r|matches!(r.operation,eco::EcoOperation::RemoveComponent{pcb_component_id} if pcb_component_id==pads[1].1)).unwrap();
    eco::execute(&mut s, &proposal, &[row.id]);
    assert_eq!(s.pcb.board.timing.pins, [(pads[0].0, 123)].into());
}

#[test]
fn bore_void_moves_with_parent_and_returns_on_undo() {
    use eda_engine::{
        Command, Coordinate, Engine,
        geometry::{inside_polygon, nonplated_holes},
    };
    use eda_model::{Point, Unit};
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    fs::write(
        &pcb,
        fs::read_to_string(&pcb)
            .unwrap()
            .replace("(pad A", &format!("(clearance 1.7){BORE}(pad A")),
    )
    .unwrap();
    let (mut s, _) = convert_project(&pro).unwrap();
    let plane = &mut s.pcb.board.stack[2];
    plane.plane = Some(s.pcb.nets[0].id);
    let bit = plane.layer.bit();
    let covered = |s: &eda_model::ProjectState, p: Point| {
        pours::fill(s).iter().filter(|a| a.bit == bit).any(|a| {
            a.contours
                .iter()
                .filter(|ring| {
                    inside_polygon(
                        p.into(),
                        &ring
                            .iter()
                            .map(|&[x, y]| eda_engine::geometry::P { x, y })
                            .collect::<Vec<_>>(),
                    )
                })
                .count()
                % 2
                == 1
        })
    };
    let parent = &s.pcb.components[0];
    let component_id = parent.id;
    let h = nonplated_holes(&s)[0].clone();
    let probe = Point::new(h.position.x + native_um(2000), h.position.y);
    assert!(!covered(&s, probe));
    assert!(covered(
        &s,
        Point::new(h.position.x + native_um(2400), h.position.y)
    ));
    let mut engine = Engine::new(s);
    let tx = engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id,
                position: Coordinate {
                    x: "12".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0.into(),
                bottom: true,
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    let moved = nonplated_holes(engine.snapshot())[0].clone();
    assert_eq!(moved.id, h.id);
    assert_ne!(moved.position, h.position);
    assert!(covered(engine.snapshot(), probe));
    assert!(!covered(
        engine.snapshot(),
        Point::new(moved.position.x + native_um(2000), moved.position.y)
    ));
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert!(!covered(engine.snapshot(), probe));
}

#[test]
fn dragging_bores_checks_inner_fills_and_graphic_copper() {
    use eda_model::{
        Id, Point,
        pcb::{BoardGraphic, CopperKind, FixedCopper, GraphicMaterial},
    };
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    let bore = BORE.replace("(at 4 0)", "(at 6 0)(clearance 1.7)");
    fs::write(
        &pcb,
        fs::read_to_string(&pcb)
            .unwrap()
            .replace("(pad A", &format!("{bore}(pad A")),
    )
    .unwrap();
    let (mut s, _) = convert_project(&pro).unwrap();
    s.pcb.tracks.clear();
    s.pcb.board.primitives.clear();
    s.pcb.vias.clear();
    let id = Id::new_v4();
    let point = |x, y| Point::new(native_um(x), native_um(y));
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "D1")
        .unwrap()
        .id;
    let target = point(7000, 10000);
    let a = point(7000, 17000);
    let b = point(8000, 17500);
    s.pcb.board.drops = Default::default();
    s.pcb.board.fixed_copper = vec![FixedCopper {
        id,
        kind: CopperKind::Fill,
        layer: Layer::Inner(1),
        net_id: None,
        vertices: FixedCopper::rectangle(a, b),
        locked: false,
    }];
    let blocked = |s: &mut eda_model::ProjectState| {
        let before = s.clone();
        let error = eda_engine::drag_component(s, c, target).unwrap_err();
        assert!(
            error.to_string().contains("Mounting hole clearance"),
            "{error}"
        );
        assert_eq!(*s, before);
        let mut trial = before;
        trial
            .pcb
            .components
            .iter_mut()
            .find(|p| p.id == c)
            .unwrap()
            .position = target;
        assert!(
            checks::drc(&trial)
                .iter()
                .any(|f| f.object_ids.contains(&id)
                    && f.rule_id == "DRC_DRILL_COPPER"
                    && f.required == Some(native_um(1700)))
        );
    };
    blocked(&mut s);
    s.pcb.board.fixed_copper.clear();
    s.pcb.board.graphics.push(BoardGraphic {
        locked: false,
        id,
        bottom: true,
        material: GraphicMaterial::Copper,
        triangles: vec![[a, point(8000, 17000), b]],
    });
    blocked(&mut s);
    s.pcb.board.graphics.clear();
    eda_engine::drag_component(&mut s, c, target).unwrap();
}

// Two occurrences share pinless artwork. Neither identity nor exclusion depends
// on a mechanical designator prefix, part name or a particular library.
fn mounting_pair(dir: &Path) -> PathBuf {
    let project = copy(dir);
    let sheet = project.with_extension("kicad_sch");
    let board = project.with_extension("kicad_pcb");
    let mut sch = fs::read_to_string(&sheet)
        .unwrap()
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .to_owned();
    let mut pcb = fs::read_to_string(&board)
        .unwrap()
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .to_owned();
    sch.push_str(r#"(lib_symbols (symbol "Fixture:Disc" (property Reference X)(property Footprint "Local:Ring")
        (symbol "Disc_0_1"(circle(center 0 0)(radius 1.27)(stroke(width 1.27)(type default))(fill(type none))))))"#);
    for (n, x, lock) in [(1, 45, "no"), (2, 65, "yes")] {
        let id = format!("11111111-aaaa-4444-8888-00000000000{n}");
        sch.push_str(&format!(r#"(symbol(lib_id "Fixture:Disc")(at {x} 80 90)(unit 1)
          (on_board yes)(in_bom no)(exclude_from_sim yes)(dnp yes)(uuid {id})
          (property Reference X{n})(property Value Ring)(property Footprint "Local:Ring")
          (instances(project Dual(path "/90129555-d370-4e4a-ade1-f6f82cd4287b"(reference X{n})(unit 1)))))"#));
        pcb.push_str(&format!(r#"(footprint "Local:Ring"(layer F.Cu)(locked {lock})(at {x} 45 90)
          (uuid 22222222-aaaa-4444-8888-00000000000{n})(path "/{id}")
          (property Reference X{n}(layer F.SilkS)(hide yes))(property Value Ring(layer F.Fab))
          (attr exclude_from_pos_files exclude_from_bom dnp)
          (fp_circle(center 0 0)(end 0 2.6)(stroke(width 0.05)(type solid))(fill no)(layer F.CrtYd))
          (fp_circle(center 0 0)(end -2.35 0)(stroke(width 0.15)(type solid))(fill no)(layer Cmts.User))
          (pad "" np_thru_hole circle(at 0 0)(size 2.7 2.7)(drill 2.7)(layers "F&B.Cu" "*.Mask")
             (clearance 1.3)(solder_mask_margin 1.3)))"#));
    }
    fs::write(sheet, sch + ")").unwrap();
    fs::write(board, pcb + ")").unwrap();
    project
}

#[test]
fn mounting_pair_is_linked_after_reopen_but_never_assembled() {
    use eda_engine::{
        Engine, assembly, eco, export, geometry, kicad_project::convert_schematic, variants,
    };
    use eda_model::{
        Id, ProjectRevision,
        project::{AssemblyVariant, PartVariation},
    };
    let dir = tempfile::tempdir().unwrap();
    let project = mounting_pair(dir.path());
    let (mut initial, _) = convert_schematic(&project).unwrap();
    let proposal = eco::propose(&initial, ProjectRevision::new_session());
    let ids = proposal.rows.iter().map(|r| r.id).collect::<Vec<_>>();
    assert!(
        eco::execute(&mut initial, &proposal, &ids)
            .pending
            .is_empty()
    );
    assert_eq!(geometry::nonplated_holes(&initial).len(), 2);
    let (s, report) = convert_project(&project).unwrap();
    assert!(report.board_summary.unwrap().contains("Holes 2 "));
    let path = dir.path().join("pair.edaproj");
    save_all(&path, &s).unwrap();
    let mut s = load_project(&path).unwrap();
    assert_eq!(s.pcb.pads.len(), 4);
    assert_eq!(geometry::nonplated_holes(&s).len(), 2);
    assert!(s.pcb.board.mounting_holes.is_empty());
    assert!(
        eco::propose(&s, ProjectRevision::new_session())
            .rows
            .is_empty()
    );
    let mut fitted = AssemblyVariant {
        name: "Forced".into(),
        description: String::new(),
        vary_paste: true,
        parts: Default::default(),
    };
    for c in s
        .pcb
        .components
        .iter()
        .filter(|c| c.designator.starts_with('X'))
    {
        let part = s
            .schematic
            .components
            .iter()
            .find(|p| p.id == c.source_component_id)
            .unwrap();
        assert_eq!(part.designator, c.designator);
        assert_eq!(part.rotation, 270);
        assert_eq!(part.value, "Ring");
        assert_eq!(c.rotation, 90.into());
        assert!(!c.legend.as_ref().unwrap().visible);
        assert_eq!(
            s.pcb.board.placement.locked.contains(&c.id),
            c.designator == "X2"
        );
        let f = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .unwrap();
        let symbol = s
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == part.symbol_id)
            .unwrap();
        assert!(f.valid_mounting_hole(symbol));
        assert_eq!(f.holes[0].clearance, Some(native_um(1300)));
        assert_eq!(f.holes[0].mask_expansion, Some(native_um(1300)));
        let (a, b) = geometry::footprint_bounds(f);
        assert_eq!((a.x, b.x), (-native_um(2600), native_um(2600)));
        assert_eq!(f.details.drawings.len(), 2);
        let room = eda_engine::placement::enclose(&s, &[c.id], 0);
        assert_eq!(
            room.iter().map(|p| p.x).max().unwrap() - room.iter().map(|p| p.x).min().unwrap(),
            2 * native_um(2600)
        );
        assert!(
            !eda_engine::simulation::schematic_targets(&s)
                .0
                .contains_key(&c.designator)
        );
        assert_eq!(f.details.drawings[1].layer, "Cmts.User");
        assert_eq!(f.details.drawings[1].width, native_um(150));
        fitted.parts.insert(part.id, PartVariation::default());
    }
    let id = Id::new_v4();
    s.manifest.variants.insert(id, fitted);
    s.output_job.variant_id = Some(id);
    assert_eq!(assembly::placement_table(&s).rows.len(), 2);
    assert!(!variants::consolidated_bom(&s).contains("Ring"));
    assert!(!assembly::bom_csv(&s).contains("Ring"));
    let out = dir.path().join("cam");
    export::generate(&s, Engine::new(s.clone()).revision(), &out).unwrap();
    let drills = fs::read_to_string(out.join("nonplated.drl")).unwrap();
    assert!(drills.contains("C2.700"));
    assert_eq!(drills.lines().filter(|l| l.starts_with('X')).count(), 2);
    for entry in fs::read_dir(&out).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "drl") && path != out.join("nonplated.drl") {
            assert!(!fs::read_to_string(path).unwrap().contains("C2.700"));
        }
    }
    s.schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "X1")
        .unwrap()
        .designator = "X3".into();
    let proposal = eco::propose(&s, ProjectRevision::new_session());
    assert_eq!(proposal.rows.len(), 1);
    assert!(
        eco::execute(&mut s, &proposal, &[proposal.rows[0].id])
            .pending
            .is_empty()
    );
    for name in ["X2", "X3"] {
        assert!(
            s.pcb
                .components
                .iter()
                .any(|p| p.designator == name && !p.legend.as_ref().unwrap().visible)
        );
    }
}

#[test]
fn mounting_pair_rejects_conflicts_before_conversion() {
    use eda_engine::kicad_project::{PartCheck, inspect};
    let dir = tempfile::tempdir().unwrap();
    let project = mounting_pair(dir.path());
    for (ext, old, new) in [
        (
            "kicad_sch",
            "property Footprint \"Local:Ring\"",
            "property Footprint",
        ),
        ("kicad_sch", "in_bom no", "in_bom no yes"),
        ("kicad_sch", "dnp yes", "dnp yes no"),
        ("kicad_sch", "dnp yes", "in_pos_files 1"),
        ("kicad_pcb", "exclude_from_pos_files", "dnp"),
        ("kicad_sch", "at 45 80 90", "at 45 80 (angle 90)"),
        ("kicad_sch", "at 45 80 90", "at 45 80 90.0"),
        ("kicad_pcb", "layer F.CrtYd", "layer F.CrtYd F.Cu"),
        ("kicad_pcb", "locked no)(at 45", "locked yes no)(at 45"),
        ("kicad_pcb", "at 45 45 90", "at 45 45 (angle 90)"),
        ("kicad_pcb", "(hide yes)", "(hide)"),
        ("kicad_pcb", "(hide yes)", "(hide yes)(hide no)"),
        ("kicad_pcb", "(hide yes)", "(hide yes no)"),
        (
            "kicad_pcb",
            "end 0 2.6)(stroke(width 0.05",
            "end 0 2.6)(stroke(width inf",
        ),
        (
            "kicad_pcb",
            "end 0 2.6)(stroke(width 0.05",
            "end 0 2.6)(stroke(width 999999",
        ),
        (
            "kicad_pcb",
            "end 0 2.6)(stroke(width 0.05",
            "end 0 2.6)(stroke(width 0.00000001",
        ),
        ("kicad_sch", "(on_board yes)", "(on_board yes)(pin 1)"),
        ("kicad_pcb", "end 0 2.6", "end 0 0"),
        ("kicad_pcb", "(drill 2.7)", "(drill 2.6)"),
        ("kicad_pcb", "(drill 2.7)", "(drill 2.7)(net 1 VCC)"),
        (
            "kicad_pcb",
            "(fp_circle",
            "(pad 1 smd rect(at 0 0)(size 1 1)(layers F.Cu F.Mask))(fp_circle",
        ),
        ("kicad_pcb", "(path \"/11111111", "(path \"/33333333"),
    ] {
        let file = project.with_extension(ext);
        let original = fs::read_to_string(&file).unwrap();
        assert!(original.contains(old));
        fs::write(&file, original.replacen(old, new, 1)).unwrap();
        let report = inspect(&project).unwrap();
        assert!(
            !report.diagnostics.is_empty()
                || report
                    .part_check
                    .values()
                    .any(|p| matches!(p, PartCheck::Blocked(_))),
            "{old}"
        );
        assert!(convert_project(&project).is_err(), "{old}");
        fs::write(file, original).unwrap();
    }
}

#[test]
fn mounting_pair_moves_and_undoes_independently() {
    use eda_engine::{Command, Coordinate, Engine, geometry::nonplated_holes};
    use eda_model::Unit;
    let dir = tempfile::tempdir().unwrap();
    let (state, _) = convert_project(&mounting_pair(dir.path())).unwrap();
    let file = dir.path().join("move.edaproj");
    save_all(&file, &state).unwrap();
    let mut engine = Engine::new(load_project(&file).unwrap());
    let before = nonplated_holes(engine.snapshot());
    for (name, locked) in [("X2", true), ("X1", false)] {
        let component_id = engine
            .snapshot()
            .pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap()
            .id;
        let moved = engine.execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id,
                position: Coordinate {
                    x: "8".into(),
                    y: "15".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 180.into(),
                bottom: true,
            },
        );
        if locked {
            assert!(moved.is_err());
            continue;
        }
        let transaction_id = moved.unwrap().transaction_id.unwrap();
        let after = nonplated_holes(engine.snapshot());
        assert_eq!(before.iter().filter(|h| after.contains(h)).count(), 1);
        engine
            .execute(engine.revision(), Command::Undo { transaction_id })
            .unwrap();
        assert_eq!(nonplated_holes(engine.snapshot()), before);
    }
}

#[test]
fn eco_drawings_follow_repeated_footprints_without_changing_the_board() {
    use eda_model::Point;
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let board = project.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap().replace(
        "(pad A",
        "(fp_rect (start -2 -2)(end 2 2)(layer F.CrtYd)(width 0.05)) (pad A",
    );
    fs::write(&board, &template).unwrap();
    let (control, _) = convert_project(&project).unwrap();
    let lines =
        "(fp_line(start -8.35 2.2)(end 8.4 -2.2)(stroke(width 0.05)(type solid))(layer Eco1.User))
                 (fp_line(start 3 9)(end -4 0)(width 0.127)(layer User.Eco2))";
    fs::write(
        &board,
        template.replace("(pad A", &format!("{lines}(pad A")),
    )
    .unwrap();
    let (state, _) = convert_project(&project).unwrap();
    let out = dir.path().join("Dual.edaproj");
    save_all(&out, &state).unwrap();
    let saved = load_project(&out).unwrap();
    assert!(checks::drc(&saved).is_empty());
    assert_eq!(
        saved.pcb.board.primitives.len(),
        control.pcb.board.primitives.len()
    );
    assert_eq!(saved.pcb.components.len(), 2);
    for c in &saved.pcb.components {
        assert_eq!(c.rotation, 90.into());
        let f = saved
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .unwrap();
        assert_eq!(
            f.details.courtyard,
            control
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == control.pcb.components[0].footprint_id)
                .unwrap()
                .details
                .courtyard
        );
        let paths = &f.details.drawings;
        assert_eq!(paths.len(), 3);
        assert_eq!(paths[1].layer, "Eco1.User");
        assert_eq!(paths[1].width, native_um(50));
        assert_eq!(
            paths[1].points,
            [
                Point::new(-native_um(8350), -native_um(2200)),
                Point::new(native_um(8400), native_um(2200))
            ]
        );
        assert_eq!(paths[2].layer, "User.Eco2");
        assert_eq!(paths[2].width, native_um(127));
        assert_eq!(
            paths[2].points,
            [
                Point::new(native_um(3000), -native_um(9000)),
                Point::new(-native_um(4000), 0)
            ]
        );
    }
    for other in [
        lines.replace("8.35", "7.35"),
        lines.replace("Eco1.User", "User.Eco1"),
        String::new(),
    ] {
        let input = template
            .replacen("(pad A", &format!("{other}(pad A"), 1)
            .replacen(
                "(property Reference D2 (layer F.SilkS))",
                &format!("(property Reference D2 (layer F.SilkS)){lines}"),
                1,
            );
        fs::write(&board, input).unwrap();
        let (s, _) = convert_project(&project).unwrap();
        assert_eq!(s.pcb.board.drawings.overrides.len(), 1);
        assert_eq!(
            eda_engine::drawings::placed(&s).len(),
            if other.is_empty() { 4 } else { 6 }
        );
    }
}

#[test]
fn invalid_eco_lines_block_inspection_and_conversion() {
    use eda_engine::kicad_project::{PartCheck, inspect};
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let board = project.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap();
    let line = "(fp_line(start 1 2)(end 1 4)(stroke(width 0.1)(type dash))(layer User.Eco2))";
    for invalid in [
        line.replace("dash", "unknown"),
        line.replace("dash", "unknown")
            .replace("User.Eco2", "User.Eco1"),
        line.replace("dash", "unknown")
            .replace("User.Eco2", "Eco1.User"),
        line.replace("dash", "unknown")
            .replace("User.Eco2", "Eco2.User"),
        line.replace("User.Eco2", "Eco3.User")
            .replace("dash", "solid"),
        line.replace("dash", "default")
            .replace("(layer User.Eco2)", "(layer F.Paste)(layer User.Eco2)"),
        line.replace("dash", "default")
            .replace("(layer User.Eco2)", "(layer User.Eco2)(layer F.Paste)"),
        line.replace("dash", "solid").replace("0.1", "0.0000001"),
        line.replace("dash", "solid").replace("1 4", "1 2"),
        line.replace("dash", "solid").replace("1 4", "1 4 2"),
        line.replace("dash", "solid").replace("1 4", "NaN 4"),
        line.replace("dash", "solid").replace("1 4", "1e20 4"),
        line.replace("dash", "solid")
            .replace("(stroke", "(width 0.2)(stroke"),
        line.replace("dash", "solid extra"),
        line.replace("dash", "solid").replace("0.1", "0.1 0.5"),
    ] {
        fs::write(
            &board,
            template.replace("(pad A", &format!("{invalid}(pad A")),
        )
        .unwrap();
        let report = inspect(&project).unwrap();
        assert_eq!(report.part_check.len(), 2);
        assert!(
            report
                .part_check
                .values()
                .all(|check| matches!(check, PartCheck::Blocked(_))),
            "{invalid}"
        );
        assert!(convert_project(&project).is_err(), "{invalid}");
    }
}

#[test]
fn ambiguous_graphic_layers_cannot_reach_manufacturing() {
    use eda_engine::kicad_project::{PartCheck, inspect};
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let board = project.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap();
    for (graphic, film) in [
        ("fp_arc(start 1 0)(mid 0 1)(end -1 0)", "F.Paste"),
        ("fp_rect(start 1 0)(end -1 2)(fill yes)", "F.Paste"),
        ("fp_poly(pts(xy 0 0)(xy 2 0)(xy 1 1))(fill yes)", "F.Cu"),
        ("fp_circle(center 0 0)(end 2 0)", "F.SilkS"),
        ("fp_line(start 1 0)(end -1 0)", "F.Paste"),
    ] {
        for layer in [format!("{film} Eco1.User"), format!("Eco1.User {film}")] {
            let invalid = format!("({graphic}(layer {layer})(stroke(width 0.12)(type solid)))");
            fs::write(
                &board,
                template.replace("(pad A", &format!("{invalid}(pad A")),
            )
            .unwrap();
            let report = inspect(&project).unwrap();
            assert_eq!(report.part_check.len(), 2);
            assert!(
                report.part_check.values().all(
                    |check| matches!(check, PartCheck::Blocked(reason) if reason.contains("layer"))
                ),
                "{invalid}"
            );
            assert!(convert_project(&project).is_err(), "{invalid}");
        }
    }
}

#[test]
fn repeated_overlay_text_keeps_multiplicity_on_shared_footprints() {
    use eda_engine::{kicad_project::convert_schematic, library::open_source};
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let board = project.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap();
    let (first, second) = template.split_once("(at 60 50 90)").unwrap();
    let visible = r#"(fp_text user "M.2 M Key" (at 2 3 0)(unlocked yes)(layer F.SilkS)(effects(font(size 1 1)(thickness 0.1))(justify left bottom)))"#;
    let hidden = "(fp_text user A (at -2 3 0)(unlocked yes)(hide yes)(layer B.SilkS)(effects(font(size 1 1)(thickness 0.1))(justify right mirror)))";
    let add = |part: &str, labels: &str| part.replace("(pad A", &format!("{labels}(pad A"));
    let write = |angle, a: &str, b: &str| {
        let mut other = add(second, b);
        if angle == 180 {
            other = other
                .replace("(at 1 0 90)", "(at 1 0 180)")
                .replace("(at -1 0)", "(at -1 0 90)");
        }
        fs::write(
            &board,
            format!("{}(at 60 50 {angle}){other}", add(first, a)),
        )
        .unwrap()
    };
    let a = format!("{visible}{hidden}{visible}");
    let b = format!("{hidden}{visible}{visible}");
    write(90, &a, &b);
    let (s, _) = convert_project(&project).unwrap();
    let out = dir.path().join("Dual.edaproj");
    save_all(&out, &s).unwrap();
    let reopened = load_project(&out).unwrap();
    assert_eq!(reopened.footprints.footprints, s.footprints.footprints);
    let f = reopened
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == reopened.pcb.components[0].footprint_id)
        .unwrap();
    assert_eq!(f.details.captions.len(), 3);
    assert_eq!(f.details.captions[0].text, "M.2 M Key");
    assert!(f.details.captions[1].hidden_text());
    assert!(f.legend.is_empty());
    for c in &s.pcb.components {
        let labels: Vec<_> = s
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.caption_owner() == Some(c.id))
            .collect();
        assert_eq!(labels.len(), 3);
        assert_eq!(labels.iter().filter(|p| p.hidden_text()).count(), 1);
        for p in labels {
            assert_eq!(eda_engine::legend::marks(p).is_empty(), p.hidden_text());
        }
    }

    // A rotated second placement can encode the same local text in another order.
    write(180, &a, &b.replace("3 0)", "3 90)"));
    convert_schematic(&project).unwrap();
    for changed in [
        String::new(),
        format!("{visible}{hidden}"),
        b.replace("0.1", "0.2"),
        b.replace("Key", "KEY"),
        b.replace("hide yes", "hide no"),
        b.replace("left", "right"),
        b.replace("2 3", "2 4"),
        b.replace("mirror", "bottom"),
    ] {
        write(90, &a, &changed);
        let (s, _) = convert_project(&project).unwrap();
        let count = s
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.caption_owner().is_some())
            .count();
        assert_eq!(count, 3 + changed.matches("fp_text").count());
        assert_eq!(
            s.pcb.components[0].footprint_id,
            s.pcb.components[1].footprint_id
        );
    }
    write(90, "", &a);
    let (s, _) = convert_project(&project).unwrap();
    assert_eq!(
        s.pcb.components[0].footprint_id,
        s.pcb.components[1].footprint_id
    );
    let source = open_source("kicad", project.to_str().unwrap()).unwrap();
    let entries = source.search("").unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        let part = source.resolve(&entry.key).unwrap();
        assert_eq!(
            part.footprint.details.captions.len(),
            if entry.name.starts_with("D2") { 3 } else { 0 }
        );
    }
}

#[test]
fn curved_outline_uses_arc_extrema_for_routes_and_zone_registration() {
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let file = project.with_extension("kicad_pcb");
    let original = fs::read_to_string(&file).unwrap();
    let straight = original.lines().find(|s| s.contains("gr_rect")).unwrap();
    let curve = r#"(gr_line(start 40 40)(end 70 40)(layer Edge.Cuts))
        (gr_arc(start 40 40)(mid 55 70)(end 70 40)(layer Edge.Cuts))
        (target plus(at 40 70)(size 5)(layer Edge.Cuts))
        (gr_text "Review\nfinal impedance line" (at 55 10 0)(layer F.Cu)(effects(font(size 1 1)(thickness 0.15))))"#;
    let data = original.replace(straight, curve);
    fs::write(&file, &data).unwrap();
    let (s, report) = convert_project(&project).unwrap();
    for expected in ["Alignment target plus", "final impedance line", "0.001 mm"] {
        assert!(report.notices.iter().any(|n| n.contains(expected)));
    }
    let dest = dir.path().join("converted/Dual.edaproj");
    save_all(&dest, &s).unwrap();
    let b = load_project(&dest).unwrap().pcb;
    let near = |actual: i64, um| assert!(actual.abs_diff(native_um(um)) <= 2);
    near(b.board.outline.iter().map(|p| p.x).max().unwrap(), 37500);
    near(b.board.outline.iter().map(|p| p.y).max().unwrap(), 30000);
    near(b.tracks[0].vertices[0].x, 13750);
    near(b.board.pours.polygons[0].outline[0].y, 17000);

    let target = "(target plus(at 40 70)(size 5)(layer Edge.Cuts))";
    let rect = "(gr_rect(start 45 44)(end 48 48)(stroke(width 0.05)(type solid))(fill no)(layer Edge.Cuts))";
    fs::write(&file, data.replace(target, rect)).unwrap();
    let (with_cut, _) = convert_project(&project).unwrap();
    let out = dir.path().join("with-cut/Dual.edaproj");
    save_all(&out, &with_cut).unwrap();
    fs::remove_file(&file).unwrap();
    let reopened = load_project(&out).unwrap().pcb;
    assert_eq!(reopened.board.outline, b.board.outline);
    assert_eq!(reopened.tracks[0].vertices, b.tracks[0].vertices);
    assert_eq!(
        reopened.board.pours.polygons[0].outline,
        b.board.pours.polygons[0].outline
    );
    let mut cuts = reopened.board.primitives.iter().filter(|o| o.cut());
    let cut = cuts.next().unwrap();
    assert!(cuts.next().is_none());
    assert_eq!((cut.kind, cut.face), (Kind::Cutout, Face::Mechanical));
    let points = cut.path();
    assert_eq!(points.len(), 4);
    // The arc's native origin is (36.25, 70) mm in KiCad coordinates.
    for (x, y) in [(8750, 26000), (8750, 22000), (11750, 22000), (11750, 26000)] {
        assert!(
            points
                .iter()
                .any(|p| p.x.abs_diff(native_um(x)) <= 2 && p.y.abs_diff(native_um(y)) <= 2)
        );
    }
    for (from, to) in [
        (target, "(gr_rect(start 4 4)(end 8 8)(layer Edge.Cuts))"),
        ("mid 55 70", "mid 55 40"),
        ("start 40 40)(mid", "start 41 40)(mid"),
        ("target plus", "gr_rect(start 45 44)(end 48 48)"),
    ] {
        fs::write(&file, data.replace(from, to)).unwrap();
        assert!(convert_project(&project).is_err(), "{to}");
    }
    for (from, to) in [
        ("55 10 0", "55 45 0"),
        ("55 10 0", "55 39 0"),
        ("55 10 0", "55 10 90"),
        ("(effects(font", "(effects(justify left)(font"),
        ("(size 1 1)", "(size 15 15)"),
    ] {
        fs::write(&file, data.replace(from, to)).unwrap();
        let (s, _) = convert_project(&project).unwrap();
        let text = s
            .pcb
            .board
            .primitives
            .iter()
            .find(|p| p.copper_text())
            .unwrap();
        assert!(eda_engine::captions::pending(&s.pcb, text));
    }
    fs::write(&file, data.replace("gr_text", "gr_line")).unwrap();
    assert!(convert_project(&project).is_err());
}

#[test]
fn board_membership_is_bijective_and_aliases_do_not_rewire_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let channel = dir.path().join("Channel.kicad_sch");
    let pcb = project.with_extension("kicad_pcb");
    let source = fs::read_to_string(&pcb).unwrap();
    let two = source.replacen("(net 1 VCC)", "(net 1 VCC)(net 2 RET)", 1);
    for unsafe_board in [
        two.replacen("(size 3 1)(net 1 VCC)", "(size 3 1)", 1),
        two.replacen("(size 3 1)(net 1 VCC)", "(size 3 1)(net 2 RET)", 1),
        two.replacen("(size 2 1)", "(size 2 1)(net 1 VCC)", 1),
        two.replacen("(size 2 1)", "(size 2 1)(net 2 WRONG)", 1),
        two.replace("(net 2 RET)", "(net 2 VCC)"),
        two.replace("(net_name VCC)", "(net_name VCC)(net_name RET)"),
        two.replace("(net_name VCC)", "(net_name RET)"),
    ] {
        fs::write(&pcb, unsafe_board).unwrap();
        assert!(convert_project(&project).is_err());
    }
    fs::write(
        &channel,
        fs::read_to_string(&channel)
            .unwrap()
            .replace("(no_connect (at 47 50))", "(global_label RET (at 47 50 0))"),
    )
    .unwrap();
    let board = two.replace("(size 2 1)", "(size 2 1)(net 2 RET)");
    let swapped = board
        .replace("VCC", "TMP")
        .replace("RET", "VCC")
        .replace("TMP", "RET");
    fs::write(&pcb, swapped).unwrap();
    let (s, report) = convert_project(&project).unwrap();
    for alias in ["RET → schematic VCC", "VCC → schematic RET"] {
        assert!(report.notices.iter().any(|n| n.contains(alias)));
    }
    assert!(
        s.pcb
            .nets
            .iter()
            .any(|n| n.id == s.pcb.tracks[0].net_id && n.name == "VCC")
    );
    fs::write(
        &pcb,
        board.replacen("(width 0.2)(net 1)", "(width 0.2)(net 2)", 1),
    )
    .unwrap();
    let (s, report) = convert_project(&project).unwrap();
    let path = dir.path().join("wrong/Dual.edaproj");
    save_all(&path, &s).unwrap();
    let reopened = load_project(&path).unwrap();
    assert!(
        reopened
            .pcb
            .nets
            .iter()
            .any(|n| n.id == reopened.pcb.tracks[0].net_id && n.name == "RET")
    );
    assert!(
        report
            .notices
            .iter()
            .any(|s| s.contains("DRC_CLEARANCE") && s.contains("possible short"))
    );
    assert!(
        checks::drc(&reopened)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE"
                && f.measured.is_some_and(|m| m <= 0)
                && f.object_ids.contains(&reopened.pcb.tracks[0].id))
    );
}

#[test]
fn tuning_members_are_not_duplicated_and_legend_rectangles_are_strokes() {
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let pcb = project.with_extension("kicad_pcb");
    let board = fs::read_to_string(&pcb)
        .unwrap()
        .replacen(
            "(segment ",
            r#"
    (gr_rect(start 41 42)(end 42 43)(stroke(width 0.12)(type solid))(fill no)(layer F.SilkS))
    (gr_rect(start 44 42)(end 44 48)(stroke(width 0.12)(type solid))(fill no)(layer B.SilkS))
    (generated(uuid sample)(layer F.Cu)(type tuning_pattern)(members routed))
    (segment (uuid routed)"#,
            1,
        )
        .replace(
            "(xy 43 58))))",
            "(xy 43 58)))(polygon(pts(xy 50 50)))(uuid pour))",
        );
    fs::write(&pcb, &board).unwrap();
    let (s, r) = convert_project(&project).unwrap();
    assert_eq!(s.pcb.tracks.len(), 2);
    assert_eq!(s.pcb.board.legend.len(), 5);
    assert_eq!(s.pcb.board.legend.iter().filter(|l| l.bottom).count(), 1);
    for message in ["Tuning pattern", "single-point contour", "legend lines"] {
        assert!(r.notices.iter().any(|s| s.contains(message)));
    }
    for bad in [
        board.replace("(members routed)", "(members absent)"),
        board.replace("(xy 50 50)", "(xy 50 50)(xy 52 53)"),
    ] {
        fs::write(&pcb, bad).unwrap();
        assert!(convert_project(&project).is_err());
    }
}

#[test]
fn unlinked_hole_artwork_and_ambiguous_routes_cannot_disappear() {
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let pcb = project.with_extension("kicad_pcb");
    let data = fs::read_to_string(&pcb).unwrap();
    let hole = format!(
        r#"(footprint "Test" (layer F.Cu)(uuid {})(at 45 45)
        (property Reference H1 (layer F.SilkS))
        (pad "" np_thru_hole circle(at 0 0)(drill 2)(size 2 2)(layers "*.Cu" "*.Mask"))
        (fp_poly(pts(xy 2 2)(xy 3 2)(xy 3 3))(stroke(width 0)(type solid))(fill yes)(layer F.Cu)))"#,
        eda_model::Id::new_v4()
    );
    let with_hole = data.replacen("(segment ", &format!("{hole} (segment "), 1);
    for invalid in [
        with_hole.clone(),
        with_hole.replace("(fill yes)(layer F.Cu)", "(fill yes)(layer F.Mask)"),
        data.replace("(width 0.2)(net 1)", "(width 0.2)(net 1 2)"),
        data.replace(
            "(drill 0.3)(layers F.Cu In1.Cu)(net 1)",
            "(drill 0.3)(layers F.Cu In1.Cu)(net 1 2)",
        ),
    ] {
        fs::write(&pcb, invalid).unwrap();
        assert!(convert_project(&project).is_err());
    }
    let assigned = data
        .replacen("(net 1 VCC)", "(net 1 VCC)(net 2 RET)", 1)
        .replacen("(size 2 1)", "(size 2 1)(net 2 RET)", 1);
    fs::write(&pcb, &assigned).unwrap();
    let (s, r) = convert_project(&project).unwrap();
    assert!(
        r.notices
            .iter()
            .any(|n| n.contains("D1.A: PCB singleton RET") && n.contains("without a native net"))
    );
    assert_eq!(s.pcb.nets.len(), 1);
    fs::write(
        &pcb,
        assigned.replacen("(width 0.2)(net 1)", "(width 0.2)(net 2)", 1),
    )
    .unwrap();
    assert!(convert_project(&project).is_err());
}

#[test]
fn stack_import_preserves_distinct_mask_and_foil_assignments() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let pro = copy(tmp.path());
    let p = pro.with_extension("kicad_pcb");
    let src = fs::read_to_string(&p)?.replace(
        "(setup(tenting",
        r#"(setup(stackup
 (layer F.SilkS (type "Top Silk Screen"))
 (layer F.Mask (thickness 0.012)(material "Top coat"))
 (layer F.Cu (thickness 0.035)(material "Foil"))
 (layer "dielectric 1" (thickness 0.200)(material "Gap"))
 (layer In1.Cu (thickness 0.018))
 (layer "dielectric 2" (thickness 1.094))
 (layer In2.Cu (thickness 0.018))
 (layer "dielectric 3" (thickness 0.200))
 (layer B.Cu (thickness 0.035))
 (layer B.Mask (thickness 0.015)(material "Bottom coat")))(tenting"#,
    );
    fs::write(p, src)?;
    let (s, r) = convert_project(&pro)?;
    assert!(r.notices.iter().any(|n| n.contains("F.SilkS")));
    let p = tmp.path().join("Native/Stack.edaproj");
    save_all(&p, &s)?;
    let b = load_project(&p)?.pcb.board;
    assert_eq!(b.stack[0].material, "Gap");
    assert_eq!(b.stack_details.foils["top_copper"], "Foil");
    assert_eq!(b.stack_details.masks[0].material, "Top coat");
    assert_eq!(b.stack_details.masks[1].material, "Bottom coat");
    assert_eq!(
        b.stack_details
            .masks
            .map(|m| m.thickness_um.map(|x| x.nm() / 1000)),
        [Some(12), Some(15)]
    );
    Ok(())
}

#[test]
fn repeated_channels_compare_local_fabrication_geometry_before_sharing() {
    use eda_engine::kicad_project::convert_schematic;
    use eda_model::Point;
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap();
    let land = "(pad A smd rect(at 1 0 90)(size 2 1)(layers F.Cu F.Mask F.Paste))";
    let custom = r#"(pad A smd custom (at 2 0 180)(size 0.3 0.3)(layers F.Cu)
        (options(anchor rect))(primitives(gr_poly(pts(xy 0 0)(xy 1 0)(xy 1 1)(xy 0 0.5))(width 0)(fill yes))))
        (fp_text user "AB" (at 1 2 0)(layer F.SilkS)(effects(font(size 1 1)(thickness 0.1))(justify left)))"#;
    let artwork = ["Cu", "Mask", "Paste", "SilkS"].map(|layer| {
        format!(
            "(fp_poly(pts(xy 2 2)(xy 3 2)(xy 3 3)(xy 2 2.5))(width 0)(fill yes)(layer F.{layer}))"
        )
    });
    let both = template.replace(land, &format!("{custom}{}", artwork.concat()));
    fs::write(&board, &both).unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    let out = dir.path().join("native/Dual.edaproj");
    save_all(&out, &s).unwrap();
    let loaded = load_project(&out).unwrap();
    let fp = loaded
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == loaded.pcb.components[0].footprint_id)
        .unwrap();
    let a = fp.pads.iter().find(|p| p.number == "A").unwrap();
    assert_eq!(fp.details.copper[0].pad, Some(a.id));
    assert_eq!(fp.details.copper[1].pad, None);
    assert_eq!(
        fp.details.copper[0].outline.vertices[1],
        Point::new(native_um(2000), native_um(1000))
    );
    assert_eq!(
        (
            fp.mask_artwork.len(),
            fp.paste_artwork.len(),
            fp.details.top_legend.len()
        ),
        (1, 1, 1)
    );

    // Mirror D2 only. Absolute pad angles 180 and 0 with a 90-degree
    // parent must give identical local artwork on opposite board faces.
    let (first, rest) = both.rsplit_once(" (footprint ").unwrap();
    let (second, tail) = rest.split_once("(gr_rect").unwrap();
    let mirrored = second
        .replace("F.", "B.")
        .replace("(at 2 0 180)", "(at -2 0 0)")
        .replace("(at -1 0)", "(at 1 0 180)")
        .replace("(xy 1 ", "(xy -1 ")
        .replace("(xy 2 ", "(xy -2 ")
        .replace("(xy 3 ", "(xy -3 ")
        .replace("(at 1 2 0)", "(at -1 2 180)(unlocked yes)")
        .replace("(justify left)", "(justify left mirror)");
    fs::write(
        &board,
        format!("{first} (footprint {mirrored}(gr_rect{tail}"),
    )
    .unwrap();
    convert_schematic(&pro).unwrap();

    let preserve = |input: String| {
        fs::write(&board, input).unwrap();
        let (schematic, _) = convert_schematic(&pro).unwrap();
        assert_eq!(
            schematic.manifest.extensions["extension.channel_footprints"].len(),
            1
        );
        let (state, _) = convert_project(&pro).unwrap();
        assert_ne!(
            state.pcb.components[0].footprint_id,
            state.pcb.components[1].footprint_id
        );
        let temp = tempfile::tempdir().unwrap();
        let out = temp.path().join("Dual.cfproj");
        save_all(&out, &state).unwrap();
        let reopened = load_project(&out).unwrap();
        assert_eq!(reopened.footprints.footprints, state.footprints.footprints);
        let engine = eda_engine::Engine::new(reopened);
        let eco = eda_engine::eco::propose(engine.snapshot(), engine.revision());
        assert!(eco.unavailable.is_none() && eco.rows.is_empty());
    };
    for layer in artwork {
        preserve(both.replacen(&layer, &layer.replace("xy 2 2.5", "xy 2 2.6"), 1));
    }
    preserve(both.replacen("xy 0 0.5", "xy 0 0.6", 1));
    for changed in [
        "(size 1.8 1)",
        "(size 2 1)(clearance 0.3)",
        "(size 2 1)(solder_mask_margin 0.1)",
        "(size 2 1)(solder_paste_margin -0.1)",
    ] {
        preserve(template.replacen("(size 2 1)", changed, 1));
    }
}

#[test]
fn channel_eco_distinguishes_duplicate_names_from_coordinated_renames() {
    use eda_engine::{Command, Engine, eco};
    let (mut state, _) = convert_project(&source()).unwrap();
    let package = state.schematic.components[0].physical_id();
    state.schematic.components[0].designator = "d2".into();
    let duplicate = Engine::new(state.clone());
    let invalid = eco::propose(duplicate.snapshot(), duplicate.revision());
    assert!(invalid.rows.iter().any(|r| {
        !r.valid
            && r.reason
                .as_deref()
                .is_some_and(|m| m.contains("Duplicate physical designator"))
    }));
    state.schematic.components[0].designator = "D2".into();
    let right = state.schematic.sheets[0]
        .symbols
        .iter_mut()
        .find(|s| s.channel.is_some())
        .unwrap();
    right.annotations.insert(package, "D1".into());
    let mut engine = Engine::new(state);
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(proposal.rows.len(), 2);
    assert!(proposal.rows.iter().all(|r| r.valid));
    assert!(engine.check_eco(&proposal, &[proposal.rows[0].id]).is_err());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    assert!(
        eco::propose(engine.snapshot(), engine.revision())
            .rows
            .is_empty()
    );
}

#[test]
fn open_routed_arc_measures_full_chain_after_native_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let edited = fs::read_to_string(&board)
        .unwrap()
        .lines()
        .filter(|l| !l.contains("(segment (start 57") && !l.contains("(via blind"))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(board, edited).unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    let file = dir.path().join("Dual.edaproj");
    save_all(&file, &s).unwrap();
    let s = load_project(&file).unwrap();
    let findings = checks::drc(&s);
    assert!(findings.iter().any(|f| f.rule_id == "DRC_UNROUTED"));
    let hits: Vec<_> = findings
        .iter()
        .filter(|f| f.rule_id == "DRC_NET_ANTENNAE")
        .collect();
    assert_eq!(hits.len(), 1, "{findings:?}");
    let arc = s.pcb.board.primitives.iter().find(|o| o.routed).unwrap();
    let t = &s.pcb.tracks[0];
    assert_eq!(hits[0].object_ids, [arc.id, t.id]);
    let radius = arc.points[1].x.abs_diff(arc.points[0].x) as f64;
    let length = t.vertices[1].x.abs_diff(t.vertices[0].x) as f64 + radius * std::f64::consts::PI;
    assert_eq!(hits[0].measured, Some(length.round() as i64));
}

#[test]
fn unroute_dual_connection_honors_arc_lock_and_blind_via() {
    use eda_engine::{Command, Coordinate, Engine, unroute};
    let (s, _) = convert_project(&source()).unwrap();
    let arc = s.pcb.board.primitives.iter().find(|o| o.routed).unwrap();
    let d1 = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "D1")
        .unwrap();
    let package = unroute::component(&s, d1.id).unwrap();
    assert_eq!(
        (package.track_count(), package.locked_count(&s.pcb)),
        (3, 1)
    );
    let at = arc.path()[3];
    let plan = unroute::connection(&s, arc.id, at, Layer::TopCopper).unwrap();
    assert_eq!((plan.track_count(), plan.locked_count(&s.pcb)), (3, 1));
    assert_eq!(plan.vias, [s.pcb.vias[0].id]);
    let command = |include_locked| Command::UnrouteConnection {
        object_id: arc.id,
        position: Coordinate {
            x: at.x.to_string(),
            y: at.y.to_string(),
            unit: eda_model::Unit::Native,
        },
        layer: Layer::TopCopper,
        include_locked,
    };
    let mut e = Engine::new(s.clone());
    assert!(e.execute(e.revision(), command(None)).is_err());
    for include in [false, true] {
        let tx = e
            .execute(e.revision(), command(Some(include)))
            .unwrap()
            .transaction_id
            .unwrap();
        let pcb = &e.snapshot().pcb;
        assert!(pcb.tracks.is_empty() && pcb.vias.is_empty());
        assert_eq!(pcb.board.primitives.contains(arc), !include);
        assert_eq!(s.pcb.board.drops.owners.len(), 1);
        assert!(pcb.board.fixed_copper.is_empty() && pcb.board.drops.owners.is_empty());
        e.execute(e.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(e.snapshot().pcb.board.primitives, s.pcb.board.primitives);
        assert_eq!(e.snapshot().pcb.board.drops, s.pcb.board.drops);
        assert_eq!(
            e.snapshot().pcb.board.fixed_copper,
            s.pcb.board.fixed_copper
        );
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
        assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    }
}

#[test]
fn rectangle_profiles_and_apertures_reject_ambiguous_geometry() {
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let file = project.with_extension("kicad_pcb");
    let original = fs::read_to_string(&file).unwrap();
    let straight = original.lines().find(|s| s.contains("gr_rect")).unwrap();
    let curve = "(gr_line(start 40 40)(end 70 40)(layer Edge.Cuts))(gr_arc(start 40 40)(mid 55 70)(end 70 40)(layer Edge.Cuts))";
    for exterior in [straight, curve] {
        for layer in ["Edge.Cuts", "F.Mask", "B.Mask", "F.Paste", "B.Paste"] {
            let fill = if layer == "Edge.Cuts" { "no" } else { "yes" };
            let rectangle = format!(
                "(gr_rect(start 45 44)(end 48 48)(stroke(width 0)(type solid))(fill {fill})(layer {layer})(locked yes))"
            );
            let convert = |rect: &str| {
                fs::write(
                    &file,
                    original.replace(straight, &format!("{exterior}{rect}")),
                )
                .unwrap();
                convert_project(&project)
            };
            let (s, _) = convert(&rectangle).unwrap();
            let profile = s
                .pcb
                .board
                .primitives
                .iter()
                .find(|o| o.cut() || o.aperture())
                .unwrap();
            assert!(profile.locked);
            let kind = match layer {
                "Edge.Cuts" => Kind::Cutout,
                "F.Mask" | "B.Mask" => Kind::Mask,
                _ => Kind::Paste,
            };
            let face = match layer {
                "Edge.Cuts" => Face::Mechanical,
                "F.Mask" | "F.Paste" => Face::Top,
                _ => Face::Bottom,
            };
            assert_eq!((profile.kind, profile.face), (kind, face));
            for extra in [
                "(at 40 70)(size 5)",
                "(radius 1)",
                "(pts(xy 50 50))",
                "(angle 30)",
                "(start 45 44)",
                "(end 49 48)",
                "(layer F.Mask)",
                "(width 0.35)",
                "(stroke(width 0)(type solid))",
                "(fill no)",
            ] {
                let rect = rectangle.replace("(locked yes)", extra);
                assert!(convert(&rect).is_err(), "{rect}");
            }
            for (from, to) in [
                ("45 44", "45 44 90"),
                ("48 48", "48 48 90"),
                ("type solid", "type dash"),
                ("width 0", "width 0)(width 1"),
                ("width 0", "width -1"),
                ("width 0", "width 0 1"),
                ("width 0", "width NaN"),
            ] {
                let rect = rectangle.replace(from, to);
                assert!(convert(&rect).is_err(), "{rect}");
            }
            if layer != "Edge.Cuts" {
                assert!(convert(&rectangle.replace("width 0", "width 0.35")).is_err());
                assert!(convert(&rectangle.replace("fill yes", "fill no")).is_err());
            }
        }
    }
}

#[test]
fn logical_annotation_reserves_case_insensitive_physical_overrides() {
    use eda_engine::{Command, Engine, annotation::Numbering};
    let (mut state, _) = convert_project(&source()).unwrap();
    let part = &mut state.schematic.components[0];
    let package = part.physical_id();
    part.designator = "D?".into();
    let right = state.schematic.sheets[0]
        .symbols
        .iter_mut()
        .find(|s| s.channel.is_some())
        .unwrap();
    right.annotations.insert(package, "d1".into());
    let mut engine = Engine::new(state.clone());
    engine
        .execute(
            engine.revision(),
            Command::AnnotateSchematic {
                numbering: Numbering::default(),
                reset_duplicates: false,
                sheet_id: None,
            },
        )
        .unwrap();
    let after = engine.snapshot();
    assert_eq!(after.schematic.components[0].designator, "D2");
    assert_eq!(
        after.schematic.sheets[0].symbols,
        state.schematic.sheets[0].symbols
    );
    assert_eq!(after.pcb, state.pcb);
}

#[test]
fn dual_explicit_unroute_still_protects_off_center_blind_via_branches() {
    let (mut s, _) = convert_project(&source()).unwrap();
    let v = &s.pcb.vias[0];
    let mut branch = s.pcb.tracks[0].clone();
    branch.id = eda_model::Id::new_v4();
    branch.locked = true;
    branch.layer = Layer::Inner(1);
    branch.vertices = vec![
        eda_model::Point::new(v.position.x, v.position.y + v.diameter / 2),
        eda_model::Point::new(v.position.x, v.position.y + native_um(1000)),
    ];
    s.pcb.tracks.push(branch);
    let arc = s.pcb.board.primitives.iter().find(|o| o.routed).unwrap();
    assert!(eda_engine::unroute::connection(&s, arc.id, arc.path()[3], Layer::TopCopper).is_none());
}

#[test]
fn incomplete_connections_are_optional_persistent_and_do_not_change_airwires() {
    use eda_engine::{Command, Engine};
    for (start, poor, gap) in [
        ("50", false, false),
        ("51.55", true, false),
        ("51.75", false, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let pro = copy(dir.path());
        let file = pro.with_extension("kicad_pcb");
        let mut text = fs::read_to_string(&file).unwrap();
        let from = text
            .find("  (zone (net 1)(net_name VCC)(layer F.Cu)")
            .unwrap();
        let to = text
            .find("  (zone (net 1)(net_name VCC)(layers F.Cu")
            .unwrap();
        text.replace_range(from..to, "");
        fs::write(
            &file,
            text.replace(
                "(segment (start 50 51)",
                &format!("(segment (start {start} 51)"),
            ),
        )
        .unwrap();
        let (state, _) = convert_project(&pro).unwrap();
        drop(dir);
        let before = checks::drc(&state);
        assert_eq!(before.iter().any(|f| f.rule_id == "DRC_UNROUTED"), gap);
        let mut policy = state.pcb.board.routing.clone();
        assert!(!policy.planning.check_incomplete);
        policy.planning.check_incomplete = true;
        let mut e = Engine::new(state.clone());
        let rev = e.revision();
        let command = Command::SetRoutingPolicy { policy };
        e.execute(rev, command.clone()).unwrap();
        assert!(e.execute(rev, command).is_err());
        let mut after = checks::drc(e.snapshot());
        let hits: Vec<_> = after
            .iter()
            .filter(|f| f.rule_id == "DRC_INCOMPLETE_CONNECTION")
            .collect();
        // D2.K also clips the hatch but its center is outside the poured area.
        assert_eq!(
            hits.iter()
                .filter(|f| f.explanation.contains("direct pour"))
                .count(),
            1,
            "{after:?}"
        );
        let hits: Vec<_> = hits
            .into_iter()
            .filter(|f| !f.explanation.contains("direct pour"))
            .collect();
        assert_eq!(hits.len(), usize::from(poor), "{start}: {after:?}");
        if poor {
            let f = hits[0];
            assert_eq!(f.foil, Some(Layer::TopCopper));
            assert!(f.explanation.contains("VCC"));
            assert!(f.object_ids.contains(&state.pcb.tracks[0].id));
            assert!(f.position.unwrap().x.abs_diff(native_um(11500)) <= native_um(51) as u64);
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Dual.edaproj");
        save_all(&path, e.snapshot()).unwrap();
        assert_eq!(checks::drc(&load_project(&path).unwrap()), after);
        after.retain(|f| f.rule_id != "DRC_INCOMPLETE_CONNECTION");
        assert_eq!(after, before);
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
        assert!(!e.snapshot().pcb.board.routing.planning.check_incomplete);
        e.execute(
            e.revision(),
            Command::Redo {
                transaction_id: e.redo_tip().unwrap(),
            },
        )
        .unwrap();
        assert!(e.snapshot().pcb.board.routing.planning.check_incomplete);
    }
}

#[test]
fn repeated_footprint_zones_are_local_before_comparison_and_placement() {
    use eda_model::Point;
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap();
    let zone = |x: u32| {
        format!(
        "(zone (layer F.Cu)(keepout(tracks not_allowed)(vias not_allowed)(pads allowed)(copperpour not_allowed)(footprints allowed))
        (polygon(pts(xy {x}.25 49.5)(xy {x}.75 49.5)(xy {x}.75 49.75)(xy {x}.25 49.75))))"
    )
    };
    let both = template
        .replace("(at 50 50 90)", &format!("(at 50 50 90){}", zone(50)))
        .replace("(at 60 50 90)", &format!("(at 60 50 90){}", zone(60)));
    fs::write(&board, &both).unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    let out = dir.path().join("native/Dual.cfproj");
    save_all(&out, &s).unwrap();
    let s = load_project(&out).unwrap();
    let areas = eda_engine::keepout::placed(&s);
    assert_eq!(areas.len(), 2);
    for area in areas {
        let c = s
            .pcb
            .components
            .iter()
            .find(|c| c.id == area.owner)
            .unwrap();
        let fp = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .unwrap();
        assert_eq!(
            fp.keepouts[0].polygon[0],
            Point::new(native_um(500), -native_um(250))
        );
        assert_eq!(
            area.contour[0],
            Point::new(c.position.x + native_um(250), c.position.y + native_um(500))
        );
        assert!(fp.keepouts[0].tracks && fp.keepouts[0].vias && fp.keepouts[0].pours);
        assert!(!fp.keepouts[0].pads && !fp.keepouts[0].footprints);
    }
    // Mirror the second occurrence and rotate it the opposite way. The
    // rule must end up on bottom copper and on the other side of its origin.
    let (first, rest) = both.rsplit_once(" (footprint ").unwrap();
    let (second, tail) = rest.split_once("(gr_rect").unwrap();
    let bottom = second
        .replace("F.", "B.")
        .replace("(at 60 50 90)", "(at 60 50 -90)")
        .replace("(at 1 0 90)", "(at -1 0 -90)")
        .replace("(at -1 0)", "(at 1 0)")
        .replace("60.25", "59.75")
        .replace("60.75", "59.25");
    fs::write(&board, format!("{first} (footprint {bottom}(gr_rect{tail}")).unwrap();
    let (mirrored, _) = convert_project(&pro).unwrap();
    let back = mirrored.pcb.components.iter().find(|c| c.bottom).unwrap();
    let area = eda_engine::keepout::placed(&mirrored)
        .into_iter()
        .find(|a| a.owner == back.id)
        .unwrap();
    assert_eq!(area.layers, Layer::BottomCopper.bit());
    assert_eq!(
        area.contour[0],
        Point::new(
            back.position.x - native_um(250),
            back.position.y + native_um(500)
        )
    );
    for different in [
        both.replace("60.75", "60.76"),
        both.replacen("vias not_allowed", "vias allowed", 1),
    ] {
        fs::write(&board, different).unwrap();
        let (s, _) = convert_project(&pro).unwrap();
        let keepouts = s
            .pcb
            .components
            .iter()
            .map(|c| {
                &s.footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == c.footprint_id)
                    .unwrap()
                    .keepouts
            })
            .collect::<Vec<_>>();
        assert_ne!(keepouts[0], keepouts[1]);
    }
}

#[test]
fn repeated_fab_reference_differences_are_reported_but_fixed_text_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let template = fs::read_to_string(&board).unwrap();
    let label =
        r#"(fp_text user "${REFERENCE}" (at 0 1 90)(layer F.Fab)(effects(font(size 1 1))))"#;
    for other in ["".to_owned(), label.replace("1 90", "1 270")] {
        let input = template
            .replace("(at 50 50 90)", &format!("(at 50 50 90){label}"))
            .replace("(at 60 50 90)", &format!("(at 60 50 90){other}"));
        fs::write(&board, &input).unwrap();
        let (s, report) = convert_project(&pro).unwrap();
        assert!(
            report
                .notices
                .iter()
                .any(|n| n.contains("different assembly reference"))
        );
        assert!(s.footprints.footprints.iter().any(|f| {
            f.details
                .drawings
                .iter()
                .any(|p| p.text.as_deref() == Some("${REFERENCE}"))
        }));
        fs::write(&board, input.replace("${REFERENCE}", "FIXED")).unwrap();
        let (s, _) = convert_project(&pro).unwrap();
        let text = eda_engine::drawings::placed(&s);
        assert_eq!(text.len(), if other.is_empty() { 1 } else { 2 });
        assert!(text.iter().all(|p| p.text == "FIXED"));
    }
}

#[test]
fn mechanical_layers_stay_independent_through_print_and_reopen() -> anyhow::Result<()> {
    use eda_engine::{
        Command, Engine, drawings,
        publishing::{Print, pages, pdf},
    };
    let dir = tempfile::tempdir()?;
    let pro = copy(dir.path());
    let file = pro.with_extension("kicad_pcb");
    let source=fs::read_to_string(&file)?.replace("(31 B.Cu signal)",r#"(31 B.Cu signal)(40 Dwgs.User user "Datum")(51 User.2 front "Lid")(53 User.3 back "Base")(77 User.26 user "F.Mask")"#)
        .replace("(pad A",r#"(fp_line(start 1 1)(end 3 1)(stroke(width 0.18)(type solid))(layer F.Fab))
        (fp_text user "WRITE"(at 3 0)(layer User.2)(effects(font(size 0.6 0.6))))
        (fp_text user "HIDDEN"(at -2 -1)(hide yes)(layer User.2)(effects(font(size 0.6 0.6))))
        (fp_curve(pts(xy 1 1)(xy 2 3)(xy 3 4)(xy 5 7))(width 0.12)(layer User.3))(pad A"#)
        .replace("(gr_rect(start 40",r#"(gr_line(start 42 44)(end 63 44)(stroke(width 0.2)(type dash))(layer Dwgs.User))
        (gr_rect(start 43 52)(end 65 56)(stroke(width 0)(type solid))(fill yes)(layer User.26))
        (gr_arc(start 61 48)(mid 62 47)(end 63 48)(width 0.25)(layer Eco1.User))
        (gr_rect(start 40"#);
    fs::write(&file, &source)?;
    for input in [&pro, &file] {
        let (s, report) = convert_project(input)?;
        assert!(report.layers.rows.iter().any(|r| r.name == "User.2"
            && r.artwork.starts_with('4')
            && r.destination.contains("Lid")));
        let layers = &s.pcb.board.drawings;
        let fab = layers.source("F.Fab").unwrap();
        let user = layers.source("User.2").unwrap();
        assert_eq!(user.definition.bottom.as_ref().unwrap().name, "Base");
        let mut printed = s.clone();
        let c = &s.pcb.components[0];
        let local = drawings::placed(&s);
        let mark = local
            .iter()
            .find(|o| o.id == c.id && o.face == Face::Drawing(fab.id))
            .unwrap();
        assert_eq!(mark.points[0].x, c.position.x + native_um(1000));
        assert_eq!(mark.points[1].y, c.position.y + native_um(3000));
        printed.pcb.components[0].bottom = true;
        let flipped = drawings::placed(&printed);
        let back = flipped
            .iter()
            .find(|o| o.id == c.id && o.face == Face::Drawing(fab.bottom_id.unwrap()))
            .unwrap();
        assert_eq!(back.points[1].y, c.position.y - native_um(3000));
        printed.pcb.components[0].bottom = false;
        assert_eq!(drawings::placed(&printed), local);
        let print = Print {
            layers: vec![drawings::key(user.id)],
            scale: Some(1.),
            ..Default::default()
        };
        let page = pages(&s, "pcb", &print)?;
        assert!(pdf(&page)?.starts_with(b"%PDF"));
        printed
            .pcb
            .board
            .drawings
            .layers
            .iter_mut()
            .find(|m| m.id == user.id)
            .unwrap()
            .definition
            .first
            .style
            .visible = false;
        for f in &mut printed.footprints.footprints {
            f.details.drawings.retain(|d| !d.ink.hidden);
        }
        assert_eq!(pages(&printed, "pcb", &print)?[0].svg, page[0].svg);
        let datum = layers.source("Dwgs.User").unwrap();
        let id = datum.id;
        let mut def = datum.definition.clone();
        def.first.number = 99;
        def.first.name = "Layout datum".into();
        let mut e = Engine::new(s.clone());
        let edit = |id, value, confirm| Command::DrawingLayer {
            id: Some(id),
            value,
            confirm,
        };
        e.execute(e.revision(), edit(id, Some(def), false))?;
        assert!(e.execute(e.revision(), edit(id, None, false)).is_err());
        assert!(e.execute(e.revision(), edit(user.id, None, true)).is_err());
        let tx = e
            .execute(e.revision(), edit(id, None, true))?
            .transaction_id
            .unwrap();
        assert!(e.snapshot().pcb.board.drawings.get(id).is_none());
        e.execute(e.revision(), Command::Undo { transaction_id: tx })?;
        let out = tempfile::tempdir()?;
        let path = out.path().join("Layers.edaproj");
        save_all(&path, e.snapshot())?;
        let reopened = load_project(&path)?;
        assert_eq!(reopened.pcb.board.drawings.get(id).unwrap().number, 99);
        let line = reopened
            .pcb
            .board
            .primitives
            .iter()
            .find(|p| p.face == Face::Drawing(id))
            .unwrap();
        assert_eq!(line.ink.pattern, "dash");
        assert_eq!(drawings::placed(&reopened), local);
    }
    Ok(())
}

#[test]
fn asymmetric_back_artwork_stays_local_and_layer_deletion_protects_locks() -> anyhow::Result<()> {
    use eda_engine::{Command, Engine, drawings};
    let dir = tempfile::tempdir()?;
    let pro = copy(dir.path());
    let file = pro.with_extension("kicad_pcb");
    let raw = fs::read_to_string(&file)?;
    let (a, b) = raw
        .split_once(" (footprint \"Board:Edited\" (layer F.Cu)(uuid 7b74")
        .unwrap();
    let a = a.replace(
        "(pad A",
        "(fp_line(start 1 1)(end 3 1)(width 0.18)(layer F.Fab))(pad A",
    );
    let b=b.replace("(at 60 50 90)","(at 60 50 180)").replace("(property Reference D2 (layer F.SilkS))","(property Reference D2 (layer B.SilkS))(fp_line(start 1 -2)(end 4 -2)(width 0.18)(layer B.Fab))")
        .replace("(pad A smd rect(at 1 0 90)","(pad A smd rect(at -1 0 180)").replace("(pad K smd rect(at -1 0)","(pad K smd rect(at 1 0 270)")
        .replace("(layers F.Cu F.Mask F.Paste)","(layers B.Cu B.Mask B.Paste)")
        .replace("(gr_rect(start 40","(gr_poly(pts(xy 45 45)(xy 49 42)(xy 48 46))(width 0.1)(fill yes)(locked yes)(layer F.Adhes))(gr_rect(start 40");
    fs::write(
        &file,
        format!("{a} (footprint \"Board:Edited\" (layer B.Cu)(uuid 7b74{b}"),
    )?;
    let (s, _) = convert_project(&pro)?;
    let out = dir.path().join("Placed.edaproj");
    save_all(&out, &s)?;
    fs::remove_file(file)?;
    let s = load_project(&out)?;
    let p = drawings::placed(&s);
    assert_eq!(p.len(), 2);
    let d = &s.pcb.board.drawings;
    let fab = d.source("F.Fab").unwrap();
    for (face, xs, y) in [
        (fab.id, [11, 11], 11),
        (fab.bottom_id.unwrap(), [19, 16], 8),
    ] {
        let mark = p.iter().find(|o| o.face == Face::Drawing(face)).unwrap();
        for (i, x) in xs.into_iter().enumerate() {
            assert!(mark.points[i].x.abs_diff(native_um(x * 1000)) <= 2);
        }
        assert!(mark.points[0].y.abs_diff(native_um(y * 1000)) <= 2);
    }
    let glue = d.source("B.Adhes").unwrap();
    assert_eq!(glue.definition.role, "Glue Points");
    let id = glue.id;
    let mut e = Engine::new(s);
    assert!(
        e.execute(
            e.revision(),
            Command::DrawingLayer {
                id: Some(id),
                value: None,
                confirm: true
            }
        )
        .is_err()
    );
    assert!(e.snapshot().pcb.board.drawings.get(id).is_some());
    Ok(())
}

#[test]
fn legacy_drawing_locks_and_field_text_survive_source_retirement() -> anyhow::Result<()> {
    use eda_engine::{Command, Engine, drawings};
    let dir = tempfile::tempdir()?;
    let pro = copy(dir.path());
    let file = pro.with_extension("kicad_pcb");
    let raw = fs::read_to_string(&file)?
        .replace(
            "(gr_rect(start 40",
            r#"(gr_line locked (start 42 44)(end 63 44)(width 0.2)(layer Dwgs.User))
            (gr_text "Ø10 ±0.1°" (at 54 57)(layer Cmts.User)(effects(font(size 1 1))))
            (gr_rect(start 40"#,
        )
        .replace(
            "(pad A",
            r#"(property Value "10k" (at 0 0)(layer F.Fab)(effects(font(size 1 1))))
            (fp_text user "${VALUE}" (at 1 1)(layer F.Fab)(effects(font(size 1 1))))
            (fp_text user "hide" (at 2 2)(layer F.Fab)(effects(font(size 1 1))))
            (fp_text user "locked" (at 3 3)(layer F.Fab)(effects(font(size 1 1))))
            (pad A"#,
        )
        .replacen("10k", "12k", 1);
    fs::write(&file, raw)?;
    let (s, report) = convert_project(&pro)?;
    assert!(
        report
            .layers
            .rows
            .iter()
            .any(|r| r.name == "Dwgs.User" && r.artwork == "1 drawing object")
    );
    let out = dir.path().join("Issue.edaproj");
    save_all(&out, &s)?;
    fs::remove_file(file)?;
    let s = load_project(&out)?;
    let local = drawings::placed(&s);
    for c in &s.pcb.components {
        let text = local.iter().filter(|p| p.id == c.id).collect::<Vec<_>>();
        let value = if c.designator == "D1" { "12k" } else { "10k" };
        assert_eq!(text.iter().filter(|p| p.text == value).count(), 2);
        assert!(text.iter().all(|p| !p.ink.hidden && !p.locked));
    }
    let board = &s.pcb.board;
    let mark = board
        .primitives
        .iter()
        .find(|o| o.text == "Ø10 ±0.1°")
        .unwrap();
    let strokes = |text: &str| {
        let mut p = mark.clone();
        p.text = text.to_owned();
        drawings::marks(&p)
            .into_iter()
            .map(|l| (l.from.x, l.from.y, l.to.x, l.to.y))
            .collect::<Vec<_>>()
    };
    for glyph in ["Ø", "±", "°", "µ", "Ω", "×", "⌀"] {
        assert!(!strokes(glyph).is_empty());
        assert_ne!(strokes(glyph), strokes("?"));
    }
    let id = board.drawings.source("Dwgs.User").unwrap().id;
    let line = board
        .primitives
        .iter()
        .find(|p| p.face == Face::Drawing(id))
        .unwrap();
    assert!(line.locked);
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::EditPrimitive {
                object_id: Some(line.id),
                item: None
            }
        )
        .is_err()
    );
    assert!(
        e.execute(
            e.revision(),
            Command::DrawingLayer {
                id: Some(id),
                value: None,
                confirm: true
            }
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn ambiguous_or_unknown_optional_drawing_tokens_are_rejected() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let pro = copy(dir.path());
    let file = pro.with_extension("kicad_pcb");
    let raw = fs::read_to_string(&file)?;
    for (a, b) in [
        ("(hide yes)", "(hide yes)(hide yes)"),
        ("(hide yes)", "(hide yes)(hide no)"),
        ("(hide yes)", "(hide huh)"),
        ("(hide yes)", "hide (hide no)"),
        ("(hide yes)", "(hide yes extra)"),
        ("(hide yes)", "(locked true)(locked true)"),
        ("(hide yes)", "(locked huh)"),
        ("(hide yes)", "(locked yes) locked"),
        ("(fill no)", "(fill no)(fill yes)"),
        ("(fill no)", "(fill yes extra)"),
        ("(fill no)", "(fill unknown)"),
        ("(fill no)", "mystery"),
        ("(thickness 0.1)", "(thickness 0.1)(thickness 0.2)"),
        ("(thickness 0.1)", "(thickness 0.1 extra)"),
        ("(justify left)", "(justify unknown)"),
        ("(justify left)", "(justify left)(justify right)"),
        ("(justify left)", "(justify left right)"),
    ] {
        let text = "(fp_text user TEMP (at 3 3)(layer F.Fab)(hide yes)(effects(font(size 1 1)(thickness 0.1))(justify left)))";
        let rect = "(gr_rect(start 42 44)(end 53 53)(width 0.2)(fill no)(layer User.9))";
        fs::write(
            &file,
            raw.replace("(pad A", &format!("{}(pad A", text.replace(a, b)))
                .replace(
                    "(gr_rect(start 40",
                    &format!("{}(gr_rect(start 40", rect.replace(a, b)),
                ),
        )?;
        assert!(convert_project(&pro).is_err(), "accepted {b}");
    }
    Ok(())
}

#[test]
fn nanometre_width_window_survives_source_retirement_and_same_tick_resize() {
    use eda_engine::{Command, Engine};
    let temp = tempfile::tempdir().unwrap();
    let file = copy(temp.path());
    let pcb = file.with_extension("kicad_pcb");
    let original = fs::read_to_string(&pcb).unwrap();
    fs::write(file.with_extension("kicad_dru"),r#"(version 1)
(rule "Earlier" (condition "A.NetName == 'VCC'")(constraint track_width(min 0.25mm)))
(rule "Window" (condition "A.NetName == 'VCC'")(layer F.Cu)(constraint track_width(min 0.2004002mm)(opt 0.200401mm)(max 0.200402mm)))"#).unwrap();
    for nm in 200399..=200403 {
        fs::write(
            &pcb,
            original.replace("(width 0.2)", &format!("(width 0.{nm})")),
        )
        .unwrap();
        let (s, _) = convert_project(&file).unwrap();
        let t = &s.pcb.tracks[0];
        let limits = checks::physical::resolve(&s, t.net_id, 1, &checks::constraints(&s));
        assert_eq!(
            limits.sizes[0].map(|n| n.unwrap().nm()),
            [200400, 200401, 200402]
        );
        let ids = [
            t.id,
            s.pcb.board.primitives.iter().find(|p| p.routed).unwrap().id,
        ];
        let hits = checks::drc(&s);
        for id in ids {
            let hit = hits
                .iter()
                .find(|f| f.rule_id.starts_with("DRC_TRACK_WIDTH") && f.object_ids == [id]);
            assert_eq!(
                hit.is_some(),
                !(200400..=200402).contains(&nm),
                "{nm} {hits:?}"
            );
            if let Some(f) = hit {
                assert!(f.explanation.contains("Window"));
            }
        }
    }
    fs::write(&pcb, original.replace("(width 0.2)", "(width 0.200400)")).unwrap();
    let (s, _) = convert_project(&file).unwrap();
    let output = tempfile::tempdir().unwrap();
    let native = output.path().join("test.cfproj");
    save_all(&native, &s).unwrap();
    drop(temp);
    let mut engine = Engine::new(load_project(&native).unwrap());
    let id = s.pcb.tracks[0].id;
    let resize = |v: &str| Command::SetTrackWidths {
        track_ids: vec![id],
        width: v.into(),
        unit: eda_model::Unit::Millimeter,
    };
    assert!(
        engine
            .execute(engine.revision(), resize("0.200399"))
            .is_err()
    );
    engine
        .execute(engine.revision(), resize("0.200401"))
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks[0].width_nm, Some(200401));
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: engine.undo_tip().unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks[0].width_nm, Some(200400));
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: engine.redo_tip().unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks[0].width_nm, Some(200401));
    engine
        .execute(engine.revision(), resize("0.2003995"))
        .unwrap();
    let track = &engine.snapshot().pcb.tracks[0];
    assert_eq!(track.width_nm, Some(200400));
    assert_eq!(
        track.width,
        eda_model::Microns::from_nm(200400).unwrap().native()
    );
    assert!(
        engine
            .execute(engine.revision(), resize("0.2003994"))
            .is_err()
    );
}

#[test]
fn isolated_board_limits_are_manufacturing_guards() {
    let temp = tempfile::tempdir().unwrap();
    let file = copy(temp.path());
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    fs::write(file.with_extension("kicad_dru"),r#"(version 1)
(rule "weaker" (condition "A.NetName == 'VCC'")(constraint track_width(min 0.18mm)))
(rule "hole" (condition "A.Type == 'Via'")(constraint hole_size(min 0.2mm))(constraint via_diameter(min 0.5mm)))"#).unwrap();
    for (key, actual, rule) in [
        ("min_track_width", 200000, "DRC_TRACK_WIDTH"),
        ("min_via_diameter", 700000, "DRC_ROUTING_VIA_STYLE"),
        ("min_through_hole_diameter", 300000, "DRC_ROUTING_VIA_STYLE"),
        ("min_via_annular_width", 200000, "DRC_ANNULAR_RING"),
    ] {
        for delta in [-1, 0, 1] {
            json["board"]["design_settings"]["rules"] =
                serde_json::json!({(key):(actual+delta) as f64/1e6});
            fs::write(&file, json.to_string()).unwrap();
            let (s, _) = convert_project(&file).unwrap();
            let hits = checks::drc(&s);
            assert_eq!(
                hits.iter().any(|f| f.rule_id == rule),
                delta > 0,
                "{key} {delta} {hits:?}"
            );
        }
    }
}

#[test]
fn exported_apertures_keep_source_dimensions() {
    use eda_engine::{Engine, cam, export};
    let temp = tempfile::tempdir().unwrap();
    let file = copy(temp.path());
    let pcb = file.with_extension("kicad_pcb");
    let board = fs::read_to_string(&pcb)
        .unwrap()
        .replace("(width 0.2)", "(width 0.2004005)")
        .replace("(size 0.7)(drill 0.3)", "(size 0.700401)(drill 0.300399)");
    fs::write(pcb, board).unwrap();
    let (s, _) = convert_project(&file).unwrap();
    let out = temp.path().join("plots");
    export::generate(&s, Engine::new(s.clone()).revision(), &out).unwrap();
    let films = cam::Snapshot::load(
        &cam::plan(&out).unwrap(),
        cam::Input::Folder {
            gerber: true,
            drill: true,
        },
        None,
    )
    .unwrap();
    let tools = films
        .layers
        .iter()
        .flat_map(|l| l.tools.values().map(|t| t.width))
        .collect::<Vec<_>>();
    for nm in [200401, 700401, 300399] {
        assert!(tools.contains(&(nm * 1000)), "{nm} {tools:?}");
    }
}

#[test]
fn adjacent_drilled_hole_spacing() {
    let temp = tempfile::tempdir().unwrap();
    let file = copy(temp.path());
    let pcb = file.with_extension("kicad_pcb");
    let src = fs::read_to_string(&pcb).unwrap();
    fs::write(&pcb,src.replace("(via blind (at 58 51)", "(via blind (at 59 51)(size 0.7)(drill 0.3)(layers F.Cu In1.Cu)(net 1)) (via blind (at 58 51)")).unwrap();
    let mut pro: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for nm in [699999, 700000, 700001] {
        pro["board"]["design_settings"]["rules"]["min_hole_to_hole"] =
            serde_json::json!(nm as f64 / 1e6);
        fs::write(&file, pro.to_string()).unwrap();
        let (s, _) = convert_project(&file).unwrap();
        let hits = checks::drc(&s);
        let gap = hits.iter().find(|h| h.rule_id == "DRC_HOLE_CLEARANCE");
        assert_eq!(gap.is_some(), nm > 700000, "{nm} {hits:?}");
        if let Some(hit) = gap {
            assert_eq!(hit.dimensions_pm, Some([700000000, 700001000]));
        }
    }
}

#[test]
fn duplicate_project_settings_fail_before_weaker_values_replace_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = copy(dir.path());
    let source = fs::read_to_string(&file).unwrap();
    for key in ["track_width", "min_track_width", "clearance"] {
        let anchor = format!("\"{key}\":");
        assert!(source.contains(&anchor));
        fs::write(
            &file,
            source.replacen(&anchor, &format!("{anchor}0.2504, {anchor}"), 1),
        )
        .unwrap();
        let err = convert_project(&file).err().unwrap();
        assert!(
            format!("{err:#}").contains(&format!("Duplicate KiCad project setting {key}")),
            "{err:#}"
        );
    }
}

#[test]
fn entered_sizes_round_once_before_projecting_track_and_via_commands() {
    use eda_engine::{Command, Coordinate, Engine};
    use eda_model::{Microns, Unit};
    let temp = tempfile::tempdir().unwrap();
    let file = copy(temp.path());
    fs::write(
        file.with_extension("kicad_dru"),
        r#"(version 1)
(rule "Guard" (condition "A.NetName == 'VCC'")(constraint track_width(min 0.200400mm)))"#,
    )
    .unwrap();
    let (s, _) = convert_project(&file).unwrap();
    let net_id = s.pcb.tracks[0].net_id;
    let via_id = s.pcb.vias[0].id;
    let mut engine = Engine::new(s);
    let at = |x: &str| Coordinate {
        x: x.into(),
        y: "15".into(),
        unit: Unit::Millimeter,
    };
    let route = |size: &str| Command::CommitRoute {
        net_id,
        vertices: vec![at("12"), at("16")],
        layer: Layer::TopCopper,
        width: size.into(),
        width_unit: Unit::Millimeter,
        push_obstacles: false,
        push_vias: false,
        loop_removal: Default::default(),
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        walkaround: false,
    };
    assert!(
        engine
            .execute(engine.revision(), route("0.2003994"))
            .is_err()
    );
    engine
        .execute(engine.revision(), route("0.2003995"))
        .unwrap();
    let width = &engine.snapshot().pcb.tracks.last().unwrap();
    let tick = |nm| Microns::from_nm(nm).unwrap().native();
    assert_eq!((width.width, width.width_nm), (tick(200400), Some(200400)));
    engine
        .execute(
            engine.revision(),
            Command::SetViaDimensions {
                via_id,
                diameter: "0.7003995".into(),
                drill: "0.3003995".into(),
                unit: Unit::Millimeter,
            },
        )
        .unwrap();
    let via = &engine.snapshot().pcb.vias[0];
    assert_eq!(
        (via.diameter, via.diameter_nm),
        (tick(700400), Some(700400))
    );
    assert_eq!((via.drill, via.drill_nm), (tick(300400), Some(300400)));
}

#[test]
fn editable_captions_keep_physical_owners_and_guard_the_affected_film() {
    use eda_engine::{Command, Engine, commands::Coordinate, export, legend};
    use eda_model::{ProjectRevision, units::Unit};
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let source=fs::read_to_string(&board).unwrap()
        .replace("(net 1 VCC) (footprint",r#"(title_block(title Alpha)(rev B02)(comment 1 Board))
        (gr_text "${TITLE}-${REVISION}-${COMMENT1}"(at 55 55)(layer F.SilkS)(effects(font(size 1 1))))
        (net 1 VCC) (footprint"#)
        .replace("(pad A",r#"(property "Value" "Mid"(at 2 0 90)(layer F.SilkS)(hide yes)(effects(font(size 1 1))))
        (fp_text user "${VALUE} ${REFERENCE} ${LAYER}"(at 2 3 90)(layer B.SilkS)(effects(font(size 1 1)(thickness 0.15))(justify mirror)))
        (pad A"#);
    fs::write(&board, &source).unwrap();
    let mut settings: serde_json::Value = serde_json::from_slice(&fs::read(&pro).unwrap()).unwrap();
    settings["text_variables"] = serde_json::json!({"TITLE":"${NAME}","NAME":"Project"});
    fs::write(&pro, serde_json::to_vec(&settings).unwrap()).unwrap();
    let (s, _) = convert_project(&pro).unwrap();
    let free = s
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.caption.is_some() && p.caption_owner().is_none())
        .unwrap()
        .clone();
    assert_eq!(free.lettering(), "Project-B02-Board");
    let file = dir.path().join("converted/Test.cfproj");
    save_all(&file, &s).unwrap();
    fs::remove_file(board).unwrap();
    fs::remove_file(pro).unwrap();
    let mut engine = Engine::new(load_project(&file).unwrap());
    let owner = s.pcb.components[0].clone();
    let first = s
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.caption_owner() == Some(owner.id) && !p.hidden_text())
        .unwrap();
    assert_eq!(
        first.lettering(),
        format!("Mid {} B.Silkscreen", owner.designator)
    );
    let mut field = s
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.caption_owner() == Some(owner.id) && p.hidden_text())
        .unwrap()
        .clone();
    assert!(legend::marks(&field).is_empty());
    field.text = "5µA".into();
    engine
        .execute(
            engine.revision(),
            Command::EditPrimitive {
                object_id: Some(field.id),
                item: Some(field),
            },
        )
        .unwrap();
    engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: owner.id,
                position: Coordinate {
                    x: "12".into(),
                    y: "12".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0.into(),
                bottom: true,
            },
        )
        .unwrap();
    let state = engine.snapshot();
    let moved = state
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.id == first.id)
        .unwrap();
    assert_eq!(
        moved.lettering(),
        format!("5µA {} F.Silkscreen", owner.designator)
    );
    assert!(!moved.mirror_x);
    assert_eq!(moved.rotation, 0);
    assert_eq!(moved.points[0].x, native_um(12000) - native_um(2000));
    assert!(state.pcb.board.primitives.contains(&free));
    assert!(
        state
            .pcb
            .board
            .primitives
            .iter()
            .any(|p| p.lettering().starts_with("Mid "))
    );
    let previous = state.pcb.board.parameters.clone();
    let mut parameters = previous.clone();
    parameters.project.insert("NAME".into(), "${TITLE}".into());
    engine
        .execute(
            engine.revision(),
            Command::TextParameters {
                previous,
                parameters,
            },
        )
        .unwrap();
    let state = engine.snapshot();
    let failure = export::used_layers(state, &["top_silkscreen".into()])
        .unwrap_err()
        .to_string();
    for expected in ["Top Overlay", "Cyclic", "TITLE"] {
        assert!(failure.contains(expected), "{failure}");
    }
    export::used_layers(state, &["bottom_silkscreen".into()]).unwrap();
    let out = dir.path().join("CAM");
    assert!(export::generate(state, ProjectRevision::new_session(), &out).is_err());
    assert!(!out.join("top_silkscreen.gbr").exists());
    let mut repair = free.clone();
    repair.text = "Fixed".into();
    engine
        .execute(
            engine.revision(),
            Command::EditPrimitive {
                object_id: Some(free.id),
                item: Some(repair),
            },
        )
        .unwrap();
    export::used_layers(engine.snapshot(), &["top_silkscreen".into()]).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: engine.undo_tip().unwrap(),
            },
        )
        .unwrap();
    assert!(export::used_layers(engine.snapshot(), &["top_silkscreen".into()]).is_err());
    let mut invalid = engine.snapshot().pcb.clone();
    let p = invalid
        .board
        .primitives
        .iter_mut()
        .find(|p| p.id == free.id)
        .unwrap();
    p.caption.as_mut().unwrap().display = Ok("Forged".into());
    assert!(eda_format::model_codec::encode_pcb(&invalid).is_err());
}

#[test]
fn caption_resolution_is_bounded_and_native_tokens_are_explicit() {
    use eda_engine::{export, legend};
    use eda_model::{
        captions::{Caption, Context},
        primitive::Primitive,
    };
    let (mut state, _) = convert_project(&source()).unwrap();
    let owner = state.pcb.components[0].clone();
    let mut p = Primitive {
        id: eda_model::Id::new_v4(),
        kind: Kind::Text,
        face: Face::BottomOverlay,
        rotation: 90,
        points: vec![owner.position],
        width: 59055,
        height: 393701,
        mirror_x: true,
        text: ".Layer_Name".into(),
        caption: Some(Default::default()),
        ..Default::default()
    };
    let resolved = |p: &Primitive| Context::new(&state.pcb).resolve(p);
    assert_eq!(resolved(&p).unwrap(), "Bottom Overlay");
    p.caption.as_mut().unwrap().kicad = true;
    assert_eq!(resolved(&p).unwrap(), ".Layer_Name");
    p.caption = Some(Box::new(Caption {
        owner: Some(owner.id),
        ..Default::default()
    }));
    p.text = ".Designator".into();
    assert_eq!(resolved(&p).unwrap(), owner.designator);
    let mut field = p.clone();
    field.id = eda_model::Id::new_v4();
    field.text = "Mid".into();
    field.caption.as_mut().unwrap().field = "Value".into();
    state.pcb.board.primitives.push(field);
    p.text = ".Comment".into();
    assert_eq!(Context::new(&state.pcb).resolve(&p).unwrap(), "Mid");
    p.caption.as_mut().unwrap().kicad = true;
    let project = &mut state.pcb.board.parameters.project;
    project.insert("N0".into(), "x".into());
    for i in 0..20 {
        project.insert(format!("N{}", i + 1), format!("${{N{i}}}").repeat(2));
    }
    for (text, reason) in [
        ("${N20}", "limit"),
        ("${HOME}", "Unknown"),
        ("${D1:Value}", "Unsupported"),
        ("~{abc}", "markup"),
        ("☃", "character"),
    ] {
        p.text = text.into();
        let error = Context::new(&state.pcb).resolve(&p).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    p.caption.as_mut().unwrap().hidden = true;
    state.pcb.board.primitives.push(p);
    state.pcb.refresh_captions();
    let p = state.pcb.board.primitives.last().unwrap();
    assert_eq!(p.lettering(), "[?]");
    assert!(legend::marks(p).is_empty());
    export::used_layers(&state, &["bottom_silkscreen".into()]).unwrap();
}

#[test]
fn owner_tokens_cannot_be_shadowed_by_project_variables() {
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let tokens = [
        "Foo",
        "Reference",
        "REFERENCE",
        "Value",
        "VALUE",
        "FOOTPRINT_NAME",
        "FOOTPRINT_LIBRARY",
        "NET_NAME(A)",
        "SHORT_NET_NAME(A)",
        "NET_CLASS(A)",
        "PIN_NAME(A)",
    ];
    let text = tokens
        .map(|token| {
            format!(
                r#"(fp_text user "${{{token}}}"(at 1 2)(layer F.SilkS)(effects(font(size 1 1))))"#
            )
        })
        .join(" ");
    fs::write(
        &board,
        fs::read_to_string(&board).unwrap().replace(
            "(pad A",
            &format!(r#"(property Foo "" (layer F.Fab)(hide yes)) {text} (pad A"#),
        ),
    )
    .unwrap();
    let mut settings: serde_json::Value = serde_json::from_slice(&fs::read(&pro).unwrap()).unwrap();
    settings["text_variables"] = tokens
        .into_iter()
        .map(|t| (t, serde_json::json!("shadow")))
        .collect();
    fs::write(&pro, serde_json::to_vec(&settings).unwrap()).unwrap();
    let (mut s, _) = convert_project(&pro).unwrap();
    for owner in &s.pcb.components {
        for token in tokens {
            let label = s
                .pcb
                .board
                .primitives
                .iter()
                .find(|p| p.caption_owner() == Some(owner.id) && p.text == format!("${{{token}}}"))
                .unwrap();
            let display = &label.caption.as_ref().unwrap().display;
            match token {
                "Foo" => assert_eq!(display.as_deref(), Ok("")),
                "FOOTPRINT_NAME" | "FOOTPRINT_LIBRARY" => {
                    let source = owner.kicad_id.as_deref().unwrap();
                    let (lib, item) = source.split_once(':').unwrap_or(("", source));
                    assert_eq!(
                        display.as_ref().unwrap(),
                        if token == "FOOTPRINT_NAME" { item } else { lib }
                    );
                }
                "Reference" | "REFERENCE" => {
                    assert_eq!(display.as_ref().unwrap(), &owner.designator)
                }
                "Value" | "VALUE" => assert_ne!(display.as_deref(), Ok("shadow")),
                _ => assert!(display.as_ref().unwrap_err().contains(token)),
            }
        }
    }
    for field in s
        .pcb
        .board
        .primitives
        .iter_mut()
        .filter(|p| p.caption.as_ref().is_some_and(|c| c.field == "Foo"))
    {
        field.text = "Filled".into();
    }
    s.pcb.refresh_captions();
    assert!(
        s.pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.text == "${Foo}")
            .all(|p| p.lettering() == "Filled")
    );
}

fn text_board(records: &str) -> eda_model::ProjectState {
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let path = pro.with_extension("kicad_pcb");
    let source = fs::read_to_string(&path).unwrap().replace(
        "(net 1 VCC) (footprint",
        &format!("{records} (net 1 VCC) (footprint"),
    );
    fs::write(&path, source).unwrap();
    convert_project(&pro).unwrap().0
}

#[test]
fn copper_lettering_review_is_per_item_and_follows_undo_and_saved_geometry() {
    use eda_engine::{
        Command, Engine,
        captions::{Proposal, pending, proposal},
        export,
    };
    use eda_model::captions::Disposition;
    let s = text_board(
        r#"(title_block(title "Test"))
        (gr_text "${TITLE} µ\nA" (at 55 45 -90)(layer B.Cu)(effects(font(size 1 1)(thickness 0.15))(justify mirror)))
        (gr_text "      I" (at 39 55)(layer In1.Cu)(effects(font(size 1 1)(thickness 0.15))))"#,
    );
    let mut e = Engine::new(s);
    let back = e
        .snapshot()
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.face == Face::Bottom && p.copper_text())
        .unwrap()
        .clone();
    let inner = e
        .snapshot()
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.face == Face::Inner(1))
        .unwrap();
    assert_eq!(proposal(&e.snapshot().pcb, inner), Proposal::Metal);
    assert!(inner.points[0].x < 0);
    assert!(back.mirror_x && back.rotation == 270);
    assert_eq!(back.lettering(), "Test µ\nA");
    let bottom = |e: &Engine| export::used_layers(e.snapshot(), &["bottom_copper".into()]).is_ok();
    assert!(!bottom(&e));
    let cmd = |disposition| Command::ReviewCopperText {
        object_id: back.id,
        disposition,
    };
    let rev = e.revision();
    assert!(e.execute(rev, cmd(Disposition::ExteriorNote)).is_err());
    e.execute(rev, cmd(Disposition::Metal)).unwrap();
    assert!(bottom(&e));
    assert!(export::used_layers(e.snapshot(), &["inner_1_copper".into()]).is_err());
    assert!(e.execute(rev, cmd(Disposition::Metal)).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("offline/Test.cfproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    assert!(bottom(&e));
    let previous = e.snapshot().pcb.board.parameters.clone();
    let mut parameters = previous.clone();
    parameters.board.insert("TITLE".into(), "New".into());
    e.execute(
        e.revision(),
        Command::TextParameters {
            previous,
            parameters,
        },
    )
    .unwrap();
    assert!(!bottom(&e));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(bottom(&e));
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(!bottom(&e));
    let mut repair = e
        .snapshot()
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.id == back.id)
        .unwrap()
        .clone();
    assert!(pending(&e.snapshot().pcb, &repair));
    assert_eq!(
        repair
            .caption
            .as_ref()
            .unwrap()
            .copper_source
            .as_ref()
            .unwrap()
            .resolved
            .as_deref(),
        Ok("Test µ\nA")
    );
    repair.text = "Fixed".into();
    repair.face = Face::Mechanical;
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(back.id),
            item: Some(repair),
        },
    )
    .unwrap();
    assert!(!bottom(&e));
    e.execute(e.revision(), cmd(Disposition::Exclude)).unwrap();
    assert!(bottom(&e));
}

#[test]
fn copper_lettering_exterior_job_handoff_excludes_ink_and_rechecks_motion() {
    use eda_engine::{
        Command, Engine,
        captions::{Proposal, proposal},
        export,
    };
    use eda_model::captions::Disposition;
    let s = text_board(
        r#"(gr_text "Fab instruction\n\n100R 2GHz" (at 55 10)(layer B.Cu)(effects(font(size 1.5 1.5)(thickness 0.3))))"#,
    );
    let films = ["top_copper".to_owned(), "bottom_copper".to_owned()];
    assert_eq!(
        export::used_layers(&text_board(""), &films).unwrap(),
        ["top_copper"]
    );
    assert_eq!(export::used_layers(&s, &films).unwrap(), films);
    let mut e = Engine::new(s);
    let p = e
        .snapshot()
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.copper_text())
        .unwrap();
    let id = p.id;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("CAM");
    assert_eq!(proposal(&e.snapshot().pcb, p), Proposal::Exterior);
    assert!(export::generate(e.snapshot(), e.revision(), &out).is_err());
    assert!(!out.join("bottom_copper.gbr").exists());
    e.execute(
        e.revision(),
        Command::ReviewCopperText {
            object_id: id,
            disposition: Disposition::ExteriorNote,
        },
    )
    .unwrap();
    let file = dir.path().join("native/Test.cfproj");
    save_all(&file, e.snapshot()).unwrap();
    let mut e = Engine::new(load_project(&file).unwrap());
    assert_eq!(export::used_layers(e.snapshot(), &films).unwrap(), films);
    let m = export::generate(e.snapshot(), e.revision(), &out).unwrap();
    let note = m
        .files
        .iter()
        .find(|f| f.path == "fabrication-notes.txt")
        .unwrap()
        .inspect(&out)
        .unwrap();
    assert!(note.matches_manifest && note.preview.contains("Fab instruction\n\n100R 2GHz"));
    let mut changed = e
        .snapshot()
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .clone();
    assert!(
        !eda_engine::geometry::copper(e.snapshot())
            .iter()
            .any(|c| c.object_id == id)
    );
    changed.points[0].y = native_um(20000);
    assert_eq!(proposal(&e.snapshot().pcb, &changed), Proposal::Crossing);
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(id),
            item: Some(changed),
        },
    )
    .unwrap();
    assert!(export::used_layers(e.snapshot(), &["bottom_copper".into()]).is_err());
    assert!(
        e.execute(
            e.revision(),
            Command::ReviewCopperText {
                object_id: id,
                disposition: Disposition::ExteriorNote
            }
        )
        .is_err()
    );
}

#[test]
fn copper_lettering_unassigned_strokes_obstruct_routes_and_pours_without_self_clearance() {
    use eda_engine::{Command, Engine, export, geometry};
    use eda_model::{Point, captions::Disposition};
    let s = text_board(
        r#"(gr_text "TEST" (at 55 55)(layer In1.Cu)(effects(font(size 1 1)(thickness 0.15))))"#,
    );
    let mut e = Engine::new(s);
    let id = e
        .snapshot()
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.copper_text())
        .unwrap()
        .id;
    e.execute(
        e.revision(),
        Command::ReviewCopperText {
            object_id: id,
            disposition: Disposition::Metal,
        },
    )
    .unwrap();
    let s = e.snapshot();
    let letters: Vec<_> = geometry::copper(s)
        .into_iter()
        .filter(|c| c.object_id == id)
        .collect();
    assert_eq!(letters.len(), 19);
    assert!(
        letters
            .iter()
            .all(|c| c.layers == 4 && c.net_id.is_none() && c.drill.is_none())
    );
    assert!(
        !checks::drc(s)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE" && f.object_ids.contains(&id))
    );
    let route = |x, y| Point::new(native_um(x), native_um(y));
    let net = s.pcb.nets[0].id;
    assert_eq!(
        checks::route_preview_warning(
            s,
            net,
            Layer::Inner(1),
            native_um(400),
            route(12000, 5000),
            &[route(18000, 5000)]
        ),
        Some("Copper clearance")
    );
    let fill = pours::fill(s);
    assert!(fill.iter().any(|i| i.bit == 4));
    assert!(
        fill.iter()
            .filter(|i| i.bit == 4)
            .all(|i| letters.iter().all(|c| !i.contains(c.shape.center())))
    );
    let mut track = s.pcb.tracks[0].clone();
    track.id = eda_model::Id::new_v4();
    track.layer = Layer::Inner(1);
    let mut s = s.clone();
    let dir = tempfile::tempdir().unwrap();
    for (y, touches) in [(5820, false), (5000, true)] {
        track.vertices = vec![route(12000, y), route(18000, y)];
        s.pcb.tracks.push(track.clone());
        let issues = checks::drc(&s);
        let f = issues
            .iter()
            .find(|f| {
                f.rule_id == "DRC_CLEARANCE"
                    && f.object_ids.contains(&id)
                    && f.object_ids.contains(&track.id)
            })
            .unwrap();
        assert_eq!(f.measured == Some(0), touches);
        if touches {
            let err = export::direct(
                &s,
                e.revision(),
                &dir.path().join("CAM"),
                export::default_registration(&s),
                vec!["inner_1_copper".into()],
                false,
            )
            .unwrap_err();
            assert!(err.to_string().contains("Copper text touches"), "{err}");
        }
        s.pcb.tracks.pop();
    }
}

#[test]
fn copper_lettering_cutout_uses_maximum_clearance_and_distinguishes_mixed_ink() {
    use eda_engine::captions::{Proposal, proposal};
    use eda_model::{Point, primitive::Primitive};
    let mut s = text_board(
        r#"(gr_text "-"(at 55 45)(layer B.Cu)(effects(font(size 1 1)(thickness 0.15))))"#,
    );
    let p = s
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.copper_text())
        .unwrap()
        .clone();
    let mark = eda_engine::legend::marks(&p).pop().unwrap();
    let x = (mark.to.x + mark.width / 2.).round() as i64 + native_um(200);
    let at = p.points[0];
    let cut = |x| Primitive {
        id: eda_model::Id::new_v4(),
        kind: Kind::Cutout,
        face: Face::Mechanical,
        points: eda_model::pcb::FixedCopper::rectangle(
            Point::new(x, at.y - native_um(1000)),
            Point::new(at.x + native_um(2000), at.y + native_um(1000)),
        ),
        width: 1,
        ..Default::default()
    };
    s.pcb.board.primitives.push(cut(x));
    s.pcb.board.routing = Default::default();
    s.pcb.applied_constraints.clear();
    for (edge, electrical, invalid) in [(150, 250, true), (250, 150, true), (150, 150, false)] {
        let r = s.pcb.board.pours.imported_rules.as_mut().unwrap();
        r.minima = None;
        r.edge = native_um(edge);
        r.clearance = native_um(electrical);
        let findings = checks::drc(&s);
        let hit = findings
            .iter()
            .find(|f| f.rule_id == "DRC_BOARD_EDGE" && f.object_ids.contains(&p.id));
        assert_eq!(hit.is_some(), invalid, "{edge} {electrical}");
        if let Some(f) = hit {
            assert!(f.measured.unwrap().abs_diff(native_um(200)) < 3);
            assert_eq!(f.required, Some(native_um(250)));
        }
    }
    for (x, expected) in [
        (at.x, Proposal::Crossing),
        (at.x - native_um(1000), Proposal::Cutout),
    ] {
        *s.pcb.board.primitives.last_mut().unwrap() = cut(x);
        assert_eq!(proposal(&s.pcb, &p), expected);
    }
}

#[test]
fn copper_lettering_group_translation_is_atomic_and_invalidates_reviews() {
    use eda_engine::{Command, Engine, captions::pending};
    use eda_model::{Point, captions::Disposition};
    let s = text_board(
        r#"(gr_text "X" (at 55 45)(layer F.Cu)(effects(font(size 1 1)(thickness 0.15))))
        (gr_text "Y" (at 55 55)(layer In1.Cu)(effects(font(size 1 1)(thickness 0.15))))"#,
    );
    let mut e = Engine::new(s);
    let strings = |e: &Engine| {
        e.snapshot()
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.copper_text())
            .cloned()
            .collect::<Vec<_>>()
    };
    let ids = strings(&e).iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids.len(), 2);
    for &object_id in &ids {
        e.execute(
            e.revision(),
            Command::ReviewCopperText {
                object_id,
                disposition: Disposition::Metal,
            },
        )
        .unwrap();
    }
    let before = strings(&e);
    let translate = || Command::MoveCopperText {
        ids: ids.clone(),
        delta: Point { x: 1_000_000, y: 0 },
    };
    e.execute(e.revision(), translate()).unwrap();
    for (p, q) in strings(&e).iter().zip(&before) {
        assert_eq!(p.points[0].x, q.points[0].x + 1_000_000);
        assert!(pending(&e.snapshot().pcb, p));
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(strings(&e), before);
    let mut lock = before[1].clone();
    lock.locked = true;
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(lock.id),
            item: Some(lock),
        },
    )
    .unwrap();
    let locked = strings(&e);
    assert!(e.execute(e.revision(), translate()).is_err());
    assert_eq!(strings(&e), locked);
}

#[test]
fn copper_lettering_rounded_fill_tangent_and_overlap_block_output() {
    use eda_engine::{Command, Engine, export};
    use eda_model::{
        Id, Point,
        captions::Disposition,
        pcb::{CopperKind, FixedCopper},
    };
    let pt = |x: f64, y: f64| {
        Point::new(
            (x / 0.00000254).round() as i64,
            (y / 0.00000254).round() as i64,
        )
    };
    for (shift, y) in [(0, 5.62041), (177, 5.62035)] {
        let mut s = text_board(
            r#"(gr_text "TEST"(at 55 55)(layer F.Cu)(effects(font(size 1 1)(thickness 0.15))))"#,
        );
        let p = s
            .pcb
            .board
            .primitives
            .iter_mut()
            .find(|p| p.copper_text())
            .unwrap();
        let object_id = p.id;
        if shift != 0 {
            p.points[0].y -= shift;
            p.width = 59449;
            p.width_nm = None;
        }
        let fill = FixedCopper {
            id: Id::new_v4(),
            net_id: None,
            layer: Layer::TopCopper,
            kind: CopperKind::Fill,
            vertices: FixedCopper::rectangle(pt(13.4, y), pt(14., 6.)),
            locked: false,
        };
        s.pcb.board.fixed_copper.push(fill);
        let mut e = Engine::new(s);
        e.execute(
            e.revision(),
            Command::ReviewCopperText {
                object_id,
                disposition: Disposition::Metal,
            },
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("CAM");
        let err = export::direct(
            e.snapshot(),
            e.revision(),
            &out,
            Default::default(),
            vec!["top_copper".into()],
            false,
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("Copper text touches copper artwork"),
            "{err}"
        );
        assert!(!out.exists());
        export::direct(
            e.snapshot(),
            e.revision(),
            &out,
            eda_model::outputs::Registration {
                format: eda_model::outputs::Grid::Mm46,
                ..Default::default()
            },
            vec!["top_copper".into()],
            false,
        )
        .unwrap();
    }
}

#[test]
fn footprint_identity_and_units_follow_physical_channels_offline() {
    use eda_engine::{eco, queries};
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let original = fs::read_to_string(&board).unwrap();
    let spelling = r#""Board:Edited""#;
    let text=original.replacen(spelling,r#""Other:Renamed" (units(unit(name "A")(pins K A))(unit(name "B")(pins A K)))(duplicate_pad_numbers_are_jumpers no)"#,1).replace(spelling,r#""Board:Edited" (units)"#);
    fs::write(&board, text).unwrap();
    for path in [&pro, &board] {
        let (s, report) = convert_project(path).unwrap();
        assert_eq!(s.pcb.components.len(), 2);
        assert_eq!(s.pcb.pads.len(), 4);
        assert!(
            report
                .notices
                .iter()
                .any(|n| n.contains("Empty footprint units"))
        );
        let saved = tempfile::tempdir().unwrap();
        let out = saved.path().join("Offline.cfproj");
        save_all(&out, &s).unwrap();
        let reopened = load_project(&out).unwrap();
        assert_eq!(reopened.pcb, s.pcb);
        assert_eq!(reopened.footprints, s.footprints);
        let rows = eco::footprints::inspect(&reopened);
        assert_eq!(rows.len(), 2);
        let row = rows.iter().find(|o| o.reference == "D1").unwrap();
        let owner = s
            .pcb
            .components
            .iter()
            .find(|c| Some(c.id) == row.board)
            .unwrap();
        assert_eq!(owner.kicad_id.as_deref(), Some("Other:Renamed"));
        assert!(row.issues.is_empty(), "{:?}", row.issues);
        let doc = queries::document_get(&reopened, reopened.footprints.id).unwrap();
        let data = doc["footprints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == owner.footprint_id.to_string())
            .unwrap();
        assert_eq!(
            data["details"]["units"],
            serde_json::json!([{"name":"A","pins":["K","A"]},{"name":"B","pins":["A","K"]}])
        );
        assert_eq!(data["details"]["duplicate_pad_numbers_are_jumpers"], false);
        if path == &pro {
            assert_eq!(row.hint.as_deref(), Some("Library:Unpublished"));
            assert!(report.notices.iter().any(|n| n.contains("D1")
                && n.contains("Other:Renamed")
                && n.contains("Library:Unpublished")));
            assert!(
                eco::propose(&reopened, eda_model::ProjectRevision::new_session())
                    .rows
                    .is_empty()
            );
        } else {
            assert!(row.gates.is_empty());
        }
    }
}

#[test]
fn footprint_units_review_logical_metadata_but_refuse_malformed_or_bridged_lists() {
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let board = pro.with_extension("kicad_pcb");
    let original = fs::read_to_string(&board).unwrap();
    let with = |fields: &str| {
        fs::write(
            &board,
            original.replacen("(pad A", &format!("{fields}(pad A"), 1),
        )
        .unwrap()
    };
    with("(units(unit(name A)(pins))(unit(name A)(pins K K 99)))");
    let (s, r) = convert_project(&pro).unwrap();
    assert_eq!(s.pcb.pads.len(), 4);
    for issue in ["no pins", "Duplicate footprint unit", "repeats pin", "99"] {
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("D1") && n.contains(issue)),
            "{:?}",
            r.notices
        );
    }
    for fields in [
        "(units(unit(name A)))",
        "(units(unit(name A)(pins (K))))",
        "(units)(units)",
        "(duplicate_pad_numbers_are_jumpers maybe)",
        "(jumper_pad_groups K A)",
    ] {
        with(fields);
        assert!(convert_project(&pro).is_err(), "{fields}");
        assert!(convert_project(&board).is_err(), "{fields}");
    }
}

#[test]
fn footprint_membership_disagreement_names_both_contact_sets() {
    let dir = tempfile::tempdir().unwrap();
    let pro = copy(dir.path());
    let child = dir.path().join("Channel.kicad_sch");
    let board = pro.with_extension("kicad_pcb");
    fs::write(
        &child,
        fs::read_to_string(&child).unwrap().replace(
            "(no_connect (at 47 50))",
            "(global_label RETURN (at 47 50 0))",
        ),
    )
    .unwrap();
    let text = fs::read_to_string(&board)
        .unwrap()
        .replacen("(net 1 VCC)", "(net 1 VCC)(net 2 RETURN)", 1)
        .replace("(size 2 1)(layers", "(size 2 1)(net 2 RETURN)(layers");
    fs::write(&board, &text).unwrap();
    assert_eq!(convert_project(&pro).unwrap().1.matching_groups, 2);
    let (start, end) = text.split_once("(footprint").unwrap();
    fs::write(
        &board,
        format!(
            "{start}(footprint{}",
            end.replacen("(net 2 RETURN)", "(net 1 VCC)", 1).replacen(
                "(size 3 1)(net 1 VCC)",
                "(size 3 1)(net 2 RETURN)",
                1
            )
        ),
    )
    .unwrap();
    let error = convert_project(&pro).err().unwrap().to_string();
    for pair in ["D1.A + D2.A", "D1.K + D2.K", "D1.A + D2.K", "D1.K + D2.A"] {
        assert!(error.contains(pair), "{error}");
    }
}

#[test]
fn mounting_roles_do_not_rewrite_the_installed_footprint() -> anyhow::Result<()> {
    use eda_engine::{Command, Engine, assembly, eco, geometry::nonplated_holes};
    use eda_model::ProjectRevision;
    let dir = tempfile::tempdir()?;
    let project = mounting_pair(dir.path());
    let sch = project.with_extension("kicad_sch");
    let pcb = project.with_extension("kicad_pcb");
    let sheet = fs::read_to_string(&sch)?;
    let board = fs::read_to_string(&pcb)?;
    for bits in 0..16 {
        let flag = |b| if bits & b != 0 { "yes" } else { "no" };
        fs::write(
            &sch,
            sheet.replace(
                "(in_bom no)(exclude_from_sim yes)(dnp yes)",
                &format!(
                    "(in_bom {})(in_pos_files {})(dnp {})(exclude_from_sim {})",
                    flag(1),
                    flag(2),
                    flag(4),
                    flag(8)
                ),
            ),
        )?;
        // Deliberately disagree on every assembly flag.
        let attr = [
            (1, "exclude_from_bom"),
            (2, "exclude_from_pos_files"),
            (4, "dnp"),
        ]
        .into_iter()
        .filter_map(|(b, a)| ((bits & b != 0) ^ (b == 4)).then_some(a))
        .collect::<Vec<_>>()
        .join(" ");
        fs::write(
            &pcb,
            board.replace("exclude_from_pos_files exclude_from_bom dnp", &attr),
        )?;
        let (s, _) = convert_project(&project)?;
        let p = s
            .schematic
            .components
            .iter()
            .find(|p| p.designator == "X1")
            .unwrap();
        assert_eq!(p.part_options.exclude_from_sim, bits & 8 != 0);
        assert_eq!(p.part_options.exclude_from_pos_files, bits & 2 == 0);
        assert!(!p.part_options.simulated());
        assert_eq!(assembly::bom_csv(&s).contains("X1"), bits & 5 == 1);
        assert_eq!(assembly::pick_place(&s).contains("X1"), bits & 7 == 4);
        if bits == 0 {
            use eda_engine::variants::VariationEdit;
            let mut e = Engine::new(s.clone());
            let variant_id = e
                .execute(
                    e.revision(),
                    Command::CreateVariant {
                        name: "Hardware".into(),
                        description: String::new(),
                        copy_from: None,
                    },
                )?
                .changed_object_ids[0];
            e.execute(
                e.revision(),
                Command::SetOutputVariant {
                    variant_id: Some(variant_id),
                },
            )?;
            for (change, included) in [
                (VariationEdit::NotFitted(false), true),
                (VariationEdit::NotFitted(true), false),
                (VariationEdit::Reset, false),
            ] {
                e.execute(
                    e.revision(),
                    Command::VaryComponents {
                        variant_id,
                        component_ids: vec![p.id],
                        change,
                    },
                )?;
                assert_eq!(assembly::pick_place(e.snapshot()).contains("X1"), included);
                assert!(!assembly::bom_csv(e.snapshot()).contains("X1"));
            }
        }
        assert!(
            eco::propose(&s, ProjectRevision::new_session())
                .rows
                .is_empty()
        );
    }
    let (s, _) = convert_project(&project)?;
    let before = s.pcb.clone();
    let c = s
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "X1")
        .unwrap()
        .clone();
    let mut engine = Engine::new(s);
    let mut options = c.part_options.clone();
    options.schematic_only = true;
    options.exclude_from_bom = true;
    engine.execute(
        engine.revision(),
        Command::SetPartOptions {
            component_id: c.id,
            options,
        },
    )?;
    let s = engine.snapshot();
    assert_eq!(before, s.pcb);
    let proposal = eco::propose(s, engine.revision());
    let ids = proposal.rows.iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    let (trial, result) = eco::preview(s, &proposal, &ids).unwrap();
    assert!(result.pending.is_empty());
    assert_eq!(nonplated_holes(&trial).len(), 1);
    assert_eq!(nonplated_holes(s).len(), 2);
    assert!(
        eco::propose(&trial, ProjectRevision::new_session())
            .rows
            .is_empty()
    );
    engine.execute(
        engine.revision(),
        Command::Undo {
            transaction_id: engine.undo_tip().unwrap(),
        },
    )?;
    assert_eq!(engine.snapshot().pcb, before);
    Ok(())
}

#[test]
fn stacked_contacts_and_owner_films_are_independent() -> anyhow::Result<()> {
    use eda_engine::{
        geometry::{lands, nonplated_holes},
        solder_mask::{openings, paste_openings},
    };
    let dir = tempfile::tempdir()?;
    let pcb = dir.path().join("Stack.kicad_pcb");
    let data = r#"(kicad_pcb(version 20241229)(generator copperfold)(layers(0 F.Cu signal)(1 In1.Cu signal)(2 In2.Cu signal)(31 B.Cu signal))(setup(tenting front back))(net 1 LINK)
    (gr_rect(start 0 0)(end 30 30)(stroke(width 0.05)(type default))(fill no)(layer Edge.Cuts))
    (footprint "Test:Multi" (layer F.Cu)(uuid 304fc99a-e966-424a-aa18-8f4ed2a59e08)(at 15 15 90)
    (property Reference A1(layer F.SilkS))
    (pad 1 thru_hole circle(at 0 0)(size 2.6 2.6)(drill 2.2)(layers *.Cu *.Mask)(net 1 LINK))
    (pad 1 connect circle(at 0 0)(size 3.8 3.8)(layers F.Cu F.Mask)(net 1 LINK))
    (pad 1 connect circle(at 0 0)(size 3.2 3.2)(layers B.Cu B.Mask)(net 1 LINK))
    (pad "" smd rect(at 5 0 90)(size 0.85 0.65)(layers F.Paste)(tenting(front none)(back none)))
    (pad "" np_thru_hole circle(at -4 0)(size 1 1)(drill 1)(layers F&B.Cu B.Mask F.Paste)(tenting(front none)(back none)))
    (pad "" np_thru_hole circle(at 0 -5)(size 1 1)(drill 1)(layers *.Cu))))"#;
    fs::write(&pcb, data)?;
    let (mut s, _) = convert_project(&pcb)?;
    assert_eq!(s.pcb.pads.len(), 3);
    assert_eq!(s.pcb.nets[0].member_pad_ids.len(), 3);
    assert_eq!(nonplated_holes(&s).len(), 2);
    for bottom in [false, true, false] {
        s.pcb.components[0].bottom = bottom;
        let shapes = lands(&s);
        assert_eq!(shapes.iter().filter(|s| s.drill.is_some()).count(), 1);
        assert_eq!(shapes.iter().filter(|s| s.layers & 4 != 0).count(), 1);
        let front = if bottom { 2 } else { 1 };
        assert_eq!(openings(&s, &shapes, front, 0).len(), 2);
        assert_eq!(openings(&s, &shapes, 3 - front, 0).len(), 3);
        assert_eq!(paste_openings(&s, &shapes, front, 0).len(), 2);
        assert!(paste_openings(&s, &shapes, 3 - front, 0).is_empty());
    }
    Ok(())
}

#[test]
fn repeated_nc_lands_need_explicit_isolated_assignments() -> anyhow::Result<()> {
    use eda_engine::eco;
    let dir = tempfile::tempdir()?;
    let project = copy(dir.path());
    let pcb = project.with_extension("kicad_pcb");
    let text = fs::read_to_string(&pcb)?.replace(
        "(net 1 VCC) (footprint",
        "(net 1 VCC)(net 2 Left)(net 3 Right)(net 4 Up)(net 5 Down) (footprint",
    );
    let land = "(pad A smd rect(at 1 0 90)(size 2 1)(layers F.Cu F.Mask F.Paste))";
    let pair = |a: &str, b: &str| {
        format!(
            "(pad A smd rect(at 1 0 90)(size 2 1)(layers F.Cu F.Mask F.Paste)(net {a})(pintype passive+no_connect))(pad A smd rect(at 4 0 90)(size 2 1)(layers F.Cu F.Mask F.Paste)(net {b})(pintype passive+no_connect))"
        )
    };
    let text = text.replacen(land, &pair("2 Left", "3 Right"), 1).replacen(
        land,
        &pair("4 Up", "5 Down"),
        1,
    );
    for path in [&project, &pcb] {
        fs::write(&pcb, &text)?;
        let (s, _) = convert_project(path)?;
        let dest = tempfile::tempdir()?;
        let f = dest.path().join("Copy.cfproj");
        save_all(&f, &s)?;
        let s = load_project(&f)?;
        assert_eq!(s.pcb.pads.iter().filter(|p| p.source_nc).count(), 4);
        for name in ["Left", "Right", "Up", "Down"] {
            let n = s.pcb.nets.iter().find(|n| n.name == name).unwrap();
            assert_eq!(n.member_pad_ids.len(), 1);
        }
        if path == &project {
            assert!(
                eco::propose(&s, eda_model::ProjectRevision::new_session())
                    .rows
                    .is_empty()
            );
        }
        for bad in [
            text.replacen("passive+no_connect", "passive", 1),
            text.replacen("2 Left)(pintype", "1 VCC)(pintype", 1),
        ] {
            fs::write(&pcb, bad)?;
            assert!(convert_project(path).is_err());
        }
    }
    Ok(())
}

#[test]
fn board_only_holes_keep_their_own_placement_and_virtual_exclusions() -> anyhow::Result<()> {
    use eda_engine::{assembly, eco, geometry::nonplated_holes};
    use eda_model::ProjectRevision;
    let temp = tempfile::tempdir()?;
    let project = mounting_pair(temp.path());
    let pcb = project.with_extension("kicad_pcb");
    let text = fs::read_to_string(&pcb)?;
    let attrs = "(attr exclude_from_pos_files exclude_from_bom dnp)";
    for (flag, why) in [
        ("board_only", "board_only"),
        ("exclude_from_bomm", "exclude_from_bomm"),
    ] {
        fs::write(&pcb, text.replace(attrs, &format!("(attr {flag})")))?;
        let err = convert_project(&project).err().unwrap();
        assert!(format!("{err:#}").contains(why), "{err:#}");
        if flag == "board_only" {
            let (loose, report) = convert_project(&pcb)?;
            assert!(
                report
                    .notices
                    .iter()
                    .any(|note| note.contains("Unresolved schematic path"))
            );
            assert!(
                loose
                    .pcb
                    .components
                    .iter()
                    .filter(|c| c.designator.starts_with('X'))
                    .all(|c| c.id == c.source_component_id)
            );
        } else {
            assert!(convert_project(&pcb).is_err());
        }
    }
    let extra = r#"(footprint "Local:Extra"(layer F.Cu)(locked yes)(at 50 46 90)
          (uuid 22222222-aaaa-4444-8888-000000000003)
          (property Reference X3(layer F.SilkS)(hide yes))(property Value Spacer(layer F.Fab))
          (attr board_only)
          (pad "" np_thru_hole circle(at 0 0)(size 2 2)(drill 2)(layers "*.Cu" "F.Mask")))"#;
    fs::write(
        &pcb,
        format!(
            "{}{extra})",
            text.trim()
                .strip_suffix(')')
                .unwrap()
                .replace(attrs, "(attr virtual)")
        ),
    )?;
    for input in [&project, &pcb] {
        let (s, _) = convert_project(input)?;
        let saved = temp
            .path()
            .join(input.extension().unwrap())
            .join("Dual.cfproj");
        save_all(&saved, &s)?;
        let s = load_project(&saved)?;
        let independent = s
            .pcb
            .components
            .iter()
            .find(|c| c.designator == "X3")
            .unwrap();
        assert_eq!(independent.source_component_id, independent.id);
        assert!(s.pcb.board.placement.locked.contains(&independent.id));
        assert_eq!(nonplated_holes(&s).len(), 3);
        if input == &project {
            assembly::review(&s, eda_model::outputs::Generator::PickPlace).unwrap();
            let mut stale = s.clone();
            stale
                .pcb
                .components
                .iter_mut()
                .find(|c| c.id == independent.id)
                .unwrap()
                .source_component_id = eda_model::Id::new_v4();
            assert!(assembly::review(&stale, eda_model::outputs::Generator::PickPlace).is_err());
        }
        let positions = assembly::pick_place(&s);
        assert!(positions.contains("X3"), "{positions}");
        for name in ["X1", "X2"] {
            let owner = s
                .pcb
                .components
                .iter()
                .find(|c| c.designator == name)
                .unwrap();
            let h = owner.hardware.as_ref().unwrap();
            assert!(h.exclude_from_pos_files && h.exclude_from_bom && !h.dnp);
            assert!(!positions.contains(name));
        }
        if input == &project {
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
fn dimensions_and_registration_follow_owners_and_plot_only_on_their_films() -> anyhow::Result<()> {
    use eda_engine::{geometry, legend, solder_mask};
    use eda_model::marks::{Film, Form};
    let dir = tempfile::tempdir()?;
    let pro = copy(dir.path());
    let file = pro.with_extension("kicad_pcb");
    let dim = r#"(dimension(type orthogonal)(layer Dwgs.User)(pts(xy 45 44)(xy 46 56))
 (height 4)(orientation 1)(gr_text "stale"(at 55 45)(layer Dwgs.User)(effects(font(size 1 1)(thickness 0.15))))
 (format(units 2)(units_format 1)(precision 2))(style(thickness 0.1)(arrow_length 1.27)(text_position_mode 0)(extension_height 0.5)(extension_offset 0)(keep_text_aligned yes)))"#;
    let marks = ["F.Cu", "F.Mask", "Edge.Cuts"]
        .map(|layer| format!("(target plus(at 55 45)(size 5)(width 0.05)(layer {layer}))"))
        .join("");
    let src = fs::read_to_string(&file)?
        .replacen("(pad A", &format!("{dim}(pad A"), 1)
        .replace("(gr_rect(start 40", &format!("{marks}(gr_rect(start 40"));
    fs::write(&file, &src)?;
    for input in [&pro, &file] {
        let (s, _) = convert_project(input)?;
        let p = s
            .pcb
            .board
            .primitives
            .iter()
            .find(|p| p.mark.as_ref().is_some_and(|m| m.form == Form::Linear))
            .unwrap();
        assert_eq!(p.value().as_deref(), Some("12.00 mm"));
        let pt = legend::marks::text_anchor(p).unwrap();
        assert!(pt.x.abs_diff(native_um(7850)) <= 2 && pt.y.abs_diff(native_um(10000)) <= 2);
        let id = p.caption_owner().unwrap();
        let mut moved = s.pcb.clone();
        let c = moved.components.iter_mut().find(|c| c.id == id).unwrap();
        c.position.x += 10_000;
        eda_engine::captions::preview(&s.pcb, &mut moved);
        let after = moved
            .board
            .primitives
            .iter()
            .find(|q| q.id == p.id)
            .unwrap();
        assert_eq!(after.points[0].x, p.points[0].x + 10_000);
        let copper = geometry::copper(&s);
        let openings = solder_mask::openings(&s, &copper, 1, 0);
        let targets = s
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.mark.as_ref().is_some_and(|m| m.target()))
            .collect::<Vec<_>>();
        assert_eq!(targets.len(), 3);
        for p in targets {
            let mask = p.mark.as_ref().unwrap().film == Film::Mask;
            let metal = p.face == Face::Top && !mask;
            for (items, expected) in [(&copper, metal), (&openings, mask)] {
                assert_eq!(items.iter().any(|q| q.object_id == p.id), expected);
                assert!(
                    items
                        .iter()
                        .all(|q| q.object_id != p.id || q.drill.is_none() && q.net_id.is_none())
                );
            }
        }
        let dst = tempfile::tempdir()?;
        let path = dst.path().join("Drawing.edaproj");
        save_all(&path, &s)?;
        let reopened = load_project(&path)?;
        assert_eq!(reopened.pcb.board, s.pcb.board);
    }
    Ok(())
}

#[test]
fn copper_dimension_review_tracks_strokes_and_decimal_length_after_retirement() -> anyhow::Result<()>
{
    use eda_engine::{Command, Engine, export};
    use eda_model::captions::Disposition;
    let dir = tempfile::tempdir()?;
    let file = copy(dir.path()).with_extension("kicad_pcb");
    let dim = r#"(dimension(type aligned)(layer F.Cu)(pts(xy 45 54)(xy 65 54))(height 1)
 (gr_text "20 mm"(at 55 55)(layer F.Cu)(effects(font(size 1 1)(thickness 0.15))))
 (format(units 2)(units_format 1)(precision 2))(style(thickness 0.15)(arrow_length 1.27)
 (text_position_mode 0)(extension_height 0.5)(extension_offset 0)(keep_text_aligned yes)))"#;
    let src =
        fs::read_to_string(&file)?.replace("(gr_rect(start 40", &format!("{dim}(gr_rect(start 40"));
    fs::write(&file, &src)?;
    let (s, _) = convert_project(&file)?;
    fs::remove_file(&file)?;
    let id = s
        .pcb
        .board
        .primitives
        .iter()
        .find(|p| p.copper_dimension())
        .unwrap()
        .id;
    let mut e = Engine::new(s);
    let find = |e: &Engine| {
        e.snapshot()
            .pcb
            .board
            .primitives
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .clone()
    };
    let allowed = |e: &Engine| export::used_layers(e.snapshot(), &["top_copper".into()]).is_ok();
    let accept = Command::ReviewCopperText {
        object_id: id,
        disposition: Disposition::Metal,
    };
    assert!(!allowed(&e));
    e.execute(e.revision(), accept.clone())?;
    assert!(allowed(&e));
    let copper: Vec<_> = eda_engine::geometry::copper(e.snapshot())
        .into_iter()
        .filter(|c| c.object_id == id)
        .collect();
    assert!(
        copper.len() > 10
            && copper
                .iter()
                .all(|c| c.net_id.is_none() && c.drill.is_none() && c.layers == 1)
    );
    let filled = pours::fill(e.snapshot());
    assert!(filled.iter().any(|i| i.bit == 1));
    assert!(
        filled
            .iter()
            .filter(|i| i.bit == 1)
            .all(|i| copper.iter().all(|c| !i.contains(c.shape.center())))
    );
    let mut crossing = e.snapshot().clone();
    let mut track = crossing.pcb.tracks[0].clone();
    track.id = eda_model::Id::new_v4();
    track.vertices = [4000, 6000]
        .into_iter()
        .map(|y| eda_model::Point::new(native_um(8000), native_um(y)))
        .collect();
    crossing.pcb.tracks.push(track.clone());
    assert!(
        checks::drc(&crossing)
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE"
                && f.object_ids.contains(&id)
                && f.object_ids.contains(&track.id)
                && f.measured == Some(0))
    );
    let mut item = find(&e);
    item.mark.as_mut().unwrap().arrow_length = Some(native_um(2500));
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(id),
            item: Some(item),
        },
    )?;
    assert!(!allowed(&e));
    e.execute(e.revision(), accept)?;
    let dst = dir.path().join("offline/Test.cfproj");
    save_all(&dst, e.snapshot())?;
    let e = Engine::new(load_project(&dst)?);
    assert!(allowed(&e));
    assert_eq!(find(&e).mark.unwrap().arrow_length, Some(native_um(2500)));
    Ok(())
}

#[test]
fn graphical_dimension_owner_and_separate_profile_locks() -> anyhow::Result<()> {
    use eda_model::marks::ProfileCurve;
    let dir = tempfile::tempdir()?;
    let project = copy(dir.path());
    let file = project.with_extension("kicad_pcb");
    let graphics = r#"(footprint "Board:Graphic"(layer F.Cu)(uuid 7b74e9a6-cd80-4f45-8212-5d2e13bf04db)(at 45 45)
        (property "Reference" "G1"(layer F.SilkS))
        (dimension(type aligned)(layer Dwgs.User)(pts(xy 45 44)(xy 65 44))(height 1)
         (gr_text "20 mm"(at 55 45)(layer Dwgs.User)(effects(font(size 1 1)(thickness 0.15))))
         (format(units 2)(precision 2))))
        (gr_rect(start 42 42)(end 43 43)(stroke(width 0.12)(type default))(fill no)(layer Edge.Cuts)(locked yes))
        (gr_rect(start 44 42)(end 45 43)(stroke(width 0.3)(type default))(fill no)(layer Edge.Cuts))
        (gr_circle(center 50 45)(end 52 45)(stroke(width 0.1)(type default))(fill no)(layer Edge.Cuts))
        (gr_poly(pts(xy 55 43)(xy 56 43)(xy 55 45))(layer Edge.Cuts))
        (gr_curve(pts(xy 62 43)(xy 59 46)(xy 65 46)(xy 65 43))(layer Edge.Cuts))
        (gr_line(start 65 43)(end 62 43)(layer Edge.Cuts))"#;
    let source = fs::read_to_string(&file)?
        .replace("(gr_rect(start 40", &format!("{graphics}(gr_rect(start 40"));
    fs::write(&file, source)?;
    for path in [&file, &project] {
        let (s, _) = convert_project(path)?;
        let board = &s.pcb.board;
        assert_eq!(board.drawings.outline.len(), 4);
        let cuts = board
            .primitives
            .iter()
            .filter(|p| p.cut())
            .collect::<Vec<_>>();
        assert_eq!(cuts.len(), 5);
        assert_eq!(cuts.iter().filter(|p| p.locked).count(), 1);
        assert!(
            cuts.iter()
                .any(|p| p.locked && p.width == native_um(120) && p.profile.len() == 4)
        );
        assert!(
            cuts.iter()
                .any(|p| !p.locked && p.width == native_um(300) && p.profile.len() == 4)
        );
        assert!(
            cuts.iter()
                .any(|p| matches!(p.profile[0].curve, Some(ProfileCurve::Circle { .. })))
        );
        assert!(cuts.iter().any(|p| {
            p.profile
                .iter()
                .any(|s| matches!(s.curve, Some(ProfileCurve::Bezier { .. })))
        }));
        let c = s
            .pcb
            .components
            .iter()
            .find(|c| c.designator == "G1")
            .unwrap();
        assert_eq!(c.id, c.source_component_id);
        assert!(
            c.standalone
                .as_ref()
                .is_some_and(|h| h.exclude_from_bom && h.exclude_from_pos_files)
        );
        assert!(
            board.primitives.iter().any(
                |p| p.caption_owner() == Some(c.id) && p.value().as_deref() == Some("20.00 mm")
            )
        );
        let dst = tempfile::tempdir()?;
        let path = dst.path().join("Geometry.cfproj");
        save_all(&path, &s)?;
        let reopened = load_project(&path)?;
        assert_eq!(reopened.pcb.board, *board);
    }
    Ok(())
}

#[test]
fn minus_one_nm_solid_silk_polygons_are_fills_only() {
    let tmp = tempfile::tempdir().unwrap();
    let pro = copy(tmp.path());
    let pcb = pro.with_extension("kicad_pcb");
    let original = fs::read_to_string(&pcb).unwrap();
    let poly = "(gr_poly(pts(xy 41 41)(xy 42 41)(xy 41 42))(layer F.SilkS)(stroke(width -0.000001)(type solid))(fill yes))";
    let write = |item: &str| {
        fs::write(
            &pcb,
            original.replace("(gr_rect", &format!("{item}(gr_rect")),
        )
        .unwrap()
    };
    for bad in [
        poly.replace("-0.000001", "-0.000002"),
        poly.replace("fill yes", "fill no"),
        poly.replace("fill yes", "fill hatch"),
        poly.replace("type solid", "type dash"),
        poly.replace("F.SilkS", "F.Cu"),
        poly.replace("F.SilkS", "B.Mask"),
        poly.replace("F.SilkS", "Edge.Cuts"),
    ] {
        write(&bad);
        for path in [&pcb, &pro] {
            assert!(convert_project(path).is_err(), "{bad}");
        }
    }
    write(&format!("{poly}{}", poly.replace("F.SilkS", "B.SilkS")));
    for path in [&pcb, &pro] {
        let (state, report) = convert_project(path).unwrap();
        assert_eq!(
            report
                .notices
                .iter()
                .filter(|s| s.contains("−1 nm"))
                .count(),
            2
        );
        let dir = tempfile::tempdir().unwrap();
        let save = dir.path().join("board.cfproj");
        save_all(&save, &state).unwrap();
        let mut restored = load_project(&save).unwrap();
        assert_eq!(restored.pcb.board.graphics, state.pcb.board.graphics);
        assert_eq!(restored.pcb.board.graphics.len(), 2);
        assert!(restored.pcb.board.legend.is_empty());
        restored.output_job.gerber_layers =
            vec!["top_silkscreen".into(), "bottom_silkscreen".into()];
        let out = dir.path().join("cam");
        eda_engine::export::generate(&restored, eda_model::ProjectRevision::new_session(), &out)
            .unwrap();
        for layer in ["top", "bottom"] {
            let plot = fs::read_to_string(out.join(format!("{layer}_silkscreen.gbr"))).unwrap();
            assert_eq!(plot.matches("G36*").count(), 1);
        }
    }
}

#[test]
fn isolated_plated_hardware_keeps_physical_number_and_rejects_a_net() -> anyhow::Result<()> {
    use eda_engine::{assembly, eco, export, geometry};
    use eda_model::ProjectRevision;
    let d = tempfile::tempdir()?;
    let p = mounting_pair(d.path());
    let b = p.with_extension("kicad_pcb");
    let pcb=fs::read_to_string(&b)?
        .replace("(attr exclude_from_pos_files exclude_from_bom dnp)","(attr)")
        .replace(r#"(pad "" np_thru_hole circle(at 0 0)(size 2.7 2.7)(drill 2.7)(layers "F&B.Cu" "*.Mask")"#,r#"(pad "1" thru_hole circle(at 0 0)(size 4.5 4.5)(drill 2.95)(layers "*.Cu" "*.Mask")"#);
    fs::write(&b, &pcb)?;
    let (state, _) = convert_project(&p)?;
    let offline = d.path().join("out/Pair.cfproj");
    save_all(&offline, &state)?;
    let state = load_project(&offline)?;
    assert!(geometry::nonplated_holes(&state).is_empty());
    for c in state
        .pcb
        .components
        .iter()
        .filter(|c| c.designator.starts_with('X'))
    {
        assert!(c.hardware.is_some() && c.placement.as_ref().unwrap().source_uuid.is_some());
        let pads = state
            .pcb
            .pads
            .iter()
            .filter(|pad| pad.component_id == c.id)
            .collect::<Vec<_>>();
        assert_eq!(pads.len(), 1);
        assert!(pads[0].net_id.is_none() && pads[0].number == "1");
        assert!(assembly::pick_place(&state).contains(&c.designator));
    }
    assert!(
        eco::propose(&state, ProjectRevision::new_session())
            .rows
            .is_empty()
    );
    let plots = d.path().join("plots");
    export::generate(&state, ProjectRevision::new_session(), &plots)?;
    assert!(fs::read_to_string(plots.join("plated.drl"))?.contains("C2.950"));
    fs::write(
        &b,
        pcb.replacen("(drill 2.95)", "(drill 2.95)(net 1 VCC)", 1),
    )?;
    let msg = format!("{:#}", convert_project(&p).err().unwrap());
    assert!(
        msg.contains("X1") && msg.contains("Remove pad nets"),
        "{msg}"
    );
    Ok(())
}

#[test]
fn generated_chain_ownership_and_unknown_controls() {
    use eda_engine::signals::{Action, preview};
    let dir = tempfile::tempdir().unwrap();
    let project = copy(dir.path());
    let pcb = project.with_extension("kicad_pcb");
    let original = fs::read_to_string(&pcb).unwrap();
    let member = "11111111-2222-3333-4444-555555555555";
    let generator = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    let row = format!(
        "(generated(uuid {generator})(type tuning_pattern)(layer F.Cu)(tuning_mode single)(min_amplitude 0.4)(max_amplitude 0.6)(base_line(pts(xy 50 51)(xy 53 51)))(members {member}))"
    );
    let source = original.replacen("(segment ", &format!("{row} (segment (uuid {member})"), 1);
    fs::write(&pcb, &source).unwrap();
    let (s, _) = convert_project(&project).unwrap();
    let g = s.pcb.pattern(generator.parse().unwrap()).unwrap();
    assert!(g.editable());
    assert_eq!(g.lanes[0].members, [s.pcb.tracks[0].id]);
    assert!((g.lanes[0].length_mm() - 3.).abs() < 0.000001);
    let remove = Action::RemovePattern { id: g.id };
    let mut stale = s.clone();
    stale.pcb.board.patterns[0].lanes[0].baseline[0].x += 500;
    assert!(!stale.pcb.valid_patterns());
    assert!(preview(&stale, &remove).is_err());
    let mut profile = g.profile.clone();
    profile.goal = eda_model::tuning::Goal::Increment;
    profile.target_um = 20;
    let rejected = preview(
        &s,
        &Action::RevisePattern {
            id: g.id,
            profile,
            layer: None,
        },
    )
    .unwrap_err();
    assert!(
        rejected.to_string().contains("amplitude bounds"),
        "{rejected}"
    );
    let mut locked = s.clone();
    locked.pcb.board.patterns[0]
        .source
        .as_mut()
        .unwrap()
        .fields
        .insert("locked".into(), "yes".into());
    let explode = Action::ExplodePattern { id: g.id };
    assert!(preview(&locked, &explode).is_err());
    let mut engine = eda_engine::Engine::new(locked);
    engine
        .execute(
            engine.revision(),
            eda_engine::Command::SetCopperLocked {
                object_ids: g.members().collect(),
                enabled: false,
            },
        )
        .unwrap();
    assert!(preview(engine.snapshot(), &explode).is_ok());
    assert_eq!(
        engine.snapshot().pcb.board.patterns[0]
            .source
            .as_ref()
            .unwrap()
            .fields["locked"],
        "yes"
    );
    let shape = source.replace(
        "(type tuning_pattern)",
        "(type tuning_pattern)(future_shape (a 1))",
    );
    fs::write(&pcb, &shape).unwrap();
    let (unknown, report) = convert_project(&project).unwrap();
    assert!(report.notices.iter().any(|s| s.contains("future_shape")));
    assert!(preview(&unknown, &remove).is_err());
    assert!(preview(&unknown, &Action::ExplodePattern { id: g.id }).is_ok());
    for bad in [
        source.replace(&row, &format!("{row}{row}")),
        source.replace(
            &format!("(members {member})"),
            &format!("(members {member} {member})"),
        ),
        source.replace("(tuning_mode single)", "(tuning_mode diff_pair)"),
        source.replace("(layer F.Cu)(tuning_mode", "(layer B.Cu)(tuning_mode"),
        source.replacen(
            "(segment (start 57 51)",
            &format!("(segment (uuid {member})(start 57 51)"),
            1,
        ),
    ] {
        fs::write(&pcb, &bad).unwrap();
        assert!(convert_project(&project).is_err());
    }
}

#[test]
fn silk_disk_identity_is_unique_across_group_members_and_owners() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let project = copy(tmp.path());
    let pcb = project.with_extension("kicad_pcb");
    let base = fs::read_to_string(&pcb)?;
    let footprint = "304fc99a-e966-424a-aa18-8f4ed2a59e08";
    let group = eda_model::Id::new_v4();
    let add = |field: &str, member: &str| {
        format!(
            "(gr_circle(center 44 43)(end 45 43)(stroke(width 0)(type solid))(fill yes)(layer F.SilkS)({field}))(group Logo(uuid {group})(members {member}))"
        )
    };
    for field in [
        format!("uuid {footprint}"),
        format!("tstamp {}", footprint.to_uppercase()),
    ] {
        for marker in ["(footprint", "(gr_rect"] {
            fs::write(
                &pcb,
                base.replacen(marker, &format!("{}{marker}", add(&field, footprint)), 1),
            )?;
            let error = convert_project(&project)
                .err()
                .expect("ambiguous group owner");
            assert!(
                format!("{error:#}").contains("Duplicate silkscreen circle identity"),
                "{error:#}"
            );
        }
    }
    let member = "00000000-0000-0000-0000-0000abcd1234";
    let valid = base.replacen(
        "(gr_rect",
        &format!("{}(gr_rect", add("tstamp ABCD1234", member)),
        1,
    );
    fs::write(
        &pcb,
        valid.replacen(
            "(pad A smd rect",
            &format!("(pad A smd rect(uuid {member})"),
            1,
        ),
    )?;
    let error = convert_project(&project)
        .err()
        .expect("ambiguous pad owner");
    assert!(
        format!("{error:#}").contains("Duplicate silkscreen circle identity"),
        "{error:#}"
    );
    fs::write(&pcb, valid)?;
    let (s, _) = convert_project(&project)?;
    let b = &s.pcb.board;
    assert_eq!(b.placement.groups[&group].members, [b.graphics[0].id]);
    Ok(())
}

#[test]
fn empty_modern_project_inherits_limits_without_erasing_explicit_settings() -> anyhow::Result<()> {
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let file = copy(dir.path());
    fs::remove_file(file.with_extension("kicad_dru"))?;
    let pcb = file.with_extension("kicad_pcb");
    fs::write(
        &pcb,
        fs::read_to_string(&pcb)?.replace("(width 0.2)(net 1)", "(width 0.15)(net 1)"),
    )?;
    let cases = [
        (json!({}), 200),
        (json!({"net_settings":{}}), 200),
        (json!({"net_settings":{"classes":[]}}), 200),
        (
            json!({"net_settings":{"classes":[{"name":"Default","track_width":0,"clearance":0}]}}),
            200,
        ),
        (
            json!({"board":{"design_settings":{"rules":{"min_track_width":0,"min_clearance":0}}}}),
            0,
        ),
        (
            json!({"board":{"design_settings":{"rules":{"min_track_width":0.32,"min_clearance":0.23}}}}),
            320,
        ),
        (
            json!({"net_settings":{"classes":[{"name":"Local","clearance":0.27,"nets":["VCC"]}]}}),
            200,
        ),
    ];
    for (i, (project, width)) in cases.into_iter().enumerate() {
        fs::write(&file, project.to_string())?;
        let (s, r) = convert_project(&file)?;
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("KiCad 10.0.6 defaults"))
        );
        let native = dir.path().join(format!("saved{i}/Dual.cfproj"));
        save_all(&native, &s)?;
        let offline = load_project(&native)?;
        assert_eq!(offline.pcb, s.pcb);
        let p = &offline.pcb;
        assert_eq!(p.components.len(), 2);
        assert_eq!(p.tracks.len(), 2);
        assert_eq!(p.tracks[0].width, native_um(150));
        let rules = p.board.pours.imported_rules.as_ref().unwrap();
        assert_eq!(rules.min_track, native_um(width));
        assert!(p.board.routing.profile().is_none());
        assert_eq!(rules.clearance, if i == 5 { native_um(230) } else { 0 });
        assert_eq!(rules.edge, native_um(500));
        assert_eq!(rules.hole, native_um(250));
        assert_eq!(
            p.board.routing.via_ring_um,
            Some(eda_model::Microns::whole(100))
        );
        let default = p
            .board
            .routing
            .rules
            .iter()
            .find(|r| r.name == "KiCad · Default")
            .unwrap();
        assert_eq!(
            default.clearance.unwrap().native(),
            if i == 3 { 0 } else { native_um(200) }
        );
        assert_eq!(default.width.is_some(), i != 3);
        assert_eq!(
            checks::drc(&offline)
                .iter()
                .any(|f| f.rule_id == "DRC_TRACK_WIDTH"),
            width != 0
        );
        if i == 6 {
            let local = p
                .board
                .routing
                .classes
                .iter()
                .find(|c| c.name == "Local")
                .unwrap();
            assert_eq!(local.nets, [p.nets[0].id]);
        }
    }
    for invalid in [
        json!({"board":null}),
        json!({"board":{"design_settings":{"rules":[]}}}),
        json!({"board":{"design_settings":{"rules":{"min_track_width":null}}}}),
        json!({"net_settings":null}),
        json!({"net_settings":{"classes":"bad"}}),
        json!({"net_settings":{"classes":null}}),
        json!({"net_settings":{"classes":[{"name":"Default","clearance":null}]}}),
        json!({"net_settings":{"classes":[{"name":"Default"},{"name":"Default"}]}}),
    ] {
        fs::write(&file, invalid.to_string())?;
        assert!(convert_project(&file).is_err(), "{invalid}");
    }
    Ok(())
}

#[test]
fn malformed_class_priority_cannot_weaken_a_shared_net() -> anyhow::Result<()> {
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let file = copy(dir.path());
    fs::remove_file(file.with_extension("kicad_dru"))?;
    let project = json!({"net_settings":{"classes":[
        {"name":"Local","priority":1,"clearance":0.4,"nets":["VCC"]},
        {"name":"Other","priority":5,"clearance":0.25,"nets":["VCC"]}
    ]}});
    let verify = |priority: i32, expected| -> anyhow::Result<()> {
        let mut p = project.clone();
        p["net_settings"]["classes"][0]["priority"] = json!(priority);
        fs::write(&file, p.to_string())?;
        let (s, _) = convert_project(&file)?;
        let net = s.pcb.nets[0].id;
        assert_eq!(
            checks::physical::settings(&s, net, 1).copper_clearance,
            native_um(expected)
        );
        Ok(())
    };
    verify(1, 400)?;
    verify(i32::MIN, 400)?;
    verify(i32::MAX, 250)?;
    for (key, bad) in [
        ("priority", json!("bad")),
        ("priority", json!(null)),
        ("priority", json!(1.5)),
        ("priority", json!(2147483648_i64)),
        ("priority", json!(-2147483649_i64)),
        ("line_style", json!(false)),
        ("microvia_diameter", json!("bad")),
        ("microvia_drill", json!(-0.1)),
        ("diff_pair_via_gap", json!(null)),
        ("wire_width", json!("bad")),
        ("bus_width", json!(1e20)),
    ] {
        let mut p = project.clone();
        p["net_settings"]["classes"][0][key] = bad;
        fs::write(&file, p.to_string())?;
        let err = convert_project(&file)
            .err()
            .expect("invalid class accepted");
        assert!(format!("{err:#}").contains(key), "{err:#}");
    }
    for key in ["allow_microvias", "allow_blind_buried_vias"] {
        let mut p = project.clone();
        p["board"]["design_settings"]["rules"][key] = json!("false");
        fs::write(&file, p.to_string())?;
        let err = convert_project(&file)
            .err()
            .expect("invalid via flag accepted");
        assert!(format!("{err:#}").contains(key), "{err:#}");
    }
    Ok(())
}
