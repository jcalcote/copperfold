use eda_engine::{
    Command, Engine,
    checks::drc,
    testpoints::{self, Stage},
};
use eda_model::ProjectState;
use std::path::Path;

fn board() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
#[test]
fn assign_scope_and_phases_roundtrip_then_clear_independently() {
    let mut s = board();
    let all: Vec<_> = s.pcb.nets.iter().map(|n| n.id).collect();
    assert_eq!(
        testpoints::manage(&mut s, &all, Stage::Fabrication, false, true)
            .unwrap()
            .len(),
        7
    );
    assert!(
        testpoints::manage(&mut s, &all, Stage::Fabrication, false, true)
            .unwrap()
            .is_empty()
    );
    let bottom = testpoints::manage(&mut s, &all, Stage::Assembly, true, true).unwrap();
    assert!(!bottom.is_empty());
    let saved = eda_format::model_codec::encode_pcb(&s.pcb).unwrap();
    assert_eq!(eda_format::model_codec::decode_pcb(&saved).unwrap(), s.pcb);
    let unchanged = s.clone();
    assert!(
        testpoints::manage(
            &mut s,
            &[all[0], eda_model::Id::new_v4()],
            Stage::Fabrication,
            false,
            false
        )
        .is_err()
    );
    assert_eq!(unchanged, s);
    testpoints::manage(&mut s, &all[..1], Stage::Fabrication, false, false).unwrap();
    assert_eq!(
        testpoints::report(&s, Stage::Fabrication).lines().count(),
        7
    );
    assert_eq!(
        testpoints::report(&s, Stage::Assembly).lines().count(),
        bottom.len() + 1
    );
}
#[test]
fn tenting_after_assignment_locates_the_fault_and_removal_recovers() {
    let mut s = board();
    let id = s.pcb.vias[0].id;
    testpoints::set(&mut s, id, Stage::Fabrication, false, true).unwrap();
    s.pcb.vias[0].tented[0] = true;
    let hits: Vec<_> = drc(&s)
        .into_iter()
        .filter(|f| f.rule_id == "DRC_TESTPOINT_ACCESS")
        .collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].position, Some(s.pcb.vias[0].position));
    assert!(testpoints::set(&mut s, id, Stage::Assembly, false, true).is_err());
    testpoints::set(&mut s, id, Stage::Fabrication, false, false).unwrap();
    assert!(!drc(&s).iter().any(|f| f.rule_id == "DRC_TESTPOINT_ACCESS"));
}
#[test]
fn dedicated_pad_access_is_explicit_and_keeps_mask_constraints() {
    let s = board();
    let pad = testpoints::sites(&s)
        .into_iter()
        .find(|p| p.name == "TP2-1")
        .unwrap()
        .id;
    let mut e = Engine::new(s);
    let assign = Command::SetTestpoint {
        object_id: pad,
        stage: Stage::Assembly,
        bottom: false,
        assigned: true,
    };
    assert!(e.execute(e.revision(), assign.clone()).is_err());
    e.execute(
        e.revision(),
        Command::SetPadProbeAccess {
            pad_id: pad,
            enabled: true,
        },
    )
    .unwrap();
    e.execute(e.revision(), assign).unwrap();
    let state = e.snapshot();
    assert!(testpoints::report(state, Stage::Assembly).contains("TP2-1"));
    assert_eq!(
        eda_format::model_codec::decode_pcb(
            &eda_format::model_codec::encode_pcb(&state.pcb).unwrap()
        )
        .unwrap(),
        state.pcb
    );
}

fn transfer(s: &mut ProjectState) {
    use eda_engine::eco;
    let mut e = Engine::new(s.clone());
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
    *s = e.snapshot().clone();
}
#[test]
fn usage_override_counts_distinct_sites_across_faces_and_detects_prohibition() {
    use eda_engine::probe_rules as rules;
    let mut s = board();
    assert!(!drc(&s).iter().any(|f| f.rule_id == "DRC_TESTPOINT_USAGE"));
    let net = s.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    let stage = Stage::Fabrication;
    rules::set_usage(&mut s, stage, None, Some(1)).unwrap();
    rules::set_usage(&mut s, stage, Some(net), Some(2)).unwrap();
    assert!(rules::usage(&s, stage, net).is_none());
    transfer(&mut s);
    assert_eq!(rules::usage(&s, stage, net), Some(2));
    let id = testpoints::sites(&s)
        .into_iter()
        .find(|p| p.name == "J2-1")
        .unwrap()
        .id;
    for bottom in [true, false] {
        testpoints::set(&mut s, id, stage, bottom, true).unwrap();
    }
    assert!(
        drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_TESTPOINT_USAGE" && f.object_ids.contains(&net))
    );
    assert_eq!(
        testpoints::manage(&mut s, &[net], stage, false, true)
            .unwrap()
            .len(),
        1
    );
    assert!(
        testpoints::manage(&mut s, &[net], stage, true, true)
            .unwrap()
            .is_empty()
    );
    rules::set_usage(&mut s, stage, Some(net), Some(0)).unwrap();
    transfer(&mut s);
    assert!(testpoints::coverage_report(&s).contains("Illegal"));
    assert!(
        testpoints::manage(&mut s, &[net], stage, false, true)
            .unwrap()
            .is_empty()
    );
    for bottom in [false, true] {
        testpoints::manage(&mut s, &[net], stage, bottom, false).unwrap();
    }
    assert!(testpoints::coverage_report(&s).contains("Prohibited"));
    rules::set_usage(&mut s, stage, Some(net), None).unwrap();
    transfer(&mut s);
    assert_eq!(rules::usage(&s, stage, net), Some(1));
}

#[test]
fn style_restrictions_drive_manual_and_automatic_assignment_after_eco() {
    use eda_engine::probe_rules::{SearchOrder, Style, set_style};
    let mut s = board();
    let stage = Stage::Fabrication;
    let id = s.pcb.vias[0].id;
    let net = s.pcb.vias[0].net_id;
    for (style, reason) in [
        (
            Style {
                min_land: 10000000,
                ..Default::default()
            },
            "Exposed land too small",
        ),
        (
            Style {
                max_drill: 1,
                ..Default::default()
            },
            "Hole exceeds probe maximum",
        ),
        (
            Style {
                edge: 50000000,
                ..Default::default()
            },
            "Too close to board edge",
        ),
        (
            Style {
                grid: 10000003,
                ..Default::default()
            },
            "Off fixture grid",
        ),
        (
            Style {
                exclude_top: true,
                ..Default::default()
            },
            "Board face excluded",
        ),
        (
            Style {
                exclude_vias: true,
                ..Default::default()
            },
            "Site type excluded",
        ),
    ] {
        set_style(&mut s, stage, style).unwrap();
        transfer(&mut s);
        assert_eq!(
            testpoints::sites(&s)
                .into_iter()
                .find(|r| r.id == id)
                .unwrap()
                .reason[0],
            Some(reason)
        );
        assert!(testpoints::set(&mut s, id, stage, false, true).is_err());
        assert!(
            testpoints::sites(&s)
                .into_iter()
                .find(|r| r.id == id)
                .unwrap()
                .reason[2]
                .is_none()
        );
    }
    set_style(
        &mut s,
        stage,
        Style {
            search_order: SearchOrder::ViasFirst,
            ..Default::default()
        },
    )
    .unwrap();
    transfer(&mut s);
    let assigned = testpoints::manage(&mut s, &[net], stage, false, true).unwrap();
    assert_eq!(assigned.len(), 1);
    assert!(s.pcb.vias.iter().any(|v| v.id == assigned[0]));
    set_style(
        &mut s,
        stage,
        Style {
            spacing: 100000000,
            ..Default::default()
        },
    )
    .unwrap();
    transfer(&mut s);
    let all: Vec<_> = s.pcb.nets.iter().map(|n| n.id).collect();
    assert!(
        testpoints::manage(&mut s, &all, stage, false, true)
            .unwrap()
            .is_empty()
    );
    assert!(
        testpoints::sites(&s)
            .iter()
            .any(|r| r.reason[0] == Some("Probe spacing"))
    );
    let before = s.clone();
    assert!(
        set_style(
            &mut s,
            stage,
            Style {
                max_drill: -1,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert_eq!(s, before);
}

#[test]
fn displayed_csv_preserves_filtered_sites_and_coordinates_in_selected_units() {
    let mut s = board();
    let net = s.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    testpoints::manage(&mut s, &[net], Stage::Fabrication, false, true).unwrap();
    let mut rows = testpoints::report_rows(&s, Stage::Fabrication);
    assert_eq!(rows.len(), 1);
    let r = &mut rows[0];
    assert_eq!(r.site, "J2-1");
    r.net = "Rail, \"A\"".into();
    let csv = testpoints::report_csv(&[r], true);
    assert!(csv.starts_with("Net,Site,Object ID,Side,X (mil),Y (mil),Access\r\n"));
    assert!(csv.contains("\"Rail, \"\"A\"\"\",J2-1,"));
    assert!(csv.ends_with(&format!(
        ",Top,{:.6},{:.6},Exposed\r\n",
        r.position.unwrap().x as f64 / 10000.,
        r.position.unwrap().y as f64 / 10000.
    )));
    assert_eq!(testpoints::report_csv(&[], false).lines().count(), 1);
}

#[test]
fn power_io_stage_coverage_and_illegal_site_are_independent() {
    let mut s = board();
    let nets = s.pcb.nets.iter().map(|n| n.id).collect::<Vec<_>>();
    for (stage, bottom, total) in [(Stage::Fabrication, false, 7), (Stage::Assembly, true, 6)] {
        assert_eq!(
            testpoints::manage(&mut s, &nets, stage, bottom, true)
                .unwrap()
                .len(),
            total
        );
    }
    let rows = testpoints::sites(&s);
    let led = s.pcb.nets.iter().find(|n| n.name == "LED_A").unwrap().id;
    assert_eq!(
        testpoints::coverage(&rows, Stage::Fabrication)[&led].valid,
        1
    );
    assert_eq!(testpoints::coverage(&rows, Stage::Assembly)[&led].valid, 0);
    let stage = Stage::Fabrication;
    let net = s.pcb.vias[0].net_id;
    eda_engine::probe_rules::set_usage(&mut s, stage, Some(net), Some(2)).unwrap();
    transfer(&mut s);
    let via = s
        .pcb
        .vias
        .iter()
        .find(|v| v.net_id == net && !v.testpoints[0])
        .unwrap()
        .id;
    testpoints::set(&mut s, via, stage, false, true).unwrap();
    assert_eq!(
        testpoints::coverage(&testpoints::sites(&s), stage)[&net].valid,
        2
    );
    s.pcb.vias.iter_mut().find(|v| v.id == via).unwrap().tented[0] = true;
    let coverage = testpoints::coverage(&testpoints::sites(&s), stage);
    assert_eq!((coverage[&net].valid, coverage[&net].illegal), (1, 1));
    assert_eq!(coverage[&net].status(Some(2)), "Illegal");
    assert!(testpoints::report(&s, stage).contains("No exposed copper"));
}
