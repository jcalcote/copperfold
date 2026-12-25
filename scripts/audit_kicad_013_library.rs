//! Exercise the Wizard's independent library converter without a desktop.
use eda_engine::kicad_project::convert_selection;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let files: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (state, report) = convert_selection(None, false, &files)?;
    println!(
        "{:#?}\n{:#?}\n{:#?}",
        report.notices, state.symbols, state.footprints
    );
    Ok(())
}
