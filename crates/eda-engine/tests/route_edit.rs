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

#[test]
fn generated_hosts_retire_after_reopen_without_adopting_an_identical_region() {
    let mut e = Engine::new(board());
    let id = e.snapshot().pcb.tracks[0].id;
    e.execute(e.revision(), edit(id, Teardrops, None)).unwrap();
    let mut s = e.snapshot().clone();
    assert_eq!(s.pcb.board.drops.owners.len(), 2);
    let mut independent = s.pcb.board.fixed_copper[0].clone();
    independent.id = Id::new_v4();
    s.pcb.board.fixed_copper.push(independent.clone());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("design.edaproj");
    save_all(&path, &s).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    let result = e
        .execute(e.revision(), edit(id, UnrouteSegment, Some(0)))
        .unwrap();
    assert_eq!(e.snapshot().pcb.board.fixed_copper, [independent.clone()]);
    assert!(e.snapshot().pcb.board.drops.owners.is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.board, s.pcb.board);
    e.execute(e.revision(), edit(id, RemoveTeardrops, None))
        .unwrap();
    assert_eq!(e.snapshot().pcb.board.fixed_copper, [independent]);
}

#[test]
fn terminal_delimiters_revise_mixed_arcs_but_never_a_fork() {
    let mut e = Engine::new(bent());
    let t = e.snapshot().pcb.tracks[0].clone();
    let ids: Vec<_> = eda_engine::geometry::lands(e.snapshot())
        .iter()
        .filter(|l| l.net_id == Some(t.net_id) && t.vertices.contains(&l.shape.center()))
        .map(|l| l.object_id)
        .collect();
    assert_eq!(ids.len(), 2);
    e.execute(e.revision(), edit(t.id, Round, None)).unwrap();
    let mut s = e.snapshot().clone();
    for tr in s.pcb.tracks.iter_mut().filter(|r| r.net_id == t.net_id) {
        tr.width = 100000
    }
    for a in s.pcb.board.primitives.iter_mut().filter(|o| o.routed) {
        a.width = 100000
    }
    let cmd = Command::ReviseRouting {
        ids,
        vias: false,
        effort: None,
    };
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), cmd.clone()).unwrap();
    assert!(
        e.snapshot()
            .pcb
            .board
            .primitives
            .iter()
            .all(|o| !o.routed || o.width == t.width)
    );
    assert!(
        e.snapshot()
            .pcb
            .tracks
            .iter()
            .all(|r| r.net_id != t.net_id || r.width == t.width)
    );
    let mut spur = s.pcb.tracks[1].clone();
    spur.id = Id::new_v4();
    spur.vertices[1].x += 400000;
    s.pcb.tracks.push(spur);
    let mut e = Engine::new(s.clone());
    assert!(e.execute(e.revision(), cmd).is_err());
    assert_eq!(s.pcb, e.snapshot().pcb);
}

#[test]
fn free_pad_requires_explicit_pick_and_protected_mixture_rolls_back() {
    use eda_engine::unwind::{Pick, Removed};
    let mut s = board();
    let track = &s.pcb.tracks[0];
    let pad = eda_model::primitive::Primitive {
        id: Id::new_v4(),
        kind: Kind::Pad,
        face: eda_model::primitive::Face::Top,
        points: vec![track.vertices[0]],
        net_id: Some(track.net_id),
        width: 400000,
        height: 400000,
        ..Default::default()
    };
    let pick = |id| Pick {
        object_id: id,
        segment_index: 0,
    };
    let p = pick(pad.id);
    let routed = pick(track.id);
    s.pcb.board.primitives.push(pad);
    let mut e = Engine::new(s.clone());
    let unwind = |picks| Command::UnwindRoutes {
        picks,
        both_directions: true,
    };
    assert!(
        e.execute(e.revision(), unwind(vec![p, pick(s.pcb.pads[0].id)]))
            .is_err()
    );
    assert_eq!(s.pcb, e.snapshot().pcb);
    let removed = Removed::capture(&s, &[p]);
    e.execute(e.revision(), unwind(vec![p])).unwrap();
    assert_eq!(removed.next(e.snapshot()), [routed]);
    assert!(e.snapshot().pcb.board.primitives.is_empty());
}

#[test]
fn selected_pad_scope_and_host_motion_leave_other_drops_intact() {
    let mut e = Engine::new(board());
    let land = eda_engine::geometry::lands(e.snapshot())
        .into_iter()
        .find(|l| l.shape.center() == e.snapshot().pcb.tracks[0].vertices[0])
        .unwrap();
    let settings = eda_model::pcb::DropSettings {
        round_percent: [35, 75],
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::Teardrops {
            ids: Some(vec![land.object_id]),
            remove: false,
            settings,
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.board.drops.owners.len(), 1);
    reopen(e.snapshot());
    let independent = e.snapshot().pcb.board.fixed_copper[0].clone();
    e.execute(
        e.revision(),
        Command::Teardrops {
            ids: None,
            remove: false,
            settings,
        },
    )
    .unwrap();
    let led = e
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "D1")
        .unwrap()
        .id;
    let count = e.snapshot().pcb.board.drops.owners.len();
    e.execute(
        e.revision(),
        Command::DragPcbComponent {
            component_id: led,
            position: eda_engine::Coordinate {
                x: "18".into(),
                y: "13.5".into(),
                unit: eda_model::Unit::Millimeter,
            },
        },
    )
    .unwrap();
    assert!(e.snapshot().pcb.board.drops.owners.len() < count);
    assert!(e.snapshot().pcb.board.fixed_copper.contains(&independent));
    reopen(e.snapshot());
}

#[test]
fn overlapping_end_caps_preserve_a_contact_when_no_arc_intervenes() {
    use eda_engine::unwind::{Pick, Removed};
    let mut s = board();
    let left = &mut s.pcb.tracks[0];
    let mut right = left.clone();
    right.id = Id::new_v4();
    let mid = left.vertices[0].x.midpoint(left.vertices[1].x);
    left.vertices[1].x = mid;
    right.vertices[0].x = mid + left.width / 2;
    let pick = |id| Pick {
        object_id: id,
        segment_index: 0,
    };
    let p = pick(left.id);
    s.pcb.tracks.push(right.clone());
    assert!(checks::drc(&s).is_empty());
    let removed = Removed::capture(&s, &[p]);
    let mut e = Engine::new(s.clone());
    let unwind = |both_directions| Command::UnwindRoutes {
        picks: vec![p],
        both_directions,
    };
    assert!(e.execute(e.revision(), unwind(false)).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
    e.execute(e.revision(), unwind(true)).unwrap();
    assert_eq!(removed.next(e.snapshot()), [pick(right.id)]);
}

#[test]
fn net_and_all_preserve_persisted_testpoint_via_even_when_including_locks() {
    let mut s = board();
    let t = s.pcb.tracks[0].clone();
    let id = Id::new_v4();
    s.pcb.vias.push(eda_model::Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        locked: false,
        testpoints: [true, false, false, false],
        tented: [false; 2],
        id,
        net_id: t.net_id,
        position: Point::new(9000000, 8000000),
        diameter: 236220,
        drill: 118110,
        layer_mask: 3,
    });
    reopen(&s);
    for cmd in [
        Command::UnrouteAll {
            include_locked: false,
        },
        Command::UnrouteAll {
            include_locked: true,
        },
        Command::UnrouteNet {
            net_id: t.net_id,
            include_locked: None,
        },
        Command::UnrouteNet {
            net_id: t.net_id,
            include_locked: Some(true),
        },
    ] {
        let mut e = Engine::new(s.clone());
        let result = e.execute(e.revision(), cmd).unwrap();
        assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
        assert!(result.changed_object_ids.contains(&t.id));
        assert!(!result.changed_object_ids.contains(&id));
    }
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::DeleteRoutedCopper {
                object_ids: vec![t.id, id]
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot().pcb, s.pcb);
}

#[test]
fn generated_drop_requires_the_exact_placed_pad_and_source_geometry() {
    let mut e = Engine::new(board());
    let id = e.snapshot().pcb.tracks[0].id;
    e.execute(e.revision(), edit(id, Teardrops, None)).unwrap();
    let good = e.snapshot();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.edaproj");
    save_all(&path, good).unwrap();
    let mut s = good.clone();
    let owners = &mut s.pcb.board.drops.owners;
    let wrong = owners.values().next().unwrap().land;
    owners.values_mut().last().unwrap().land = wrong;
    assert!(!s.pcb.valid_fixed_copper());
    assert!(save_all(&path, &s).is_err());
    let mut corrupt = Engine::new(s.clone());
    assert!(
        corrupt
            .execute(corrupt.revision(), edit(id, RemoveTeardrops, None))
            .is_err()
    );
    assert_eq!(corrupt.snapshot().pcb, s.pcb);
    for change in 0..3 {
        let mut s = good.clone();
        let owner = s.pcb.board.drops.owners.values().next().unwrap();
        let pad = owner.pad.as_ref().unwrap();
        let source = s
            .footprints
            .footprints
            .iter_mut()
            .flat_map(|f| f.pads.iter_mut())
            .find(|p| p.id == pad.source)
            .unwrap();
        match change {
            0 => source.width += 1,
            1 => source.layer_mask = 2,
            _ => source.position.x += 1,
        }
        assert!(!s.valid_drop_hosts());
        assert!(save_all(&path, &s).is_err());
    }
    assert_eq!(load_project(&path).unwrap().pcb, good.pcb);
}

fn input_room() -> ProjectState {
    let mut s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    s.pcb
        .board
        .placement
        .rooms
        .push(eda_model::placement::Room {
            name: "Input".into(),
            outline: [(1, 9), (12, 9), (12, 16), (1, 16)]
                .map(|(x, y)| Point::new(x * 393701, y * 393701))
                .to_vec(),
            members: s
                .pcb
                .components
                .iter()
                .filter(|c| matches!(c.designator.as_str(), "J1" | "F1"))
                .map(|c| c.id)
                .collect(),
            max_height_um: 0,
            exclude_others: false,
            locked: false,
            members_locked: false,
            placement_only: false,
        });
    s
}

#[test]
fn input_room_preserves_downstream_and_logical_nets() {
    let s = input_room();
    let vin = s.pcb.nets.iter().find(|n| n.name == "VIN12").unwrap().id;
    let command = |include_crossing| Command::UnrouteRoom {
        room_name: "Input".into(),
        include_crossing,
        include_locked: false,
    };
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let tx = e
        .execute(rev, command(false))
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(
        e.snapshot().pcb.tracks,
        s.pcb
            .tracks
            .iter()
            .filter(|t| t.net_id != vin)
            .cloned()
            .collect::<Vec<_>>()
    );
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    assert!(e.execute(rev, command(true)).is_err());
    let tx = e
        .execute(e.revision(), command(true))
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(e.snapshot().pcb.tracks.len() < s.pcb.tracks.len() - 1);
    assert_eq!(e.snapshot().pcb.nets, s.pcb.nets);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
}

#[test]
fn room_lock_decision_is_atomic_across_both_sides_of_a_via() {
    let mut s = input_room();
    let via = s
        .pcb
        .vias
        .iter_mut()
        .find(|v| v.position == Point::new(5_511_811, 5_708_661))
        .unwrap();
    via.locked = true;
    let id = via.id;
    let arms: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| t.vertices.contains(&via.position))
        .cloned()
        .collect();
    assert_eq!(arms.len(), 2);
    let onward: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| {
            t.vertices.contains(&Point::new(5_118_110, 5_511_811))
                && !t.vertices.contains(&Point::new(4_330_709, 4_724_409))
        })
        .collect();
    assert_eq!(onward.len(), 2);
    let remove = |include_locked| Command::UnrouteRoom {
        room_name: "Input".into(),
        include_crossing: true,
        include_locked,
    };
    for include in [false, true] {
        let mut e = Engine::new(s.clone());
        let tx = e
            .execute(e.revision(), remove(include))
            .unwrap()
            .transaction_id
            .unwrap();
        let result = &e.snapshot().pcb;
        assert_eq!(result.vias.iter().any(|v| v.id == id), !include);
        for t in &arms {
            assert_eq!(result.tracks.contains(t), !include)
        }
        for t in &onward {
            assert!(result.tracks.contains(t));
        }
        assert_eq!(
            result.tracks.len(),
            s.pcb.tracks.len() - if include { 5 } else { 3 }
        );
        reopen(e.snapshot());
        e.execute(e.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
        assert_eq!(e.snapshot().pcb.vias, s.pcb.vias);
    }
}

#[test]
fn room_refuses_branches_and_unknown_names_and_tests_whole_path() {
    let mut s = input_room();
    let vin = s.pcb.nets.iter().find(|n| n.name == "VIN12").unwrap().id;
    let cmd = |include_crossing| Command::UnrouteRoom {
        room_name: "Input".into(),
        include_crossing,
        include_locked: true,
    };
    let t = s.pcb.tracks.iter_mut().find(|t| t.net_id == vin).unwrap();
    t.vertices.insert(1, Point::new(2_000_000, 3_000_000));
    let mut branch = t.clone();
    branch.id = Id::new_v4();
    branch.vertices = vec![branch.vertices[1], Point::new(2_000_000, 2_500_000)];
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(e.revision(), cmd(false))
            .unwrap()
            .transaction_id
            .is_none()
    );
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    e.execute(e.revision(), cmd(true)).unwrap();
    assert!(!e.snapshot().pcb.tracks.iter().any(|t| t.net_id == vin));
    s.pcb.tracks.push(branch);
    for rename in [false, true] {
        if rename {
            s.pcb.board.placement.rooms[0].name = "Changed".into()
        }
        let mut e = Engine::new(s.clone());
        assert!(e.execute(e.revision(), cmd(true)).is_err());
        assert_eq!(e.snapshot().pcb, s.pcb);
    }
}

#[test]
fn room_refuses_off_center_branches_on_either_via_land() {
    let s = input_room();
    let center = Point::new(5_511_811, 5_708_661);
    let via = s.pcb.vias.iter().find(|v| v.position == center).unwrap();
    let track = s
        .pcb
        .tracks
        .iter()
        .find(|t| t.vertices.contains(&center))
        .unwrap();
    let cmd = |include_locked| Command::UnrouteRoom {
        room_name: "Input".into(),
        include_crossing: true,
        include_locked,
    };
    // The last half-unit belongs to the end cap of the 98425-wide trace.
    // Include a separated control just beyond the sum of radii.
    for layer in [eda_model::Layer::TopCopper, eda_model::Layer::BottomCopper] {
        for dx in [0, 105_000, 150_000, 167_322, 167_323] {
            let mut state = s.clone();
            let mut branch = track.clone();
            branch.id = Id::new_v4();
            branch.layer = layer;
            branch.locked = true;
            branch.vertices = vec![
                Point::new(center.x + dx, center.y),
                Point::new(center.x + 500_000, center.y),
            ];
            state.pcb.tracks.push(branch.clone());
            for include_locked in [false, true] {
                let mut e = Engine::new(state.clone());
                let result = e.execute(e.revision(), cmd(include_locked));
                if dx <= 167_322 {
                    assert!(result.is_err(), "offset {dx}, {layer:?}");
                    assert_eq!(e.snapshot().pcb, state.pcb);
                } else {
                    result.unwrap();
                    assert!(!e.snapshot().pcb.vias.contains(via));
                    assert!(e.snapshot().pcb.tracks.contains(&branch));
                }
            }
        }
    }
}

#[test]
fn room_uses_free_pads_as_boundaries_and_starts_and_refuses_unmodeled_strokes() {
    let mut s = input_room();
    let vin = s.pcb.nets.iter().find(|n| n.name == "VIN12").unwrap().id;
    let track = s
        .pcb
        .tracks
        .iter()
        .find(|t| t.net_id == vin)
        .unwrap()
        .clone();
    let at = Point::new(2_200_000, 4_724_409);
    let cmd = Command::UnrouteRoom {
        room_name: "Input".into(),
        include_crossing: true,
        include_locked: false,
    };
    s.pcb.board.placement.rooms[0].outline = [(1, 11), (4, 11), (4, 13), (1, 13)]
        .map(|(x, y)| Point::new(x * 393701, y * 393701))
        .to_vec();
    let pad = eda_model::primitive::Primitive {
        id: Id::new_v4(),
        kind: Kind::Pad,
        points: vec![at],
        width: 200000,
        height: 200000,
        net_id: Some(vin),
        ..Default::default()
    };
    assert!(pad.valid());
    s.pcb.board.primitives.push(pad);
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(e.revision(), cmd.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(
        e.snapshot()
            .pcb
            .tracks
            .iter()
            .find(|t| t.id == track.id)
            .unwrap()
            .vertices,
        [at, track.vertices[1]]
    );
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    s.pcb.board.placement.rooms[0].outline = [(5, 11), (6, 11), (6, 13), (5, 13)]
        .map(|(x, y)| Point::new(x * 393701, y * 393701))
        .to_vec();
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), cmd.clone()).unwrap();
    assert!(!e.snapshot().pcb.tracks.iter().any(|t| t.net_id == vin));
    s.pcb.board.primitives.clear();
    let stroke = eda_model::primitive::Primitive {
        id: Id::new_v4(),
        kind: Kind::Line,
        points: vec![at, Point::new(at.x, at.y + 500000)],
        width: 100000,
        locked: true,
        net_id: Some(vin),
        ..Default::default()
    };
    assert!(stroke.valid());
    s.pcb.board.primitives.push(stroke);
    s.pcb.board.placement.rooms[0].outline = [(1, 11), (4, 11), (4, 13), (1, 13)]
        .map(|(x, y)| Point::new(x * 393701, y * 393701))
        .to_vec();
    let mut e = Engine::new(s.clone());
    assert!(e.execute(e.revision(), cmd).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
}
