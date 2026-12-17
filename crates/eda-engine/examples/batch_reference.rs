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
    if mode.as_deref() == Some(std::ffi::OsStr::new("--probe")) {
        let data = std::fs::read_to_string(args.next().expect("diagnostic report"))?;
        let field = |prefix: &str| {
            data.lines()
                .find_map(|l| l.strip_prefix(prefix))
                .expect("missing diagnostic data")
        };
        let remaining: Vec<batch::Item> = serde_json::from_str(field("Remaining connections "))?;
        let mut engine = eda_engine::Engine::new(s.clone());
        engine.execute(
            engine.revision(),
            eda_engine::Command::ApplyRouteBatch {
                proposals: serde_json::from_str(field("Proposals "))?,
            },
        )?;
        for mut item in remaining {
            for term in [item.start, item.end] {
                if let Some(pad) = s.pcb.pads.iter().find(|p| p.id == term.id)
                    && let Some(c) = s.pcb.components.iter().find(|c| c.id == pad.component_id)
                {
                    item.nearby.push(format!("{}.{}", c.designator, pad.number));
                }
            }
            let mut outcomes = vec![];
            for (state, grid_um, max_nodes) in [
                (engine.snapshot(), 500, 25000),
                (engine.snapshot(), 250, 50000),
                (&s, 500, 25000),
            ] {
                let req = batch::Request {
                    grid_um,
                    max_nodes,
                    ..Default::default()
                };
                outcomes.push(
                    batch::probe(state, &item, &req)
                        .err()
                        .unwrap_or_else(|| "joined".into()),
                );
            }
            println!("{}", serde_json::to_string(&(item, outcomes))?);
        }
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
    if let Some(grid) = args.next() {
        req.grid_um = grid.to_str().unwrap().parse()?;
    }
    req.reverse_order = args.next().is_some_and(|v| v == "reverse");
    if let Some(file) = args.next() {
        req.retries = serde_json::from_slice(&std::fs::read(file)?)?;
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
    if external && std::env::var_os("COPPERFOLD_ROUTE_DIAGNOSTICS").is_some() {
        println!(
            "Remaining connections {}",
            serde_json::to_string(&r.remaining)?
        );
        println!("Proposals {}", serde_json::to_string(&r.proposals)?);
    }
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
