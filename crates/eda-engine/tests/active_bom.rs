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
    assert!(bom::procurement(e.snapshot(), 11).contains("Second,SKU,USD,0.150000"));
    assert!(bom::procurement(e.snapshot(), 21).contains("First,SKU,USD,0.500000"));
    assert!(bom::procurement(e.snapshot(), 101).contains("Insufficient stock"));
    c.offers[1].currency = "CAD".into();
    assert_eq!(bom::best_offer(&c, 10).unwrap().supplier, "First");
    c.offers[1].source.clear();
    assert!(
        e.execute(e.revision(), command(id, save(Some(0), c)))
            .is_err()
    );
}
