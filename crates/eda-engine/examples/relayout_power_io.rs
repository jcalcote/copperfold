//! Updates a copy of the native Power IO fixture to the reviewed schematic layout.
use eda_engine::{checks, connectivity, fixture};
use eda_format::project_io::{load_project, save_all};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("expected native project path")?;
    let path = Path::new(&path);
    let mut state = load_project(path)?;
    if state.schematic.components.len() != 17 {
        return Err("expected the Power IO fixture".into());
    }
    fixture::layout_power_io_schematic(&mut state);
    state.schematic.revision += 1;
    state.symbols.revision += 1;
    if !checks::erc(&state).is_empty() {
        return Err(format!("layout ERC: {:?}", checks::erc(&state)).into());
    }
    let mut nets: Vec<_> = connectivity::compile(&state)
        .into_iter()
        .filter(|net| !net.names.is_empty())
        .map(|net| (net.names[0].clone(), net.pins.len()))
        .collect();
    nets.sort();
    if nets
        != [
            ("+5V".into(), 8),
            ("GND".into(), 11),
            ("IO_IN".into(), 3),
            ("IO_OUT".into(), 3),
            ("LED_A".into(), 2),
            ("VIN12".into(), 2),
            ("VIN_FUSED".into(), 5),
        ]
    {
        return Err(format!("unexpected nets: {nets:?}").into());
    }
    if state.schematic.wires.iter().any(|wire| {
        wire.vertices
            .windows(2)
            .any(|pair| pair[0].x != pair[1].x && pair[0].y != pair[1].y)
    }) {
        return Err("nonorthogonal schematic wire".into());
    }
    save_all(path, &state)?;
    println!(
        "updated {}: {} wires, {} junctions, seven clean nets",
        path.display(),
        state.schematic.wires.len(),
        state.schematic.junctions.len()
    );
    Ok(())
}
