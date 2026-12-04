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
