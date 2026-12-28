//! Connected selection drags use real drawing IDs and compiler connectivity.
use eda_engine::{
    Command, Engine, EngineError, connectivity, fixture,
    schematic_selection::{Transform, preview},
};
use eda_model::{Id, NetLabel, Point, ProjectState, Wire};
use std::collections::HashSet;

const GRID: i64 = 200_000;
fn p(x: i64, y: i64) -> Point {
    Point::new(x * GRID, y * GRID)
}
fn sheet() -> ProjectState {
    let mut s = fixture::empty_project("Drag");
    s.schematic.sheets[0].snap_grid_native = GRID;
    s
}
fn label(s: &mut ProjectState, position: Point) -> Id {
    let id = Id::new_v4();
    s.schematic.labels.push(NetLabel {
        style: Default::default(),
        color: Default::default(),
        id,
        position,
        sheet_id: s.schematic.sheets[0].id,
        name: format!("L{}", s.schematic.labels.len()),
        global: false,
        power: None,
    });
    id
}
fn wire(s: &mut ProjectState, a: Point, b: Point) -> Id {
    let id = Id::new_v4();
    s.schematic.wires.push(Wire {
        width_um: None,
        color: Default::default(),
        id,
        sheet_id: s.schematic.sheets[0].id,
        vertices: vec![a, b],
    });
    id
}
fn drag(ids: &[Id], x: i64, y: i64) -> Command {
    Command::RepositionSchematicSelection {
        object_ids: ids.to_vec(),
        transform: Transform {
            anchor: p(0, 0),
            destination: p(x, y),
            rotation: 0,
        },
        keep_connections: true,
    }
}
#[test]
fn three_parallel_exits_use_distinct_lanes_and_recover_exactly() {
    let mut s = sheet();
    let mut ids = Vec::new();
    for row in [0, 2, 4] {
        wire(&mut s, p(0, row), p(20, row));
        ids.push(label(&mut s, p(0, row)));
    }
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), drag(&ids, 0, 8)).unwrap();
    let moved = e.snapshot().schematic.clone();
    let mut lanes = HashSet::new();
    for (index, w) in moved.wires.iter().enumerate() {
        assert!(connectivity::valid_wire(&w.vertices));
        assert_eq!(w.vertices.len(), 4);
        assert_eq!(w.vertices[0], p(0, 8 + index as i64 * 2));
        assert_eq!(w.vertices[3], p(20, index as i64 * 2));
        assert!(lanes.insert(w.vertices[1].x));
    }
    ids.reverse();
    let result = e.execute(e.revision(), drag(&ids, 0, -8)).unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
    assert_eq!(e.snapshot().schematic.labels, s.schematic.labels);
    let transaction_id = result.transaction_id.unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires, moved.wires);
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
}

#[test]
fn pinned_branch_needs_one_bridge_and_sliding_along_it_needs_none() {
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(20, 0));
    let branch = wire(&mut s, p(10, 0), p(10, 5));
    let id = label(&mut s, p(10, 5));
    let ids = [branch, id];
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), drag(&ids, 3, 0)).unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 2);
    assert_eq!(
        e.snapshot().schematic.wires[1].vertices,
        [p(13, 0), p(13, 5)]
    );
    e.execute(e.revision(), drag(&ids, 2, 4)).unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 3);
    assert_eq!(
        e.snapshot().schematic.wires[1].vertices,
        [p(15, 4), p(15, 9)]
    );
    e.execute(e.revision(), drag(&ids, -2, -4)).unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 2);
}

#[test]
fn interior_attachment_and_obstructed_midpoint_survive_without_short() {
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(30, 0));
    let a = label(&mut s, p(0, 0));
    let keep = label(&mut s, p(20, 0));
    let obstacle = label(&mut s, p(10, 3));
    let mut e = Engine::new(s);
    e.execute(e.revision(), drag(&[a], 0, 6)).unwrap();
    let nets = connectivity::compile(e.snapshot());
    let net = nets.iter().find(|n| n.drawing_ids.contains(&a)).unwrap();
    assert!(net.drawing_ids.contains(&keep));
    assert!(!net.drawing_ids.contains(&obstacle));
    assert_eq!(e.snapshot().schematic.wires.len(), 1);
}

#[test]
fn rejected_drop_highlights_both_connections_and_keeps_the_project_unchanged() {
    let mut s = sheet();
    let a = label(&mut s, p(0, 0));
    let b = label(&mut s, p(0, 5));
    let w = wire(&mut s, p(0, 0), p(10, 0));
    let mut trial = s.clone();
    let mut conflicts = HashSet::new();
    assert!(
        preview(
            &mut trial,
            &[a],
            Transform {
                anchor: p(0, 0),
                destination: p(0, 5),
                rotation: 0
            },
            true,
            &mut conflicts
        )
        .is_err()
    );
    assert!(conflicts.is_superset(&HashSet::from([a, b, w])));
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(matches!(
        e.execute(rev, drag(&[a], 0, 5)),
        Err(EngineError::ConnectivityChanged)
    ));
    assert_eq!(e.revision(), rev);
    assert_eq!(e.snapshot(), &s);
}

#[test]
fn dragging_a_flag_cannot_silently_mark_a_different_net_driven() {
    use eda_model::schematic::{PowerPort, PowerStyle};
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(10, 0));
    wire(&mut s, p(0, 5), p(10, 5));
    let a = label(&mut s, p(4, 0));
    s.schematic.labels[0].power = Some(PowerPort {
        custom: None,
        mirrored: false,
        hide_name: false,
        style: PowerStyle::Flag,
        caption_rotation: None,
        caption_offset: None,
        rotation: 0,
    });
    s.schematic.labels[0].name = "PWR_FLAG".into();
    let mut e = Engine::new(s);
    assert!(matches!(
        e.execute(e.revision(), drag(&[a], 0, 5)),
        Err(EngineError::ConnectivityChanged)
    ));
    e.execute(e.revision(), drag(&[a], 1, 0)).unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 2);
}

#[test]
fn rigid_selected_wire_keeps_both_fixed_ends_connected_by_new_legs() {
    let mut s = sheet();
    let left = label(&mut s, p(0, 0));
    let right = label(&mut s, p(20, 0));
    let middle = wire(&mut s, p(0, 0), p(20, 0));
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), drag(&[middle], 0, 6)).unwrap();
    let wires = &e.snapshot().schematic.wires;
    assert_eq!(wires.len(), 3);
    assert_eq!(wires[0].vertices, [p(0, 6), p(20, 6)]);
    assert!(connectivity::compile(e.snapshot()).iter().any(|net| {
        [left, right, middle]
            .iter()
            .all(|id| net.drawing_ids.contains(id))
    }));
    e.execute(e.revision(), drag(&[middle], 0, -6)).unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
}

#[test]
fn manual_move_remains_distinct_and_intervening_edit_ends_the_return_shortcut() {
    let mut s = sheet();
    let id = label(&mut s, p(0, 0));
    wire(&mut s, p(0, 0), p(20, 0));
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), drag(&[id], 0, 4)).unwrap();
    e.execute(
        e.revision(),
        Command::SetNetLabel {
            label_id: id,
            name: Some("NEW".into()),
            position: None,
        },
    )
    .unwrap();
    e.execute(e.revision(), drag(&[id], 0, -4)).unwrap();
    assert_eq!(e.snapshot().schematic.labels[0].name, "NEW");
    let wires = e.snapshot().schematic.wires.clone();
    e.execute(
        e.revision(),
        Command::RepositionSchematicSelection {
            object_ids: vec![id],
            transform: Transform {
                anchor: p(0, 0),
                destination: p(2, 2),
                rotation: 0,
            },
            keep_connections: false,
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.wires, wires);
    assert_eq!(e.snapshot().schematic.labels[0].position, p(2, 2));
}

#[test]
fn inline_fragments_coalesce_during_drag_and_undo_restores_original_ids() {
    let mut s = sheet();
    let a = label(&mut s, p(0, 0));
    wire(&mut s, p(0, 0), p(3, 0));
    wire(&mut s, p(6, 0), p(3, 0));
    wire(&mut s, p(6, 0), p(10, 0));
    let mut e = Engine::new(s.clone());
    let t = e
        .execute(e.revision(), drag(&[a], 1, 0))
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 1);
    e.execute(e.revision(), Command::Undo { transaction_id: t })
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
    e.execute(e.revision(), Command::Redo { transaction_id: t })
        .unwrap();
    for dx in [1, 2, -1] {
        e.execute(e.revision(), drag(&[a], dx, 0)).unwrap();
        assert_eq!(e.snapshot().schematic.wires.len(), 1);
        assert_eq!(e.snapshot().schematic.wires[0].vertices.len(), 2);
    }
}

#[test]
fn deleting_a_branch_rejoins_a_straight_run() {
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(5, 0));
    wire(&mut s, p(5, 0), p(10, 0));
    let branch = wire(&mut s, p(5, 0), p(5, 4));
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::DeleteSchematicWire { wire_id: branch },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 1);
}

#[test]
fn overlapping_extensions_obey_preferences_and_keep_the_original_id() {
    let mut s = sheet();
    let id = wire(&mut s, p(0, 0), p(8, 0));
    let mut e = Engine::new(s);
    let add = |x, y| Command::PlaceWire {
        sheet_id: e.snapshot().schematic.sheets[0].id,
        vertices: vec![
            eda_engine::Coordinate {
                x: p(x, 0).x.to_string(),
                y: "0".into(),
                unit: eda_model::Unit::Native,
            },
            eda_engine::Coordinate {
                x: p(y, 0).x.to_string(),
                y: "0".into(),
                unit: eda_model::Unit::Native,
            },
        ],
    };
    let a = add(4, 10);
    let b = add(9, 6);
    let c = add(10, 15);
    e.execute(e.revision(), a).unwrap();
    e.execute(e.revision(), b).unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 1);
    assert_eq!(e.snapshot().schematic.wires[0].id, id);
    e.execute_with_options(e.revision(), c, eda_engine::undo::Origin::Desktop, false)
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 2);
}

#[test]
fn subselect_across_wires_to_nearest_junction_and_restore() {
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(10, 0));
    wire(&mut s, p(5, 0), p(5, 4));
    wire(&mut s, p(0, 10), p(5, 10));
    s.schematic.wires[2].vertices.extend([p(5, 12), p(10, 12)]);
    let spans = |i| eda_engine::wire_edit::segments(&s, &s.schematic.wires[i]);
    assert_eq!(spans(0).len(), 2);
    let cmd = Command::DeleteWireSegments {
        segments: vec![spans(0)[1], spans(2)[1]],
    };
    let mut e = Engine::new(s.clone());
    let t = e
        .execute(e.revision(), cmd.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires.len(), 4);
    assert_eq!(e.snapshot().schematic.wires[0].vertices, [p(0, 0), p(5, 0)]);
    assert!(e.execute(e.revision(), cmd).is_err());
    e.execute(e.revision(), Command::Undo { transaction_id: t })
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
}

#[test]
fn auto_wire_avoids_bodies_hotspots_and_optional_crossings() {
    use eda_engine::schematic_selection::auto_wire;
    let mut s = sheet();
    let id = s.schematic.sheets[0].id;
    let a = p(0, 0);
    let b = p(30, 0);
    wire(&mut s, p(12, -1), p(12, 1));
    assert_eq!(auto_wire(&s, id, &[a], b, false), Some(vec![b]));
    let detour = auto_wire(&s, id, &[a], b, true).unwrap();
    assert_ne!(detour, vec![b]);
    assert_eq!(detour.last(), Some(&b));
    label(&mut s, p(18, 0));
    assert_ne!(auto_wire(&s, id, &[a], b, false), Some(vec![b]));
    s.schematic.sheets[0]
        .symbols
        .push(eda_model::schematic::SheetSymbol {
            annotations: Default::default(),
            channel: None,
            id: Id::new_v4(),
            child: Id::new_v4(),
            position: p(7, -10),
            size: Some(p(14, 20)),
            entries: vec![],
        });
    let detour = auto_wire(&s, id, &[a], b, true).unwrap();
    assert!(detour.iter().any(|q| q.y.abs() > 10 * GRID));
    assert_eq!(auto_wire(&s, id, &[a], p(14, 1), true), None);
}

#[test]
fn diagonals_cross_without_connection_then_join_at_an_explicit_wire_end() {
    let mut s = sheet();
    let id = s.schematic.sheets[0].id;
    wire(&mut s, p(0, 0), p(10, 6));
    wire(&mut s, p(0, 6), p(10, 0));
    assert!(connectivity::schematic_junctions(&s).is_empty());
    assert_eq!(connectivity::compile(&s).len(), 2);
    wire(&mut s, p(5, 3), p(5, 8));
    assert_eq!(connectivity::schematic_junctions(&s), [(id, p(5, 3))]);
    assert_eq!(connectivity::compile(&s).len(), 1);
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Drag.edaproj");
    eda_format::project_io::save_all(&file, &s).unwrap();
    let reopened = eda_format::project_io::load_project(&file).unwrap();
    assert_eq!(reopened.schematic.wires, s.schematic.wires);
    assert_eq!(connectivity::compile(&reopened), connectivity::compile(&s));
}

#[test]
fn repeatedly_dragging_a_real_part_along_its_leads_leaves_one_span_after_save() {
    let mut s = fixture::power_io();
    let r = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .clone();
    let pins = s
        .symbols
        .symbols
        .iter()
        .find(|x| x.id == r.symbol_id)
        .unwrap()
        .pins
        .iter()
        .map(|x| connectivity::pin_position(&r, x.position))
        .collect::<Vec<_>>();
    let lead = s
        .schematic
        .wires
        .iter_mut()
        .find(|w| {
            w.vertices.len() == 2
                && w.vertices[0].x == w.vertices[1].x
                && w.vertices.iter().any(|v| pins.contains(v))
        })
        .unwrap();
    let ends = lead.vertices.clone();
    let id = lead.id;
    let mut extra = lead.clone();
    let mid = Point::new(ends[0].x, (ends[0].y + ends[1].y) / 2);
    lead.vertices[1] = mid;
    extra.id = Id::new_v4();
    extra.vertices[0] = mid;
    s.schematic.wires.push(extra);

    let original_count = s.schematic.wires.len() - 1;
    let mut e = Engine::new(s);
    for dy in [1, 2, -1, 0] {
        e.execute(
            e.revision(),
            Command::MoveSchematicComponent {
                component_id: r.id,
                position: eda_engine::Coordinate {
                    x: r.position.x.to_string(),
                    y: (r.position.y + dy * 40_000).to_string(),
                    unit: eda_model::Unit::Native,
                },
                rotation: r.rotation,
                snap_grid_native: Some(40_000),
            },
        )
        .unwrap();
        assert_eq!(e.snapshot().schematic.wires.len(), original_count);
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let reopened = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(reopened.schematic.wires.len(), original_count);
    assert!(
        reopened
            .schematic
            .wires
            .iter()
            .any(|w| w.vertices == ends || w.vertices == [ends[1], ends[0]]),
        "{id}"
    );
}

#[test]
fn either_tip_can_reconnect_off_axis_and_collapse_back_to_a_single_edge() {
    use eda_engine::commands::orthogonal_wire_vertex_path;
    for original in [[p(0, 0), p(10, 0)], [p(0, 0), p(0, 10)]] {
        for i in [0, 1] {
            for dest in [p(7, 3), p(-4, -1)] {
                let next = orthogonal_wire_vertex_path(&original, i, dest).unwrap();
                assert_eq!(next.len(), 3);
                assert_eq!(next[i * 2], dest);
                assert_eq!(next[(1 - i) * 2], original[1 - i]);
                assert!(
                    next.windows(2)
                        .all(|w| w[0].x == w[1].x || w[0].y == w[1].y)
                );
                let back = orthogonal_wire_vertex_path(&next, i * 2, original[i]).unwrap();
                assert_eq!(back, original);
            }
        }
    }
}

fn port(s: &mut ProjectState, at: Point, facing: eda_model::schematic::PortFacing) -> Id {
    use eda_model::schematic::{PortDirection, SheetTerminal};
    let id = Id::new_v4();
    let ports = &mut s.schematic.sheets[0].ports;
    ports.push(SheetTerminal {
        off_sheet: false,
        hidden_reference: false,
        length: None,
        id,
        name: format!("Signal{}", ports.len()),
        position: at,
        io: PortDirection::Bidirectional,
        facing,
    });
    id
}

fn move_port(object: Id, at: Point) -> Command {
    Command::SetSheetGeometry {
        object,
        position: eda_engine::Coordinate {
            x: at.x.to_string(),
            y: at.y.to_string(),
            unit: eda_model::Unit::Native,
        },
        size: None,
    }
}

#[test]
fn port_drags_replace_old_corners_across_records_without_accumulating_bridges() {
    use eda_model::schematic::PortFacing::Left;
    let mut s = sheet();
    let pin = label(&mut s, p(0, 0));
    let id = port(&mut s, p(20, -3), Left);
    wire(&mut s, p(0, 0), p(4, 0));
    wire(&mut s, p(4, -6), p(4, 0));
    wire(&mut s, p(4, -6), p(24, -6));
    let tip = wire(&mut s, p(20, -3), p(24, -3));
    s.schematic
        .wires
        .last_mut()
        .unwrap()
        .vertices
        .push(p(24, -6));
    // The adjacent signal and its own bends must not be touched.
    let other = port(&mut s, p(20, 6), Left);
    wire(&mut s, p(0, 6), p(20, 6));
    let neighbor = s.schematic.wires.last().unwrap().clone();
    let mut e = Engine::new(s.clone());
    for (i, dest) in [p(18, -1), p(16, 3), p(24, -7), p(28, 0)]
        .into_iter()
        .enumerate()
    {
        let result = e.execute(e.revision(), move_port(id, dest)).unwrap();
        assert!(result.changed_object_ids.contains(&tip));
        let wires = &e.snapshot().schematic.wires;
        assert_eq!(wires.len(), 2);
        assert!(wires.contains(&neighbor));
        let v = &wires.iter().find(|w| w.id == tip).unwrap().vertices;
        assert_eq!(v[0], dest);
        assert_eq!(*v.last().unwrap(), p(0, 0));
        assert_eq!(v.len(), if dest.y == 0 { 2 } else { 4 });
        assert!(v[1].x < dest.x && v[1].y == dest.y);
        assert_eq!(
            v.windows(2)
                .map(|edge| edge[0].x.abs_diff(edge[1].x) + edge[0].y.abs_diff(edge[1].y))
                .sum::<u64>(),
            dest.x.unsigned_abs() + dest.y.unsigned_abs()
        );
        let nets = connectivity::compile(e.snapshot());
        let sig = nets.iter().find(|n| n.drawing_ids.contains(&pin)).unwrap();
        assert!(sig.drawing_ids.contains(&id) && !sig.drawing_ids.contains(&other));
        if i == 0 {
            let transaction_id = result.transaction_id.unwrap();
            e.execute(e.revision(), Command::Undo { transaction_id })
                .unwrap();
            assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
            e.execute(e.revision(), Command::Redo { transaction_id })
                .unwrap();
        }
    }
}

#[test]
fn port_reroute_stops_at_an_interior_branch_and_rejects_a_short() {
    use eda_model::schematic::PortFacing::Left;
    let mut s = sheet();
    let id = port(&mut s, p(20, -5), Left);
    wire(&mut s, p(0, 0), p(12, 0));
    s.schematic.wires[0].vertices.extend([p(12, -5), p(20, -5)]);
    wire(&mut s, p(8, 0), p(8, 4));
    label(&mut s, p(22, 8));
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), move_port(id, p(24, 0))).unwrap();
    let w = &e.snapshot().schematic.wires;
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].vertices, [p(0, 0), p(24, 0)]);
    assert_eq!(w[1], s.schematic.wires[1]);
    e.execute(e.revision(), move_port(id, p(18, -4))).unwrap();
    assert_eq!(e.snapshot().schematic.wires[0].vertices[0], p(0, 0));
    assert!(
        connectivity::schematic_junctions(e.snapshot())
            .contains(&(s.schematic.sheets[0].id, p(8, 0)))
    );
    let before = e.snapshot().clone();
    assert!(e.execute(e.revision(), move_port(id, p(22, 8))).is_err());
    assert_eq!(e.snapshot(), &before);
}

#[test]
fn a_tap_protects_all_bends_beyond_it_in_either_wire_direction() {
    use eda_model::schematic::PortFacing::Left;
    for reverse in [true, false] {
        for node in ["tee", "explicit", "shared_label", "through"] {
            let mut s = sheet();
            let at = p(8, 0);
            let id = port(&mut s, p(24, -4), Left);
            let away = [p(0, 2), p(3, 2), p(3, 5), p(6, 5), p(6, 0)];
            wire(&mut s, away[0], away[1]);
            let mut v = away.to_vec();
            if node == "through" {
                // Only legacy connectivity treats the inline handle as a node.
                s.manifest
                    .extensions
                    .remove("extension.schematic_connectivity");
                v.push(at);
            }
            v.extend([p(12, 0), p(12, 3), p(15, 3), p(15, -4), p(24, -4)]);
            if reverse {
                v.reverse();
            }
            s.schematic.wires[0].vertices = v;
            match node {
                "tee" => {
                    wire(&mut s, at, p(8, 8));
                }
                "through" => {
                    wire(&mut s, p(8, -6), p(8, 8));
                }
                "shared_label" => {
                    wire(&mut s, p(8, -6), p(8, 8));
                    label(&mut s, at);
                }
                _ => s.schematic.junctions.push(eda_model::Junction {
                    id: Id::new_v4(),
                    sheet_id: s.schematic.sheets[0].id,
                    position: at,
                }),
            }
            let mut e = Engine::new(s.clone());
            for dest in [p(25, 6), p(20, -6), p(14, 0)] {
                e.execute(e.revision(), move_port(id, dest))
                    .unwrap_or_else(|err| panic!("{node} {reverse} {dest:?} {err:?}"));
                let wires = &e.snapshot().schematic.wires;
                assert_eq!(wires[1..], s.schematic.wires[1..]);
                let mut actual = wires[0].vertices.clone();
                if reverse {
                    actual.reverse();
                }
                assert!(actual.starts_with(&away), "{node} {actual:?}");
                assert_eq!(actual.last(), Some(&dest));
                assert!(actual[away.len()..].iter().all(|point| point.x >= at.x));
                assert!(actual.len() <= away.len() + 4, "{node} {actual:?}");
            }
        }
    }
}

#[test]
fn moving_a_component_rebuilds_the_lead_to_a_stationary_port() {
    use eda_model::schematic::PortFacing::Left;
    let mut s = fixture::power_io();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap()
        .clone();
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|v| v.id == c.symbol_id)
        .unwrap();
    let at = connectivity::pin_position(&c, sym.pins[0].position);
    s.schematic.components.retain(|v| v.id == c.id);
    s.schematic.wires.clear();
    s.schematic.junctions.clear();
    s.schematic.labels.clear();
    let offset = |x, y| Point::new(at.x + x * GRID, at.y + y * GRID);
    let dest = offset(24, 0);
    port(&mut s, dest, Left);
    wire(&mut s, at, offset(3, 0));
    wire(&mut s, offset(3, 0), offset(3, -4));
    wire(&mut s, offset(3, -4), offset(18, -4));
    wire(&mut s, offset(18, -4), offset(18, 0));
    wire(&mut s, offset(18, 0), dest);
    for (dx, dy) in [(3, 5), (-2, 7), (0, -1), (2, 0)] {
        let position = Point::new(c.position.x + dx * GRID, c.position.y + dy * GRID);
        eda_engine::commands::move_schematic_component(&mut s, c.id, position, c.rotation).unwrap();
        assert_eq!(s.schematic.wires.len(), 1);
        let v = &s.schematic.wires[0].vertices;
        assert_eq!(v[0], offset(dx, dy));
        assert_eq!(v.last(), Some(&dest));
        assert_eq!(v.len(), if dy == 0 { 2 } else { 4 });
    }
}

#[test]
fn a_shared_terminal_needs_only_one_reusable_bridge() {
    use eda_model::schematic::PortFacing::Up;
    let mut s = sheet();
    let id = port(&mut s, p(10, 0), Up);
    let trunk = wire(&mut s, p(0, 0), p(20, 0));
    let mut e = Engine::new(s.clone());
    for dest in [p(16, 6), p(8, 4), p(14, 8)] {
        e.execute(e.revision(), move_port(id, dest)).unwrap();
        let wires = &e.snapshot().schematic.wires;
        assert_eq!(wires.len(), 2);
        assert_eq!(wires[0], s.schematic.wires[0]);
        let path = &wires[1].vertices;
        assert_eq!(path[0], p(10, 0));
        assert_eq!(path.last(), Some(&dest));
        let last = path[path.len() - 2];
        assert!(last.x == dest.x && last.y < dest.y);
    }
    e.execute(e.revision(), move_port(id, p(10, 0))).unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
    assert!(
        connectivity::compile(e.snapshot())
            .iter()
            .any(|net| net.drawing_ids.contains(&trunk) && net.drawing_ids.contains(&id))
    );
}

#[test]
fn port_drag_respects_style_boundaries_and_disabled_record_merging() {
    for optimize in [true, false] {
        let mut s = sheet();
        let id = port(&mut s, p(20, 2), eda_model::schematic::PortFacing::Left);
        wire(&mut s, p(0, 0), p(6, 0));
        if optimize {
            s.schematic.wires[0].color = Some([12, 45, 165]);
        }
        wire(&mut s, p(6, 0), p(6, 2));
        s.schematic.wires[1].vertices.push(p(20, 2));
        let mut e = Engine::new(s.clone());
        e.execute_with_options(
            e.revision(),
            move_port(id, p(16, 6)),
            eda_engine::undo::Origin::Desktop,
            optimize,
        )
        .unwrap();
        let wires = &e.snapshot().schematic.wires;
        assert_eq!(wires.len(), 2);
        assert_eq!(wires[0], s.schematic.wires[0]);
        assert_eq!(wires[1].vertices, [p(6, 0), p(6, 6), p(16, 6)]);
    }
}

#[test]
fn vertical_wire_group_uses_ordered_lanes_with_mixed_drawing_directions() {
    let mut s = sheet();
    let mut ids = Vec::new();
    for i in 0..5 {
        let a = p(4 * i, 0);
        let b = p(4 * i, 30);
        if i % 2 == 0 {
            wire(&mut s, a, b);
        } else {
            wire(&mut s, b, a);
        }
        ids.push(label(&mut s, b));
    }
    let mut e = Engine::new(s);
    for dx in [2, 4, 7, -14] {
        ids.reverse();
        e.execute(e.revision(), drag(&ids, dx, 0)).unwrap();
        let bends: Vec<_> = e
            .snapshot()
            .schematic
            .wires
            .iter()
            .map(|w| {
                assert_eq!(w.vertices.len(), 4);
                assert_eq!(w.vertices[1].y, w.vertices[2].y);
                w.vertices[1].y
            })
            .collect();
        let diff = bends[1] - bends[0];
        assert!(bends.windows(2).all(|w| w[1] - w[0] == diff));
        assert_eq!(
            diff.signum(),
            match dx {
                -14 => 1,
                _ => -1,
            }
        );
    }
}

#[test]
fn realigning_ordinary_wire_ends_moves_only_free_labels() {
    use eda_model::schematic::{
        PortFacing::{Left, Right},
        PowerPort, PowerStyle,
    };
    for case in ["free", "branch", "ground"] {
        let mut s = sheet();
        let a = port(&mut s, p(0, 0), Right);
        let b = port(&mut s, p(24, 0), Left);
        wire(&mut s, p(24, 0), p(0, 0));
        label(&mut s, p(12, 0));
        if case == "branch" {
            wire(&mut s, p(12, 0), p(12, -8));
        } else if case == "ground" {
            s.schematic.labels[0].power = Some(PowerPort {
                custom: None,
                mirrored: false,
                hide_name: false,
                style: PowerStyle::Ground,
                caption_rotation: None,
                caption_offset: None,
                rotation: 0,
            });
        }
        let mut expected = s.schematic.labels[0].clone();
        let mut e = Engine::new(s);
        e.execute(e.revision(), drag(&[a], 0, 5)).unwrap();
        let before = e.snapshot().schematic.clone();
        let transaction_id = e
            .execute(e.revision(), drag(&[b], 0, 5))
            .unwrap()
            .transaction_id
            .unwrap();
        let after = e.snapshot().schematic.clone();
        if case == "free" {
            expected.position = p(12, 5);
            assert_eq!(after.wires[0].vertices, [p(24, 5), p(0, 5)]);
        }
        assert_eq!(after.labels[0], expected);
        e.execute(e.revision(), Command::Undo { transaction_id })
            .unwrap();
        assert_eq!(e.snapshot().schematic.wires, before.wires);
        assert_eq!(e.snapshot().schematic.labels, before.labels);
        e.execute(e.revision(), Command::Redo { transaction_id })
            .unwrap();
        assert_eq!(e.snapshot().schematic.wires, after.wires);
        assert_eq!(e.snapshot().schematic.labels, after.labels);
    }
}

#[test]
fn corner_label_moves_with_either_leg_even_when_old_point_remains_on_wire() {
    use eda_engine::commands::move_schematic_wire_segment;
    for reverse in [false, true] {
        for (segment, dest, expected) in [
            (0, p(0, -3), p(10, -3)),
            (0, p(0, 3), p(10, 3)),
            (1, p(14, 0), p(14, 0)),
            (1, p(6, 0), p(6, 0)),
        ] {
            let mut s = sheet();
            let id = wire(&mut s, p(0, 0), p(10, 0));
            s.schematic.wires[0].vertices.push(p(10, 10));
            if reverse {
                s.schematic.wires[0].vertices.reverse();
            }
            label(&mut s, p(10, 0));
            move_schematic_wire_segment(
                &mut s,
                id,
                if reverse { 1 - segment } else { segment },
                dest,
            )
            .unwrap();
            assert_eq!(s.schematic.labels[0].position, expected);
            assert!(s.schematic.wires[0].vertices.contains(&expected));
        }
    }
}

#[test]
fn dragging_a_port_carries_an_elbow_label_then_collapses_the_bend() {
    use eda_model::schematic::PortFacing::{Left, Right};
    let mut s = sheet();
    let a = port(&mut s, p(0, 0), Right);
    port(&mut s, p(24, 8), Left);
    wire(&mut s, p(0, 0), p(24, 8));
    s.schematic.wires[0].vertices = vec![p(0, 0), p(10, 0), p(10, 8), p(24, 8)];
    label(&mut s, p(10, 0));
    let mut e = Engine::new(s);
    for dy in [2, 2, 2] {
        e.execute(e.revision(), drag(&[a], 0, dy)).unwrap();
        let sch = &e.snapshot().schematic;
        assert_eq!(sch.wires[0].vertices.len(), 4);
        assert_eq!(sch.labels[0].position, sch.wires[0].vertices[1]);
    }
    let old = e.snapshot().schematic.labels[0].position;
    e.execute(e.revision(), drag(&[a], 0, 2)).unwrap();
    let sch = &e.snapshot().schematic;
    assert_eq!(sch.wires[0].vertices, [p(0, 8), p(24, 8)]);
    assert_eq!(sch.labels[0].position, Point::new(old.x, p(0, 8).y));
}

#[test]
fn direct_vertex_drag_keeps_label_on_grabbed_corner_between_new_bends() {
    let mut s = sheet();
    let id = wire(&mut s, p(0, 0), p(10, 0));
    s.schematic.wires[0].vertices.push(p(10, 10));
    label(&mut s, p(10, 0));
    let dest = p(14, 3);
    let path =
        eda_engine::commands::orthogonal_wire_vertex_path(&s.schematic.wires[0].vertices, 1, dest)
            .unwrap();
    let changed = eda_engine::schematic_selection::reshape_wire(&mut s, id, path).unwrap();
    assert_eq!(s.schematic.labels[0].position, dest);
    assert!(changed.contains(&s.schematic.labels[0].id));
}

#[test]
fn physical_selection_keeps_junction_but_excludes_crossing_and_remote_alias() {
    let mut s = sheet();
    let a = wire(&mut s, p(0, 0), p(10, 0));
    let b = wire(&mut s, p(5, -5), p(5, 0));
    let c = wire(&mut s, p(5, 0), p(5, 5));
    let l = label(&mut s, p(2, 0));
    wire(&mut s, p(7, -2), p(7, 2));
    wire(&mut s, p(0, 10), p(10, 10));
    label(&mut s, p(1, 10));
    s.schematic.labels[1].name = s.schematic.labels[0].name.clone();
    let ids = connectivity::connected_drawing(&s, b);
    assert_eq!(
        ids.iter().copied().collect::<HashSet<_>>(),
        HashSet::from([a, b, c, l])
    );
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(e.revision(), drag(&ids, 0, 3))
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(connectivity::connected_drawing(e.snapshot(), b), ids);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
}

#[test]
fn alternate_bend_changes_the_lead_but_keeps_both_endpoints() {
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(20, 0));
    let id = label(&mut s, p(0, 0));
    let routed = |alternate_bend| {
        let mut e = Engine::new(s.clone());
        e.execute(
            e.revision(),
            Command::OrientSchematicSelection {
                object_ids: vec![id],
                keep_connections: true,
                transform: eda_engine::schematic_selection::OrientedTransform {
                    transform: Transform {
                        anchor: p(0, 0),
                        destination: p(1, 8),
                        rotation: 0,
                    },
                    mirrored: false,
                    alternate_bend,
                },
            },
        )
        .unwrap();
        e.snapshot().schematic.wires[0].vertices.clone()
    };
    let regular = routed(false);
    let alternate = routed(true);
    assert_ne!(regular, alternate);
    for path in [regular, alternate] {
        assert_eq!(path.first(), Some(&p(1, 8)));
        assert_eq!(path.last(), Some(&p(20, 0)));
    }
}

#[test]
fn power_glyph_drag_rotates_around_its_anchor_and_retains_the_wire() {
    use eda_model::schematic::{PowerPort, PowerStyle};
    for x in [0, 10] {
        let mut s = sheet();
        let lead = wire(&mut s, p(0, 0), p(20, 0));
        let a = label(&mut s, p(x, 0));
        let l = &mut s.schematic.labels[0];
        l.global = true;
        l.power = Some(PowerPort {
            custom: None,
            style: PowerStyle::Chassis,
            rotation: 90,
            mirrored: false,
            caption_rotation: None,
            caption_offset: Some(p(1, 2)),
            hide_name: false,
        });
        let mut e = Engine::new(s.clone());
        let tx = e
            .execute(
                e.revision(),
                Command::OrientSchematicSelection {
                    object_ids: vec![a],
                    keep_connections: true,
                    transform: eda_engine::schematic_selection::OrientedTransform {
                        transform: Transform {
                            anchor: p(x, 0),
                            destination: p(x, 7),
                            rotation: 270,
                        },
                        mirrored: true,
                        alternate_bend: false,
                    },
                },
            )
            .unwrap();
        let l = &e.snapshot().schematic.labels[0];
        let port = l.power.as_ref().unwrap();
        assert_eq!(l.position, p(x, 7));
        assert_eq!(port.rotation, 0);
        assert!(port.mirrored);
        assert!(connectivity::connected_drawing(e.snapshot(), a).contains(&lead));
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: tx.transaction_id.unwrap(),
            },
        )
        .unwrap();
        assert_eq!(e.snapshot().schematic.labels, s.schematic.labels);
        assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
    }
}

#[test]
fn same_name_islands_cannot_be_joined_even_after_undo() {
    let mut s = sheet();
    let a = label(&mut s, p(0, 0));
    label(&mut s, p(0, 4));
    s.schematic.labels[1].name = s.schematic.labels[0].name.clone();
    let w = wire(&mut s, p(0, 0), p(5, 0));
    wire(&mut s, p(0, 4), p(5, 4));
    assert_eq!(connectivity::compile(&s).len(), 1);
    let mut e = Engine::new(s);
    e.execute(e.revision(), drag(&[a, w], 1, 0)).unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    let rev = e.revision();
    let before = e.snapshot().clone();
    let redo = e.redo_tip().unwrap();
    assert!(matches!(
        e.execute(rev, drag(&[w, a], 0, 4)),
        Err(EngineError::ConnectivityChanged)
    ));
    assert_eq!(e.snapshot(), &before);
    assert_eq!(e.revision(), rev);
    assert_eq!(e.redo_tip(), Some(redo));
    e.execute(
        rev,
        Command::Redo {
            transaction_id: redo,
        },
    )
    .unwrap();
}

#[test]
fn zero_drag_skips_cleanup_and_invalid_rotation_is_atomic() {
    let mut s = sheet();
    let w = wire(&mut s, p(0, 0), p(4, 0));
    s.schematic.wires[0].vertices.insert(1, p(1, 0));
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    e.execute(rev, drag(&[w], 0, 0)).unwrap();
    assert_eq!(e.revision(), rev);
    let mut command = drag(&[w], 1, 0);
    if let Command::RepositionSchematicSelection { transform, .. } = &mut command {
        transform.rotation = u16::MAX;
    }
    assert!(matches!(
        e.execute(rev, command),
        Err(EngineError::InvalidRotation)
    ));
    assert_eq!(e.snapshot(), &s);
}

#[test]
fn free_label_beyond_record_seam_follows_collapsing_lead_in_both_directions() {
    use eda_model::schematic::PortFacing::{Left, Right};
    for reverse in [false, true] {
        let mut s = sheet();
        let a = port(&mut s, p(0, 0), Right);
        port(&mut s, p(24, 8), Left);
        let first = wire(&mut s, p(0, 0), p(8, 0));
        wire(&mut s, p(8, 0), p(24, 8));
        s.schematic.wires[1].vertices.insert(1, p(8, 8));
        if reverse {
            s.schematic.wires[1].vertices.reverse();
        }
        label(&mut s, p(8, 4));
        let mut e = Engine::new(s);
        e.execute(e.revision(), drag(&[a], 0, 8)).unwrap();
        let sch = &e.snapshot().schematic;
        assert_eq!(sch.wires.len(), 1);
        assert_eq!(sch.wires[0].id, first);
        assert_eq!(sch.wires[0].vertices, [p(0, 8), p(24, 8)]);
        assert_eq!(sch.labels[0].position, p(8, 8));
    }
}

#[test]
fn crossing_ambiguity_changes_flag_effect_even_when_the_arms_join_elsewhere() {
    use eda_model::schematic::{PowerPort, PowerStyle};
    for dx in [1, -1] {
        let mut s = sheet();
        let wires = [
            wire(&mut s, p(0, 0), p(10, 0)),
            wire(&mut s, p(5, -5), p(5, 5)),
            wire(&mut s, p(0, 0), p(0, -5)),
            wire(&mut s, p(0, -5), p(5, -5)),
        ];
        let x = if dx > 0 { 4 } else { 5 };
        let flag = label(&mut s, p(x, 0));
        s.schematic.labels[0].power = Some(PowerPort {
            custom: None,
            mirrored: false,
            hide_name: false,
            style: PowerStyle::Flag,
            caption_rotation: None,
            caption_offset: None,
            rotation: 0,
        });
        s.schematic.labels[0].name = "PWR_FLAG".into();
        assert_eq!(
            connectivity::ambiguous_crossing(&s, s.schematic.sheets[0].id, p(x, 0)),
            dx < 0
        );
        for (ids, step) in [(&[flag][..], dx), (&wires[..], -dx)] {
            let mut trial = s.clone();
            let mut conflicts = HashSet::new();
            assert!(matches!(
                preview(
                    &mut trial,
                    ids,
                    Transform {
                        anchor: p(0, 0),
                        destination: p(step, 0),
                        rotation: 0
                    },
                    true,
                    &mut conflicts
                ),
                Err(EngineError::ConnectivityChanged)
            ));
            assert!(conflicts.contains(&flag) && conflicts.contains(&wires[0]));
            let mut e = Engine::new(s.clone());
            let rev = e.revision();
            assert!(matches!(
                e.execute(rev, drag(ids, step, 0)),
                Err(EngineError::ConnectivityChanged)
            ));
            assert_eq!(e.revision(), rev);
            assert_eq!(e.snapshot(), &s);
        }
    }
}

#[test]
fn exact_inverse_requires_every_surviving_member_after_wire_cleanup() {
    let mut s = sheet();
    let a = wire(&mut s, p(0, 0), p(3, 0));
    let b = wire(&mut s, p(3, 0), p(9, 0));
    let c = label(&mut s, p(0, 0));
    for subset in [true, false] {
        let mut e = Engine::new(s.clone());
        let rev = e.revision();
        e.execute(rev, drag(&[a, b, c], 0, 4)).unwrap();
        let moved = e.snapshot();
        assert_eq!(moved.schematic.wires.len(), 1);
        let wire = moved.schematic.wires[0].id;
        assert!(e.execute(rev, drag(&[wire, c], 0, -4)).is_err());
        let tip = e.revision();
        for ids in [vec![a, b, c], vec![wire, c, Id::new_v4()]] {
            assert!(e.execute(tip, drag(&ids, 0, -4)).is_err());
            assert_eq!(e.revision(), tip);
        }
        if subset {
            e.execute(tip, drag(&[c], 0, -4)).unwrap();
            assert_ne!(e.snapshot().schematic.wires, s.schematic.wires);
        } else {
            e.execute(tip, drag(&[c, wire], 0, -4)).unwrap();
            assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
            assert_eq!(e.snapshot().schematic.labels, s.schematic.labels);
        }
    }
}

#[test]
fn slide_keeps_distant_handles_and_rejects_ambiguous_passive_flags() {
    use eda_engine::commands::move_schematic_wire_segment as slide;
    use eda_model::schematic::{PowerPort, PowerStyle};
    let mut s = sheet();
    let rail = wire(&mut s, p(0, 0), p(10, 0));
    s.schematic.wires[0]
        .vertices
        .extend([p(10, 5), p(13, 5), p(15, 5)]);
    wire(&mut s, p(5, 2), p(5, 8));
    label(&mut s, p(5, 0));
    s.schematic.labels[0].name = "PWR_FLAG".into();
    s.schematic.labels[0].power = Some(PowerPort {
        custom: None,
        mirrored: false,
        hide_name: false,
        style: PowerStyle::Flag,
        caption_rotation: None,
        caption_offset: None,
        rotation: 0,
    });
    let before = s.clone();
    assert_eq!(
        slide(&mut s, rail, 0, p(5, 3)),
        Err(EngineError::ConnectivityChanged)
    );
    assert_eq!(s, before);
    slide(&mut s, rail, 0, p(5, -2)).unwrap();
    assert_eq!(s.schematic.labels[0].position, p(5, -2));
    assert!(
        s.schematic.wires[0]
            .vertices
            .ends_with(&[p(10, 5), p(13, 5), p(15, 5)])
    );
    slide(&mut s, rail, 1, p(5, 0)).unwrap();
    assert_eq!(s, before);
}

#[test]
fn port_limits_deletion_and_print_follows_auto_tip() {
    use eda_model::schematic::PortFacing::*;
    let mut s = sheet();
    wire(&mut s, p(0, 0), p(10, 0));
    port(&mut s, p(4, 0), Auto);
    let spans = eda_engine::wire_edit::segments(&s, &s.schematic.wires[0]);
    assert_eq!(spans.len(), 2);
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::DeleteWireSegments {
            segments: vec![spans[0]],
        },
    )
    .unwrap();
    let s = e.snapshot();
    assert_eq!(s.schematic.wires[0].vertices, [p(4, 0), p(10, 0)]);
    let page = &s.schematic.sheets[0];
    assert_eq!(
        eda_engine::hierarchy::port_facing(s, page.id, &page.ports[0]),
        Right
    );
    let mut s = s.clone();
    s.schematic.sheets[0].page.appearance.font_percent = Some(150);
    s.schematic.sheets[0].ports[0].length = Some(10_000_000);
    for (dir, rotation) in [(Auto, 180), (Left, 0), (Up, 90), (Right, 180), (Down, 270)] {
        s.schematic.sheets[0].ports[0].facing = dir;
        let svg = &eda_engine::publishing::schematics(&s, &Default::default()).unwrap()[0].svg;
        assert!(
            svg.contains(&format!(
                "translate({} 0) rotate({rotation})",
                p(4, 0).x as f64 * 0.00000254
            )),
            "{dir:?}"
        );
        assert!(svg.contains("font-size=\"3\" fill=\"#") && svg.contains("25.4"));
    }
}

#[test]
fn placing_inline_vertex_at_bare_crossing_does_not_clean_unrelated_run() {
    let mut s = sheet();
    wire(&mut s, p(5, -2), p(5, 2));
    s.schematic.wires[0].vertices.insert(1, p(5, 0));
    let untouched = s.schematic.wires[0].clone();
    let sheet_id = s.schematic.sheets[0].id;
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::PlaceWire {
            sheet_id,
            vertices: [0, 5, 10]
                .into_iter()
                .map(|x| eda_engine::Coordinate {
                    x: p(x, 0).x.to_string(),
                    y: "0".into(),
                    unit: eda_model::Unit::Native,
                })
                .collect(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.wires[0], untouched);
    assert_eq!(
        e.snapshot().schematic.wires[1].vertices,
        [p(0, 0), p(10, 0)]
    );
    assert_eq!(connectivity::compile(e.snapshot()).len(), 2);
}

#[test]
fn inline_handles_on_either_run_do_not_pin_a_crossing() {
    use eda_model::schematic::PortFacing::Left;
    for handles in [1, 2, 3] {
        let mut s = sheet();
        let id = port(&mut s, p(24, 4), Left);
        wire(&mut s, p(0, 0), p(16, 0));
        s.schematic.wires[0].vertices.extend([p(16, 4), p(24, 4)]);
        wire(&mut s, p(8, -6), p(8, 8));
        for i in 0..2 {
            if handles & (1 << i) != 0 {
                s.schematic.wires[i].vertices.insert(1, p(8, 0));
            }
        }
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), move_port(id, p(28, 0))).unwrap();
        assert_eq!(
            e.snapshot().schematic.wires[0].vertices,
            [p(0, 0), p(28, 0)]
        );
        assert_eq!(e.snapshot().schematic.wires[1], s.schematic.wires[1]);
    }
}

#[test]
fn collapsing_leg_keeps_multiple_labels_clear_of_an_unjoined_crossing() {
    use eda_model::schematic::PortFacing::{Left, Right};
    let mut s = sheet();
    let a = port(&mut s, p(0, 0), Right);
    port(&mut s, p(24, 8), Left);
    wire(&mut s, p(0, 0), p(10, 0));
    s.schematic.wires[0].vertices.extend([p(10, 8), p(24, 8)]);
    wire(&mut s, p(12, 5), p(12, 11));
    let ids = [2, 6].map(|y| label(&mut s, p(10, y)));
    let mut e = Engine::new(s);
    e.execute(e.revision(), drag(&[a], 0, 8)).unwrap();
    let sch = &e.snapshot().schematic;
    assert_eq!(sch.wires[0].vertices, [p(0, 8), p(24, 8)]);
    assert_ne!(sch.labels[0].position, sch.labels[1].position);
    for (l, id) in sch.labels.iter().zip(ids) {
        assert_eq!(l.id, id);
        assert_eq!(l.position.y, p(0, 8).y);
        assert_ne!(l.position, p(12, 8));
    }
}

#[test]
fn interior_reshape_rolls_back_label_and_geometry_on_same_name_short() {
    let mut s = sheet();
    let id = wire(&mut s, p(0, 0), p(10, 0));
    s.schematic.wires[0].vertices.push(p(10, 10));
    label(&mut s, p(10, 0));
    wire(&mut s, p(14, 1), p(17, 1));
    label(&mut s, p(17, 1));
    s.schematic.labels[1].name = s.schematic.labels[0].name.clone();
    let before = s.clone();
    let path = eda_engine::commands::orthogonal_wire_vertex_path(
        &s.schematic.wires[0].vertices,
        1,
        p(14, 3),
    )
    .unwrap();
    assert_eq!(
        eda_engine::schematic_selection::reshape_wire(&mut s, id, path),
        Err(EngineError::ConnectivityChanged)
    );
    assert_eq!(s, before);
}

#[test]
fn a_label_on_a_joined_seam_travels_only_when_the_seam_is_free() {
    use eda_model::schematic::PortFacing::{Left, Right};
    for seam in [p(8, 0), p(8, 4)] {
        for mask in 0..4 {
            let mut s = sheet();
            let a = port(&mut s, p(0, 0), Right);
            port(&mut s, p(24, 8), Left);
            wire(&mut s, p(0, 0), p(8, 0));
            if seam != p(8, 0) {
                s.schematic.wires[0].vertices.push(seam);
            }
            wire(&mut s, seam, p(8, 8));
            s.schematic.wires[1].vertices.push(p(24, 8));
            for i in 0..2 {
                if mask & (1 << i) != 0 {
                    s.schematic.wires[i].vertices.reverse();
                }
            }
            let id = label(&mut s, seam);
            let mut fixed = s.clone();
            port(&mut fixed, seam, Right);
            let mut e = Engine::new(fixed);
            e.execute(e.revision(), drag(&[a], 0, 8)).unwrap();
            assert_eq!(e.snapshot().schematic.labels[0].position, seam);
            let mut e = Engine::new(s);
            e.execute(e.revision(), drag(&[a], 0, 8)).unwrap();
            let sch = &e.snapshot().schematic;
            assert_eq!(sch.wires.len(), 1);
            assert_eq!(sch.wires[0].vertices.len(), 2);
            assert_eq!(sch.labels[0].id, id);
            assert_eq!(sch.labels[0].position, p(8, 8));
        }
    }
}

#[test]
fn collapsing_multiple_labels_avoids_crossings_and_prior_riders() {
    use eda_model::schematic::PortFacing::{Left, Right};
    for n in [2, 5] {
        let mut s = sheet();
        let a = port(&mut s, p(0, 0), Right);
        port(&mut s, p(24, 8), Left);
        wire(&mut s, p(0, 0), p(12, 0));
        s.schematic.wires[0].vertices.extend([p(12, 8), p(24, 8)]);
        for i in 1..=n {
            label(&mut s, p(12, i));
            s.schematic.labels.last_mut().unwrap().name = "SIG".into();
        }
        if n == 2 {
            for x in [6, 18] {
                wire(&mut s, p(x, 6), p(x, 11));
            }
        }
        let mut e = Engine::new(s);
        e.execute(e.revision(), drag(&[a], 0, 8)).unwrap();
        let sch = &e.snapshot().schematic;
        assert_eq!(sch.wires[0].vertices, [p(0, 8), p(24, 8)]);
        let mut used = HashSet::new();
        for l in &sch.labels {
            assert!(used.insert(l.position));
            assert_eq!(l.position.y, p(0, 8).y);
            assert!(n != 2 || ![p(6, 8), p(18, 8)].contains(&l.position));
        }
        assert_eq!(used.len(), n as usize);
    }
}
