//! Paired and parallel test connectors with real schematic-to-PCB ECO links.
use eda_engine::{
    Command, Engine, eco,
    library::packages::{self, Family},
    signals::*,
};
use eda_model::{
    signals::Directive,
    stack::{native_um as u, preset},
    *,
};
pub fn run(e: &mut Engine, spec: Action) {
    e.execute(e.revision(), Command::SignalTools { spec })
        .unwrap();
}
pub fn update(e: &mut Engine) {
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    assert!(
        proposal.rows.iter().all(|r| r.valid),
        "{:?}",
        proposal
            .rows
            .iter()
            .filter_map(|r| r.reason.clone())
            .collect::<Vec<_>>()
    );
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
}
pub fn build(count: u8, pairs: bool) -> ProjectState {
    let mut spec = Family::Pga.preset();
    spec.columns = 1;
    spec.rows = count;
    spec.pitch_um = 2000;
    spec.width_um = 1100;
    spec.length_um = 1100;
    spec.drill_um = 500;
    grid(spec, pairs)
}
pub fn grid(spec: packages::Package, pairs: bool) -> ProjectState {
    let mut s = eda_engine::fixture::empty_project("Signals");
    let sheet = s.schematic.sheets[0].id;
    let mut part = packages::generate(&spec).unwrap();
    let count = part.symbol.pins.len() as i64;
    for (i, p) in part.symbol.pins.iter_mut().enumerate() {
        p.position = Point::new(3000000, (i as i64 - count / 2) * 2000000);
    }
    for p in &mut part.symbol.artwork[0].vertices {
        p.y = p.y.signum() * count * 1100000
    }
    for (lead, pin) in part.symbol.artwork[1..].iter_mut().zip(&part.symbol.pins) {
        lead.vertices = vec![pin.position, Point::new(2_000_000, pin.position.y)];
    }
    for j in 0..2 {
        let c = Component {
            part_options: Default::default(),
            package_id: None,
            id: Id::new_v4(),
            sheet_id: sheet,
            symbol_id: part.symbol.id,
            position: Point::new(u(90000 + j * 70000), u(90000)),
            rotation: 0,
            mirrored: j == 1,
            designator: format!("J{}", j + 1),
            value: "Connector".into(),
            footprint_id: Some(part.footprint.id),
        };
        for pin in &part.symbol.pins {
            s.schematic.bindings.push(PinBinding {
                id: Id::new_v4(),
                component_id: c.id,
                symbol_pin_id: pin.id,
                footprint_pad_id: part
                    .footprint
                    .pads
                    .iter()
                    .find(|p| p.number == pin.number)
                    .unwrap()
                    .id,
            });
        }
        s.schematic.components.push(c);
    }
    for (i, pin) in part.symbol.pins.iter().enumerate() {
        let name = if pairs {
            format!("USB{}_{}", i / 2, if i % 2 == 0 { "P" } else { "N" })
        } else {
            format!("D{i}")
        };
        let vertices = s
            .schematic
            .components
            .iter()
            .map(|c| eda_engine::connectivity::pin_position(c, pin.position))
            .collect::<Vec<_>>();
        let at = vertices[0];
        s.schematic.wires.push(Wire {
            width_um: None,
            id: Id::new_v4(),
            color: None,
            sheet_id: sheet,
            vertices,
        });
        s.schematic.labels.push(NetLabel {
            style: Default::default(),
            power: None,
            color: None,
            id: Id::new_v4(),
            global: false,
            sheet_id: sheet,
            position: Point::new(at.x + u(12000), at.y),
            name,
        });
    }
    s.footprints.footprints.push(part.footprint);
    s.symbols.symbols.push(part.symbol);
    s.pcb.board.outline = vec![
        Point::default(),
        Point::new(u(50000), 0),
        Point::new(u(50000), u(30000)),
        Point::new(0, u(30000)),
    ];
    s.pcb.board.stack = preset(4);
    s.pcb.board.copper_layers = 4;
    let mut e = Engine::new(s);
    if pairs {
        let pairs = e
            .snapshot()
            .schematic
            .labels
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .map(|(i, v)| Directive {
                name: format!("USB{i}"),
                class: "USB".into(),
                positive: v[0].id,
                negative: v[1].id,
            })
            .collect();
        run(&mut e, Action::Directives { sheet, pairs });
    }
    update(&mut e);
    if pairs {
        let mut plan = e.snapshot().pcb.board.signals.clone();
        plan.rules.push(eda_model::signals::Rule {
            name: "USB gap".into(),
            class: "USB".into(),
            gap_um: Some(eda_model::Microns::whole(350)),
            ..Default::default()
        });
        run(&mut e, Action::Configure { plan });
    }
    let mut s = e.snapshot().clone();
    for c in &mut s.pcb.components {
        c.position = Point::new(u(if c.designator == "J1" { 5000 } else { 45000 }), u(15000));
    }
    s
}
pub fn bundle(s: &ProjectState) -> Bundle {
    if let Some(p) = s.pcb.board.signals.pairs.first() {
        Bundle {
            pair: Some(p.name.clone()),
            lanes: pair_lanes(s, p, None).unwrap(),
            gap_um: Some(eda_model::Microns::whole(350)),
            ..Default::default()
        }
    } else {
        Bundle {
            lanes: s
                .pcb
                .nets
                .iter()
                .map(|n| terminals(s, n.id, None).unwrap())
                .collect(),
            gap_um: Some(eda_model::Microns::whole(550)),
            ..Default::default()
        }
    }
}
