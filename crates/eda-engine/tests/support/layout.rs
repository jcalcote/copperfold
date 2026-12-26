use eda_engine::{
    library::packages::{self, Family},
    placement,
};
use eda_model::{
    placement::Room,
    stack::{native_um as u, preset},
    *,
};
pub fn dual() -> ProjectState {
    let (mut s, _) = eda_engine::kicad_project::convert_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/kicad_rules/Dual.kicad_pro"),
    )
    .unwrap();
    s.pcb.board.primitives.clear();
    s.pcb.board.pours.polygons.clear();
    s.pcb.board.fixed_copper.clear();
    s.pcb.board.drops = Default::default();
    s.pcb.vias.clear();
    s.pcb.tracks.retain(|t| t.vertices[0].x < u(15000));
    s.pcb.components.sort_by_key(|c| c.position.x);
    for (c, name) in s.pcb.components.iter().zip(["A", "B"]) {
        let members = vec![c.id];
        s.pcb.board.placement.rooms.push(Room {
            locked: false,
            members_locked: false,
            placement_only: false,
            name: name.into(),
            outline: placement::enclose(&s, &members, 2000),
            members,
            max_height_um: 0,
            exclude_others: true,
        });
    }
    s
}
pub fn field(family: Family) -> ProjectState {
    let mut s = eda_engine::fixture::empty_project("Escape");
    let part = packages::generate(&family.preset()).unwrap();
    let f = part.footprint;
    let b = &mut s.pcb;
    b.board.stack = preset(4);
    b.board.copper_layers = 4;
    b.board.outline = vec![
        Point::default(),
        Point::new(u(50000), 0),
        Point::new(u(50000), u(50000)),
        Point::new(0, u(50000)),
    ];
    let id = Id::new_v4();
    b.components.push(BoardComponent {
        placement: None,
        standalone: None,
        hardware: None,
        kicad_id: None,
        fab_references: None,
        connections: Default::default(),
        condensed: false,
        swap_enabled: None,
        pending_gate_swap: None,
        id,
        legend: None,
        source_component_id: Id::new_v4(),
        footprint_id: f.id,
        position: Point::new(u(25000), u(25000)),
        rotation: 0.into(),
        bottom: false,
        designator: "U1".into(),
    });
    for p in &f.pads {
        let pid = Id::new_v4();
        let n = Id::new_v4();
        b.nets.push(Net {
            preserve_loops: false,
            color: None,
            id: n,
            name: format!("N{}", p.number),
            member_pad_ids: vec![pid],
        });
        b.pads.push(PcbPad {
            source_nc: false,
            source_tenting: None,
            faces: None,
            assembly_accessible: false,
            testpoints: [false; 4],
            mask_expansion: None,
            paste_expansion: None,
            id: pid,
            component_id: id,
            footprint_pad_id: p.id,
            number: p.number.clone(),
            net_id: Some(n),
        });
    }
    // Terminate six BGA signals at a row of through contacts on a 1.27 mm pitch.
    if family == Family::Bga {
        let mut spec = Family::Pga.preset();
        spec.rows = 1;
        spec.columns = 6;
        spec.pitch_um = 1270;
        spec.drill_um = 400;
        spec.width_um = 850;
        spec.length_um = 850;
        let receiver = packages::generate(&spec).unwrap();
        let mut connector = b.components[0].clone();
        connector.id = Id::new_v4();
        connector.source_component_id = Id::new_v4();
        connector.designator = "J1".into();
        connector.footprint_id = receiver.footprint.id;
        connector.position = Point::new(u(25000) + u(635), u(25000) + u(1270) + u(5000));
        for (i, d) in receiver.footprint.pads.iter().enumerate() {
            let mut p = b.pads[12 + i].clone();
            p.id = Id::new_v4();
            p.component_id = connector.id;
            p.footprint_pad_id = d.id;
            p.number = d.number.clone();
            b.nets[12 + i].member_pad_ids.push(p.id);
            b.pads.push(p);
        }
        b.components.push(connector);
        s.footprints.footprints.push(receiver.footprint);
        s.symbols.symbols.push(receiver.symbol);
    }
    s.footprints.footprints.push(f);
    s.symbols.symbols.push(part.symbol);
    s
}
