use eda_engine::{Command, Engine, fixture, publishing::*};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Layer, ProjectState, stack::preset};
fn stack() -> ProjectState {
    let mut s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    s.pcb.board.stack = preset(4);
    s.pcb.board.copper_layers = 4;
    s
}
fn marked(s: &ProjectState) -> Drawing {
    let mut d = Drawing::new(s, "Private");
    let mut o = Object::new(Kind::Fabrication, [20., 30.]);
    o.film = Film::All;
    o.title.template = Some("Etch =ViewLayerName from =ViewSide".into());
    d.sheets[0].items.push(o);
    d
}
#[test]
fn repeated_views_and_links_are_local_to_each_copy() {
    let mut s = stack();
    s.pcb.board.stack.swap(1, 2);
    let mut d = marked(&s);
    let sh = &mut d.sheets[0];
    let mut detail = Object::new(Kind::Detail, [180., 25.]);
    detail
        .locate(&s, &sh.items[0], sh.items[0].center())
        .unwrap();
    let mut dim = Object::new(Kind::Horizontal, [70., 160.]);
    dim.view = Some(sh.items[0].id);
    dim.anchors = vec!["BL".into(), "BR".into()];
    let mut second = Object::new(Kind::Fabrication, [10., 155.]);
    second.film = Film::All;
    sh.items.extend([detail, dim, second]);
    let mut end = DrawingSheet::blank("Ordinary");
    end.size = [420., 297.];
    d.sheets.push(end);
    let bytes = d.template().unwrap();
    assert!(Drawing::from_template_layers(&s, &bytes, [false; 4]).is_err());
    let mut ids = std::collections::HashSet::new();
    for flags in [
        [true; 4],
        [true, false, false, false],
        [false, true, false, false],
        [true; 4],
    ] {
        let copy = Drawing::from_template_layers(&s, &bytes, flags).unwrap();
        let films = Film::choices(&s, flags);
        assert_eq!(
            copy.sheets.len(),
            1 + if flags[1] && flags[0] {
                10
            } else if flags[0] {
                4
            } else {
                2
            }
        );
        assert_eq!(copy.sheets.last().unwrap().size, [420., 297.]);
        assert!(ids.insert(copy.id));
        for (sh, film) in copy.sheets.iter().zip(films) {
            assert!(ids.insert(sh.id));
            for o in &sh.items {
                assert!(ids.insert(o.id));
            }
            for i in [0, 1, 3] {
                assert_eq!(sh.items[i].film, film);
            }
            for i in [1, 2] {
                assert_eq!(sh.items[i].view, Some(sh.items[0].id));
            }
            assert!(sh.items[1].projection.reference.is_none());
            assert_eq!(sh.items[2].anchors, ["BL", "BR"]);
        }
    }
    let mut broken = d.clone();
    broken.sheets[0].items[2].view = Some(Id::new_v4());
    assert!(Drawing::read_template(&broken.template().unwrap()).is_err());
    let mut table = Object::new(Kind::Bom, [10., 15.]);
    table.table_id = 1;
    table.rows = 2;
    d.sheets[0].items.push(table);
    let mut next = Object::new(Kind::Bom, [10., 15.]);
    next.table_id = 1;
    next.start = 2;
    d.sheets[1].items.push(next);
    assert!(Drawing::from_template(&s, &d.template().unwrap()).is_err());
    for o in &mut d.sheets[0].items {
        o.film = Film::Face;
    }
    let copy = Drawing::from_template_layers(&s, &d.template().unwrap(), [false; 4]).unwrap();
    assert_eq!(copy.sheets[1].items[0].start, 2);
    assert_eq!(
        copy.sheets[0].items[4].table_id,
        copy.sheets[1].items[0].table_id
    );
}
#[test]
fn explicit_source_independent_of_view_side_and_publication() {
    let mut s = stack();
    let d = marked(&s);
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("All · preview Top Layer"));
    assert!(pdf(&[p]).is_err());
    let mut copy = Drawing::from_template(&s, &d.template().unwrap()).unwrap();
    let pages = (0..10)
        .map(|i| copy.render(&s, i).unwrap())
        .collect::<Vec<_>>();
    assert!(pages[3].svg.contains("Etch Bottom Layer from Top"));
    assert!(pages[3].svg.contains("#265891"));
    for p in &pages[4..] {
        assert!(
            !p.svg.contains("#265891") && !p.svg.contains("#b02d29") && !p.svg.contains("<circle")
        );
    }
    assert!(pages[4].svg.contains("Top Solder Mask"));
    assert!(pages[5].svg.contains("Bottom Solder Mask"));
    for p in &pages {
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    }
    pdf(&pages).unwrap();
    copy.sheets[3].items[0].bottom = true;
    let flipped = copy.render(&s, 3).unwrap();
    assert!(
        flipped.svg.contains("Etch Bottom Layer from Bottom") && flipped.svg.contains("#265891")
    );
    let mask = &copy.sheets[4].items[0];
    assert!(
        features(&s)
            .iter()
            .all(|f| f.target(mask, Kind::Diameter).is_none())
    );
    s.pcb.board.stack.swap(1, 2);
    s.pcb.board.stack[2].name = "New foil {Page}".into();
    assert!(copy.stale(&s));
    copy.refresh(&s);
    assert!(
        copy.render(&s, 1)
            .unwrap()
            .svg
            .contains("Etch New foil {Page} from Top")
    );
    assert!(Drawing::from_template(&s, &copy.template().unwrap()).is_err());
    s.pcb.board.stack = preset(2);
    s.pcb.board.copper_layers = 2;
    copy.refresh(&s);
    assert!(copy.stale(&s));
    let missing = copy.render(&s, 1).unwrap();
    assert!(missing.warnings.iter().any(|v| v.contains("Missing")));
    assert!(pdf(&[missing]).is_err());
}
#[test]
fn bound_foil_cannot_be_recycled_and_sibling_selection_survives() {
    let mut e = Engine::new(fixture::power_io());
    e.execute(e.revision(), Command::SetStack { stack: preset(4) })
        .unwrap();
    let s = e.snapshot();
    let sibling = Drawing::new(s, "Original");
    let mut book = Book {
        drawing_pdf: true,
        documents: vec![sibling.clone()],
        ..Default::default()
    };
    book.drawing_output.selected.push(sibling.id);
    let copy = Drawing::from_template(s, &marked(s).template().unwrap()).unwrap();
    assert_eq!(copy.sheets[1].items[0].film, Film::Copper(Layer::Inner(1)));
    book.documents.push(copy);
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )
    .unwrap();
    let err = e
        .execute(e.revision(), Command::SetStack { stack: preset(2) })
        .unwrap_err();
    assert!(err.to_string().contains("Change Layer"), "{err}");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Destination.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let saved = load_project(&path).unwrap();
    assert_eq!(Book::read(&saved).unwrap(), book);
}
#[test]
fn oversized_or_unsafe_template_is_rejected() {
    let s = stack();
    let mut d = marked(&s);
    for _ in 0..25 {
        d.sheets.push(marked(&s).sheets.remove(0));
    }
    assert!(Drawing::from_template(&s, &d.template().unwrap()).is_err());
    let mut p = Object::new(Kind::Picture, [10., 20.]);
    p.graphic.png = "not PNG".into();
    d.sheets[0].items.push(p);
    assert!(Drawing::read_template(&d.template().unwrap()).is_err());
}
