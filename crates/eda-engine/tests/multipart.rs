use eda_engine::{
    Command, Coordinate, Engine, assembly, checks, eco, fixture, library::open_source,
};
use eda_model::{Point, Unit};
use std::path::Path;

fn at(x: i64, y: i64) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Native,
    }
}
fn apply(engine: &mut Engine, cmd: Command) {
    engine.execute(engine.revision(), cmd).unwrap();
}
fn transfer(engine: &mut Engine) {
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert!(proposal.rows.iter().all(|r| r.valid), "{:?}", proposal.rows);
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    apply(
        engine,
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    );
}

#[test]
fn split_quad_nor_uses_one_package_across_sheets_and_reopens_offline() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/libraries/kicad-74hc02");
    let part = open_source("kicad", path.to_str().unwrap())
        .unwrap()
        .resolve("74HC02")
        .unwrap();
    let symbols = std::iter::once(&part.symbol)
        .chain(&part.other_units)
        .collect::<Vec<_>>();
    let normal = |n| {
        *symbols
            .iter()
            .find(|s| s.unit.is_some_and(|u| u.number == n && u.style == 1))
            .unwrap()
    };
    let mut eng = Engine::new(fixture::empty_project("Multi"));
    let root = eng.snapshot().schematic.sheets[0].id;
    apply(
        &mut eng,
        Command::AddChildSheet {
            parent: root,
            name: "Supply".into(),
            position: at(1000000, 1000000),
        },
    );
    let child = eng.snapshot().schematic.sheets[1].id;
    apply(
        &mut eng,
        Command::ImportLibraryPart {
            part: Box::new(part.clone()),
        },
    );
    let make = |n, package_id, sheet_id, designator: &str| Command::AddComponent {
        catalog_part: None,
        symbol_id: normal(n).id,
        package_id,
        sheet_id,
        designator: designator.into(),
        value: "74HC02".into(),
        position: at(i64::from(n) * 12000000, 12000000),
        rotation: 0,
        mirrored: false,
        footprint_id: None,
        cut_wire: None,
    };
    // Keeping every unit inside the repeated definition yields two packages.
    let mut repeated = Engine::new(eng.snapshot().clone());
    apply(&mut repeated, make(1, None, child, "U1"));
    let package = repeated.snapshot().schematic.components[0].package_id;
    for unit in 2..=5 {
        apply(&mut repeated, make(unit, package, child, "U1"));
    }
    apply(
        &mut repeated,
        Command::PlaceSheetInstance {
            parent: root,
            child,
            name: "Supply2".into(),
            position: at(23000000, 1000000),
        },
    );
    transfer(&mut repeated);
    assert_eq!(repeated.snapshot().pcb.components.len(), 2);
    let (_, targets) = eda_engine::simulation::schematic_targets(repeated.snapshot());
    let first = &targets.packages["U1"];
    let second = &targets.packages["U1_Supply2"];
    assert_ne!(first.physical, second.physical);
    let rows = eda_engine::variants::rows(repeated.snapshot());
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].id, rows[1].id), (first.physical, second.physical));
    assert_eq!(
        eda_engine::variants::members(
            repeated.snapshot(),
            &eda_model::project::GroupSource::Document(rows[0].document)
        )
        .len(),
        2
    );
    assert_ne!(first.sections[&1].component, second.sections[&1].component);
    assert_eq!(
        targets.occurrence(second.sections[&2].component),
        Some(("U1_Supply2", 2))
    );
    assert_eq!(
        assembly::bill_of_materials(repeated.snapshot())[0].designators,
        ["U1", "U1_Supply2"]
    );
    apply(&mut eng, make(1, None, root, "U1"));
    let a = eng.snapshot().schematic.components[0].clone();
    let old = eng.revision();
    apply(&mut eng, make(2, a.package_id, root, "U1"));
    assert!(eng.execute(old, make(2, a.package_id, root, "U1")).is_err());
    assert!(
        eng.execute(eng.revision(), make(2, a.package_id, root, "U1"))
            .is_err()
    );
    apply(&mut eng, make(5, a.package_id, child, "U1"));
    {
        use eda_engine::variants::{members, rows};
        use eda_model::project::GroupSource::{Document, SheetSymbol};
        let mut split = eng.snapshot().clone();
        let schematic = &split.schematic;
        let sources = [
            Document(schematic.file_id(&schematic.sheets[0])),
            Document(schematic.file_id(&schematic.sheets[1])),
            SheetSymbol(schematic.sheets[0].symbols[0].id),
        ];
        let representative = rows(&split)[0].source_id;
        for _ in 0..2 {
            assert_eq!(rows(&split).len(), 1);
            assert_eq!(rows(&split)[0].source_id, representative);
            for source in &sources {
                let membership = members(&split, source);
                assert_eq!(
                    membership.keys().copied().collect::<Vec<_>>(),
                    [a.physical_id()]
                );
            }
            split.schematic.components.reverse();
        }
    }
    // The power unit cannot be duplicated independently of the gates.
    let revision = eng.revision();
    assert!(
        eng.execute(
            revision,
            Command::PlaceSheetInstance {
                parent: root,
                child,
                name: "Supply2".into(),
                position: at(23000000, 1000000)
            }
        )
        .is_err()
    );
    assert_eq!(eng.revision(), revision);
    for (unit, pin, name) in [
        (1, "1", "OUT_A"),
        (2, "4", "OUT_B"),
        (5, "7", "GND"),
        (5, "14", "VCC"),
    ] {
        let s = normal(unit);
        let c = eng
            .snapshot()
            .schematic
            .components
            .iter()
            .find(|c| c.symbol_id == s.id)
            .unwrap();
        let delta = s.pins.iter().find(|p| p.number == pin).unwrap().position;
        let pos = Point::new(c.position.x + delta.x, c.position.y + delta.y);
        let sheet = c.sheet_id;
        let tip = at(pos.x + 1000000, pos.y);
        apply(
            &mut eng,
            Command::PlaceWire {
                sheet_id: sheet,
                vertices: vec![at(pos.x, pos.y), tip.clone()],
            },
        );
        apply(
            &mut eng,
            Command::PlaceNetLabel {
                sheet_id: sheet,
                position: tip,
                name: name.into(),
            },
        );
    }
    assert!(
        checks::erc(eng.snapshot())
            .iter()
            .all(|f| f.rule_id != "ERC_DUPLICATE_DESIGNATOR")
    );
    transfer(&mut eng);
    let snapshot = eng.snapshot();
    assert_eq!(snapshot.pcb.components.len(), 1);
    assert_eq!(snapshot.pcb.pads.len(), 14);
    check_model_links(snapshot);
    let first_board = snapshot.pcb.components[0].id;
    for (pin, name) in [("1", "OUT_A"), ("4", "OUT_B"), ("7", "GND"), ("14", "VCC")] {
        let net = snapshot.pcb.nets.iter().find(|n| n.name == name).unwrap();
        assert!(
            snapshot
                .pcb
                .pads
                .iter()
                .any(|p| p.number == pin && p.net_id == Some(net.id))
        );
    }
    assert_eq!(
        assembly::bom_for(snapshot, None, false)[0].designators,
        ["U1"]
    );
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("multi.edaproj");
    eda_format::project_io::save_all(&file, snapshot).unwrap();
    eng = Engine::new(eda_format::project_io::load_project(&file).unwrap());
    assert!(eco::propose(eng.snapshot(), eng.revision()).rows.is_empty());
    for n in [3, 4] {
        apply(&mut eng, make(n, a.package_id, root, "U1"));
    }
    transfer(&mut eng);
    assert_eq!(eng.snapshot().pcb.components.len(), 1);
    apply(&mut eng, make(1, None, root, "U2"));
    transfer(&mut eng);
    assert_eq!(eng.snapshot().pcb.components.len(), 2);
    apply(
        &mut eng,
        Command::DeleteSchematicComponent { component_id: a.id },
    );
    transfer(&mut eng);
    assert!(
        eng.snapshot()
            .pcb
            .components
            .iter()
            .any(|c| c.id == first_board)
    );
    let b = eng
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.symbol_id == normal(2).id)
        .unwrap()
        .id;
    apply(
        &mut eng,
        Command::SetComponentUnit {
            component_id: b,
            symbol_id: normal(1).id,
        },
    );
    assert_eq!(
        eng.snapshot()
            .schematic
            .bindings
            .iter()
            .filter(|p| p.component_id == b)
            .count(),
        3
    );
    apply(
        &mut eng,
        Command::SetComponent {
            component_id: b,
            designator: Some("U8".into()),
            value: None,
            footprint_id: None,
        },
    );
    assert!(
        eng.snapshot()
            .schematic
            .components
            .iter()
            .filter(|c| c.package_id == a.package_id)
            .all(|c| c.designator == "U8")
    );
    transfer(&mut eng);
    assert!(
        eng.snapshot()
            .pcb
            .components
            .iter()
            .any(|c| c.id == first_board && c.designator == "U8")
    );
}

fn gates() -> (Engine, eda_engine::library::LibraryPart) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/libraries/kicad-74hc02");
    let part = open_source("kicad", path.to_str().unwrap())
        .unwrap()
        .resolve("74HC02")
        .unwrap();
    let mut engine = Engine::new(fixture::empty_project("Gates"));
    apply(
        &mut engine,
        Command::ImportLibraryPart {
            part: Box::new(part.clone()),
        },
    );
    (engine, part)
}

fn put(
    e: &mut Engine,
    symbol: eda_model::Id,
    package: Option<eda_model::Id>,
    reference: &str,
) -> eda_model::Component {
    let sheet_id = e.snapshot().schematic.sheets[0].id;
    apply(
        e,
        Command::AddComponent {
            catalog_part: None,
            symbol_id: symbol,
            package_id: package,
            sheet_id,
            designator: reference.into(),
            value: "74HC02".into(),
            position: at(
                (1 + e.snapshot().schematic.components.len() as i64) * 12_000_000,
                10_000_000,
            ),
            rotation: 0,
            mirrored: false,
            footprint_id: None,
            cut_wire: None,
        },
    );
    e.snapshot().schematic.components.last().unwrap().clone()
}

#[test]
fn packing_and_swapping_respect_locks_variants_and_undo() {
    use eda_engine::{multipart::packing, variants::VariationEdit};
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let copy = put(&mut e, part.symbol.id, None, "U?");
    assert!(packing(e.snapshot(), None, true).is_empty());
    let options = eda_model::schematic::PartOptions {
        matching_id: "logic".into(),
        ..Default::default()
    };
    for id in [a.id, copy.id] {
        apply(
            &mut e,
            Command::SetPartOptions {
                component_id: id,
                options: options.clone(),
            },
        );
    }
    let lock = |id, locked| Command::SetPartOptions {
        component_id: id,
        options: eda_model::schematic::PartOptions {
            lock_part: locked,
            ..options.clone()
        },
    };
    apply(&mut e, lock(copy.id, true));
    assert!(packing(e.snapshot(), None, true).is_empty());
    apply(&mut e, lock(copy.id, false));
    let plan = packing(e.snapshot(), None, true);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].proposed, "U1B");
    apply(
        &mut e,
        Command::PackComponents {
            sheet_id: None,
            strict_matching: true,
        },
    );
    let b = e.snapshot().schematic.components[1].clone();
    assert_eq!(b.package_id, a.package_id);
    let swap = || Command::SwapPackageUnits {
        first: a.id,
        second: b.id,
    };
    apply(&mut e, lock(a.id, true));
    assert!(e.execute(e.revision(), swap()).is_err());
    apply(&mut e, lock(a.id, false));
    apply(&mut e, swap());
    assert_eq!(e.snapshot().schematic.components[0].symbol_id, b.symbol_id);
    let transaction_id = e.undo_tip().unwrap();
    apply(&mut e, Command::Undo { transaction_id });
    assert_eq!(e.snapshot().schematic.components[0].symbol_id, a.symbol_id);
    apply(&mut e, Command::Redo { transaction_id });
    transfer(&mut e);
    assert_eq!(assembly::placements(e.snapshot()).len(), 1);
    apply(
        &mut e,
        Command::CreateVariant {
            name: "Prototype".into(),
            description: String::new(),
            copy_from: None,
        },
    );
    let variant_id = *e.snapshot().manifest.variants.keys().next().unwrap();
    apply(
        &mut e,
        Command::VaryComponents {
            variant_id,
            component_ids: vec![b.id],
            change: VariationEdit::NotFitted(true),
        },
    );
    let variant = &e.snapshot().manifest.variants[&variant_id];
    assert_eq!(variant.parts.len(), 1);
    assert!(assembly::bom_for(e.snapshot(), Some(variant), false).is_empty());
    let power = part
        .other_units
        .iter()
        .find(|s| s.unit.unwrap().number == 5)
        .unwrap();
    let supply = put(&mut e, power.id, a.package_id, "U1");
    assert!(
        e.execute(
            e.revision(),
            Command::SwapPackageUnits {
                first: supply.id,
                second: b.id
            }
        )
        .is_err()
    );
}

#[test]
fn whole_chip_mode_occupies_all_its_pads_and_releases_them_on_change() {
    let (mut e, part) = gates();
    let mut units = std::iter::once(part.symbol.clone())
        .chain(part.other_units)
        .collect::<Vec<_>>();
    let mut block = units[0].clone();
    block.id = eda_model::Id::new_v4();
    block.unit.as_mut().unwrap().style = 3;
    block.unit.as_mut().unwrap().locked_by_default = true;
    block.artwork.clear();
    block.pins = units
        .iter()
        .filter(|s| s.unit.unwrap().style == 1)
        .flat_map(|s| s.pins.clone())
        .enumerate()
        .map(|(i, mut pin)| {
            pin.id = eda_model::Id::new_v4();
            pin.position = Point::new(0, i as i64 * 1_000_000);
            pin
        })
        .collect();
    assert_eq!(block.pins.len(), 14);
    units.push(block.clone());
    apply(
        &mut e,
        Command::UpdateLibraryUnits {
            family_id: part.symbol.id,
            units: units.clone(),
        },
    );
    let b_id = units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap()
        .id;
    let a = put(&mut e, part.symbol.id, None, "U1");
    let b = put(&mut e, b_id, a.package_id, "U1");
    let mode = || Command::SetComponentUnit {
        component_id: a.id,
        symbol_id: block.id,
    };
    assert!(e.execute(e.revision(), mode()).is_err());
    apply(
        &mut e,
        Command::DeleteSchematicComponent { component_id: b.id },
    );
    apply(&mut e, mode());
    transfer(&mut e);
    let board = e.snapshot().pcb.components[0].id;
    assert_eq!(e.snapshot().schematic.bindings.len(), 14);
    apply(
        &mut e,
        Command::SetComponentUnit {
            component_id: a.id,
            symbol_id: part.symbol.id,
        },
    );
    put(&mut e, b_id, a.package_id, "U1");
    transfer(&mut e);
    assert_eq!(e.snapshot().pcb.components[0].id, board);
    let whole = put(&mut e, block.id, None, "U2");
    assert!(whole.part_options.lock_part);
    units.retain(|s| s.id != block.id);
    assert!(
        e.execute(
            e.revision(),
            Command::UpdateLibraryUnits {
                family_id: part.symbol.id,
                units
            }
        )
        .is_err()
    );
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("mode.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    let read = eda_format::project_io::load_project(&file).unwrap();
    assert!(
        read.symbols
            .symbols
            .iter()
            .find(|s| s.id == block.id)
            .unwrap()
            .unit
            .unwrap()
            .locked_by_default
    );
}

#[test]
fn copying_gates_starts_independent_packages_and_deleting_last_gate_survives_reopen() {
    use eda_engine::schematic_selection::{Block, Transform};
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let b_id = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap()
        .id;
    let b = put(&mut e, b_id, a.package_id, "U1");
    for ids in [vec![a.id], vec![a.id, b.id]] {
        let block = Block::capture(e.snapshot(), &ids).unwrap();
        let start = e.snapshot().schematic.components.len();
        let transform = Transform {
            anchor: block.anchor().unwrap(),
            destination: Point::new(1_000_000, 2_000_000),
            rotation: 90,
        };
        apply(
            &mut e,
            Command::PasteSchematicSelection {
                block: Box::new(block),
                sheet_id: a.sheet_id,
                transform,
                reset_designators: true,
            },
        );
        let copies = &e.snapshot().schematic.components[start..];
        assert_eq!(copies.len(), ids.len());
        assert_ne!(copies[0].package_id, a.package_id);
        assert!(
            copies
                .iter()
                .all(|p| p.package_id == copies[0].package_id && p.designator == "U?")
        );
    }
    transfer(&mut e);
    assert_eq!(e.snapshot().pcb.components.len(), 3);
    let board = e
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|c| c.source_component_id == a.physical_id())
        .unwrap()
        .id;
    apply(
        &mut e,
        Command::DeleteSchematicSelection {
            object_ids: vec![a.id, b.id],
        },
    );
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("pending.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    let mut reopened = Engine::new(eda_format::project_io::load_project(&file).unwrap());
    transfer(&mut reopened);
    assert_eq!(reopened.snapshot().pcb.components.len(), 2);
    assert!(
        reopened
            .snapshot()
            .pcb
            .components
            .iter()
            .all(|c| c.id != board)
    );
}

#[test]
fn shared_pin_conflicts_and_declared_hidden_supplies_follow_the_physical_pad() {
    let (mut e, part) = gates();
    let mut units = std::iter::once(part.symbol.clone())
        .chain(part.other_units)
        .collect::<Vec<_>>();
    let power = units.iter().find(|s| s.unit.unwrap().number == 5).unwrap();
    let mut hidden = power
        .pins
        .iter()
        .find(|p| p.number == "14")
        .unwrap()
        .clone();
    hidden.hidden = true;
    hidden.shared = true;
    hidden.hidden_net = Some("VCC".into());
    let mut common = power.pins.iter().find(|p| p.number == "7").unwrap().clone();
    common.shared = true;
    common.position = Point::new(0, 4_000_000);
    for s in &mut units {
        s.pins.retain(|p| p.number != "7" && p.number != "14");
        for mut pin in [hidden.clone(), common.clone()] {
            pin.id = eda_model::Id::new_v4();
            s.pins.push(pin);
        }
    }
    let b = units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap()
        .id;
    apply(
        &mut e,
        Command::UpdateLibraryUnits {
            family_id: part.symbol.id,
            units,
        },
    );
    let a = put(&mut e, part.symbol.id, None, "U1");
    let b = put(&mut e, b, a.package_id, "U1");
    transfer(&mut e);
    let s = e.snapshot();
    let supply = s.pcb.nets.iter().find(|n| n.name == "VCC").unwrap().id;
    assert_eq!(
        s.pcb
            .pads
            .iter()
            .filter(|p| p.net_id == Some(supply))
            .map(|p| p.number.as_str())
            .collect::<Vec<_>>(),
        ["14"]
    );
    for (gate, name) in [(&a, "AGND"), (&b, "DGND")] {
        apply(
            &mut e,
            Command::PlaceNetLabel {
                sheet_id: gate.sheet_id,
                position: at(
                    gate.position.x + common.position.x,
                    gate.position.y + common.position.y,
                ),
                name: name.into(),
            },
        );
    }
    let mut separate = e.snapshot().clone();
    let unit = separate
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == b.id)
        .unwrap();
    unit.package_id = Some(eda_model::Id::new_v4());
    unit.designator = "U?".into();
    let mut split = Engine::new(separate.clone());
    let review = eda_engine::annotation::Review {
        pack: true,
        starts: [(a.sheet_id, 1)].into(),
        ..Default::default()
    };
    assert!(
        review
            .validate(&separate)
            .unwrap_err()
            .to_string()
            .contains("shared pin 7")
    );
    let rev = split.revision();
    for command in [
        Command::ReviewAnnotation {
            review: Box::new(review),
        },
        Command::PackComponents {
            sheet_id: None,
            strict_matching: false,
        },
    ] {
        assert!(split.execute(rev, command).is_err());
        assert_eq!(split.snapshot(), &separate);
        assert_eq!(split.revision(), rev);
        assert!(split.undo_tip().is_none());
    }
    let findings = checks::erc(e.snapshot());
    assert!(
        findings
            .iter()
            .any(|f| f.rule_id == "ERC_MULTIPLE_NET_NAMES")
    );
    assert!(
        eco::propose(e.snapshot(), e.revision())
            .rows
            .iter()
            .any(|r| !r.valid)
    );
}

#[test]
fn transferring_one_gate_and_saving_a_package_rename_keeps_both_files_consistent() {
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let b = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    let b = put(&mut e, b.id, a.package_id, "U1");
    transfer(&mut e);
    let board = e.snapshot().pcb.components[0].id;
    apply(
        &mut e,
        Command::AddChildSheet {
            parent: a.sheet_id,
            name: "Control".into(),
            position: at(0, 0),
        },
    );
    let child = e.snapshot().schematic.sheets[1].id;
    apply(
        &mut e,
        Command::TransferToSheet {
            child,
            objects: vec![b.id],
        },
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("sheets.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    let mut e = Engine::new(eda_format::project_io::load_project(&file).unwrap());
    apply(
        &mut e,
        Command::SetComponent {
            component_id: b.id,
            designator: Some("U10".into()),
            footprint_id: None,
            value: None,
        },
    );
    let s = e.snapshot();
    let root = s.schematic.id;
    let child_file = s
        .schematic
        .file_id(s.schematic.sheets.iter().find(|sh| sh.id == child).unwrap());
    let group = e.related_documents(&[child_file]);
    assert!(group.contains(&root));
    eda_format::project_io::save_documents(&file, e.snapshot(), Some(&group)).unwrap();
    let mut s = eda_format::project_io::load_project(&file).unwrap();
    assert!(
        s.schematic
            .components
            .iter()
            .all(|c| c.designator == "U10" && c.package_id == a.package_id)
    );
    assert_eq!(s.pcb.components[0].id, board);
    let first = s
        .schematic
        .sheets
        .iter_mut()
        .find(|s| s.id == a.sheet_id)
        .unwrap();
    let mut repeated = first.symbols[0].clone();
    repeated.id = eda_model::Id::new_v4();
    first.symbols.push(repeated);
    assert!(eda_format::project_io::validate_project(&s).is_err());
}

#[test]
fn named_transfer_with_replaced_members_keeps_policy_and_identity() {
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let sb = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    let b = put(&mut e, sb.id, a.package_id, "U1");
    for (gate, symbol, pin, name) in [(&a, &part.symbol, "1", "OUT_A"), (&b, sb, "4", "OUT_B")] {
        let p = symbol
            .pins
            .iter()
            .find(|p| p.number == pin)
            .unwrap()
            .position;
        apply(
            &mut e,
            Command::PlaceNetLabel {
                sheet_id: gate.sheet_id,
                position: at(gate.position.x + p.x, gate.position.y + p.y),
                name: name.into(),
            },
        );
    }
    transfer(&mut e);
    let board = &e.snapshot().pcb;
    let original = board.nets.clone();
    let old = original.iter().find(|n| n.name == "OUT_A").unwrap().id;
    let pad = board.pads.iter().find(|p| p.number == "4").unwrap();
    let pin = sb.pins.iter().find(|p| p.number == "4").unwrap();
    assert_eq!(
        eco::reference_target(e.snapshot(), a.physical_id(), Some(pad.footprint_pad_id)),
        Some((
            b.id,
            None,
            eda_engine::connectivity::pin_position(&b, pin.position)
        ))
    );
    apply(
        &mut e,
        Command::SetPreserveLoops {
            net_id: old,
            enabled: true,
        },
    );
    let label_id = e
        .snapshot()
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "OUT_A")
        .unwrap()
        .id;
    apply(
        &mut e,
        Command::SetNetLabel {
            label_id,
            name: Some("OUT_B".into()),
            position: None,
        },
    );
    let pin = part.symbol.pins.iter().find(|p| p.number == "2").unwrap();
    let point = eda_engine::connectivity::pin_position(&a, pin.position);
    apply(
        &mut e,
        Command::PlaceNetLabel {
            sheet_id: a.sheet_id,
            position: at(point.x, point.y),
            name: "OUT_A".into(),
        },
    );
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    assert!(matches!(
        proposal.rows[0].operation,
        eco::EcoOperation::ReviewNets { .. }
    ));
    transfer(&mut e);
    let board = &e.snapshot().pcb;
    for n in &original {
        let now = board.nets.iter().find(|v| v.name == n.name).unwrap();
        assert_eq!(now.id, n.id);
        assert_eq!(now.preserve_loops, n.id == old);
        let mut numbers = board
            .pads
            .iter()
            .filter(|p| p.net_id == Some(n.id))
            .map(|p| p.number.as_str())
            .collect::<Vec<_>>();
        numbers.sort();
        assert_eq!(
            numbers,
            if n.id == old {
                vec!["2"]
            } else {
                vec!["1", "4"]
            }
        );
    }
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn board_gate_swap_reassigns_attached_copper_and_survives_reopen_before_back_annotation() {
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let sb = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    let b = put(&mut e, sb.id, a.package_id, "U1");
    for (gate, symbol, pin, name) in [(&a, &part.symbol, "1", "OUT_A"), (&b, sb, "4", "OUT_B")] {
        let p = symbol
            .pins
            .iter()
            .find(|p| p.number == pin)
            .unwrap()
            .position;
        apply(
            &mut e,
            Command::PlaceNetLabel {
                sheet_id: gate.sheet_id,
                position: at(gate.position.x + p.x, gate.position.y + p.y),
                name: name.into(),
            },
        );
    }
    transfer(&mut e);
    let mut s = e.snapshot().clone();
    let land = s.pcb.pads.iter().find(|p| p.number == "1").unwrap();
    let center = eda_engine::geometry::lands(&s)
        .iter()
        .find(|p| p.object_id == land.id)
        .unwrap()
        .shape
        .center();
    let out_a = land.net_id.unwrap();
    s.pcb
        .nets
        .iter_mut()
        .find(|n| n.id == out_a)
        .unwrap()
        .preserve_loops = true;
    let out_b = s.pcb.nets.iter().find(|p| p.name == "OUT_B").unwrap().id;
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        locked: false,
        id: eda_model::Id::new_v4(),
        net_id: out_a,
        layer: eda_model::Layer::TopCopper,
        width: 50_000,
        vertices: vec![center, Point::new(center.x - 200_000, center.y)],
    });
    let mut locked = s.clone();
    locked.pcb.tracks[0].locked = true;
    let mut blocked = Engine::new(locked.clone());
    assert!(
        blocked
            .execute(
                blocked.revision(),
                Command::StageBoardGateSwap {
                    first: a.id,
                    second: b.id
                }
            )
            .is_err()
    );
    assert_eq!(blocked.snapshot(), &locked);
    let mut e = Engine::new(s);
    apply(
        &mut e,
        Command::StageBoardGateSwap {
            first: a.id,
            second: b.id,
        },
    );
    let state = e.snapshot();
    assert_eq!(state.pcb.tracks[0].net_id, out_b);
    assert_eq!(state.schematic.components[0].symbol_id, a.symbol_id);
    let board = state.pcb.components[0].id;
    let mut locked = state.clone();
    locked.pcb.tracks[0].locked = true;
    let reverse = eda_engine::signals::Action::ReverseGateSwap { component: board };
    assert!(eda_engine::signals::preview(&locked, &reverse).is_err());
    assert_eq!(
        eda_engine::signals::preview(state, &reverse)
            .unwrap()
            .pcb
            .tracks[0]
            .net_id,
        out_a
    );
    assert!(state.pcb.components[0].pending_gate_swap.is_some());
    assert_eq!(
        state
            .pcb
            .pads
            .iter()
            .find(|p| p.number == "4")
            .unwrap()
            .net_id,
        Some(out_a)
    );
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("swapped.edaproj");
    eda_format::project_io::save_all(&file, state).unwrap();
    let mut e = Engine::new(eda_format::project_io::load_project(&file).unwrap());
    let mut discarded = Engine::new(e.snapshot().clone());
    let pending = eco::propose(discarded.snapshot(), discarded.revision());
    assert_eq!(
        discarded.check_eco(&pending, &[]).unwrap_err().code(),
        "PendingGateSwap"
    );
    assert_eq!(
        discarded
            .execute(
                discarded.revision(),
                Command::ApplyEco {
                    proposal: pending,
                    enabled_row_ids: vec![]
                }
            )
            .unwrap_err()
            .code(),
        "PendingGateSwap"
    );
    apply(
        &mut discarded,
        Command::ResolveBoardGateSwap {
            board_component_id: board,
            back_annotate: false,
        },
    );
    assert_eq!(discarded.snapshot().pcb.tracks[0].net_id, out_b);
    transfer(&mut discarded);
    let restored = &discarded.snapshot().pcb;
    assert_eq!(restored.tracks[0].net_id, out_a);
    for n in &restored.nets {
        assert_eq!(n.preserve_loops, n.id == out_a)
    }
    for (number, net) in [("1", out_a), ("4", out_b)] {
        assert_eq!(
            restored
                .pads
                .iter()
                .find(|p| p.number == number)
                .unwrap()
                .net_id,
            Some(net)
        );
    }
    assert!(
        eco::propose(discarded.snapshot(), discarded.revision())
            .rows
            .is_empty()
    );
    let resolve = || Command::ResolveBoardGateSwap {
        board_component_id: board,
        back_annotate: true,
    };
    apply(&mut e, resolve());
    let s = e.snapshot();
    assert_eq!(
        s.schematic
            .components
            .iter()
            .find(|p| p.id == a.id)
            .unwrap()
            .symbol_id,
        b.symbol_id
    );
    assert!(s.pcb.components[0].pending_gate_swap.is_none());
    assert!(eco::propose(s, e.revision()).rows.is_empty());
    assert!(e.related_documents(&[s.pcb.id]).contains(&s.schematic.id));
    let transaction_id = e.undo_tip().unwrap();
    apply(&mut e, Command::Undo { transaction_id });
    assert!(e.snapshot().pcb.components[0].pending_gate_swap.is_some());
    let bad = Command::DeleteSchematicComponent { component_id: a.id };
    apply(&mut e, bad);
    assert!(e.execute(e.revision(), resolve()).is_err());
    apply(
        &mut e,
        Command::ResolveBoardGateSwap {
            board_component_id: board,
            back_annotate: false,
        },
    );
    assert!(e.snapshot().pcb.components[0].pending_gate_swap.is_none());
}

#[test]
fn gate_sequence_must_correspond_before_staging() {
    use eda_engine::signals::Action;
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let sb = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    let b = put(&mut e, sb.id, a.package_id, "U1");
    transfer(&mut e);
    let config = |sym: &eda_model::Symbol, wrong: bool| {
        let mut g = eda_model::signals::SwapGroups {
            part: "Gates".into(),
            ..Default::default()
        };
        for p in &sym.pins {
            g.pins.entry(p.id).or_default().sequence =
                format!("{}:{}:{}", p.position.x, p.position.y, wrong);
        }
        Command::SignalTools {
            spec: Action::SwapGroups {
                symbol: sym.id,
                instance: None,
                groups: Some(g),
            },
        }
    };
    apply(&mut e, config(&part.symbol, false));
    apply(&mut e, config(sb, true));
    let swap = || Command::StageBoardGateSwap {
        first: a.id,
        second: b.id,
    };
    assert!(e.execute(e.revision(), swap()).is_err());
    apply(&mut e, config(sb, false));
    apply(&mut e, swap());
    assert!(e.snapshot().pcb.components[0].pending_gate_swap.is_some());
}

#[test]
fn editing_an_occupied_gate_cannot_change_pad_mapping_or_consume_redo() {
    let (mut engine, part) = gates();
    let family_id = part.symbol.id;
    put(&mut engine, family_id, None, "U1");
    transfer(&mut engine);
    put(&mut engine, family_id, None, "U2");
    let transaction_id = engine.undo_tip().unwrap();
    apply(&mut engine, Command::Undo { transaction_id });
    let revision = engine.revision();
    let original = engine.snapshot().clone();
    for remove in [true, false] {
        let mut units = vec![part.symbol.clone()];
        units.extend(part.other_units.clone());
        if remove {
            units[0].pins.remove(0);
        } else {
            units[0].pins[0].number = "14".into();
        }
        assert!(
            engine
                .execute(revision, Command::UpdateLibraryUnits { family_id, units })
                .is_err()
        );
        assert_eq!(engine.snapshot(), &original);
        assert_eq!(engine.revision(), revision);
        assert_eq!(engine.redo_tip(), Some(transaction_id));
    }
    apply(&mut engine, Command::Redo { transaction_id });
}

#[test]
fn manual_swapping_requires_configuration_and_unrouted_sibling_pins() {
    use eda_engine::signals::Action;
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let b_symbol = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    let b = put(&mut e, b_symbol.id, a.package_id, "U1");
    for (c, sym, net) in [(&a, &part.symbol, "OUT_A"), (&b, b_symbol, "OUT_B")] {
        let p = sym
            .pins
            .iter()
            .find(|p| p.number == "1" || p.number == "4")
            .unwrap()
            .position;
        apply(
            &mut e,
            Command::PlaceNetLabel {
                sheet_id: c.sheet_id,
                position: at(c.position.x + p.x, c.position.y + p.y),
                name: net.into(),
            },
        );
    }
    for (c, sym, pin, net) in [
        (&a, &part.symbol, "2", "SAME"),
        (&a, &part.symbol, "3", "SAME"),
        (&b, b_symbol, "5", "TEST"),
        (&b, b_symbol, "6", "OTHER"),
    ] {
        let p = sym.pins.iter().find(|p| p.number == pin).unwrap().position;
        apply(
            &mut e,
            Command::PlaceNetLabel {
                sheet_id: c.sheet_id,
                position: at(c.position.x + p.x, c.position.y + p.y),
                name: net.into(),
            },
        );
    }
    transfer(&mut e);
    let board = e.snapshot().pcb.components[0].id;
    let swap = || Command::InteractiveGateSwap {
        first: a.id,
        second: b.id,
    };
    assert!(e.execute(e.revision(), swap()).is_err());
    for (c, sym) in [(&a, &part.symbol), (&b, b_symbol)] {
        let mut g = eda_model::signals::SwapGroups {
            part: "NOR".into(),
            ..Default::default()
        };
        for p in &sym.pins {
            g.pins.entry(p.id).or_default().sequence = format!("{}:{}", p.position.x, p.position.y);
        }
        apply(
            &mut e,
            Command::SignalTools {
                spec: Action::SwapGroups {
                    symbol: sym.id,
                    instance: Some(c.id),
                    groups: Some(g),
                },
            },
        );
    }
    assert!(e.execute(e.revision(), swap()).is_err());
    apply(
        &mut e,
        Command::SignalTools {
            spec: Action::EnableSwapping {
                component: board,
                enabled: true,
            },
        },
    );
    let approve = Action::SwapParts {
        first: a.id,
        second: b.id,
        reviewed: true,
    };
    let original = e.snapshot();
    let staged = eda_engine::signals::preview(original, &approve).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("pending.edaproj");
    eda_format::project_io::save_all(&file, &staged).unwrap();
    let mut pending = eda_format::project_io::load_project(&file).unwrap();
    pending.pcb.components[0].swap_enabled = Some(false);
    let reversed =
        eda_engine::signals::preview(&pending, &Action::ReverseGateSwap { component: board })
            .unwrap();
    assert_eq!(reversed.pcb.pads, original.pcb.pads);
    assert_eq!(reversed.schematic, original.schematic);
    assert!(reversed.pcb.components[0].pending_gate_swap.is_none());
    assert!(eda_engine::signals::preview(&reversed, &approve).is_err());
    let mut blocked = Engine::new(reversed);
    assert!(
        blocked
            .execute(
                blocked.revision(),
                Command::SwapPackageUnits {
                    first: a.id,
                    second: b.id
                }
            )
            .is_err()
    );
    let mut overlap = e.snapshot().clone();
    let fp = overlap
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.pads.len() == 14)
        .unwrap();
    let p = fp.pads.iter().find(|p| p.number == "2").unwrap().position;
    fp.pads
        .iter_mut()
        .find(|p| p.number == "3")
        .unwrap()
        .position = p;
    let mut invalid = Engine::new(overlap.clone());
    for cmd in [
        swap(),
        Command::StageBoardGateSwap {
            first: a.id,
            second: b.id,
        },
    ] {
        let rev = invalid.revision();
        assert!(invalid.execute(rev, cmd).is_err());
        assert_eq!(invalid.snapshot(), &overlap);
        assert_eq!(invalid.revision(), rev);
    }
    let mut routed = e.snapshot().clone();
    let pad = routed.pcb.pads.iter().find(|p| p.number == "5").unwrap();
    let center = eda_engine::geometry::lands(&routed)
        .iter()
        .find(|v| v.object_id == pad.id)
        .unwrap()
        .shape
        .center();
    routed.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: eda_model::Id::new_v4(),
        net_id: routed.pcb.nets[0].id,
        layer: eda_model::Layer::TopCopper,
        width: 50000,
        locked: false,
        vertices: vec![center, Point::new(center.x + 120000, center.y)],
    });
    assert!(eda_engine::signals::preview(&routed, &approve).is_err());
    let mut blocked = Engine::new(routed.clone());
    assert!(blocked.execute(blocked.revision(), swap()).is_err());
    assert_eq!(&routed, blocked.snapshot());
    apply(&mut e, swap());
    assert!(e.snapshot().pcb.components[0].pending_gate_swap.is_some());
    apply(
        &mut e,
        Command::ResolveBoardGateSwap {
            board_component_id: board,
            back_annotate: true,
        },
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn reviewed_pack_preserves_excluded_siblings_and_part_locks() {
    use eda_engine::annotation::Review;
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let copy = put(&mut e, part.symbol.id, None, "U?");
    let mut r = Review {
        pack: true,
        starts: [(a.sheet_id, 1)].into(),
        ..Default::default()
    };
    assert!(r.preview(e.snapshot()).is_err());
    r.replace = true;
    r.strict = true;
    assert!(r.preview(e.snapshot()).is_err());
    r.strict = false;
    r.locks.insert(copy.id, (false, true));
    assert!(r.preview(e.snapshot()).is_err());
    r.locks.clear();
    let packed = r.preview(e.snapshot()).unwrap();
    assert_eq!(packed.schematic.components[1].package_id, a.package_id);
    let stale = e.revision();
    let cmd = || Command::ReviewAnnotation {
        review: Box::new(r.clone()),
    };
    apply(&mut e, cmd());
    assert!(e.execute(stale, cmd()).is_err());
    let tx = e.undo_tip().unwrap();
    apply(&mut e, Command::Undo { transaction_id: tx });
    assert_eq!(
        e.snapshot().schematic.components[1].package_id,
        copy.package_id
    );
    let power = part
        .other_units
        .iter()
        .find(|s| s.unit.unwrap().number == 5)
        .unwrap();
    let supply = put(&mut e, power.id, a.package_id, "U1");
    assert!(r.preview(e.snapshot()).is_err());
    apply(
        &mut e,
        Command::AddChildSheet {
            parent: a.sheet_id,
            name: "Supply".into(),
            position: at(0, 0),
        },
    );
    let child = e.snapshot().schematic.sheets[1].id;
    apply(
        &mut e,
        Command::TransferToSheet {
            child,
            objects: vec![supply.id],
        },
    );
    assert!(r.preview(e.snapshot()).is_err());
    r.pack = false;
    r.numbering.renumber = true;
    r.starts.insert(a.sheet_id, 5);
    let preview = r.preview(e.snapshot()).unwrap();
    assert_eq!(
        preview
            .schematic
            .components
            .iter()
            .find(|c| c.id == a.id)
            .unwrap()
            .designator,
        "U1"
    );
    assert_eq!(
        preview
            .schematic
            .components
            .iter()
            .find(|c| c.id == copy.id)
            .unwrap()
            .designator,
        "U5"
    );
}

#[test]
fn a_locked_sibling_protects_shared_identity_but_not_value_or_caption_placement() {
    use eda_engine::commands::CaptionField;
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let unit = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    put(&mut e, unit.id, a.package_id, "U1");
    let mut state = e.snapshot().clone();
    state.schematic.components[1].part_options.lock_designator = true;
    let mut e = Engine::new(state.clone());
    let edit = |name: &str| Command::SetComponent {
        component_id: a.id,
        designator: Some(name.into()),
        value: Some("Revised".into()),
        footprint_id: None,
    };
    let rev = e.revision();
    assert!(e.execute(rev, edit("U42")).is_err());
    assert_eq!(e.snapshot().schematic, state.schematic);
    apply(&mut e, edit("U1"));
    apply(
        &mut e,
        Command::SetSchematicTextPosition {
            object_id: a.id,
            field: CaptionField::Designator,
            position: Some(at(500000, 550000)),
        },
    );
    let parts = &e.snapshot().schematic.components;
    assert!(
        parts
            .iter()
            .all(|c| c.designator == "U1" && c.value == "Revised")
    );
    assert!(parts[0].part_options.designator_offset.is_some());
    assert!(parts[1].part_options.designator_offset.is_none());
}

#[test]
fn automatic_gate_review_and_back_annotation() {
    use eda_engine::signals::{Action, suggestions};
    let (mut e, part) = gates();
    let alternate = part
        .other_units
        .iter()
        .find(|s| s.unit.is_some_and(|u| u.number == 2 && u.style == 1))
        .unwrap();
    for (designator, names) in [("U1", ["A", "B"]), ("U2", ["B", "A"])] {
        let a = put(&mut e, part.symbol.id, None, designator);
        let b = put(&mut e, alternate.id, a.package_id, designator);
        for (c, sym, out, net) in [
            (&a, &part.symbol, "1", names[0]),
            (&b, alternate, "4", names[1]),
        ] {
            let p = sym.pins.iter().find(|p| p.number == out).unwrap().position;
            apply(
                &mut e,
                Command::PlaceNetLabel {
                    sheet_id: c.sheet_id,
                    position: at(c.position.x + p.x, c.position.y + p.y),
                    name: net.into(),
                },
            );
            if designator == "U1" {
                let mut g = eda_model::signals::SwapGroups {
                    part: "NOR".into(),
                    ..Default::default()
                };
                for pin in &sym.pins {
                    g.pins.entry(pin.id).or_default().sequence =
                        format!("{}:{}", pin.position.x, pin.position.y);
                }
                apply(
                    &mut e,
                    Command::SignalTools {
                        spec: Action::SwapGroups {
                            instance: Some(c.id),
                            symbol: sym.id,
                            groups: Some(g),
                        },
                    },
                );
            }
        }
    }
    transfer(&mut e);
    let mut s = e.snapshot().clone();
    for c in &mut s.pcb.components {
        c.position = Point::new(
            if c.designator == "U1" {
                10000000
            } else {
                30000000
            },
            15000000,
        );
    }
    let c = s
        .pcb
        .components
        .iter_mut()
        .find(|v| v.designator == "U1")
        .unwrap();
    c.swap_enabled = Some(true);
    let board = c.id;
    let mut e = Engine::new(s);
    let row = suggestions(e.snapshot(), board).unwrap().remove(0);
    assert!(row.after_crossings < row.before_crossings);
    let mut spec = row.action;
    let Action::ApproveSwap {
        parts: true,
        reviewed,
        ..
    } = &mut spec
    else {
        panic!()
    };
    *reviewed = true;
    let mut protected = e.snapshot().clone();
    protected
        .pcb
        .board
        .routing
        .planning
        .nets
        .entry(protected.pcb.nets[0].id)
        .or_default()
        .protect = true;
    assert!(eda_engine::signals::preview(&protected, &spec).is_err());
    let Action::ApproveSwap { first, second, .. } = &spec else {
        panic!()
    };
    let (first, second) = (first[0], second[0]);
    let mut timed = e.snapshot().clone();
    let pad = timed
        .pcb
        .pads
        .iter()
        .find(|p| p.component_id == board && p.net_id.is_some())
        .unwrap();
    timed.pcb.board.timing.pins.insert(pad.id, 500);
    for state in [protected, timed] {
        for cmd in [
            Command::StageBoardGateSwap { first, second },
            Command::InteractiveGateSwap { first, second },
        ] {
            let mut probe = Engine::new(state.clone());
            assert!(probe.execute(probe.revision(), cmd).is_err());
            assert_eq!(probe.snapshot(), &state);
        }
    }
    let mut mix = e.snapshot().clone();
    let c = mix
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == first)
        .unwrap();
    mix.symbols
        .swap_groups
        .insert(c.symbol_id, *c.part_options.swap_groups.take().unwrap());
    let mut probe = Engine::new(mix);
    let mut approve = suggestions(probe.snapshot(), board)
        .unwrap()
        .remove(0)
        .action;
    if let Action::ApproveSwap { reviewed, .. } = &mut approve {
        *reviewed = true;
    }
    apply(&mut probe, Command::SignalTools { spec: approve });
    apply(
        &mut probe,
        Command::ResolveBoardGateSwap {
            board_component_id: board,
            back_annotate: true,
        },
    );
    assert!(
        eco::propose(probe.snapshot(), probe.revision())
            .rows
            .is_empty()
    );
    apply(&mut e, Command::SignalTools { spec });
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("approved.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    let mut e = Engine::new(eda_format::project_io::load_project(&file).unwrap());
    apply(
        &mut e,
        Command::ResolveBoardGateSwap {
            board_component_id: board,
            back_annotate: true,
        },
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn annotation_part_locks_leave_sibling_protection_and_scope_intact() {
    use eda_engine::annotation::Review;
    let (mut e, part) = gates();
    let a = put(&mut e, part.symbol.id, None, "U1");
    let power = part
        .other_units
        .iter()
        .find(|s| s.unit.unwrap().number == 5)
        .unwrap();
    let supply = put(&mut e, power.id, a.package_id, "U1");
    let copy = put(&mut e, part.symbol.id, None, "U?");
    let mut state = e.snapshot().clone();
    state.schematic.components[1].part_options.lock_designator = true;
    let mut r = Review {
        starts: [(a.sheet_id, 1)].into(),
        locks: [(a.id, (false, true))].into(),
        ..Default::default()
    };
    r.numbering.renumber = true;
    let next = r.preview(&state).unwrap();
    assert!(next.schematic.components[0].part_options.lock_part);
    assert!(next.schematic.components[1].part_options.lock_designator);
    assert_eq!(next.schematic.components[2].designator, "U2");
    r.locks.insert(supply.id, (false, true));
    let unlocked = r.preview(&state).unwrap();
    assert!(
        !unlocked.schematic.components[1]
            .part_options
            .lock_designator
    );
    r.locks.clear();
    r.selected = Some([a.id, copy.id].into());
    let selected = r.preview(e.snapshot()).unwrap();
    assert_eq!(selected.schematic.components[2].designator, "U2");
    apply(
        &mut e,
        Command::AddChildSheet {
            parent: a.sheet_id,
            name: "Supply".into(),
            position: at(0, 0),
        },
    );
    let child = e.snapshot().schematic.sheets[1].id;
    apply(
        &mut e,
        Command::TransferToSheet {
            child,
            objects: vec![supply.id],
        },
    );
    r.selected = None;
    let next = r.preview(e.snapshot()).unwrap();
    assert_eq!(
        next.schematic
            .components
            .iter()
            .find(|c| c.id == copy.id)
            .unwrap()
            .designator,
        "U2"
    );
    assert_eq!(next.pcb, e.snapshot().pcb);
}

#[test]
fn snippet_includes_unplaced_gates_and_rejects_missing_units() {
    use eda_engine::schematic_selection::{Block, Transform};
    let (mut e, part) = gates();
    let c = put(&mut e, part.symbol.id, None, "U1");
    let block = Block::snippet(e.snapshot(), &[c.id]).unwrap();
    assert_eq!(block.inventory().unwrap().0, 1 + part.other_units.len());
    let mut dest = fixture::empty_project("Other");
    let sheet = dest.schematic.sheets[0].id;
    let pose = Transform {
        anchor: c.position,
        destination: c.position,
        rotation: 0,
    };
    block.clone().paste(&mut dest, sheet, pose, false).unwrap();
    assert_ne!(dest.schematic.components[0].package_id, c.package_id);
    let mut damaged = serde_json::to_value(block).unwrap();
    let defs = damaged["dependencies"]["symbols"].as_array_mut().unwrap();
    defs.retain(|s| s["id"] != part.other_units[0].id.to_string());
    let damaged: Block = serde_json::from_value(damaged).unwrap();
    let before = dest.clone();
    assert!(damaged.clone().paste(&mut dest, sheet, pose, true).is_err());
    assert_eq!(dest, before);
    let mut blank = fixture::empty_project("Blank");
    let sheet = blank.schematic.sheets[0].id;
    assert!(damaged.paste(&mut blank, sheet, pose, true).is_err());
}

fn check_model_links(project: &eda_model::ProjectState) {
    use eda_engine::simulation::*;
    let (catalog, targets) = schematic_targets(project);
    let pkg = &targets.packages["U1"];
    assert_eq!(pkg.count, 5);
    assert_eq!(pkg.sections.keys().copied().collect::<Vec<_>>(), [1, 2, 5]);
    let pins = ["14", "1", "7"].map(String::from).to_vec();
    assert_eq!(pkg.reuse(1, 2, &pins).unwrap(), ["14", "4", "7"]);
    assert!(pkg.reuse(1, 5, &pins).is_err());
    let mut binding = Binding {
        reference: "U1".into(),
        positive: String::new(),
        negative: String::new(),
        instance: Instance {
            unit: Some(1),
            ..Default::default()
        },
        model: Model::Spice(Box::new(spice::Assignment {
            asset: spice::discover(
                "synthetic.lib",
                ".subckt LOAD P O G\nR1 P O 1k\nR2 O G 1k\n.ends",
            )
            .unwrap()
            .remove(0),
            pins,
            reviewed: true,
        })),
    };
    let mut wrong = binding.clone();
    for n in [2, 3] {
        wrong.instance.unit = Some(n);
        assert!(targets.check_assignment(&catalog["U1"], &wrong).is_err());
    }
    targets.track(&mut binding);
    let probe = PinProbe {
        reference: "U1".into(),
        pin: "7".into(),
    };
    let mut setup = Setup {
        parts: vec![binding],
        probes: vec!["OUT_A".into()],
        currents: vec![probe.clone()],
        sources: vec![Source {
            positive: "VCC".into(),
            dc: 5.,
            ..Default::default()
        }],
        ..Default::default()
    };
    targets.track_probe(&mut setup, &probe);
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("one.cfsim");
    save(&file, &setup).unwrap();
    let second = load(&file).unwrap();
    targets.prepare(&catalog, &second).unwrap();
    // The unscoped legacy wrapper covers *both* outputs. Distinct terminal
    // sets alone cannot protect against counting one section twice.
    let mut mixed = second.clone();
    let wrapper = Binding {
        reference: "U1".into(),
        positive: String::new(),
        negative: String::new(),
        instance: Default::default(),
        model: Model::Spice(Box::new(spice::Assignment {
            asset: spice::discover(
                "wrapper.lib",
                ".subckt BOTH P A B G\nR1 P A 1k\nR2 A G 1k\nR3 P B 3k\nR4 B G 1k\n.ends",
            )
            .unwrap()
            .remove(0),
            pins: ["14", "1", "4", "7"].map(String::from).to_vec(),
            reviewed: true,
        })),
    };
    mixed.parts.push(wrapper);
    for _ in 0..2 {
        mixed.parts.reverse();
        let err = targets.prepare(&catalog, &mixed).err().unwrap().to_string();
        assert!(err.contains("unscoped"), "{err}");
    }
    mixed.parts.remove(0);
    targets.prepare(&catalog, &mixed).unwrap();
    let mut changed = project.clone();
    changed.schematic.components[0].position.x += 100;
    let (_, moved) = schematic_targets(&changed);
    moved.check_link(&setup.parts[0]).unwrap();
    changed.schematic.components[0].value = "Different".into();
    assert!(
        schematic_targets(&changed)
            .1
            .check_link(&setup.parts[0])
            .is_err()
    );
    let mut changed = project.clone();
    let package = eda_model::Id::new_v4();
    for c in &mut changed.schematic.components {
        c.package_id = Some(package);
    }
    let (catalog, replacement) = schematic_targets(&changed);
    let err = replacement
        .prepare(&catalog, &second)
        .err()
        .unwrap()
        .to_string();
    assert!(
        err.contains("replaced") && err.contains("Stale probe"),
        "{err}"
    );
    assert!(err.contains("U1 part 1"), "{err}");
    assert!(replacement.probe_target(&catalog, &setup, &probe).is_err());
    replacement.track(&mut setup.parts[0]);
    assert!(replacement.prepare(&catalog, &setup).is_err());
    let target = replacement.probe_target(&catalog, &setup, &probe).unwrap();
    for key in ["U1E", "Part 5", "Supply", "pin 7", "net GND"] {
        assert!(target.contains(key), "{target}");
    }
    let mut unavailable = setup.clone();
    unavailable.parts[0].instance.excluded = true;
    assert!(
        replacement
            .probe_target(&catalog, &unavailable, &probe)
            .is_err()
    );
    unavailable = setup.clone();
    unavailable
        .current_anchors
        .insert(probe.label(), eda_model::Id::nil());
    assert!(
        replacement
            .probe_target(&catalog, &unavailable, &probe)
            .is_err()
    );
    let mut disconnected = catalog.clone();
    disconnected.get_mut("U1").unwrap().pins.remove("7");
    assert!(
        replacement
            .probe_target(&disconnected, &setup, &probe)
            .is_err()
    );
    replacement.track_probe(&mut setup, &probe);
    replacement.prepare(&catalog, &setup).unwrap();
    assert!(
        replacement
            .prepare(&catalog, &load(&file).unwrap())
            .is_err()
    );
    let Model::Spice(m) = &mut setup.parts[0].model else {
        panic!()
    };
    m.pins.swap(0, 1);
    assert!(replacement.check_link(&setup.parts[0]).is_err());
}
