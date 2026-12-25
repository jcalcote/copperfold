use eda_engine::{
    Command, Engine,
    alignment::{Arrangement, Axis},
};
use eda_model::{Id, Point, ProjectState};
use std::path::Path;
fn board() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
#[test]
fn reference_alignment_grid_and_equal_gaps_form_one_undoable_edit() {
    let mut s = board();
    let mut parts = Vec::new();
    for (index, c) in s
        .pcb
        .components
        .iter_mut()
        .filter(|p| ["TP1", "TP2", "TP3"].contains(&p.designator.as_str()))
        .enumerate()
    {
        c.position = Point::new([0, 220, 600][index], [-213, 11, 105][index]);
        parts.push(c.id);
    }
    let mut a = Arrangement {
        document_id: s.pcb.id,
        component_ids: parts.clone(),
        reference: Some(parts[1]),
        horizontal: Axis::Space,
        vertical: Axis::Center,
        grid: 100,
        drag_copper: false,
    };
    let moves = a.preview(&s).unwrap();
    assert!(moves.iter().all(|m| m.after.y == 11));
    let mut xs: Vec<_> = moves.iter().map(|m| m.after.x).collect();
    xs.sort();
    assert_eq!(xs, [0, 300, 600]);
    let mut engine = Engine::new(s.clone());
    let r = engine
        .execute(
            engine.revision(),
            Command::ArrangeComponents {
                arrangement: a.clone(),
            },
        )
        .unwrap();
    assert_eq!(r.changed_document_ids, [s.pcb.id]);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: r.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.components, s.pcb.components);
    a.horizontal = Axis::Grid;
    a.vertical = Axis::Grid;
    assert!(
        a.preview(&s)
            .unwrap()
            .iter()
            .all(|m| m.after.x % 100 == 0 && m.after.y % 100 == 0)
    );
    a.component_ids.push(Id::new_v4());
    assert!(a.preview(&s).is_err());
}
#[test]
fn mixed_or_duplicate_selection_cannot_partially_move_objects() {
    let s = board();
    let id = s.schematic.components[0].id;
    let mut e = Engine::new(s.clone());
    for other in [s.pcb.components[0].id, id] {
        let a = Arrangement {
            document_id: s.schematic.id,
            component_ids: vec![id, other],
            reference: None,
            horizontal: Axis::Maximum,
            vertical: Axis::Minimum,
            grid: 100,
            drag_copper: true,
        };
        let rev = e.revision();
        assert!(
            e.execute(rev, Command::ArrangeComponents { arrangement: a })
                .is_err()
        );
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot(), &s);
    }
}

#[test]
fn board_edge_alignment_accounts_for_rotation_and_flipped_asymmetric_lands() {
    let mut s = board();
    let tp = s
        .pcb
        .components
        .iter()
        .find(|p| p.designator == "TP1")
        .unwrap()
        .footprint_id;
    let f = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == tp)
        .unwrap();
    f.legend.clear();
    f.pads.truncate(1);
    f.pads[0].position = Point::new(20, 30);
    f.pads[0].width = 100;
    f.pads[0].height = 40;
    let mut ids = Vec::new();
    for (name, position, rotation, bottom) in [
        ("TP1", Point::new(0, 0), 0, false),
        ("TP2", Point::new(300, 500), 90, true),
    ] {
        let c = s
            .pcb
            .components
            .iter_mut()
            .find(|c| c.designator == name)
            .unwrap();
        c.footprint_id = tp;
        c.position = position;
        c.rotation = rotation.into();
        c.bottom = bottom;
        ids.push(c.id);
    }
    // TP1 spans X [-30, 70], Y [10, 50]. TP2 spans X [250, 290], Y [430, 530].
    let a = Arrangement {
        document_id: s.pcb.id,
        component_ids: ids,
        reference: None,
        horizontal: Axis::Minimum,
        vertical: Axis::Maximum,
        grid: 1,
        drag_copper: false,
    };
    let moves = a.preview(&s).unwrap();
    assert_eq!(moves[0].after, Point::new(0, 480));
    assert_eq!(moves[1].after, Point::new(20, 500));
}

#[test]
fn u2_fallback_body_leaves_visible_leads_on_all_four_sides() {
    let state = board();
    let u2 = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap();
    let symbol = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == u2.symbol_id)
        .unwrap();
    let [min, _, max, _] = eda_engine::alignment::symbol_body_corners(symbol);
    for pin in &symbol.pins {
        let p = pin.position;
        let outside_x = p.x < min.x || p.x > max.x;
        let outside_y = p.y < min.y || p.y > max.y;
        assert_ne!(
            outside_x, outside_y,
            "U2-{} must project outside exactly one face",
            pin.number
        );
    }
}
