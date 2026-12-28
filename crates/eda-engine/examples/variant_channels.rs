//! Create an isolated, synchronized repeated-assembly project.
#[path = "../tests/support/variant_channels.rs"]
mod variant_channels;
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new directory"));
    std::fs::create_dir(&dir)?;
    let path = dir.join("Dual.cfproj");
    let s = variant_channels::build();
    eda_format::project_io::save_all(&path, &s)?;
    let reopened = eda_format::project_io::load_project(&path)?;
    variant_channels::verify(&reopened);
    Ok(())
}
