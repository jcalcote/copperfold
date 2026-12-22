use eda_engine::{
    Command, Coordinate, Engine, assembly, eco, fixture,
    sourcing::{self, Query, Supplier},
    variants,
};
use eda_model::{
    Id, Unit,
    schematic::{CatalogPart, ResistorMount},
    units::parse_length,
};

#[test]
fn qualified_resistors_keep_geometry_and_purchasing_identity_across_eco_and_offline_reopen() {
    let catalog = sourcing::examples();
    let initial = fixture::empty_project("Ordering");
    let symbol = sourcing::FIXED_SYMBOL_ID;
    let sheet = initial.schematic.sheets[0].id;
    let mut engine = Engine::new(initial);
    let cases = [
        (
            ResistorMount::Surface,
            100,
            "0603",
            "311-20.0KHRCT-ND",
            "1.7",
            "0.9",
            "0.8",
            "0",
        ),
        (
            ResistorMount::Axial,
            250,
            "Axial",
            "20.0KXBK-ND",
            "10.16",
            "1.6",
            "1.6",
            "0.8",
        ),
        (
            ResistorMount::Surface,
            100,
            "0603",
            "311-20.0KHRTR-ND",
            "1.7",
            "0.9",
            "0.8",
            "0",
        ),
    ];
    let mm = |v: &str| parse_length(v, Unit::Millimeter).unwrap();
    for (i, (mount, mw, package, sku, pitch, width, height, drill)) in cases.iter().enumerate() {
        let q = Query {
            text: "20k".into(),
            mount: Some(*mount),
            package: (*package).into(),
            power_milliwatts: Some(*mw),
            tolerance_ppm: Some(10_000),
        };
        let page = catalog.search(&q, 0).unwrap();
        assert_eq!(page.products.len(), 1);
        let product = &page.products[0];
        assert_eq!(
            &catalog.lookup(sku).unwrap().products,
            [product.clone()].as_slice()
        );
        assert_eq!(
            catalog.lookup(&product.resistor.mpn).unwrap().products,
            page.products
        );
        let offer = product.offers.iter().find(|o| o.sku == *sku).unwrap();
        let fp = sourcing::pattern(*mount);
        let selection = CatalogPart {
            id: Id::new_v4(),
            resistor: product.resistor.clone(),
            supplier: "DigiKey".into(),
            order_code: offer.sku.clone(),
            packing: offer.packing.clone(),
            source: product.source.clone(),
            symbol_id: symbol,
            footprint_id: fp.id,
        };
        engine
            .execute(
                engine.revision(),
                Command::AcquireResistor {
                    part: Box::new(selection.clone()),
                },
            )
            .unwrap();
        let again = engine
            .execute(
                engine.revision(),
                Command::AcquireResistor {
                    part: Box::new(selection.clone()),
                },
            )
            .unwrap();
        assert!(again.transaction_id.is_none());
        assert_eq!(fp.pads[1].position.x - fp.pads[0].position.x, mm(pitch));
        for pad in &fp.pads {
            assert_eq!(
                (pad.width, pad.height, pad.drill),
                (mm(width), mm(height), mm(drill))
            );
        }
        engine
            .execute(
                engine.revision(),
                Command::AddComponent {
                    catalog_part: Some(selection.id),
                    package_id: None,
                    mirrored: false,
                    cut_wire: None,
                    footprint_id: Some(fp.id),
                    sheet_id: sheet,
                    symbol_id: symbol,
                    position: Coordinate {
                        x: (10 + 10 * i).to_string(),
                        y: "10".into(),
                        unit: Unit::Millimeter,
                    },
                    rotation: 0,
                    designator: format!("R{}", i + 1),
                    value: selection.resistor.value_label(),
                },
            )
            .unwrap();
    }
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    let state = engine.snapshot();
    let group = engine.related_documents(&[state.schematic.id]);
    for id in [
        state.schematic.id,
        state.symbols.id,
        state.footprints.id,
        state.pcb.id,
    ] {
        assert!(group.contains(&id));
    }
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("Ordering.edaproj");
    eda_format::project_io::save_all(&manifest, engine.snapshot()).unwrap();
    let state = eda_format::project_io::load_project(&manifest).unwrap();
    assert_eq!(state.pcb.components.len(), 3);
    assert_eq!(state.schematic.bindings.len(), 6);
    let drills: Vec<_> = state
        .pcb
        .pads
        .iter()
        .map(|p| {
            state
                .footprints
                .footprints
                .iter()
                .flat_map(|f| &f.pads)
                .find(|pad| pad.id == p.footprint_pad_id)
                .unwrap()
                .drill
        })
        .collect();
    assert_eq!(drills.iter().filter(|&&d| d == mm("0.8")).count(), 2);
    assert_eq!(drills.iter().filter(|&&d| d == 0).count(), 4);
    assert_eq!(state.symbols.catalog_parts.len(), 3);
    assert!(
        state
            .symbols
            .catalog_parts
            .iter()
            .all(|p| p.resistor.resistance_milliohms == 20_000_000)
    );
    assert_eq!(sourcing::project_catalog(&state).0.len(), 2);
    for csv in [
        assembly::bom_csv(&state),
        variants::consolidated_bom(&state),
    ] {
        assert_eq!(csv.lines().count(), 4);
        for (i, (_, mw, _, sku, ..)) in cases.iter().enumerate() {
            assert!(csv.lines().any(|l| l.contains(sku)
                && l.contains(&format!("R{}", i + 1))
                && l.contains(&format!(",10000,{mw},"))));
        }
    }
    let first = state.schematic.components[0].id;
    let mut engine = Engine::new(state);
    engine
        .execute(
            engine.revision(),
            Command::SetComponent {
                component_id: first,
                designator: None,
                value: Some("47k".into()),
                footprint_id: None,
            },
        )
        .unwrap();
    assert!(!assembly::bom_csv(engine.snapshot()).contains("311-20.0KHRCT-ND"));
}

#[test]
fn incompatible_model_leaves_catalog_and_definitions_unchanged() {
    let state = fixture::empty_project("Unresolved");
    let r = sourcing::examples().0.remove(0);
    let axial = sourcing::pattern(ResistorMount::Axial);
    let part = CatalogPart {
        id: Id::new_v4(),
        resistor: r.resistor,
        supplier: "DigiKey".into(),
        order_code: r.offers[0].sku.clone(),
        packing: r.offers[0].packing.clone(),
        source: r.source,
        symbol_id: sourcing::FIXED_SYMBOL_ID,
        footprint_id: axial.id,
    };
    let mut engine = Engine::new(state.clone());
    assert!(
        engine
            .execute(
                engine.revision(),
                Command::AcquireResistor {
                    part: Box::new(part)
                }
            )
            .is_err()
    );
    assert_eq!(engine.snapshot(), &state);
}

#[test]
fn offers_do_not_cross_conflicting_specs_or_missing_identity() {
    let sample = sourcing::examples().0.remove(0);
    let mut rows = vec![sample.clone()];
    for i in 0..5 {
        let mut other = sample.clone();
        other.offers[0].sku = format!("conflicting-{i}");
        match i {
            0 => other.resistor.package = "0805".into(),
            1 => other.resistor.mpn.push('X'),
            2 => other.resistor.manufacturer.clear(),
            3 => other.resistor.power_milliwatts = 200,
            _ => other.resistor.manufacturer.clear(),
        }
        sourcing::merge_product(&mut rows, other);
    }
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0], sample);
}

#[test]
fn resistance_prefix_case_distinguishes_mega_from_milli() {
    let wanted = sourcing::examples().0[0].resistor.resistance_milliohms;
    assert_eq!(sourcing::resistance("20000000m"), Some(wanted));
    assert_ne!(sourcing::resistance("20000000M"), Some(wanted));
}
