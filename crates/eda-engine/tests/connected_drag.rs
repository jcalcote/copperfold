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
        style: PowerStyle::Flag,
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
