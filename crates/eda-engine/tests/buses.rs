#[path = "support/bus.rs"]
mod fixture;
use eda_engine::{
    Command, Engine, bus, checks, connectivity, eco,
    planning::batch,
    schematic_selection::{Block, Transform, reposition},
};
use eda_model::{stack::native_um as u, *};
use fixture::build;
fn reopen(s: &ProjectState) -> ProjectState {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Signals.edaproj");
    eda_format::project_io::save_all(&path, s).unwrap();
    let r = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(s.pcb, r.pcb);
    assert_eq!(s.schematic, r.schematic);
    r
}
#[test]
fn hierarchy_routes_only_individual_members() {
    let s = reopen(&build());
    let nets = connectivity::compile(&s);
    assert_eq!(nets.len(), 4, "{nets:?}");
    for i in 0..4 {
        let net = nets.iter().find(|n| n.names == [format!("D{i}")]).unwrap();
        assert_eq!(net.pins.len(), 2);
    }
    let findings = checks::erc(&s);
    assert!(findings.is_empty(), "{findings:?}");
    let mut e = Engine::new(s);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let req = batch::Request {
        layers: vec![Layer::TopCopper],
        max_vias: 0,
        ..Default::default()
    };
    let report = batch::review(e.snapshot(), &req, || true, |_| {}).unwrap();
    assert_eq!(report.completed, 4);
    e.execute(e.revision(), report.command()).unwrap();
    assert!(checks::drc(&reopen(e.snapshot())).is_empty());
}
#[test]
fn bus_diagnostics() {
    assert!(bus::parse("D[7..0]").unwrap().contains("D4"));
    for name in ["[0..2]", "D[2..]", "D[2..-1]", "D[0..65536]"] {
        assert!(bus::parse(name).is_none())
    }
    let mut s = build();
    s.schematic.labels[0].name = "D4".into();
    let mut l = s.schematic.labels[4].clone();
    l.id = Id::new_v4();
    l.name = "D[3..0]".into();
    s.schematic.labels.push(l);
    let f = checks::erc(&s);
    assert!(
        f.iter()
            .any(|v| v.rule_id == "ERC_BUS" && v.explanation.contains("D4"))
    );
    assert!(f.iter().any(|v| v.rule_id == "ERC_BUS_ORDER"));
    let mut s = build();
    s.schematic.sheets[1].ports[0].name = "D[3..0]".into();
    assert_eq!(connectivity::compile(&s).len(), 8);
    assert!(checks::erc(&s).iter().any(|v| v.rule_id == "ERC_BUS"));
}
#[test]
fn move_copy_delete() {
    let mut s = build();
    let page = &s.schematic.sheets[0];
    let sheet = page.id;
    let id = page.buses[0].id;
    let t = Transform {
        anchor: Point::default(),
        destination: Point::new(u(2000), 0),
        rotation: 0,
    };
    reposition(&mut s, &[id], t, true).unwrap();
    assert_eq!(s.schematic.labels[4].position.x, u(127000));
    assert_eq!(connectivity::compile(&s).len(), 4);
    assert!(checks::erc(&s).is_empty());
    assert_eq!(s.schematic.sheets[0].buses.len(), 6);
    let ids = Block::capture(&s, &[id])
        .unwrap()
        .paste(&mut s, sheet, t, false)
        .unwrap();
    assert_ne!(ids[0], id);
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::DeleteSchematicSelection { object_ids: ids },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.sheets[0].buses.len(), 6);
}

#[test]
fn two_entries_can_share_a_bus_tip_without_shorting_their_wires() {
    let mut s = build();
    let page = &mut s.schematic.sheets[0];
    let common = page.buses[1].vertices[0];
    page.buses[2].vertices[0] = common;
    assert!(page.buses[2].valid());
    assert_eq!(connectivity::compile(&s).len(), 4);
    assert!(checks::erc(&s).is_empty());
    // Replace entries by bare wires ending at that same tip. This IS a short.
    s.schematic.sheets[0].buses.drain(1..=2);
    for w in &mut s.schematic.wires[..2] {
        w.vertices.push(common)
    }
    assert_eq!(connectivity::compile(&s).len(), 5); // Short stays local. The child has two open nets.
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_MULTIPLE_NET_NAMES")
    );
}

#[test]
fn bus_crossings_tees_and_scalar_crossings() {
    let mut s = build();
    let page = &mut s.schematic.sheets[0];
    let mut other = page.buses[0].clone();
    other.id = Id::new_v4();
    let p = |x| Point::new(u(x), u(95000));
    other.vertices = vec![p(110000), p(135000)];
    page.buses.push(other);
    let mut l = s.schematic.labels[4].clone();
    l.id = Id::new_v4();
    l.name = "Q[2..1]".into();
    l.position = p(110000);
    s.schematic.labels.push(l);
    assert!(checks::erc(&s).is_empty());
    s.schematic.sheets[0].buses.last_mut().unwrap().vertices[1] = p(125000);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("Conflicting bus ranges"))
    );
    let mut s = build();
    s.schematic.sheets[0].buses[1].vertices[0].x += u(1000);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("Connect the entry"))
    );
    assert_eq!(connectivity::compile(&s).len(), 5);
}

#[test]
fn global_range_connects_across_pages_only_when_both_sides_opt_in() {
    let mut s = build();
    s.schematic.sheets[0].symbols[0].entries.clear();
    s.schematic.sheets[1].ports.clear();
    s.schematic.labels[4].global = true;
    assert_eq!(connectivity::compile(&s).len(), 8);
    s.schematic.labels[5].global = true;
    assert_eq!(connectivity::compile(&s).len(), 4);
}

#[test]
fn direct_taps_follow_the_trunk_and_never_connect_a_crossing() {
    let mut s = build();
    let page = &s.schematic.sheets[1];
    let id = page.buses[0].id;
    let port = page.ports[0].id;
    let t = Transform {
        anchor: Point::default(),
        destination: Point::new(-u(4000), 0),
        rotation: 0,
    };
    reposition(&mut s, &[id], t, true).unwrap();
    assert!(checks::erc(&s).is_empty());
    reposition(&mut s, &[port], t, true).unwrap();
    assert!(checks::erc(&s).is_empty());
    let p = s.schematic.sheets[1].buses[0].vertices[0];
    let wire = &mut s.schematic.wires[4];
    wire.vertices[0].x = p.x - u(10000);
    assert_eq!(connectivity::compile(&s).len(), 5);
}

#[test]
fn fresh_board_eco_creates_only_scalar_nets() {
    let mut s = build();
    s.pcb.components.clear();
    s.pcb.pads.clear();
    s.pcb.nets.clear();
    let mut e = Engine::new(s);
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    let s = reopen(e.snapshot());
    assert_eq!(s.pcb.components.len(), 2);
    assert_eq!(s.pcb.nets.len(), 4);
    for i in 0..4 {
        assert!(s.pcb.nets.iter().any(|n| n.name == format!("D{i}")))
    }
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
}
