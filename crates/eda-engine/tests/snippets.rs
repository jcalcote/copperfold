use eda_engine::{
    Command, Engine, fixture,
    schematic_selection::{Block, Transform},
};
use eda_model::{Id, Point};
fn paste(block: Block, sheet_id: Id) -> Command {
    let anchor = block.anchor().unwrap();
    Command::PasteSchematicSelection {
        block: Box::new(block),
        sheet_id,
        transform: Transform {
            anchor,
            destination: Point::new(30_000_000, 30_000_000),
            rotation: 90,
        },
        reset_designators: true,
    }
}
#[test]
fn portable_block_reopens_offline_and_never_replaces_an_existing_definition() {
    let s = fixture::power_io();
    let r = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let wire = s.schematic.wires[0].id;
    let snippet = Block::snippet(&s, &[r.id, wire]).unwrap();
    let bytes = serde_json::to_vec(&snippet).unwrap();
    let snippet: Block = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(snippet.inventory(), Some((1, 1)));
    let mut t = fixture::empty_project("Other");
    let sheet = t.schematic.sheets[0].id;
    t.symbols.symbols.clear();
    t.footprints.footprints.clear();
    let mut e = Engine::new(t.clone());
    let result = e
        .execute(e.revision(), paste(snippet.clone(), sheet))
        .unwrap();
    assert_eq!(result.changed_document_ids.len(), 3);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let mut restored = eda_format::project_io::load_project(&path).unwrap();
    let copy = &restored.schematic.components[0];
    assert_eq!(copy.designator, "R?");
    assert_ne!(copy.id, r.id);
    assert_eq!(copy.sheet_id, sheet);
    assert_eq!(restored.schematic.bindings.len(), 2);
    assert_ne!(wire, restored.schematic.wires[0].id);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert!(e.snapshot().symbols.symbols.is_empty());
    assert!(e.snapshot().footprints.footprints.is_empty());
    assert!(e.snapshot().schematic.components.is_empty());
    let mut same = Engine::new(restored.clone());
    let second = same
        .execute(same.revision(), paste(snippet.clone(), sheet))
        .unwrap();
    assert_eq!(second.changed_document_ids.len(), 1);
    restored.symbols.symbols[0]
        .name
        .push_str(" changed locally");
    let mut other = Engine::new(restored.clone());
    assert!(
        other
            .execute(other.revision(), paste(snippet, sheet))
            .is_err()
    );
    assert_eq!(other.snapshot(), &restored);
}
