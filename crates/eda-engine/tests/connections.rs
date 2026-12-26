use eda_engine::{
    Command, Engine, assembly, checks, connections::Edit, eco, filter, generic,
    kicad_project::convert_project, planning::ratsnest,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, ProjectState, connections::Connections};
use std::{fs, path::Path};

fn pair() -> ProjectState {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/internal_connections/Pair.kicad_pro");
    convert_project(&file).unwrap().0
}
fn reopen(s: &ProjectState) -> ProjectState {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Pair.edaproj");
    save_all(&path, s).unwrap();
    load_project(&path).unwrap()
}
fn change(e: &mut Engine, edit: Edit) {
    let cmd = Command::Connections { edit };
    let command = serde_json::from_value(serde_json::to_value(&cmd).unwrap()).unwrap();
    assert_eq!(cmd, command);
    e.execute(e.revision(), command).unwrap();
}
fn transfer(e: &mut Engine) {
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.unavailable, None);
    assert!(proposal.rows.iter().all(|r| r.valid), "{:?}", proposal.rows);
    if proposal.rows.is_empty() {
        return;
    }
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
}
fn spec(rows: &[&str]) -> Connections {
    Connections {
        duplicates: Some(false),
        groups: Some(
            rows.iter()
                .map(|row| row.split_whitespace().map(String::from).collect())
                .collect(),
        ),
    }
}
#[test]
fn internal_not_copper() {
    let mut s = reopen(&pair());
    let b = s
        .pcb
        .components
        .iter()
        .find(|b| b.designator == "R1")
        .unwrap()
        .clone();
    assert!(b.connections.source_board && !b.connections.discrete);
    assert_eq!(s.pcb.tracks.len(), 1);
    assert!(ratsnest(&s).is_empty());
    let pads: Vec<_> = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == b.id)
        .map(|p| p.id)
        .collect();
    assert!(eda_engine::geometry::connected_copper(&s, pads[0]).contains(&pads[1]));
    let mut e = Engine::new(s.clone());
    let settings = |settings| Command::Connections {
        edit: Edit::Pads {
            reset: false,
            component: b.id,
            settings,
            footprint: b.footprint_id,
            discrete: false,
            comment: None,
            jumpers: Default::default(),
        },
    };
    let rev = e.revision();
    assert!(e.execute(rev, settings(spec(&["1 9"]))).is_err());
    assert!(e.execute(rev, settings(spec(&["2 2"]))).is_err());
    e.execute(rev, settings(spec(&[]))).unwrap();
    assert!(e.execute(rev, settings(spec(&["1 2"]))).is_err());
    assert_eq!(ratsnest(e.snapshot()).len(), 1);
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_UNROUTED")
    );
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert!(ratsnest(e.snapshot()).is_empty());
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    transfer(&mut e);
    assert_eq!(ratsnest(&reopen(e.snapshot())).len(), 1);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    s.pcb.tracks.clear();
    assert_eq!(ratsnest(&s).len(), 1);
}
#[test]
fn groups_are_scoped_and_transitive() {
    let contacts = [
        ("1", 1),
        ("1", 2),
        ("2", 3),
        ("3", 4),
        ("4", 5),
        ("", 6),
        ("", 7),
    ];
    let mut groups = spec(&["1 2 2", "2 3", "4 9"]);
    groups.normalize();
    assert_eq!(groups.groups.as_ref().unwrap()[0], ["1", "2"]);
    let (links, issues) = groups.resolve(contacts);
    assert_eq!(links, vec![vec![1, 2, 3, 4]]);
    assert_eq!(issues.len(), 1);
    groups.groups = Some(vec![]);
    groups.duplicates = Some(true);
    assert_eq!(groups.resolve(contacts).0, vec![vec![1, 2]]);
}
#[test]
fn groups_from_both_documents_and_board_only() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("Pair.kicad_pro");
    let board = base.with_extension("kicad_pcb");
    for ext in ["kicad_pro", "kicad_pcb", "kicad_sch"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/internal_connections/Pair.kicad_pro")
                .with_extension(ext),
            base.with_extension(ext),
        )
        .unwrap();
    }
    let raw = fs::read_to_string(&board).unwrap();
    let group = "(jumper_pad_groups (\"1\" \"2\"))";
    fs::write(&board, raw.replace(group, "")).unwrap();
    let mut e = Engine::new(reopen(&convert_project(&base).unwrap().0));
    assert_eq!(ratsnest(e.snapshot()).len(), 1);
    transfer(&mut e);
    transfer(&mut e);
    assert!(ratsnest(e.snapshot()).is_empty());
    let c = e
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let (component, footprint) = (c.id, c.footprint_id);
    change(
        &mut e,
        Edit::Pads {
            reset: false,
            component,
            footprint,
            settings: Default::default(),
            discrete: false,
            comment: None,
            jumpers: Default::default(),
        },
    );
    assert!(ratsnest(e.snapshot()).is_empty());
    fs::write(&board, raw.replacen("(net 1 \"LINK\"))", ")", 1)).unwrap();
    for path in [&board, &base] {
        let s = convert_project(path).unwrap().0;
        assert_eq!(s.pcb.nets[0].member_pad_ids.len(), 3);
        assert!(ratsnest(&s).is_empty());
    }
    fs::write(
        &board,
        raw.replacen("(net 1 \"LINK\"))", "(net 2 \"OTHER\"))", 1),
    )
    .unwrap();
    let msg = format!("{:#}", convert_project(&board).err().unwrap());
    assert!(msg.contains("R1") && msg.contains("1, 2"), "{msg}");
}
#[test]
fn discrete_transfer_length_and_visibility() {
    let mut s = pair();
    let mut ids = vec![];
    for name in ["Row2", "Radial5"] {
        let mut f = generic::pattern(name).unwrap();
        f.details.jumpers = f.pads.iter().map(|p| (p.id, 1000)).collect();
        ids.push(f.id);
        s.footprints.footprints.push(f);
    }
    let mut c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R2")
        .unwrap()
        .clone();
    c.id = Id::new_v4();
    c.designator = "JP1".into();
    c.position = Point::new(1_000_000, 1_000_000);
    c.footprint_id = Some(ids[0]);
    c.part_options = Default::default();
    let source = c.id;
    s.schematic.components.push(c);
    let mut e = Engine::new(s);
    let pins = |i: usize| Edit::Pins {
        component: source,
        settings: Connections::default(),
        discrete: true,
        footprint: Some(ids[i]),
        comment: Some(format!("Wire {i}")),
    };
    change(&mut e, pins(0));
    transfer(&mut e);
    let s = e.snapshot();
    let id = s
        .pcb
        .components
        .iter()
        .find(|c| c.source_component_id == source)
        .unwrap()
        .id;
    assert_eq!(
        filter::matching(s, s.pcb.id, "IsJumperComponent").unwrap(),
        [id]
    );
    assert!(
        assembly::bill_of_materials(s)
            .iter()
            .any(|r| r.value == "Wire 0")
    );
    assert!(
        !checks::erc(s)
            .iter()
            .any(|f| f.rule_id == "ERC_REQUIRED_PIN_UNCONNECTED" && f.object_ids.contains(&source))
    );
    let pad = s.pcb.pads.iter().find(|p| p.component_id == id).unwrap().id;
    let net = Some(s.pcb.nets[0].id);
    change(&mut e, Edit::Net { pad, net });
    change(&mut e, pins(1));
    transfer(&mut e);
    transfer(&mut e);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let s = e.snapshot();
    assert!(
        s.pcb
            .pads
            .iter()
            .filter(|p| p.component_id == id)
            .all(|p| p.net_id == net)
    );
    let wires = ratsnest(s);
    assert_eq!(wires.len(), 1);
    change(
        &mut e,
        Edit::Display {
            visible: false,
            component: None,
            net,
        },
    );
    assert_eq!(ratsnest(e.snapshot()), wires);
    let mut e = Engine::new(reopen(e.snapshot()));
    let b = e
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|b| b.id == id)
        .unwrap();
    assert!(b.connections.hidden.contains(&1000));
    change(
        &mut e,
        Edit::Pads {
            reset: false,
            component: id,
            settings: Default::default(),
            discrete: true,
            footprint: ids[0],
            comment: Some("Short".into()),
            jumpers: Default::default(),
        },
    );
    change(&mut e, Edit::BackAnnotate { component: id });
    let c = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.id == source)
        .unwrap();
    assert_eq!(c.footprint_id, Some(ids[0]));
    assert_eq!(c.part_options.comment.as_deref(), Some("Short"));
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn library_lengths_generic_repeat_and_spare_deletion() {
    let mut e = Engine::new(eda_engine::fixture::empty_project("Jumpers"));
    let family = generic::family("jumper").unwrap();
    let add = |e: &mut Engine, index: i64| {
        let x = eda_engine::Coordinate {
            x: (20_000_000 * index).to_string(),
            y: "14000000".into(),
            unit: eda_model::Unit::Native,
        };
        let sheet_id = e.snapshot().schematic.sheets[0].id;
        e.execute(
            e.revision(),
            Command::PutGeneric {
                spec: Box::new(family.draft()),
                target: generic::Target::Place {
                    sheet_id,
                    designator: format!("JP{index}"),
                    position: x,
                    rotation: 0,
                    mirrored: false,
                    cut_wire: None,
                },
            },
        )
        .unwrap();
        let c = e.snapshot().schematic.components.last().unwrap();
        let edit = Edit::Pins {
            component: c.id,
            settings: Connections::default(),
            discrete: true,
            footprint: c.footprint_id,
            comment: Some("Wire".into()),
        };
        change(e, edit);
    };
    add(&mut e, 1);
    assert!(e.snapshot().footprints.footprints.len() >= 2);
    let defs = e.snapshot().footprints.footprints.clone();
    for f in &defs {
        change(
            &mut e,
            Edit::Footprint {
                footprint: f.id,
                settings: Connections::default(),
                jumpers: f.pads.iter().map(|p| (p.id, 1)).collect(),
            },
        );
    }
    add(&mut e, 2);
    transfer(&mut e);
    let mut e = Engine::new(reopen(e.snapshot()));
    assert_eq!(e.snapshot().pcb.components.len(), 2);
    let b = e.snapshot().pcb.components[1].clone();
    change(&mut e, Edit::Remove { component: b.id });
    let p = eco::propose(e.snapshot(), e.revision());
    assert!(p.rows.iter().any(|r|matches!(&r.operation,eco::EcoOperation::AddComponent{component,..} if component.designator==b.designator)));
    e.execute(
        e.revision(),
        Command::DeleteSchematicComponent {
            component_id: b.source_component_id,
        },
    )
    .unwrap();
    assert_eq!(
        assembly::bill_of_materials(e.snapshot())
            .iter()
            .map(|r| r.designators.len())
            .sum::<usize>(),
        1
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let f = &defs[0];
    change(
        &mut e,
        Edit::Place {
            footprint: f.id,
            designator: "JP3".into(),
            position: Point::default(),
            copy: None,
        },
    );
    let b = e.snapshot().pcb.components.last().unwrap().clone();
    assert!(!b.connections.discrete);
    let settings = |value| Edit::Pads {
        reset: false,
        component: b.id,
        settings: Connections::default(),
        discrete: true,
        footprint: f.id,
        comment: None,
        jumpers: f.pads.iter().map(|p| (p.id, value)).collect(),
    };
    assert!(
        e.execute(
            e.revision(),
            Command::Connections {
                edit: settings(1001)
            }
        )
        .is_err()
    );
    change(&mut e, settings(1));
    change(
        &mut e,
        Edit::Place {
            footprint: f.id,
            designator: "JP4".into(),
            position: Point::new(10_000_000, 0),
            copy: Some(b.id),
        },
    );
    change(&mut e, settings(0));
    let s = reopen(e.snapshot());
    assert!(
        s.pcb
            .components
            .last()
            .unwrap()
            .connections
            .jumpers
            .values()
            .all(|v| *v == 1)
    );
    assert_eq!(
        filter::matching(&s, s.pcb.id, "IsJumperComponent")
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn three_member_board_declaration_does_not_combine_with_symbol() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/internal_connections");
    let read = |suffix: &str| fs::read_to_string(src.join(format!("Pair.kicad_{suffix}"))).unwrap();
    let sch=read("sch").replacen("(pin passive line(at -2.54","(pin passive line(at -2.54 -2.54 0)(length 1.27)(name \"~\")(number \"3\"))(pin passive line(at -2.54",1).replace("(no_connect(at 78","(wire(pts(xy 48.26 53.34)(xy 45.72 53.34)))(label \"LINK\"(at 45.72 53.34 0))(no_connect(at 78");
    let pcb=read("pcb").replacen("(pad \"1\" smd","(pad \"3\" smd rect(at -1 3)(size 1 1)(layers \"F.Cu\" \"F.Mask\" \"F.Paste\")(net 1 \"LINK\"))(pad \"1\" smd",1);
    for (rows, count) in [
        ("", 2),
        ("(jumper_pad_groups)", 2),
        ("(jumper_pad_groups(2 3))", 1),
        ("(jumper_pad_groups(1 2)(2 3))", 0),
        ("(jumper_pad_groups(1 2 3))", 0),
        ("(jumper_pad_groups(1 2 9))", 2),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let pro = tmp.path().join("Pair.kicad_pro");
        fs::write(&pro, read("pro")).unwrap();
        fs::write(pro.with_extension("kicad_sch"), &sch).unwrap();
        fs::write(
            pro.with_extension("kicad_pcb"),
            pcb.replace("(jumper_pad_groups (\"1\" \"2\"))", rows),
        )
        .unwrap();
        let s = convert_project(&pro).unwrap().0;
        drop(tmp);
        let mut e = Engine::new(reopen(&s));
        assert_eq!(ratsnest(e.snapshot()).len(), count, "{rows}");
        let c = e
            .snapshot()
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap();
        let pin = Edit::Pins {
            component: c.id,
            footprint: c.footprint_id,
            settings: spec(&["1 2 3"]),
            discrete: false,
            comment: None,
        };
        change(&mut e, pin);
        assert_eq!(ratsnest(e.snapshot()).len(), count, "{rows}");
        transfer(&mut e);
        transfer(&mut e);
        let expected = if rows.is_empty() { 0 } else { count };
        assert_eq!(ratsnest(&reopen(e.snapshot())).len(), expected, "{rows}");
        let b = e
            .snapshot()
            .pcb
            .components
            .iter()
            .find(|b| b.designator == "R1")
            .unwrap();
        assert_eq!(b.connections.local.duplicates, Some(false));
        assert_eq!(b.connections.local.groups.is_none(), rows.is_empty());
        assert_eq!(
            checks::drc(e.snapshot())
                .iter()
                .any(|f| f.rule_id == "DRC_PAD_CONNECTIONS"),
            rows.contains('9')
        );
    }
}

#[test]
fn mismatched_types_never_reassign_pads_in_partial_transfers() {
    for pcb_jumper in [false, true] {
        let mut s = pair();
        let r1 = s
            .pcb
            .components
            .iter_mut()
            .find(|c| c.designator == "R1")
            .unwrap();
        r1.connections.discrete = pcb_jumper;
        if pcb_jumper {
            r1.connections.jumpers = s
                .pcb
                .pads
                .iter()
                .filter(|p| p.component_id == r1.id)
                .map(|p| (p.footprint_pad_id, 1))
                .collect();
        }
        for part in &mut s.schematic.components {
            if part.designator == "R1" {
                part.part_options.jumper = !pcb_jumper;
            } else {
                part.designator = "R3".into();
            }
        }
        let mut e = Engine::new(s.clone());
        for _ in 0..2 {
            let proposal = eco::propose(e.snapshot(), e.revision());
            assert!(
                proposal
                    .rows
                    .iter()
                    .any(|r| !r.valid
                        && matches!(r.operation, eco::EcoOperation::Connections { .. }))
            );
            for row in &proposal.rows {
                if let eco::EcoOperation::UpsertNet { net } = &row.operation {
                    assert!(!row.valid);
                    let mut ids = net.member_pad_ids.clone();
                    ids.sort();
                    ids.dedup();
                    assert_eq!(ids.len(), net.member_pad_ids.len());
                }
            }
            let enabled_row_ids: Vec<_> = proposal
                .rows
                .iter()
                .filter(|r| r.valid)
                .map(|r| r.id)
                .collect();
            if !enabled_row_ids.is_empty() {
                e.execute(
                    e.revision(),
                    Command::ApplyEco {
                        proposal,
                        enabled_row_ids,
                    },
                )
                .unwrap();
            }
            assert_eq!(s.pcb.pads, e.snapshot().pcb.pads);
            assert_eq!(s.pcb.nets, e.snapshot().pcb.nets);
            assert!(
                e.snapshot()
                    .pcb
                    .components
                    .iter()
                    .any(|c| c.designator == "R3")
            );
        }
    }
}

#[test]
fn conflicting_internal_pin_names_block_loose_and_paired_import() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/internal_connections");
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("Pair.kicad_pro");
    for ext in ["kicad_pro", "kicad_pcb", "kicad_sch"] {
        let raw = fs::read_to_string(src.join(format!("Pair.{ext}"))).unwrap();
        fs::write(base.with_extension(ext),raw.replace("(no_connect(at 78",r#"(wire(pts(xy 48.26 50.8)(xy 45.72 50.8)))(label "WRONG"(at 45.72 50.8 0))(no_connect(at 78"#)).unwrap();
    }
    for path in [base.with_extension("kicad_sch"), base] {
        let err = format!("{:#}", convert_project(&path).err().unwrap());
        for expected in ["R1.1", "R1.2", "LINK", "WRONG", "Pin Connections"] {
            assert!(err.contains(expected), "{err}");
        }
    }
}

#[test]
fn omitted_board_setting_requires_reset_or_transfer() {
    let mut s = pair();
    let b = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    let component = b.id;
    let footprint = b.footprint_id;
    b.connections.local = Connections::default();
    let f = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == footprint)
        .unwrap();
    f.details.jumper_pad_groups = None;
    let mut e = Engine::new(reopen(&s));
    let edit = |reset| Edit::Pads {
        component,
        footprint,
        reset,
        settings: Default::default(),
        discrete: false,
        comment: Some("Keep assignment".into()),
        jumpers: Default::default(),
    };
    change(&mut e, edit(false));
    assert_eq!(ratsnest(&reopen(e.snapshot())).len(), 1);
    change(&mut e, edit(true));
    assert!(ratsnest(&reopen(e.snapshot())).is_empty());
}

#[test]
fn unresolved_terminal_numbers_clear_after_repair() {
    let mut s = pair();
    for (row, invalid) in [("1 99", true), ("1 2", false)] {
        let c = s
            .schematic
            .components
            .iter_mut()
            .find(|c| c.designator == "R1")
            .unwrap();
        c.part_options.pin_connections = spec(&[row]);
        let symbol = c.id;
        assert_eq!(
            checks::erc(&s)
                .iter()
                .any(|f| f.rule_id == "ERC_PIN_CONNECTIONS" && f.object_ids.contains(&symbol)),
            invalid
        );
        let b = s
            .pcb
            .components
            .iter_mut()
            .find(|b| b.designator == "R1")
            .unwrap();
        b.connections.local = spec(&[row]);
        let footprint = b.id;
        assert_eq!(
            checks::drc(&s)
                .iter()
                .any(|f| f.rule_id == "DRC_PAD_CONNECTIONS" && f.object_ids.contains(&footprint)),
            invalid
        );
    }
}
