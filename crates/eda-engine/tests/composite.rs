use eda_engine::{
    fixture,
    publishing::{self, Book, Color, Print, pages, preview},
};
use eda_model::{
    Id, Layer, Net, Point, ProjectState, Track, Via,
    pcb::{Polygon, Zone},
};

const TOP: &str = "top_copper";
const BOTTOM: &str = "bottom_copper";
fn mm(x: i64, y: i64) -> Point {
    Point::new(x * 393701, y * 393701)
}
fn rect(a: i64, b: i64, c: i64, d: i64) -> Vec<Point> {
    vec![mm(a, b), mm(c, b), mm(c, d), mm(a, d)]
}
fn board() -> ProjectState {
    let mut s = fixture::empty_project("Composite");
    let b = &mut s.pcb;
    b.board.outline = rect(0, 0, 30, 20);
    b.board.stack = eda_model::stack::preset(4);
    let net_id = Id::new_v4();
    b.nets = vec![Net {
        id: net_id,
        color: Default::default(),
        member_pad_ids: vec![],
        preserve_loops: false,
        name: "GND".into(),
    }];
    b.tracks = vec![Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id,
        layer: Layer::BottomCopper,
        width: 800000,
        vertices: vec![mm(2, 7), mm(27, 7)],
    }];
    b.vias = vec![Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: Id::new_v4(),
        net_id,
        layer_mask: 5,
        position: mm(9, 7),
        diameter: 700000,
        drill: 240000,
        tented: [false; 2],
        testpoints: [false; 4],
        locked: false,
        micro: None,
    }];
    s
}
fn setup(layers: &[&str]) -> Print {
    Print {
        layers: layers.iter().map(|s| s.to_string()).collect(),
        paper: Some([50., 40.]),
        ..Book::default().board
    }
}
fn sample(s: &ProjectState, p: &Print, x: f64, y: f64) -> [u8; 3] {
    let page = pages(s, "pcb", p).unwrap();
    let (w, _, data) = preview(&page[0], 1000).unwrap();
    let i = 4 * ((20. * (30. - y)) as usize * w as usize + (20. * (10. + x)) as usize);
    data[i..i + 3].try_into().unwrap()
}

#[test]
fn blind_and_buried_hits_only_open_intersected_artwork() {
    let mut s = board();
    let bottom = publishing::layer_color(BOTTOM);
    let top = publishing::layer_color(TOP);
    for layers in [vec![TOP, BOTTOM], vec![BOTTOM, TOP], vec![BOTTOM]] {
        assert_eq!(sample(&s, &setup(&layers), 9., 7.), bottom);
    }
    let mut p = setup(&[TOP]);
    assert_eq!(sample(&s, &p, 9., 7.), [255; 3]);
    assert_eq!(sample(&s, &p, 9.6, 7.), top);
    p.holes = false;
    assert_eq!(sample(&s, &p, 9., 7.), top);
    p.mirror = true;
    assert_eq!(sample(&s, &p, 21., 7.), top);
    s.pcb.vias[0].layer_mask = 12;
    assert_eq!(sample(&s, &setup(&["inner_1_copper"]), 9., 7.), [255; 3]);
    assert_eq!(sample(&s, &setup(&[BOTTOM]), 9., 7.), bottom);
    s.pcb.vias[0].layer_mask = 3;
    assert_eq!(sample(&s, &setup(&[BOTTOM]), 9., 7.), [255; 3]);
}

#[test]
fn pour_void_reveals_lower_layer_and_later_conductors_survive() {
    let mut s = board();
    let mut polygon = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(s.pcb.nets[0].id),
        rect(1, 1, 29, 19),
    );
    polygon.voids.push(rect(12, 4, 18, 10));
    polygon.same_net = None;
    s.pcb.board.pours.polygons.push(polygon);
    s.pcb.tracks.push(Track {
        id: Id::new_v4(),
        layer: Layer::TopCopper,
        vertices: vec![mm(15, 3), mm(15, 12)],
        ..s.pcb.tracks[0].clone()
    });
    let mut p = setup(&[BOTTOM, TOP]);
    p.layer_colors.insert(TOP.into(), [30, 107, 61]);
    let mut p: Print = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    let bottom = publishing::layer_color(BOTTOM);
    assert_eq!(sample(&s, &p, 14., 7.), [30, 107, 61]);
    assert_eq!(sample(&s, &p, 13., 7.), bottom);
    assert_eq!(sample(&s, &p, 21., 7.), [30, 107, 61]);
    p.layers.reverse();
    assert_eq!(sample(&s, &p, 21., 7.), bottom);
    p.color = Color::Gray;
    assert_eq!(sample(&s, &p, 21., 7.), [79; 3]);
    p.color = Color::Mono;
    assert_eq!(sample(&s, &p, 21., 7.), [0; 3]);
}
#[test]
fn off_board_stroke_and_stale_or_duplicate_choices() {
    let mut s = board();
    s.pcb.tracks[0].vertices[1] = mm(32, 7);
    let mut p = setup(&[TOP]);
    pages(&s, "pcb", &p).unwrap();
    p.layers.push(BOTTOM.into());
    for mirror in [true, false] {
        p.mirror = mirror;
        p.scale = Some(1.);
        assert!(
            pages(&s, "pcb", &p)
                .err()
                .unwrap()
                .to_string()
                .contains("Fit")
        );
        p.scale = None;
        pages(&s, "pcb", &p).unwrap();
    }
    p.layer_colors.insert("inner_2_copper".into(), [42; 3]);
    pages(&s, "pcb", &p).unwrap();
    s.pcb.board.stack.clear();
    assert!(pages(&s, "pcb", &p).is_err());
    p.layer_colors.clear();
    p.layers.push(BOTTOM.into());
    assert!(pages(&s, "pcb", &p).is_err());
    p.layers.clear();
    assert!(pages(&s, "pcb", &p).is_err());
}

#[test]
fn rotated_slot_caps_and_both_foils() {
    let mut s = board();
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.name == "HDR_2P_2.54_THT")
        .unwrap();
    let pad = &fp.pads[0];
    fp.details.slots.push(eda_model::schematic::PlatedSlot {
        pad: pad.id,
        width: pad.drill + 236220,
        height: pad.drill,
    });
    let id = Id::new_v4();
    s.pcb.components.push(eda_model::BoardComponent {
        placement: None,
        standalone: None,
        hardware: None,
        kicad_id: None,
        fab_references: None,
        connections: Default::default(),
        condensed: false,
        id,
        footprint_id: fp.id,
        source_component_id: Id::new_v4(),
        position: mm(20, 7),
        rotation: 90.into(),
        bottom: false,
        legend: None,
        swap_enabled: None,
        pending_gate_swap: None,
        designator: "J1".into(),
    });
    s.pcb.pads.push(eda_model::PcbPad {
        source_nc: false,
        source_tenting: None,
        id: Id::new_v4(),
        component_id: id,
        footprint_pad_id: pad.id,
        number: pad.number.clone(),
        net_id: None,
        mask_expansion: None,
        paste_expansion: None,
        assembly_accessible: false,
        testpoints: [false; 4],
        faces: None,
    });
    let mut p = setup(&[TOP, BOTTOM]);
    for y in [6.35, 7., 7.65] {
        assert_eq!(sample(&s, &p, 20., y), [255; 3]);
    }
    assert_eq!(sample(&s, &p, 20.65, 7.), publishing::layer_color(BOTTOM));
    p.holes = false;
    assert_eq!(sample(&s, &p, 20., 7.), publishing::layer_color(BOTTOM));
}

#[test]
fn job_print_profile_retains_order_color_and_identity() {
    use eda_engine::{
        Command, Engine,
        outputs::{Edit, profile},
        publishing::{BoardPage, PrintSettings, print_settings},
    };
    use eda_format::project_io::{load_project, save_all};
    use eda_model::outputs::Generator::PcbPrints;
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut e = Engine::new(load_project(&source).unwrap());
    e.execute(
        e.revision(),
        Command::EditOutputs {
            edit: Edit::Add {
                generator: PcbPrints,
            },
        },
    )
    .unwrap();
    let old = profile(e.snapshot());
    let mut p = Book::default().board;
    p.layers = vec![BOTTOM.into(), TOP.into()];
    p.layer_colors.insert(TOP.into(), [28, 83, 210]);
    p.mirror = true;
    let settings = PrintSettings::Board(vec![BoardPage {
        name: "Review".into(),
        setup: p,
    }]);
    let tx = e
        .execute(
            e.revision(),
            Command::EditOutputs {
                edit: Edit::ConfigurePrint {
                    generator: PcbPrints,
                    settings: serde_json::json!(settings),
                },
            },
        )
        .unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(profile(e.snapshot()), old);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Print.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let restored = profile(&load_project(&file).unwrap());
    assert_eq!(restored.id, old.id);
    assert_eq!(print_settings(&restored, PcbPrints).unwrap(), settings);
}

#[test]
fn fabrication_and_linked_crop_open_only_the_physical_foil() {
    use eda_model::primitive::{Face, Kind as Shape, Primitive};
    use publishing::{Drawing, Film, Kind, Object, pdf};
    let mut s = board();
    s.pcb.vias[0].layer_mask = 10; // Bottom to inner 2
    s.pcb.vias.push(Via {
        protection: Default::default(),
        id: Id::new_v4(),
        layer_mask: 3,
        position: mm(15, 12),
        ..s.pcb.vias[0].clone()
    });
    s.pcb.board.primitives.push(Primitive {
        id: Id::new_v4(),
        kind: Shape::Cutout,
        face: Face::Mechanical,
        width: 40000,
        points: rect(12, 8, 14, 10),
        ..Default::default()
    });
    let mut drawing = Drawing::new(&s, "Spans");
    for kind in [Kind::Fabrication, Kind::Drill] {
        for layer in [
            Layer::TopCopper,
            Layer::BottomCopper,
            Layer::Inner(1),
            Layer::Inner(2),
        ] {
            for bottom in [true, false] {
                let mut parent = Object::new(kind, [20., 30.]);
                if kind == Kind::Fabrication {
                    parent.film = Film::Copper(layer);
                }
                parent.bottom = bottom;
                parent.scale = Some(2.);
                let mut child = Object::new(Kind::Detail, [185., 35.]);
                child.size = [85., 70.];
                child.scale = Some(4.);
                child.locate(&s, &parent, parent.center()).unwrap();
                drawing.sheets[0].items = vec![parent, child];
                let page = drawing.render(&s, 0).unwrap();
                let hits = if kind == Kind::Drill || layer.bit() & 10 != 0 {
                    2
                } else {
                    1
                };
                assert_eq!(
                    page.svg
                        .matches("fill=\"white\" stroke=\"black\" stroke-width=\"0.05\"")
                        .count(),
                    2 * hits
                );
                assert!(page.svg.contains("clipPath"));
                assert!(pdf(&[page]).is_ok());
            }
        }
    }
}
