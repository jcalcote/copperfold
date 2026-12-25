use eda_engine::{Command, Coordinate, Engine, connectivity, eco, fixture, kicad_project};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Unit, schematic::PowerStyle::*};

fn mm(x: i32) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: "20".into(),
        unit: Unit::Millimeter,
    }
}

#[test]
fn global_ports_keep_exact_names_and_no_physical_entities() {
    let mut e = Engine::new(fixture::empty_project("Power"));
    let parent = e.snapshot().schematic.sheets[0].id;
    let child = e
        .execute(
            e.revision(),
            Command::AddChildSheet {
                parent,
                name: "Supply".into(),
                position: mm(120),
            },
        )
        .unwrap()
        .changed_object_ids[0];
    for sheet_id in [parent, child] {
        for (i, (name, style)) in [
            ("GND", Ground),
            ("AGND", AnalogGround),
            ("CHASSIS", Chassis),
            ("EARTH", Earth),
            ("+3V3", Positive),
            ("+5V", Positive),
            ("AVDD", Positive),
            ("DVDD", Positive),
            ("dvdd", Positive),
            ("-5V", Negative),
            ("PWR_FLAG", Flag),
        ]
        .into_iter()
        .enumerate()
        {
            e.execute(
                e.revision(),
                Command::PlacePowerPort {
                    mirrored: false,
                    hide_name: false,
                    sheet_id,
                    style,
                    rotation: 90,
                    position: mm(5 + i as i32 * 8),
                    name: Some(name.into()),
                },
            )
            .unwrap();
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Power.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let s = load_project(&path).unwrap();
    assert_eq!(s.schematic.labels.len(), 22);
    for port in &s.schematic.labels {
        assert!(e.snapshot().schematic.labels.contains(port));
    }
    let nets = connectivity::compile(&s);
    assert_eq!(nets.len(), 10);
    assert!(
        nets.iter()
            .all(|n| n.names.len() == 1 && n.drawing_ids.len() == 2 && n.pins.is_empty())
    );
    assert!(
        s.schematic.components.is_empty()
            && s.pcb.components.is_empty()
            && s.schematic.bindings.is_empty()
    );
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
    let id = s
        .schematic
        .labels
        .iter()
        .find(|l| l.sheet_id == child && l.name == "GND")
        .unwrap()
        .id;
    e.execute(
        e.revision(),
        Command::SetPowerPort {
            locked: None,
            color: None,
            fields: None,
            mirrored: None,
            hide_name: None,
            label_id: id,
            position: None,
            style: Some(AnalogGround),
            rotation: Some(180),
            name: Some("AGND".into()),
        },
    )
    .unwrap();
    let nets = connectivity::compile(e.snapshot());
    assert_eq!(
        nets.iter()
            .find(|n| n.names == ["AGND"])
            .unwrap()
            .drawing_ids
            .len(),
        3
    );
    assert_eq!(
        nets.iter()
            .find(|n| n.names == ["GND"])
            .unwrap()
            .drawing_ids
            .len(),
        1
    );
}

#[test]
fn kicad_stock_names_are_graphics_and_values_are_net_names() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("Power.kicad_pro");
    let root = Id::new_v4();
    std::fs::write(&project, "{}").unwrap();
    let mut sheet = format!("(kicad_sch (uuid {root}) (paper A4)");
    for (i, (stock, value)) in [
        ("+5V", "CUSTOM_5V"),
        ("GND", "RETURN"),
        ("PWR_FLAG", "PWR_FLAG"),
    ]
    .into_iter()
    .enumerate()
    {
        sheet.push_str(&format!(r##"(symbol (lib_id "power:{stock}")(at {} 10 90)(uuid {})(property Value "{value}")(property Footprint "")(instances (project Power (path "/{root}"(reference "#PWR{i}")(unit 1)))))"##,10+i*10,Id::new_v4()));
    }
    sheet.push_str(
        r#"(lib_symbols
 (symbol "Local:GND" (power) (symbol "GND_1_1" (pin power_in line (at 0 0 90))))
 (symbol "Local:PWR_FLAG" (power) (symbol "PWR_FLAG_0_0" (pin power_out line (at 0 0 90))))))"#,
    );
    let sheet = sheet
        .replace("power:GND", "Local:GND")
        .replace("power:PWR_FLAG", "Local:PWR_FLAG");
    std::fs::write(project.with_extension("kicad_sch"), &sheet).unwrap();
    let (s, _) = kicad_project::convert_schematic(&project).unwrap();
    assert!(s.schematic.components.is_empty());
    assert_eq!(s.schematic.labels.len(), 3);
    for (i, l) in s.schematic.labels.iter().enumerate() {
        assert_eq!(
            l.power.as_ref().unwrap().style,
            [Positive, Custom, Custom][i]
        );
        assert_eq!(l.power.as_ref().unwrap().rotation, 90);
        assert_eq!(l.name, ["CUSTOM_5V", "RETURN", "PWR_FLAG"][i]);
        assert_eq!(l.global, i != 2);
    }
    let mirrored = sheet
        .replace("(at 10 10 90)", "(at 10 10 90)(mirror y)")
        .replace("power:+5V", "power:Custom")
        .replace("CUSTOM_5V", "-CUSTOM");
    std::fs::write(project.with_extension("kicad_sch"), mirrored).unwrap();
    let (s, report) = kicad_project::convert_schematic(&project).unwrap();
    let port = s.schematic.labels[0].power.as_ref().unwrap();
    assert_eq!(port.style, Positive);
    assert_eq!(port.rotation, 270);
    assert!(port.mirrored);
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("Unknown power glyph Custom"))
    );
    let stock = sheet.replace("Local:", "power:");
    std::fs::write(project.with_extension("kicad_sch"), &stock).unwrap();
    let (stock_state, _) = kicad_project::convert_schematic(&project).unwrap();
    assert_eq!(
        stock_state.schematic.labels[1]
            .power
            .as_ref()
            .unwrap()
            .style,
        Custom
    );
    assert!(stock_state.schematic.labels[2].is_power_flag());
    std::fs::write(
        project.with_extension("kicad_sch"),
        sheet.replace("Local:GND", "Local:NAMEGND123"),
    )
    .unwrap();
    let (fallback, report) = kicad_project::convert_schematic(&project).unwrap();
    assert_eq!(
        fallback.schematic.labels[1].power.as_ref().unwrap().style,
        Custom
    );
    assert_eq!(fallback.schematic.labels[1].name, "RETURN");
    assert!(
        !report
            .notices
            .iter()
            .any(|n| n.contains("Unknown power glyph NAMEGND123"))
    );
    for (input, roles) in [
        (stock.replace("power_out", "power_in"), [false, false]),
        (stock.replace("power_in", "power_out"), [true, true]),
        (sheet.replace("(power)", "(power local)"), [false, true]),
        (
            sheet.replace("(pin power_in line (at 0 0", "(pin power_in line (at 1 0"),
            [false, true],
        ),
    ] {
        std::fs::write(project.with_extension("kicad_sch"), &input).unwrap();
        let (s, _) = kicad_project::convert_schematic(&project).unwrap();
        for (l, driver) in s.schematic.labels.iter().skip(1).zip(roles) {
            assert_eq!(l.is_power_flag(), driver);
            assert_eq!(l.global, !driver && !input.contains("power local"));
        }
        if input.contains("at 1 0 90") {
            assert_eq!(
                s.schematic.labels[1].position.y,
                eda_model::units::parse_length("9", Unit::Millimeter).unwrap()
            );
        }
    }
    for bad in [
        stock.replace("power_out", "passive"),
        sheet.replace("(at 0 0 90)", "(at 0 0 20)"),
        stock.replace("(power)", ""),
        sheet.replace("(power)", ""),
    ] {
        std::fs::write(project.with_extension("kicad_sch"), bad).unwrap();
        assert!(kicad_project::convert_schematic(&project).is_err());
    }
}

#[test]
fn converting_an_existing_global_preserves_real_parts_and_routing() {
    let mut s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_preview/power_io.edaproj"),
    )
    .unwrap();
    let label = s
        .schematic
        .labels
        .iter_mut()
        .find(|l| l.name == "GND")
        .unwrap();
    label.global = true;
    let label_id = label.id;
    let before = label.clone();
    let mut engine = Engine::new(s.clone());
    let result = engine
        .execute(
            engine.revision(),
            Command::SetPowerPort {
                locked: None,
                color: None,
                fields: None,
                mirrored: None,
                hide_name: None,
                label_id,
                style: Some(Ground),
                name: None,
                rotation: None,
                position: None,
            },
        )
        .unwrap();
    let after = engine.snapshot();
    let port = after
        .schematic
        .labels
        .iter()
        .find(|l| l.id == label_id)
        .unwrap();
    assert_eq!(
        (port.name.clone(), port.position),
        (before.name, before.position)
    );
    assert_eq!(port.power.as_ref().unwrap().style, Ground);
    assert_eq!(s.schematic.components, after.schematic.components);
    assert_eq!(s.footprints, after.footprints);
    assert_eq!(s.pcb, after.pcb);
    assert_eq!(
        eda_engine::assembly::bom_csv(&s),
        eda_engine::assembly::bom_csv(after)
    );
    assert!(eco::propose(after, engine.revision()).rows.is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(s.schematic.labels, engine.snapshot().schematic.labels);
}

#[test]
fn caption_offsets_round_trip_independently_without_electrical_edits() {
    use eda_engine::commands::CaptionField::*;
    use eda_model::Point;
    let mut state = fixture::power_io();
    let part = &mut state.schematic.components[0];
    part.rotation = 90;
    part.mirrored = true;
    let id = part.id;
    let origin = part.position;
    let mut engine = Engine::new(state.clone());
    let edit = |field, position| Command::SetSchematicTextPosition {
        object_id: id,
        field,
        position,
    };
    for (field, x) in [(Designator, 20), (Value, 30)] {
        engine
            .execute(engine.revision(), edit(field, Some(mm(x))))
            .unwrap();
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let saved = load_project(&path).unwrap();
    let c = saved
        .schematic
        .components
        .iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(c.position, origin);
    for (offset, x) in [
        (c.part_options.designator_offset, 20),
        (c.part_options.value_offset, 30),
    ] {
        let delta = eda_engine::geometry::rotate(offset.unwrap(), c.rotation, c.mirrored);
        assert_eq!(
            Point::new(origin.x + delta.x, origin.y + delta.y),
            mm(x).to_native().unwrap()
        );
    }
    assert_eq!(engine.snapshot().schematic.wires, state.schematic.wires);
    assert_eq!(engine.snapshot().pcb, state.pcb);
    assert!(
        engine
            .execute(engine.revision(), edit(Power, Some(mm(22))))
            .is_err()
    );
    let reset = engine
        .execute(engine.revision(), edit(Designator, None))
        .unwrap();
    let opts = &engine.snapshot().schematic.components[0].part_options;
    assert!(opts.designator_offset.is_none());
    assert_eq!(opts.value_offset, c.part_options.value_offset);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: reset.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(
        engine.snapshot().schematic.components[0].part_options,
        c.part_options
    );
}

#[test]
fn caption_group_is_atomic_and_undo_restores_automatic_positions() {
    use eda_engine::commands::CaptionField::*;
    let mut state = fixture::power_io();
    let a = state.schematic.components[0].id;
    let b = state.schematic.components[1].id;
    let label = &mut state.schematic.labels[0];
    label.global = true;
    label.power = Some(eda_model::schematic::PowerPort {
        custom: None,
        mirrored: false,
        hide_name: false,
        style: Ground,
        rotation: 90,
        caption_rotation: None,
        caption_offset: None,
    });
    let rail = label.id;
    let mut engine = Engine::new(state.clone());
    let rev = engine.revision();
    let group = |last| Command::SetSchematicTextPositions {
        positions: vec![
            (a, Designator, mm(11)),
            (a, Value, mm(13)),
            (b, Value, mm(17)),
            (last, Power, mm(31)),
        ],
    };
    assert!(engine.execute(rev, group(a)).is_err());
    assert_eq!(engine.snapshot().schematic, state.schematic);
    let change = engine.execute(rev, group(rail)).unwrap();
    let moved = engine.snapshot();
    let expected = &moved.schematic.components[0].part_options;
    assert!(expected.designator_offset.is_some() && expected.value_offset.is_some());
    assert!(
        moved.schematic.components[1]
            .part_options
            .value_offset
            .is_some()
    );
    assert!(
        moved.schematic.labels[0]
            .power
            .as_ref()
            .unwrap()
            .caption_offset
            .is_some()
    );
    assert_eq!(
        moved.schematic.labels[0].position,
        state.schematic.labels[0].position
    );
    assert_eq!(moved.schematic.wires, state.schematic.wires);
    assert_eq!(moved.schematic.bindings, state.schematic.bindings);
    assert_eq!(moved.pcb, state.pcb);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("group.edaproj");
    save_all(&path, moved).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(reopened.schematic.components, moved.schematic.components);
    assert_eq!(reopened.schematic.labels, moved.schematic.labels);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: change.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(
        engine.snapshot().schematic.components,
        state.schematic.components
    );
    assert_eq!(engine.snapshot().schematic.labels, state.schematic.labels);
}

#[test]
fn conversion_checks_all_islands_and_is_graphical_only() {
    for modern in [false, true] {
        let mut s = fixture::empty_project("Convert");
        if !modern {
            s.manifest.extensions.clear();
        }
        for (index, name) in ["VCC", "vcc", "VCC"].into_iter().enumerate() {
            s.schematic.labels.push(eda_model::NetLabel {
                id: Id::new_v4(),
                sheet_id: s.schematic.sheets[0].id,
                global: index != 2,
                name: name.into(),
                position: mm(10 + index as i32 * 10).to_native().unwrap(),
                color: None,
                style: Default::default(),
                power: None,
            });
        }
        let id = s.schematic.labels[0].id;
        let convert = |label_id, name, position| Command::SetPowerPort {
            locked: None,
            color: None,
            fields: None,
            label_id,
            name,
            position,
            rotation: None,
            style: Some(Bar),
            hide_name: Some(true),
            mirrored: Some(true),
        };
        let mut e = Engine::new(s.clone());
        let rev = e.revision();
        for bad in [
            convert(s.schematic.labels[2].id, None, None),
            convert(id, Some("other".into()), None),
            convert(id, None, Some(mm(50))),
        ] {
            assert!(e.execute(rev, bad).is_err());
            assert_eq!(e.revision(), rev);
            assert_eq!(e.snapshot().schematic, s.schematic);
        }
        let before = connectivity::compile(&s);
        let result = e.execute(rev, convert(id, None, None));
        if !modern {
            assert_eq!(before.len(), 1);
            assert!(result.is_err());
            assert_eq!(e.revision(), rev);
            assert!(e.undo_tip().is_none());
            assert_eq!(e.snapshot().schematic, s.schematic);
        } else {
            result.unwrap();
            assert_eq!(before.len(), 3);
            let after = connectivity::compile(e.snapshot());
            assert_eq!(before.len(), after.len());
            assert!(before.iter().all(|net| after.contains(net)));
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("Convert.edaproj");
            save_all(&path, e.snapshot()).unwrap();
            let reopened = load_project(&path).unwrap();
            let p = reopened
                .schematic
                .labels
                .iter()
                .find(|l| l.id == id)
                .unwrap()
                .power
                .as_ref()
                .unwrap();
            assert!(p.mirrored && p.hide_name && p.style == Bar);
        }
    }
}

#[test]
fn power_edits_reject_role_changes_and_non_scalar_names_atomically() {
    let s = fixture::empty_project("Role");
    let sheet_id = s.schematic.sheets[0].id;
    let mut e = Engine::new(s);
    for (x, style, other) in [(10, Flag, Ground), (20, Ground, Flag)] {
        let before = e.revision();
        let label_id = e
            .execute(
                before,
                Command::PlacePowerPort {
                    sheet_id,
                    position: mm(x),
                    style,
                    rotation: 0,
                    name: None,
                    mirrored: false,
                    hide_name: false,
                },
            )
            .unwrap()
            .changed_object_ids[0];
        let current = e.revision();
        let saved = e.snapshot().schematic.clone();
        let edit = |style, name| Command::SetPowerPort {
            locked: None,
            color: None,
            fields: None,
            label_id,
            style,
            name,
            position: None,
            rotation: None,
            mirrored: None,
            hide_name: None,
        };
        assert!(e.execute(before, edit(None, None)).is_err());
        assert!(
            e.execute(
                current,
                edit(Some(other), Some(other.default_name().into()))
            )
            .is_err()
        );
        for name in ["", " GND", "A[2..0]", "A\nB"] {
            assert!(e.execute(current, edit(None, Some(name.into()))).is_err());
        }
        if style == Flag {
            assert!(
                e.execute(current, edit(None, Some("SUPPLY".into())))
                    .is_err()
            );
        }
        assert_eq!(current, e.revision());
        assert_eq!(saved, e.snapshot().schematic);
    }
}

#[test]
fn printed_earth_is_distinguishable_without_a_name() {
    use eda_engine::publishing::{Print, schematic_page};
    let s = fixture::empty_project("Returns");
    let sheet_id = s.schematic.sheets[0].id;
    let render = |style| {
        let mut engine = Engine::new(s.clone());
        engine
            .execute(
                engine.revision(),
                Command::PlacePowerPort {
                    sheet_id,
                    position: mm(20),
                    style,
                    mirrored: true,
                    rotation: 90,
                    hide_name: true,
                    name: Some("HIDDEN_RAIL".into()),
                },
            )
            .unwrap();
        let svg = schematic_page(engine.snapshot(), &Print::default(), 0)
            .unwrap()
            .svg;
        assert!(!svg.contains("HIDDEN_RAIL"));
        svg.matches("<circle ").count()
    };
    assert_eq!(render(Earth), render(Ground) + 1);
}

#[test]
fn authored_caption_orientation_tracks_owner_and_prints_at_center() {
    use eda_engine::commands::{CaptionField::*, caption_rotation};
    let mut s = fixture::power_io();
    let c = &mut s.schematic.components[0];
    let id = c.id;
    c.rotation = 90;
    c.mirrored = true;
    c.part_options.lock_designator = true;
    c.part_options.value_offset = Some(eda_model::Point::new(-55, 100));
    let saved = c.clone();
    let mut engine = Engine::new(s);
    let edit = |angle| Command::SetSchematicCaptions {
        placements: vec![(id, Designator, mm(13), angle)],
    };
    let rev = engine.revision();
    assert!(engine.execute(rev, edit(15)).is_err());
    for a in [0, 90, 180, 270] {
        engine.execute(engine.revision(), edit(a)).unwrap();
        let s = engine.snapshot();
        let c = &s.schematic.components[0];
        let local = c.part_options.designator_rotation;
        assert!(local.is_some());
        assert_eq!(caption_rotation(local, 90, true), a);
        assert_eq!(caption_rotation(local, 180, true), (a + 90) % 360);
        assert_eq!(caption_rotation(local, 90, false), (540 + 180 - a) % 360);
        assert_eq!(caption_rotation(c.part_options.value_rotation, 90, true), 0);
        assert_eq!(c.position, saved.position);
        assert_eq!(c.part_options.value_offset, saved.part_options.value_offset);
        let page = &eda_engine::publishing::schematics(s, &Default::default()).unwrap()[0];
        let expected = format!("rotate({a})\" text-anchor=\"middle\">");
        assert!(page.svg.contains(&expected));
    }
    assert!(engine.execute(rev, edit(0)).is_err());
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(
        reopened.schematic.components[0].part_options,
        engine.snapshot().schematic.components[0].part_options
    );
    let tx = engine
        .execute(
            engine.revision(),
            Command::SetSchematicTextPosition {
                object_id: id,
                field: Designator,
                position: None,
            },
        )
        .unwrap();
    let opts = &engine.snapshot().schematic.components[0].part_options;
    assert!(opts.designator_offset.is_none() && opts.designator_rotation.is_none());
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: tx.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(
        reopened.schematic.components[0].part_options,
        engine.snapshot().schematic.components[0].part_options
    );
}
