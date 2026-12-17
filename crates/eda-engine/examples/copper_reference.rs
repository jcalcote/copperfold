//! Four-layer power and differential coupon with before, after and CAM output.
#[path = "../tests/support/copper.rs"]
mod fixture;
use eda_engine::{Engine, export};
use eda_format::project_io::{load_project, save_all};
use fixture::*;
fn main() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new directory"));
    std::fs::create_dir(&root)?;
    let s = board();
    let file = root.join("sample.edaproj");
    save_all(&file, &s)?;
    let mut e = Engine::new(load_project(&file)?);
    apply(&mut e, stitch(&s));
    apply(&mut e, shield(&s));
    for r in eda_engine::pours::report(e.snapshot())
        .into_iter()
        .rev()
        .filter(|r| !r.pad_connected)
    {
        apply(
            &mut e,
            eda_engine::pours::Action::RemoveIsland {
                polygon: r.polygon,
                index: r.index,
            },
        );
    }
    let folder = root.join("completed");
    std::fs::create_dir(&folder)?;
    let file = folder.join("sample.edaproj");
    save_all(&file, e.snapshot())?;
    let e = Engine::new(load_project(&file)?);
    export::generate(e.snapshot(), e.revision(), &root.join("cam"))?;
    Ok(())
}
