use eda_engine::{
    Command, Engine,
    RouteAction::{self, *},
    checks,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, ProjectState, pcb::CopperKind, primitive::Kind};
fn board() -> ProjectState {
    load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/catalog_power_io/design.edaproj"),
    )
    .unwrap()
}
fn bent() -> ProjectState {
    let mut s = board();
    let t = &mut s.pcb.tracks[0];
    let [a, b] = [t.vertices[0], t.vertices[1]];
    t.vertices = vec![
        a,
        Point::new(6000000, a.y),
        Point::new(6000000, a.y + 1200000),
        Point::new(11000000, a.y + 1200000),
        Point::new(11000000, a.y),
        b,
    ];
    assert!(checks::drc(&s).is_empty());
    s
}
fn edit(id: Id, action: RouteAction, segment_index: Option<usize>) -> Command {
    Command::EditRoutes {
        track_ids: vec![id],
        action,
        segment_index,
        radius_um: (action == Round).then_some(500),
    }
}
fn reopen(s: &ProjectState) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.edaproj");
    save_all(&path, s).unwrap();
    assert_eq!(load_project(&path).unwrap().pcb, s.pcb);
}
#[test]
fn tangent_arcs_and_teardrop_copper_survive_reopen() {
    let s = bent();
    let id = s.pcb.tracks[0].id;
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(e.revision(), edit(id, Round, None))
        .unwrap()
        .transaction_id
        .unwrap();
    let b = &e.snapshot().pcb;
    let arcs: Vec<_> = b
        .board
        .primitives
        .iter()
        .filter(|o| o.kind == Kind::Arc)
        .collect();
    assert_eq!(arcs.len(), 4);
    for (pair, arc) in b.tracks.windows(2).zip(arcs) {
        let path = arc.path();
        assert_eq!(pair[0].vertices.last(), path.first());
        assert_eq!(pair[1].vertices.first(), path.last());
        let c = arc.points[0];
        let p = path[0];
        let q = pair[0].vertices[0];
        assert_eq!((p.x - c.x) * (q.x - p.x) + (p.y - c.y) * (q.y - p.y), 0);
    }
    assert!(checks::drc(e.snapshot()).is_empty());
    reopen(e.snapshot());
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    e.execute(e.revision(), edit(id, Teardrops, None)).unwrap();
    let drops = &e.snapshot().pcb.board.fixed_copper;
    assert_eq!(drops.len(), 2);
    assert!(
        drops
            .iter()
            .all(|o| o.kind == CopperKind::Teardrop && o.net_id == Some(s.pcb.tracks[0].net_id))
    );
    assert!(checks::drc(e.snapshot()).is_empty());
    reopen(e.snapshot());
    assert!(
        e.execute(e.revision(), edit(id, Teardrops, None))
            .unwrap()
            .transaction_id
            .is_none()
    );
    e.execute(e.revision(), edit(id, RemoveTeardrops, None))
        .unwrap();
    assert!(e.snapshot().pcb.board.fixed_copper.is_empty());
}
#[test]
fn isolate_segment_gloss_and_partial_unroute() {
    let mut s = bent();
    let id = s.pcb.tracks[0].id;
    s.pcb.tracks[0].width = 300000;
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), edit(id, Retrace, Some(2))).unwrap();
    let t = &e.snapshot().pcb.tracks;
    assert_eq!(t.len(), s.pcb.tracks.len() + 2);
    assert_eq!(
        (t[0].width, t[1].width, t[2].width),
        (300000, 196850, 300000)
    );
    assert!(checks::drc(e.snapshot()).is_empty());
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), edit(id, Gloss, None)).unwrap();
    assert_eq!(e.snapshot().pcb.tracks[0].vertices.len(), 2);
    assert_eq!(&e.snapshot().pcb.tracks[1..], &s.pcb.tracks[1..]);
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), edit(id, UnrouteSegment, Some(2)))
        .unwrap();
    assert_eq!(
        e.snapshot().pcb.tracks[0].vertices,
        &s.pcb.tracks[0].vertices[..3]
    );
    assert_eq!(
        e.snapshot().pcb.tracks[1].vertices,
        &s.pcb.tracks[0].vertices[3..]
    );
    assert!(
        checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_UNROUTED")
    );
    reopen(e.snapshot());
}
#[test]
fn locked_short_or_branched_corner_cannot_be_cut_away() {
    let mut s = bent();
    let id = s.pcb.tracks[0].id;
    let mut e = Engine::new(s.clone());
    let mut huge = edit(id, Round, None);
    if let Command::EditRoutes { radius_um, .. } = &mut huge {
        *radius_um = Some(2000);
    }
    assert!(e.execute(e.revision(), huge).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
    s.pcb.tracks[0].locked = true;
    let mut e = Engine::new(s.clone());
    for (action, segment) in [
        (Round, None),
        (UnrouteSegment, Some(0)),
        (Gloss, None),
        (Retrace, None),
        (Teardrops, None),
    ] {
        assert!(e.execute(e.revision(), edit(id, action, segment)).is_err());
    }
    s.pcb.tracks[0].locked = false;
    let mut branch = s.pcb.tracks[0].clone();
    branch.id = Id::new_v4();
    branch.vertices = vec![branch.vertices[1], Point::new(6000000, 7200000)];
    s.pcb.tracks.push(branch);
    let mut e = Engine::new(s.clone());
    let mut large = edit(id, Round, Some(0));
    if let Command::EditRoutes { radius_um, .. } = &mut large {
        *radius_um = Some(1600);
    }
    assert!(e.execute(e.revision(), large).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn draft_and_committed_curves_agree_and_bad_radius_is_atomic() {
    use eda_engine::{Coordinate, commands::preview_route_tracks};
    use eda_model::Unit;
    let mut s = bent();
    let mut t = s.pcb.tracks.remove(0);
    t.vertices.insert(3, Point::new(6010000, 9200000));
    let cmd = |radius_um| Command::CommitRoute {
        net_id: t.net_id,
        layer: t.layer,
        width: t.width.to_string(),
        width_unit: Unit::Native,
        auto_neck: false,
        radius_um: Some(radius_um),
        walkaround: false,
        push_obstacles: true,
        push_vias: false,
        remove_antennas: false,
        loop_removal: Default::default(),
        vertices: t
            .vertices
            .iter()
            .map(|p| Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: Unit::Native,
            })
            .collect(),
    };
    let (_, draft) = preview_route_tracks(&s, cmd(500)).unwrap();
    assert_eq!(draft.len(), 9);
    assert!(draft[..5].iter().all(|t| t.vertices.len() == 2));
    let mut e = Engine::new(s.clone());
    assert!(e.execute(e.revision(), cmd(2000)).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
    e.execute(e.revision(), cmd(500)).unwrap();
    assert!(checks::drc(e.snapshot()).is_empty());
    for arc in e.snapshot().pcb.board.primitives.iter().filter(|o| o.arc()) {
        assert!(draft.iter().any(|t| t.vertices == arc.path()));
    }
    reopen(e.snapshot());
}

#[test]
fn progressive_unwind_selects_only_adjacent_edges() {
    use eda_engine::unwind::{Pick, Removed};
    let s = bent();
    let mut e = Engine::new(s.clone());
    let mut picks = vec![Pick {
        object_id: s.pcb.tracks[0].id,
        segment_index: 2,
    }];
    assert!(
        e.execute(
            e.revision(),
            Command::UnwindRoutes {
                picks: picks.clone(),
                both_directions: false
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot().pcb, s.pcb);
    for count in [2, 2, 0] {
        let removed = Removed::capture(e.snapshot(), &picks);
        e.execute(
            e.revision(),
            Command::UnwindRoutes {
                picks,
                both_directions: true,
            },
        )
        .unwrap();
        picks = removed.next(e.snapshot());
        assert_eq!(picks.len(), count);
    }
    assert_eq!(e.snapshot().pcb.tracks, &s.pcb.tracks[1..]);
    let mut e = Engine::new(s.clone());
    let id = s.pcb.tracks[0].id;
    e.execute(e.revision(), edit(id, Round, Some(0))).unwrap();
    let picks = vec![Pick {
        object_id: id,
        segment_index: 0,
    }];
    let removed = Removed::capture(e.snapshot(), &picks);
    e.execute(
        e.revision(),
        Command::UnwindRoutes {
            picks,
            both_directions: true,
        },
    )
    .unwrap();
    let picks = removed.next(e.snapshot());
    assert_eq!(picks.len(), 1);
    assert!(
        e.snapshot()
            .pcb
            .board
            .primitives
            .iter()
            .any(|o| o.id == picks[0].object_id)
    );
    e.execute(
        e.revision(),
        Command::UnwindRoutes {
            picks,
            both_directions: false,
        },
    )
    .unwrap();
    assert!(!e.snapshot().pcb.board.primitives.iter().any(|o| o.arc()));
}

#[test]
fn net_unroute_preserves_authored_copper_and_honors_arc_locks() {
    let s = bent();
    let t = s.pcb.tracks[0].clone();
    let mut e = Engine::new(s);
    e.execute(e.revision(), edit(t.id, Round, None)).unwrap();
    let mut s = e.snapshot().clone();
    let arcs = &mut s.pcb.board.primitives;
    let mut art = arcs[0].clone();
    art.id = Id::new_v4();
    art.routed = false;
    arcs[0].locked = true;
    let locked = arcs[0].clone();
    arcs.push(art.clone());
    let mut e = Engine::new(s);
    let cmd = |include_locked| Command::UnrouteNet {
        net_id: t.net_id,
        include_locked,
    };
    assert!(e.execute(e.revision(), cmd(None)).is_err());
    e.execute(e.revision(), cmd(Some(false))).unwrap();
    assert_eq!(e.snapshot().pcb.board.primitives, [locked, art.clone()]);
    e.execute(e.revision(), cmd(Some(true))).unwrap();
    assert_eq!(e.snapshot().pcb.board.primitives, [art]);
}

#[test]
fn unwinding_cannot_skip_a_short_fillet_with_overlapping_caps() {
    use eda_engine::unwind::{Pick, Removed};
    let mut s = board();
    let t = &mut s.pcb.tracks[0];
    let id = t.id;
    let a = t.vertices[0];
    let b = t.vertices[1];
    t.vertices = vec![
        a,
        Point::new(a.x + 2000000, a.y + 2000000),
        Point::new(b.x - 2000000, b.y + 2000000),
        b,
    ];
    let mut e = Engine::new(s);
    e.execute(e.revision(), edit(id, Round, None)).unwrap();
    let mut picks = vec![Pick {
        object_id: e.snapshot().pcb.tracks[1].id,
        segment_index: 0,
    }];
    for (edges, arcs) in [(2, 2), (2, 0), (0, 0)] {
        let removed = Removed::capture(e.snapshot(), &picks);
        e.execute(
            e.revision(),
            Command::UnwindRoutes {
                picks,
                both_directions: true,
            },
        )
        .unwrap();
        picks = removed.next(e.snapshot());
        assert_eq!(picks.len(), edges);
        assert_eq!(
            e.snapshot()
                .pcb
                .board
                .primitives
                .iter()
                .filter(|o| o.routed)
                .count(),
            arcs
        );
    }
}
