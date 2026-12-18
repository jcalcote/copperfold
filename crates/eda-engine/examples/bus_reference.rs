//! Write a disposable bus project for desktop acceptance.
#[path = "../tests/support/bus.rs"]
mod fixture;
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new folder"));
    let project = match std::env::args_os().nth(2) {
        None => fixture::local(),
        Some(arg) if arg == "--hierarchical" => fixture::build(),
        _ => anyhow::bail!("Expected a new directory and optional --hierarchical"),
    };
    std::fs::create_dir(&dir)?;
    eda_format::project_io::save_all(&dir.join("bus.edaproj"), &project)?;
    Ok(())
}
