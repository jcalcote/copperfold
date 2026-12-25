use eda_engine::{Command, Engine, checks, connectivity, eco};
use eda_model::{
    Point,
    schematic::{DrawingKind, SheetGraphic, SymbolText, TextAnchor},
};
#[test]
fn decorative_shapes_cross_wires_without_changing_the_design() {
    let s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let sheet_id = s.schematic.sheets[0].id;
    let start = s.schematic.wires[0].vertices[0];
    let notes = vec![SymbolText {
        sheet: None,
        value: "Power stage".into(),
        spans: vec![],
        position: start,
        height: 1_000_000,
        rotation: 90,
        bold: true,
        italic: false,
        horizontal: TextAnchor::Start,
        vertical: TextAnchor::Center,
    }];
    let graphics: Vec<_> = [
        DrawingKind::Line,
        DrawingKind::Rectangle,
        DrawingKind::Ellipse,
    ]
    .into_iter()
    .map(|kind| SheetGraphic {
        kind,
        start,
        end: Point::new(start.x + 1000000, start.y + 2000000),
        width_um: 250,
        color: [21, 43, 91],
        ..Default::default()
    })
    .collect();
    let mut e = Engine::new(s.clone());
    let mut bad = graphics[0].clone();
    bad.end = start;
    assert!(
        e.execute(
            e.revision(),
            Command::SetSheetDrawing {
                sheet_id,
                notes: notes.clone(),
                graphics: vec![bad]
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    let tx = e
        .execute(
            e.revision(),
            Command::SetSheetDrawing {
                sheet_id,
                notes: notes.clone(),
                graphics: graphics.clone(),
            },
        )
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draw.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let copy = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(copy.schematic.sheets[0].notes, notes);
    assert_eq!(copy.schematic.sheets[0].graphics, graphics);
    assert_eq!(connectivity::compile(&copy), connectivity::compile(&s));
    assert_eq!(checks::erc(&copy), checks::erc(&s));
    assert!(eco::propose(&copy, e.revision()).rows.is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    let mut expected = s.schematic;
    assert!(e.snapshot().schematic.revision > expected.revision);
    expected.revision = e.snapshot().schematic.revision;
    assert_eq!(e.snapshot().schematic, expected);
}
