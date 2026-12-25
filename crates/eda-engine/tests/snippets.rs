use eda_engine::{
    Command, Engine, fixture,
    schematic_selection::{Block, Transform},
};
use eda_model::{Id, Point};
fn paste(block: Block, sheet_id: Id) -> Command {
    let anchor = block.anchor().unwrap();
    Command::PasteSchematicSelection {
        block: Box::new(block),
        sheet_id,
        transform: Transform {
            anchor,
            destination: Point::new(30_000_000, 30_000_000),
            rotation: 90,
        },
        reset_designators: true,
    }
}
#[test]
fn portable_block_reopens_offline_and_never_replaces_an_existing_definition() {
    let s = fixture::power_io();
    let r = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let wire = s.schematic.wires[0].id;
    let snippet = Block::snippet(&s, &[r.id, wire]).unwrap();
    let bytes = serde_json::to_vec(&snippet).unwrap();
    let snippet: Block = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(snippet.inventory(), Some((1, 1)));
    let mut t = fixture::empty_project("Other");
    let sheet = t.schematic.sheets[0].id;
    t.symbols.symbols.clear();
    t.footprints.footprints.clear();
    let mut e = Engine::new(t.clone());
    let result = e
        .execute(e.revision(), paste(snippet.clone(), sheet))
        .unwrap();
    assert_eq!(result.changed_document_ids.len(), 3);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut restored = eda_format::project_io::load_project(&path).unwrap();
    let copy = &restored.schematic.components[0];
    assert_eq!(copy.designator, "R?");
    assert_ne!(copy.id, r.id);
    assert_eq!(copy.sheet_id, sheet);
    assert_eq!(restored.schematic.bindings.len(), 2);
    assert_ne!(wire, restored.schematic.wires[0].id);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert!(e.snapshot().symbols.symbols.is_empty());
    assert!(e.snapshot().footprints.footprints.is_empty());
    assert!(e.snapshot().schematic.components.is_empty());
    let mut same = Engine::new(restored.clone());
    let second = same
        .execute(same.revision(), paste(snippet.clone(), sheet))
        .unwrap();
    assert_eq!(second.changed_document_ids.len(), 1);
    restored.symbols.symbols[0]
        .name
        .push_str(" changed locally");
    let mut other = Engine::new(restored.clone());
    assert!(
        other
            .execute(other.revision(), paste(snippet, sheet))
            .is_err()
    );
    assert_eq!(other.snapshot(), &restored);
}

#[test]
fn snippet_conflicts_and_missing_closure_are_atomic_even_with_matching_destination() {
    use eda_model::signals::{SwapGroups, SwapPin};
    let mut s = fixture::power_io();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|v| v.id == c.symbol_id)
        .unwrap();
    let groups = SwapGroups {
        part: String::new(),
        pins: sym
            .pins
            .iter()
            .map(|p| {
                (
                    p.id,
                    SwapPin {
                        pin: "A".into(),
                        ..Default::default()
                    },
                )
            })
            .collect(),
    };
    let plain = Block::snippet(&s, &[c.id]).unwrap();
    s.symbols.swap_groups.insert(c.symbol_id, groups);
    let block = Block::snippet(&s, &[c.id]).unwrap();
    let mut e = Engine::new(s.clone());
    for key in ["groups", "symbols", "footprints"] {
        let mut data = serde_json::to_value(&block).unwrap();
        data["dependencies"][key] = if key == "groups" {
            serde_json::json!({})
        } else {
            serde_json::json!([])
        };
        let bad = serde_json::from_value(data).unwrap();
        assert!(e.execute(e.revision(), paste(bad, c.sheet_id)).is_err());
        assert_eq!(e.snapshot(), &s);
    }
    assert!(e.execute(e.revision(), paste(plain, c.sheet_id)).is_err());
    let mut different = serde_json::to_value(&block).unwrap();
    different["dependencies"]["groups"][sym.id.to_string()]["pins"][sym.pins[0].id.to_string()]["pin"] =
        "B".into();
    assert!(
        e.execute(
            e.revision(),
            paste(serde_json::from_value(different).unwrap(), c.sheet_id)
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    let result = e.execute(e.revision(), paste(block, c.sheet_id)).unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().symbols, s.symbols);
    assert_eq!(e.snapshot().footprints, s.footprints);
}

#[test]
fn snippet_preserves_free_designator_and_distinct_same_named_libraries() {
    let s = fixture::power_io();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let block = Block::snippet(&s, &[c.id]).unwrap();
    let mut dest = fixture::empty_project("Other");
    let sheet = dest.schematic.sheets[0].id;
    let mut other = s
        .symbols
        .symbols
        .iter()
        .find(|v| v.id == c.symbol_id)
        .unwrap()
        .clone();
    other.id = Id::new_v4();
    for p in &mut other.pins {
        p.id = Id::new_v4();
    }
    dest.symbols.symbols = vec![other.clone()];
    dest.footprints.footprints.clear();
    let t = Transform {
        anchor: c.position,
        destination: c.position,
        rotation: 0,
    };
    block.clone().paste(&mut dest, sheet, t, false).unwrap();
    assert_eq!(dest.schematic.components[0].symbol_id, c.symbol_id);
    assert_eq!(dest.schematic.components[0].designator, "R1");
    assert_eq!(dest.symbols.symbols[0], other);
    let before = dest.clone();
    assert!(block.clone().paste(&mut dest, sheet, t, false).is_err());
    assert_eq!(dest, before);
    block.paste(&mut dest, sheet, t, true).unwrap();
    assert_eq!(dest.schematic.components[1].designator, "R?");
}

#[test]
fn snippet_carries_catalog_models_and_other_patterns_offline() {
    use eda_engine::{Coordinate, sourcing};
    use eda_model::{
        Unit,
        schematic::{CatalogPart, ResistorMount, StepModel},
    };
    let product = sourcing::examples()
        .0
        .into_iter()
        .find(|p| p.resistor.mount == ResistorMount::Surface)
        .unwrap();
    let selection = CatalogPart {
        id: Id::new_v4(),
        resistor: product.resistor.clone(),
        supplier: product.supplier,
        order_code: product.offers[0].sku.clone(),
        packing: product.offers[0].packing.clone(),
        source: product.source,
        symbol_id: sourcing::FIXED_SYMBOL_ID,
        footprint_id: sourcing::pattern(product.resistor.mount).id,
    };
    let mut e = Engine::new(fixture::empty_project("Source"));
    let sheet = e.snapshot().schematic.sheets[0].id;
    e.execute(
        e.revision(),
        Command::AcquireResistor {
            part: Box::new(selection.clone()),
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        Command::AddComponent {
            catalog_part: Some(selection.id),
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: Some(selection.footprint_id),
            sheet_id: sheet,
            symbol_id: selection.symbol_id,
            position: Coordinate {
                x: "10".into(),
                y: "10".into(),
                unit: Unit::Millimeter,
            },
            rotation: 0,
            designator: "R1".into(),
            value: selection.resistor.value_label(),
        },
    )
    .unwrap();
    let mut s = e.snapshot().clone();
    let sym = s
        .symbols
        .symbols
        .iter_mut()
        .find(|sym| sym.id == selection.symbol_id)
        .unwrap();
    let alt = sourcing::pattern(ResistorMount::Axial);
    let import = sym.import.as_mut().unwrap();
    if !import.alternate_footprint_ids.contains(&alt.id) && import.footprint_id != alt.id {
        import.alternate_footprint_ids.push(alt.id);
    }
    if !s.footprints.footprints.iter().any(|v| v.id == alt.id) {
        s.footprints.footprints.push(alt.clone());
    }
    import.step_model = Some(StepModel {
        bindings: vec![],
        assets: vec![],
        missing: false,
        name: "case.step".into(),
        contents: "embedded step data".into(),
        placement: String::new(),
        additional_placements: vec![],
    });
    let expected = sym.clone();
    let c = &s.schematic.components[0];
    let b = Block::snippet(&s, &[c.id]).unwrap();
    let mut t = fixture::empty_project("Offline");
    t.symbols.symbols.clear();
    t.footprints.footprints.clear();
    let sheet = t.schematic.sheets[0].id;
    let transform = Transform {
        anchor: c.position,
        destination: c.position,
        rotation: 0,
    };
    b.clone().paste(&mut t, sheet, transform, true).unwrap();
    assert_eq!(t.symbols.symbols, [expected]);
    assert_eq!(t.symbols.catalog_parts, [selection]);
    assert!(t.footprints.footprints.contains(&alt));
    for field in ["catalog", "footprints"] {
        let mut data = serde_json::to_value(&b).unwrap();
        data["dependencies"][field]
            .as_array_mut()
            .unwrap()
            .retain(|v| field == "footprints" && v["id"] != alt.id.to_string());
        let bad: Block = serde_json::from_value(data).unwrap();
        let before = t.clone();
        assert!(bad.paste(&mut t, sheet, transform, true).is_err());
        assert_eq!(t, before);
    }
}

#[test]
fn snippet_rejects_unbounded_sheet_and_library_geometry_before_install() {
    let s = fixture::power_io();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let b = Block::snippet(&s, &[c.id, s.schematic.wires[0].id]).unwrap();
    let mut dest = fixture::empty_project("Other");
    dest.symbols.symbols.clear();
    dest.footprints.footprints.clear();
    let before = dest.clone();
    let sheet = dest.schematic.sheets[0].id;
    let pose = Transform {
        anchor: c.position,
        destination: c.position,
        rotation: 90,
    };
    let mut cases = Vec::new();
    for pointer in [
        "/components/0/position/x",
        "/wires/0/vertices/0/y",
        "/dependencies/symbols/0/pins/0/position/y",
        "/dependencies/footprints/0/pads/0/width",
    ] {
        let mut damaged = serde_json::to_value(&b).unwrap();
        *damaged.pointer_mut(pointer).unwrap() = i64::MIN.into();
        cases.push((serde_json::from_value::<Block>(damaged).unwrap(), pose));
    }
    let mut damaged = b.clone();
    damaged.components[0].part_options.value_offset = Some(Point::new(i64::MAX, 0));
    cases.push((damaged, pose));
    cases.push((
        b.clone(),
        Transform {
            anchor: Point::new(i64::MIN, 0),
            ..pose
        },
    ));
    cases.push((
        b.clone(),
        Transform {
            destination: Point::new(i64::MAX, 0),
            ..pose
        },
    ));
    cases.push((
        b,
        Transform {
            rotation: u16::MAX,
            ..pose
        },
    ));
    for (bad, pose) in cases {
        assert!(bad.paste(&mut dest, sheet, pose, true).is_err());
        assert_eq!(dest, before);
    }
}
