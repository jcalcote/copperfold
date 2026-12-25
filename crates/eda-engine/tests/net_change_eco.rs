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

#[test]
fn owner_rejects_modified_legacy_rows_and_invalid_selections_atomically() {
    let mut e = Engine::new(board());
    let (_, stub) = input_labels(e.snapshot());
    rename(&mut e, stub, "GND");
    let previous = e.snapshot().clone();
    let rev = e.revision();
    let undo = e.undo_tip();
    let p = eco::propose(&previous, rev);
    let id = p.rows[0].id;
    for ids in [vec![id, id], vec![id, Id::new_v4()]] {
        assert!(e.check_eco(&p, &ids).is_err());
        assert!(
            e.execute(
                rev,
                Command::ApplyEco {
                    proposal: p.clone(),
                    enabled_row_ids: ids
                }
            )
            .is_err()
        );
    }
    for how in 0..5 {
        let mut bad = p.clone();
        let row = &mut bad.rows[0];
        match how {
            0 => row.valid = false,
            1 => row.dependencies.push(id),
            2 => bad.rows.clear(),
            3 => {
                row.operation = EcoOperation::RemoveNet {
                    net_id: previous.pcb.nets[0].id,
                }
            }
            _ => {
                let EcoOperation::ReviewNets { change } = &mut row.operation else {
                    panic!("missing review")
                };
                change.retain = Some((Id::new_v4(), Id::new_v4()));
            }
        }
        assert!(e.check_eco(&bad, &[id]).is_err());
        assert!(e.execute(rev, update(bad)).is_err());
    }
    assert_eq!(e.snapshot(), &previous);
    assert_eq!(e.revision(), rev);
    assert_eq!(e.undo_tip(), undo);
}

#[test]
fn explicit_relink_keeps_copper_and_leaves_other_removals_pending() {
    let mut s = board();
    let routed = s.pcb.clone();
    let b = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    let (id, source) = (b.id, b.source_component_id);
    b.source_component_id = Id::new_v4();
    let other = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "TP2")
        .unwrap();
    other.designator = "R2".into();
    let second = other.id;
    other.source_component_id = Id::new_v4();
    let mut e = Engine::new(s);
    let p = eco::propose(e.snapshot(), e.revision());
    assert!(p.requires_matching());
    assert!(p.rows.iter().any(|r|!r.valid&&matches!(&r.operation,EcoOperation::AddComponent{component,..} if component.designator=="R1")));
    assert!(
        e.execute(
            e.revision(),
            Command::SetComponentLinks {
                changes: vec![(id, Some(source)), (second, Some(source))]
            }
        )
        .is_err()
    );
    let result = e
        .execute(
            e.revision(),
            Command::SetComponentLinks {
                changes: vec![(id, Some(source))],
            },
        )
        .unwrap();
    let pcb = &e.snapshot().pcb;
    assert_eq!(result.changed_document_ids, vec![pcb.id]);
    assert_eq!(pcb.pads, routed.pads);
    assert_eq!(pcb.tracks, routed.tracks);
    assert_eq!(pcb.nets, routed.nets);
    let p = eco::propose(e.snapshot(), e.revision());
    assert!(p.rows.iter().any(|r|matches!(r.operation,EcoOperation::RemoveComponent{pcb_component_id} if pcb_component_id==second)));
    assert!(!p.rows.iter().any(|r|matches!(r.operation,EcoOperation::RemoveComponent{pcb_component_id} if pcb_component_id==id)));
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("linked.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    assert_eq!(
        &eda_format::project_io::load_project(&file).unwrap().pcb,
        pcb
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert!(
        !e.snapshot()
            .pcb
            .components
            .iter()
            .any(|c| c.source_component_id == source)
    );
    e.execute(
        e.revision(),
        Command::SetComponentLinks {
            changes: vec![(id, None)],
        },
    )
    .unwrap();
    let p = eco::propose(e.snapshot(), e.revision());
    assert!(!p.rows.iter().any(|r|matches!(r.operation,EcoOperation::RemoveComponent{pcb_component_id} if pcb_component_id==id)));
}

#[test]
fn removing_a_net_cannot_delete_copper_and_manual_matches_are_verified() {
    let mut s = board();
    let net = s.pcb.nets.iter_mut().find(|n| n.name == "IO_IN").unwrap();
    let id = net.id;
    net.name = "OLD".into();
    net.member_pad_ids.clear();
    for p in &mut s.pcb.pads {
        if p.net_id == Some(id) {
            p.net_id = None;
        }
    }
    for routed in [true, false] {
        if !routed {
            s.pcb.tracks.retain(|t| t.net_id != id);
            s.pcb.vias.retain(|v| v.net_id != id);
        }
        let mut e = Engine::new(s.clone());
        let mut p = eco::propose(&s, e.revision());
        let remove = p
            .rows
            .iter()
            .find(|r| matches!(r.operation,EcoOperation::RemoveNet{net_id} if net_id==id))
            .unwrap();
        assert_ne!(remove.valid, routed);
        let add = p
            .rows
            .iter()
            .find(|r| matches!(&r.operation,EcoOperation::UpsertNet{net} if net.name=="IO_IN"))
            .unwrap();
        let pair = (remove.id, add.id);
        assert!(p.match_nets(&s, &[pair, pair]).is_err());
        p.match_nets(&s, &[pair]).unwrap();
        let result = e.execute(e.revision(), update(p)).unwrap();
        assert_eq!(result.transaction_id.is_none(), routed);
        if !routed {
            assert!(
                e.snapshot()
                    .pcb
                    .nets
                    .iter()
                    .any(|n| n.id == id && n.name == "IO_IN")
            );
        }
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    }
}

#[test]
fn failed_replacement_never_strips_previous_pad_membership() {
    let mut s = board();
    let part = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "TP2")
        .unwrap();
    part.footprint_id = None;
    let mut e = Engine::new(s.clone());
    let p = eco::propose(&s, e.revision());
    assert!(
        p.rows
            .iter()
            .any(|r| matches!(r.operation, EcoOperation::UpdateFootprint { .. }) && !r.valid)
    );
    let result = e.execute(e.revision(), update(p)).unwrap();
    assert_eq!(result.transaction_id, None);
    assert_eq!(e.snapshot(), &s);
}

#[test]
fn merge_moves_only_attached_routed_corners_with_their_tracks() {
    let initial = board();
    let (label, _) = input_labels(&initial);
    let mut engine = Engine::new(initial);
    rename(&mut engine, label, "SENSE");
    engine
        .execute(
            engine.revision(),
            update(eco::propose(engine.snapshot(), engine.revision())),
        )
        .unwrap();
    let mut s = engine.snapshot().clone();
    let id = |name: &str| s.pcb.nets.iter().find(|n| n.name == name).unwrap().id;
    let (sense, io) = (id("SENSE"), id("IO_IN"));
    let start = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap()
        .position;
    s.pcb.tracks.retain(|t| t.net_id != io);
    let a = Point::new(start.x + 1_000_000, start.y);
    let center = Point::new(a.x, a.y + 200_000);
    let b = Point::new(center.x + 200_000, center.y);
    let arc = eda_model::primitive::Primitive {
        id: Id::new_v4(),
        routed: true,
        kind: eda_model::primitive::Kind::Arc,
        net_id: Some(sense),
        width: 70_000,
        points: vec![center, a, a, b],
        ..Default::default()
    };
    for vertices in [vec![start, a], vec![b, Point::new(b.x, b.y + 1_000_000)]] {
        s.pcb.tracks.push(eda_model::Track {
            width_nm: None,
            id: Id::new_v4(),
            net_id: sense,
            layer: eda_model::Layer::TopCopper,
            vertices,
            width: arc.width,
            locked: false,
        });
    }
    s.pcb.board.primitives.push(arc.clone());
    s.schematic
        .labels
        .iter_mut()
        .find(|l| l.id == label)
        .unwrap()
        .name = "IO_IN".into();
    for fixed in [true, false] {
        let mut blocked = s.clone();
        let item = blocked.pcb.board.primitives.last_mut().unwrap();
        if fixed {
            item.routed = false
        } else {
            for p in &mut item.points {
                p.x += 100_000_000;
            }
        }
        let proposal = eco::propose(&blocked, eda_model::ProjectRevision::new_session());
        assert!(
            proposal
                .rows
                .iter()
                .any(|r| !r.valid && matches!(r.operation, EcoOperation::ReviewNets { .. }))
        );
    }
    let mut engine = Engine::new(s.clone());
    let proposal = eco::propose(&s, engine.revision());
    assert!(proposal.rows.iter().any(|r|matches!(&r.operation,EcoOperation::ReviewNets{change} if change.islands.iter().any(|i|i.arcs.contains(&arc.id)&&i.tracks.len()==2))));
    engine.execute(engine.revision(), update(proposal)).unwrap();
    let pcb = &engine.snapshot().pcb;
    assert!(eco::affected(&s.pcb, pcb).contains(&arc.id));
    assert_eq!(
        pcb.board.primitives.last().unwrap(),
        &eda_model::primitive::Primitive {
            net_id: Some(io),
            ..arc
        }
    );
    for (old, new) in s
        .pcb
        .tracks
        .iter()
        .zip(&pcb.tracks)
        .filter(|(t, _)| t.net_id == sense)
    {
        assert_eq!(
            new,
            &eda_model::Track {
                net_id: io,
                ..old.clone()
            }
        );
    }
    assert!(
        eco::propose(engine.snapshot(), engine.revision())
            .rows
            .is_empty()
    );
}
