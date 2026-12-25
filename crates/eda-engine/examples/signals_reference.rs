//! Paired and multi-lane reference boards, before and after interactive-style routing.
#[path = "../tests/support/signals.rs"]
mod fixture;
use eda_engine::{
    Engine, export,
    signals::{Action, pair_lanes},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::Layer;
fn main() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new folder"));
    std::fs::create_dir(&root)?;
    let mut crossed = fixture::build(4, false);
    crossed.pcb.components[0].rotation = 180.into();
    save_all(&root.join("crossed.cfproj"), &crossed)?;
    for (case, n) in [("usb", 2), ("quad", 4), ("bus", 8)] {
        let dir = root.join(case);
        std::fs::create_dir(&dir)?;
        let path = dir.join("sample.cfproj");
        let mut s = fixture::build(n, n != 8);
        s.output_job.gerber_layers = [
            "top_copper",
            "inner_1_copper",
            "inner_2_copper",
            "bottom_copper",
        ]
        .map(String::from)
        .to_vec();
        save_all(&path, &s)?;
        let mut engine = Engine::new(load_project(&path)?);
        for i in 0..if n == 4 { 2 } else { 1 } {
            let mut bundle = fixture::bundle(&s);
            if n == 4 {
                let pair = &s.pcb.board.signals.pairs[i];
                bundle.pair = Some(pair.name.clone());
                bundle.lanes = pair_lanes(&s, pair, None).unwrap();
                bundle.exit = Some(Layer::Inner(1));
            } else {
                bundle.offset_um = 1500
            }
            fixture::run(&mut engine, Action::Route { bundle });
        }
        let dir2 = dir.join("completed");
        std::fs::create_dir(&dir2)?;
        let path = dir2.join("sample.cfproj");
        save_all(&path, engine.snapshot())?;
        let engine = Engine::new(load_project(&path)?);
        export::generate(engine.snapshot(), engine.revision(), &dir.join("cam"))?;
    }
    Ok(())
}
