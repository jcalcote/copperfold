use eda_engine::{checks, fixture, route_nodes};
use eda_model::{Id, Layer, Point, ProjectState, Track, Via};

// One unit here is approximately one millimeter in the native coordinate space.
const STEP: i64 = 400_000;
fn p(x: i64, y: i64) -> Point {
    Point::new(x * STEP, y * STEP)
}
fn track(net: Id, layer: Layer, vertices: &[(i64, i64)]) -> Track {
    Track {
        id: Id::new_v4(),
        net_id: net,
        layer,
        width: 100_000,
        vertices: vertices.iter().map(|&(x, y)| p(x, y)).collect(),
    }
}
fn branched() -> ProjectState {
    let mut s = fixture::empty_project("Routed copper");
    let net = Id::new_v4();
    s.pcb.tracks = vec![
        track(net, Layer::TopCopper, &[(5, 10), (25, 10)]),
        track(net, Layer::TopCopper, &[(10, 20), (10, 10)]),
        track(net, Layer::TopCopper, &[(18, 16), (18, 10)]),
        track(net, Layer::BottomCopper, &[(15, 8), (15, 12)]),
    ];
    s
}

#[test]
fn trunk_slide_moves_both_teed_ends_and_preserves_the_other_layer() {
    for push in [false, true] {
        let mut s = branched();
        let old = s.pcb.clone();
        let ids = route_nodes::slide_tracks(&mut s, old.tracks[0].id, 0, p(3, 1), push).unwrap();
        assert_eq!(ids.len(), 3);
        for (i, x) in [(1, 10), (2, 18)] {
            let branch = &s.pcb.tracks[i];
            assert_eq!(branch.id, old.tracks[i].id);
            assert_eq!(branch.vertices[0], old.tracks[i].vertices[0]);
            assert_eq!(branch.vertices.last(), Some(&p(x, 11)));
            assert!(route_nodes::is_route_junction(
                &s,
                branch.net_id,
                branch.layer,
                p(x, 11)
            ));
        }
        assert_eq!(s.pcb.tracks[3], old.tracks[3]);
    }
}

#[test]
fn junction_picks_three_arms_only_on_its_own_layer_and_blocked_edits_are_atomic() {
    let mut s = branched();
    let trunk = s.pcb.tracks[0].clone();
    assert!(!route_nodes::is_route_junction(
        &s,
        trunk.net_id,
        trunk.layer,
        p(15, 10)
    ));
    let changed = route_nodes::drag_junction(&mut s, trunk.id, p(10, 10), p(12, 10)).unwrap();
    assert_eq!(changed, vec![s.pcb.tracks[1].id]);
    assert_eq!(s.pcb.tracks[0], trunk);
    assert!(route_nodes::is_route_junction(
        &s,
        trunk.net_id,
        trunk.layer,
        p(12, 10)
    ));
    s.pcb
        .tracks
        .push(track(Id::new_v4(), Layer::TopCopper, &[(13, 9), (13, 20)]));
    let previous = s.clone();
    assert!(route_nodes::drag_junction(&mut s, trunk.id, p(12, 10), p(13, 11)).is_err());
    assert_eq!(s, previous);
}

#[test]
fn via_drag_moves_both_layer_ends_and_rejects_a_blocked_drill() {
    let mut s = branched();
    let net = s.pcb.tracks[0].net_id;
    s.pcb.tracks = vec![
        track(net, Layer::TopCopper, &[(6, 10), (12, 10)]),
        track(net, Layer::BottomCopper, &[(12, 10), (12, 20)]),
    ];
    let via = Via {
        tented: [false; 2],
        id: Id::new_v4(),
        net_id: net,
        position: p(12, 10),
        diameter: 240_000,
        drill: 120_000,
        layer_mask: 3,
    };
    s.pcb.vias.push(via.clone());
    route_nodes::drag_via(&mut s, via.id, p(13, 9)).unwrap();
    assert_eq!(s.pcb.vias[0].position, p(13, 9));
    assert_eq!(s.pcb.tracks[0].vertices.last(), Some(&p(13, 9)));
    assert_eq!(s.pcb.tracks[1].vertices.first(), Some(&p(13, 9)));
    assert_eq!(s.pcb.tracks[0].vertices[0], p(6, 10));
    assert_eq!(s.pcb.tracks[1].vertices.last(), Some(&p(12, 20)));
    assert!(checks::drc(&s).is_empty());
    s.pcb.tracks.push(track(
        Id::new_v4(),
        Layer::BottomCopper,
        &[(14, 8), (14, 18)],
    ));
    let before = s.clone();
    assert!(route_nodes::drag_via(&mut s, via.id, p(14, 10)).is_err());
    assert_eq!(s, before);
}
