//! Four ordinary member nets across a parent and child, with a separate
//! labeled trunk on each page. No global labels or PCB-based connectivity.
#[allow(dead_code)]
#[path = "signals.rs"]
mod signals;
use eda_engine::{Command, Coordinate, Engine};
use eda_model::{
    schematic::{Bus, SheetTerminal},
    stack::native_um as u,
    *,
};
pub fn build() -> ProjectState {
    let mut e = Engine::new(signals::build(4, false));
    let parent = e.snapshot().schematic.sheets[0].id;
    e.execute(
        e.revision(),
        Command::AddChildSheet {
            parent,
            name: "Receiver".into(),
            position: Coordinate {
                x: "125".into(),
                y: "76".into(),
                unit: Unit::Millimeter,
            },
        },
    )
    .unwrap();
    let mut s = e.snapshot().clone();
    let sch = &mut s.schematic;
    let child = sch.sheets[1].id;
    sch.components[1].sheet_id = child;
    let point = |x, y| Point::new(u(x), u(y));
    let terminal = || SheetTerminal {
        id: Id::new_v4(),
        position: point(125000, 78000),
        name: "D[0..3]".into(),
        io: Default::default(),
        facing: Default::default(),
    };
    sch.sheets[0].symbols[0].entries.push(terminal());
    sch.sheets[1].ports.push(terminal());
    for page in &mut sch.sheets {
        page.buses.push(Bus {
            id: Id::new_v4(),
            sheet_id: page.id,
            entry: false,
            vertices: vec![point(125000, 78000), point(125000, 98000)],
            width_um: 500,
            color: None,
        });
        sch.labels.push(NetLabel {
            id: Id::new_v4(),
            sheet_id: page.id,
            name: "D[0..3]".into(),
            position: point(125000, 81000),
            color: None,
            power: None,
            global: false,
        });
    }
    for i in 0..4 {
        let w = sch.wires[i].clone();
        let end = w.vertices[1];
        let mut l = sch.labels[i].clone();
        l.sheet_id = child;
        l.id = Id::new_v4();
        l.position = Point::new(u(140000), end.y);
        sch.labels.push(l);
        sch.wires[i].vertices[1] = Point::new(u(125000) - 1_000_000, end.y);
        sch.wires.push(Wire {
            id: Id::new_v4(),
            sheet_id: child,
            vertices: vec![Point::new(u(125000), end.y), end],
            color: None,
        });
        sch.sheets[0].buses.push(Bus {
            id: Id::new_v4(),
            sheet_id: parent,
            entry: true,
            vertices: vec![
                Point::new(u(125000), end.y + 1_000_000),
                sch.wires[i].vertices[1],
            ],
            width_um: 200,
            color: None,
        });
    }
    s
}
