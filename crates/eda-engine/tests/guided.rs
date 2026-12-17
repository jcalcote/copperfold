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
