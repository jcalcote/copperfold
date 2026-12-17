//! Generate a repeatable routing stress board or measure an imported copy.
#[path = "../tests/support/maze.rs"]
mod maze;
use eda_engine::{checks, planning::*};
use eda_model::Layer;
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = std::path::PathBuf::from(args.next().expect("destination or disposable .edaproj"));
    let external = path.is_file();
    let mode = args.next();
    let s = if external {
        eda_format::project_io::load_project(&path)?
    } else {
        let s = if mode.as_deref() == Some(std::ffi::OsStr::new("--via")) {
            maze::via_board()
        } else {
            maze::build(6, false)
        };
        std::fs::create_dir(&path)?;
        eda_format::project_io::save_all(&path.join("sample.edaproj"), &s)?;
        s
    };
    if mode.as_deref() == Some(std::ffi::OsStr::new("--via")) {
        return Ok(());
    }
    let now = std::time::Instant::now();
    let connections = ratsnest(&s);
    println!(
        "nets {} open {} tracks {} vias {} baseline findings {} in {:?}",
        s.pcb.nets.len(),
        connections.len(),
        s.pcb.tracks.len(),
        s.pcb.vias.len(),
        checks::drc(&s).len(),
        now.elapsed()
    );
    if !external {
        let now = std::time::Instant::now();
        let req = guided::Request {
            connections,
            layers: vec![Layer::TopCopper],
            guide: vec![],
            width_um: 0,
        };
        println!(
            "Guided baseline {:?} in {:?}",
            guided::review(&s, &req, |_| true).map(|r| r.completed),
            now.elapsed()
        );
    }
    let mut req = batch::Request::default();
    let global = mode.as_ref().is_some_and(|arg| arg == "--global");
    let whole = mode.is_some_and(|arg| arg == "--board") || external && global;
    if external && !whole {
        let mut nets: Vec<_> = s
            .pcb
            .nets
            .iter()
            .filter(|n| n.member_pad_ids.len() == 2 && Graph::build(&s, n).connections.len() == 1)
            .map(|n| n.id)
            .collect();
        nets.sort();
        nets.truncate(4);
        anyhow::ensure!(!nets.is_empty(), "No two-pad open nets");
        req.scope.nets = nets;
        req.passes = 1;
    } else if !external {
        req.layers = vec![Layer::TopCopper]
    }
    let start = std::time::Instant::now();
    if whole {
        req.passes = 1;
        req.max_nodes = 8000;
    }
    if global {
        req.strategy = batch::Strategy::GloballyOptimizedMain;
        req.passes = args
            .next()
            .map_or(3, |v| v.to_str().unwrap().parse().unwrap());
    }
    if let Some(nodes) = args.next() {
        req.max_nodes = nodes.to_str().unwrap().parse()?;
    }
    let r = batch::review(
        &s,
        &req,
        || start.elapsed().as_secs() < 600,
        |update| {
            if whole && update.done % 25 == 0 {
                println!(
                    "processed {} of {} joined {}",
                    update.done, update.total, update.completed
                )
            }
        },
    )
    .map_err(anyhow::Error::msg)?;
    println!(
        "Batch {}/{} in {} ms, {} passes, {} tracks, {:.3} mm, {} bends, {} vias",
        r.completed,
        r.requested,
        r.elapsed_ms,
        r.passes,
        r.tracks.len(),
        r.length_mm,
        r.bends,
        r.vias.len()
    );
    if let Some(stats) = r.optimization {
        println!("{stats:?} stopped {}", r.stopped);
    }
    let mut reasons = std::collections::BTreeMap::new();
    for item in &r.remaining {
        let key = item
            .reason
            .as_deref()
            .unwrap_or_default()
            .split('·')
            .next()
            .unwrap();
        *reasons.entry(key).or_insert(0) += 1;
    }
    println!("Remaining {reasons:?}");
    if !external {
        for item in r.remaining {
            println!("{:?}", item.reason)
        }
    }
    if !r.proposals.is_empty() {
        let mut engine = eda_engine::Engine::new(s.clone());
        let replay = std::time::Instant::now();
        engine.execute(
            engine.revision(),
            eda_engine::Command::ApplyRouteBatch {
                proposals: r.proposals,
            },
        )?;
        println!("Replay took {:?}", replay.elapsed());
        let next = engine.snapshot();
        assert!(
            next.pcb.tracks.starts_with(&s.pcb.tracks) && next.pcb.vias.starts_with(&s.pcb.vias)
        );
        assert_eq!(next.pcb.board.fixed_copper, s.pcb.board.fixed_copper);
        println!(
            "After replay {} opens, {} findings. All pre-routes unchanged.",
            ratsnest(next).len(),
            checks::drc(next).len()
        );
    }
    Ok(())
}
