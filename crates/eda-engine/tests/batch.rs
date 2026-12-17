#[path = "support/maze.rs"]
mod maze;
use eda_engine::{
    Command, Engine, checks,
    planning::{batch::*, ratsnest},
};
use eda_model::{Layer, Point, stack::native_um as u};
fn top() -> Request {
    Request {
        layers: vec![Layer::TopCopper],
        ..Default::default()
    }
}
#[test]
fn alternating_barriers() {
    let s = maze::build(2, false);
    let r = review(&s, &top(), || true, |_| {}).unwrap();
    assert_eq!(r.completed, 2, "{:?}", r.remaining);
    assert!(r.bends >= 6 && r.vias.is_empty());
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let cmd = Command::ApplyRouteBatch {
        proposals: r.proposals,
    };
    e.execute(rev, cmd.clone()).unwrap();
    assert!(e.execute(rev, cmd).is_err());
    assert!(checks::drc(e.snapshot()).is_empty());
    assert_eq!(
        s.pcb.board.fixed_copper,
        e.snapshot().pcb.board.fixed_copper
    );
    assert!(ratsnest(e.snapshot()).is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Maze.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    assert_eq!(
        eda_format::project_io::load_project(&file).unwrap().pcb,
        e.snapshot().pcb
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(ratsnest(e.snapshot()), ratsnest(&s));
}
#[test]
fn layer_changes_and_via_budget() {
    let s = maze::via_board();
    let mut req = Request {
        layers: vec![Layer::TopCopper, Layer::BottomCopper],
        passes: 1,
        max_vias: 1,
        max_nodes: 5000,
        ..Default::default()
    };
    req.scope.nets = vec![s.pcb.nets[0].id];
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 0);
    req.max_vias = 2;
    req.max_nodes = 40000;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.completed, 1, "{:?}", r.remaining);
    assert_eq!(r.vias.len(), 2);
    assert!(r.vias.iter().all(|v| v.layer_mask == 3));
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::ApplyRouteBatch {
            proposals: r.proposals,
        },
    )
    .unwrap();
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .all(|f| f.rule_id == "DRC_UNROUTED")
    );
}
#[test]
fn partial_scope_retry_and_stop() {
    let mut s = maze::build(4, false);
    s.pcb.board.fixed_copper.clear();
    let n = s.pcb.nets[0].id;
    s.pcb
        .board
        .routing
        .planning
        .nets
        .entry(n)
        .or_default()
        .protect = true;
    let mut req = top();
    req.strategy = Strategy::Orthogonal;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!((r.requested, r.completed), (4, 3));
    assert_eq!(r.remaining[0].reason.as_deref(), Some("Protected"));
    let (net, a, b) = ratsnest(&s)
        .into_iter()
        .find(|(id, _, _)| *id != n)
        .unwrap();
    req.scope.area = vec![
        Point::new(u(1000), a.y - u(500)),
        Point::new(u(49000), a.y - u(500)),
        Point::new(u(49000), b.y + u(500)),
        Point::new(u(1000), b.y + u(500)),
    ];
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!((r.requested, r.completed), (1, 1));
    assert_eq!(r.tracks[0].net_id, net);
    req.scope.area.clear();
    req.max_nodes = 1;
    let r = review(&s, &req, || true, |_| {}).unwrap();
    assert_eq!(r.passes, 2);
    assert!(r.tracks.is_empty());
}

#[test]
fn priority_stop_and_zero_import_minimum() {
    let mut s = maze::build(4, false);
    s.pcb.board.fixed_copper.clear();
    let id = s.pcb.nets.last().unwrap().id;
    s.pcb
        .board
        .routing
        .planning
        .nets
        .entry(id)
        .or_default()
        .priority = 95;
    let stop = std::cell::Cell::new(false);
    let r = review(&s, &top(), || !stop.get(), |p| stop.set(p.done >= 1)).unwrap();
    assert!(r.stopped);
    assert_eq!((r.completed, r.remaining.len()), (1, 3));
    assert_eq!(r.proposals[0].net_id, id);
    assert!(s.pcb.tracks.is_empty());
    let rules = eda_model::RuleSettings {
        default_track_width: 0,
        maximum_track_width: Some(u(150)),
        ..Default::default()
    };
    assert_eq!(eda_engine::planning::route_width(&rules), u(150));
}
#[test]
fn retry_passes_improve_the_slalom() {
    let s = maze::build(6, false);
    let once = review(&s, &Request { passes: 1, ..top() }, || true, |_| {}).unwrap();
    let r = review(&s, &top(), || true, |_| {}).unwrap();
    assert_eq!(r.completed, 6, "{:?}", r.remaining);
    assert!(r.completed >= once.completed);
    assert_eq!(r.tracks.len(), 6);
    assert!(r.vias.is_empty());
    let mut bad = r.proposals;
    bad.last_mut()
        .unwrap()
        .replace
        .push(s.pcb.board.fixed_copper[0].id);
    let mut engine = Engine::new(s.clone());
    let rev = engine.revision();
    assert!(
        engine
            .execute(rev, Command::ApplyRouteBatch { proposals: bad })
            .is_err()
    );
    assert_eq!(rev, engine.revision());
    assert_eq!(engine.snapshot().pcb, s.pcb);
}
