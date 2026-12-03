use eda_engine::checks;
use eda_model::{Finding, Id, ProjectState, project::Constraint};
use std::path::Path;
fn board() -> ProjectState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    eda_format::project_io::load_project(&path).unwrap()
}
fn check_rule(s: &mut ProjectState, rule: &str, value: &str) -> Vec<Finding> {
    s.pcb.applied_constraints.retain(|c| c.rule_id != rule);
    s.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        rule_id: rule.into(),
        scope_id: s.manifest.id,
        scope_kind: "project".into(),
        value: value.into(),
        unit: "mm".into(),
    });
    checks::drc(s)
        .into_iter()
        .filter(|f| f.rule_id == rule)
        .collect()
}
#[test]
fn annular_ring_equality_passes_and_smaller_rings_identify_the_vias() {
    let mut s = board();
    assert!(check_rule(&mut s, "DRC_ANNULAR_RING", "0.15").is_empty());
    let issues = check_rule(&mut s, "DRC_ANNULAR_RING", "0.16");
    assert_eq!(issues.len(), 8);
    for f in issues {
        assert!(
            s.pcb
                .vias
                .iter()
                .any(|v| f.object_ids == [v.id] && f.position == Some(v.position))
        );
    }
}

#[test]
fn drill_range_includes_nonplated_holes_and_accepts_the_limits() {
    let mut s = board();
    let hole = eda_model::pcb::MountingHole {
        id: Id::new_v4(),
        position: eda_model::Point::new(1000000, 1000000),
        diameter: eda_model::units::parse_length("3.2", eda_model::Unit::Millimeter).unwrap(),
    };
    let id = hole.id;
    s.pcb.board.mounting_holes.push(hole);
    assert!(check_rule(&mut s, "DRC_MIN_HOLE_SIZE", "0.30").is_empty());
    assert!(check_rule(&mut s, "DRC_MAX_HOLE_SIZE", "3.2").is_empty());
    let f = check_rule(&mut s, "DRC_MAX_HOLE_SIZE", "1.0");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].object_ids, [id]);
    assert_eq!(check_rule(&mut s, "DRC_MIN_HOLE_SIZE", "0.31").len(), 8);
}

#[test]
fn mask_sliver_uses_each_sides_actual_openings() {
    let mut s = board();
    let a = check_rule(&mut s, "DRC_MASK_SLIVER", "0.10");
    assert!(a.iter().any(|f| f.explanation.starts_with("bottom")));
    check_rule(&mut s, "MASK_EXPANSION_BOTTOM", "-2");
    let b = check_rule(&mut s, "DRC_MASK_SLIVER", "0.10");
    assert!(!b.is_empty() && b.iter().all(|f| f.explanation.starts_with("top")));
    assert_eq!(
        b.len(),
        a.iter()
            .filter(|f| f.explanation.starts_with("top"))
            .count()
    );
}

#[test]
fn silk_checks_use_plotted_strokes_and_separate_board_faces() {
    let mut s = board();
    let issues = check_rule(&mut s, "DRC_SILK_TEXT_WIDTH", "0.13");
    assert_eq!(issues.len(), s.pcb.components.len());
    assert!(check_rule(&mut s, "DRC_SILK_TEXT_WIDTH", "0.12").is_empty());
    let p = s.pcb.components[0].position;
    s.pcb.components[1].position = p;
    let mut owners = vec![s.pcb.components[0].id, s.pcb.components[1].id];
    owners.sort_unstable();
    assert!(
        check_rule(&mut s, "DRC_SILK_CLEARANCE", "0.1")
            .iter()
            .any(|f| f.object_ids == owners && f.measured == Some(0))
    );
    s.pcb.components[1].bottom = true;
    assert!(
        !check_rule(&mut s, "DRC_SILK_CLEARANCE", "0.1")
            .iter()
            .any(|f| f.object_ids == owners)
    );
    let issues = check_rule(&mut s, "DRC_SILK_MASK", "2.0");
    assert!(issues.iter().any(|f| f.explanation.starts_with("bottom")
        && f.position.is_some()
        && f.object_ids.len() == 2));
    check_rule(&mut s, "MASK_EXPANSION_BOTTOM", "-3");
    assert!(
        check_rule(&mut s, "DRC_SILK_MASK", "2.0")
            .iter()
            .all(|f| f.explanation.starts_with("top"))
    );
}
