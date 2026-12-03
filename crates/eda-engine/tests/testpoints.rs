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
