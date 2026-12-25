//! M4. No source sidecars or installed library are available after conversion.
use eda_engine::{
    Command, Coordinate, Engine, eco,
    kicad_project::{Input, convert_project, convert_selection},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{DocumentKind, ProjectState, Unit};
use std::{
    fs,
    path::{Path, PathBuf},
};

const SYMBOL: &str =
    include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym");
const FP: &str =
    include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-AXIAL.kicad_mod");
fn files(dir: &Path) -> [PathBuf; 2] {
    let folder = dir.join("Library files/Copperfold.pretty");
    fs::create_dir_all(&folder).unwrap();
    let sym = dir.join("My parts.kicad_sym");
    let fp = folder.join("CF-AXIAL.kicad_mod");
    fs::write(&sym, SYMBOL).unwrap();
    fs::write(&fp, FP).unwrap();
    [sym, fp]
}
fn dual() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules/Dual.kicad_pro")
}
fn offline(path: &Path, s: &ProjectState) -> Engine {
    save_all(path, s).unwrap();
    Engine::new(load_project(path).unwrap())
}
fn transfer(e: &mut Engine, path: &Path, count: usize) {
    let s = e.snapshot();
    let part = s
        .schematic
        .components
        .iter()
        .find(|c| {
            s.footprints
                .footprints
                .iter()
                .any(|fp| Some(fp.id) == c.footprint_id && fp.name == "CF-AXIAL")
        })
        .unwrap();
    let symbol = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == part.symbol_id)
        .unwrap();
    let fp = s
        .footprints
        .footprints
        .iter()
        .find(|fp| Some(fp.id) == part.footprint_id)
        .unwrap()
        .clone();
    let bindings = s
        .schematic
        .bindings
        .iter()
        .filter(|b| b.component_id == part.id)
        .collect::<Vec<_>>();
    assert_eq!(bindings.len(), count);
    for b in bindings {
        let pin = symbol
            .pins
            .iter()
            .find(|pin| pin.id == b.symbol_pin_id)
            .unwrap();
        let pad = fp
            .pads
            .iter()
            .find(|pad| pad.id == b.footprint_pad_id)
            .unwrap();
        assert_eq!(pin.number, pad.number);
    }
    let proposal = eco::propose(s, e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    let reviewed = offline(path, e.snapshot());
    let s = reviewed.snapshot();
    let placed = s
        .pcb
        .components
        .iter()
        .find(|c| c.footprint_id == fp.id)
        .unwrap();
    let pads = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == placed.id)
        .collect::<Vec<_>>();
    assert_eq!(pads.len(), count);
    for land in fp.pads {
        assert!(
            pads.iter()
                .any(|p| p.footprint_pad_id == land.id && p.number == land.number)
        );
    }
}

#[test]
fn design_and_library_placement_preserve_repeated_lands_offline() {
    let src = tempfile::tempdir().unwrap();
    let files = files(src.path());
    let repeated = FP.replace(
        "(fp_line",
        "(units(unit(name B)(pins K))(unit(name A)(pins K A)))(duplicate_pad_numbers_are_jumpers no)(pad K smd rect (at 5 5) (size 1 1) (layers F.Cu)) (fp_line",
    );
    fs::write(&files[1], repeated).unwrap();
    let (baseline, _) = convert_project(&dual()).unwrap();
    let (s, r) = convert_selection(Some(&dual()), false, &files).unwrap();
    assert!(r.library_summary.unwrap().contains("1 linked"));
    assert!(
        r.inputs
            .values()
            .any(|line| line.contains("Linked Copperfold:CF-AXIAL · pins A, K"))
    );
    assert_eq!(
        s.schematic.components.len(),
        baseline.schematic.components.len()
    );
    assert_eq!(s.pcb.pads.len(), baseline.pcb.pads.len());
    assert_eq!(
        s.pcb
            .components
            .iter()
            .map(|c| c.position)
            .collect::<Vec<_>>(),
        baseline
            .pcb
            .components
            .iter()
            .map(|c| c.position)
            .collect::<Vec<_>>()
    );
    let symbol = s.symbols.symbols.last().unwrap();
    let fp = s.footprints.footprints.last().unwrap();
    assert_eq!(symbol.import.as_ref().unwrap().footprint_id, fp.id);
    assert_eq!(fp.details.kicad_id.as_deref(), Some("Copperfold:CF-AXIAL"));
    let units = fp.details.units.as_ref().unwrap();
    assert_eq!(units[0].name, "B");
    assert_eq!(units[1].pins, ["K", "A"]);
    assert_eq!(fp.details.duplicate_pad_numbers_are_jumpers, Some(false));
    let pos = |mm| eda_model::units::parse_length(mm, Unit::Millimeter).unwrap();
    assert_eq!(
        fp.pads
            .iter()
            .map(|p| (p.number.as_str(), p.position.x, p.position.y))
            .collect::<Vec<_>>(),
        [
            ("K", pos("2"), pos("-1")),
            ("A", pos("-2"), pos("1")),
            ("K", pos("5"), pos("-5"))
        ]
    );
    drop(src);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Dual.edaproj");
    let mut e = offline(&path, &s);
    e.execute(
        e.revision(),
        Command::AddComponent {
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: None,
            sheet_id: s.schematic.sheets[0].id,
            symbol_id: symbol.id,
            position: Coordinate {
                x: "15".into(),
                y: "20".into(),
                unit: Unit::Millimeter,
            },
            rotation: 90,
            designator: "D3".into(),
            value: "LED".into(),
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.components, s.schematic.components);
    assert_eq!(e.snapshot().schematic.bindings, s.schematic.bindings);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    transfer(&mut offline(&path, e.snapshot()), &path, 3);
}

#[test]
fn property_only_lamp_requires_deliberate_binding() {
    let src = tempfile::tempdir().unwrap();
    let files = files(src.path());
    let sheet = src.path().join("Lamp.kicad_sch");
    let drawing = include_str!("../../../fixtures/kicad_rules/Channel.kicad_sch")
        .split_once("(instances")
        .unwrap()
        .0;
    fs::write(
        &sheet,
        format!(
            "{}))",
            drawing.replace("Library:Unpublished", "Copperfold:CF-AXIAL")
        ),
    )
    .unwrap();
    let (s, _) = convert_selection(Some(&sheet), false, &files[1..]).unwrap();
    let c = &s.schematic.components[0];
    assert!(c.footprint_id.is_none() && s.schematic.bindings.is_empty());
    drop(src);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Lamp.edaproj");
    let mut e = offline(&path, &s);
    e.add_document(&path, DocumentKind::Pcb, None, None)
        .unwrap();
    e.execute(
        e.revision(),
        Command::SetComponent {
            component_id: c.id,
            designator: None,
            value: None,
            footprint_id: Some(Some(s.footprints.footprints[0].id)),
        },
    )
    .unwrap();
    transfer(&mut offline(&path, e.snapshot()), &path, 2);
}

#[test]
fn separate_files_and_inheritance() {
    let src = tempfile::tempdir().unwrap();
    let [sym, fp] = files(src.path());
    let body = format!(
        "{} (symbol Derived (extends CF-D2)))",
        SYMBOL.trim().strip_suffix(')').unwrap()
    );
    fs::write(&sym, body).unwrap();
    let dst = tempfile::tempdir().unwrap();
    for (i, selected) in [
        vec![sym.clone()],
        vec![fp.clone()],
        vec![sym.clone(), fp.clone()],
    ]
    .iter()
    .enumerate()
    {
        let (s, r) = convert_selection(None, false, selected).unwrap();
        assert!(r.input == Input::Libraries && !r.comparison_available && r.nets.is_empty());
        assert_eq!(s.manifest.documents.len(), 2);
        assert_eq!(s.symbols.symbols.len(), if i == 1 { 0 } else { 2 });
        assert_eq!(s.footprints.footprints.len(), usize::from(i != 0));
        assert!(
            s.symbols
                .symbols
                .iter()
                .all(|v| v.import.is_some() == (i == 2))
        );
        let case = dst.path().join(format!("case{i}"));
        fs::create_dir(&case).unwrap();
        let path = case.join("Project.edaproj");
        let e = offline(&path, &s);
        assert_eq!(e.snapshot().symbols, s.symbols);
        assert_eq!(e.snapshot().footprints, s.footprints);
        assert!(
            eco::propose(e.snapshot(), e.revision())
                .pending_count()
                .is_err()
        );
        assert!(
            !fs::read_to_string(path)
                .unwrap()
                .contains(src.path().to_str().unwrap())
        );
    }
    let other = src.path().join("CF-AXIAL.kicad_mod");
    fs::copy(&fp, &other).unwrap();
    for model in [other, fp.clone()] {
        let mismatch = model == fp;
        if mismatch {
            fs::write(&fp, FP.replace("\"K\"", "\"Z\"")).unwrap();
        }
        let (s, r) = convert_selection(None, false, &[sym.clone(), model]).unwrap();
        if mismatch {
            assert!(
                r.notices
                    .iter()
                    .any(|note| note.contains("pins A, K · pads A, Z"))
            );
        }
        assert!(s.symbols.symbols.iter().all(|s| s.import.is_none()));
        assert!(
            r.notices
                .iter()
                .any(|s| s.contains("Unbound") && s.contains("Copperfold:CF-AXIAL"))
        );
    }
}

#[test]
fn attribution_and_recovery() {
    let src = tempfile::tempdir().unwrap();
    let [sym, fp] = files(src.path());
    let fail = |design: Option<&Path>, paths: &[PathBuf], message: &str| {
        let e = convert_selection(design, false, paths)
            .err()
            .expect("unsafe conversion");
        let text = format!("{e:#}");
        assert!(
            text.contains(message) && text.contains(paths.last().unwrap().to_str().unwrap()),
            "{text}"
        );
    };
    let second = src.path().join("Second.kicad_sym");
    for (data, why) in [
        (SYMBOL, "Duplicate symbol"),
        ("(", "unterminated"),
        (
            "(kicad_symbol_lib(symbol X(extends Y))(symbol Y(extends X)))",
            "cyclic",
        ),
        (
            "(kicad_symbol_lib(symbol X(extends CF-D2)))",
            "missing inherited",
        ),
    ] {
        fs::write(&second, data).unwrap();
        fail(None, &[sym.clone(), second.clone()], why);
    }
    let duplicate = src.path().join("Other.pretty/CF-AXIAL.kicad_mod");
    fs::create_dir(duplicate.parent().unwrap()).unwrap();
    fs::copy(&fp, &duplicate).unwrap();
    fail(None, &[fp.clone(), duplicate], "Duplicate library filename");
    fail(None, &[src.path().join("legacy.lib")], "modern KiCad");
    for (data, why) in [
        (
            FP.replace("thru_hole rect", "thru_hole trapezoid"),
            "unsupported",
        ),
        (FP.replace("1.4 1.6", "1.4 1.6 2"), "Malformed"),
        (FP.replace("0.7", "12"), "Invalid land"),
    ] {
        fs::write(&fp, data).unwrap();
        fail(None, &[sym.clone(), fp.clone()], why);
    }
    fs::write(&fp, FP.replace("CF-AXIAL", "Edited")).unwrap();
    fail(Some(&dual()), std::slice::from_ref(&fp), "already occurs");
    fs::write(&fp, FP).unwrap();
    convert_selection(Some(&dual()), false, &[sym, fp]).unwrap();
}

#[test]
fn missing_qualifier_remains_placeable_and_assignable_after_source_retirement() {
    let src = tempfile::tempdir().unwrap();
    let [sym, original] = files(src.path());
    let other = src.path().join("Elsewhere.pretty/CF-AXIAL.kicad_mod");
    fs::create_dir(other.parent().unwrap()).unwrap();
    fs::rename(original, &other).unwrap();
    let (s, _) = convert_selection(None, false, &[sym, other]).unwrap();
    drop(src);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Offline.edaproj");
    let mut e = offline(&path, &s);
    let symbol = &s.symbols.symbols[0];
    assert!(symbol.import.is_none());
    let copy = eda_engine::free_symbols::Definition::new(s.symbols.id, "symbols.cfschlib", symbol);
    copy.validate().unwrap();
    let mut foreign = eda_engine::fixture::empty_project("Other");
    let before = foreign.schematic.clone();
    copy.acquire(&mut foreign).unwrap();
    assert!(foreign.symbols.symbols.contains(symbol));
    assert_eq!(before, foreign.schematic);
    e.add_document(&path, DocumentKind::Schematic, None, None)
        .unwrap();
    e.add_document(&path, DocumentKind::Pcb, None, None)
        .unwrap();
    e.execute(
        e.revision(),
        Command::AddComponent {
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: None,
            sheet_id: e.snapshot().schematic.sheets[0].id,
            symbol_id: symbol.id,
            position: Coordinate {
                x: "12".into(),
                y: "13".into(),
                unit: Unit::Millimeter,
            },
            rotation: 0,
            designator: "D1".into(),
            value: "LED".into(),
        },
    )
    .unwrap();
    let c = &e.snapshot().schematic.components[0];
    assert!(c.footprint_id.is_none());
    e.execute(
        e.revision(),
        Command::SetComponent {
            component_id: c.id,
            value: None,
            designator: None,
            footprint_id: Some(Some(s.footprints.footprints[0].id)),
        },
    )
    .unwrap();
    transfer(&mut offline(&path, e.snapshot()), &path, 2);
}

#[test]
fn multi_unit_matching_and_conflicting_properties() {
    let src = tempfile::tempdir().unwrap();
    let inputs = files(src.path());
    let split = SYMBOL.replace(
        "(pin passive line (at 3",
        ") (symbol CF-D2_2_1 (pin passive line (at 3",
    );
    fs::write(&inputs[0], &split).unwrap();
    let (s, r) = convert_selection(None, false, &inputs).unwrap();
    assert_eq!(s.symbols.symbols.len(), 2);
    for (i, sym) in s.symbols.symbols.iter().enumerate() {
        assert_eq!(usize::from(sym.unit.unwrap().number), i + 1);
        assert_eq!(
            sym.import.as_ref().unwrap().footprint_id,
            s.footprints.footprints[0].id
        );
    }
    assert!(r.inputs.values().any(|v| v.contains("2 (style 1)")));
    fs::write(&inputs[0], split.replace(r#"(number "K")"#, "(number A)")).unwrap();
    let error = convert_selection(None, false, &inputs[..1])
        .err()
        .expect("duplicate across units");
    let message = format!("{error:#}");
    assert!(
        message.contains("My parts.kicad_sym")
            && message.contains("Symbol CF-D2")
            && message.contains("Pin A")
    );
    for bad in [
        SYMBOL.replace(
            "(property \"MP\"",
            "(property Footprint Other) (property \"MP\"",
        ),
        SYMBOL.replace("(number \"A\")", "(number \"K\")"),
        SYMBOL.replace("(length 2)", "(length -1)"),
    ] {
        fs::write(&inputs[0], bad).unwrap();
        assert!(convert_selection(None, false, &inputs).is_err());
    }
}

#[test]
fn model_and_pin_identifiers_require_one_value_and_correct_parent() {
    let src = tempfile::tempdir().unwrap();
    let inputs = files(src.path());
    for (from, to, why) in [
        (r#"(number "K")"#, "(number K C)", "number K"),
        (
            r#""Copperfold:CF-AXIAL")"#,
            r#""Copperfold:CF-AXIAL" "Foo")"#,
            "property Footprint",
        ),
        ("CF-D2_1_1", "Different_1_1", "does not belong"),
        ("CF-D2_1_1", "CF-D2_2_1", "Missing unit"),
        (
            r#"(name "Cathode")"#,
            "(name Cathode Extra)",
            "name Cathode",
        ),
    ] {
        fs::write(&inputs[0], SYMBOL.replace(from, to)).unwrap();
        let error = convert_selection(None, false, &inputs)
            .err()
            .expect("conflicting identity accepted");
        let message = format!("{error:#}");
        assert!(
            message.contains("My parts.kicad_sym") && message.contains(why),
            "{message}"
        );
    }
    let nested = SYMBOL
        .replace(r#"(number "K")"#, "(number K (effects (font (size 1 1))))")
        .replace(
            r#""Copperfold:CF-AXIAL")"#,
            r#""Copperfold:CF-AXIAL" (at 0 0 0) (hide yes) (effects (font (size 1 1))))"#,
        );
    fs::write(&inputs[0], nested).unwrap();
    let (s, _) = convert_selection(None, false, &inputs).unwrap();
    assert_eq!(
        s.symbols.symbols[0].import.as_ref().unwrap().footprint_id,
        s.footprints.footprints[0].id
    );
}

#[test]
fn single_common_unit_is_placeable_with_and_without_a_model() {
    let src = tempfile::tempdir().unwrap();
    let inputs = files(src.path());
    fs::write(&inputs[0], SYMBOL.replace("CF-D2_1_1", "CF-D2_0_1")).unwrap();
    for files in [&inputs[..1], &inputs[..]] {
        let (state, _) = convert_selection(None, false, files).unwrap();
        let symbol = &state.symbols.symbols[0];
        assert_eq!(symbol.import.is_some(), files.len() == 2);
        assert!(symbol.unit.is_none() && symbol.pins.iter().all(|p| !p.shared));
        let free =
            eda_engine::free_symbols::Definition::new(state.symbols.id, "symbols.cfschlib", symbol);
        free.validate().unwrap();
    }
    fs::write(
        &inputs[0],
        SYMBOL.replace(r#"(number "K")"#, r#"(number " A ")"#),
    )
    .unwrap();
    for files in [&inputs[..1], &inputs[..]] {
        let error = convert_selection(None, false, files)
            .err()
            .expect("duplicate free schematic terminal");
        assert!(format!("{error:#}").contains("duplicate terminal"));
    }
}

#[test]
fn j3_library_defaults_and_pin_customization_survive_offline_placement() -> anyhow::Result<()> {
    use eda_engine::parameters::{fields, pin_labels};
    use eda_model::schematic::PinLabelPosition;
    let src = tempfile::tempdir()?;
    let files = files(src.path());
    fs::write(
        &files[0],
        SYMBOL.replace(
            "(property \"Reference\" \"D\")",
            r#"(property "Reference" "D"(at 0 4 0)(effects(font(size 1 1))))
        (property "Lot" "A"(at 3 7 0)(show_name yes)(effects(font(size 1 1))))"#,
        ),
    )?;
    let (s, _) = convert_selection(Some(&dual()), false, &files)?;
    drop(src);
    let dst = tempfile::tempdir()?;
    let path = dst.path().join("Dual.cfproj");
    let mut e = offline(&path, &s);
    let mut sym = s
        .symbols
        .symbols
        .iter()
        .find(|s| s.display.fields.iter().any(|f| f.key == "Lot"))
        .unwrap()
        .clone();
    let f = sym
        .display
        .fields
        .iter_mut()
        .find(|f| f.key == "Lot")
        .unwrap();
    f.offset.x = 800_000;
    let p = sym
        .display
        .pin_text
        .get_mut(&sym.pins.iter().find(|p| p.number == "A").unwrap().id)
        .unwrap();
    p.name.custom_position = Some(PinLabelPosition {
        margin: 100_000,
        distance: 100_000,
        perpendicular: true,
        to_shoulder: true,
    });
    let mut font = p.number.font.clone();
    font.color = Some([8, 9, 10]);
    p.number.custom_font = Some(font);
    e.execute(
        e.revision(),
        Command::UpdateLibraryUnits {
            family_id: sym.id,
            units: vec![sym.clone()],
        },
    )?;
    e.execute(
        e.revision(),
        Command::AddComponent {
            symbol_id: sym.id,
            designator: "D3".into(),
            value: "LED".into(),
            sheet_id: s.schematic.sheets[0].id,
            position: Coordinate {
                x: "15".into(),
                y: "20".into(),
                unit: Unit::Millimeter,
            },
            rotation: 0,
            mirrored: false,
            package_id: None,
            catalog_part: None,
            footprint_id: None,
            cut_wire: None,
        },
    )?;
    let reopened = offline(&path, e.snapshot());
    let s = reopened.snapshot();
    let owner = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "D3")
        .unwrap();
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == owner.symbol_id)
        .unwrap();
    assert_eq!(
        fields(sym, &owner.part_options)
            .find(|f| f.key == "Lot")
            .unwrap()
            .offset
            .x,
        800_000
    );
    let labels = pin_labels(sym, &sym.pins[0], (0, false)).unwrap();
    assert_eq!(labels[0].1.angle, 270);
    assert_eq!(labels[1].1.angle, 0);
    assert_eq!(labels[1].1.font.color, Some([8, 9, 10]));
    Ok(())
}

#[test]
fn pinless_library_is_placeable_after_source_retirement() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let inputs = files(src.path());
    fs::write(
        &inputs[0],
        format!(
            "{}(in_bom no)(in_pos_files no)(exclude_from_sim yes)(symbol \"CF-D2_1_1\"(circle(center 0 0)(radius 2)(stroke(width 0.15)(type default))(fill(type none))))))",
            SYMBOL.split_once("(symbol \"CF-D2_1_1\"").unwrap().0
        ),
    )?;
    fs::write(
        &inputs[1],
        r#"(footprint "CF-AXIAL"(layer F.Cu)(pad "" np_thru_hole circle(at 0 0)(size 2 2)(drill 2)(layers *.Cu B.Mask)))"#,
    )?;
    for selected in [&inputs[..1], &inputs[1..], &inputs[..]] {
        let (s, _) = convert_selection(None, false, selected)?;
        let dst = tempfile::tempdir()?;
        offline(&dst.path().join("Library.cfproj"), &s);
    }
    let (s, _) = convert_selection(Some(&dual()), false, &inputs)?;
    drop(src);
    let dst = tempfile::tempdir()?;
    let path = dst.path().join("Dual.cfproj");
    let mut engine = offline(&path, &s);
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|s| s.pins.is_empty())
        .unwrap();
    engine.execute(
        engine.revision(),
        Command::AddComponent {
            symbol_id: sym.id,
            designator: "D3".into(),
            value: "Mount".into(),
            sheet_id: s.schematic.sheets[0].id,
            position: Coordinate {
                x: "15".into(),
                y: "20".into(),
                unit: Unit::Millimeter,
            },
            rotation: 0,
            mirrored: false,
            package_id: None,
            catalog_part: None,
            footprint_id: None,
            cut_wire: None,
        },
    )?;
    let c = engine.snapshot().schematic.components.last().unwrap();
    assert_eq!(c.part_options.component_type(), "Graphical (linked)");
    assert!(c.part_options.exclude_from_sim && c.part_options.exclude_from_pos_files);
    transfer(&mut engine, &path, 0);
    Ok(())
}

#[test]
fn derived_hardware_flattens_immediate_parent_exclusions_and_root_dnp() -> anyhow::Result<()> {
    use eda_engine::library::open_source;
    use eda_model::schematic::HardwareDefaults;
    let src = tempfile::tempdir()?;
    let inputs = files(src.path());
    let text = format!(
        r#"{}(in_bom no)(in_pos_files no)(on_board no)(exclude_from_sim yes)(dnp yes)
        (symbol "CF-D2_1_1"(circle(center 0 0)(radius 2)(stroke(width 0.15)(type default))(fill(type none)))))
        (symbol Middle(extends CF-D2)(in_bom yes)(in_pos_files yes)(on_board yes)(exclude_from_sim no)(dnp no))
        (symbol Derived(extends Middle)(in_bom no)(in_pos_files no)(on_board no)(exclude_from_sim yes)(dnp no)))"#,
        SYMBOL.split_once("(symbol \"CF-D2_1_1\"").unwrap().0
    );
    fs::write(&inputs[0], &text)?;
    fs::write(
        &inputs[1],
        r#"(footprint "CF-AXIAL"(layer F.Cu)(pad "" np_thru_hole circle(at 0 0)(size 2 2)(drill 2)(layers *.Cu B.Mask)))"#,
    )?;
    let (s, _) = convert_selection(None, false, &inputs)?;
    let pkg = open_source("kicad", src.path().to_str().unwrap())?;
    for (name, included) in [("CF-D2", false), ("Middle", false), ("Derived", true)] {
        let expected = Some(HardwareDefaults {
            in_bom: Some(included),
            in_pos_files: Some(included),
            on_board: Some(included),
            exclude_from_sim: Some(!included),
            dnp: Some(true),
        });
        let sym = s.symbols.symbols.iter().find(|s| s.name == name).unwrap();
        assert_eq!(sym.display.hardware, expected);
        assert_eq!(pkg.resolve(name)?.symbol.display.hardware, expected);
    }
    fs::write(
        &inputs[0],
        text.replace(
            "(extends Middle)(in_bom no)",
            "(extends Middle)(in_bom maybe)",
        ),
    )?;
    assert!(convert_selection(None, false, &inputs).is_err());
    assert!(
        open_source("kicad", src.path().to_str().unwrap())?
            .resolve("Derived")
            .is_err()
    );
    Ok(())
}
