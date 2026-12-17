//! Unrouted four-layer coupon for desktop and MCP routing preflight.
#[allow(dead_code)]
#[path = "../tests/support/signals.rs"]
mod fixture;
fn main() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new directory"));
    std::fs::create_dir(&root)?;
    eda_format::project_io::save_all(&root.join("sample.edaproj"), &fixture::build(4, false))?;
    Ok(())
}
