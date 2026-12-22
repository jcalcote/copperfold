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
    assert_eq!(state.manifest.id, original.manifest.id);
    for part in &state.pcb.components {
        let old = original
            .pcb
            .components
            .iter()
            .find(|p| p.id == part.id)
            .unwrap();
        assert_eq!(part.position, old.position);
        assert_ne!(
            part.legend.as_ref().unwrap().offset,
            old.legend
                .as_ref()
                .map_or(eda_model::Point::default(), |l| l.offset)
        );
    }
    let mm = |n| eda_model::units::parse_length(n, eda_model::Unit::Millimeter).unwrap();
    for y in ["15.5", "16"] {
        let position = eda_model::Point::new(mm("40"), mm(y));
        assert!(
            state
                .pcb
                .vias
                .iter()
                .any(|v| v.position == position && v.drill == mm("0.25")),
            "{:?}",
            state.pcb.vias
        );
    }
    let gnd = original.pcb.nets.iter().find(|n| n.name == "GND").unwrap();
    let removed: Vec<_> = original
        .pcb
        .vias
        .iter()
        .filter(|v| !state.pcb.vias.iter().any(|new| new.id == v.id))
        .collect();
    assert_eq!(removed.len(), 2);
    for v in removed {
        assert_eq!(v.net_id, gnd.id);
        assert_eq!(
            state
                .pcb
                .vias
                .iter()
                .filter(|other| other.net_id == gnd.id && other.position == v.position)
                .count(),
            1
        );
    }
    let limits = checks::constraints(state);
    for (actual, value) in [
        (limits.silk_mask_clearance, "0.15"),
        (limits.silk_clearance, "0.15"),
        (limits.silk_text_width, "0.10"),
        (limits.minimum_hole, "0.25"),
        (limits.hole_clearance, "0.25"),
        (limits.annular_ring, "0.125"),
        (limits.mask_sliver, "0.075"),
    ] {
        assert_eq!(actual, Some(mm(value)));
    }
    assert!(checks::erc(state).is_empty());
    assert!(checks::drc(state).is_empty());
    assert!(eco::propose(state, engine.revision()).rows.is_empty());
}
