//! Write a disposable hierarchical bus project for desktop acceptance.
#[path = "../tests/support/bus.rs"]
mod fixture;
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new folder"));
    std::fs::create_dir(&dir)?;
    eda_format::project_io::save_all(&dir.join("bus.edaproj"), &fixture::build())?;
    Ok(())
}
