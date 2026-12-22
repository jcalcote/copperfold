//! Synthetic PCB-only coupons for interactive and independent CAM checks.
//! Run with one new destination directory. These do not drive schematic ECO.
#[path = "../tests/support/layout.rs"]
mod layout;
use eda_engine::{
    Engine, export,
    library::packages::Family,
    placement::{Action, preview},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::Layer;
fn main() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new folder"));
    std::fs::create_dir(&root)?;
    for (name, s) in [
        ("dual", layout::dual()),
        ("bga", layout::field(Family::Bga)),
        ("pga", layout::field(Family::Pga)),
        ("qfn", layout::field(Family::Qfn)),
    ] {
        let dir = root.join(name);
        std::fs::create_dir(&dir)?;
        let path = dir.join("sample.edaproj");
        save_all(&path, &s)?;
        let s = load_project(&path)?;
        let action = match name {
            "dual" => Action::Replicate {
                source: "A".into(),
                target: "B".into(),
                routing: true,
            },
            "bga" => Action::Fanout {
                exact_span: false,
                pads: s
                    .pcb
                    .pads
                    .iter()
                    .filter(|p| p.number.starts_with('C'))
                    .map(|p| p.id)
                    .collect(),
                dx_um: 635,
                dy_um: 635,
                layer: Layer::Inner(1),
                run_um: 5000,
                horizontal: false,
            },
            "pga" => {
                let mut plan = s.pcb.board.placement.clone();
                plan.inner.insert(
                    s.pcb.pads[0].id,
                    vec![(Layer::Inner(1), 1900), (Layer::Inner(2), 0)],
                );
                Action::Configure { plan }
            }
            _ => Action::Thermal {
                pad: s.pcb.pads.last().unwrap().id,
                rows: 2,
                columns: 2,
                pitch_um: 1200,
            },
        };
        let mut next = preview(&s, &action)?;
        next.output_job.gerber_layers = vec![
            "top_copper".into(),
            "bottom_copper".into(),
            "top_paste".into(),
            "inner_1_copper".into(),
            "inner_2_copper".into(),
        ];
        let dest = dir.join("completed");
        std::fs::create_dir(&dest)?;
        let file = dest.join("sample.edaproj");
        save_all(&file, &next)?;
        let engine = Engine::new(load_project(&file)?);
        export::generate(engine.snapshot(), engine.revision(), &dir.join("cam"))?;
    }
    Ok(())
}
