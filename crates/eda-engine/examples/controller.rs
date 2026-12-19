//! Generate the eight-channel schematic editing fixture into a new directory.
#[path = "../tests/support/controller.rs"]
mod controller;
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new directory"));
    let state = controller::build();
    std::fs::create_dir(&dir)?;
    eda_format::project_io::save_all(&dir.join("controller.edaproj"), &state)?;
    Ok(())
}
