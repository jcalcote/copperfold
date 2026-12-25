//! M6 controls. The source project never contributes geometry after analysis.
use eda_engine::{
    Command, Coordinate, Engine, checks,
    commands::SchematicWiring,
    connectivity, eco,
    kicad_project::{SchematicOptions, configure_schematic, convert_project, convert_selection},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{ElectricalType, Id, ProjectRevision, ProjectState, Unit};
use std::{fs, path::Path};

const LED: &str = include_str!("../../../fixtures/kicad_rules/Channel.kicad_sch");
const LOCAL: &str = r#"(label "LOCAL_ALIAS" (at 53 50 0))"#;
const GLOBAL: &str = r#"(global_label "VCC" (at 53 50 0))"#;
fn lamp() -> String {
    format!("{}))", LED.split_once("(instances").unwrap().0)
}
fn loose(text: &str) -> anyhow::Result<(ProjectState, eda_engine::kicad_project::Conversion)> {
    let src = tempfile::tempdir()?;
    let file = src.path().join("Lamp.kicad_sch");
    fs::write(&file, text)?;
    convert_project(&file)
}
fn reopen(s: &ProjectState) -> ProjectState {
    let dst = tempfile::tempdir().unwrap();
    let path = dst.path().join(format!("{}.cfproj", s.manifest.name));
    save_all(&path, s).unwrap();
    load_project(&path).unwrap()
}

fn mixed() -> String {
    let mut text = LED
        .replace(LOCAL, "")
        .replacen("pin passive", "pin input", 1)
        .replace("pin passive", "pin output");
    for (scope, name, x, pin, old) in [
        ("global", "VCC", 60, 53, GLOBAL),
        ("local", "RETURN", 40, 47, "(no_connect (at 47 50))"),
    ] {
        let definition = format!(
            r#"(symbol "Embedded:{name}" (power {scope})(symbol "{name}_1_1" (pin power_in line (at 0 0 90)(length 0)(name "{name}")(number "1"))))"#
        );
        let placed = format!(
            r##"(symbol (lib_id "Embedded:{name}") (at {x} 50 90)(unit 1)(uuid {})
            (property "Reference" "#PWR{x}")(property "Value" "{name}" (effects(font(color 5 6 7 1))))(property "Footprint" "")
            (instances(project Dual
            (path "/90129555-d370-4e4a-ade1-f6f82cd4287b/8e9bdcce-9f59-4f62-abcf-fb302a6276ac"(reference "#PWR1{x}")(unit 1))
            (path "/90129555-d370-4e4a-ade1-f6f82cd4287b/3ff7bc87-1d33-4b72-8b53-2f19f321feb2"(reference "#PWR2{x}")(unit 1)))))
            (wire (pts(xy {pin} 50)(xy {x} 50))(stroke(width 0.23)(color 125 33 170 1)))"##,
            Id::new_v4()
        );
        text = text
            .replacen("(lib_symbols", &format!("(lib_symbols {definition}"), 1)
            .replace(old, &placed);
    }
    text
}

#[test]
fn repeated_power_membership_roles_and_offline_reconfiguration() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for f in fs::read_dir(fixture)? {
        let f = f?;
        fs::copy(f.path(), src.path().join(f.file_name()))?;
    }
    let project = src.path().join("Dual.kicad_pro");
    let (intact, r) = convert_project(&project)?;
    assert_eq!(r.matching_groups, 1);
    assert_eq!(intact.schematic.labels.len(), 2);
    fs::write(src.path().join("Channel.kicad_sch"), mixed())?;
    let (source, report) = convert_project(&project)?;
    for reference in ["D1", "D2"] {
        assert!(report.notices.iter().any(|n| n.starts_with(&format!(
            "{reference}.A: unassigned source pad becomes isolated single-pad net RETURN"
        ))));
    }
    assert_eq!(
        source
            .pcb
            .nets
            .iter()
            .filter(|n| n.member_pad_ids.len() == 1 && n.name.starts_with("RETURN"))
            .count(),
        2
    );
    assert_eq!(
        source
            .pcb
            .nets
            .iter()
            .filter(|n| n.member_pad_ids.len() > 1)
            .count(),
        1
    );
    let child = src.path().join("Channel.kicad_sch");
    fs::write(&child, mixed().replace("(pin input", "(pin no_connect"))?;
    assert!(convert_project(&project).is_err());
    fs::write(
        &child,
        mixed()
            .replace("RETURN", "VCC_LOCAL")
            .replace("Value\" \"VCC_LOCAL", "Value\" \"VCC"),
    )?;
    let (joined, _) = eda_engine::kicad_project::convert_schematic(&project)?;
    assert_eq!(connectivity::compile(&joined)[0].pins.len(), 4);
    fs::write(&child, mixed())?;
    let board = src.path().join("Dual.kicad_pcb");
    let original = fs::read_to_string(&board)?;
    for bad in [
        original.replacen("(net 1 VCC)(layers", "(layers", 1),
        original.replacen(
            "(segment ",
            "(segment(start 50 49)(end 50 51)(layer F.Cu)(width 0.2)(net 1))(segment ",
            1,
        ),
    ] {
        fs::write(&board, bad)?;
        assert!(convert_project(&project).is_err());
    }
    drop(src);
    assert_eq!(
        (
            report.matching_groups,
            report.schematic_groups,
            report.pcb_groups
        ),
        (1, 1, 1)
    );
    assert_eq!(
        report.nets,
        vec![
            vec![("D1".into(), "A".into())],
            vec![("D1".into(), "K".into()), ("D2".into(), "K".into())],
            vec![("D2".into(), "A".into())]
        ]
    );
    let conflict = checks::erc(&source)
        .into_iter()
        .find(|f| f.rule_id == "ERC_OUTPUT_CONFLICT")
        .unwrap();
    assert!(conflict.explanation.contains("VCC"));
    assert_eq!(conflict.targets.len(), 2);
    let mut members = vec![];
    for bits in (0..8).chain([0]) {
        let options = SchematicOptions {
            force_passive: bits & 1 != 0,
            recognize_power: bits & 2 == 0,
            use_colors: bits & 4 == 0,
        };
        let (configured, r) = configure_schematic(&source, &report, options)?;
        assert_eq!(r.schematic.unwrap().options, options);
        let state = reopen(&configured);
        assert_eq!(state.pcb, source.pcb);
        assert_eq!(state.schematic.bindings, source.schematic.bindings);
        assert!(
            eco::propose(&state, ProjectRevision::new_session())
                .rows
                .is_empty()
        );
        assert_eq!(
            checks::erc(&state)
                .iter()
                .any(|f| f.rule_id == "ERC_OUTPUT_CONFLICT"),
            !options.force_passive
        );
        let nets = connectivity::compile(&state);
        assert_eq!(nets.len(), 3);
        let mut identity = vec![];
        for n in nets {
            let global = n.names == ["VCC"];
            if !global {
                assert!(n.names[0].starts_with("RETURN"));
            }
            assert_eq!(n.pins.len(), if global { 2 } else { 1 });
            for pin in n.pins {
                assert_eq!(pin.number, if global { "K" } else { "A" });
                assert_eq!(
                    pin.electrical_type,
                    if options.force_passive {
                        ElectricalType::Passive
                    } else if global {
                        ElectricalType::Output
                    } else {
                        ElectricalType::Input
                    }
                );
                identity.push((n.names.clone(), pin.component_id, pin.symbol_pin_id));
            }
        }
        identity.sort();
        if bits == 0 && members.is_empty() {
            members = identity;
        } else {
            assert_eq!(identity, members);
        }
        for l in &state.schematic.labels {
            assert_eq!(l.global, l.name == "VCC");
            assert_eq!(l.power.is_some(), l.global && options.recognize_power);
            if let Some(p) = l.power {
                assert_eq!(p.rotation, 90);
            }
            assert_eq!(l.color, options.use_colors.then_some([5, 6, 7]));
        }
        for w in &state.schematic.wires {
            assert_eq!(w.width_um, Some(230));
            assert_eq!(w.color, options.use_colors.then_some([125, 33, 170]));
        }
    }
    Ok(())
}

#[test]
fn direct_aliases_follow_each_connected_transform_and_roll_back() -> anyhow::Result<()> {
    for doc in [
        lamp(),
        lamp().replace(LOCAL, ""),
        lamp().replace(GLOBAL, ""),
    ] {
        let (source, _) = loose(&doc)?;
        let component = source.schematic.components[0].id;
        let mut engine = Engine::new(source.clone());
        let command =
            |x: &str, y: &str, rotation, mirrored, wiring| Command::TransformSchematicComponent {
                component_id: component,
                position: Coordinate {
                    x: x.into(),
                    y: y.into(),
                    unit: Unit::Millimeter,
                },
                rotation,
                mirrored,
                wiring,
                snap_grid_native: 196850,
            };
        for (x, y, r, mirror) in [
            ("50", "50", 90, false),
            ("65", "55", 180, false),
            ("63", "35", 0, true),
            ("70", "40", 0, true),
        ] {
            let mut before = engine.snapshot().schematic.clone();
            engine.execute(
                engine.revision(),
                command(x, y, r, mirror, SchematicWiring::Drag),
            )?;
            let mut after = reopen(engine.snapshot());
            let c = &after.schematic.components[0];
            assert_eq!(c.part_options.no_connect, ["A"]);
            let k = after.symbols.symbols[0]
                .pins
                .iter()
                .find(|p| p.number == "K")
                .unwrap();
            assert!(
                after
                    .schematic
                    .labels
                    .iter()
                    .all(|l| l.position == connectivity::pin_position(c, k.position))
            );
            assert!(after.schematic.wires.is_empty());
            let transaction_id = engine.undo_tip().unwrap();
            engine.execute(engine.revision(), Command::Undo { transaction_id })?;
            before.revision = engine.snapshot().schematic.revision;
            assert_eq!(engine.snapshot().schematic, before);
            engine.execute(engine.revision(), Command::Redo { transaction_id })?;
            after.schematic.revision = engine.snapshot().schematic.revision;
            assert_eq!(engine.snapshot().schematic, after.schematic);
        }
        let mut free = Engine::new(source.clone());
        free.execute(
            free.revision(),
            command("50", "50", 90, false, SchematicWiring::Move),
        )?;
        assert_eq!(free.snapshot().schematic.labels, source.schematic.labels);
        for shared in [false, true] {
            let mut trial = source.clone();
            let mut other = trial.schematic.labels[0].clone();
            if shared {
                trial.schematic.junctions.push(eda_model::Junction {
                    id: Id::new_v4(),
                    sheet_id: other.sheet_id,
                    position: other.position,
                });
            } else {
                let mut c = trial.schematic.components[0].clone();
                c.rotation = 90;
                let k = trial.symbols.symbols[0]
                    .pins
                    .iter()
                    .find(|p| p.number == "K")
                    .unwrap();
                other.position = connectivity::pin_position(&c, k.position);
                other.id = Id::new_v4();
                other.name = "OTHER".into();
                trial.schematic.labels.push(other);
            }
            let mut e = Engine::new(trial.clone());
            let rev = e.revision();
            assert!(
                e.execute(rev, command("50", "50", 90, false, SchematicWiring::Drag))
                    .is_err()
            );
            assert_eq!(e.revision(), rev);
            assert_eq!(e.snapshot().schematic, trial.schematic);
        }
    }
    Ok(())
}

#[test]
fn hidden_supply_nc_and_independent_library_retain_roles() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let design = src.path().join("Lamp.kicad_sch");
    let library = src.path().join("Spare.kicad_sym");
    let document = lamp()
        .replacen("pin passive", "pin no_connect", 1)
        .replace("pin passive", "pin output")
        .replace(
            "(pin output",
            r#"(pin power_in line hide (at 0 3 90)(length 2)(name "VCC")(number "P"))(pin output"#,
        );
    fs::write(&design, document)?;
    fs::write(
        &library,
        include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym")
            .replace("CF-D2", "Spare")
            .replace("pin passive", "pin input"),
    )?;
    let (s, r) = convert_selection(Some(&design), false, &[library])?;
    drop(src);
    let (changed, _) = configure_schematic(
        &s,
        &r,
        SchematicOptions {
            force_passive: true,
            ..Default::default()
        },
    )?;
    let saved = reopen(&changed);
    assert_eq!(saved.symbols.symbols.len(), 2);
    let spare = saved
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.name == "Spare")
        .unwrap();
    assert!(
        spare
            .pins
            .iter()
            .all(|p| p.electrical_type == ElectricalType::Input)
    );
    let nets = connectivity::compile(&saved);
    let vcc = nets.iter().find(|n| n.names == ["VCC"]).unwrap();
    assert!(
        vcc.pins.iter().any(|p| p.number == "P"
            && p.electrical_type == ElectricalType::PowerInput
            && p.hidden)
    );
    assert!(
        vcc.pins
            .iter()
            .any(|p| p.number == "K" && p.electrical_type == ElectricalType::Passive)
    );
    assert!(
        nets.iter()
            .flat_map(|n| &n.pins)
            .any(|p| p.number == "A" && p.electrical_type == ElectricalType::NoConnect)
    );
    Ok(())
}

#[test]
fn explicit_rgb_and_invalid_channels() -> anyhow::Result<()> {
    let text = lamp()
        .replace(
            LOCAL,
            r#"(label "LOCAL_ALIAS" (at 53 50 0)(effects(font(color 0 0 0 0))))"#,
        )
        .replace(
            GLOBAL,
            r#"
    (bus (pts (xy 5 2)(xy 5 12))(stroke(width 0.32)(color 22 33 44 1)))
    (label "D[0..7]" (at 5 2))
    (bus_entry (at 4 5)(size 1 -1)(stroke(width 0.25)(color 44 55 66 1)))
    (wire (pts (xy 2 5)(xy 4 5))(stroke(color 0 0 0 1)))
    (label "D1" (at 2 5))
    (global_label "VCC" (at 53 50 0)(effects(font(color 255 42 17 0.25))))"#,
        );
    let (source, r) = loose(&text)?;
    assert!(r.notices.iter().any(|n| n.contains("opaque RGB")));
    for enabled in [false, true] {
        let (changed, _) = configure_schematic(
            &source,
            &r,
            SchematicOptions {
                use_colors: enabled,
                ..Default::default()
            },
        )?;
        let s = reopen(&changed).schematic;
        assert_eq!(s.wires[0].color, enabled.then_some([0; 3]));
        let color = |name| s.labels.iter().find(|l| l.name == name).unwrap().color;
        assert_eq!(color("VCC"), enabled.then_some([255, 42, 17]));
        assert_eq!(color("LOCAL_ALIAS"), None);
        let b = &s.sheets[0].buses;
        assert_eq!((b[0].width_um, b[1].width_um), (320, 250));
        assert_eq!(b[0].color, enabled.then_some([22, 33, 44]));
        assert_eq!(b[1].color, enabled.then_some([44, 55, 66]));
    }
    for bad in [
        "256 0 0 1",
        "-1 0 0 1",
        "0 0 0 nan",
        "0 0 0 1.1",
        "0 0 0 -1",
        "1 1 1",
    ] {
        assert!(loose(&text.replace("255 42 17 0.25", bad)).is_err());
    }
    Ok(())
}

fn supply(lib: &str, name: &str, x: i32, y: i32) -> String {
    format!(
        r##"(symbol (lib_id "power:{lib}")(at {x} {y} 0)(uuid {})(property Reference "#PWR{x}")(property Value "{name}"))"##,
        Id::new_v4()
    )
}

#[test]
fn ambiguous_power_and_case_folding_cannot_change_nets() -> anyhow::Result<()> {
    let power = supply("VCC", "vcc", 20, 20);
    let text = lamp().replace(LOCAL, &power);
    let (state, report) = loose(&text)?;
    assert_eq!(connectivity::compile(&state).len(), 3);
    assert!(
        configure_schematic(
            &state,
            &report,
            SchematicOptions {
                recognize_power: false,
                ..Default::default()
            }
        )
        .is_ok()
    );
    assert!(configure_schematic(&state, &report, SchematicOptions::default()).is_ok());
    let crossing = "(wire(pts(xy 19 20)(xy 21 20)))(wire(pts(xy 20 19)(xy 20 21)))";
    assert!(loose(&text.replace(&power, &format!("{power}{crossing}"))).is_err());
    let def = r#"(symbol "power:VCC" (power local)(symbol "VCC_1_1"(pin power_in line (at 0 0 90)(number "1"))))"#;
    let local = text.replace("(lib_symbols", &format!("(lib_symbols {def}"));
    assert!(loose(&local.replace("vcc", "VCC")).is_ok());
    assert_eq!(connectivity::compile(&loose(&local)?.0).len(), 3);
    for bad in [
        local.replace("power local", "power invalid"),
        local.replace("power_in", "power_out"),
        local.replace("(at 0 0 90)", "(at 1 0 90)"),
        local.replace(
            "(pin power_in",
            "(pin power_in line (at 0 0 0))(pin power_in",
        ),
    ] {
        assert!(loose(&bad).is_err());
    }
    Ok(())
}

#[test]
fn power_flag_drives_only_its_own_net_even_without_glyph_recognition() -> anyhow::Result<()> {
    let part = lamp()
        .replace(LOCAL, "(global_label RET(at 47 50 0))")
        .replace("(no_connect (at 47 50))", "");
    let second = part[part.find("(symbol (lib_name").unwrap()..part.len() - 1]
        .replace("D1", "D2")
        .replace("50 50 0", "50 70 0")
        .replace(
            "6142e955-c146-42f8-8bbd-24553833cbc9",
            &Id::new_v4().to_string(),
        );
    let text = format!(
        "{} {second} (global_label VCC(at 53 70 0))(global_label RET(at 47 70 0))",
        &part[..part.len() - 1]
    );
    for flag in [false, true] {
        let symbol = if flag {
            supply("PWR_FLAG", "IGNORED", 53, 50)
        } else {
            String::new()
        };
        let (source, report) = loose(&format!("{text}{symbol})"))?;
        for recognize_power in [false, true] {
            let (s, _) = configure_schematic(
                &source,
                &report,
                SchematicOptions {
                    recognize_power,
                    ..Default::default()
                },
            )?;
            let saved = reopen(&s);
            assert_eq!(
                saved
                    .schematic
                    .labels
                    .iter()
                    .filter(|l| l.is_power_flag())
                    .count(),
                usize::from(flag)
            );
            assert!(
                connectivity::compile(&saved)
                    .iter()
                    .all(|n| n.names == ["VCC"] || n.names == ["RET"])
            );
            let mut engine = Engine::new(saved.clone());
            engine.execute(
                engine.revision(),
                Command::SetErcMode {
                    rule_id: "ERC_UNDRIVEN_NET".into(),
                    mode: eda_engine::reporting::ReportMode::Warning,
                },
            )?;
            let undriven: Vec<_> = checks::erc(engine.snapshot())
                .into_iter()
                .filter(|f| f.rule_id == "ERC_UNDRIVEN_NET")
                .collect();
            assert_eq!(undriven.len(), if flag { 1 } else { 2 });
            if flag {
                let ret = connectivity::compile(&saved)
                    .into_iter()
                    .find(|n| n.names == ["RET"])
                    .unwrap();
                assert!(
                    undriven[0]
                        .targets
                        .iter()
                        .all(|t| ret.pins.iter().any(|p| Some(p.symbol_pin_id) == t.pin_id))
                );
            }
        }
    }
    Ok(())
}

// KiCad 10.0.6 joins a sheet-local identifier to implicit power only
// through an exact identifier in that occurrence, never a case fold.
#[test]
fn implicit_power_scope_on_repeated_and_separate_children() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let root = src.path().join("Dual.kicad_sch");
    let original = include_str!("../../../fixtures/kicad_rules/Dual.kicad_sch");
    fs::write(&root, original)?;
    let child = src.path().join("Channel.kicad_sch");
    let body = mixed();
    let implicit = |name: &str| {
        body.replace("(pin output",&format!(r#"(pin power_in line hide(at 0 3 90)(length 2)(name "{name}")(number "P"))(pin output"#))
    };
    for name in ["RETURN", "return", "VCC", "vcc", "OTHER"] {
        fs::write(&child, implicit(name))?;
        let (source, report) = convert_project(&root)?;
        for recognize_power in [true, false] {
            let configured = configure_schematic(
                &source,
                &report,
                SchematicOptions {
                    recognize_power,
                    force_passive: true,
                    ..Default::default()
                },
            );

            let saved = reopen(&configured?.0);
            let nets = connectivity::compile(&saved);
            let hidden = nets
                .iter()
                .find(|n| n.pins.iter().any(|p| p.hidden))
                .unwrap();
            let mut numbers: Vec<_> = hidden.pins.iter().map(|p| p.number.as_str()).collect();
            numbers.sort();
            assert_eq!(
                numbers,
                match name {
                    "RETURN" => vec!["A", "A", "P", "P"],
                    "VCC" => vec!["K", "K", "P", "P"],
                    _ => vec!["P", "P"],
                }
            );
        }
    }
    fs::write(&child, implicit("RETURN"))?;
    fs::write(
        &root,
        original.replacen("Channel.kicad_sch", "Second.kicad_sch", 1),
    )?;
    let second = src.path().join("Second.kicad_sch");
    let other = body.replace(
        "78a13ac9-fe0a-44a2-9fa3-e3c402515dbb",
        &Id::new_v4().to_string(),
    );
    fs::write(&second, &other)?;
    let (mixed_scope, _) = convert_project(&root)?;
    let mixed_scope = reopen(&mixed_scope);
    let nets = connectivity::compile(&mixed_scope);
    assert_eq!(
        nets.iter()
            .find(|n| n.pins.iter().any(|p| p.hidden))
            .unwrap()
            .pins
            .len(),
        2
    );
    assert!(
        nets.iter()
            .any(|n| n.pins.len() == 1 && n.pins[0].number == "A")
    );
    fs::write(&second, other.replace("RETURN", "ISOLATED"))?;
    let (state, _) = convert_project(&root)?;
    let nets = connectivity::compile(&state);
    assert_eq!(
        nets.iter()
            .find(|n| n.pins.iter().any(|p| p.hidden))
            .unwrap()
            .pins
            .len(),
        2
    );
    assert_eq!(
        nets.iter()
            .find(|n| n.names == ["ISOLATED"])
            .unwrap()
            .pins
            .len(),
        1
    );
    Ok(())
}

#[test]
fn only_active_power_pins_with_unambiguous_numbers_are_identifiers() -> anyhow::Result<()> {
    let source = lamp().replace(LOCAL, &supply("VCC", "VCC", 20, 20));
    let def = r#"(symbol "power:VCC" (power global)(symbol "VCC_1_1"(pin power_in line (at 0 0 90)(number "1"(effects(font(size 1 1)))))))"#;
    let text = source.replace("(lib_symbols", &format!("(lib_symbols {def}"));
    for active in ["VCC_0_0", "VCC_0_1", "VCC_1_0", "VCC_1_1"] {
        assert!(loose(&text.replace("VCC_1_1", active)).is_ok());
    }
    for inactive in ["VCC_2_1", "VCC_1_2", "VCC_0_2", "VCC_bad_1"] {
        assert!(loose(&text.replace("VCC_1_1", inactive)).is_err());
    }
    for number in ["\"\"", "\"   \"", "1 2", "1)(number 1"] {
        assert!(loose(&text.replace("(number \"1\"", &format!("(number {number}"))).is_err());
    }
    Ok(())
}

#[test]
fn alias_orientation_matches_kicad_upright_text_and_handedness() -> anyhow::Result<()> {
    for (angle, rotation) in [(0, 0), (90, 270), (180, 0), (270, 270)] {
        for (justify, expected) in [
            ("left bottom", [0, 2]),
            ("right top", [2, 0]),
            ("right", [2, 1]),
            ("left", [0, 1]),
        ] {
            let text = lamp()
                .replace(
                    "(at 53 50 0)",
                    &format!("(at 53 50 {angle})(effects(font(size 1.5 1.5))(justify {justify}))"),
                )
                .replace("LOCAL_ALIAS", "~{DATA12}");
            let (s, _) = loose(&text)?;
            let restored = reopen(&s);
            assert_eq!(restored.schematic.labels, s.schematic.labels);
            let aliases = &restored.schematic.labels;
            assert_eq!(aliases[0].name, "VCC");
            assert!(aliases[0].global && !aliases[1].global);
            assert_eq!(aliases[1].name, "~{DATA12}");
            assert_eq!(aliases[1].caption(), "DATA12");
            assert!(!aliases[1].style.overline);
            let caption = eda_engine::publishing::LabelCaption::new(&restored, &aliases[1]);
            assert_eq!(caption.text, "DATA12");
            assert_eq!(caption.bars.len(), 1);
            for l in aliases {
                assert_eq!(l.style.rotation, rotation);
                assert_eq!(l.style.preferred(), expected);
                assert_eq!(l.style.fixed(), None);
                assert_eq!(l.style.height_um, Some(1500));
            }
        }
    }
    for bad in [
        "(at 53 50 45)",
        "(at 53 50 0)(effects(justify left right))",
        "(at 53 50 0)(effects(font(size -1 -1)))",
    ] {
        assert!(loose(&lamp().replace("(at 53 50 0)", bad)).is_err());
    }
    Ok(())
}

#[test]
fn explicit_last_alias_wins_even_when_matching_source_and_auto_restores() -> anyhow::Result<()> {
    use eda_engine::publishing::LabelLayout;
    let (mut s, _) = loose(&lamp())?;
    assert_eq!(s.schematic.labels[0].style.preferred(), [0, 1]);
    assert_eq!(s.schematic.labels[1].style.preferred(), [0, 2]);
    for l in &mut s.schematic.labels {
        l.style.preference = Some([0, 2]);
        l.position = Coordinate {
            x: "70".into(),
            y: "50".into(),
            unit: Unit::Millimeter,
        }
        .to_native()?;
    }
    let first = |s: &ProjectState| {
        let l = &s.schematic.labels[0];
        LabelLayout::preview(s, l).origin
    };
    let baseline = first(&s);
    let label = &s.schematic.labels[1];
    let id = label.id;
    let mut style = label.style;
    let mut e = Engine::new(s);
    style.justify(Some([0, 2]));
    let set = |style| Command::SetLabelStyle {
        label_id: id,
        style,
    };
    for invalid in [
        eda_model::schematic::LabelStyle {
            right: Some(true),
            ..style
        },
        eda_model::schematic::LabelStyle {
            height_um: Some(499),
            ..style
        },
        eda_model::schematic::LabelStyle {
            justification: Some([1, 3]),
            ..style
        },
    ] {
        let rev = e.revision();
        assert!(e.execute(rev, set(invalid)).is_err());
        assert_eq!(rev, e.revision());
    }
    e.execute(e.revision(), set(style))?;
    let fixed = reopen(e.snapshot());
    assert_eq!(fixed.schematic.labels[1].style, style);
    assert_ne!(first(&fixed), baseline);
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })?;
    assert_eq!(first(e.snapshot()), baseline);
    e.execute(e.revision(), Command::Redo { transaction_id })?;
    assert_eq!(first(e.snapshot()), first(&fixed));
    style.justify(None);
    e.execute(e.revision(), set(style))?;
    assert_eq!(first(&reopen(e.snapshot())), baseline);
    Ok(())
}

#[test]
fn legacy_supply_requires_consistent_hidden_pin_and_no_physical_assignment() -> anyhow::Result<()> {
    let def = r##"(symbol "Custom:VPP" (property Reference "#PWR")(property Value VPP)(property Footprint "")
    (symbol "VPP_0_0"(pin power_in line(at 0 0 90)(length 0)(hide yes)(name VPP)(number 1))))"##;
    let supply = format!(
        r##"(symbol(lib_id "Custom:VPP")(at 47 50 0)(unit 1)(uuid {})(property Reference "#PWR122")(property Value VPP)(property Footprint "")(pin 1(uuid {})))"##,
        Id::new_v4(),
        Id::new_v4()
    );
    let source = lamp()
        .replace("(lib_symbols", &format!("(lib_symbols {def}"))
        .replace("(no_connect (at 47 50))", &supply);
    let (s, report) = loose(&source)?;
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("Legacy hidden supply"))
    );
    let s = reopen(&s);
    assert_eq!(s.schematic.components.len(), 1);
    let port = s.schematic.labels.iter().find(|l| l.name == "VPP").unwrap();
    assert!(port.global && port.power.is_some() && !port.is_power_flag());
    let nets = connectivity::compile(&s);
    let pin = &nets.iter().find(|n| n.names == ["VPP"]).unwrap().pins;
    assert_eq!(pin.len(), 1);
    assert_eq!(pin[0].number, "A");
    for (from, to) in [
        ("hide yes", "hide no"),
        ("name VPP", "name vpp"),
        ("length 0", "length 1"),
        ("pin 1(uuid", "pin 2(uuid"),
        ("power_in", "power_out"),
        ("at 0 0 90", "at 1 0 90"),
        ("Reference \"#PWR\"", "Reference \"U\""),
        ("Footprint \"\"", "Footprint \"Lib:Pad\""),
    ] {
        let changed = source.replace(from, to);
        assert!(loose(&changed).is_err(), "{changed}");
    }
    let physical = source
        .replace("#PWR122", "U12")
        .replace("Footprint \"\"", "Footprint \"Lib:Pad\"");
    let (s, _) = loose(&physical)?;
    assert_eq!(s.schematic.components.len(), 2);
    assert!(!s.schematic.labels.iter().any(|l| l.name == "VPP"));
    Ok(())
}
