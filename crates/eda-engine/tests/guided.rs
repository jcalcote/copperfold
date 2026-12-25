#[allow(dead_code)]
#[path = "support/signals.rs"]
mod fixture;
use eda_engine::{
    Command, Engine, checks,
    planning::{guided::*, ratsnest},
};
use eda_model::{stack::native_um as u, *};

fn request(s: &ProjectState) -> Request {
    Request {
        connections: ratsnest(s),
        layers: vec![Layer::TopCopper, Layer::BottomCopper],
        seed_tracks: vec![],
        guide: vec![],
        width_um: 0,
    }
}
#[test]
fn distributed_review_commit_reopen_undo() {
    let s = fixture::build(4, false);
    let spec = request(&s);
    let r = review(&s, &spec, |_| true).unwrap();
    assert_eq!(r.tracks.len(), 4);
    assert_eq!(
        r.tracks
            .iter()
            .filter(|t| t.layer == Layer::TopCopper)
            .count(),
        2
    );
    assert_eq!(review(&s, &spec, |n| n < 2).unwrap_err(), "Cancelled");
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), Command::ApplyGuidedRoutes { spec })
        .unwrap();
    assert!(ratsnest(e.snapshot()).is_empty());
    assert!(checks::drc(e.snapshot()).is_empty());
    assert_eq!(e.snapshot().pcb.board.routing.generated.len(), 4);
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Test.edaproj");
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
    let mut original = s.pcb;
    original.revision = e.snapshot().pcb.revision;
    assert_eq!(e.snapshot().pcb, original);
}
#[test]
fn retry_guide_at_original_precision() {
    let mut s = fixture::build(2, false);
    s.pcb.components[0].position.x += 17;
    let mut spec = request(&s);
    spec.connections.truncate(1);
    let (_, a, b) = spec.connections[0];
    spec.guide = vec![
        Point::new(a.x + (b.x - a.x) / 4, a.y + u(1000)),
        Point::new(b.x - (b.x - a.x) / 4, b.y + u(1000)),
    ];
    spec.width_um = 100;
    assert!(review(&s, &spec, |_| true).is_err());
    spec.width_um = 3000;
    let r = review(&s, &spec, |_| true).unwrap();
    let v = &r.tracks[0].vertices;
    assert_eq!((v[0], *v.last().unwrap()), (a, b));
    assert!(v.iter().any(|p| p.y == a.y + u(1000)));
}
#[test]
fn both_or_neither() {
    let s = fixture::build(2, true);
    let mut spec = request(&s);
    spec.connections.truncate(1);
    let r = review(&s, &spec, |_| true).unwrap();
    assert_eq!(r.pairs, 1);
    assert_eq!(r.tracks.len(), 2);
    let mut e = Engine::new(s.clone());
    spec.guide = vec![spec.connections[0].1, spec.connections[0].2];
    spec.width_um = 300;
    assert!(
        e.execute(e.revision(), Command::ApplyGuidedRoutes { spec })
            .is_err()
    );
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn existing_escape_and_obstacle() {
    let mut s = fixture::build(2, false);
    let (net, a, b) = ratsnest(&s)[0];
    let exit = Point::new(a.x + (b.x - a.x) / 8, a.y);
    let stub = Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: net,
        locked: true,
        width: u(250),
        layer: Layer::TopCopper,
        vertices: vec![a, exit],
    };
    s.pcb.tracks.push(stub.clone());
    let other = s.pcb.nets.iter().find(|n| n.id != net).unwrap().id;
    s.pcb.vias.push(Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        id: Id::new_v4(),
        net_id: other,
        locked: true,
        position: Point::new((a.x + b.x) / 2, a.y),
        diameter: u(800),
        drill: u(400),
        layer_mask: 3,
        tented: [false; 2],
        testpoints: [false; 4],
    });
    let mut spec = request(&s);
    spec.layers.truncate(1);
    spec.connections.retain(|edge| edge.0 == net);
    let r = review(&s, &spec, |_| true).unwrap();
    assert!(r.tracks[0].vertices.contains(&exit));
    assert!(r.tracks[0].vertices.iter().any(|q| q.y != a.y));
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::ApplyGuidedRoutes { spec })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks[0], stub);
    assert_eq!(e.snapshot().pcb.vias.len(), 1);
}

#[test]
fn two_lanes_share_the_default_guide() {
    let s = fixture::build(2, false);
    let mut spec = request(&s);
    spec.layers.truncate(1);
    let y = (spec.connections[0].1.y + spec.connections[1].1.y) / 2;
    spec.guide = vec![Point::new(u(15000), y), Point::new(u(35000), y)];
    spec.width_um = 1170;
    let r = review(&s, &spec, |_| true).unwrap();
    assert_eq!(r.tracks.len(), 2);
    for t in r.tracks {
        assert!(t.vertices.windows(2).any(|w| w[0].y == w[1].y
            && w[0].x.abs_diff(w[1].x) >= u(20000) as u64
            && w[0].y.abs_diff(y) <= u(460) as u64))
    }
}
#[test]
fn failure_after_successful_lane_leaves_no_copper() {
    let mut s = fixture::build(2, false);
    let spec = request(&s);
    s.pcb
        .board
        .routing
        .planning
        .nets
        .entry(spec.connections[1].0)
        .or_default()
        .protect = true;
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(e.execute(rev, Command::ApplyGuidedRoutes { spec }).is_err());
    assert_eq!(e.revision(), rev);
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn guided_seed_width_and_reversed_corridor() {
    let mut s = fixture::build(2, false);
    let (net, a, b) = ratsnest(&s)[0];
    let id = Id::new_v4();
    let exit = Point::new(a.x + (b.x - a.x) / 8, a.y);
    s.pcb.tracks.push(Track {
        width_nm: None,
        id,
        net_id: net,
        width: u(200),
        layer: Layer::TopCopper,
        locked: false,
        vertices: vec![a, exit],
    });
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Signal width".into(),
        net: Some(net),
        width: Some([
            Some(eda_model::Microns::whole(200)),
            Some(eda_model::Microns::whole(250)),
            Some(eda_model::Microns::whole(300)),
        ]),
        ..Default::default()
    });
    let mut spec = request(&s);
    spec.connections.retain(|e| e.0 == net);
    spec.layers.truncate(1);
    let trace = |r: &Request| review(&s, r, |_| true).unwrap().tracks.remove(0);
    assert_eq!(trace(&spec).width, u(250));
    spec.seed_tracks.push(id);
    let t = trace(&spec);
    assert_eq!(t.width, u(200));
    assert!(t.vertices.contains(&exit));
    let q = |x, y| Point::new(u(x), a.y + u(y));
    spec.guide = vec![
        q(15000, 2000),
        q(20000, 2000),
        q(22000, 4000),
        q(35000, 4000),
    ];
    spec.width_um = 385;
    let forward = trace(&spec);
    spec.guide.reverse();
    assert_eq!(trace(&spec).vertices, forward.vertices);
    spec.guide[1] = q(25000, 4000);
    assert!(review(&s, &spec, |_| true).is_err());
}

#[test]
fn exclusion_boundaries() {
    let mut s = fixture::build(11, false);
    let mut net = s.pcb.nets.remove(0);
    for n in s.pcb.nets.drain(..9) {
        net.member_pad_ids.extend(n.member_pad_ids)
    }
    for p in &mut s.pcb.pads {
        if net.member_pad_ids.contains(&p.id) {
            p.net_id = Some(net.id)
        }
    }
    let id = net.id;
    s.pcb.nets.push(net);
    let mut r = request(&s);
    r.connections.retain(|c| c.0 == id);
    r.connections.truncate(1);
    assert_eq!(review(&s, &r, |_| true).unwrap().tracks.len(), 1);
    s.pcb.board.stack[1].plane = Some(id);
    assert!(review(&s, &r, |_| true).unwrap_err().contains("plane"));
    s.pcb.board.stack[1].plane = None;
    let extra = s.pcb.nets[0].member_pad_ids.pop().unwrap();
    s.pcb.nets[1].member_pad_ids.push(extra);
    s.pcb
        .pads
        .iter_mut()
        .find(|p| p.id == extra)
        .unwrap()
        .net_id = Some(id);
    r.connections = vec![ratsnest(&s).into_iter().find(|c| c.0 == id).unwrap()];
    assert!(review(&s, &r, |_| true).unwrap_err().contains("20 pads"));
}

#[test]
fn pair_must_cross_the_guide_and_cancel_discards_completed_review() {
    let s = fixture::build(2, true);
    let mut req = request(&s);
    req.connections.truncate(1);
    req.width_um = 3000;
    let at = |x, y| Point::new(u(x), u(y));
    req.guide = vec![at(47000, 15000), at(49000, 15000)];
    assert!(review(&s, &req, |_| true).is_err());
    req.guide = vec![at(12000, 15000), at(22000, 27000), at(37000, 15000)];
    assert!(review(&s, &req, |_| true).is_err());
    req.guide = vec![at(37000, 15000), at(12000, 15000)];
    let rev = Engine::new(s.clone()).revision();
    let job = eda_engine::planning::Job::guided(s, rev, req.clone());
    while !job.status.lock().unwrap().finished {
        std::thread::yield_now()
    }
    let cmd = Command::ApplyGuidedRoutes { spec: req };
    job.check_review(rev, &cmd).unwrap();
    job.cancel();
    assert!(job.check_review(rev, &cmd).is_err());
    let result = job.status.lock().unwrap();
    assert!(result.guided.is_none());
    assert_eq!(result.error.as_deref(), Some("Cancelled"));
}
