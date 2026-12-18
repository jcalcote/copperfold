use eda_engine::{
    Command, Engine,
    checks::{
        self,
        physical::{resolve, settings},
    },
};
use eda_model::{
    Layer,
    routing::{Build, NetClass, Policy, Profile, Rule},
    stack::{native_um, preset},
};
fn board() -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    Engine::new(eda_format::project_io::load_project(&path).unwrap())
}
#[test]
fn scopes_and_order_are_per_property_and_survive_reopen() {
    let mut e = board();
    let s = e.snapshot();
    let track = &s.pcb.tracks[0];
    let net = track.net_id;
    let layer = track.layer;
    let component = s
        .pcb
        .pads
        .iter()
        .find(|p| p.net_id == Some(net))
        .unwrap()
        .component_id;
    let mut p = Policy {
        classes: vec![NetClass {
            name: "Power".into(),
            nets: vec![net],
        }],
        rules: vec![
            Rule {
                name: "Local".into(),
                class: Some("Power".into()),
                net: Some(net),
                component: Some(component),
                layer: Some(layer),
                width: Some([1200, 1300, 1400].map(Some)),
                ..Rule::default()
            },
            Rule {
                name: "General".into(),
                width: Some([100, 200, 300].map(Some)),
                clearance: Some(1100),
                ..Rule::default()
            },
        ],
        ..Policy::default()
    };
    let rev = e.revision();
    let set = |p: &Policy| Command::SetRoutingPolicy { policy: p.clone() };
    e.execute(rev, set(&p)).unwrap();
    assert!(e.execute(rev, set(&p)).is_err());
    let s = e.snapshot();
    let r = resolve(s, net, layer.bit(), &checks::constraints(s));
    assert_eq!((r.width, r.clearance), (Some(0), Some(1)));
    assert_eq!(r.settings.preferred_track_width, Some(native_um(1300)));
    assert_eq!(
        settings(s, net, 3 ^ layer.bit()).preferred_track_width,
        Some(native_um(200))
    );
    let findings = checks::drc(s);
    assert!(
        findings
            .iter()
            .any(|f| f.rule_id == "DRC_TRACK_WIDTH" && f.explanation.ends_with("Rule #1 · Local"))
    );
    assert!(
        findings
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE" && f.explanation.ends_with("Rule #2 · General"))
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, s).unwrap();
    assert_eq!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .pcb
            .board
            .routing,
        p
    );
    p.rules.swap(0, 1);
    e.execute(e.revision(), set(&p)).unwrap();
    assert_eq!(
        settings(e.snapshot(), net, layer.bit()).preferred_track_width,
        Some(native_um(200))
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(
        settings(e.snapshot(), net, layer.bit()).preferred_track_width,
        Some(native_um(1300))
    );
    let before = e.revision();
    p.rules[0].width = Some([300, 100, 200].map(Some));
    assert!(e.execute(before, set(&p)).is_err());
    p.rules[0].width = None;
    p.classes[0].nets.push(net);
    assert!(e.execute(before, set(&p)).is_err());
    p.classes.clear();
    assert!(e.execute(before, set(&p)).is_err());
    assert_eq!(before, e.revision());
}
#[test]
fn profile_rejects_blind() {
    let mut e = board();
    e.execute(e.revision(), Command::SetStack { stack: preset(4) })
        .unwrap();
    let mut s = e.snapshot().clone();
    s.pcb.vias[0].layer_mask = s.pcb.board.span(Layer::TopCopper, Layer::Inner(1)).unwrap();
    let via = s.pcb.vias[0].id;
    let mut e = Engine::new(s);
    let mut p = Policy {
        active: Some("Basic".into()),
        profiles: vec![Profile {
            name: "Basic".into(),
            width: 820,
            clearance: 150,
            drill: 390,
            ring: 290,
            build: Build::ThroughOnly,
        }],
        ..Default::default()
    };
    for (build, blocked) in [
        (Build::ThroughOnly, true),
        (Build::Standard, true),
        (Build::Reversed, false),
        (Build::Review, false),
    ] {
        p.profiles[0].build = build;
        e.execute(
            e.revision(),
            Command::SetRoutingPolicy { policy: p.clone() },
        )
        .unwrap();
        let findings = checks::drc(e.snapshot());
        assert_eq!(
            findings.iter().any(|f| f.rule_id == "DRC_FABRICATION_SPAN"
                && f.object_ids.contains(&via)
                && f.explanation.ends_with("Profile · Basic")),
            blocked
        );
        assert!(findings.iter().any(|f| f.rule_id == "DRC_TRACK_WIDTH"
            && f.required == Some(native_um(820))
            && f.explanation.ends_with("Profile · Basic")));
    }
}

#[test]
fn excluded_nets_inherit_the_next_matching_rule_across_reopen() {
    let mut e = board();
    let pcb = &e.snapshot().pcb;
    let a = pcb.nets[0].id;
    let b = pcb.nets[1].id;
    let mut policy = Policy {
        rules: vec![
            Rule {
                name: "Exceptions".into(),
                exclude_nets: vec![a],
                width: Some([Some(333), None, None]),
                clearance: Some(444),
                ..Default::default()
            },
            Rule {
                name: "Default".into(),
                width: Some([Some(222), Some(500), None]),
                clearance: Some(300),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let set = |policy: &Policy| Command::SetRoutingPolicy {
        policy: policy.clone(),
    };
    e.execute(e.revision(), set(&policy)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let s = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(settings(&s, a, 1).default_track_width, native_um(222));
    assert_eq!(settings(&s, b, 1).default_track_width, native_um(333));
    assert_eq!(
        settings(&s, b, 1).preferred_track_width,
        Some(native_um(500))
    );
    assert_eq!(settings(&s, a, 1).copper_clearance, native_um(300));
    assert_eq!(
        checks::physical::gap(&s.pcb, Some(a), Some(b), 1, 0).0,
        native_um(444)
    );
    policy.rules[0].net = Some(a);
    assert!(e.execute(e.revision(), set(&policy)).is_err());
    policy.rules[0].net = None;
    policy.rules[0].exclude_nets.push(a);
    assert!(e.execute(e.revision(), set(&policy)).is_err());
}

#[test]
fn waivers_require_a_live_unique_result_and_never_hide_raw_evidence() {
    use eda_engine::reporting::{finding_key, waivers};
    let mut s = board().snapshot().clone();
    s.pcb.tracks[0].width = native_um(100);
    let raw = checks::drc(&s);
    let f = raw.iter().find(|f| f.rule_id == "DRC_TRACK_WIDTH").unwrap();
    let key = finding_key(f);
    let mut e = Engine::new(s);
    let edit = |enabled, reason: &str| Command::SetDrcWaiver {
        enabled,
        key: key.clone(),
        reason: reason.into(),
    };
    let rev = e.revision();
    assert!(e.execute(rev, edit(true, " ")).is_err());
    let reason = "Reviewed \"thin\" stub · test";
    e.execute(rev, edit(true, reason)).unwrap();
    assert!(e.execute(rev, edit(false, "")).is_err());
    assert_eq!(checks::drc(e.snapshot()), raw);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("waiver.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(waivers(&s.manifest)[&key], reason);
    assert!(checks::drc(&s).iter().any(|f| finding_key(f) == key));
    s.pcb.tracks[0].width += 1;
    assert!(!checks::drc(&s).iter().any(|f| finding_key(f) == key));
    let mut e = Engine::new(s);
    assert!(e.execute(e.revision(), edit(true, reason)).is_err());
    let change = e.execute(e.revision(), edit(false, "")).unwrap();
    assert!(waivers(&e.snapshot().manifest).is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: change.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(waivers(&e.snapshot().manifest)[&key], reason);
}
