use eda_engine::{Engine, checks, eco};
use eda_format::project_io::load_project;
use eda_model::{Constraint, Id};
use std::path::Path;

#[test]
fn preview_resolves_the_original_power_io_silk_collisions() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut original = load_project(&fixtures.join("power_io_routed/power_io.edaproj")).unwrap();
    original.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        scope_kind: "project".into(),
        scope_id: original.manifest.id,
        rule_id: "DRC_SILK_MASK".into(),
        value: "0.05".into(),
        unit: "mm".into(),
    });
    assert_eq!(
        checks::drc(&original)
            .iter()
            .filter(|f| f.rule_id == "DRC_SILK_MASK")
            .count(),
        12
    );

    let engine =
        Engine::new(load_project(&fixtures.join("power_io_preview/power_io.edaproj")).unwrap());
    let state = engine.snapshot();
    assert_eq!(state.pcb.components.len(), 17);
    assert_eq!(state.pcb.vias.len(), 6);
    assert!(state.pcb.vias.iter().all(|via| via.tented == [true; 2]));
    assert!(
        state
            .pcb
            .applied_constraints
            .iter()
            .any(|c| c.rule_id == "DRC_SILK_MASK" && c.value == "0.15" && c.unit == "mm")
    );
    assert!(checks::erc(state).is_empty());
    assert!(checks::drc(state).is_empty());
    assert!(eco::propose(state, engine.revision()).rows.is_empty());
}
