use eda_engine::{Command, Engine, export, fixture, publishing::*};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, ProjectState, pcb::MountingHole};
fn routed() -> ProjectState {
    load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
#[test]
fn physical_pages_and_no_overwrite() {
    let s = routed();
    let pages = schematics(&s, &Print::default()).unwrap();
    assert_eq!(pages.len(), 1);
    assert!(pages[0].svg.contains("TP4"));
    let (w, h, data) = preview(&pages[0], 800).unwrap();
    assert_eq!(w, 800);
    assert!(h > 200);
    assert!(
        data.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 128 && px[3] > 200)
            .count()
            > 100
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.pdf");
    save_pdf(&pages, &file).unwrap();
    assert!(save_pdf(&pages, &file).is_err());
    let raw = std::fs::read(file).unwrap();
    assert!(raw.starts_with(b"%PDF"));
    assert!(String::from_utf8_lossy(&raw).contains("/Outlines"));
    let mut print = Print {
        scale: Some(1.),
        paper: Some([25., 25.]),
        ..Default::default()
    };
    assert!(schematics(&s, &print).is_err());
    assert!(eda_engine::publishing::pages(&s, "pcb", &print).is_err());
    print.paper = Some([297., 210.]);
    let a = eda_engine::publishing::pages(&s, "pcb", &print).unwrap();
    print.mirror = true;
    let b = eda_engine::publishing::pages(&s, "pcb", &print).unwrap();
    assert_ne!(a[0].svg, b[0].svg);
}
#[test]
fn linked_drawing_job_undo_and_reopen() {
    let s = routed();
    let b = Book {
        documents: vec![Drawing::standard(&s)],
        drawing_pdf: true,
        schematic_pdf: true,
        board_pdf: true,
        ..Default::default()
    };
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(b),
            },
        )
        .unwrap();
    assert_eq!(tx.changed_document_ids, [s.output_job.id]);
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("power.edaproj");
    save_all(&f, e.snapshot()).unwrap();
    let restored = load_project(&f).unwrap();
    let read = Book::read(&restored).unwrap();
    assert_eq!(read, b);
    assert!(!read.documents[0].stale(&restored));
    let output = dir.path().join("cam");
    let manifest = export::generate(&restored, e.revision(), &output).unwrap();
    for file in ["Schematics.pdf", "PCB.pdf", "Drawings.pdf"] {
        assert!(manifest.files.iter().any(|f| f.path == file));
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(Book::read(e.snapshot()).unwrap(), Book::default());
}
#[test]
fn drilled_targets_follow_moves_and_break_on_removal() {
    let mut s = routed();
    let id = Id::new_v4();
    let start = s.pcb.board.outline[0];
    s.pcb.board.mounting_holes.push(MountingHole {
        id,
        position: Point::new(start.x + 1000000, start.y + 1000000),
        diameter: 1000000,
        mask_open: [false, false],
    });
    let mut d = Drawing::standard(&s);
    let mut dim = Object::new(Kind::Diameter, [75., 90.]);
    dim.view = Some(d.sheets[0].items[0].id);
    dim.anchors.push(id.to_string());
    d.sheets[0].items.push(dim);
    let first = d.render(&s, 0).unwrap();
    assert!(first.svg.contains("Ø2.540"), "{:?}", first.warnings);
    s.pcb.board.mounting_holes.last_mut().unwrap().diameter = 1500000;
    assert!(d.stale(&s));
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.refresh(&s);
    let second = d.render(&s, 0).unwrap();
    assert!(second.svg.contains("Ø3.810"));
    assert!(second.warnings.is_empty());
    s.pcb.board.mounting_holes.pop();
    d.refresh(&s);
    let broken = d.render(&s, 0).unwrap();
    assert!(broken.svg.contains("Broken reference"));
    assert!(pdf(&[broken]).is_err());
}
#[test]
fn stale_job_does_not_publish_partial_package() {
    let s = routed();
    let mut d = Drawing::standard(&s);
    d.source.clear();
    let mut e = Engine::new(s);
    let b = Book {
        documents: vec![d],
        drawing_pdf: true,
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(b),
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("cam");
    assert!(export::generate(e.snapshot(), e.revision(), &output).is_err());
    assert!(!output.exists());
    assert!(
        Book::read(&fixture::empty_project("Empty"))
            .unwrap()
            .documents
            .is_empty()
    );
}
#[test]
fn template_rebinds_geometry_and_requires_new_part_targets() {
    let s = routed();
    let mut d = Drawing::standard(&s);
    d.author = "private author".into();
    d.fields.insert("Company".into(), "private value".into());
    let id = s.pcb.components[0].id.to_string();
    let mut annotation = Object::new(Kind::Balloon, [60., 60.]);
    annotation.view = Some(d.sheets[0].items[0].id);
    annotation.anchors = vec![id.clone()];
    d.sheets[0].items.push(annotation);
    let bytes = d.template().unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(!text.contains("private") && !text.contains(&id) && !text.contains(&d.source));
    let mut restored = Drawing::from_template(&s, &bytes).unwrap();
    assert!(pdf(&[restored.render(&s, 0).unwrap()]).is_err());
    restored.sheets[0].items.last_mut().unwrap().anchors[0] = id;
    let p = restored.render(&s, 0).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(pdf(&[p]).is_ok());
}
#[test]
fn view_gallery_and_associative_measurements() {
    let s = routed();
    let mut d = Drawing::new(&s, "Views");
    for k in Kind::ALL.into_iter().filter(|k| k.targets() == 0) {
        let mut o = Object::new(k, [15., 25.]);
        o.size = [256., 150.];
        d.sheets[0].items = vec![o];
        let p = d.render(&s, 0).unwrap();
        assert!(p.warnings.is_empty(), "{k:?} {:?}", p.warnings);
        assert!(pdf(&[p]).is_ok(), "{k:?}");
    }
    let mut view = Object::new(Kind::Profile, [15., 25.]);
    view.bottom = true;
    let f = features(&s);
    assert!(f[0].on_view(&s, &view).unwrap()[0] > f[1].on_view(&s, &view).unwrap()[0]);
    d.sheets[0].items = vec![view.clone()];
    for k in [
        Kind::Angular,
        Kind::Aligned,
        Kind::Ordinate,
        Kind::Center,
        Kind::Leader,
    ] {
        let mut o = Object::new(k, [84., 100.]);
        o.view = Some(view.id);
        o.anchors = ["TL", "TR", "BL"]
            .into_iter()
            .take(k.targets())
            .map(String::from)
            .collect();
        d.sheets[0].items.push(o);
    }
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("90.00°"));
    assert!(p.warnings.is_empty());
}

#[path = "support/controller.rs"]
mod controller;
#[test]
fn lazy_preview_matches_export_even_in_custom_order() {
    let s = controller::build();
    let mut profile = Print::default();
    for _ in 0..2 {
        let pages = schematics(&s, &profile).unwrap();
        for (i, p) in pages.iter().enumerate() {
            assert_eq!(schematic_page(&s, &profile, i).unwrap().svg, p.svg);
        }
        assert!(schematic_page(&s, &profile, pages.len()).is_err());
        profile.sheets = s
            .schematic
            .sheets
            .iter()
            .rev()
            .take(3)
            .map(|sh| sh.id)
            .collect();
    }
}
