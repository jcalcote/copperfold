//! Four-layer header routing exercise for the desktop.
#[allow(dead_code)]
#[path = "../tests/support/signals.rs"]
mod signals;
use eda_engine::library::packages::Family;
use eda_model::{Point, stack::native_um as u};
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new folder"));
    let mut spec = Family::Pga.preset();
    spec.columns = 2;
    spec.rows = 8;
    spec.pitch_um = 2500;
    spec.width_um = 1100;
    spec.length_um = 1100;
    spec.drill_um = 500;
    let mut s = signals::grid(spec, false);
    // A third connector taps the same sixteen named signals without changing
    // the original J1-to-J2 wires. Anchor each copied label on its actual pin.
    let mut tap = s.schematic.components[0].clone();
    let template = tap.id;
    tap.id = eda_model::Id::new_v4();
    tap.designator = "J3".into();
    tap.position.y += u(100000);
    let pins = &s
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.id == tap.symbol_id)
        .unwrap()
        .pins;
    assert_eq!(s.schematic.labels.len(), pins.len());
    for (mut copy, pin) in s.schematic.labels.clone().into_iter().zip(pins) {
        copy.id = eda_model::Id::new_v4();
        copy.position = eda_engine::connectivity::pin_position(&tap, pin.position);
        s.schematic.labels.push(copy);
    }
    for mut binding in s.schematic.bindings.clone() {
        if binding.component_id == template {
            binding.id = eda_model::Id::new_v4();
            binding.component_id = tap.id;
            s.schematic.bindings.push(binding);
        }
    }
    s.schematic.components.push(tap);
    let mut engine = eda_engine::Engine::new(s);
    signals::update(&mut engine);
    let mut s = engine.snapshot().clone();
    for c in &mut s.pcb.components {
        c.position = match c.designator.as_str() {
            "J1" => Point::new(u(5000), u(11500)),
            "J2" => Point::new(u(45000), u(11500)),
            _ => Point::new(u(25000), u(18500)),
        };
    }
    anyhow::ensure!(
        s.pcb.nets.len() == 16 && s.pcb.nets.iter().all(|n| n.member_pad_ids.len() == 3),
        "Expected 16 three-pad nets"
    );
    std::fs::create_dir(&dir)?;
    eda_format::project_io::save_all(&dir.join("routing.edaproj"), &s)?;
    Ok(())
}
