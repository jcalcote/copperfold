#[path = "signals.rs"]
mod signals;
use eda_engine::{Command, Engine, pours::Action};
use eda_model::{
    pcb::{Connect, Polygon, Relief, Zone},
    stack::native_um as u,
    *,
};
pub fn rect(x: i32, y: i32, x1: i32, y1: i32) -> Vec<Point> {
    [(x, y), (x1, y), (x1, y1), (x, y1)]
        .map(|(a, b)| Point::new(u(a as u32 * 1000), u(b as u32 * 1000)))
        .to_vec()
}
pub fn net(s: &ProjectState, name: &str) -> Id {
    s.pcb.nets.iter().find(|n| n.name == name).unwrap().id
}
pub fn board() -> ProjectState {
    let mut s = signals::build(5, false);
    for (i, name) in ["DATA_P", "DATA_N", "+5V", "+3V3", "GND"]
        .iter()
        .enumerate()
    {
        s.schematic.labels[i].name = name.to_string();
        s.pcb
            .nets
            .iter_mut()
            .find(|n| n.name == format!("D{i}"))
            .unwrap()
            .name = name.to_string();
    }
    let gnd = net(&s, "GND");
    s.pcb.board.stack[1].plane = Some(gnd);
    s.pcb.board.stack[2].plane = Some(net(&s, "+5V"));
    let mut split = Polygon::new(
        Layer::Inner(2),
        Zone::Pour(net(&s, "+3V3")),
        rect(0, 0, 50, 14),
    );
    split.name = "3V3 split".into();
    split.remove_dead = false;
    split.priority = 3;
    let mut ground = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(gnd),
        s.pcb.board.outline.clone(),
    );
    ground.name = "Return".into();
    ground.remove_dead = false;
    ground.relief.insert(
        s.pcb.components[0].id,
        Relief {
            style: Connect::Thermal,
            angle: 45,
            spokes: 2,
            width: u(250),
            gap: u(250),
        },
    );
    s.pcb.board.pours.polygons = vec![ground, split];
    s.pcb.board.signals.pairs = eda_engine::signals::discover(&s.pcb, "_P", "_N");
    s.output_job.gerber_layers = [
        "top_copper",
        "inner_1_copper",
        "inner_2_copper",
        "bottom_copper",
    ]
    .map(String::from)
    .to_vec();
    let b = signals::bundle(&s);
    let mut e = Engine::new(s);
    signals::run(&mut e, eda_engine::signals::Action::Route { bundle: b });
    e.snapshot().clone()
}
pub fn stitch(s: &ProjectState) -> Action {
    Action::Stitch {
        area: vec![],
        polygon: s.pcb.board.pours.polygons[0].id,
        island: None,
        pitch_um: 6000,
        stagger: true,
    }
}
pub fn shield(s: &ProjectState) -> Action {
    Action::Shield {
        signal: net(s, "DATA_P"),
        net: net(s, "GND"),
        offset_um: 1200,
        pitch_um: 3500,
        paired: true,
    }
}
pub fn apply(e: &mut Engine, spec: Action) {
    e.execute(e.revision(), Command::CopperTools { spec })
        .unwrap();
}
