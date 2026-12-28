//! Four ordinary member nets on one sheet or across a sheet boundary.
//! No global labels or PCB-based connectivity.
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
                x: "150".into(),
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
        off_sheet: false,
        hidden_reference: false,
        length: None,
        id: Id::new_v4(),
        position: point(125000, 78000),
        name: "D[0..3]".into(),
        io: Default::default(),
        facing: Default::default(),
    };
    let mut receiver = terminal();
    receiver.position.x = u(150000);
    sch.sheets[0].symbols[0].entries.push(receiver);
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
            style: Default::default(),
            id: Id::new_v4(),
            sheet_id: page.id,
            name: "D[0..3]".into(),
            position: point(125000, 81000),
            color: None,
            power: None,
            global: false,
        });
    }
    sch.sheets[0].buses[0]
        .vertices
        .insert(0, point(150000, 78000));
    add_members(&mut s, child);
    s
}

pub fn local() -> ProjectState {
    let mut s = signals::build(4, false);
    let page = &mut s.schematic.sheets[0];
    let sheet = page.id;
    let start = Point::new(u(125000), s.schematic.wires[0].vertices[1].y + 1_000_000);
    let bend = Point::new(start.x, u(101000));
    page.buses.push(Bus {
        id: Id::new_v4(),
        sheet_id: sheet,
        entry: false,
        vertices: vec![
            start,
            bend,
            Point::new(bend.x + 1_000_000, bend.y + 1_000_000),
            Point::new(u(143000), bend.y + 1_000_000),
        ],
        width_um: 500,
        color: None,
    });
    s.schematic.labels.push(NetLabel {
        style: Default::default(),
        id: Id::new_v4(),
        sheet_id: sheet,
        name: "D[0..3]".into(),
        position: Point::new(u(130000), bend.y + 1_000_000),
        color: None,
        power: None,
        global: false,
    });
    add_members(&mut s, sheet);
    s
}

fn add_members(s: &mut ProjectState, child: Id) {
    let sch = &mut s.schematic;
    let parent = sch.sheets[0].id;
    for i in 0..4 {
        let w = sch.wires[i].clone();
        let end = w.vertices[1];
        let mut l = sch.labels[i].clone();
        l.sheet_id = child;
        l.id = Id::new_v4();
        l.position = Point::new(u(140000), end.y);
        sch.labels.push(l);
        sch.wires[i].vertices[1] = Point::new(u(125000) - 1_000_000, end.y);
        let mut right = Point::new(u(125000), end.y);
        if parent == child {
            right.x += 1_000_000;
            sch.sheets[0].buses.push(Bus {
                id: Id::new_v4(),
                sheet_id: parent,
                entry: true,
                vertices: vec![Point::new(u(125000), end.y + 1_000_000), right],
                width_um: 200,
                color: None,
            });
        }
        sch.wires.push(Wire {
            width_um: None,
            id: Id::new_v4(),
            sheet_id: child,
            vertices: vec![right, end],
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
}
