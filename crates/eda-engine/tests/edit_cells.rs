use eda_engine::{
    Command, Engine,
    commands::cells::{Edit, Field::*},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, ProjectState};
fn fixture() -> ProjectState {
    load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn batch(document_id: Id, edits: Vec<Edit>) -> Command {
    Command::EditCells { document_id, edits }
}
fn cell(id: Id, field: eda_engine::commands::cells::Field, value: &str) -> Edit {
    Edit {
        id,
        field,
        value: value.into(),
    }
}
#[test]
fn swap_references_and_change_two_values_once() {
    let s = fixture();
    let doc = s.schematic.id;
    let part = |name: &str| {
        s.schematic
            .components
            .iter()
            .find(|p| p.designator == name)
            .unwrap()
    };
    let (a, b) = (part("C1").id, part("C3").id);
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    for edits in [
        vec![cell(a, Value, "new"), cell(b, Designator, "c2")],
        vec![cell(a, Value, "new"), cell(a, Value, "same")],
        vec![cell(a, Value, "new"), cell(Id::new_v4(), Value, "missing")],
        vec![
            cell(a, Value, "new"),
            cell(s.pcb.tracks[0].id, Width, "0.3"),
        ],
        vec![cell(a, Value, "new"), cell(b, Name, "wrong field")],
    ] {
        assert!(e.execute(rev, batch(doc, edits)).is_err());
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot(), &s);
    }
    let unchanged = e
        .execute(rev, batch(doc, vec![cell(a, Value, &part("C1").value)]))
        .unwrap();
    assert!(unchanged.transaction_id.is_none());
    let change = batch(
        doc,
        vec![
            cell(a, Value, "10n"),
            cell(a, Designator, "C3"),
            cell(b, Value, "12n"),
            cell(b, Designator, "C1"),
        ],
    );
    let done = e.execute(rev, change.clone()).unwrap();
    assert!(e.execute(rev, change).is_err());
    assert_eq!(done.changed_object_ids.len(), 2);
    let after = e.snapshot().clone();
    for part in &after.schematic.components {
        if part.id == a {
            assert_eq!((&*part.designator, &*part.value), ("C3", "10n"));
        } else if part.id == b {
            assert_eq!((&*part.designator, &*part.value), ("C1", "12n"));
        } else {
            assert!(s.schematic.components.contains(part));
        }
    }
    let transaction_id = done.transaction_id.unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().schematic.components, s.schematic.components);
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(
        e.snapshot().schematic.components,
        after.schematic.components
    );
}
#[test]
fn width_precision_locks_and_saved_geometry() {
    let mut s = fixture();
    let (a, b) = (s.pcb.tracks[0].id, s.pcb.tracks[1].id);
    let cmd = batch(
        s.pcb.id,
        vec![cell(a, Width, "0.2254"), cell(b, Width, "0.3254")],
    );
    s.pcb.tracks[1].locked = true;
    let mut locked = Engine::new(s.clone());
    assert!(locked.execute(locked.revision(), cmd.clone()).is_err());
    assert_eq!(locked.snapshot(), &s);
    s.pcb.tracks[1].locked = false;
    let mut e = Engine::new(s.clone());
    let done = e.execute(e.revision(), cmd).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("power_io.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let saved = load_project(&file).unwrap();
    for (i, track) in saved.pcb.tracks.iter().enumerate() {
        assert_eq!(track.vertices, s.pcb.tracks[i].vertices);
        if i < 2 {
            assert_eq!(track.width_nm, Some(225400 + i as i64 * 100000));
        } else {
            assert_eq!(track, &s.pcb.tracks[i]);
        }
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: done.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
}
#[test]
fn reject_incomplete_multipart_locked_and_invalid_signal() {
    let mut s = fixture();
    let doc = s.schematic.id;
    let a = s.schematic.components[0].id;
    let b = s.schematic.components[1].id;
    s.schematic.components[0].package_id = Some(a);
    s.schematic.components[1].package_id = Some(a);
    let mut e = Engine::new(s.clone());
    for edits in [
        vec![cell(a, Value, "new")],
        vec![cell(a, Value, "new"), cell(b, Value, "other")],
    ] {
        assert!(e.execute(e.revision(), batch(doc, edits)).is_err());
        assert_eq!(e.snapshot(), &s);
    }
    s.schematic.components[0].part_options.lock_designator = true;
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(
            e.revision(),
            batch(
                doc,
                vec![cell(a, Designator, "R20"), cell(b, Designator, "R20")]
            )
        )
        .is_err()
    );
    let mut s = fixture();
    let label = &mut s.schematic.labels[0];
    label.power = None;
    let id = label.id;
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(e.revision(), batch(doc, vec![cell(id, Name, "")]))
            .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    e.execute(
        e.revision(),
        batch(doc, vec![cell(id, Name, "YPort32x_Out[31..0]")]),
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.labels[0].name, "YPort32x_Out[31..0]");
}
