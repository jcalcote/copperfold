//! KiCad CLI XML and SPICE controls from the M8K2 review, reproduced on
//! disposable copies of the project-owned two-resistor fixture.
use eda_engine::{
    Command, Engine, assembly, checks, connectivity, directives::analyze, eco,
    kicad_project::convert_project, simulation,
};
use eda_model::{Id, Point, ProjectState, directives::Kind};
use std::fs;
const BASE: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
const AREA: &str = "(rule_area(polyline(pts(xy 48 45)(xy 58 45)(xy 58 55)(xy 48 55))(stroke(width 0.2)(type dash))(fill(type none))))";
const DIRECT: &str = r#"(directive_label "" (shape diamond)(at 68 50.8 90)(length 2.54)(property "Netclass" "FAST"(at 69 47.8 0)(effects(font(size 1 1)))))"#;
fn fixture(extra: &str, project: bool) -> anyhow::Result<ProjectState> {
    source(extra, project, None)
}
fn source(extra: &str, project: bool, default_rule: Option<bool>) -> anyhow::Result<ProjectState> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Pair.kicad_sch");
    fs::write(
        &file,
        format!("{}{extra})", BASE.trim().strip_suffix(')').unwrap()),
    )?;
    if !project {
        return Ok(convert_project(&file)?.0);
    }
    fs::write(
        file.with_extension("kicad_pcb"),
        include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb"),
    )?;
    let mut settings: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/kicad_buses/Pair.kicad_pro"))?;
    settings["text_variables"] = serde_json::json!({"VAR":"QUIET"});
    settings["net_settings"]["classes"].as_array_mut().unwrap().extend(serde_json::json!([{"name":"FAST","priority":4,"track_width":0.35,"clearance":0.38},{"name":"QUIET","priority":3,"track_width":0.44}]).as_array().unwrap().clone());
    if let Some(explicit) = default_rule {
        let classes = settings["net_settings"]["classes"].as_array_mut().unwrap();
        let fast = classes.iter_mut().find(|c| c["name"] == "FAST").unwrap();
        for (k, v) in [
            ("via_diameter", 0.9),
            ("via_drill", 0.4),
            ("microvia_diameter", 0.35),
            ("microvia_drill", 0.15),
            ("diff_pair_width", 0.35),
            ("diff_pair_gap", 0.3),
            ("bus_width", 0.3),
            ("wire_width", 0.2),
        ] {
            fast[k] = v.into();
        }
        fs::write(
            file.with_extension("kicad_dru"),
            r#"(version 1)
(rule "Only Default" (condition "A.inNetClass('Default')") (constraint clearance (min 2mm)))"#,
        )?;
        if explicit {
            let pcb = file.with_extension("kicad_pcb");
            let text = fs::read_to_string(&pcb)?
                .replacen(
                    r#"(net 1 "LINK")"#,
                    r#"(net 1 "LINK")(net 2 "Data")(net 3 "DATA")"#,
                    1,
                )
                .replacen(r#""F.Paste") )"#, r#""F.Paste")(net 2 "Data"))"#, 1)
                .replacen(r#""F.Paste") )"#, r#""F.Paste")(net 3 "DATA"))"#, 1);
            fs::write(&pcb, text)?;
        }
    }
    fs::write(file.with_extension("kicad_pro"), settings.to_string())?;
    Ok(convert_project(&file.with_extension("kicad_pro"))?.0)
}
fn reopen(s: &ProjectState) -> ProjectState {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("Pair.cfproj");
    eda_format::project_io::save_all(&p, s).unwrap();
    eda_format::project_io::load_project(&p).unwrap()
}
fn apply(e: &mut Engine) -> Id {
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert!(
        !proposal.rows.is_empty() && proposal.rows.iter().all(|r| r.valid),
        "{proposal:?}"
    );
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    let id = e
        .execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    id
}
#[test]
fn exact_and_repeated_fields_are_not_electrical() {
    let baseline = fixture("", false).unwrap();
    let wires = |s: &ProjectState| {
        connectivity::compile(s)
            .into_iter()
            .map(|n| (n.names, n.pins.len()))
            .collect::<std::collections::BTreeSet<_>>()
    };
    for key in [
        "Netclass",
        "Net Class",
        "netclass",
        "ClassName",
        "NetClass",
        "NETCLASS",
    ] {
        let s = fixture(&DIRECT.replace("Netclass", key), false).unwrap();
        assert_eq!(
            analyze(&s).nets.contains_key("FAST"),
            matches!(key, "Netclass" | "Net Class")
        );
        assert_eq!(wires(&s), wires(&baseline))
    }
    let text = DIRECT.replace("directive_label", "netclass_flag").replace(
        "(property",
        r#"(property "Netclass" "SECOND"(at 61 44 0)(hide yes))(property"#,
    );
    let s = reopen(&fixture(&text, false).unwrap());
    assert_eq!(analyze(&s).nets.len(), 2);
    assert!(
        analyze(&fixture(&DIRECT.replace("FAST", "FAST,QUIET"), false).unwrap())
            .nets
            .contains_key("FAST,QUIET")
    );
    assert!(
        fixture(
            &AREA.replace("(xy 58 45)(xy 58 55)", "(xy 58 55)(xy 58 45)"),
            false
        )
        .is_err()
    );
}
#[test]
fn transfer_selective_reopen_priority_and_withdrawal() {
    let area_label = DIRECT.replace("68 50.8", "48 48").replace(
        "(property",
        r#"(property "Component Class" "SUPPLY"(at 49 43 0))(property"#,
    );
    let mut s = fixture(
        &format!("{AREA}{area_label}{}", DIRECT.replace("FAST", "QUIET")),
        true,
    )
    .unwrap();
    let fast = s
        .pcb
        .board
        .routing
        .classes
        .iter_mut()
        .find(|c| c.name == "FAST")
        .unwrap();
    let manual = s.pcb.nets.iter().find(|n| n.name == "DATA").unwrap().id;
    fast.nets.push(manual);
    let mut e = Engine::new(s);
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 3);
    let enabled_row_ids = vec![proposal.rows[0].id];
    let stale = proposal.clone();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    assert!(eco::verify(e.snapshot(), &stale).is_err());
    let id = apply(&mut e);
    e.execute(e.revision(), Command::Undo { transaction_id: id })
        .unwrap();
    e.execute(e.revision(), Command::Redo { transaction_id: id })
        .unwrap();
    let s = reopen(e.snapshot());
    let p = &s.pcb.board.routing;
    assert_eq!(p.component_classes["SUPPLY"].len(), 1);
    let effective = |s: &ProjectState| {
        let link = s.pcb.nets.iter().find(|n| n.name == "LINK").unwrap();
        let v = checks::physical::resolve(s, link.id, 1, &checks::constraints(s));
        (v.sizes[0][1].unwrap().mm(), v.gap.mm())
    };
    assert_eq!(effective(&s), (0.44, 0.38));
    let mut e = Engine::new(s.clone());
    let mut forged = p.clone();
    forged
        .classes
        .iter_mut()
        .find(|c| c.name == "FAST")
        .unwrap()
        .nets
        .clear();
    assert!(
        e.execute(e.revision(), Command::SetRoutingPolicy { policy: forged })
            .is_err()
    );
    let mut o = s.manifest.bus_options();
    o.user_components = false;
    o.user_nets = false;
    o.ignore_nets = true;
    let mut mask = s.clone();
    mask.manifest.set_bus_options(&o);
    let mut e = Engine::new(mask);
    apply(&mut e);
    assert_eq!(effective(e.snapshot()), (0.44, 0.38));
    assert!(e.snapshot().pcb.board.routing.component_classes.is_empty());
    let mut mask = e.snapshot().clone();
    o.ignore_nets = false;
    mask.manifest.set_bus_options(&o);
    let mut e = Engine::new(mask);
    apply(&mut e);
    assert_eq!(effective(e.snapshot()), (0.25, 0.2));
    assert_eq!(
        e.snapshot()
            .pcb
            .board
            .routing
            .classes
            .iter()
            .find(|c| c.name == "FAST")
            .unwrap()
            .nets,
        [manual]
    );
}
#[test]
fn overlapping_exclusions_never_mutate_explicit_flags() {
    let flags = |flags: &str| format!("{}{flags})", AREA.strip_suffix(')').unwrap());
    let s = fixture(
        &format!(
            "{}{}",
            flags("(in_bom no)(on_board no)(dnp yes)(exclude_from_sim yes)"),
            flags("(in_bom no)")
        ),
        false,
    )
    .unwrap();
    let id = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .physical_id();
    assert!(analyze(&s).exclusions[&id].simulation);
    assert!(!simulation::catalog(&s).contains_key("R1"));
    assert!(simulation::catalog(&s).contains_key("R2"));
    assert!(!assembly::bom_csv(&s).contains("R1"));
    let mut d = s.schematic.sheets[0].directives[0].clone();
    if let Kind::Blanket(b) = &mut d.kind {
        b.collapsed = true
    }
    let mut e = Engine::new(s);
    let id_edit = e
        .execute(e.revision(), Command::SetDirective { directive: d })
        .unwrap()
        .transaction_id
        .unwrap();
    let s = reopen(e.snapshot());
    let x = analyze(&s).exclusions[&id];
    assert!(x.bom && !x.dnp && !x.board && !x.simulation);
    assert!(simulation::catalog(&s).contains_key("R1"));
    assert!(
        s.schematic
            .components
            .iter()
            .all(|c| !c.part_options.exclude_from_bom)
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: id_edit,
        },
    )
    .unwrap();
    assert!(!simulation::catalog(e.snapshot()).contains_key("R1"));
}
#[test]
fn crossing_boundary_and_marker_move() {
    let area = AREA.replace("48 ", "60 ").replace("58 ", "66 ");
    let marker = DIRECT.replace("68 50.8", "60 48");
    let mut s = fixture(&format!("{area}{marker}"), false).unwrap();
    assert!(analyze(&s).nets["FAST"].contains("LINK"));
    let near = fixture(
        &format!("{area}{}", marker.replace("60 48", "60.001 48")),
        false,
    )
    .unwrap();
    assert!(analyze(&near).nets.is_empty());
    s.schematic.sheets[0].directives[0].source = None;
    assert!(analyze(&s).nets.is_empty());
    let mut d = s.schematic.sheets[0].directives[0].clone();
    let before = s.schematic.sheets[0].directives[1].origin();
    d.translate(Point::new(-4_000_000, 0));
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::SetDirective { directive: d })
        .unwrap();
    let after = e.snapshot().schematic.sheets[0].directives[1].origin();
    assert_eq!(after.x, before.x - 4_000_000);
    assert!(analyze(e.snapshot()).nets["FAST"].contains("LINK"));
}
#[test]
fn class_source_and_native_names_expand_independently() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Pair.kicad_sch");
    let text=BASE.replace(r#"(property "Reference" "R")"#,r#"(property "Reference" "R")(property "Component Class" "LIB")"#)
 .replace(r#"(property "Reference" "R1")"#,r#"(property "Reference" "R1")(property "ClassName" "INERT")(property "Component Class" "${VALUE}"(at 51 48 0))"#)
 .replace(r#"(property "Reference" "R2")"#,r#"(property "Reference" "R2")(property "Component Class" "SUPPLY,CTRL")"#);
    fs::write(&file, text).unwrap();
    let mut s = convert_project(&file).unwrap().0;
    let m = analyze(&s);
    assert!(m.components.contains_key("1k") && m.components.contains_key("SUPPLY,CTRL"));
    assert!(!m.components.contains_key("INERT") && !m.components.contains_key("LIB"));
    let r = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    r.value = "2k".into();
    let id = r.id;
    let mut options = r.part_options.clone();
    options.class_name = "SUPPLY,CTRL".into();
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::SetPartOptions {
            component_id: id,
            options,
        },
    )
    .unwrap();
    let m = analyze(&reopen(e.snapshot()));
    for key in ["SUPPLY", "CTRL", "2k", "SUPPLY,CTRL"] {
        assert!(m.components.contains_key(key), "{m:?}");
    }
    assert!(!m.components.contains_key("1k"));
}
#[test]
fn area_effects_follow_board_and_model_outputs() {
    let mut e = Engine::new(fixture(AREA, true).unwrap());
    let include_no_bom = |s: &ProjectState| {
        let pick = eda_engine::export::DirectReport {
            generator: eda_model::outputs::Generator::PickPlace,
            report: eda_model::outputs::Report {
                no_bom: true,
                ..Default::default()
            },
            flags: vec![],
            variant: None,
        };
        assembly::pick_place(&pick.snapshot(s).unwrap())
    };
    let board = e.snapshot().pcb.clone();
    assert!(assembly::pick_place(e.snapshot()).contains("R1"));
    assert!(include_no_bom(e.snapshot()).contains("R1"));
    let mut d = e.snapshot().schematic.sheets[0].directives[0].clone();
    if let Kind::Blanket(b) = &mut d.kind {
        b.exclude.board = true;
        b.exclude.simulation = true;
    }
    e.execute(
        e.revision(),
        Command::SetDirective {
            directive: d.clone(),
        },
    )
    .unwrap();
    assert!(!assembly::pick_place(e.snapshot()).contains("R1"));
    let direct = include_no_bom(&reopen(e.snapshot()));
    assert!(!direct.contains("R1") && direct.contains("R2"));
    assert_eq!(e.snapshot().pcb, board);
    assert!(assembly::bom_csv(e.snapshot()).contains("R1"));
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert!(
        proposal
            .rows
            .iter()
            .any(|r| matches!(r.operation, eco::EcoOperation::RemoveComponent { .. }))
    );
    assert_eq!(e.snapshot().pcb.components.len(), 2);
    assert_eq!(
        simulation::catalog(e.snapshot()).keys().collect::<Vec<_>>(),
        ["R2"]
    );
    d.translate(Point::new(20_000_000, 0));
    e.execute(e.revision(), Command::SetDirective { directive: d })
        .unwrap();
    assert!(assembly::pick_place(e.snapshot()).contains("R1"));
    assert!(include_no_bom(e.snapshot()).contains("R1"));
    assert_eq!(e.snapshot().pcb, board);
    assert_eq!(simulation::catalog(e.snapshot()).len(), 2);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn collisions_block_both_candidates_and_can_be_resolved_in_stages() {
    let text = format!("{DIRECT}{}", DIRECT.replace("FAST", "fast"));
    let s = fixture(&text, true).unwrap();
    let e = Engine::new(s);
    let plan = eco::propose(e.snapshot(), e.revision());
    assert_eq!(plan.rows.len(), 2);
    assert!(plan.rows.iter().all(|r| !r.valid));

    let mut e = Engine::new(fixture(&DIRECT.replace("FAST", "SPECIAL"), true).unwrap());
    apply(&mut e);
    let mut d = e.snapshot().schematic.sheets[0].directives[0].clone();
    if let Kind::Set(p) = &mut d.kind {
        p.fields[0].value = "Special".into()
    }
    e.execute(e.revision(), Command::SetDirective { directive: d })
        .unwrap();
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids: Vec<_> = proposal
        .rows
        .iter()
        .filter(|r| r.valid)
        .map(|r| r.id)
        .collect();
    assert_eq!(enabled_row_ids.len(), 1);
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    apply(&mut e);
    assert!(
        e.snapshot()
            .pcb
            .board
            .routing
            .user_classes
            .contains_key("Special")
    );
    assert!(
        !e.snapshot()
            .pcb
            .board
            .routing
            .user_classes
            .contains_key("SPECIAL")
    );
}

#[test]
fn source_context_expands_offline_and_blocks_unresolved_transfer() {
    for (key, expected) in [
        ("SHEETNAME", "Root"),
        ("FILENAME", "Pair.kicad_sch"),
        ("PROJECTNAME", "Pair"),
        ("NET_NAME", "/LINK"),
        ("SHORT_NET_NAME", "LINK"),
        ("SHEETPATH", "/"),
        ("R1:VALUE", "1k"),
        ("bcf23f73-767f-4a02-97d2-c6a70ad58f01:Value", "1k"),
        ("VAR", "QUIET"),
        ("var", "${var}"),
    ] {
        let text = DIRECT.replace("FAST", &format!("C_${{{key}}}_X"));
        let s = reopen(&fixture(&text, true).unwrap());
        let m = analyze(&s);
        assert!(
            m.nets.contains_key(&format!("C_{expected}_X")),
            "{key} {m:?}"
        );
        if key == "var" {
            assert!(!m.warnings.is_empty());
            let e = Engine::new(s);
            assert!(
                eco::propose(e.snapshot(), e.revision())
                    .rows
                    .iter()
                    .any(|r| !r.valid)
            );
        }
    }
    let loose = fixture(&DIRECT.replace("FAST", "C_${PROJECTNAME}_X"), false).unwrap();
    assert!(analyze(&loose).nets.contains_key("C__X"));
    let global = fixture(
        &DIRECT
            .replace("68 50.8", "48.26 50.8")
            .replace("FAST", "${NET_NAME}"),
        false,
    )
    .unwrap();
    assert!(analyze(&global).nets.contains_key("Data"));
    let mut s = reopen(&fixture(&DIRECT.replace("FAST", "${R1:VALUE}"), false).unwrap());
    s.schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap()
        .value = "2k".into();
    assert!(analyze(&s).nets.contains_key("2k"));
}

#[test]
fn duplicate_source_component_class_is_an_ordinary_field() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Pair.kicad_sch");
    fs::write(&file,BASE.replace(r#"(property "Reference" "R1")"#,r#"(property "Reference" "R1")(property "Component Class" "FIRST"(at 50 55 0))(property "Component Class" "SECOND"(at 50 56 0))"#)).unwrap();
    let s = reopen(&convert_project(&file).unwrap().0);
    let m = analyze(&s);
    assert!(m.components.contains_key("FIRST"));
    assert!(!m.components.contains_key("SECOND"));
    let c = s
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap();
    assert!(
        c.part_options
            .fields
            .iter()
            .any(|f| f.name == "Component Class_1" && f.value == "SECOND")
    );
}

#[test]
fn omitted_owner_paste_cannot_widen_at_crossing() {
    use eda_engine::schematic_selection::{Block, Transform};
    let s = fixture(&format!("{AREA}{DIRECT}"), false).unwrap();
    let mut d = s.schematic.sheets[0].directives[1].clone();
    d.source = None;
    d.id = Id::nil();
    if let Kind::Set(p) = &mut d.kind {
        p.target = Some(s.schematic.wires[0].id);
        p.fields[0].value = "NEW".into();
    }
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::SetDirective { directive: d })
        .unwrap();
    let d = e.snapshot().schematic.sheets[0].directives.last().unwrap();
    let paste = Command::PasteSchematicSelection {
        block: Box::new(Block::capture(e.snapshot(), &[d.id]).unwrap()),
        sheet_id: d.sheet_id,
        transform: Transform {
            anchor: d.origin(),
            destination: Point::new(22834646, 20_000_000),
            rotation: 0,
        },
        reset_designators: false,
    };
    let before = e.revision();
    assert!(e.execute(before, paste).is_err());
    assert_eq!(e.revision(), before);
    assert_eq!(analyze(e.snapshot()).nets["NEW"].len(), 1);
}

#[test]
fn native_blanket_cannot_exclude_components() {
    let s = fixture(AREA, false).unwrap();
    let mut d = s.schematic.sheets[0].directives[0].clone();
    d.id = Id::nil();
    d.source = None;
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::SetDirective { directive: d })
        .unwrap();
    let mut d = e.snapshot().schematic.sheets[0].directives[1].clone();
    if let Kind::Blanket(b) = &mut d.kind {
        b.exclude.board = true
    }
    assert!(!d.valid());
    assert!(
        e.execute(
            e.revision(),
            Command::SetDirective {
                directive: d.clone()
            }
        )
        .is_err()
    );
    d.id = Id::nil();
    assert!(
        e.execute(e.revision(), Command::SetDirective { directive: d })
            .is_err()
    );
}

#[test]
fn imported_pin_and_field_margins_match_source_intersections() {
    for (x, y, hit) in [
        (53.72, 49., true),
        (53.73, 49., false),
        (50., 54.80, true),
        (50., 54.81, false),
    ] {
        let area = format!(
            "(rule_area(polyline(pts(xy {x} {y})(xy {} {y})(xy {} {})(xy {x} {}))(stroke(width 0.2)(type dash))(fill(type none)))(in_bom no))",
            x + 0.1,
            x + 0.1,
            y + 0.1,
            y + 0.1
        );
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Pair.kicad_sch");
        let source = BASE
            .replace(
                r#"(property "Reference" "R1")"#,
                r#"(property "Reference" "R1"(at 50.8 48 0)(effects(font(size 1 1))))"#,
            )
            .replacen(
                r#"(property "Value" "1k")"#,
                r#"(property "Value" "1k"(at 50.8 54 0)(effects(font(size 1 1))))"#,
                1,
            );
        fs::write(
            &file,
            format!("{}{area})", source.trim().strip_suffix(')').unwrap()),
        )
        .unwrap();
        let s = convert_project(&file).unwrap().0;
        assert_eq!(!analyze(&s).exclusions.is_empty(), hit, "{x} {y}");
    }
}

#[test]
fn default_fallback_tracks_reviewed_membership_for_every_source_net() {
    let directives = format!(
        "{AREA}{}{}",
        DIRECT.replace("68 50.8", "48 48"),
        DIRECT.replace("FAST", "QUIET")
    );
    let gaps = |s: &ProjectState| {
        ["LINK", "Data", "DATA"].map(|name| {
            let net = s.pcb.nets.iter().find(|n| n.name == name).unwrap();
            checks::physical::resolve(s, net.id, 1, &checks::constraints(s))
                .gap
                .mm()
        })
    };
    for explicit in [true, false] {
        let s = source(&directives, true, Some(explicit)).unwrap();
        assert_eq!(gaps(&s), [2.; 3]);
        let mut e = Engine::new(s);
        apply(&mut e);
        let mut s = reopen(e.snapshot());
        assert_eq!(gaps(&s), [0.38, 0.38, 2.]);
        let mut settings = s.manifest.bus_options();
        settings.user_nets = false;
        s.manifest.set_bus_options(&settings);
        let mut e = Engine::new(s);
        apply(&mut e);
        assert_eq!(gaps(&reopen(e.snapshot())), [2.; 3]);
    }
}

#[test]
fn validate_detects_detached_directive_until_reattached() {
    let mut s = fixture(DIRECT, true).unwrap();
    for (offset, detached) in [(100_000_000, true), (-100_000_000, false)] {
        let d = &mut s.schematic.sheets[0].directives[0];
        let Kind::Set(p) = &mut d.kind else { panic!() };
        p.position.y += offset;
        let id = d.id;
        assert_eq!(
            checks::validate_circuit(&s)
                .iter()
                .any(|f| f.rule_id == "ERC_DIRECTIVE" && f.object_ids.contains(&id)),
            detached
        );
    }
}
