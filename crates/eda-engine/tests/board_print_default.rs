//! Z02-DL regression tests for unprofiled PCB composite copper defaults.
//! Contract: docs/specs/retro-z02-board.md#default-copper-layer-amendment-z02-dl
use eda_engine::{
    Command, Engine, fixture,
    publishing::{self, Book, Color, Print, default_board_print, layer_color, pages, pdf, preview},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Layer, Net, OutputJob, Point, ProjectState, Track, Via, stack};

const BOTTOM_LAYERS: [&str; 4] = [
    "bottom_copper",
    "top_copper",
    "top_silkscreen",
    "board_outline",
];

fn mm(x: i64, y: i64) -> Point {
    Point::new(x * 393701, y * 393701)
}

fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn add_net(s: &mut ProjectState, name: &str) -> Id {
    let id = Id::new_v4();
    s.pcb.nets.push(Net {
        id,
        color: Default::default(),
        member_pad_ids: vec![],
        preserve_loops: false,
        name: name.into(),
    });
    id
}

fn track(net_id: Id, layer: Layer, from: (i64, i64), to: (i64, i64), width_mm: i64) -> Track {
    Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id,
        layer,
        width: width_mm * 393701,
        vertices: vec![mm(from.0, from.1), mm(to.0, to.1)],
    }
}

/// Bottom-only routed board (plus a far away via land on top copper so an
/// explicit top-only profile is non-blank). Track midpoint (10,10) is hole-free.
fn bottom_routed() -> ProjectState {
    let mut s = fixture::empty_project("DefaultCopper");
    s.pcb.board.outline = vec![mm(0, 0), mm(30, 0), mm(30, 20), mm(0, 20)];
    s.pcb.board.stack = stack::preset(2);
    let net_id = add_net(&mut s, "GND");
    s.pcb.tracks = vec![track(net_id, Layer::BottomCopper, (2, 10), (20, 10), 1)];
    s.pcb.vias = vec![Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: Id::new_v4(),
        net_id,
        layer_mask: 3,
        position: mm(26, 16),
        diameter: 700000,
        drill: 240000,
        tented: [false; 2],
        testpoints: [false; 4],
        locked: false,
        micro: None,
    }];
    s
}

/// Sample a board coordinate (mm from top-left outline corner) on an A4
/// landscape 1:1 page (`default_board_print` layout) rendered at 2970 px wide
/// (10 px/mm). Outline is 30 x 20 mm at (0,0), so origin offset on the
/// 297 x 210 mm page is ((297-30)/2, (210-20)/2) = (133.5, 95).
fn sample_a4(page: &publishing::Page, x_mm: f64, y_mm: f64) -> [u8; 3] {
    assert_eq!(page.size, [297., 210.]);
    let (w, h, data) = preview(page, 2970).unwrap();
    let (w, h) = (w as usize, h as usize);
    let px = ((133.5 + x_mm) * 10.).round() as usize;
    let py = ((95. + (20. - y_mm)) * 10.).round() as usize;
    assert!(px < w && py < h);
    let i = 4 * (py * w + px);
    data[i..i + 3].try_into().unwrap()
}

#[test]
fn bottom_only_board_default_includes_bottom_copper_and_preserves_explicit_profiles() {
    let s = bottom_routed();
    let snapshot = s.clone();
    let profile = default_board_print(&s);
    assert_eq!(profile.layers, BOTTOM_LAYERS.map(str::to_owned).to_vec());
    assert_eq!(profile.paper, Some([297., 210.]));
    assert_eq!(profile.margin, 8.);
    assert_eq!(profile.scale, Some(1.));
    assert!(!profile.mirror && profile.holes);
    assert_eq!(profile.color, Color::Color);
    assert!(profile.layer_colors.is_empty());
    assert!(OutputJob::valid_layers(&profile.layers));

    let book = Book::read(&s).unwrap();
    assert_eq!(book, Book::default());
    assert_eq!(book.effective_board_print(&s), profile);

    let rendered = pages(&s, "pcb", &profile).unwrap();
    let bottom_hex = hex(layer_color("bottom_copper"));
    assert_eq!(bottom_hex, "#265891");
    assert_eq!(layer_color("top_copper"), [176, 45, 41]);
    assert_eq!(layer_color("bottom_copper"), [38, 88, 145]);
    assert!(rendered[0].svg.contains(&bottom_hex));
    assert_eq!(
        sample_a4(&rendered[0], 10., 10.),
        layer_color("bottom_copper")
    );
    let bytes = pdf(&rendered).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    assert!(bytes.windows(5).any(|w| w == b"%%EOF"));

    // Explicit top-only profile omits the bottom track and still renders (via land).
    let top_only: Print = serde_json::from_str(r#"{"layers":["top_copper"]}"#).unwrap();
    let top_rendered = pages(&s, "pcb", &top_only).unwrap();
    assert!(!top_rendered[0].svg.contains(&bottom_hex));
    assert_ne!(
        sample_a4(&top_rendered[0], 10., 10.),
        layer_color("bottom_copper")
    );

    // Pure function must not touch project state, Book::read or defaults.
    assert_eq!(s, snapshot);
    assert_eq!(Book::read(&s).unwrap(), Book::default());
}

#[test]
fn top_only_board_default_keeps_top_copper() {
    let mut s = fixture::empty_project("TopCopperOnly");
    s.pcb.board.outline = vec![mm(0, 0), mm(30, 0), mm(30, 20), mm(0, 20)];
    s.pcb.board.stack = stack::preset(2);
    let net_id = add_net(&mut s, "VCC");
    s.pcb.tracks = vec![track(net_id, Layer::TopCopper, (2, 6), (20, 6), 1)];
    let p = default_board_print(&s);
    assert_eq!(p.layers, BOTTOM_LAYERS.map(str::to_owned).to_vec());
    let rendered = pages(&s, "pcb", &p).unwrap();
    let top_hex = hex(layer_color("top_copper"));
    assert!(rendered[0].svg.contains(&top_hex));
    assert_eq!(sample_a4(&rendered[0], 10., 6.), layer_color("top_copper"));
}

#[test]
fn two_sided_crossing_paints_top_after_bottom_and_reversed_profile_flips() {
    let mut s = fixture::empty_project("Crossing");
    s.pcb.board.outline = vec![mm(0, 0), mm(30, 0), mm(30, 20), mm(0, 20)];
    s.pcb.board.stack = stack::preset(2);
    let net_id = add_net(&mut s, "SIG");
    s.pcb.tracks = vec![
        track(net_id, Layer::BottomCopper, (2, 10), (28, 10), 1),
        track(net_id, Layer::TopCopper, (10, 2), (10, 18), 1),
    ];
    let p = default_board_print(&s);
    let page = &pages(&s, "pcb", &p).unwrap()[0];
    assert_eq!(sample_a4(page, 5., 10.), layer_color("bottom_copper"));
    assert_eq!(sample_a4(page, 10., 14.), layer_color("top_copper"));
    assert_eq!(sample_a4(page, 10., 10.), layer_color("top_copper"));

    let reversed = Print {
        layers: vec!["top_copper".into(), "bottom_copper".into()],
        paper: Some([297., 210.]),
        scale: Some(1.),
        ..Book::default().board
    };
    let rev_page = &pages(&s, "pcb", &reversed).unwrap()[0];
    assert_eq!(sample_a4(rev_page, 10., 10.), layer_color("bottom_copper"));
}

#[test]
fn multilayer_and_physical_inner_order() {
    let mut s = bottom_routed();
    s.pcb.board.stack = stack::preset(4);
    let p = default_board_print(&s);
    let expected4 = [
        "bottom_copper",
        "inner_2_copper",
        "inner_1_copper",
        "top_copper",
        "top_silkscreen",
        "board_outline",
    ];
    assert_eq!(p.layers, expected4.map(str::to_owned).to_vec());
    assert!(OutputJob::valid_layers(&p.layers));
    assert_eq!(
        p.layers
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        6
    );
    assert!(pages(&s, "pcb", &p).is_ok());

    // Physical bottom-to-top row order, NOT numeric inner suffix sorting.
    s.pcb.board.stack.swap(1, 2);
    let swapped = default_board_print(&s);
    assert_eq!(
        swapped.layers,
        [
            "bottom_copper",
            "inner_1_copper",
            "inner_2_copper",
            "top_copper",
            "top_silkscreen",
            "board_outline",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    assert!(pages(&s, "pcb", &swapped).is_ok());

    // Legacy empty stack falls back to the 2-layer stackup.
    s.pcb.board.stack = vec![];
    assert_eq!(
        default_board_print(&s).layers,
        BOTTOM_LAYERS.map(str::to_owned).to_vec()
    );
}

#[test]
fn customized_job_profile_and_non_layer_fields_preserved_on_save_reopen() {
    let s = bottom_routed();
    let dir = tempfile::tempdir().unwrap();
    let path_a = dir.path().join("job_a.edaproj");
    let path_b = dir.path().join("job_b.edaproj");

    // Case A: explicitly customized job layers are returned verbatim.
    let mut book = Book::default();
    book.board.layers = vec!["bottom_copper".into()];
    book.board.mirror = true;
    book.board.paper = Some([210., 297.]);
    book.board.margin = 14.;
    let mut e = Engine::new(s.clone());
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )
    .unwrap();
    save_all(&path_a, e.snapshot()).unwrap();
    let reopened = load_project(&path_a).unwrap();
    let read = Book::read(&reopened).unwrap();
    assert_eq!(read, book);
    assert_eq!(read.effective_board_print(&reopened), book.board);

    // Case B: uncustomized layer list is replaced, every other field survives
    // (including a custom layer_colors swatch for the newly added bottom copper).
    let mut book_b = Book::default();
    book_b.board.mirror = true;
    book_b.board.margin = 12.;
    book_b.board.paper = Some([297., 210.]);
    book_b.board.scale = None;
    book_b
        .board
        .layer_colors
        .insert("bottom_copper".into(), [12, 34, 56]);
    let mut e_b = Engine::new(s.clone());
    e_b.execute(
        e_b.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book_b),
        },
    )
    .unwrap();
    save_all(&path_b, e_b.snapshot()).unwrap();
    let reopened_b = load_project(&path_b).unwrap();
    let eff = Book::read(&reopened_b)
        .unwrap()
        .effective_board_print(&reopened_b);
    assert_eq!(eff.layers, BOTTOM_LAYERS.map(str::to_owned).to_vec());
    assert!(eff.mirror);
    assert_eq!(eff.margin, 12.);
    assert_eq!(eff.scale, None);
    assert_eq!(eff.layer_colors.get("bottom_copper"), Some(&[12, 34, 56]));
    let page = pages(&reopened_b, "pcb", &eff).unwrap();
    assert!(page[0].svg.contains(&hex([12, 34, 56])));
}

#[test]
fn defaults_and_explicit_json_serde_semantics_stay_invariant() {
    let s = bottom_routed();
    assert_eq!(
        Print::default().layers,
        ["top_copper", "top_silkscreen", "board_outline"]
            .map(str::to_owned)
            .to_vec()
    );
    assert_eq!(Book::default().board.layers, Print::default().layers);

    let from_empty_json: Print = serde_json::from_str("{}").unwrap();
    assert_eq!(from_empty_json, Print::default());
    // pages() itself does not substitute stack layers on a legacy profile.
    let legacy_pages = pages(&s, "pcb", &from_empty_json).unwrap();
    assert!(!legacy_pages[0].svg.contains("#265891"));

    let empty_layers: Print = serde_json::from_str(r#"{"layers":[]}"#).unwrap();
    let err = match pages(&s, "pcb", &empty_layers) {
        Ok(_) => panic!("explicit empty layers must fail"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("Select one or more layers"), "{err}");
}
