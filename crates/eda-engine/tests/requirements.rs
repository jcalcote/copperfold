use eda_engine::{
    Command, Engine,
    checks::{self, physical, via},
    eco,
    requirements::{self as req, Group, WIDTH},
};
use eda_model::{
    Constraint, Id, Layer, Unit,
    routing::{NetClass, Rule},
    units::parse_length,
};
fn mm(n: &str) -> i64 {
    parse_length(n, Unit::Millimeter).unwrap()
}
fn sample() -> eda_model::ProjectState {
    let mut s = eda_engine::fixture::power_io();
    s.manifest.set_workflow(true);
    s
}
fn tutorial(s: &eda_model::ProjectState) -> Vec<Constraint> {
    let names = req::nets(s);
    let group = Group {
        name: "Power".into(),
        nets: names
            .iter()
            .filter(|(_, v)| matches!(v.as_str(), "VIN12" | "GND"))
            .map(|(k, _)| *k)
            .collect(),
        width: ["0.25", "0.5", "0.5"].map(|v| Some(mm(v))),
    };
    assert_eq!(group.nets.len(), 2);
    let mut rows = vec![group.row(Id::new_v4(), false)];
    for (rule, value) in [
        (WIDTH[0], "0.2"),
        (WIDTH[1], "0.25"),
        (WIDTH[2], "0.25"),
        ("DRC_CLEARANCE", "0.25"),
        ("VIA_DIAMETER_PREFERRED", "1"),
        ("VIA_DRILL_PREFERRED", "0.6"),
    ] {
        rows.push(Constraint {
            id: Id::new_v4(),
            scope_kind: "project".into(),
            scope_id: s.manifest.id,
            rule_id: rule.into(),
            unit: "mm".into(),
            value: value.into(),
        });
    }
    rows
}
fn transfer(e: &mut Engine) {
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert!(proposal.unavailable.is_none(), "{:?}", proposal.unavailable);
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    let result = e
        .execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    assert!(result.pending_eco_row_ids.is_empty());
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}
#[test]
fn tutorial_and_reassignment() {
    let s = sample();
    let mut rows = tutorial(&s);
    let mut e = Engine::new(s);
    let old = e.revision();
    e.execute(old, Command::ReplaceRequirements { rows: rows.clone() })
        .unwrap();
    assert!(
        e.execute(old, Command::ReplaceRequirements { rows: vec![] })
            .is_err()
    );
    let p = eco::propose(e.snapshot(), e.revision());
    let class=p.rows.iter().find(|r|matches!(&r.operation,eco::EcoOperation::UpsertConstraint{constraint} if constraint.scope_kind=="class")).unwrap();
    assert_eq!(class.dependencies.len(), 2);
    assert!(
        !eco::validate_rows(&p, &[class.id])
            .iter()
            .find(|v| v.row_id == class.id)
            .unwrap()
            .valid
    );
    transfer(&mut e);
    for n in &e.snapshot().pcb.nets {
        let r = physical::settings(e.snapshot(), n.id, Layer::TopCopper.bit());
        let power = matches!(n.name.as_str(), "VIN12" | "GND");
        assert_eq!(
            [
                Some(r.default_track_width),
                r.preferred_track_width,
                r.maximum_track_width
            ],
            if power {
                ["0.25", "0.5", "0.5"]
            } else {
                ["0.2", "0.25", "0.25"]
            }
            .map(|v| Some(mm(v))),
            "{}",
            n.name
        );
        assert_eq!(r.copper_clearance, mm("0.25"));
        assert_eq!(
            via::size(&r, r.default_track_width, via::SizeMode::Preferred).unwrap(),
            (mm("1"), mm("0.6"))
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let restored = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(restored.manifest.managed(), Some(true));
    e = Engine::new(restored);
    let mut policy = e.snapshot().pcb.board.routing.clone();
    policy.rules.push(Rule {
        name: "Local".into(),
        clearance: Some(eda_model::Microns::whole(300)),
        ..Default::default()
    });
    e.execute(
        e.revision(),
        Command::SetRoutingPolicy {
            policy: policy.clone(),
        },
    )
    .unwrap();
    let mut g = req::group(&rows[0]).unwrap();
    g.nets.pop();
    rows[0].value = serde_json::to_string(&g).unwrap();
    e.execute(e.revision(), Command::ReplaceRequirements { rows })
        .unwrap();
    transfer(&mut e);
    assert_eq!(e.snapshot().pcb.board.routing, policy);
}
#[test]
fn conflicts_collision_guard_and_atomicity() {
    let s = sample();
    let mut rows = tutorial(&s);
    let mut e = Engine::new(s.clone());
    let mut other = req::group(&rows[0]).unwrap();
    other.name = "Other".into();
    rows.push(other.row(Id::new_v4(), false));
    req::replace(&mut s.clone(), rows.clone()).unwrap();
    other.width[1] = Some(mm("0.4"));
    rows.last_mut().unwrap().value = serde_json::to_string(&other).unwrap();
    assert!(
        e.execute(
            e.revision(),
            Command::ReplaceRequirements { rows: rows.clone() }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    rows.pop();
    let mut invalid = rows.clone();
    invalid.last_mut().unwrap().value = "0".into();
    assert!(
        e.execute(e.revision(), Command::ReplaceRequirements { rows: invalid })
            .is_err()
    );
    e.execute(e.revision(), Command::ReplaceRequirements { rows })
        .unwrap();
    let p = eco::propose(e.snapshot(), e.revision());
    e.guard_requirements([true, true]);
    assert!(e.eco_warning().unwrap().contains("source and PCB"));
    e.guard_requirements([false; 2]);
    assert!(
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal: p,
                enabled_row_ids: vec![]
            }
        )
        .is_err()
    );
    transfer(&mut e);
    let mut policy = e.snapshot().pcb.board.routing.clone();
    policy.classes.push(NetClass {
        name: "Power".into(),
        nets: vec![e.snapshot().pcb.nets[0].id],
    });
    assert!(
        e.execute(e.revision(), Command::SetRoutingPolicy { policy })
            .is_err()
    );
}
#[test]
fn mode_and_migration() {
    let mut s = sample();
    s.manifest.set_workflow(false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let mut e = Engine::new(s);
    transfer(&mut e);
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(eda_format::project_io::load_project(&path).unwrap());
    let before = checks::drc(e.snapshot());
    let rev = e.revision();
    e.migrate_requirements(&path, rev).unwrap();
    assert_eq!(checks::drc(e.snapshot()), before);
    assert!(e.undo_tip().is_none());
    assert!(e.migrate_requirements(&path, e.revision()).is_err());
    assert_eq!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .manifest
            .managed(),
        Some(true)
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert!(eda_format::manifest::parse_project(&text.replace("managed", "other")).is_err());
}

#[test]
fn routed_copper_uses_transferred_widths_and_vias() {
    use eda_engine::{Coordinate, RouteLeg};
    let s = sample();
    let rows = tutorial(&s);
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::ReplaceRequirements { rows })
        .unwrap();
    transfer(&mut e);
    for (y, name) in [(3, "VIN12"), (6, "GND"), (9, "+5V")] {
        let id = e
            .snapshot()
            .pcb
            .nets
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .id;
        let settings = physical::settings(e.snapshot(), id, Layer::TopCopper.bit());
        let width = eda_engine::planning::route_width(&settings);
        assert_eq!(width, mm(if name == "+5V" { "0.25" } else { "0.5" }));
        let point = |x: i32| Coordinate {
            x: x.to_string(),
            y: y.to_string(),
            unit: Unit::Millimeter,
        };
        let command = Command::CommitRouteWithVias {
            radius_um: None,
            auto_neck: false,
            remove_antennas: false,
            loop_removal: Default::default(),
            walkaround: true,
            push_vias: false,
            push_obstacles: false,
            net_id: id,
            width: width.to_string(),
            width_unit: Unit::Native,
            legs: vec![
                RouteLeg {
                    width: None,
                    via: None,
                    layer: Layer::TopCopper,
                    vertices: vec![point(10), point(15)],
                },
                RouteLeg {
                    width: None,
                    via: None,
                    layer: Layer::BottomCopper,
                    vertices: vec![point(15), point(20)],
                },
            ],
        };
        e.execute(e.revision(), command).unwrap();
        let v = e.snapshot().pcb.vias.last().unwrap();
        assert_eq!((v.diameter, v.drill), (mm("1"), mm("0.6")));
        assert_eq!(e.snapshot().pcb.tracks.last().unwrap().width, width);
    }
    assert!(
        !checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_TRACK_WIDTH" || f.rule_id == "DRC_TRACK_WIDTH_MAX")
    );
    let mut s = e.snapshot().clone();
    s.pcb.tracks[0].width = 1;
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_TRACK_WIDTH")
    );
}

#[test]
fn splitting_a_member_blocks_transfer_and_safe_rename_keeps_class() {
    let mut s = sample();
    let mut rows = tutorial(&s);
    let names = req::nets(&s);
    let io = names.into_iter().find(|(_, n)| n == "IO_IN").unwrap().0;
    let mut group = req::group(&rows[0]).unwrap();
    group.nets.push(io);
    rows[0].value = serde_json::to_string(&group).unwrap();
    req::replace(&mut s, rows).unwrap();
    let labels = s
        .schematic
        .labels
        .iter()
        .filter(|l| l.name == "IO_IN")
        .map(|l| l.id)
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 2);
    let mut e = Engine::new(s);
    transfer(&mut e);
    let applied = e.snapshot().pcb.applied_constraints.clone();
    for (i, label_id) in labels.into_iter().enumerate() {
        e.execute(
            e.revision(),
            Command::SetNetLabel {
                label_id,
                name: Some("INPUT".into()),
                position: None,
            },
        )
        .unwrap();
        if i == 0 {
            assert!(
                eco::propose(e.snapshot(), e.revision())
                    .pending_count()
                    .is_err()
            );
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("split.edaproj");
            eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
            let recovered = eda_format::project_io::load_project(&path).unwrap();
            let config = eda_engine::release::Config {
                destination: root.path().join("release"),
                zip: false,
                sources: "Source".into(),
                sets: vec![],
            };
            let error =
                eda_engine::release::prepare(&recovered, &path, e.revision(), config, true, |_| {
                    Ok(())
                })
                .err()
                .unwrap();
            assert!(error.to_string().contains("membership changed"), "{error}");
        }
    }
    transfer(&mut e);
    assert_eq!(applied, e.snapshot().pcb.applied_constraints);
}
#[test]
fn rules_migration_preserves_disabled_partial_class_and_checks_disk() {
    let mut s = sample();
    s.manifest.set_workflow(false);
    let mut e = Engine::new(s);
    transfer(&mut e);
    let mut s = e.snapshot().clone();
    let id = s.pcb.nets[0].id;
    let policy = &mut s.pcb.board.routing;
    policy.classes.push(NetClass {
        name: "Local".into(),
        nets: vec![id],
    });
    for (disabled, value) in [(true, 800), (false, 600)] {
        policy.rules.push(Rule {
            name: format!("rule {value}"),
            class: Some("Local".into()),
            disabled,
            width: Some([None, Some(eda_model::Microns::whole(value)), None]),
            ..Default::default()
        });
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    s.manifest.revision += 1;
    eda_format::project_io::save_one(&path, &s, s.manifest.id).unwrap();
    assert!(e.migrate_requirements(&path, rev).is_err());
    assert_eq!(e.snapshot().manifest.managed(), Some(false));
    let mut e = Engine::new(s.clone());
    e.migrate_requirements(&path, e.revision()).unwrap();
    assert_eq!(e.snapshot().pcb, s.pcb);
    let settings = physical::settings(e.snapshot(), id, Layer::TopCopper.bit());
    assert_eq!(settings.preferred_track_width, Some(mm("0.6")));
    assert!(settings.maximum_track_width.is_none());
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn native_group_corruption_never_degrades_to_inheritance() {
    let mut s = sample();
    let rows = tutorial(&s);
    req::replace(&mut s, rows).unwrap();
    let mut e = Engine::new(s);
    transfer(&mut e);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let original = eda_format::project_io::load_project(&path).unwrap();
    for fault in 0..5 {
        let mut s = original.clone();
        let c = s
            .pcb
            .applied_constraints
            .iter_mut()
            .find(|c| c.rule_id == req::GROUP)
            .unwrap();
        let mut g = req::group(c).unwrap();
        match fault {
            0 => c.value = "bogus".into(),
            1 => c.rule_id = "UNSUPPORTED".into(),
            2 => {
                g.nets.push(Id::new_v4());
                c.value = serde_json::to_string(&g).unwrap();
            }
            3 => {
                let mut dup = c.clone();
                dup.id = Id::new_v4();
                s.pcb.applied_constraints.push(dup);
            }
            _ => {
                g.name = "Other".into();
                g.width[1] = Some(mm("0.4"));
                s.pcb.applied_constraints.push(g.row(Id::new_v4(), false));
            }
        }
        assert!(eda_format::project_io::save_all(&path, &s).is_err());
        assert!(eda_format::project_io::save_one(&path, &s, s.pcb.id).is_err());
        assert_eq!(
            eda_format::project_io::load_project(&path).unwrap(),
            original
        );
    }
}

#[test]
fn source_first_board_default_and_conflicting_local_rule() {
    let mut s = sample();
    let template = eda_engine::board_default::configuration(&s.pcb.board).unwrap();
    s.pcb = Default::default();
    s.manifest
        .documents
        .retain(|d| d.kind != eda_model::DocumentKind::Pcb);
    s.manifest.update_membership();
    let rows = tutorial(&s);
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::ReplaceRequirements { rows: rows.clone() },
    )
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("source.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(eda_format::project_io::load_project(&path).unwrap());
    e.add_pcb(&path, &template).unwrap();
    transfer(&mut e);
    let vin = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "VIN12")
        .unwrap()
        .id;
    let mut p = e.snapshot().pcb.board.routing.clone();
    p.rules.push(Rule {
        name: "Top".into(),
        layer: Some(Layer::TopCopper),
        net: Some(vin),
        width: Some([None, Some(eda_model::Microns::whole(450)), None]),
        ..Default::default()
    });
    e.execute(e.revision(), Command::SetRoutingPolicy { policy: p })
        .unwrap();
    let before = e.snapshot().clone();
    let id = req::nets(&before)
        .into_iter()
        .find(|(_, n)| n == "VIN12")
        .unwrap()
        .0;
    let mut edited = rows;
    let mut group = Group {
        name: "VIN12".into(),
        nets: vec![id],
        width: [None, None, Some(mm("0.4"))],
    };
    edited.push(group.row(id, true));
    assert!(
        e.execute(
            e.revision(),
            Command::ReplaceRequirements {
                rows: edited.clone()
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &before);
    group.width[1] = Some(mm("0.4"));
    edited.last_mut().unwrap().value = serde_json::to_string(&group).unwrap();
    e.execute(e.revision(), Command::ReplaceRequirements { rows: edited })
        .unwrap();
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    let err = e
        .execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("Top"), "{err}");
    assert_eq!(e.snapshot().pcb, before.pcb);
}

#[test]
fn one_owner_per_net_cell_and_unambiguous_class_identity() {
    let mut e = Engine::new(sample());
    transfer(&mut e);
    let s = e.snapshot();
    let id = s.pcb.nets.iter().find(|n| n.name == "VIN12").unwrap().id;
    let src = req::nets(s)
        .into_iter()
        .find(|(_, v)| v == "VIN12")
        .unwrap()
        .0;
    let mut rows = tutorial(s);
    let mut invalid = rows.clone();
    invalid[0].scope_id = s.manifest.id;
    assert!(req::replace(&mut s.clone(), invalid).is_err());
    rows.push(
        Group {
            name: "VIN12".into(),
            nets: vec![src],
            width: [None, Some(mm("0.45")), None],
        }
        .row(src, true),
    );
    rows.push(Constraint {
        id: Id::new_v4(),
        rule_id: WIDTH[1].into(),
        scope_kind: "net".into(),
        scope_id: id,
        value: "0.4".into(),
        unit: "mm".into(),
    });
    assert!(
        req::replace(&mut s.clone(), rows.clone())
            .unwrap_err()
            .to_string()
            .contains("Duplicate legacy")
    );
    rows.last_mut().unwrap().rule_id = WIDTH[0].into();
    e.execute(e.revision(), Command::ReplaceRequirements { rows })
        .unwrap();
    transfer(&mut e);
    let r = physical::settings(e.snapshot(), id, Layer::TopCopper.bit());
    assert_eq!(
        (r.default_track_width, r.preferred_track_width),
        (mm("0.4"), Some(mm("0.45")))
    );
}

#[test]
fn implicit_bounds_and_via_preference_are_checked_before_commit() {
    let mut s = sample();
    let rows = tutorial(&s);
    let mut preferred = rows.iter().find(|c| c.rule_id == WIDTH[1]).unwrap().clone();
    preferred.value = "0.01".into();
    assert!(req::replace(&mut s, vec![preferred]).is_err());
    assert_eq!(
        req::inherited_minimum(&s, "VIN12", Some(mm("0.2"))),
        mm("0.2")
    );
    s.manifest.extensions.insert(
        "extension.legacy_power_width".into(),
        [("version".into(), "1".into())].into(),
    );
    assert_eq!(
        req::inherited_minimum(&s, "VIN12", Some(mm("0.2"))),
        mm("0.5")
    );
    s.manifest.extensions.remove("extension.legacy_power_width");
    req::replace(&mut s, rows).unwrap();
    let mut e = Engine::new(s);
    transfer(&mut e);
    let before = e.snapshot().clone();
    let mut policy = before.pcb.board.routing.clone();
    policy.rules.push(Rule {
        name: "Via".into(),
        diameter: Some([None, Some(eda_model::Microns::whole(500)), None]),
        ..Default::default()
    });
    assert!(
        e.execute(e.revision(), Command::SetRoutingPolicy { policy })
            .is_err()
    );
    assert_eq!(&before, e.snapshot());
}

#[test]
fn altered_class_cannot_be_smuggled_through_eco() {
    let mut s = sample();
    let rows = tutorial(&s);
    req::replace(&mut s, rows).unwrap();
    let mut e = Engine::new(s.clone());
    let mut proposal = eco::propose(e.snapshot(), e.revision());
    for row in &mut proposal.rows {
        if let eco::EcoOperation::UpsertConstraint { constraint: c } = &mut row.operation
            && let Some(mut g) = req::group(c)
        {
            g.width[1] = Some(mm("0.35"));
            c.value = serde_json::to_string(&g).unwrap();
        }
    }
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    assert!(
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    transfer(&mut e);
}

#[test]
fn migration_rechecks_every_saved_body_and_revision_capacity() {
    for case in 0..3 {
        let mut s = sample();
        s.manifest.set_workflow(false);
        if case == 2 {
            s.manifest.revision = u64::MAX;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Check.edaproj");
        eda_format::project_io::save_all(&path, &s).unwrap();
        let mut e = Engine::new(s.clone());
        if case == 0 {
            s.manifest.extensions.insert(
                "extension.example".into(),
                [("test".into(), "1".into())].into(),
            );
        }
        if case == 1 {
            s.schematic.sheets[0].name = "External change".into();
        }
        eda_format::project_io::save_all(&path, &s).unwrap();
        let external = eda_format::project_io::load_project(&path).unwrap();
        assert!(e.migrate_requirements(&path, e.revision()).is_err());
        assert_eq!(e.snapshot().manifest.managed(), Some(false));
        assert_eq!(
            external,
            eda_format::project_io::load_project(&path).unwrap()
        );
    }
}

#[test]
fn source_groups_reject_pcb_only_members_before_eco() {
    let mut e = Engine::new(sample());
    transfer(&mut e);
    let mut s = e.snapshot().clone();
    s.schematic.labels.clear();
    let pcb = s.pcb.nets.iter().find(|n| n.name == "IO_IN").unwrap().id;
    assert!(!req::nets(&s).values().any(|n| n == "IO_IN"));
    let mut e = Engine::new(s);
    for single in [true, false] {
        let group = Group {
            name: "Input".into(),
            nets: vec![pcb],
            width: [Some(mm("0.5")), None, None],
        };
        let rows = vec![group.row(if single { pcb } else { Id::new_v4() }, single)];
        let rev = e.revision();
        assert!(
            e.execute(rev, Command::ReplaceRequirements { rows })
                .is_err()
        );
        assert_eq!(e.revision(), rev);
    }
}

#[test]
fn transferred_limits_guard_preview_and_commit_without_local_rules() {
    use eda_engine::{Coordinate, commands::preview_route_tracks};
    for scope in ["net", "source_net", "class"] {
        for (slot, bad) in [(0, "0.501"), (2, "0.499")] {
            let mut e = Engine::new(sample());
            transfer(&mut e);
            let net_id = e
                .snapshot()
                .pcb
                .nets
                .iter()
                .find(|n| n.name == "IO_IN")
                .unwrap()
                .id;
            let src = req::nets(e.snapshot())
                .into_iter()
                .find(|(_, n)| n == "IO_IN")
                .unwrap()
                .0;
            let point = |x: &str| Coordinate {
                x: x.into(),
                y: "6".into(),
                unit: Unit::Millimeter,
            };
            let route = Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id,
                layer: Layer::TopCopper,
                width: "0.5".into(),
                width_unit: Unit::Millimeter,
                vertices: vec![point("10"), point("15")],
            };
            let set = |e: &mut Engine, value: &str| {
                let mut width = [None; 3];
                width[slot] = Some(mm(value));
                let row = match scope {
                    "net" => Constraint {
                        id: Id::new_v4(),
                        scope_kind: "net".into(),
                        scope_id: net_id,
                        rule_id: WIDTH[slot].into(),
                        unit: "mm".into(),
                        value: value.into(),
                    },
                    _ => Group {
                        name: "Inputs".into(),
                        nets: vec![src],
                        width,
                    }
                    .row(
                        if scope == "class" { Id::new_v4() } else { src },
                        scope == "source_net",
                    ),
                };
                e.execute(
                    e.revision(),
                    Command::ReplaceRequirements { rows: vec![row] },
                )
                .unwrap();
                transfer(e);
            };
            set(&mut e, bad);
            let rev = e.revision();
            assert!(preview_route_tracks(e.snapshot(), route.clone()).is_err());
            assert!(e.execute(rev, route.clone()).is_err());
            assert_eq!(e.revision(), rev);
            set(&mut e, "0.5");
            assert_eq!(
                preview_route_tracks(e.snapshot(), route.clone()).unwrap().1[0].width,
                mm("0.5")
            );
            e.execute(e.revision(), route).unwrap();
            let track = e.snapshot().pcb.tracks.last().unwrap().clone();
            let hit = |e: &Engine| {
                checks::drc(e.snapshot())
                    .iter()
                    .any(|f| f.rule_id == WIDTH[slot] && f.object_ids.contains(&track.id))
            };
            assert!(!hit(&e));
            set(&mut e, bad);
            assert!(hit(&e));
            assert!(
                eda_engine::reporting::unavailable(
                    e.snapshot(),
                    &checks::constraints(e.snapshot()),
                    WIDTH[slot]
                )
                .is_none()
            );
            e.execute(e.revision(), Command::ReplaceRequirements { rows: vec![] })
                .unwrap();
            transfer(&mut e);
            assert!(!hit(&e));
            assert!(e.snapshot().pcb.tracks.contains(&track));
        }
    }
}
