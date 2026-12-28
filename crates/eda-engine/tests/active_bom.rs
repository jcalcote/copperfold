use eda_engine::{
    Command, Engine,
    active_bom::{self as bom, Edit},
    assembly, fixture, variants,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, sourcing::*};
fn save(index: Option<usize>, c: Choice) -> Edit {
    Edit::Save {
        index,
        choice: Box::new(c),
    }
}
fn command(design_id: Id, edit: Edit) -> Command {
    Command::EditSolutions {
        design_id,
        edit: Box::new(edit),
    }
}
fn run(e: &mut Engine, id: Id, edit: Edit) {
    e.execute(e.revision(), command(id, edit)).unwrap();
}
fn example() -> (Engine, Id, Choice) {
    let mut s = fixture::power_io();
    let r = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    r.part_options.generic = Some(eda_model::schematic::GenericRatings {
        voltage_mv: 25000,
        tolerance_ppm: 10000,
        reviewed: true,
        ..Default::default()
    });
    let l = assembly::bill_of_materials(&s)
        .into_iter()
        .find(|l| l.designators.iter().any(|d| d == "R1"))
        .unwrap();
    let mut c = bom::blank(&l);
    c.part.manufacturer = "Example".into();
    c.part.mpn = "Part-01".into();
    c.part.document = "Drawing 1".into();
    c.part.ratings = bom::requirements(&l);
    c.part.pin_map_checked = true;
    c.part.fit_checked = true;
    c.part.lifecycle = Lifecycle::Active;
    let id = bom::design_id(&l);
    (Engine::new(s), id, c)
}
#[test]
fn choices_follow_engineering_and_preserve_board() {
    let (mut e, id, mut c) = example();
    let before = e.snapshot().clone();
    let old = e.revision();
    c.approval = Some("untrusted".into());
    run(&mut e, id, save(None, c.clone()));
    assert!(
        bom::group(e.snapshot(), id).unwrap().choices[0]
            .approval
            .is_none()
    );
    assert!(
        e.execute(old, command(id, Edit::Approve { index: 0 }))
            .is_err()
    );
    run(&mut e, id, Edit::Approve { index: 0 });
    assert!(assembly::bom_csv(e.snapshot()).contains("Part-01"));
    assert!(
        e.execute(e.revision(), command(id, save(None, c.clone())))
            .is_err()
    );
    c.part.mpn = "Part-02".into();
    c.project_only = true;
    c.part.ratings.voltage_mv = 16000;
    run(&mut e, id, save(None, c.clone()));
    assert!(
        e.execute(e.revision(), command(id, Edit::Approve { index: 1 }))
            .is_err()
    );
    c.part.ratings.voltage_mv = 50000;
    run(&mut e, id, save(Some(1), c.clone()));
    run(&mut e, id, Edit::Approve { index: 1 });
    run(&mut e, id, Edit::Prefer { index: 1 });
    assert!(variants::consolidated_bom(e.snapshot()).contains("Part-02"));
    assert_eq!(e.snapshot().pcb, before.pcb);
    assert_eq!(e.snapshot().schematic, before.schematic);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("review.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut reopened = load_project(&path).unwrap();
    assert_eq!(reopened.symbols.solutions, e.snapshot().symbols.solutions);
    assert!(assembly::bom_csv(&reopened).contains("Part-02"));
    let r = reopened
        .schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    r.value = "different".into();
    assert!(!assembly::bom_csv(&reopened).contains("Part-02"));
    c.part.revision = "B".into();
    run(&mut e, id, save(Some(0), c));
    assert!(assembly::bom_csv(e.snapshot()).contains("Part-01"));
    let result = e
        .execute(e.revision(), command(id, Edit::Withdraw { index: 1 }))
        .unwrap();
    assert!(!assembly::bom_csv(e.snapshot()).contains("Part-01"));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert!(assembly::bom_csv(e.snapshot()).contains("Part-01"));
}
#[test]
fn offers_rank_by_available_extended_price_without_reapproval() {
    let (mut e, id, mut c) = example();
    run(&mut e, id, save(None, c.clone()));
    run(&mut e, id, Edit::Approve { index: 0 });
    let mut o = Offer {
        supplier: "First".into(),
        order_code: "SKU".into(),
        stock: Some(100),
        unit_micros: Some(20000),
        currency: "USD".into(),
        observed: "2026-12-18".into(),
        source: "Fixture".into(),
        minimum: 10,
        multiple: 5,
        ..Default::default()
    };
    c.offers.push(o.clone());
    o.supplier = "Second".into();
    o.stock = Some(20);
    o.unit_micros = Some(10000);
    c.offers.push(o);
    run(&mut e, id, save(Some(0), c.clone()));
    assert!(
        bom::procurement(e.snapshot(), 11)
            .unwrap()
            .contains("Second,SKU,USD,0.150000")
    );
    assert!(
        bom::procurement(e.snapshot(), 21)
            .unwrap()
            .contains("First,SKU,USD,0.500000")
    );
    assert!(
        bom::procurement(e.snapshot(), 101)
            .unwrap()
            .contains("Insufficient stock")
    );
    c.offers[1].currency = "CAD".into();
    assert_eq!(bom::best_offer(&c, 10).unwrap().supplier, "First");
    c.offers[1].source.clear();
    assert!(
        e.execute(e.revision(), command(id, save(Some(0), c)))
            .is_err()
    );
}

#[test]
fn portable_revisions_are_local_and_require_fresh_approval() {
    use eda_engine::{
        component_library::*,
        generic::{self, Target},
    };
    let mut spec = generic::family("electro").unwrap().draft();
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 12500)));
    spec.value = "470uF".into();
    spec = generic::evidence::propose(
        &spec,
        &generic::evidence::Evidence {
            document: "Can drawing".into(),
            page: 4,
            drawing: "Case C".into(),
            revision: "1".into(),
            unit: "mm".into(),
            table: "height = 12 ± 0.5".into(),
        },
    )
    .unwrap()
    .spec;
    let mut source = Engine::new(fixture::empty_project("source"));
    let place = |e: &Engine| Target::Place {
        sheet_id: e.snapshot().schematic.sheets[0].id,
        designator: "C7".into(),
        position: eda_engine::Coordinate {
            x: "50".into(),
            y: "40".into(),
            unit: eda_model::Unit::Millimeter,
        },
        rotation: 0,
        mirrored: false,
        cut_wire: None,
    };
    source
        .execute(
            source.revision(),
            Command::PutGeneric {
                spec: Box::new(spec.clone()),
                target: place(&source),
            },
        )
        .unwrap();
    let l = assembly::bill_of_materials(source.snapshot()).remove(0);
    let key = bom::design_id(&l);
    let mut c = bom::blank(&l);
    c.part.manufacturer = "Example".into();
    c.part.mpn = "X".into();
    c.part.document = "Fixture".into();
    c.part.pin_map_checked = true;
    c.part.fit_checked = true;
    c.offers.push(Offer {
        supplier: "Local".into(),
        order_code: "Code".into(),
        ..Default::default()
    });
    run(&mut source, key, save(None, c.clone()));
    run(&mut source, key, Edit::Approve { index: 0 });
    c.part.mpn = "Y".into();
    c.project_only = true;
    run(&mut source, key, save(None, c));
    let first = capture(source.snapshot(), spec.clone(), None, None).unwrap();
    assert_eq!(first.candidates.len(), 1);
    let text = serde_json::to_string(&first).unwrap();
    assert!(!text.contains("Local"));
    let mut dest = Engine::new(fixture::empty_project("consumer"));
    let unplaced = capture(dest.snapshot(), spec.clone(), None, Some(&first)).unwrap();
    assert_eq!(unplaced.candidates, first.candidates);
    assert!(!unplaced.candidates[0].pin_map_checked && !unplaced.candidates[0].fit_checked);
    let result = dest
        .execute(
            dest.revision(),
            Command::UseRevision {
                entry: serde_json::from_str(&text).unwrap(),
                target: place(&dest),
            },
        )
        .unwrap();
    let id = result.changed_object_ids[0];
    let g = bom::group(dest.snapshot(), key).unwrap();
    assert!(
        g.choices[0].offers.is_empty()
            && g.choices[0].approval.is_none()
            && !g.choices[0].part.pin_map_checked
    );
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("consumer.edaproj");
    save_all(&path, dest.snapshot()).unwrap();
    let mut dest = Engine::new(load_project(&path).unwrap());
    let state = dest.snapshot();
    let restored = generic::Spec::from_component(state, &state.schematic.components[0]).unwrap();
    assert_eq!(restored.physical, spec.physical);
    let mut local = bom::group(state, key).unwrap().choices[0].clone();
    local.part.fit_checked = true;
    local.part.pin_map_checked = true;
    run(&mut dest, key, save(Some(0), local));
    run(&mut dest, key, Edit::Approve { index: 0 });
    let selected = |e: &Engine| {
        let state = e.snapshot();
        bom::selected(state, &assembly::bill_of_materials(state)[0]).is_some()
    };
    assert!(selected(&dest));
    let mut altered = first.clone();
    altered.spec.value = "22uF".into();
    assert!(altered.validate().is_err());
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 20000)));
    let next = capture(dest.snapshot(), spec, Some(id), None).unwrap();
    assert_eq!(next.identity.number, 2);
    assert!(
        next.compare(dest.snapshot(), Some(id))
            .unwrap()
            .iter()
            .any(|msg| msg.contains("ECO"))
    );
    let target = Target::Edit {
        component_id: id,
        reselected_order: false,
    };
    dest.execute(
        dest.revision(),
        Command::UseRevision {
            entry: Box::new(next),
            target: target.clone(),
        },
    )
    .unwrap();
    assert!(
        dest.execute(
            dest.revision(),
            Command::UseRevision {
                entry: Box::new(first),
                target
            }
        )
        .is_err()
    );
    assert!(!selected(&dest));
    assert!(dest.snapshot().pcb.components.is_empty());
}

#[test]
fn evidence_maps_limits_without_silent_confirmation() {
    use eda_engine::generic::{self, evidence::*};
    use eda_model::physical::{Housing, Origin};
    let mut spec = generic::family("electro").unwrap().draft();
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 12500)));
    spec.ratings.reviewed = true;
    spec.ratings.manufacturer = "Old".into();
    spec.ratings.mpn = "Old-1".into();
    let mut evidence = Evidence {
        document: "Test drawing".into(),
        page: 2,
        drawing: "Case A".into(),
        revision: "B".into(),
        unit: "mm".into(),
        table: "diameter = 9.75 ± .25\nheight = - | 12 | 12.5\npitch = 5".into(),
    };
    let mapped = propose(&spec, &evidence).unwrap();
    assert_eq!(mapped.unchanged, ["lead", "standoff"]);
    assert!(
        spec.ratings.reviewed
            && !mapped.spec.ratings.reviewed
            && mapped.spec.ratings.mpn.is_empty()
    );
    let Housing::RadialCan(h) = &mapped.spec.physical.as_ref().unwrap().housing else {
        panic!()
    };
    assert_eq!(
        (h.diameter.min_um, h.diameter.max_um),
        (Some(9500), Some(10000))
    );
    let source = h.height.source.as_ref().unwrap();
    assert_eq!(source.page, Some(2));
    assert_eq!(source.method, Origin::Agent);
    assert!(!source.confirmed);
    assert_eq!(h.lead.source, None);
    for bad in [
        "",
        "pitch = 1 2",
        "pitch = 3 2 1",
        "D = 5",
        "height = - - -",
        "pitch = 5\npitch = 6",
        "lead = 2 +/- 3",
        "height = 1e20",
        "height = 1,25",
    ] {
        evidence.table = bad.into();
        assert!(propose(&spec, &evidence).is_err(), "{bad}");
    }
    evidence.unit = "mil".into();
    evidence.table = "height = 400.1 401 401.1".into();
    let mapped = propose(&spec, &evidence).unwrap();
    let Housing::RadialCan(c) = &mapped.spec.physical.as_ref().unwrap().housing else {
        panic!()
    };
    assert_eq!(
        (c.height.min_um, c.height.nominal_um, c.height.max_um),
        (Some(10162), Some(10185), Some(10188))
    );
    evidence.unit = "mm".into();
    evidence.table = "width = 1.5 1.6 1.7".into();
    let mut chip = generic::family("r").unwrap().draft();
    chip.physical =
        generic::physical::calculation_example(generic::family("r").unwrap()).map(Box::new);
    let mapped = propose(&chip, &evidence).unwrap();
    let mut measured = mapped.spec.footprint().unwrap();
    let original = chip.footprint().unwrap();
    assert_ne!(measured.id, original.id);
    for (a, b) in measured.pads.iter_mut().zip(&original.pads) {
        a.id = b.id;
    }
    assert_eq!(measured.pads, original.pads);
}
#[test]
fn variants_do_not_order_unfitted_or_different_value() {
    use eda_model::project::{AssemblyVariant, PartVariation};
    let (mut e, id, c) = example();
    run(&mut e, id, save(None, c));
    run(&mut e, id, Edit::Approve { index: 0 });
    let mut state = e.snapshot().clone();
    let r = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .id;
    let v = Id::new_v4();
    state.manifest.variants.insert(
        v,
        AssemblyVariant {
            name: "No resistor".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                r,
                PartVariation {
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
                    alternate: None,
                    not_fitted: true,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    state.output_job.variant_id = Some(v);
    assert!(!bom::procurement(&state, 20).unwrap().contains("Part-01"));
    let part = state
        .manifest
        .variants
        .get_mut(&v)
        .unwrap()
        .parts
        .get_mut(&r)
        .unwrap();
    part.not_fitted = false;
    part.comment = Some("22k".into());
    assert!(!bom::procurement(&state, 20).unwrap().contains("Part-01"));
    state.output_job.variant_id = None;
    assert!(bom::procurement(&state, 20).unwrap().contains("Part-01"));
    let fp = state
        .schematic
        .components
        .iter()
        .find(|c| c.id == r)
        .unwrap()
        .footprint_id
        .unwrap();
    state
        .footprints
        .footprints
        .iter_mut()
        .find(|p| p.id == fp)
        .unwrap()
        .pads[0]
        .width += 1;
    assert!(!bom::procurement(&state, 20).unwrap().contains("Part-01"));
}

#[test]
fn stable_alternate_across_review_reorder_suspend_and_reopen() {
    use eda_model::outputs::Generator as G;
    use variants::VariationEdit as V;
    let (mut e, id, mut c) = example();
    for i in 0..2 {
        c.part.mpn = format!("Option-{i}");
        run(&mut e, id, save(None, c.clone()));
        run(&mut e, id, Edit::Approve { index: i });
    }
    let mut s = e.snapshot().clone();
    let r = s
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap()
        .clone();
    let mut second = r.clone();
    second.id = Id::new_v4();
    second.designator = "R2X".into();
    s.schematic.components.push(second);
    let alt = variants::alternatives(&s, None, &r)[1].clone();
    let mut e = Engine::new(s);
    let variant_id = e
        .execute(
            e.revision(),
            Command::CreateVariant {
                name: "Alternate".into(),
                description: String::new(),
                copy_from: None,
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let change = |change| Command::VaryComponents {
        variant_id,
        component_ids: vec![r.id],
        change,
    };
    e.execute(e.revision(), change(V::Alternate(Some(alt))))
        .unwrap();
    e.execute(
        e.revision(),
        Command::SetOutputVariant {
            variant_id: Some(variant_id),
        },
    )
    .unwrap();
    let assert_split = |s: &eda_model::ProjectState| {
        let lines = bom::report(s, 4);
        for (d, mpn) in [("R1", "Option-1"), ("R2X", "Option-0")] {
            let row = lines
                .iter()
                .find(|l| l.designators.iter().any(|x| x == d))
                .unwrap();
            assert_eq!(row.mpn, mpn);
            assert_eq!(row.quantity, 4);
        }
        assert!(variants::detail_report(s, assembly::job_variant(s)).contains("Option-1"));
        assert!(variants::consolidated_bom(s).contains("Option-1"));
    };
    assert_split(e.snapshot());
    run(&mut e, id, Edit::Prefer { index: 1 });
    let lines = bom::report(e.snapshot(), 4);
    assert!(lines.iter().any(|l| l.mpn == "Option-1" && l.quantity == 8));
    run(&mut e, id, Edit::Prefer { index: 1 });
    assert_split(e.snapshot());
    e.execute(e.revision(), change(V::Alternate(None))).unwrap();
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_split(e.snapshot());
    let manifest = eda_format::manifest::write_project(&e.snapshot().manifest).unwrap();
    assert_eq!(
        eda_format::manifest::parse_project(&manifest).unwrap(),
        e.snapshot().manifest
    );
    run(&mut e, id, Edit::Withdraw { index: 1 });
    assert!(
        assembly::review(e.snapshot(), G::Bom)
            .unwrap_err()
            .contains("R1")
    );
    assert!(
        bom::report(e.snapshot(), 1)
            .iter()
            .any(|l| l.designators == ["R1"] && l.mpn.is_empty() && l.order.is_none())
    );
    assert!(bom::procurement(e.snapshot(), 4).is_err());
    assert!(assembly::review(e.snapshot(), G::Consolidated).is_err());
    e.execute(e.revision(), change(V::NotFitted(true))).unwrap();
    assert!(bom::procurement(e.snapshot(), 4).is_ok());
    assert!(assembly::review(e.snapshot(), G::Bom).is_ok());
    let v = assembly::job_variant(e.snapshot()).unwrap();
    let a = v.parts[&r.id].alternate.as_ref().unwrap();
    assert_eq!(
        variants::alternate_status(e.snapshot(), Some(v), &r, a),
        "Suspended · stale"
    );
    assert!(variants::alternatives(e.snapshot(), Some(v), &r).is_empty());
    assert!(variants::detail_report(e.snapshot(), Some(v)).contains("Suspended · stale Option-1"));
    assert!(
        bom::report(e.snapshot(), 1)
            .iter()
            .any(|l| l.designators == ["R1"] && l.quantity == 0 && l.order.is_none())
    );
    e.execute(e.revision(), change(V::NotFitted(false)))
        .unwrap();
    assert!(assembly::review(e.snapshot(), G::Bom).is_err());
    e.execute(e.revision(), change(V::Reset)).unwrap();
    assert!(assembly::review(e.snapshot(), G::Bom).is_ok());
}

#[test]
fn active_document_orders_independently_of_manufacturing_and_library() {
    use eda_format::project_io::save_one;
    use eda_model::bom::*;
    let (seed, design, mut choice) = example();
    let mut s = seed.snapshot().clone();
    let r = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .clone();
    for (name, dnp) in [("R201", false), ("R301", true)] {
        let mut copy = r.clone();
        copy.designator = name.into();
        copy.id = Id::new_v4();
        copy.part_options.dnp = dnp;
        s.schematic.components.push(copy);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("B.edaproj");
    save_all(&path, &s).unwrap();
    let mut e = Engine::new(s);
    let mut settings = Settings {
        quantity: 25,
        ..Default::default()
    };
    settings.current.columns[0].alias = "Assembly positions".into();
    settings.sets.push(Set {
        name: "First".into(),
        layout: settings.current.clone(),
    });
    settings.current.columns.reverse();
    settings.sets.push(Set {
        name: "Second".into(),
        layout: settings.current.clone(),
    });
    settings.current.columns[0].width = 211;
    let b = e.add_bom(&path, "Order", settings.clone()).unwrap();
    assert_eq!(
        load_project(&path).unwrap().active_bom.unwrap().settings,
        settings
    );
    choice.offers.push(Offer {
        supplier: "Shop".into(),
        order_code: "SKU".into(),
        stock: Some(100),
        unit_micros: Some(20000),
        currency: "USD".into(),
        observed: "2026-12-18".into(),
        source: "Fixture".into(),
        minimum: 60,
        multiple: 1,
        ..Default::default()
    });
    run(&mut e, design, save(None, choice));
    run(&mut e, design, Edit::Approve { index: 0 });
    let s = e.snapshot();
    let line = bom::report(s, 25)
        .into_iter()
        .find(|l| l.design_id == design && l.fitted)
        .unwrap();
    assert_eq!((line.quantity, line.order), (50, Some(60)));
    let csv = bom::procurement(s, 25).unwrap();
    assert!(csv.contains(",50,60,Example,Part-01,Shop,SKU,"));
    assert!(!csv.contains("R301"));
    let report = assembly::bom_csv(s);
    assert!(report.contains("Part-01") && !report.contains("Assembly positions"));
    assert_eq!(
        assembly::bill_of_materials(s)
            .into_iter()
            .find(|l| l.fitted && bom::design_id(l) == design)
            .unwrap()
            .designators
            .len(),
        2
    );
    let symbol = s.symbols.id;
    save_one(&path, s, symbol).unwrap();
    e.mark_saved(&[symbol]);
    settings.quantity = 88;
    let edit = Command::SetActiveBom {
        settings: Box::new(settings),
    };
    let rev = e.revision();
    let transaction_id = e
        .execute(rev, edit.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(e.execute(rev, edit).is_err());
    assert!(e.remove_bom(&path).is_err());
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert!(e.dirty_documents().is_empty());
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    e.commit_discard(e.prepare_discard(&[b.id]).unwrap())
        .unwrap();
    assert_eq!(
        e.snapshot().active_bom.as_ref().unwrap().settings.quantity,
        25
    );
    e.remove_bom(&path).unwrap();
    let reopened = load_project(&path).unwrap();
    assert!(reopened.active_bom.is_none());
    assert!(dir.path().join("Order.cfbom").exists());
    assert_eq!(assembly::bom_csv(&reopened), report);
}

#[test]
fn membership_overflow_is_rejected_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Test.edaproj");
    let mut s = fixture::project_only("Test");
    s.manifest.revision = u64::MAX;
    save_all(&path, &s).unwrap();
    let mut e = Engine::new(s.clone());
    assert!(e.add_bom(&path, "New", Default::default()).is_err());
    assert_eq!(load_project(&path).unwrap(), s);
    assert!(!dir.path().join("New.cfbom").exists());
    s.manifest.revision -= 1;
    let mut e = Engine::new(s);
    let doc = e.add_bom(&path, "Present", Default::default()).unwrap();
    let before = e.snapshot().clone();
    assert!(e.save_document_as(&path, doc.id, "New").is_err());
    assert!(e.remove_bom(&path).is_err());
    assert_eq!(load_project(&path).unwrap(), before);
    assert_eq!(e.snapshot(), &before);
    assert!(!dir.path().join("New.cfbom").exists());
}

#[test]
fn supplier_revisions_reprice_without_touching_approval_or_design() {
    let (mut e, id, mut c) = example();
    let before = e.snapshot().clone();
    let mut o = Offer {
        supplier: "First".into(),
        order_code: "A".into(),
        minimum: 10,
        multiple: 4,
        stock: Some(11),
        unit_micros: Some(1),
        currency: "USD".into(),
        observed: "2026-12-22".into(),
        source: "Quote".into(),
        ..Default::default()
    };
    c.offers.push(o.clone());
    o.supplier = "Second".into();
    o.order_code = "B,\"22\"\n3".into();
    o.stock = Some(15);
    o.unit_micros = Some(50000);
    o.source = "Fixture, \"observed\"".into();
    c.offers.push(o.clone());
    run(&mut e, id, save(None, c.clone()));
    run(&mut e, id, Edit::Approve { index: 0 });
    let approval = bom::group(e.snapshot(), id).unwrap().choices[0]
        .approval
        .clone()
        .unwrap();
    let csv = bom::procurement(e.snapshot(), 5).unwrap();
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    let order = reader
        .records()
        .map(Result::unwrap)
        .find(|r| &r[0] == "R1")
        .unwrap();
    assert_eq!(
        (&order[3], &order[4], &order[7], &order[8]),
        ("5", "12", "Second", o.order_code.as_str())
    );
    assert_eq!(
        (&order[9], &order[10], &order[11], &order[12]),
        ("USD", "0.600000", "2026-12-22", o.source.as_str())
    );
    assert!(order[13].contains("Manual observation"));
    c.offers[1].stock = Some(10);
    c.offers[0].order_code = "Revised".into();
    c.offers[0].source = "Requote".into();
    run(&mut e, id, save(Some(0), c.clone()));
    let csv = bom::procurement(e.snapshot(), 5).unwrap();
    assert!(csv.contains("Revised,USD,0.000012,2026-12-22,Requote,Insufficient stock"));
    c.offers.remove(1);
    c.offers[0].stock = Some(0);
    c.offers[0].unit_micros = Some(0);
    run(&mut e, id, save(Some(0), c.clone()));
    let line = bom::report(e.snapshot(), 5)
        .into_iter()
        .find(|r| r.design_id == id)
        .unwrap();
    assert!(line.total.is_none());
    assert!(line.warnings.join(" ").contains("Zero price"));
    assert!(line.warnings.join(" ").contains("Insufficient stock"));
    c.offers.clear();
    run(&mut e, id, save(Some(0), c));
    assert_eq!(
        bom::group(e.snapshot(), id).unwrap().choices[0]
            .approval
            .as_ref(),
        Some(&approval)
    );
    assert_eq!(e.snapshot().schematic, before.schematic);
    assert_eq!(e.snapshot().pcb, before.pcb);
    assert_eq!(bom::order_quantity(&o, u64::MAX), None);
}

#[test]
fn exact_identity_incomplete_drafts_and_stale_ranks() {
    let (mut e, id, mut c) = example();
    run(&mut e, id, save(None, c.clone()));
    run(&mut e, id, Edit::Approve { index: 0 });
    c.part.manufacturer = "EXAMPLE".into();
    assert!(
        e.execute(e.revision(), command(id, save(None, c.clone())))
            .is_err()
    );
    c.part.mpn = "part-01".into();
    c.part.value.push(' ');
    run(&mut e, id, save(None, c.clone()));
    assert!(
        e.execute(e.revision(), command(id, Edit::Approve { index: 1 }))
            .is_err()
    );
    c.part.value.pop();
    c.part.fit_checked = false;
    run(&mut e, id, save(Some(1), c.clone()));
    assert!(
        e.execute(e.revision(), command(id, Edit::Approve { index: 1 }))
            .is_err()
    );
    c.part.fit_checked = true;
    run(&mut e, id, save(Some(1), c));
    run(&mut e, id, Edit::Approve { index: 1 });
    let rev = e.revision();
    run(&mut e, id, Edit::Prefer { index: 1 });
    assert!(
        e.execute(rev, command(id, Edit::Remove { index: 1 }))
            .is_err()
    );
    let mut s = e.snapshot().clone();
    s.output_job.variant_id = Some(Id::new_v4());
    assert!(bom::report(&s, 1).is_empty());
    assert!(bom::procurement(&s, 1).is_err());
    let mut missing = Engine::new(s);
    assert!(
        missing
            .execute(missing.revision(), command(id, Edit::Withdraw { index: 0 }))
            .is_err()
    );
}

#[test]
fn reverting_design_recovers_choice_but_changed_pin_requires_review() {
    let (mut e, id, c) = example();
    run(&mut e, id, save(None, c));
    run(&mut e, id, Edit::Approve { index: 0 });
    let mut state = e.snapshot().clone();
    let r = state
        .schematic
        .components
        .iter()
        .position(|c| c.designator == "R1")
        .unwrap();
    let original = state.schematic.components[r].clone();
    state.schematic.components[r].value.push_str(" changed");
    assert!(!bom::procurement(&state, 1).unwrap().contains("Part-01"));
    state.schematic.components[r] = original.clone();
    assert!(bom::procurement(&state, 1).unwrap().contains("Part-01"));
    state
        .symbols
        .symbols
        .iter_mut()
        .find(|s| s.id == original.symbol_id)
        .unwrap()
        .pins[0]
        .number
        .push('a');
    let row = bom::report(&state, 1)
        .into_iter()
        .find(|r| r.design_id == id)
        .unwrap();
    assert!(row.mpn.is_empty());
    assert!(row.reviews[0][0].contains("Models changed"));
}
