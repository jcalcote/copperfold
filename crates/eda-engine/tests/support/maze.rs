//! Existing four-layer coupon with an alternating slalom or a top-layer barrier.
#[allow(dead_code)]
#[path = "signals.rs"]
pub mod signals;
use eda_model::{
    pcb::{CopperKind, FixedCopper},
    stack::native_um as u,
    *,
};
pub fn wall(s: &mut ProjectState, l: Layer, x: u32, y0: u32, y1: u32) {
    s.pcb.board.fixed_copper.push(FixedCopper {
        id: Id::new_v4(),
        kind: CopperKind::Fill,
        net_id: None,
        layer: l,
        locked: true,
        vertices: FixedCopper::rectangle(Point::new(u(x), u(y0)), Point::new(u(x + 1000), u(y1))),
    });
}
pub fn build(n: u8, barrier: bool) -> ProjectState {
    let mut s = signals::build(n, false);
    if barrier {
        wall(&mut s, Layer::TopCopper, 24500, 350, 29650);
    } else {
        for (x, y, z) in [
            (14000, 350, 17750),
            (24500, 12250, 29650),
            (35000, 350, 17750),
        ] {
            wall(&mut s, Layer::TopCopper, x, y, z);
        }
    }
    s
}

pub fn via_board() -> ProjectState {
    let mut s = build(2, true);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.layer_mask = 1;
            p.drill = 0;
        }
    }
    s
}
