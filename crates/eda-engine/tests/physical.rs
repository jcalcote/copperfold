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
                width: Some([1200, 1300, 1400].map(|x| Some(eda_model::Microns::whole(x)))),
                ..Rule::default()
            },
            Rule {
                name: "General".into(),
                width: Some([100, 200, 300].map(|x| Some(eda_model::Microns::whole(x)))),
                clearance: Some(eda_model::Microns::whole(1100)),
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
    p.rules[0].width = Some([300, 100, 200].map(|x| Some(eda_model::Microns::whole(x))));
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
            mechanical_drill_only: false,
            name: "Basic".into(),
            width: eda_model::Microns::whole(820),
            clearance: eda_model::Microns::whole(150),
            drill: eda_model::Microns::whole(390),
            ring: eda_model::Microns::whole(290),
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
                width: Some([Some(eda_model::Microns::whole(333)), None, None]),
                clearance: Some(eda_model::Microns::whole(444)),
                ..Default::default()
            },
            Rule {
                name: "Default".into(),
                width: Some([
                    Some(eda_model::Microns::whole(222)),
                    Some(eda_model::Microns::whole(500)),
                    None,
                ]),
                clearance: Some(eda_model::Microns::whole(300)),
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
    use eda_engine::reporting::{WaiverReview, finding_key, waiver_metadata, waivers};
    let mut s = board().snapshot().clone();
    s.pcb.tracks[0].width = native_um(100);
    let raw = checks::drc(&s);
    let f = raw.iter().find(|f| f.rule_id == "DRC_TRACK_WIDTH").unwrap();
    let key = finding_key(f);
    let mut e = Engine::new(s);
    let edit = |enabled, reason: &str| Command::SetDrcWaiver {
        author: if enabled {
            " Local \"Reviewer\" ".into()
        } else {
            String::new()
        },
        enabled,
        key: key.clone(),
        reason: reason.into(),
    };
    let rev = e.revision();
    for bad in [" ", "x\n", "x\u{2028}y", &"ü".repeat(257)] {
        assert!(e.execute(rev, edit(true, bad)).is_err());
    }
    assert!(waiver_metadata(&e.snapshot().manifest).is_empty());
    let reason = "Reviewed \"thin\" stub · test";
    e.execute(rev, edit(true, reason)).unwrap();
    assert!(e.execute(rev, edit(false, "")).is_err());
    assert_eq!(checks::drc(e.snapshot()), raw);
    let metadata = waiver_metadata(&e.snapshot().manifest);
    assert_eq!(metadata[&key].author, r#"Local "Reviewer""#);
    assert!(e.execute(e.revision(), edit(false, "invalid")).is_err());
    assert_eq!(
        WaiverReview::new(&e.snapshot().manifest, &raw).applied[&key],
        reason
    );
    let dup = WaiverReview::new(&e.snapshot().manifest, &[f.clone(), f.clone()]);
    assert!(dup.applied.is_empty() && dup.ambiguous.contains(&key));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("waiver.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(waivers(&s.manifest)[&key], reason);
    assert_eq!(waiver_metadata(&s.manifest), metadata);
    let mut old = s.manifest.clone();
    old.extensions.remove("extension.drc_waiver_metadata");
    assert!(waiver_metadata(&old).is_empty());
    assert_eq!(WaiverReview::new(&old, &raw).applied[&key], reason);
    assert!(checks::drc(&s).iter().any(|f| finding_key(f) == key));
    s.pcb.tracks[0].width += 1;
    assert!(!checks::drc(&s).iter().any(|f| finding_key(f) == key));
    let mut e = Engine::new(s);
    assert!(e.execute(e.revision(), edit(true, reason)).is_err());
    let change = e.execute(e.revision(), edit(false, "")).unwrap();
    assert!(waivers(&e.snapshot().manifest).is_empty());
    assert!(
        !e.snapshot()
            .manifest
            .extensions
            .contains_key("extension.drc_waiver_metadata")
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: change.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(waivers(&e.snapshot().manifest)[&key], reason);
    assert_eq!(waiver_metadata(&e.snapshot().manifest), metadata);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: change.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert!(waiver_metadata(&e.snapshot().manifest).is_empty());
    assert!(waivers(&e.snapshot().manifest).is_empty());
}

#[test]
fn waiver_digest_tracks_evidence_but_not_object_order() {
    use eda_engine::reporting::finding_key;
    let mut s = board().snapshot().clone();
    s.pcb.tracks[0].width = native_um(100);
    let mut f = checks::drc(&s)
        .into_iter()
        .find(|f| f.rule_id == "DRC_TRACK_WIDTH")
        .unwrap();
    f.object_ids.push(s.pcb.id);
    let k = finding_key(&f);
    f.object_ids.reverse();
    assert_eq!(k, finding_key(&f));
    for field in 0..8 {
        let mut other = f.clone();
        match field {
            0 => other.document_id = eda_model::Id::new_v4(),
            1 => other.object_ids[0] = eda_model::Id::new_v4(),
            2 => other.position = Some(eda_model::Point::new(123, 456)),
            3 => other.required = None,
            4 => other.measured = None,
            5 => other.severity = eda_model::Severity::Fatal,
            6 => other.rule_id.push('x'),
            _ => other.explanation.push('x'),
        }
        assert_ne!(k, finding_key(&other), "{field}");
    }
}

#[test]
fn source_range_requires_review_and_drives_routing_after_reopen() {
    let mut e = board();
    let net = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "IO_IN")
        .unwrap()
        .id;
    let set = |rule: &str, v: &str| Command::SetConstraint {
        scope_kind: "net".into(),
        scope_id: net,
        rule_id: rule.into(),
        value: v.into(),
        unit: eda_model::Unit::Millimeter,
    };
    let before = settings(e.snapshot(), net, 1);
    e.execute(e.revision(), set("TRACK_WIDTH_PREFERRED", "0.35"))
        .unwrap();
    assert!(
        e.execute(e.revision(), set("DRC_TRACK_WIDTH_MAX", "0.34"))
            .is_err()
    );
    e.execute(e.revision(), set("DRC_TRACK_WIDTH_MAX", "0.45"))
        .unwrap();
    assert_eq!(before, settings(e.snapshot(), net, 1));
    let apply = |e: &mut Engine| {
        let proposal = eda_engine::eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    };
    apply(&mut e);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("net.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let s = eda_format::project_io::load_project(&path).unwrap();
    let limits = settings(&s, net, 1);
    assert_eq!(eda_engine::planning::route_width(&limits), native_um(350));
    assert_eq!(limits.maximum_track_width, Some(native_um(450)));
    assert!(
        eda_engine::reporting::unavailable(&s, &checks::constraints(&s), "DRC_TRACK_WIDTH_MAX")
            .is_none()
    );
    let constraint_id = s
        .manifest
        .constraints
        .iter()
        .find(|c| c.scope_id == net && c.rule_id == "DRC_TRACK_WIDTH_MAX")
        .unwrap()
        .id;
    e.execute(e.revision(), Command::RemoveConstraint { constraint_id })
        .unwrap();
    assert_eq!(settings(e.snapshot(), net, 1), limits);
    apply(&mut e);
    assert_eq!(
        settings(e.snapshot(), net, 1).maximum_track_width,
        before.maximum_track_width
    );
}

#[test]
fn tightening_preferred_width_requires_relaxing_the_old_maximum() {
    let mut e = board();
    let net = e.snapshot().pcb.nets[0].id;
    let edit = |e: &mut Engine, rule: &str, value: &str| {
        e.execute(
            e.revision(),
            Command::SetConstraint {
                scope_kind: "net".into(),
                scope_id: net,
                rule_id: rule.into(),
                value: value.into(),
                unit: eda_model::Unit::Millimeter,
            },
        )
        .unwrap();
    };
    edit(&mut e, "DRC_TRACK_WIDTH_MAX", "0.5");
    let proposal = eda_engine::eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    edit(&mut e, "DRC_TRACK_WIDTH_MAX", "0.9");
    edit(&mut e, "TRACK_WIDTH_PREFERRED", "0.8");
    let proposal = eda_engine::eco::propose(e.snapshot(), e.revision());
    let row=proposal.rows.iter().find(|r|matches!(&r.operation,eda_engine::eco::EcoOperation::UpsertConstraint{constraint} if constraint.rule_id=="TRACK_WIDTH_PREFERRED")).unwrap();
    let checks = eda_engine::eco::validate_rows(&proposal, &[row.id]);
    assert!(!checks.iter().find(|r| r.row_id == row.id).unwrap().valid);
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    assert_eq!(
        settings(e.snapshot(), net, 1).preferred_track_width,
        Some(native_um(800))
    );
}

#[test]
fn project_and_net_limits_validate_together_on_edit_removal_and_partial_transfer() {
    use eda_engine::{eco, requirements::WIDTH};
    for mode in [None, Some(false), Some(true)] {
        let mut s = board().snapshot().clone();
        s.manifest.extensions.remove("extension.constraint_flow");
        if let Some(mode) = mode {
            s.manifest.set_workflow(mode)
        }
        let net = s.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
        let project = s.manifest.id;
        let mut e = Engine::new(s);
        let set = |id, key: usize, value: &str| Command::SetConstraint {
            scope_kind: if id == project { "project" } else { "net" }.into(),
            scope_id: id,
            rule_id: WIDTH[key].into(),
            value: value.into(),
            unit: eda_model::Unit::Millimeter,
        };
        e.execute(e.revision(), set(project, 2, "0.55")).unwrap();
        assert!(e.execute(e.revision(), set(net, 0, "0.60")).is_err());
        e.execute(e.revision(), set(net, 2, "0.70")).unwrap();
        e.execute(e.revision(), set(net, 0, "0.60")).unwrap();
        let rev = e.revision();
        assert!(e.execute(rev, set(project, 1, "0.54")).is_err());
        let constraint_id = e
            .snapshot()
            .manifest
            .constraints
            .iter()
            .find(|r| r.scope_id == net && r.rule_id == WIDTH[2])
            .unwrap()
            .id;
        assert!(
            e.execute(rev, Command::RemoveConstraint { constraint_id })
                .is_err()
        );
        let proposal = eco::propose(e.snapshot(), rev);
        let subset: Vec<_>=proposal.rows.iter().filter(|r|!matches!(&r.operation,eco::EcoOperation::UpsertConstraint{constraint} if constraint.scope_id == net && constraint.rule_id == WIDTH[2])).map(|r|r.id).collect();
        let before = e.snapshot().clone();
        let mut trial = before.clone();
        assert_eq!(subset.len(), 2);
        assert!(
            eco::execute(&mut trial, &proposal, &subset)
                .executed
                .is_empty()
        );
        assert_eq!(trial, before);
        assert!(
            e.execute(
                rev,
                Command::ApplyEco {
                    proposal: proposal.clone(),
                    enabled_row_ids: subset
                }
            )
            .is_err()
        );
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot(), &before);
        let enabled_row_ids = proposal.rows.iter().rev().map(|r| r.id).collect();
        e.execute(
            rev,
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
        e.execute(e.revision(), set(project, 2, "0.75")).unwrap();
        e.execute(e.revision(), Command::RemoveConstraint { constraint_id })
            .unwrap();
        assert!(e.execute(e.revision(), set(project, 2, "0.55")).is_err());
    }
}

fn scoped_power() -> Policy {
    Policy {
        rules: vec![
            Rule {
                name: "Connector".into(),
                layer: Some(Layer::TopCopper),
                width: Some([None, Some(eda_model::Microns::whole(250)), None]),
                ..Default::default()
            },
            Rule {
                name: "Power Class".into(),
                width: Some([150, 292, 500].map(|x| Some(eda_model::Microns::whole(x)))),
                diameter: Some([500, 650, 900].map(|x| Some(eda_model::Microns::whole(x)))),
                drill: Some([200, 300, 400].map(|x| Some(eda_model::Microns::whole(x)))),
                clearance: Some(eda_model::Microns::whole(250)),
                ..Default::default()
            },
        ],
        profiles: vec![Profile {
            name: "Fab".into(),
            width: eda_model::Microns::whole(300),
            drill: eda_model::Microns::whole(350),
            ring: eda_model::Microns::whole(100),
            clearance: eda_model::Microns::whole(150),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn legacy_admission_checks_composition_before_floors_and_keeps_repairable_preferences() {
    let mut e = board();
    let set = |policy: &Policy| Command::SetRoutingPolicy {
        policy: policy.clone(),
    };
    let net = e.snapshot().pcb.nets[0].id;
    let rev = e.revision();
    let mut p = scoped_power();
    p.active = Some("Fab".into());
    for pref in [75, 750] {
        p.rules[0].width = Some([None, Some(eda_model::Microns::whole(pref)), None]);
        let reason = e.execute(rev, set(&p)).unwrap_err().to_string();
        assert!(
            reason.contains("Connector") && reason.contains("Power Class"),
            "{reason}"
        );
        assert_eq!(e.revision(), rev);
    }
    p.rules[0].disabled = true;
    e.execute(rev, set(&p)).unwrap();
    p.rules[0].disabled = false;
    p.rules[0].width = Some([None, Some(eda_model::Microns::whole(250)), None]);
    let rev = e.revision();
    for (width, drill, ring) in [(550, 350, 100), (300, 450, 100), (300, 300, 350)] {
        let mut bad = p.clone();
        let f = &mut bad.profiles[0];
        (f.width, f.drill, f.ring) = (
            eda_model::Microns::whole(width),
            eda_model::Microns::whole(drill),
            eda_model::Microns::whole(ring),
        );
        assert!(e.execute(rev, set(&bad)).is_err());
        assert_eq!(e.revision(), rev);
    }
    for (drill, ring, land) in [(350, 100, 650), (400, 250, 900)] {
        p.profiles[0].drill = eda_model::Microns::whole(drill);
        p.profiles[0].ring = eda_model::Microns::whole(ring);
        e.execute(e.revision(), set(&p)).unwrap();
        let r = settings(e.snapshot(), net, 1);
        assert_eq!(r.preferred_track_width, Some(native_um(300)));
        assert_eq!(r.via_drill[1], Some(native_um(drill)));
        assert_eq!(r.via_diameter[1], Some(native_um(land)));
        assert_eq!(
            checks::via::size(&r, native_um(300), checks::via::SizeMode::Preferred).unwrap(),
            (native_um(land), native_um(drill))
        );
        assert_eq!(e.snapshot().pcb.board.routing, p);
    }
    p.active = None;
    e.execute(e.revision(), set(&p)).unwrap();
    assert_eq!(
        settings(e.snapshot(), net, 1).preferred_track_width,
        Some(native_um(250))
    );
    assert_eq!(
        settings(e.snapshot(), net, 2).preferred_track_width,
        Some(114961)
    );
    let mut old = e.snapshot().clone();
    old.pcb.board.routing.rules[0].width = Some([None, Some(eda_model::Microns::whole(75)), None]);
    assert!(
        checks::drc(&old)
            .iter()
            .any(|f| f.explanation.contains("Repair PCB rules"))
    );
    let mut repair = Engine::new(old);
    repair.execute(repair.revision(), set(&p)).unwrap();
}

#[test]
fn through_span_composes_opposite_foils_but_track_width_is_per_foil() {
    let mut e = board();
    let mut p = scoped_power();
    p.rules[1].layer = Some(Layer::BottomCopper);
    p.rules[0].width = Some([100, 200, 300].map(|x| Some(eda_model::Microns::whole(x))));
    p.rules[0].drill = Some([None, Some(eda_model::Microns::whole(450)), None]);
    let rev = e.revision();
    let set = |policy: &Policy| Command::SetRoutingPolicy {
        policy: policy.clone(),
    };
    assert!(e.execute(rev, set(&p)).is_err());
    p.rules[0].drill = None;
    e.execute(rev, set(&p)).unwrap();
    let s = e.snapshot();
    let b = &s.pcb.board;
    for (a, z) in [
        (Layer::TopCopper, Layer::BottomCopper),
        (Layer::BottomCopper, Layer::TopCopper),
    ] {
        let r = checks::physical::via_settings(s, s.pcb.nets[0].id, b.transition(a, z));
        assert_eq!(r.via_diameter[1], Some(native_um(650)));
    }
}

#[test]
fn scoped_gap_reverses_sides_and_ignores_disjoint_foils() {
    let mut s = board().snapshot().clone();
    let net = s.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    s.pcb.board.routing.rules.push(Rule {
        name: "Power Class".into(),
        net: Some(net),
        clearance: Some(eda_model::Microns::whole(250)),
        ..Default::default()
    });
    let f = checks::drc(&s)
        .into_iter()
        .find(|f| f.rule_id == "DRC_CLEARANCE" && f.explanation.contains("Power Class"))
        .unwrap();
    let (a, b) = (f.object_ids[0], f.object_ids[1]);
    let ab = checks::physical::pair_limits(&s, a, b);
    let ba = checks::physical::pair_limits(&s, b, a);
    assert_eq!(Some(ab[0].gap), f.measured);
    assert_eq!(ab[0].required, native_um(250));
    assert_eq!(ab[0].gap, ba[0].gap);
    assert_ne!(ab[0].owner, ba[0].owner);
    let tracks = &s.pcb.tracks;
    let other = tracks.iter().find(|t| t.layer != tracks[0].layer).unwrap();
    assert!(checks::physical::pair_limits(&s, tracks[0].id, other.id).is_empty());
}

#[test]
fn imported_profile_separates_mechanical_and_laser_minima_on_the_same_span() {
    let old: Profile = serde_json::from_str(
        r#"{"name":"Legacy","width":100,"clearance":100,"drill":200,"ring":100,"build":"review"}"#,
    )
    .unwrap();
    assert!(!old.mechanical_drill_only);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    let temp = tempfile::tempdir().unwrap();
    for entry in std::fs::read_dir(root).unwrap() {
        let f = entry.unwrap();
        std::fs::copy(f.path(), temp.path().join(f.file_name())).unwrap();
    }
    let project = temp.path().join("Dual.kicad_pro");
    let pcb = project.with_extension("kicad_pcb");
    let input = std::fs::read_to_string(&pcb).unwrap().replace(
        "(via blind",
        "(via micro (at 59 51)(size 0.4)(drill 0.15)(layers F.Cu In1.Cu)(net 1))\n(via blind",
    );
    std::fs::write(pcb, input).unwrap();
    let source = std::fs::read_to_string(&project).unwrap().replace(
        "\"min_track_width\"",
        "\"min_microvia_diameter\":0.35,\"min_microvia_drill\":0.1,\"min_track_width\"",
    );
    std::fs::write(&project, source).unwrap();
    let (s, _) = eda_engine::kicad_project::convert_project(&project).unwrap();
    let path = temp.path().join("native/Dual.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    assert!(s.pcb.board.routing.profile().unwrap().mechanical_drill_only);
    let violations = |s: &eda_model::ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| {
                matches!(
                    f.rule_id.as_str(),
                    "DRC_MIN_HOLE_SIZE" | "DRC_ROUTING_VIA_STYLE"
                )
            })
            .collect::<Vec<_>>()
    };
    assert!(violations(&s).is_empty(), "{:?}", violations(&s));
    for (i, d, h) in [(0, 340, 150), (0, 400, 90), (1, 490, 300), (1, 700, 190)] {
        s.pcb.vias.clone_from(
            &eda_format::project_io::load_project(&path)
                .unwrap()
                .pcb
                .vias,
        );
        s.pcb.vias[i].diameter = native_um(d);
        s.pcb.vias[i].drill = native_um(h);
        assert!(
            violations(&s)
                .iter()
                .any(|f| f.object_ids.contains(&s.pcb.vias[i].id))
        );
    }
}

#[test]
fn profile_floor_blocks_free_copper_and_inner_arcs_without_partial_edits() {
    use eda_model::{
        Point,
        primitive::{Face, Kind, Primitive},
    };
    let mut e = board();
    e.execute(e.revision(), Command::SetStack { stack: preset(4) })
        .unwrap();
    let mut policy = scoped_power();
    policy.active = Some("Fab".into());
    e.execute(e.revision(), Command::SetRoutingPolicy { policy })
        .unwrap();
    let before = e.snapshot().clone();
    let rev = e.revision();
    let c = Point::new(500000, 500000);
    let a = Point::new(1500000, 500000);
    let b = Point::new(500000, 1500000);
    for (face, kind, points) in [
        (Face::Top, Kind::Line, vec![c, a]),
        (Face::Inner(1), Kind::Arc, vec![c, a, a, b]),
    ] {
        let item = Primitive {
            face,
            kind,
            points,
            width: native_um(250),
            ..Default::default()
        };
        let err = e
            .execute(
                rev,
                Command::EditPrimitive {
                    object_id: None,
                    item: Some(item),
                },
            )
            .unwrap_err();
        assert!(err.to_string().contains("width"), "{err}");
        assert_eq!(e.snapshot(), &before);
    }
}

#[test]
fn no_net_composition_and_joined_lines_obey_the_same_policy() {
    use eda_model::{
        Point,
        primitive::{Kind, Primitive},
    };
    let mut e = board();
    let mut p = scoped_power();
    p.rules[0].exclude_nets = e.snapshot().pcb.nets.iter().map(|n| n.id).collect();
    p.rules[0].width = Some([None, Some(eda_model::Microns::whole(75)), None]);
    let set = |p: &Policy| Command::SetRoutingPolicy { policy: p.clone() };
    e.execute(e.revision(), set(&p)).unwrap();
    let line = |a, b| Primitive {
        kind: Kind::Line,
        points: vec![a, b],
        width: native_um(300),
        ..Default::default()
    };
    let (a, b, c) = (
        Point::new(500000, 500000),
        Point::new(1500000, 500000),
        Point::new(1500000, 1500000),
    );
    let draw = || Command::DrawStroke {
        items: vec![line(a, b), line(b, c)],
        previous: None,
    };
    let rev = e.revision();
    let err = e.execute(rev, draw()).unwrap_err().to_string();
    for term in ["No Net", "Connector", "Power Class", "0.075 mm"] {
        assert!(err.contains(term), "{err}");
    }
    assert!(!err.contains("Some("));
    assert_eq!(e.revision(), rev);
    p.rules[0].disabled = true;
    p.active = Some("Fab".into());
    e.execute(e.revision(), set(&p)).unwrap();
    e.execute(e.revision(), draw()).unwrap();
    p.rules[0].disabled = false;
    assert!(
        e.execute(e.revision(), set(&p))
            .unwrap_err()
            .to_string()
            .contains("No Net")
    );
    let s = e.snapshot();
    let lines = &s.pcb.board.primitives;
    let pair = checks::physical::pair_limits(s, lines[0].id, lines[1].id);
    assert_eq!(pair[0].required, 0);
    assert!(pair[0].owner.contains("Joined"));
    assert!(!checks::drc(s).iter().any(|f| f.rule_id == "DRC_CLEARANCE"
        && f.object_ids.contains(&lines[0].id)
        && f.object_ids.contains(&lines[1].id)));
}

#[test]
fn free_copper_checks_profile_spacing_and_holes_and_reports_later_via_floor() {
    use eda_model::{
        Point,
        primitive::{Face, Kind, Primitive},
    };
    let mut e = board();
    let mut p = scoped_power();
    p.rules.clear();
    p.active = Some("Fab".into());
    p.profiles[0].drill = eda_model::Microns::whole(200);
    let set = |p: &Policy| Command::SetRoutingPolicy { policy: p.clone() };
    let add = |item| Command::EditPrimitive {
        object_id: None,
        item: Some(item),
    };
    e.execute(e.revision(), set(&p)).unwrap();
    let before = e.snapshot().clone();
    let t = &before.pcb.tracks[0];
    let at = Point::new(500000, 500000);
    let pad = Primitive {
        kind: Kind::Pad,
        face: Face::Multi,
        width: native_um(600),
        height: native_um(600),
        drill: native_um(100),
        points: vec![at],
        ..Default::default()
    };
    let line = Primitive {
        kind: Kind::Line,
        points: t.vertices[..2].to_vec(),
        width: native_um(300),
        face: if t.layer.bit() == 1 {
            Face::Top
        } else {
            Face::Bottom
        },
        ..Default::default()
    };
    for item in [
        line,
        pad.clone(),
        Primitive {
            drill: native_um(450),
            ..pad.clone()
        },
    ] {
        assert!(e.execute(e.revision(), add(item)).is_err());
        assert_eq!(e.snapshot(), &before);
    }
    let via = Primitive {
        kind: Kind::Via,
        drill: native_um(250),
        height: 0,
        ..pad
    };
    e.execute(e.revision(), add(via)).unwrap();
    let id = e.snapshot().pcb.board.primitives.last().unwrap().id;
    p.rules.push(Rule {
        name: "All".into(),
        drill: Some([Some(eda_model::Microns::whole(300)), None, None]),
        ..Default::default()
    });
    e.execute(e.revision(), set(&p)).unwrap();
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_ROUTING_VIA_STYLE"
                && f.object_ids.contains(&id)
                && f.required == Some(native_um(300))
                && f.explanation.ends_with("Rule #1 · All"))
    );
}

#[test]
fn drc_checks_inner_via_lands_and_identifies_a_via_only_policy_conflict() {
    let mut e = board();
    let mut stack = preset(4);
    stack[0].via_types.push(eda_model::stack::ViaType {
        end: Layer::BottomCopper,
        micro: false,
        lands_um: vec![(Layer::Inner(1), 550)],
    });
    e.execute(e.revision(), Command::SetStack { stack })
        .unwrap();
    let mut p = scoped_power();
    p.rules[1].diameter = Some([600, 650, 900].map(|x| Some(eda_model::Microns::whole(x))));
    e.execute(e.revision(), Command::SetRoutingPolicy { policy: p })
        .unwrap();
    let mut s = e.snapshot().clone();
    let id = s.pcb.vias[0].id;
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_ROUTING_VIA_STYLE"
                && f.object_ids.contains(&id)
                && f.measured == Some(native_um(550))
                && f.required == Some(native_um(600)))
    );
    s.pcb.board.routing.active = Some("Fab".into());
    s.pcb.board.routing.profiles[0].drill = eda_model::Microns::whole(450);
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_ROUTING_VIA_STYLE"
                && f.explanation.contains("Repair PCB rules")
                && f.explanation.contains("0.45 mm"))
    );
}

#[test]
fn local_layer_minimum_raises_only_an_inherited_target() {
    let mut e = board();
    let s = e.snapshot();
    let [net, other] = [0, 1].map(|i| s.pcb.nets[i].id);
    let mut p = scoped_power();
    p.classes.push(NetClass {
        name: "Power".into(),
        nets: vec![net, other],
    });
    p.rules[1].class = Some("Power".into());
    p.rules[0].net = Some(net);
    p.rules[0].width = Some([Some(eda_model::Microns::whole(360)), None, None]);
    let set = |p: &Policy| Command::SetRoutingPolicy { policy: p.clone() };
    e.execute(e.revision(), set(&p)).unwrap();
    let s = e.snapshot();
    let r = resolve(s, net, 1, &checks::constraints(s));
    assert_eq!(r.sources[0], [Some(0), Some(1), Some(1)]);
    assert_eq!(
        eda_engine::planning::route_width(&r.settings),
        native_um(360)
    );
    assert_eq!(s.pcb.board.routing, p);
    for (n, l) in [(other, 1), (net, 2)] {
        assert_eq!(
            settings(s, n, l).preferred_track_width,
            Some(native_um(292))
        );
    }
    let rev = e.revision();
    for cells in [[Some(550), None, None], [Some(360), Some(292), None]] {
        let mut bad = p.clone();
        bad.rules[0].width = Some(cells.map(|c| c.map(eda_model::Microns::whole)));
        assert!(e.execute(rev, set(&bad)).is_err());
        assert_eq!(e.revision(), rev);
    }
    p.rules[1].width = Some([150, 380, 500].map(|x| Some(eda_model::Microns::whole(x))));
    e.execute(rev, set(&p)).unwrap();
    assert_eq!(
        settings(e.snapshot(), net, 1).preferred_track_width,
        Some(native_um(380))
    );
    p.rules[0].disabled = true;
    e.execute(e.revision(), set(&p)).unwrap();
    assert_eq!(
        settings(e.snapshot(), net, 1).default_track_width,
        native_um(150)
    );
}
