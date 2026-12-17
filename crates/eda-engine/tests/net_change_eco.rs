use eda_engine::eco::{self, EcoOperation, EcoProposal};
use eda_engine::{Command, Coordinate, Engine, EngineError, checks};
use eda_model::{Id, Point, ProjectState, Unit};
use std::path::Path;

fn board() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}

fn rename(engine: &mut Engine, label_id: Id, name: &str) {
    engine
        .execute(
            engine.revision(),
            Command::SetNetLabel {
                label_id,
                name: Some(name.into()),
                position: None,
            },
        )
        .unwrap();
}

fn input_labels(s: &ProjectState) -> (Id, Id) {
    let mut labels: Vec<_> = s
        .schematic
        .labels
        .iter()
        .filter(|l| l.name == "IO_IN")
        .collect();
    labels.sort_by_key(|l| l.position.x);
    (labels[0].id, labels[1].id)
}

fn update(proposal: EcoProposal) -> Command {
    Command::ApplyEco {
        enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
        proposal,
    }
}

#[test]
fn unnamed_identity_choice_is_reviewed_and_stale_or_skipped_rows_cannot_change_copper() {
    let initial = board();
    let (left, right) = input_labels(&initial);
    let original_id = initial
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "IO_IN")
        .unwrap()
        .id;
    let mut e = Engine::new(initial.clone());
    rename(&mut e, left, "SENSE");
    let stale = eco::propose(e.snapshot(), e.revision());
    rename(&mut e, right, "JACK");
    assert_eq!(
        e.execute(e.revision(), update(stale)).unwrap_err(),
        EngineError::StaleEco
    );
    let mut proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    let blocked = e.execute(e.revision(), update(proposal.clone())).unwrap();
    assert!(blocked.transaction_id.is_none());
    assert_eq!(blocked.pending_eco_row_ids, vec![proposal.rows[0].id]);
    let EcoOperation::ReviewNets { change } = &mut proposal.rows[0].operation else {
        panic!("missing split")
    };
    assert_eq!(change.retain, None);
    assert_eq!(change.islands.len(), 1);
    assert_eq!(change.islands[0].tracks.len(), 2);
    assert_eq!(change.destinations(&change.islands[0]).len(), 2);
    change.retain = Some((
        original_id,
        change.after.iter().find(|n| n.name == "SENSE").unwrap().id,
    ));
    let selected = proposal.rows[0].id;
    let none = e
        .execute(
            e.revision(),
            Command::ApplyEco {
                proposal: proposal.clone(),
                enabled_row_ids: vec![],
            },
        )
        .unwrap();
    assert_eq!(none.pending_eco_row_ids, vec![selected]);
    assert_eq!(e.snapshot().pcb, initial.pcb);
    let rev = e.execute(e.revision(), update(proposal)).unwrap();
    assert_eq!(
        e.snapshot()
            .pcb
            .nets
            .iter()
            .find(|n| n.name == "SENSE")
            .unwrap()
            .id,
        original_id
    );
    assert_eq!(e.snapshot().pcb.tracks, initial.pcb.tracks);
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_CLEARANCE")
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: rev.transaction_id.unwrap(),
        },
    )
    .unwrap();
    let mut restored = e.snapshot().pcb.clone();
    restored.revision = initial.pcb.revision;
    assert_eq!(restored, initial.pcb);
}

#[test]
fn isolated_via_and_track_follow_their_pad_through_split_then_merge() {
    let mut initial = board();
    let (label, _) = input_labels(&initial);
    let old = initial
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "IO_IN")
        .unwrap()
        .id;
    let tp4 = initial
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap()
        .position;
    let mut stub = initial
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == old)
        .unwrap()
        .clone();
    stub.vertices = vec![tp4, Point::new(tp4.x, tp4.y + 100_000)];
    initial.pcb.tracks.retain(|t| t.net_id != old);
    initial.pcb.tracks.push(stub.clone());
    let mut via = initial.pcb.vias[0].clone();
    via.id = Id::new_v4();
    via.position = stub.vertices[1];
    via.net_id = old;
    initial.pcb.vias.push(via.clone());
    let mut e = Engine::new(initial.clone());
    rename(&mut e, label, "SENSE");
    let proposal = eco::propose(e.snapshot(), e.revision());
    e.execute(e.revision(), update(proposal)).unwrap();
    let sense = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "SENSE")
        .unwrap()
        .id;
    assert_ne!(sense, old);
    assert_eq!(e.snapshot().pcb.tracks.last().unwrap().net_id, sense);
    assert_eq!(e.snapshot().pcb.vias.last().unwrap().net_id, sense);
    rename(&mut e, label, "IO_IN");
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    e.execute(e.revision(), update(proposal)).unwrap();
    assert_eq!(e.snapshot().pcb.tracks, initial.pcb.tracks);
    assert_eq!(e.snapshot().pcb.vias, initial.pcb.vias);
    assert_eq!(e.snapshot().pcb.pads, initial.pcb.pads);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn adding_a_pin_to_the_split_makes_its_component_a_real_prerequisite() {
    let initial = board();
    let (label, _) = input_labels(&initial);
    let tp = initial
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap();
    let mut e = Engine::new(initial.clone());
    rename(&mut e, label, "SENSE");
    let mm = |x: &str, y: &str| Coordinate {
        x: x.into(),
        y: y.into(),
        unit: Unit::Millimeter,
    };
    e.execute(
        e.revision(),
        Command::AddComponent {
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            sheet_id: tp.sheet_id,
            symbol_id: tp.symbol_id,
            footprint_id: tp.footprint_id,
            designator: "TP6".into(),
            value: "SENSE".into(),
            rotation: 90,
            position: mm("84", "100"),
        },
    )
    .unwrap();
    let added = e.snapshot().schematic.components.last().unwrap().id;
    let pin = eda_engine::connectivity::compile(e.snapshot())
        .into_iter()
        .flat_map(|n| n.pins)
        .find(|pin| pin.component_id == added)
        .unwrap();
    e.execute(
        e.revision(),
        Command::PlaceWire {
            sheet_id: tp.sheet_id,
            vertices: vec![
                Coordinate {
                    x: pin.position.x.to_string(),
                    y: pin.position.y.to_string(),
                    unit: Unit::Native,
                },
                mm("84", "125"),
            ],
        },
    )
    .unwrap();
    let proposal = eco::propose(e.snapshot(), e.revision());
    let split = proposal
        .rows
        .iter()
        .find(|r| matches!(r.operation, EcoOperation::ReviewNets { .. }))
        .unwrap();
    let checks = eco::validate_rows(&proposal, &[split.id]);
    let check = checks.iter().find(|c| c.row_id == split.id).unwrap();
    assert!(!check.valid && !check.dependencies.is_empty());
    e.execute(
        e.revision(),
        Command::ApplyEco {
            enabled_row_ids: vec![split.id],
            proposal: proposal.clone(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb, initial.pcb);
    e.execute(e.revision(), update(proposal)).unwrap();
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn transferring_a_pin_between_two_named_nets_preserves_both_identities() {
    let initial = board();
    let (_, stub) = input_labels(&initial);
    let mut e = Engine::new(initial.clone());
    rename(&mut e, stub, "GND");
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    e.execute(e.revision(), update(proposal)).unwrap();
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    assert!(initial.pcb.nets.iter().all(|old| {
        e.snapshot()
            .pcb
            .nets
            .iter()
            .any(|new| new.name == old.name && new.id == old.id)
    }));
    assert_eq!(initial.pcb.tracks.len(), e.snapshot().pcb.tracks.len());
}

#[test]
fn an_unlabeled_branch_does_not_silently_drop_routed_pads() {
    let initial = board();
    let (label, _) = input_labels(&initial);
    let mut e = Engine::new(initial.clone());
    e.execute(e.revision(), Command::DeleteNetLabel { label_id: label })
        .unwrap();
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    assert!(!proposal.rows[0].valid);
    assert!(
        proposal.rows[0]
            .reason
            .as_ref()
            .unwrap()
            .contains("Name the disconnected")
    );
    assert!(
        e.execute(e.revision(), update(proposal))
            .unwrap()
            .transaction_id
            .is_none()
    );
    assert_eq!(e.snapshot().pcb, initial.pcb);
}

#[test]
fn renaming_both_labels_only_changes_the_net_name() {
    let initial = board();
    let (left, right) = input_labels(&initial);
    let mut e = Engine::new(initial.clone());
    rename(&mut e, left, "INPUT");
    rename(&mut e, right, "INPUT");
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    assert!(
        matches!(&proposal.rows[0].operation,EcoOperation::UpsertNet{net} if net.name=="INPUT")
    );
    e.execute(e.revision(), update(proposal)).unwrap();
    let mut expected = initial.pcb;
    expected
        .nets
        .iter_mut()
        .find(|n| n.name == "IO_IN")
        .unwrap()
        .name = "INPUT".into();
    expected.revision = e.snapshot().pcb.revision;
    assert_eq!(expected, e.snapshot().pcb);
}

#[test]
fn merging_cannot_retire_a_net_with_a_scoped_rule() {
    let initial = board();
    let (label, _) = input_labels(&initial);
    let mut e = Engine::new(initial);
    rename(&mut e, label, "SENSE");
    e.execute(
        e.revision(),
        update(eco::propose(e.snapshot(), e.revision())),
    )
    .unwrap();
    let mut state = e.snapshot().clone();
    let sense = state
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "SENSE")
        .unwrap()
        .id;
    let rule = eda_model::Constraint {
        id: Id::new_v4(),
        rule_id: "DRC_TRACK_WIDTH".into(),
        scope_kind: "net".into(),
        scope_id: sense,
        value: "0.25".into(),
        unit: "mm".into(),
    };
    state.pcb.applied_constraints.push(rule.clone());
    state.manifest.constraints.push(rule);
    let mut e = Engine::new(state);
    rename(&mut e, label, "IO_IN");
    let mut proposal = eco::propose(e.snapshot(), e.revision());
    let EcoOperation::ReviewNets { change } = &mut proposal.rows[0].operation else {
        panic!("expected merge")
    };
    assert!(change.problem().unwrap().contains("design rule"));
    change.retain = Some((sense, change.after[0].id));
    assert!(change.problem().is_none());
    e.execute(e.revision(), update(proposal)).unwrap();
    assert!(
        e.snapshot()
            .pcb
            .nets
            .iter()
            .any(|n| n.id == sense && n.name == "IO_IN")
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn loop_protection_survives_split_and_merge_without_extra_eco_rows() {
    let s = board();
    let (label, _) = input_labels(&s);
    let net_id = s.pcb.nets.iter().find(|n| n.name == "IO_IN").unwrap().id;
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::SetPreserveLoops {
            net_id,
            enabled: true,
        },
    )
    .unwrap();
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    for (name, count) in [("SENSE", 2), ("IO_IN", 1)] {
        rename(&mut e, label, name);
        let proposal = eco::propose(e.snapshot(), e.revision());
        assert_eq!(proposal.rows.len(), 1);
        e.execute(e.revision(), update(proposal)).unwrap();
        let protected = e
            .snapshot()
            .pcb
            .nets
            .iter()
            .filter(|n| n.preserve_loops)
            .collect::<Vec<_>>();
        assert_eq!(protected.len(), count);
        assert!(
            protected
                .iter()
                .all(|n| matches!(n.name.as_str(), "SENSE" | "IO_IN"))
        );
        assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    }
}
