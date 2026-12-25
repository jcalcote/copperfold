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

#[test]
fn image_revision_round_trip_and_safe_replacement() -> anyhow::Result<()> {
    use eda_engine::{publishing, queries};
    use eda_format::model_codec::{decode_schematic, encode_schematic};
    use eda_model::schematic::SheetImage;
    let state = eda_engine::fixture::power_io();
    let doc = state.schematic.id;
    let sheet_id = state.schematic.sheets[0].id;
    let mut engine = Engine::new(state.clone());
    let (pic, _) = SheetImage::read("pair.ppm".into(), b"P6\n2 1\n255\n\xff\0\0\0\xff\0")?;
    let g = SheetGraphic {
        kind: DrawingKind::Image,
        start: Point::default(),
        end: Point::new(7874016, 7874016),
        width_um: 200,
        image: Some(Box::new(pic.clone())),
        ..Default::default()
    };
    let (_, [w, h]) = pic.placement(&g);
    assert!((w - 20.).abs() < 1e-5 && (h - 10.).abs() < 1e-5);
    let set = |graphics| Command::SetSheetDrawing {
        sheet_id,
        notes: vec![],
        graphics,
    };
    let rev = engine.revision();
    engine.execute(rev, set(vec![g.clone()]))?;
    let current = engine.snapshot();
    let mut encoded = encode_schematic(&current.schematic)?;
    assert_eq!(decode_schematic(&encoded)?, current.schematic);
    let field = encoded
        .streams
        .get_mut("Main")
        .unwrap()
        .iter_mut()
        .flat_map(|r| &mut r.fields)
        .find(|f| f.id == 33)
        .unwrap();
    assert!(field.required);
    field.required = false;
    assert!(decode_schematic(&encoded).is_err());
    let result = queries::document_get(current, doc).unwrap();
    let object = queries::object_get(current, pic.id).unwrap();
    assert!(!serde_json::to_string(&object)?.contains(pic.data.as_deref().unwrap()));
    assert!(!result.to_string().contains(pic.data.as_deref().unwrap()));
    let mut redacted: SheetGraphic =
        serde_json::from_value(result["sheets"][0]["graphics"][0].clone())?;
    redacted.image.as_mut().unwrap().linked = false;
    assert!(engine.execute(rev, set(vec![redacted.clone()])).is_err());
    engine.execute(engine.revision(), set(vec![redacted]))?;
    let previous = engine.snapshot().schematic.sheets[0].graphics[0].clone();
    let old = previous.image.as_ref().unwrap();
    assert_eq!(old.data, pic.data);
    let (_, [w, h]) = old.placement(&previous);
    assert_eq!(w, h);
    let saved = engine.revision();
    assert!(
        engine
            .execute(saved, set(vec![g.clone(), g.clone()]))
            .is_err()
    );
    let mut corrupt = g.clone();
    corrupt.image.as_mut().unwrap().data = Some("****".into());
    assert!(engine.execute(saved, set(vec![corrupt])).is_err());
    assert_eq!(engine.revision(), saved);
    let (mut replacement, _) =
        SheetImage::read("portrait.ppm".into(), b"P6\n1 2\n255\n\xff\0\0\0\xff\0")?;
    replacement.id = pic.id;
    let (_, [w, h]) = replacement.placement(&g);
    assert!((h - 20.).abs() < 1e-5 && (w - 10.).abs() < 1e-5);
    let transaction = engine.execute(
        saved,
        set(vec![SheetGraphic {
            image: Some(Box::new(replacement)),
            ..g
        }]),
    )?;
    assert!(
        publishing::schematics(engine.snapshot(), &Default::default())?[0]
            .svg
            .contains("data:image/png;base64,")
    );
    assert_eq!(
        connectivity::compile(engine.snapshot()),
        connectivity::compile(&state)
    );
    engine.execute(
        engine.revision(),
        Command::Undo {
            transaction_id: transaction.transaction_id.unwrap(),
        },
    )?;
    assert_eq!(engine.snapshot().schematic.sheets[0].graphics[0], previous);
    Ok(())
}
