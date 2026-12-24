//! Generate the eight-channel schematic editing fixture into a new directory.
#[path = "../tests/support/controller.rs"]
mod controller;
fn main() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new directory"));
    let mut state = controller::build();
    // The demo starts from a historical Power IO hierarchy. Give the new
    // example its own filenames without changing the source fixture.
    for doc in &mut state.manifest.documents {
        let suffix = eda_format::native::suffix(&doc.path).expect("native example document");
        doc.path = format!("{}.{}", suffix.stem(&doc.path), suffix.primary());
    }
    std::fs::create_dir(&dir)?;
    eda_format::project_io::save_all(&dir.join("controller.cfproj"), &state)?;
    Ok(())
}
