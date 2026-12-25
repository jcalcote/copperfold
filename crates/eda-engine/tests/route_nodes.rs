use eda_engine::{checks, fixture, route_nodes};
use eda_model::{Id, Layer, Point, ProjectState, Track, Via};

// One unit here is approximately one millimeter in the native coordinate space.
const STEP: i64 = 400_000;
fn p(x: i64, y: i64) -> Point {
    Point::new(x * STEP, y * STEP)
}
fn track(net: Id, layer: Layer, vertices: &[(i64, i64)]) -> Track {
    Track {
        width_nm: None,
        locked: false,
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
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        locked: false,
        testpoints: [false; 4],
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

#[test]
fn physical_selection_stops_at_a_pad_and_only_crosses_layers_through_vias() {
    use eda_engine::{geometry::copper, queries::net_objects, route_selection::routed_connection};
    use std::collections::HashSet;
    let mut s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let pad = s
        .pcb
        .pads
        .iter()
        .find(|p| p.net_id.is_some())
        .unwrap()
        .clone();
    let net = pad.net_id.unwrap();
    let origin = copper(&s)
        .iter()
        .find(|c| c.object_id == pad.id)
        .unwrap()
        .shape
        .center();
    s.pcb.pads = vec![pad.clone()];
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let pt = |x: i64| eda_model::Point::new(origin.x + x * 1_500_000, origin.y);
    let mut add = |a, b, layer, n| {
        let id = eda_model::Id::new_v4();
        s.pcb.tracks.push(eda_model::Track {
            width_nm: None,
            locked: false,
            id,
            net_id: n,
            layer,
            width: 60_000,
            vertices: vec![pt(a), pt(b)],
        });
        id
    };
    let left = add(-1, 0, eda_model::Layer::TopCopper, net);
    let right = add(0, 1, eda_model::Layer::TopCopper, net);
    let bottom = add(1, 2, eda_model::Layer::BottomCopper, net);
    let remote = add(3, 4, eda_model::Layer::TopCopper, net);
    add(1, 2, eda_model::Layer::TopCopper, eda_model::Id::new_v4());
    let via = eda_model::Id::new_v4();
    s.pcb.vias.push(eda_model::Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        locked: false,
        id: via,
        position: pt(1),
        net_id: net,
        diameter: 220000,
        drill: 100000,
        layer_mask: 3,
        testpoints: [false; 4],
        tented: [false; 2],
    });
    let picked = |id, layer| {
        routed_connection(&s, &HashSet::from([id]), layer)
            .into_iter()
            .collect::<HashSet<_>>()
    };
    assert_eq!(picked(right, None), HashSet::from([right, via, bottom]));
    assert_eq!(picked(right, Some(1)), HashSet::from([right]));
    assert_eq!(picked(via, Some(2)), HashSet::from([bottom]));
    assert_eq!(picked(left, None), HashSet::from([left]));
    assert_eq!(
        picked(pad.id, None),
        HashSet::from([left, right, via, bottom])
    );
    assert_eq!(
        net_objects(&s.pcb, &HashSet::from([net]))
            .into_iter()
            .collect::<HashSet<_>>(),
        HashSet::from([pad.id, left, right, via, bottom, remote])
    );
}

#[test]
fn dragged_tee_pushes_a_neighbor_without_breaking_the_branch() {
    use eda_engine::{Command, Coordinate, commands::edit_routed_copper};
    let mut s = branched();
    s.pcb
        .tracks
        .push(track(Id::new_v4(), Layer::TopCopper, &[(4, 8), (20, 8)]));
    let trunk = s.pcb.tracks[0].clone();
    let coord = |pt: Point| Coordinate {
        x: pt.x.to_string(),
        y: pt.y.to_string(),
        unit: eda_model::Unit::Native,
    };
    let cmd = |push| Command::DragRouteJunction {
        track_id: trunk.id,
        origin: coord(p(10, 10)),
        position: coord(p(10, 8)),
        push_obstacles: push,
        push_vias: false,
    };
    let before = s.clone();
    assert!(edit_routed_copper(&mut s, &cmd(false)).is_err());
    assert_eq!(s, before);
    let edits = edit_routed_copper(&mut s, &cmd(true)).unwrap();
    assert!(edits.contains(&s.pcb.tracks.last().unwrap().id));
    assert!(route_nodes::is_route_junction(
        &s,
        trunk.net_id,
        trunk.layer,
        p(10, 8)
    ));
    assert_eq!(s.pcb.tracks[3], before.pcb.tracks[3]);
    assert!(checks::drc(&s).is_empty());
}
