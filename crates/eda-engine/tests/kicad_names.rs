//! M8H. Source fixtures are project-owned Pair and nested Dual variants.
use eda_engine::{
    Command, Engine, connectivity, eco, filter,
    kicad_project::convert_project,
    publishing::{LabelCaption, Print, schematic_page},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, ProjectState};
use std::{fs, path::Path};

const PAIR: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
const BOARD: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb");
const PROJECT: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro");
fn reopen(state: &ProjectState) -> anyhow::Result<ProjectState> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(format!("{}.cfproj", state.manifest.name));
    save_all(&path, state)?;
    Ok(load_project(&path)?)
}
fn pair(text: &str) -> anyhow::Result<ProjectState> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Pair.kicad_sch");
    fs::write(&path, text)?;
    Ok(convert_project(&path)?.0)
}
fn contacts(s: &ProjectState, name: &str) -> Vec<String> {
    let nets = connectivity::compile(s);
    let mut pins = nets
        .iter()
        .filter(|n| n.names == [name])
        .flat_map(|n| &n.pins)
        .map(|p| {
            let c = s
                .schematic
                .components
                .iter()
                .find(|c| c.id == p.component_id)
                .unwrap();
            format!("{}.{}", c.designator, p.number)
        })
        .collect::<Vec<_>>();
    pins.sort();
    pins
}

#[test]
fn exact_signals_decode_once_and_preserve_literal_text() -> anyhow::Result<()> {
    for (raw, decoded) in [
        ("P{slash}Q", "P/Q"),
        ("P{brace}slash}Q", "P/Q"),
        ("~/", "~{slash}"),
        ("_/", "_{slash}"),
        ("^/", "^{slash}"),
        ("$/", "${slash}"),
        ("~{P{slash}Q}", "~{P/Q}"),
        ("P{space}Q", "P Q"),
        ("{space}", " "),
        ("P{brace}Q", "P{Q"),
        ("P{quote}Q", "P'Q"),
        ("P{dollar}Q", "P$Q"),
        ("X{dollar}{slash}Q", "X${slash}Q"),
        ("X{dollar}/Q", "X${slash}Q"),
        ("A[0..4]", "A[0..4]"),
        ("P{return}Q", "PQ"),
        ("P{tab}Q", "P\tQ"),
        ("~{slash}", "~{slash}"),
        ("P{colon}Q", "P:Q"),
        ("A[3{colon}0]", "A[3:0]"),
        ("A[foo:bar]", "A[foo:bar]"),
        ("A[3:0]_N", "A[3:0]_N"),
        ("A[3..0]", "A[3..0]"),
        ("A[3..0]_N", "A[3..0]_N"),
        ("~{A[3..0]}", "~{A[3..0]}"),
        ("@A{B:C}", "@A{B:C}"),
        ("P{backslash}Q", r"P\Q"),
        ("P{dblquote}Q", "P\"Q"),
        ("P{lt}Q", "P<Q"),
        ("P{gt}Q", "P>Q"),
        ("P{bar}Q", "P|Q"),
        ("P{comma}Q", "P,Q"),
        ("{space}µ{slash}Δ{space}", " µ/Δ "),
        ("P{slash", "P{slash"),
        ("~{}", "~{}"),
        (
            "P{dot}{dash}{question}{asterisk}",
            "P{dot}{dash}{question}{asterisk}",
        ),
    ] {
        let text = PAIR
            .replace("\"Data\"", &format!("\"{raw}\""))
            .replace("\"DATA\"", &serde_json::to_string(decoded)?);
        let state = reopen(&pair(&text)?)?;
        assert!(state.manifest.exact_names());
        assert_eq!(contacts(&state, decoded), ["R1.1", "R2.2"], "{raw}");
        assert_eq!(contacts(&state, "LINK"), ["R1.2", "R2.1"]);
    }
    let separate = pair(
        &PAIR
            .replace("Data", "P{brace}space}")
            .replace("DATA", "P{space}"),
    )?;
    assert_eq!(contacts(&separate, "P{space}"), ["R1.1"]);
    assert_eq!(contacts(&separate, "P "), ["R2.2"]);
    let paired_slashes = pair(&PAIR.replace("Data", "X{dollar}/Q").replace("DATA", "X$/Q"))?;
    assert_eq!(contacts(&paired_slashes, "X${slash}Q"), ["R1.1", "R2.2"]);
    let dollar = pair(
        &PAIR
            .replace("Data", "X{dollar}{space}Q")
            .replace("DATA", "X${space}Q"),
    )?;
    assert_eq!(contacts(&dollar, "X$ Q"), ["R1.1"]);
    assert_eq!(contacts(&dollar, "X${space}Q"), ["R2.2"]);
    for bad in ["", "{return}"] {
        let error = format!("{:#}", pair(&PAIR.replace("Data", bad)).err().unwrap());
        assert!(
            error.contains("Pair.kicad_sch") && error.contains("rescan"),
            "{error}"
        );
    }
    Ok(())
}

#[test]
fn case_and_local_global_links_have_separate_native_controls() -> anyhow::Result<()> {
    let mut state = reopen(&pair(PAIR)?)?;
    assert_eq!(contacts(&state, "Data"), ["R1.1"]);
    assert_eq!(contacts(&state, "DATA"), ["R2.2"]);
    assert_eq!(
        filter::matching(&state, state.schematic.id, "IsNetLabel And Name = 'Data'")
            .unwrap()
            .len(),
        1
    );
    state
        .manifest
        .extensions
        .remove("extension.schematic_connectivity");
    let previous = reopen(&state)?;
    assert!(!previous.manifest.exact_names());
    assert!(connectivity::compile(&previous).iter().any(|n| {
        n.pins.len() == 2
            && n.pins
                .iter()
                .any(|p| p.number == "1" && p.component_id == state.schematic.components[0].id)
    }));
    let local = PAIR.replace("global_label \"DATA\"", "label \"Data\"");
    assert_eq!(contacts(&pair(&local)?, "Data"), ["R1.1", "R2.2"]);
    Ok(())
}

#[test]
fn negation_is_electrical_but_explicit_overline_is_graphical() -> anyhow::Result<()> {
    let state = pair(&PAIR.replace("Data", "~{A}_B").replace("DATA", "A_B"))?;
    assert_eq!(contacts(&state, "~{A}_B"), ["R1.1"]);
    assert_eq!(contacts(&state, "A_B"), ["R2.2"]);
    let label = &state.schematic.labels[0];
    let id = label.id;
    let c = LabelCaption::new(&state, label);
    assert_eq!(c.text, "A_B");
    assert_eq!(c.bars, LabelCaption::signal("~{A}").bars);
    assert!(c.bars[0][1] < LabelCaption::signal("~{A_B}").bars[0][1]);
    let mut engine = Engine::new(state);
    for (text, display, bar) in [
        ("A_B", "A_B", false),
        ("~{P/Q}", "P/Q", true),
        (r"P\Q", r"P\Q", false),
        ("P{slash}Q", "P{slash}Q", false),
    ] {
        engine.execute(
            engine.revision(),
            Command::SetNetLabel {
                label_id: id,
                name: Some(text.into()),
                position: None,
            },
        )?;
        let transaction_id = engine.undo_tip().unwrap();
        engine.execute(engine.revision(), Command::Undo { transaction_id })?;
        engine.execute(engine.revision(), Command::Redo { transaction_id })?;
        let state = reopen(engine.snapshot())?;
        let label = &state.schematic.labels[0];
        let caption = LabelCaption::new(&state, label);
        assert_eq!(label.name, text);
        assert_eq!(caption.text, display);
        assert_eq!(caption.bars.len(), usize::from(bar));
        assert!(!label.style.overline);
        assert!(
            schematic_page(&state, &Print::default(), 0)?
                .svg
                .contains(&format!(">{display}</text>"))
        );
    }
    Ok(())
}

fn settings(dir: &Path, stem: &str, net: &str) -> anyhow::Result<()> {
    fs::write(
        dir.join(format!("{stem}.kicad_pro")),
        PROJECT.replace("\"pattern\":\"VCC\"", &format!("\"pattern\":\"{net}\"")),
    )?;
    fs::write(
        dir.join(format!("{stem}.kicad_dru")),
        format!(
            r#"(version 1)(rule "Scoped" (condition "A.NetName == '{net}'") (constraint track_width (min 0.15mm)))"#
        ),
    )?;
    Ok(())
}
fn verify_board(state: &ProjectState, name: &str, expected: &[&str]) -> Id {
    let board = &state.pcb;
    let net = board.nets.iter().find(|n| n.name == name).unwrap();
    let mut pins = board
        .pads
        .iter()
        .filter(|p| p.net_id == Some(net.id))
        .map(|p| {
            assert!(net.member_pad_ids.contains(&p.id));
            let c = board
                .components
                .iter()
                .find(|c| c.id == p.component_id)
                .unwrap();
            format!("{}.{}", c.designator, p.number)
        })
        .collect::<Vec<_>>();
    pins.sort();
    assert_eq!(pins, expected);
    assert_eq!(net.member_pad_ids.len(), pins.len());
    let routing = &board.board.routing;
    assert_eq!(
        routing
            .classes
            .iter()
            .find(|c| c.name == "Local")
            .unwrap()
            .nets,
        [net.id]
    );
    assert!(
        routing
            .rules
            .iter()
            .any(|r| r.name == "Scoped" && r.net == Some(net.id))
    );
    net.id
}
#[test]
fn board_identity_survives_rename_and_exact_class_scope() -> anyhow::Result<()> {
    for nested in [true, false] {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let (stem, raw, old, pins) = if nested {
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_names");
            for path in [
                "Dual.kicad_sch",
                "Branch.kicad_sch",
                "Channel.kicad_sch",
                "Dual.kicad_pcb",
            ] {
                fs::copy(source.join(path), dir.join(path))?;
            }
            ("Dual", "/Data", "Data", ["D1.A", "D2.A"])
        } else {
            fs::write(
                dir.join("Pair.kicad_sch"),
                PAIR.replace("LINK", "A{slash}B"),
            )?;
            fs::write(
                dir.join("Pair.kicad_pcb"),
                BOARD.replace("LINK", "/A{brace}slash}B"),
            )?;
            ("Pair", "/A{slash}B", "A/B", ["R1.2", "R2.1"])
        };
        settings(dir, stem, raw)?;
        let (source, report) = convert_project(&dir.join(format!("{stem}.kicad_pro")))?;
        assert!(report.notices.iter().any(|n| n.contains("case-sensitive")));
        drop(tmp);
        if nested {
            for label in source
                .schematic
                .labels
                .iter()
                .filter(|l| matches!(l.name.as_str(), "Data" | "DATA"))
            {
                for rotation in [0, 90, 180, 270] {
                    let mut label = label.clone();
                    label.style.rotation = rotation;
                    let p = eda_engine::publishing::LabelLayout::preview(&source, &label);
                    let [x, y] = p.origin;
                    let right = match rotation {
                        0 => x + p.width,
                        90 => -y,
                        180 => -x,
                        _ => y + p.height,
                    };
                    assert!(right < 0., "{rotation} {p:?}");
                }
            }
            let svg = schematic_page(&source, &Print::default(), 0)?.svg;
            assert!(svg.rfind("#dbebbc").unwrap() < svg.find(">Data</text>").unwrap());
        }
        let id = verify_board(&source, old, &pins);
        let other = source
            .pcb
            .nets
            .iter()
            .find(|n| n.name == "DATA")
            .cloned()
            .unwrap();
        let label_id = source
            .schematic
            .labels
            .iter()
            .find(|l| l.name == old)
            .unwrap()
            .id;
        let mut e = Engine::new(reopen(&source)?);
        e.execute(
            e.revision(),
            Command::SetNetLabel {
                label_id,
                name: Some("Sensor".into()),
                position: None,
            },
        )?;
        let proposal = eco::propose(e.snapshot(), e.revision());
        assert_eq!(proposal.rows.len(), 1);
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )?;
        let transaction_id = e.undo_tip().unwrap();
        e.execute(e.revision(), Command::Undo { transaction_id })?;
        assert_eq!(verify_board(e.snapshot(), old, &pins), id);
        e.execute(e.revision(), Command::Redo { transaction_id })?;
        let after = reopen(e.snapshot())?;
        assert_eq!(verify_board(&after, "Sensor", &pins), id);
        assert!(after.pcb.nets.contains(&other));
        assert!(eco::propose(&after, e.revision()).rows.is_empty());
    }
    Ok(())
}

#[test]
fn flattened_xml_names_never_supply_an_electrical_key() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = PAIR
        .replace("global_label", "label")
        .replace("Data", "A{slash}B")
        .replace("DATA", "A{slash}B");
    let path = "bcf23f73-767f-4a02-97d2-c6a70ad58f00";
    let sheet = Id::new_v4();
    let child = root
        .replace("A{slash}B", "B")
        .replace("LINK", "INNER")
        .replace("reference \"R1\"", "reference \"R3\"")
        .replace("reference \"R2\"", "reference \"R4\"")
        .replace(&format!("/{path}"), &format!("/{path}/{sheet}"))
        .replacen(path, &Id::new_v4().to_string(), 1);
    fs::write(dir.path().join("Sub.kicad_sch"), child)?;
    let root = format!(
        "{}(sheet(at 100 100)(size 20 20)(uuid {sheet})(property Sheetname A)(property Sheetfile Sub.kicad_sch)))",
        root.trim_end().strip_suffix(')').unwrap()
    );
    let file = dir.path().join("Pair.kicad_sch");
    fs::write(&file, root)?;
    let (s, _) = convert_project(&file)?;
    let s = reopen(&s)?;
    assert_eq!(contacts(&s, "A/B"), ["R1.1", "R2.2"]);
    assert_eq!(contacts(&s, "B"), ["R3.1", "R4.2"]);
    Ok(())
}

#[test]
fn case_only_ports_and_pinless_runs_survive_reopen() -> anyhow::Result<()> {
    let extra = r#"
    (hierarchical_label "Aux{slash}S" (shape input)(at 10 10 0))
    (hierarchical_label "AUX/S" (shape output)(at 10 15 0))
    (wire(pts(xy 15 10)(xy 25 10)))(label "Aux/S"(at 15 10 0))
    (wire(pts(xy 15 15)(xy 25 15)))(label "AUX/S"(at 15 15 0))
    "#;
    let state = reopen(&pair(&PAIR.replace("(paper", &format!("{extra}(paper")))?)?;
    let page = &state.schematic.sheets[0];
    for (port, wire) in page.ports.iter().zip(&state.schematic.wires) {
        let nets = connectivity::compile(&state);
        let n = nets
            .iter()
            .find(|n| n.drawing_ids.contains(&port.id))
            .unwrap();
        assert!(n.pins.is_empty());
        assert_eq!(n.drawing_ids.len(), 3);
        assert!(n.drawing_ids.contains(&wire.id));
        assert_eq!(n.names, [port.name.as_str()]);
    }
    Ok(())
}

#[test]
fn migrated_vertex_rules_and_new_labels_survive_edits() -> anyhow::Result<()> {
    use eda_engine::Coordinate;
    use eda_model::{Point, Unit, Wire};
    let mut s = pair(PAIR)?;
    let sheet_id = s.schematic.sheets[0].id;
    s.schematic.labels.clear();
    s.schematic.components.clear();
    let p = Point::new;
    s.schematic.wires = vec![
        Wire {
            id: Id::new_v4(),
            sheet_id,
            vertices: vec![p(0, 1000), p(1000, 1000), p(2000, 1000)],
            width_um: None,
            color: None,
        },
        Wire {
            id: Id::new_v4(),
            sheet_id,
            vertices: vec![p(1000, 0), p(1000, 2000)],
            width_um: None,
            color: None,
        },
    ];
    assert_eq!(connectivity::compile(&s).len(), 1);
    s.schematic.wires[0].vertices.remove(1);
    assert_eq!(connectivity::compile(&s).len(), 2);
    let mut e = Engine::new(s);
    for (x, y, name) in [(0, 1000, "Data"), (1000, 0, "DATA")] {
        e.execute(
            e.revision(),
            Command::PlaceNetLabel {
                sheet_id,
                position: Coordinate {
                    x: x.to_string(),
                    y: y.to_string(),
                    unit: Unit::Native,
                },
                name: name.into(),
            },
        )?;
    }
    assert_eq!(connectivity::compile(e.snapshot()).len(), 2);
    e.execute(
        e.revision(),
        Command::PlaceJunction {
            sheet_id,
            position: Coordinate {
                x: "1000".into(),
                y: "1000".into(),
                unit: Unit::Native,
            },
        },
    )?;
    let nets = connectivity::compile(e.snapshot());
    assert_eq!(nets.len(), 1);
    assert_eq!(nets[0].names, ["DATA", "Data"]);
    Ok(())
}

#[test]
fn only_attached_ranges_declare_buses_in_migrated_designs() -> anyhow::Result<()> {
    let extra = r#"
    (hierarchical_label "A[3{colon}0]" (shape input)(at 10 10 0))
    (wire(pts(xy 15 10)(xy 25 10)))(label "A[3:0]"(at 15 10 0))
    (bus (pts (xy 5 2)(xy 5 12)))
    (label "A[3..0]" (at 5 2))
    "#;
    let state = reopen(&pair(&PAIR.replace("(paper", &format!("{extra}(paper")))?)?;
    let port = state.schematic.sheets[0].ports[0].clone();
    let wire = state.schematic.wires[0].id;
    let label = state
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "A[3:0]")
        .unwrap()
        .id;
    let mut e = Engine::new(state);
    for name in ["A[3:0]", "A[3..0]", "@A{B:C}"] {
        if name != port.name {
            e.execute(
                e.revision(),
                Command::EditSheetTerminal {
                    terminal: port.id,
                    name: name.into(),
                    io: port.io,
                    facing: None,
                },
            )?;
            e.execute(
                e.revision(),
                Command::SetNetLabel {
                    label_id: label,
                    name: Some(name.into()),
                    position: None,
                },
            )?;
        }
        let s = reopen(e.snapshot())?;
        let nets = connectivity::compile(&s);
        let net = nets
            .iter()
            .find(|n| n.drawing_ids.contains(&port.id))
            .unwrap();
        assert_eq!(net.names, [name]);
        assert_eq!(net.drawing_ids.len(), 3);
        assert!(net.drawing_ids.contains(&wire));
        let groups = eda_engine::bus::groups(&s);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].drawings.len(), 2);
    }
    Ok(())
}

// M8J2. The PCB is unchanged. Two more electrical symbols share LINK.
fn role_pair() -> String {
    let start = PAIR.find("(symbol(lib_id").unwrap();
    let part = &PAIR[start..PAIR[start + 1..].find("(symbol(lib_id").unwrap() + start + 1];
    let mut text = PAIR.split_once("(global_label").unwrap().0.to_owned();
    for (reference, x, id, options, footprint) in [
        (
            "R3",
            "66.04",
            "58f05",
            "(in_bom yes)(exclude_from_sim yes)(property Sim.Device R)",
            "Audit:Pair",
        ),
        ("R4", "58.42", "58f06", "(in_bom no)(dnp yes)", ""),
    ] {
        text += &part
            .replace("50.8 50.8", &format!("{x} 63.5"))
            .replace("R1", reference)
            .replace("58f01", id)
            .replace("(on_board yes)", &format!("(on_board no){options}"))
            .replace("Audit:Pair", footprint);
    }
    text += &PAIR[PAIR.find("(wire").unwrap()..PAIR.len() - 1];
    text + "(label LINK(at 63.5 63.5 0))(label LINK(at 55.88 63.5 0)))"
}
fn role_project(sch: &str) -> anyhow::Result<ProjectState> {
    let dir = tempfile::tempdir()?;
    let pro = dir.path().join("Pair.kicad_pro");
    fs::write(&pro, PROJECT)?;
    fs::write(pro.with_extension("kicad_sch"), sch)?;
    fs::write(pro.with_extension("kicad_pcb"), BOARD)?;
    let (state, report) = convert_project(&pro)?;
    assert_eq!(
        (
            report.components,
            report.board_components,
            report.matching_groups
        ),
        (4, 2, 1)
    );
    Ok(state)
}

#[test]
fn role_projection_survives_source_retirement_and_role_edits() -> anyhow::Result<()> {
    use eda_engine::{assembly, checks, simulation};
    let text = role_pair();
    for state in [pair(&text)?, role_project(&text)?] {
        let s = reopen(&state)?;
        assert_eq!(contacts(&s, "LINK"), ["R1.2", "R2.1", "R3.1", "R4.1"]);
        let [_, _, r3, r4] = s.schematic.components.as_slice() else {
            panic!()
        };
        assert_eq!(r3.part_options.source_parameters["Sim.Device"], "R");
        assert_eq!(
            r3.part_options.source_footprint.as_deref(),
            Some("Audit:Pair")
        );
        assert_eq!(r4.part_options.source_footprint.as_deref(), Some(""));
        assert!(r3.footprint_id.is_none() && r4.footprint_id.is_none());
        assert!(
            checks::erc(&s)
                .iter()
                .filter(|f| f.rule_id == "ERC_MISSING_FOOTPRINT")
                .all(|f| !f.explanation.contains("R3") && !f.explanation.contains("R4"))
        );
        let parts = simulation::catalog(&s);
        assert_eq!(
            parts.keys().map(String::as_str).collect::<Vec<_>>(),
            ["R1", "R2", "R4"]
        );
        assert_eq!(parts["R4"].pins["1"], "LINK");
        assert_eq!(
            assembly::bom_for(&s, None, true)
                .iter()
                .flat_map(|l| &l.designators)
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["R1", "R2", "R3"]
        );
    }
    let mut e = Engine::new(role_project(&text)?);
    let proposal = || eco::propose(e.snapshot(), e.revision());
    assert!(proposal().rows.is_empty() && proposal().unavailable.is_none());
    assert_eq!(e.snapshot().pcb.nets[0].member_pad_ids.len(), 2);
    assert_eq!(e.snapshot().pcb.components.len(), 2);
    let edit = |c: &eda_model::Component| {
        let mut options = c.part_options.clone();
        options.schematic_only = !options.schematic_only;
        Command::SetPartOptions {
            component_id: c.id,
            options,
        }
    };
    let rev = e.revision();
    assert!(
        e.execute(rev, edit(&e.snapshot().schematic.components[2]))
            .is_err()
    );
    let r1 = e.snapshot().schematic.components[0].clone();
    e.execute(rev, edit(&r1))?;
    assert!(e.execute(rev, edit(&r1)).is_err());
    assert!(eco::reference_target(e.snapshot(), r1.id, None).is_none());
    assert!(
        eco::propose(e.snapshot(), e.revision())
            .rows
            .iter()
            .any(|r| matches!(r.operation, eco::EcoOperation::RemoveComponent { .. }))
    );
    assert_eq!(e.snapshot().pcb.tracks.len(), 1);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )?;
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )?;
    e.execute(e.revision(), edit(&e.snapshot().schematic.components[0]))?;
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    Ok(())
}

#[test]
fn base_not_fitted_has_an_explicit_resettable_refit() -> anyhow::Result<()> {
    use eda_engine::{
        assembly, geometry::copper, simulation, solder_mask::variant_paste_openings,
        variants::VariationEdit,
    };
    let mut e = Engine::new(role_project(&role_pair().replacen(
        "(on_board yes)",
        "(dnp yes)",
        1,
    ))?);
    let id = e.snapshot().schematic.components[0].id;
    assert!(simulation::catalog(e.snapshot()).contains_key("R1"));
    assert_eq!(assembly::placement_table(e.snapshot()).rows.len(), 1);
    assert!(!assembly::bom_csv(e.snapshot()).contains("R1"));
    let variant_id = e
        .execute(
            e.revision(),
            Command::CreateVariant {
                name: "Refit".into(),
                description: String::new(),
                copy_from: None,
            },
        )?
        .changed_object_ids[0];
    let areas = |s: &ProjectState| {
        variant_paste_openings(s, &copper(s), 1, 0, s.manifest.variants.get(&variant_id)).len()
    };
    assert_eq!(areas(e.snapshot()), 4);
    e.execute(
        e.revision(),
        Command::SetVariantPaste {
            variant_id,
            enabled: true,
        },
    )?;
    assert_eq!(areas(e.snapshot()), 2);
    let vary = |change| Command::VaryComponents {
        variant_id,
        component_ids: vec![id],
        change,
    };
    e.execute(e.revision(), vary(VariationEdit::NotFitted(false)))?;
    let mut saved = reopen(e.snapshot())?;
    saved.output_job.variant_id = Some(variant_id);
    assert_eq!(assembly::placement_table(&saved).rows.len(), 2);
    assert!(assembly::bom_csv(&saved).contains("R1"));
    assert_eq!(areas(&saved), 4);
    let mut e = Engine::new(saved);
    e.execute(e.revision(), vary(VariationEdit::Reset))?;
    assert_eq!(areas(e.snapshot()), 2);
    assert_eq!(assembly::placement_table(e.snapshot()).rows.len(), 1);
    assert!(simulation::catalog(e.snapshot()).contains_key("R1"));
    Ok(())
}

#[test]
fn placement_can_include_standard_no_bom_but_never_schematic_only() -> anyhow::Result<()> {
    use eda_engine::{assembly, export};
    use eda_model::outputs::{Generator, Report};
    let text = role_pair().replacen("(on_board yes)", "(in_bom no)", 1);
    let s = role_project(&text)?;
    let settings = export::DirectReport {
        generator: Generator::PickPlace,
        report: Report {
            no_bom: true,
            ..Default::default()
        },
        flags: vec![],
        variant: None,
    };
    assert_eq!(assembly::placement_table(&s).rows.len(), 1);
    let direct = settings.snapshot(&s).map_err(anyhow::Error::msg)?;
    assert_eq!(assembly::placement_table(&direct).rows.len(), 2);
    for field in ["on_board", "dnp", "in_bom", "exclude_from_sim"] {
        for flag in ["maybe", "yes no", ""] {
            let bad = text.replacen("(in_bom no)", &format!("({field} {flag})"), 1);
            assert!(pair(&bad).is_err(), "{field} {flag}");
        }
    }
    assert!(role_project(&text.replacen("(in_bom no)", "(on_board no)", 1)).is_err());
    Ok(())
}

#[test]
fn board_projection_retains_one_connected_land_and_drops_zero_land_nets() -> anyhow::Result<()> {
    let sch = role_pair().replace(
        "(wire(pts",
        r#"
      (label Solo(at 48.26 50.8 0))(label Solo(at 68.58 63.5 0))
      (label Private(at 60.96 63.5 0))
      (wire(pts"#,
    );
    let s = reopen(&role_project(&sch)?)?;
    assert_eq!(contacts(&s, "Solo"), ["R1.1", "R3.2"]);
    assert_eq!(contacts(&s, "Private"), ["R4.2"]);
    assert_eq!(s.pcb.nets.len(), 2);
    assert!(
        s.pcb
            .nets
            .iter()
            .any(|n| n.name == "Solo" && n.member_pad_ids.len() == 1)
    );
    assert!(
        !eda_engine::requirements::nets(&s)
            .values()
            .any(|name| name == "Private")
    );
    let e = Engine::new(s);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    Ok(())
}

#[test]
fn repeated_schematic_only_components_remain_separate_instances() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let inputs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_names");
    for file in ["Dual.kicad_sch", "Branch.kicad_sch", "Channel.kicad_sch"] {
        fs::write(
            dir.path().join(file),
            fs::read_to_string(inputs.join(file))?.replace("on_board yes", "on_board no"),
        )?;
    }
    let (s, report) = convert_project(&dir.path().join("Dual.kicad_sch"))?;
    assert_eq!(
        (
            report.components,
            report.board_components,
            report.schematic_groups
        ),
        (4, 0, 0)
    );
    let s = reopen(&s)?;
    assert_eq!(
        eda_engine::simulation::catalog(&s)
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["D1", "D2", "D3", "D4"]
    );
    let lines = eda_engine::assembly::bom_for(&s, None, false);
    assert_eq!(lines[0].designators, ["D1", "D2", "D3", "D4"]);
    assert_eq!(lines[0].occurrences.len(), 4);
    Ok(())
}
