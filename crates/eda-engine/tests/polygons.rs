use eda_engine::{Command, Engine, geometry, pours};
use eda_model::{
    Id, Layer, Net, Point, ProjectState, Via,
    pcb::{Connect, Polygon, Zone},
};
fn at(x: i64, y: i64) -> Point {
    Point::new(x * 400000, y * 400000)
}
fn rect(a: i64, b: i64, c: i64, d: i64) -> Vec<Point> {
    vec![at(a, b), at(c, b), at(c, d), at(a, d)]
}
fn board() -> ProjectState {
    let mut s = eda_engine::fixture::empty_project("Pour");
    let pcb = &mut s.pcb;
    pcb.board.outline = rect(0, 0, 30, 20);
    let net = Id::new_v4();
    pcb.nets = vec![
        Net {
            color: Default::default(),
            preserve_loops: false,
            member_pad_ids: vec![],
            id: net,
            name: "GND".into(),
        },
        Net {
            color: Default::default(),
            preserve_loops: false,
            member_pad_ids: vec![],
            id: Id::new_v4(),
            name: "VCC".into(),
        },
    ];
    pcb.vias = [(5, net), (25, net), (15, pcb.nets[1].id)]
        .into_iter()
        .map(|(x, net_id)| Via {
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
            micro: None,
            locked: false,
            layer_mask: 3,
            id: Id::new_v4(),
            position: at(x, 10),
            diameter: 400000,
            drill: 180000,
            net_id,
            tented: [false; 2],
            testpoints: [false; 4],
        })
        .collect();
    pcb.board.pours.polygons.push(Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(net),
        pcb.board.outline.clone(),
    ));
    // This legacy fixture deliberately has no pads. Exercise its original
    // contact-based retention independently of new pad reachability tests.
    pcb.board.pours.polygons[0].same_net = None;
    s
}
fn connected(s: &ProjectState) -> bool {
    geometry::connected_copper(s, s.pcb.vias[0].id).contains(&s.pcb.vias[1].id)
}
fn contains(s: &ProjectState, p: Point) -> bool {
    pours::fill(s).iter().any(|i| {
        i.contours
            .iter()
            .filter(|r| {
                geometry::inside_polygon(
                    p.into(),
                    &r.iter()
                        .map(|&[x, y]| geometry::P { x, y })
                        .collect::<Vec<_>>(),
                )
            })
            .count()
            % 2
            == 1
    })
}
#[test]
fn cutouts_repour_and_shelving_are_transactional() {
    let mut e = Engine::new(board());
    assert!(connected(e.snapshot()));
    let mut polygons = e.snapshot().pcb.board.pours.polygons.clone();
    polygons.push(Polygon::new(
        Layer::BottomCopper,
        Zone::Cutout,
        rect(12, -1, 18, 22),
    ));
    e.execute(
        e.revision(),
        Command::SetPolygons {
            polygons: polygons.clone(),
        },
    )
    .unwrap();
    assert!(!connected(e.snapshot()));
    assert_eq!(pours::fill(e.snapshot()).len(), 2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Pour.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let saved = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(saved.pcb.board.pours.polygons, polygons);
    assert!(!connected(&saved));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(connected(e.snapshot()));
    polygons.pop();
    polygons[0].shelved = true;
    e.execute(
        e.revision(),
        Command::SetPolygons {
            polygons: polygons.clone(),
        },
    )
    .unwrap();
    assert!(pours::fill(e.snapshot()).is_empty());
    polygons[0].outline.swap(1, 2);
    assert!(
        e.execute(e.revision(), Command::SetPolygons { polygons })
            .is_err()
    );
}
#[test]
fn moving_foreign_via_changes_void_and_thermal_relief_matches_display() {
    let mut s = board();
    assert!(!contains(&s, at(15, 10)));
    assert!(contains(&s, at(15, 7)));
    s.pcb.vias[2].position = at(15, 7);
    assert!(contains(&s, at(15, 10)));
    assert!(!contains(&s, at(15, 7)));
    s.pcb.board.pours.polygons[0].vias = Connect::Thermal;
    assert!(connected(&s));
    assert!(contains(&s, Point::new(2250000, 4000000)));
    assert!(!contains(&s, Point::new(2180000, 4180000)));
    s.pcb.board.pours.polygons[0].vias = Connect::None;
    assert!(!connected(&s));
    assert!(pours::fill(&s).is_empty());
    s.pcb.board.pours.polygons[0].remove_dead = false;
    assert!(!pours::fill(&s).is_empty());
    s.pcb.board.pours.polygons[0].min_area = i64::MAX;
    assert!(pours::fill(&s).is_empty());
}
#[test]
fn priority_and_layer_keepout() {
    let mut s = board();
    let mut high = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(s.pcb.nets[1].id),
        rect(12, 0, 18, 20),
    );
    high.same_net = None;
    high.priority = 2;
    s.pcb.board.pours.polygons.push(high);
    assert!(!connected(&s));
    assert!(contains(&s, at(15, 5)));
    s.pcb.board.pours.polygons.push(Polygon::new(
        Layer::TopCopper,
        Zone::Keepout,
        rect(10, 2, 20, 8),
    ));
    assert!(contains(&s, at(15, 5)));
    s.pcb.board.pours.polygons[2].layer = Layer::BottomCopper;
    assert!(!contains(&s, at(15, 5)));
}

#[test]
fn same_net_neighbors_share_their_edge_and_clip_at_the_board() {
    let mut s = board();
    s.pcb.board.pours.polygons[0].outline = rect(-5, -2, 16, 22);
    s.pcb.board.pours.polygons.push(Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(s.pcb.nets[0].id),
        rect(14, -5, 35, 25),
    ));
    s.pcb.board.pours.polygons[1].same_net = None;
    assert!(connected(&s));
    assert!(!contains(&s, at(-1, 4)));
    assert!(
        eda_engine::checks::drc(&s)
            .iter()
            .all(|e| !matches!(e.rule_id.as_str(), "DRC_POLYGON_CLEARANCE" | "DRC_UNROUTED"))
    );
}
#[test]
fn transfer_normalizes_origin_and_uses_the_zone_net_and_real_rules() {
    let mut s = board();
    s.pcb.board.pours.polygons.clear();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("source.kicad_pro");
    std::fs::write(&file,r#"{"net_settings":{"classes":[{"name":"Default","clearance":0.2}]},"board":{"design_settings":{"rules":{"min_clearance":0,"min_hole_clearance":0.24,"min_copper_edge_clearance":0.5,"min_track_width":0.1}}}}"#).unwrap();
    std::fs::write(
        file.with_extension("kicad_pcb"),
        r#"(kicad_pcb
 (gr_line (start 10 10)(end 40.48 10)(layer "Edge.Cuts"))
 (gr_line (start 40.48 30.32)(end 10 30.32)(layer "Edge.Cuts"))
 (zone (net_name GND)(layer "B.Cu")(connect_pads thru_hole_only (clearance 0.5))(min_thickness 0.2)
 (fill yes (thermal_gap 0.4)(thermal_bridge_width 0.3))
 (polygon (pts (xy 10 10)(xy 40.48 10)(xy 40.48 30.32)(xy 10 30.32)))))"#,
    )
    .unwrap();
    eda_engine::kicad_project::import_pours(&mut s, &file).unwrap();
    assert_eq!(s.pcb.board.pours.polygons[0].outline[0], at(0, 20));
    assert_eq!(
        s.pcb.board.pours.polygons[0].surface,
        Some(eda_model::pcb::Connect::Direct)
    );
    assert_eq!(
        eda_engine::checks::constraints(&s).board_edge_clearance,
        196850
    );
    assert!(pours::fill(&s).is_empty()); // no pads on this board
    s.pcb.board.pours.polygons[0].remove_dead = false;
    assert!(connected(&s));
    assert!(eda_engine::kicad_project::import_pours(&mut s, &file).is_err());
}

#[test]
fn mask_transfer_is_atomic_and_preserves_independent_faces_on_reopen() {
    let mut s = board();
    let id = Id::new_v4();
    s.pcb
        .board
        .mounting_holes
        .push(eda_model::pcb::MountingHole {
            id,
            position: at(5, 5),
            diameter: 1_259_843,
            mask_open: [false; 2],
        });
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("source.kicad_pro");
    let pcb = file.with_extension("kicad_pcb");
    let source = r#"(kicad_pcb
      (setup (tenting front))
      (gr_line (start 10 10)(end 40.48 10)(layer "Edge.Cuts"))
      (gr_line (start 40.48 30.32)(end 10 30.32)(layer "Edge.Cuts"))
      (footprint "hole" (at 15.08 25.24)
        (pad "" np_thru_hole circle (at 0 0)(size 3.2 3.2)(drill 3.2)(layers "*.Cu" "B.Mask"))))"#;
    for bad in [
        source.replace("15.08", "15.2"),
        source.replace("15.08", "NaN"),
        source.replace("start 10 10", "start NaN 10"),
        source.replace("25.24", "inf"),
        source.replace("at 0 0", "at 0 1"),
        source.replace("tenting front", "tenting front front"),
        source.replace("(tenting front)", ""),
        source.replace("B.Mask", "F.Masx"),
        source.replace("B.Mask", "B.Mask B.Mask"),
        source.replace(
            "(drill",
            "(solder_mask_margin 0)(solder_mask_margin 0.5)(drill",
        ),
        source.replace("(pad", "(solder_mask_margin 0)(solder_mask_margin 0)(pad"),
        source.replace(
            "(tenting",
            "(pad_to_mask_clearance 0)(pad_to_mask_clearance 1)(tenting",
        ),
        source.replace("(tenting", "(pad_to_mask_clearance 0 1)(tenting"),
        source.replace("40.48", "41.48"),
        source.replace("(drill 3.2)", "(drill 3.2 (offset 0 1))"),
        source.replace("(size 3.2", "(size 3.200001"),
        source.replace("(setup", "(via (tenting back))(setup"),
        source.replace("(setup", "(setup(filling yes)"),
        source.replace("(setup", "(via (capping no))(setup"),
        source.replace("(layers", "(tenting back)(layers"),
        source.replace("(size 3.2", "(size 3.3"),
    ] {
        std::fs::write(&pcb, bad).unwrap();
        let before = s.pcb.clone();
        assert!(eda_engine::kicad_project::import_masks(&mut s, &file).is_err());
        assert_eq!(s.pcb, before);
    }
    for (flags, expected) in [
        ("", [false; 2]),
        ("back", [false, true]),
        ("front back", [true; 2]),
    ] {
        std::fs::write(&pcb, source.replace("front", flags)).unwrap();
        eda_engine::kicad_project::import_masks(&mut s, &file).unwrap();
        assert_eq!(s.pcb.board.via_tenting, expected);
        assert!(s.pcb.vias.iter().all(|v| v.tented == expected));
    }
    std::fs::write(&pcb, source).unwrap();
    eda_engine::kicad_project::import_masks(&mut s, &file).unwrap();
    let path = temp.path().join("Pour.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let saved = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(saved.pcb.board.via_tenting, [true, false]);
    assert!(saved.pcb.vias.iter().all(|v| v.tented == [true, false]));
    assert_eq!(saved.pcb.board.mounting_holes[0].mask_open, [false, true]);
    let shapes = geometry::copper(&saved);
    let mask = |layer| eda_engine::solder_mask::openings(&saved, &shapes, layer, 0);
    assert!(mask(1).is_empty());
    assert_eq!(mask(2).len(), 4);
    assert!(mask(2).iter().any(|m| m.object_id == id));
    assert!(eda_engine::solder_mask::paste_openings(&saved, &shapes, 2, 0).is_empty());

    use eda_engine::{Coordinate, RouteVia, commands::interactive::Step};
    use eda_model::Unit;
    let transition = |from: Point, to: Point, layer, target| Command::RouteStep {
        step: Box::new(Step {
            net: Some(saved.pcb.nets[0].id),
            layer,
            width: "0.3".into(),
            vertices: [from, to]
                .map(|p| Coordinate {
                    x: p.x.to_string(),
                    y: p.y.to_string(),
                    unit: Unit::Native,
                })
                .to_vec(),
            radius_um: None,
            transition: Some((
                target,
                RouteVia {
                    diameter: "0.7".into(),
                    drill: "0.3".into(),
                    unit: Unit::Millimeter,
                },
                3,
            )),
            origin: (from, layer),
            prior: vec![],
            loop_removal: Default::default(),
            trim: false,
            walk: false,
            push: false,
            push_vias: false,
            ignore: false,
            auto_neck: false,
            gloss: 0,
            neighbor_gloss: 0,
            center_ratio: 0,
            radius_native: None,
        }),
    };
    let mut e = Engine::new(saved.clone());
    use Layer::{BottomCopper, TopCopper};
    e.execute(
        e.revision(),
        transition(at(5, 10), at(8, 10), TopCopper, BottomCopper),
    )
    .unwrap();
    let first = e.snapshot().pcb.vias.last().unwrap();
    assert_eq!(first.tented, [true, false]);
    assert_eq!(first.protection.inherit_tenting, [true; 2]);
    let first = first.id;
    e.execute(
        e.revision(),
        Command::SetViaTenting {
            via_ids: vec![first],
            top: Some(false),
            bottom: Some(true),
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        transition(at(8, 10), at(11, 10), BottomCopper, TopCopper),
    )
    .unwrap();
    let routed = e.snapshot();
    assert_eq!(routed.pcb.vias.len(), 5);
    assert_eq!(routed.pcb.board.via_tenting, [true, false]);
    let second = routed.pcb.vias.last().unwrap().id;
    assert_eq!(
        routed
            .pcb
            .vias
            .iter()
            .find(|v| v.id == first)
            .unwrap()
            .protection
            .inherit_tenting,
        [false; 2]
    );
    assert_eq!(
        routed.pcb.vias.last().unwrap().protection.inherit_tenting,
        [true; 2]
    );
    for (layer, visible, hidden) in [(1, first, second), (2, second, first)] {
        let marks = eda_engine::solder_mask::openings(routed, &geometry::copper(routed), layer, 0);
        assert!(marks.iter().any(|m| m.object_id == visible));
        assert!(!marks.iter().any(|m| m.object_id == hidden));
    }
}

#[test]
fn round_pad_uses_diagonal_thermal_unless_an_explicit_angle_is_present() {
    let mut s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let pad = s
        .pcb
        .pads
        .iter()
        .find(|p| p.net_id.is_some())
        .unwrap()
        .clone();
    s.pcb.pads = vec![pad.clone()];
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let c = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.id == pad.component_id)
        .unwrap();
    c.position = at(10, 10);
    c.rotation = 0.into();
    c.bottom = false;
    let land = |s: &mut ProjectState, angle: Option<String>| {
        let p = s
            .footprints
            .footprints
            .iter_mut()
            .flat_map(|fp| &mut fp.pads)
            .find(|p| p.id == pad.footprint_pad_id)
            .unwrap();
        p.position = Point::new(0, 0);
        p.shape = eda_model::PadShape::Circle;
        p.width = 240000;
        p.height = p.width;
        p.drill = 160000;
        p.layer_mask = 3;
        p.thermal_angle = angle;
    };
    land(&mut s, None);
    let mut poly = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(pad.net_id.unwrap()),
        rect(5, 5, 15, 15),
    );
    poly.gap = 200000;
    poly.neck = 0;
    s.pcb.board.pours.polygons = vec![poly];
    let diagonal = Point::new(4150000, 4150000);
    let horizontal = Point::new(4210000, 4000000);
    assert!(contains(&s, diagonal) && !contains(&s, horizontal));
    land(&mut s, Some("0".into()));
    assert!(!contains(&s, diagonal) && contains(&s, horizontal));
}

#[test]
fn net_antennae_follow_actual_pour_contacts_on_the_other_layer() {
    let mut s = board();
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id: s.pcb.nets[0].id,
        layer: Layer::TopCopper,
        width: 120_000,
        vertices: vec![at(5, 10), at(5, 4), at(25, 4), at(25, 10)],
    });
    let stubs = |s: &ProjectState| {
        eda_engine::checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_NET_ANTENNAE")
            .collect::<Vec<_>>()
    };
    assert!(stubs(&s).is_empty());
    s.pcb.board.pours.polygons[0].shelved = true;
    let findings = stubs(&s);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].position, Some(at(5, 10)));
    assert_eq!(findings[0].measured, Some(32 * 400000));
}

use eda_model::pcb::{Hatch, PourMode, PourPattern};
fn patterned(hatch: Hatch) -> ProjectState {
    let mut s = board();
    s.pcb.vias.clear();
    let z = &mut s.pcb.board.pours.polygons[0];
    z.remove_dead = false;
    z.outline = rect(2, 2, 28, 18);
    z.pattern = PourPattern {
        automatic_links: false,
        mode: PourMode::Hatched,
        hatch,
        grid_size: 1_600_000,
        track_width: 120_000,
        ..Default::default()
    };
    s
}

#[test]
fn hatch_axes_perimeter_saturation_and_minimum_length() {
    for (mode, h, v) in [
        (Hatch::Horizontal, true, false),
        (Hatch::Vertical, false, true),
        (Hatch::Grid90, true, true),
    ] {
        let s = patterned(mode);
        assert_eq!(contains(&s, at(9, 8)), h);
        assert_eq!(contains(&s, at(8, 9)), v);
        assert!(!contains(&s, at(9, 9)));
        assert!(contains(&s, Point::new(770000, 4000000)));
    }
    let mut s = patterned(Hatch::Grid45);
    assert!(contains(&s, at(9, 9)));
    assert!(!contains(&s, at(9, 10)));
    s.pcb.board.pours.polygons[0].pattern.grid_size = 120000;
    assert!(contains(&s, at(9, 10)));
    s.pcb.board.pours.polygons[0].pattern.mode = PourMode::Outline;
    assert!(!contains(&s, at(9, 9)));
    assert!(contains(&s, at(2, 10)));
    s.pcb.board.pours.polygons[0].pattern.min_length = 12_000_000;
    assert!(pours::fill(&s).is_empty());
}

#[test]
fn only_actual_mesh_contacts_connect_and_persist() {
    let mut s = patterned(Hatch::Grid90);
    let net = s.pcb.nets[0].id;
    s.pcb.vias = board().pcb.vias;
    s.pcb.vias.truncate(2);
    for v in &mut s.pcb.vias {
        v.net_id = net;
    }
    assert!(!connected(&s));
    s.pcb.board.pours.polygons[0].remove_dead = true;
    assert!(pours::fill(&s).is_empty());
    for v in &mut s.pcb.vias {
        v.position.y = at(0, 8).y;
    }
    assert!(connected(&s));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Mesh.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let saved = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(saved.pcb.board.pours, s.pcb.board.pours);
    assert!(connected(&saved));
    s.pcb.board.pours.polygons.push(Polygon::new(
        Layer::BottomCopper,
        Zone::Cutout,
        rect(12, 0, 18, 20),
    ));
    assert!(!connected(&s));
    s.pcb.board.pours.polygons[0].pattern.track_width = 1000;
    assert!(
        eda_engine::checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_TRACK_WIDTH")
    );
    let mut polygons = s.pcb.board.pours.polygons.clone();
    polygons[0].pattern.grid_size = 2000;
    let mut e = Engine::new(s);
    assert!(
        e.execute(e.revision(), Command::SetPolygons { polygons })
            .is_err()
    );
    assert!(e.snapshot().pcb.board.pours.valid(&e.snapshot().pcb.nets));
}

#[test]
fn board_scene_preserves_mesh_openings() {
    use eda_engine::mechanical::{Layer, Scene};
    let s = patterned(Hatch::Grid90);
    let scene = Scene::build(&s, None).unwrap();
    let covered = |x: f64, y: f64| {
        scene
            .surfaces
            .iter()
            .filter(|f| f.layer == Layer::Copper)
            .flat_map(|f| &f.triangles)
            .any(|t| {
                let sides = [0, 1, 2].map(|i| {
                    let [a, b, _] = t[i];
                    let [c, d, _] = t[(i + 1) % 3];
                    (c - a) * (y - b) - (d - b) * (x - a)
                });
                sides.iter().all(|d| *d > 0.) || sides.iter().all(|d| *d < 0.)
            })
    };
    assert!(covered(8.14, 9.17));
    assert!(!covered(9.13, 9.17));
}

#[test]
fn thermal_spokes_detect_clipped_arm_after_repours() {
    let mut s = board();
    let hits = |s: &ProjectState| {
        eda_engine::checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_THERMAL_SPOKES")
            .count()
    };
    s.pcb.board.routing.planning.check_thermals = true;
    s.pcb.board.pours.polygons[0].vias = Connect::Thermal;
    assert_eq!(hits(&s), 0);
    s.pcb.board.pours.polygons[0].outline = rect(5, 0, 30, 20);
    s.pcb.vias[0].position.x += 100000;
    assert_eq!(hits(&s), 1);
    s.pcb.board.pours.polygons[0].vias = Connect::Direct;
    assert_eq!(hits(&s), 0);
}

#[test]
fn retained_polygon_chain_requires_continuous_copper() {
    let mut s = board();
    s.pcb.vias.truncate(2);
    let net = s.pcb.nets[0].id;
    for order in [[1, 2, 3], [3, 2, 1], [1, 3, 2]] {
        s.pcb.board.pours.polygons = order
            .into_iter()
            .enumerate()
            .map(|(i, priority)| {
                let x = i as i64 * 10;
                let mut p =
                    Polygon::new(Layer::BottomCopper, Zone::Pour(net), rect(x, 2, x + 10, 18));
                p.priority = priority;
                p.remove_dead = false;
                p
            })
            .collect();
        assert!(connected(&s));
        s.pcb.board.pours.polygons[1].shelved = true;
        assert!(!connected(&s));
        let mid = &mut s.pcb.board.pours.polygons[1];
        mid.shelved = false;
        mid.outline = rect(11, 2, 20, 18);
        assert!(!connected(&s));
    }
    s.pcb.vias.clear();
    for p in &mut s.pcb.board.pours.polygons {
        p.remove_dead = true;
    }
    assert!(pours::fill(&s).is_empty());
}

fn mm(n: f64) -> i64 {
    (n / 0.00000254).round() as i64
}
fn xy(x: f64, y: f64) -> Point {
    Point::new(mm(x), mm(y))
}

fn dual() -> ProjectState {
    dual_with_board(std::convert::identity)
}

fn dual_with_board(edit: impl FnOnce(String) -> String) -> ProjectState {
    use std::fs::write;
    let d = tempfile::tempdir().unwrap();
    let project = d.path().join("Dual.kicad_pro");
    write(&project,r#"{"net_settings":{"classes":[{"name":"Default","clearance":0.2}]},"board":{"design_settings":{"rules":{"min_clearance":0.12,"min_hole_clearance":0.2,"min_copper_edge_clearance":0.3,"min_track_width":0.1}}}}"#).unwrap();
    let lib = include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym")
        .replacen("kicad_symbol_lib", "lib_symbols", 1);
    let root = Id::new_v4();
    let mut sch = format!("(kicad_sch (uuid {root})(paper A4){lib}");
    let mut pcb = String::from(
        "(kicad_pcb(layers (0 F.Cu signal)(31 B.Cu signal))(setup(tenting front back))(net 1 VCC)",
    );
    for (reference, x) in [("D1", 50), ("D2", 60)] {
        let symbol = Id::new_v4();
        let id = Id::new_v4();
        sch.push_str(&format!(r#"(global_label VCC(at {} 50 0))(global_label VCC(at {} 50 0))
           (symbol(lib_name CF-D2)(lib_id Diode:External)(at {x} 50 0)(unit 1)(uuid {symbol})(on_board yes)
           (property Reference {reference})(property Value LED)(property Footprint Library:Unpublished)
           (instances(project Dual(path "/{root}"(reference {reference})(unit 1)))))"#,x-3,x+3));
        pcb.push_str(&format!(
            r#"(footprint Board:Edited(layer F.Cu)(uuid {id})(at {x} 50 0)
           (path "/{symbol}")(property Reference {reference}(layer F.SilkS))
           (pad A smd rect(at 0 0)(size 0.3 1.55)(net 1 VCC)(layers F.Cu F.Mask F.Paste))
           (pad K smd rect(at 0.5 0)(size 0.3 1.55)(net 1 VCC)(layers F.Cu F.Mask F.Paste)))"#
        ));
    }
    sch.push(')');
    pcb.push_str("(gr_rect(start 40 40)(end 70 60)(layer Edge.Cuts))
        (zone(net 1)(net_name VCC)(layer F.Cu)(connect_pads(clearance 0.2))(min_thickness 0.25)
        (fill yes(thermal_gap 0.5)(thermal_bridge_width 0.5))
        (polygon(pts(xy 46 44)(xy 65 44)(xy 65 48)(xy 60.8 48)(xy 60.8 50.1)(xy 59.7 50.1)(xy 59.7 48)
            (xy 50.8 48)(xy 50.8 50.1)(xy 49.7 50.1)(xy 49.7 48)(xy 46 48)))))");
    write(project.with_extension("kicad_sch"), sch).unwrap();
    write(project.with_extension("kicad_pcb"), edit(pcb)).unwrap();
    let (s, _) = eda_engine::kicad_project::convert_project(&project).unwrap();
    reopen(&s)
}
fn reopen(s: &ProjectState) -> ProjectState {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("Dual.edaproj");
    eda_format::project_io::save_all(&path, s).unwrap();
    eda_format::project_io::load_project(&path).unwrap()
}
#[test]
fn overlapping_thermal_masks_preserve_independent_end_spokes() {
    let mut s = dual();
    assert!(s.pcb.board.pours.polygons[0].kicad_thermals);
    s.pcb.board.routing.planning.check_thermals = true;
    let count = |s: &ProjectState, n| {
        eda_engine::checks::drc(s)
            .iter()
            .filter(|f| {
                f.rule_id == "DRC_THERMAL_SPOKES"
                    && f.explanation.starts_with(&format!("Only {n} of 4"))
            })
            .count()
    };
    assert_eq!(count(&s, 1), 4);
    assert_eq!(pours::fill(&s)[0].contacts.len(), 4);
    for x in [10., 20.] {
        for i in 0..=11 {
            assert!(!contains(&s, xy(x + 0.25, 10. + i as f64 * 0.1)));
        }
        for center in [x, x + 0.5] {
            for delta in [-0.149, 0., 0.149] {
                assert!(contains(&s, xy(center + delta, 11.)));
            }
            for delta in [-0.151, 0.151] {
                assert!(!contains(&s, xy(center + delta, 11.)));
            }
        }
    }
    s.pcb.board.pours.polygons[0].voids.push(vec![
        xy(9., 10.9),
        xy(11., 10.9),
        xy(11., 11.1),
        xy(9., 11.1),
    ]);
    assert_eq!(count(&s, 0), 2);
    assert_eq!(count(&s, 1), 2);
    assert!(pours::fill(&s).iter().all(|i| i.contacts.len() <= 2));
    s.pcb.board.pours.polygons[0].voids.clear();
    s.pcb.board.pours.polygons[0].outline.drain(7..11);
    assert_eq!(pours::fill(&s)[0].contacts.len(), 2);
    assert_eq!(pours::fill(&s).len(), 1);
}

#[test]
fn imported_width_follows_pad_span_and_explicit_overrides_survive_reopen() {
    use eda_model::pcb::Relief;
    let mut s = dual();
    s.pcb.board.pours.polygons[0].outline = s.pcb.board.outline.clone();
    for land in s.footprints.footprints.iter_mut().flat_map(|f| &mut f.pads) {
        if land.number == "K" {
            land.position = xy(3., 0.);
            land.width = mm(0.8);
        }
    }
    // Measure across the narrow and wide end spokes and one long side.
    let s = reopen(&s);
    for (x, width) in [(10., 0.3), (13., 0.5)] {
        assert!(contains(&s, xy(x + width / 2. - 0.001, 11.)));
        assert!(!contains(&s, xy(x + width / 2. + 0.001, 11.)));
    }
    assert!(contains(&s, xy(10.4, 10.249)));
    assert!(!contains(&s, xy(10.4, 10.251)));
    let mut native = s.clone();
    native.pcb.board.pours.polygons[0].kicad_thermals = false;
    assert!(contains(&reopen(&native), xy(10.2, 11.)));
    let mut diagonal = s.clone();
    diagonal.pcb.board.pours.polygons[0].thermal_angle = Some(45);
    assert!(!contains(&diagonal, xy(10., 11.)));
    assert!(contains(&diagonal, xy(10.4, 10.4)));
    let mut s = s;
    let component = s
        .pcb
        .components
        .iter()
        .find(|c| c.position == xy(10., 10.))
        .unwrap()
        .id;
    let z = &mut s.pcb.board.pours.polygons[0];
    z.width = mm(0.28);
    z.relief.insert(
        component,
        Relief {
            style: Connect::Thermal,
            angle: 90,
            spokes: 2,
            width: mm(0.4),
            gap: z.gap,
        },
    );
    let s = reopen(&s);
    assert!(contains(&s, xy(10.199, 11.)));
    assert!(!contains(&s, xy(10.201, 11.)));
    assert!(!contains(&s, xy(10.4, 10.)));
    assert!(contains(&s, xy(20.139, 11.)));
    assert!(!contains(&s, xy(20.141, 11.)));
}

#[test]
fn imported_thermal_rechecks_neck_and_disconnected_neighbors() {
    let mut s = dual();
    for land in s.footprints.footprints.iter_mut().flat_map(|f| &mut f.pads) {
        if land.number == "K" {
            land.width = mm(0.2);
        }
    }
    assert_eq!(pours::fill(&s)[0].contacts.len(), 2);
    assert!(!contains(&s, xy(10.5, 11.)));
    for land in s.footprints.footprints.iter_mut().flat_map(|f| &mut f.pads) {
        if land.number == "K" {
            land.zone_connect = Some(0);
        }
    }
    // Removing K's connection leaves the 0.2 mm clearance. A's
    // 0.5 mm gap no longer overlaps a neighboring thermal mask.
    assert_eq!(pours::fill(&s)[0].contacts.len(), 2);
    for land in s.footprints.footprints.iter_mut().flat_map(|f| &mut f.pads) {
        land.zone_connect = Some(0);
    }
    assert!(!pours::fill(&s).is_empty());
    assert!(pours::fill(&s).iter().all(|i| i.contacts.is_empty()));
    s.pcb.board.pours.polygons[0].kicad = None;
    assert!(pours::fill(&s).is_empty());
}

#[test]
fn imported_spokes_follow_component_side_rotation_and_undo() {
    let s = dual();
    let component_id = s
        .pcb
        .components
        .iter()
        .find(|c| c.position == xy(10., 10.))
        .unwrap()
        .id;
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::MovePcbComponent {
            component_id,
            position: eda_engine::Coordinate {
                x: "15".into(),
                y: "14".into(),
                unit: eda_model::Unit::Millimeter,
            },
            rotation: 90.into(),
            bottom: true,
        },
    )
    .unwrap();
    assert_eq!(pours::fill(e.snapshot())[0].contacts.len(), 2);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(pours::fill(e.snapshot())[0].contacts.len(), 4);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    let mut s = reopen(e.snapshot());
    s.pcb.board.pours.polygons[0].layer = Layer::BottomCopper;
    assert_eq!(pours::fill(&s)[0].contacts.len(), 2);
    assert!(contains(&s, xy(16., 14.149)));
    assert!(!contains(&s, xy(16., 14.151)));
}

#[test]
fn background_fill_is_valid_only_for_the_same_board_and_footprints() {
    let s = board();
    let prepare = || {
        let copy = s.clone();
        std::thread::spawn(move || pours::PreparedFill::compute(copy))
            .join()
            .unwrap()
    };
    let mut changed = s.clone();
    changed.pcb.board.pours.polygons[0].shelved = true;
    assert!(!prepare().install(&changed));
    assert!(!connected(&changed));
    changed = s.clone();
    changed.footprints.revision += 1;
    assert!(!prepare().install(&changed));
    let old = pours::fill(&s);
    assert!(prepare().install(&s));
    let installed = pours::fill(&s);
    assert!(!std::rc::Rc::ptr_eq(&old, &installed));
    assert!(std::rc::Rc::ptr_eq(&installed, &pours::fill(&s)));
    assert!(connected(&s));
}

#[test]
fn bridge_contacts_control_unrouted_lines_and_drc_after_reopen() {
    let mut s = board();
    s.pcb.vias.truncate(2);
    let check = |s: &ProjectState, split: bool| {
        assert_eq!(connected(s), !split);
        assert_eq!(eda_engine::planning::ratsnest(s).len(), usize::from(split));
        assert_eq!(
            eda_engine::checks::drc(s)
                .iter()
                .any(|f| f.rule_id == "DRC_UNROUTED"),
            split
        );
    };
    check(&s, false);
    s.pcb.board.pours.polygons[0].shelved = true;
    check(&reopen(&s), true);
    s.pcb.board.pours.polygons[0].shelved = false;
    let mut e = Engine::new(reopen(&s));
    let mut polygons = e.snapshot().pcb.board.pours.polygons.clone();
    polygons.push(Polygon::new(
        Layer::BottomCopper,
        Zone::Keepout,
        rect(12, -1, 18, 21),
    ));
    e.execute(e.revision(), Command::SetPolygons { polygons })
        .unwrap();
    check(&reopen(e.snapshot()), true);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    check(&reopen(e.snapshot()), false);
}

#[test]
fn dead_area_is_strict_and_a_track_alone_is_a_contact() {
    let mut s = board();
    s.pcb.vias.clear();
    let z = &mut s.pcb.board.pours.polygons[0];
    z.outline = rect(5, 5, 15, 15);
    z.neck = 0;
    z.remove_dead = false;
    let area = 4_000_000_i64.pow(2);
    for threshold in [area - 1, area, area + 1] {
        s.pcb.board.pours.polygons[0].min_area = threshold;
        assert_eq!(contains(&s, at(10, 10)), threshold <= area);
    }
    s.pcb.board.pours.polygons[0].remove_dead = true;
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id: s.pcb.nets[0].id,
        layer: Layer::BottomCopper,
        width: 120000,
        vertices: vec![at(1, 10), at(7, 10)],
    });
    assert!(contains(&s, at(10, 10)));
    s.pcb.tracks[0].layer = Layer::TopCopper;
    assert!(!contains(&s, at(10, 10)));
}

#[test]
fn independent_thermal_styles_sample_real_land_and_gap() {
    let mut s = dual();
    let net = s.pcb.nets[0].id;
    let mut via = board().pcb.vias.remove(0);
    via.net_id = net;
    via.position = xy(15., 10.);
    s.pcb.vias.push(via);
    let z = &mut s.pcb.board.pours.polygons[0];
    z.outline = s.pcb.board.outline.clone();
    z.neck = 0;
    z.remove_dead = false;
    z.spokes = 2;
    z.thermal_angle = Some(0);
    z.width = mm(0.2);
    z.clearance = z.gap;
    for (pad, via) in [
        (Connect::Thermal, Connect::Direct),
        (Connect::None, Connect::Thermal),
        (Connect::Direct, Connect::None),
    ] {
        s.pcb.board.pours.polygons[0].pads = pad;
        s.pcb.board.pours.polygons[0].vias = via;
        for (style, h, v) in [
            (pad, xy(9.7, 10.), xy(10., 11.)),
            (via, xy(15.7, 10.), xy(15., 10.7)),
        ] {
            assert_eq!(contains(&s, h), style != Connect::None);
            assert_eq!(contains(&s, v), style == Connect::Direct);
        }
    }
    s.pcb.board.pours.polygons[0].vias = Connect::Thermal;
    s.pcb.board.pours.polygons[0].spokes = 4;
    assert!(contains(&s, xy(15., 10.7)));
    assert!(!contains(&s, xy(15.5, 10.5)));
}

#[test]
fn replacement_rejects_bad_sibling_and_preserves_imported_policy() {
    let mut e = Engine::new(dual());
    let before = e.snapshot().pcb.board.pours.clone();
    let revision = e.revision();
    let first = before.polygons[0].clone();
    for case in 0..6 {
        let mut second = first.clone();
        if case != 0 {
            second.id = Id::new_v4();
        }
        match case {
            1 => second.outline = vec![at(1, 1), at(3, 3), at(3, 1), at(1, 3)],
            2 => second.zone = Zone::Pour(Id::new_v4()),
            3 => second.gap = 0,
            4 => second.id = e.snapshot().pcb.pads[0].id,
            5 => {
                second.relief.insert(
                    Id::new_v4(),
                    eda_model::pcb::Relief {
                        style: Connect::Direct,
                        angle: 0,
                        width: 20000,
                        gap: 20000,
                        spokes: 4,
                    },
                );
            }
            _ => (),
        }
        assert!(
            e.execute(
                revision,
                Command::SetPolygons {
                    polygons: vec![first.clone(), second]
                }
            )
            .is_err()
        );
        assert_eq!(e.revision(), revision);
        assert_eq!(e.snapshot().pcb.board.pours, before);
    }
    e.execute(revision, Command::SetPolygons { polygons: vec![] })
        .unwrap();
    assert_eq!(
        e.snapshot().pcb.board.pours.imported_rules,
        before.imported_rules
    );
    assert!(
        e.execute(
            revision,
            Command::SetPolygons {
                polygons: vec![first]
            }
        )
        .is_err()
    );
    assert!(e.snapshot().pcb.board.pours.polygons.is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(reopen(e.snapshot()).pcb.board.pours, before);
}

#[test]
fn overlay_rejects_ambiguous_rules_names_and_geometry_before_mutation() {
    use eda_engine::kicad_project::import_pours;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("zone.kicad_pro");
    let pcb = file.with_extension("kicad_pcb");
    let dru = file.with_extension("kicad_dru");
    let project = r#"{"net_settings":{"classes":[{"name":"Default","clearance":0.2,"track_width":0.55}]},"board":{"design_settings":{"rules":{"min_clearance":0.15,"min_hole_clearance":0.24,"min_copper_edge_clearance":0.5,"min_track_width":0.1}}}}"#;
    let source = r#"(kicad_pcb(net 1 GND)
        (gr_rect(start 10 10)(end 40.48 30.32)(layer Edge.Cuts))
        (zone(net 1)(net_name GND)(layer B.Cu)(priority 2)
          (connect_pads yes(clearance 0.24))(min_thickness 0.16)
          (fill yes(thermal_gap 0.4)(thermal_bridge_width 0.3)(island_removal_mode 2)(island_area_min 2.5))
          (polygon(pts(xy 10 10)(xy 40.48 10)(xy 40.48 30.32)(xy 10 30.32)))))"#;
    let mut s = board();
    s.pcb.board.pours.polygons.clear();
    let refused = |s: &ProjectState, pro: &str, zone: &str, rules: &str| {
        std::fs::write(&file, pro).unwrap();
        std::fs::write(&pcb, zone).unwrap();
        std::fs::write(&dru, rules).unwrap();
        let mut copy = s.clone();
        assert!(
            import_pours(&mut copy, &file).is_err(),
            "{pro} {zone} {rules}"
        );
        assert_eq!(s.pcb, copy.pcb);
    };
    for bad in [
        source.replace("(net 1 GND)",r#"(net 1 GND)(net_class "High" "" (clearance 1.0)(add_net "GND"))"#),
        source.replace("(net 1 GND)","(net 1 GND)(footprint X(layer F.Cu)(at 20 20)(zone(layer F.Cu)(keepout(copperpour not_allowed))(polygon(pts(xy 0 0)(xy 1 0)(xy 0 1)))))"),
        source.replace("(net 1 GND)","(net 1 GND)(footprint X(pad 1 smd rect(zone_connect 0)))"),
        source.replace("(net 1 GND)","(net 1 GND)(footprint X(clearance 1))"),
        source.replace("(net 1 GND)", "(net 1 VCC)(net 1 GND)"),
        source.replace("(net 1 GND)", "(net 1 GND)(net 1 VCC)"),
        source.replace("(net 1 GND)", "(net 1 GND)(net 2 GND)"),
        source.replace("(priority 2)", "(locked yes)"),
        source.replace("(priority 2)", "(layer F.Cu)"),
        source.replace("(fill yes", "(fill yes(smoothing fillet)"),
        source.replace("2.5", "NaN"),
        source.replace("40.48 30.32)(layer", "40 30.32)(layer"),
        source.replace("GND", "Gnd"),
    ] {
        refused(&s, project, &bad, "");
    }
    for bad in [
        project.replace("0.15", "-0.1"),
        project.replace("0.15", "null"),
        project.replace(
            "\"classes\"",
            r#""netclass_assignments":{"GND":"Wide"},"classes""#,
        ),
    ] {
        refused(&s, &bad, source, "");
    }
    refused(
        &s,
        project,
        source,
        "(rule R(condition \"A.NetName == 'GND'\")(constraint clearance(min 0.5mm)))",
    );
    let mut ambiguous = s.clone();
    ambiguous.pcb.nets[1].name = "GND".into();
    refused(&ambiguous, project, source, "");
    for (minimum, expected) in [("0.15", 0.2), ("0.28", 0.28)] {
        for mode in 0..3 {
            std::fs::write(&file, project.replace("0.15", minimum)).unwrap();
            std::fs::write(&pcb, source.replace("mode 2", &format!("mode {mode}"))).unwrap();
            let mut copy = s.clone();
            import_pours(&mut copy, &file).unwrap();
            let saved = reopen(&copy);
            let plan = &saved.pcb.board.pours;
            let z = &plan.polygons[0];
            assert_eq!(z.remove_dead, mode == 0);
            assert_eq!(
                z.min_area,
                if mode == 2 {
                    (2.5 / 0.00000254_f64.powi(2)).round() as i64
                } else {
                    0
                }
            );
            assert_eq!(plan.imported_rules.as_ref().unwrap().min_track, mm(0.1));
            assert_eq!(
                eda_engine::checks::constraints(&saved).copper_clearance,
                mm(expected)
            );
            assert_eq!(saved.pcb.tracks, s.pcb.tracks);
        }
    }
}

#[test]
fn long_plated_slot_and_round_mounting_hole_clip_the_refill() {
    let mut s = dual();
    let z = &mut s.pcb.board.pours.polygons[0];
    z.outline = s.pcb.board.outline.clone();
    z.pads = Connect::Direct;
    z.neck = 0;
    z.remove_dead = false;
    s.pcb.board.pours.imported_rules.as_mut().unwrap().hole = mm(0.75);
    s.pcb
        .board
        .mounting_holes
        .push(eda_model::pcb::MountingHole {
            id: Id::new_v4(),
            position: xy(15., 5.),
            diameter: mm(1.),
            mask_open: [true; 2],
        });
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|fp| fp.pads.iter().any(|p| p.number == "A"))
        .unwrap();
    let pad = fp.pads.iter_mut().find(|p| p.number == "A").unwrap();
    pad.layer_mask = 3;
    pad.drill = mm(0.2);
    pad.width = mm(0.5);
    fp.details.slots.push(eda_model::schematic::PlatedSlot {
        pad: pad.id,
        width: pad.drill,
        height: mm(1.2),
    });
    for land in &mut s.pcb.pads {
        if land.footprint_pad_id == pad.id {
            land.net_id = None;
            s.pcb.nets[0].member_pad_ids.retain(|&id| id != land.id);
        }
    }
    assert!(!contains(&s, xy(15., 6.2)));
    assert!(contains(&s, xy(15., 6.3)));
    assert!(!contains(&s, xy(10., 11.3)));
    assert!(contains(&s, xy(10., 11.4)));
    for fp in &mut s.footprints.footprints {
        fp.details.slots.clear();
    }
    assert!(contains(&s, xy(10., 11.3)));
}

#[test]
fn track_identity_cannot_alias_a_polygon() {
    let mut s = board();
    let id = Id::new_v4();
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id,
        locked: false,
        net_id: s.pcb.nets[0].id,
        layer: Layer::BottomCopper,
        width: 120000,
        vertices: vec![at(5, 10), at(7, 10)],
    });
    let mut polygons = s.pcb.board.pours.polygons.clone();
    polygons[0].id = id;
    let mut engine = Engine::new(s.clone());
    assert!(
        engine
            .execute(engine.revision(), Command::SetPolygons { polygons })
            .is_err()
    );
    assert_eq!(engine.snapshot().pcb, s.pcb);
}

#[test]
fn zero_clearance_distinguishes_touch_from_positive_gap_on_tracks_and_pours() {
    use eda_model::{Layer::*, Severity, Track, project::Constraint};
    let mut s = board();
    s.pcb.vias.clear();
    s.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        rule_id: "DRC_CLEARANCE".into(),
        scope_kind: "project".into(),
        scope_id: s.manifest.id,
        value: "0".into(),
        unit: "mm".into(),
    });
    let z = &mut s.pcb.board.pours.polygons[0];
    z.neck = 0;
    z.remove_dead = false;
    z.outline = rect(2, 2, 10, 18);
    let polygon = z.id;
    let [a, b] = [s.pcb.nets[0].id, s.pcb.nets[1].id];
    let track = |x, net_id, layer| Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id,
        layer,
        width: 800000,
        locked: false,
        vertices: vec![at(x, 5), at(x, 15)],
    };
    let reference = track(9, a, BottomCopper);
    let first = reference.id;
    s.pcb.tracks.push(reference);
    for (x, net, layer, short) in [
        (12, b, BottomCopper, false),
        (11, b, TopCopper, false),
        (11, a, BottomCopper, false),
        (11, b, BottomCopper, true),
        (10, b, BottomCopper, true),
    ] {
        let other = track(x, net, layer);
        let second = other.id;
        s.pcb.tracks.push(other);
        let findings = eda_engine::checks::drc(&s);
        for (rule, id) in [("DRC_CLEARANCE", first), ("DRC_POLYGON_CLEARANCE", polygon)] {
            let found = findings.iter().any(|f| {
                f.rule_id == rule
                    && f.object_ids.contains(&id)
                    && f.object_ids.contains(&second)
                    && f.explanation.to_lowercase().contains("short")
                    && f.severity == Severity::Error
                    && f.position.is_some()
            });
            assert_eq!(found, short, "{rule}, {x}, {layer:?}: {findings:?}");
        }
        s.pcb.tracks.pop();
    }
}

#[test]
fn thermal_direction_survives_import_reopen_and_two_arm_repour() {
    for bottom in [false, true] {
        for (field, angle) in [
            ("", 75.),
            ("(thermal_bridge_angle 0)", 30.),
            ("(thermal_bridge_angle 20)", 50.),
        ] {
            let mut s = dual_with_board(|pcb| {
                let pcb = pcb
                    .replace(" 50 0)", " 50 90)")
                    .replace(
                        "rect(at 0.5 0)(size 0.3 1.55)",
                        "rect(at 3 0 90)(size 0.3 1.55)",
                    )
                    .replace(
                        "rect(at 0 0)(size 0.3 1.55)",
                        &format!("circle(at 0 0 30)(size 2 2){field}"),
                    );
                if bottom {
                    pcb.replace("F.", "B.")
                        .replace("(0 B.Cu signal)", "(0 F.Cu signal)")
                } else {
                    pcb
                }
            });
            let sample = |s: &ProjectState, degrees: f64| {
                let (sin, cos) = degrees.to_radians().sin_cos();
                contains(s, xy(10. + 1.25 * cos, 10. + 1.25 * sin))
            };
            let z = &mut s.pcb.board.pours.polygons[0];
            z.outline = s.pcb.board.outline.clone();
            z.width = mm(0.25);
            z.neck = 0;
            assert!(sample(&s, angle) && sample(&s, angle + 90.) && !sample(&s, angle + 45.));
            s.pcb.board.pours.polygons[0].spokes = 2;
            assert!(sample(&s, angle) && !sample(&s, angle + 90.));
        }
    }
}

#[test]
fn tilted_pour_track_tangency_survives_overlay_rounding() {
    use eda_model::{Track, project::Constraint};
    let mut s = board();
    s.pcb.vias.clear();
    s.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        rule_id: "DRC_CLEARANCE".into(),
        scope_kind: "project".into(),
        scope_id: s.manifest.id,
        value: "0".into(),
        unit: "mm".into(),
    });
    // Along (a,b) the perpendicular (-b,a) has length c. The track
    // radius is 10000*c. An extra perpendicular step leaves c units clear.
    for (a, b, c) in [
        (0i64, 1i64, 1i64),
        (3, 4, 5),
        (5, 12, 13),
        (7, 24, 25),
        (8, 15, 17),
        (9, 40, 41),
        (20, 21, 29),
    ] {
        for k in 0..10 {
            for gap in [0, 1] {
                s.pcb.tracks.clear();
                let z = &mut s.pcb.board.pours.polygons[0];
                z.neck = 0;
                z.remove_dead = false;
                let point =
                    |i: i64, j: i64| Point::new(5000000 + a * i - b * j, 2000000 + b * i + a * j);
                z.outline = vec![
                    point(0, 0),
                    point(110000 + k, 0),
                    point(110000 + k, 80000),
                    point(0, 80000),
                ];
                s.pcb.tracks.push(Track {
                    width_nm: None,
                    id: Id::new_v4(),
                    net_id: s.pcb.nets[1].id,
                    layer: Layer::BottomCopper,
                    width: c * 20000,
                    locked: false,
                    vertices: vec![point(1000, -10000 - gap), point(90000, -10000 - gap)],
                });
                let issues = eda_engine::checks::drc(&s);

                assert_eq!(
                    issues.iter().any(|f| f.rule_id == "DRC_POLYGON_CLEARANCE"),
                    gap == 0,
                    "{a} {b} {c} {k} {gap} {issues:?}"
                );
            }
        }
    }
}

#[test]
fn patterned_required_marker_and_atomic_density_limit() {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    let mut s = patterned(Hatch::Horizontal);
    let z = &mut s.pcb.board.pours.polygons[0];
    z.shelved = true;
    z.pattern.track_width = 50;
    z.pattern.grid_size = 100;
    z.outline = rect(2, 2, 28, 18);
    for v in &mut z.outline[2..] {
        v.y = 800000 + 65535 * 100;
    }
    assert_eq!(z.pattern_error(), None);
    let mut native = encode_pcb(&s.pcb).unwrap();
    for (id, required, ok) in [
        (3, true, false),
        (8, false, false),
        (15, true, true),
        (16, true, true),
    ] {
        let mut altered = native.clone();
        let marker = altered
            .streams
            .values_mut()
            .flatten()
            .find(|r| r.tag == 40)
            .unwrap()
            .fields
            .iter_mut()
            .find(|f| f.id == 8)
            .unwrap();
        marker.id = id;
        marker.required = required;
        assert_eq!(decode_pcb(&altered).is_ok(), ok);
    }
    assert_eq!(decode_pcb(&native).unwrap(), s.pcb);
    let board = native
        .streams
        .values_mut()
        .flatten()
        .find(|r| r.tag == 40)
        .unwrap();
    let mut competing = board
        .fields
        .iter()
        .find(|f| f.id == 8 && f.required)
        .unwrap()
        .clone();
    competing.id = 3;
    board.fields.push(competing);
    assert!(decode_pcb(&native).is_err());
    let mut valid = s.pcb.board.pours.polygons[0].clone();
    valid.pattern.mode = PourMode::Solid;
    valid.id = Id::new_v4();
    let mut bad = s.pcb.board.pours.polygons[0].clone();
    bad.outline[2].y += 100;
    assert!(bad.pattern_error().is_some());
    let mut e = Engine::new(s);
    let rev = e.revision();
    assert!(
        e.execute(
            rev,
            Command::SetPolygons {
                polygons: vec![valid, bad]
            }
        )
        .is_err()
    );
    assert_eq!(rev, e.revision());
    assert_eq!(e.undo_tip(), None);
    assert_eq!(e.snapshot().pcb.board.pours.polygons.len(), 1);
}

#[test]
fn patterned_relief_and_direct_require_actual_contact() {
    let mut s = patterned(Hatch::Horizontal);
    s.pcb.board.routing.planning.check_thermals = true;
    s.pcb.vias = board().pcb.vias;
    s.pcb.vias.truncate(2);
    for v in &mut s.pcb.vias {
        v.net_id = s.pcb.nets[0].id;
    }
    for style in [Connect::Direct, Connect::None, Connect::Thermal] {
        s.pcb.board.pours.polygons[0].vias = style;
        for v in &mut s.pcb.vias {
            v.position.y = at(0, 10).y;
        }
        assert!(!connected(&s));
        assert_eq!(
            eda_engine::checks::drc(&s)
                .iter()
                .any(|f| f.rule_id == "DRC_THERMAL_SPOKES"),
            style == Connect::Thermal
        );
        for v in &mut s.pcb.vias {
            v.position.y = at(0, 8).y;
        }
        assert_eq!(connected(&s), style != Connect::None);
    }
}

#[test]
fn saturated_hatch_filters_individual_spans_before_union() {
    for width in [119999, 120000, 120001, 260000] {
        let mut s = patterned(Hatch::Horizontal);
        let z = &mut s.pcb.board.pours.polygons[0];
        z.pattern.track_width = width;
        z.pattern.grid_size = 120000;
        z.pattern.min_length = 12000000;
        assert!(pours::fill(&s).is_empty());
        // A short upper arm touches a longer lower arm. Joining before
        // filtering would wrongly retain the upper arm's interior.
        let z = &mut s.pcb.board.pours.polygons[0];
        z.outline = vec![
            at(2, 2),
            at(28, 2),
            at(28, 8),
            at(10, 8),
            at(10, 18),
            at(2, 18),
        ];
        z.pattern.min_length = 10400000;
        assert!(contains(&s, at(6, 6)));
        assert!(!contains(&s, at(6, 15)));
        s.pcb.board.pours.polygons[0].pattern.min_length += 1;
        assert!(pours::fill(&s).is_empty());
        s.pcb.board.pours.polygons[0].pattern.min_length = 0;
        assert!(contains(&s, at(6, 15)));
    }
}

#[test]
fn policy_requires_native_marker_and_survives_omitted_edit() {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    use eda_model::pcb::SameNet;
    let mut s = board();
    let z = &mut s.pcb.board.pours.polygons[0];
    z.same_net = Some(SameNet::All);
    let mut doc = encode_pcb(&s.pcb).unwrap();
    assert_eq!(decode_pcb(&doc).unwrap(), s.pcb);
    let field = doc
        .streams
        .values_mut()
        .flatten()
        .find(|r| r.tag == 40)
        .unwrap()
        .fields
        .iter_mut()
        .find(|f| f.id == 20)
        .unwrap();
    assert!(field.required);
    field.required = false;
    assert!(decode_pcb(&doc).is_err());
    let mut polygons = s.pcb.board.pours.polygons.clone();
    polygons[0].same_net = None;
    polygons[0].name = "Renamed".into();
    let mut e = Engine::new(s);
    e.execute(e.revision(), Command::SetPolygons { polygons })
        .unwrap();
    assert_eq!(
        e.snapshot().pcb.board.pours.polygons[0].same_net,
        Some(SameNet::All)
    );
}

#[test]
fn same_net_overlap_samples_on_lower_priority_pour() {
    use eda_model::pcb::{CopperKind, FixedCopper, SameNet};
    let mut s = board();
    let net = s.pcb.nets[0].id;
    let layer = Layer::BottomCopper;
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id: net,
        layer,
        width: 120000,
        vertices: vec![at(2, 4), at(6, 4)],
    });
    for (x, kind) in [(8, CopperKind::Fill), (12, CopperKind::Region)] {
        s.pcb.board.fixed_copper.push(FixedCopper {
            id: Id::new_v4(),
            kind,
            net_id: Some(net),
            layer,
            vertices: rect(x, 3, x + 2, 5),
            locked: false,
        });
    }
    s.pcb
        .board
        .primitives
        .push(eda_model::primitive::Primitive {
            kind: eda_model::primitive::Kind::Arc,
            face: eda_model::primitive::Face::Bottom,
            points: vec![at(21, 4), at(22, 4)],
            width: 120000,
            net_id: Some(net),
            ..Default::default()
        });
    let mut top = Polygon::new(layer, Zone::Pour(net), rect(16, 3, 18, 5));
    top.remove_dead = false;
    top.priority = 1;
    s.pcb.board.pours.polygons.push(top);
    for (policy, objects, overlap) in [
        (SameNet::None, false, false),
        (SameNet::All, true, true),
        (SameNet::PolygonsOnly, false, true),
    ] {
        let lower = &mut s.pcb.board.pours.polygons[0];
        lower.same_net = Some(policy);
        lower.remove_dead = false;
        let id = lower.id;
        let fills = pours::fill(&s);
        let covers = |x| {
            fills.iter().filter(|i| i.polygon == id).any(|i| {
                i.contours
                    .iter()
                    .filter(|r| {
                        geometry::inside_polygon(
                            at(x, 4).into(),
                            &r.iter()
                                .map(|&[x, y]| geometry::P { x, y })
                                .collect::<Vec<_>>(),
                        )
                    })
                    .count()
                    % 2
                    == 1
            })
        };
        for x in [4, 9, 13, 22] {
            assert_eq!(covers(x), objects, "at {x}");
        }
        assert_eq!(covers(17), overlap);
    }
}

#[test]
fn floating_via_reaches_remote_pad_until_pad_removed() {
    use eda_model::primitive::{Face, Kind, Primitive};
    let mut s = board();
    s.pcb.vias.truncate(1);
    let net = s.pcb.nets[0].id;
    let mut z = Polygon::new(Layer::BottomCopper, Zone::Pour(net), rect(3, 8, 7, 12));
    z.neck = 0;
    z.min_area = 1_600_000_i64.pow(2);
    s.pcb.board.pours.polygons = vec![z];
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id: net,
        layer: Layer::TopCopper,
        width: 120000,
        vertices: vec![at(5, 10), at(12, 10)],
    });
    assert!(pours::fill(&s).is_empty());
    let pad = Primitive {
        kind: Kind::Pad,
        face: Face::Top,
        points: vec![at(12, 10)],
        height: 320000,
        width: 320000,
        net_id: Some(net),
        ..Default::default()
    };
    let id = pad.id;
    s.pcb.board.primitives.push(pad);
    assert!(pours::report(&s)[0].pad_connected);
    s.pcb.board.pours.polygons[0].min_area += 1;
    assert!(pours::fill(&s).is_empty());
    s.pcb.board.pours.polygons[0].min_area -= 1;
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(id),
            item: None,
        },
    )
    .unwrap();
    assert!(pours::fill(e.snapshot()).is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(pours::fill(e.snapshot()).len(), 1);
}

#[test]
fn shared_edge_reachability_is_transitive_in_both_orders() {
    use eda_model::primitive::{Face, Kind, Primitive};
    let mut s = board();
    s.pcb.vias.clear();
    let net = s.pcb.nets[0].id;
    s.pcb.board.primitives.push(Primitive {
        kind: Kind::Pad,
        face: Face::Bottom,
        points: vec![at(24, 10)],
        width: 320000,
        height: 320000,
        net_id: Some(net),
        ..Default::default()
    });
    for remove_dead in [false, true] {
        s.pcb.board.pours.polygons = (0..3)
            .map(|k| {
                let mut z = Polygon::new(
                    Layer::BottomCopper,
                    Zone::Pour(net),
                    rect(1 + k * 9, 2, 10 + k * 9, 16),
                );
                z.pads = Connect::Direct;
                z.neck = 0;
                z.remove_dead = remove_dead;
                z
            })
            .collect();
        for _ in 0..2 {
            let rows = pours::report(&s);
            assert_eq!(rows.len(), 3);
            assert!(rows.iter().all(|r| r.pad_connected && r.contacts == 1));
            s.pcb.board.pours.polygons.reverse();
        }
    }
}

#[test]
fn rejected_high_priority_area_does_not_clear_the_lower_pour() {
    let mut s = board();
    s.pcb.vias.clear();
    let lower = &mut s.pcb.board.pours.polygons[0];
    lower.remove_dead = false;
    let mut high = Polygon::new(
        lower.layer,
        Zone::Pour(s.pcb.nets[1].id),
        rect(10, 5, 20, 15),
    );
    high.priority = 1;
    let before = pours::fill(&s);
    s.pcb.board.pours.polygons.push(high);
    let after = pours::fill(&s);
    assert_eq!(after.len(), 1);
    assert_eq!(before[0].contours, after[0].contours);
}

#[test]
fn clearing_an_unreachable_middle_rank_restores_a_higher_connection() {
    use eda_model::primitive::{Face, Kind, Primitive};
    let mut s = board();
    s.pcb.vias.clear();
    let net = s.pcb.nets[0].id;
    s.pcb.board.primitives.push(Primitive {
        kind: Kind::Pad,
        face: Face::Bottom,
        points: vec![at(24, 10)],
        width: 320000,
        height: 320000,
        net_id: Some(net),
        ..Default::default()
    });
    let layer = Layer::BottomCopper;
    let mut high = Polygon::new(layer, Zone::Pour(net), rect(1, 6, 11, 14));
    high.priority = 3;
    let mut divider = Polygon::new(layer, Zone::Pour(s.pcb.nets[1].id), rect(13, 1, 17, 19));
    divider.priority = 2;
    let mut low = Polygon::new(layer, Zone::Pour(net), rect(9, 7, 28, 13));
    low.priority = 1;
    low.pads = Connect::Direct;
    s.pcb.board.pours.polygons = vec![high, divider, low];
    let rows = pours::report(&s);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.net == net && r.pad_connected));
    assert!(contains(&s, at(4, 10)) && contains(&s, at(15, 10)));

    // An independent pair on the top foil alternates between touching
    // and avoiding the upper rank when its dead contour is reconsidered.
    let top_net = s.pcb.nets[1].id;
    s.pcb.board.primitives.push(Primitive {
        kind: Kind::Pad,
        face: Face::Top,
        points: vec![at(24, 10)],
        width: 320000,
        height: 320000,
        net_id: Some(top_net),
        ..Default::default()
    });
    let mut top = Polygon::new(Layer::TopCopper, Zone::Pour(top_net), rect(1, 6, 11, 14));
    top.priority = 3;
    let mut lower = Polygon::new(top.layer, top.zone, rect(9, 7, 28, 13));
    lower.priority = 1;
    lower.pads = Connect::Direct;
    lower.same_net = Some(eda_model::pcb::SameNet::None);
    let keep = lower.id;
    s.pcb.board.pours.polygons.extend([top, lower]);
    let mixed = pours::report(&s);
    assert_eq!(mixed.len(), 3);
    assert!(mixed.iter().all(|r| r.pad_connected));
    assert!(mixed.iter().any(|r| r.polygon == keep));
    for original in rows {
        assert!(
            mixed
                .iter()
                .any(|r| r.polygon == original.polygon && r.area_mm2 == original.area_mm2)
        );
    }
}

#[test]
fn scoped_region_matrix_uses_current_polygon_copper_and_holes() {
    use eda_engine::checks::physical::pair_limits;
    use eda_model::{
        pcb::{CopperKind, FixedCopper},
        routing::Rule,
        stack::native_um,
    };
    let mut s = board();
    let poly = s.pcb.board.pours.polygons[0].id;
    let id = Id::new_v4();
    let a = s.pcb.nets[0].id;
    let b = s.pcb.nets[1].id;
    s.pcb.board.fixed_copper.push(FixedCopper {
        id,
        kind: CopperKind::Region,
        layer: Layer::BottomCopper,
        net_id: Some(b),
        vertices: rect(6, 4, 8, 6),
        locked: false,
    });
    s.pcb.board.routing.rules.push(Rule {
        name: "Region moat".into(),
        net: Some(b),
        opposing_net: Some(a),
        pair_um: [("region_polygon".into(), eda_model::Microns::whole(750))].into(),
        ..Default::default()
    });
    for (x, y) in [(poly, id), (id, poly)] {
        let p = &pair_limits(&s, x, y)[0];
        assert_eq!(p.matrix, Some((0, "region_polygon")));
        assert_eq!(p.required, native_um(750));
        assert!(p.gap.abs_diff(p.required) <= 1, "{}", p.gap);
    }
    assert!(connected(&s));
    assert!(!contains(&s, at(7, 5)));
    let mut third = s.pcb.nets[1].clone();
    third.id = Id::new_v4();
    third.name = "Other".into();
    s.pcb.board.routing.rules[0].opposing_net = Some(third.id);
    s.pcb.nets.push(third);
    let p = &pair_limits(&s, poly, id)[0];
    assert!(p.matrix.is_none() && p.gap < native_um(750) && p.gap.abs_diff(p.required) <= 1);
    s.pcb.board.pours.polygons[0].voids.push(rect(4, 2, 10, 8));
    assert!(pair_limits(&s, id, poly)[0].gap >= 799999);
    s.pcb.board.pours.polygons[0].shelved = true;
    assert!(pair_limits(&s, id, poly).is_empty());
}

#[test]
fn oblique_region_matrix_keeps_clearance_on_micron_plot_grid() {
    use eda_model::{
        pcb::{CopperKind, FixedCopper},
        routing::Rule,
        stack::native_um,
    };
    use geometry::{P, Shape};
    let mut s = board();
    let region = s.pcb.nets[1].id;
    let polygon = s.pcb.nets[0].id;
    s.pcb.board.routing.rules.push(Rule {
        name: "Oblique".into(),
        net: Some(polygon),
        opposing_net: Some(region),
        pair_um: [("region_polygon".into(), eda_model::Microns::whole(500))].into(),
        ..Default::default()
    });
    for rise in [0, 110, 150, 190, -150] {
        let corners = [
            (4000, 4650),
            (8000, 4650 + rise),
            (8000, 5500 + rise),
            (4000, 5500),
        ];
        let vertices = corners.map(|(x, y)| {
            let axis = if rise == 0 {
                // The plotted right side rounds up at 26.9375001 mm.
                if x == 4000 { 9055315 } else { 10605315 }
            } else {
                native_um(x)
            };
            Point::new(axis, native_um(y as u32) - 1)
        });
        s.pcb.board.fixed_copper = vec![FixedCopper {
            id: Id::new_v4(),
            kind: CopperKind::Region,
            layer: Layer::BottomCopper,
            net_id: Some(region),
            vertices: vertices.to_vec(),
            locked: false,
        }];
        let plotted = |[x, y]: [f64; 2]| P {
            x: (x * 0.00254).round(),
            y: (y * 0.00254).round(),
        };
        let mut min = f64::INFINITY;
        for island in pours::fill(&s).iter() {
            for ring in &island.contours {
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let edge = Shape::Capsule(plotted(a), plotted(b), 0.);
                    for (&p, &q) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
                        let point = |v: Point| plotted([v.x as f64, v.y as f64]);
                        min = min.min(geometry::separation(
                            edge,
                            Shape::Capsule(point(p), point(q), 0.),
                        ));
                    }
                }
            }
        }
        // The vertical sides retain exact 500 µm tangency.
        assert!((min - 500.).abs() < 1e-6, "rise {rise} µm: {min}");
    }
}

#[test]
fn plane_split_and_uncontacted_island_are_distinct() {
    let mut s = board();
    s.pcb.vias.truncate(2);
    for v in &mut s.pcb.vias {
        v.layer_mask = 15;
    }
    let b = &mut s.pcb.board;
    b.stack = eda_model::stack::preset(4);
    b.copper_layers = 4;
    b.stack[1].plane = Some(s.pcb.nets[0].id);
    b.pours.polygons.clear();
    let check = |s: &ProjectState, expected: &[usize], unrouted: usize| {
        let mut counts: Vec<_> = pours::report(s)
            .iter()
            .filter(|i| i.plane)
            .map(|i| i.contacts)
            .collect();
        counts.sort_unstable();
        assert_eq!(counts, expected);
        assert_eq!(
            eda_engine::checks::drc(s)
                .iter()
                .filter(|f| f.rule_id == "DRC_UNROUTED")
                .count(),
            unrouted
        );
        assert_eq!(connected(s), unrouted == 0);
    };
    let cut = |x| Polygon::new(Layer::Inner(1), Zone::Cutout, rect(x, 0, x + 1, 20));
    s.pcb.board.pours.polygons.push(cut(14));
    check(&s, &[1, 1], 1);
    s.pcb.board.pours.polygons.clear();
    check(&s, &[2], 0);
    s.pcb.board.pours.polygons.push(cut(2));
    check(&s, &[0, 2], 0);
    s.pcb.board.pours.polygons.clear();
    check(&s, &[2], 0);
}

fn check_arms(s: &ProjectState, object: Id, surviving: usize, expected: usize) {
    let hits: Vec<_> = eda_engine::checks::drc(s)
        .into_iter()
        .filter(|f| f.rule_id == "DRC_THERMAL_SPOKES" && f.object_ids.contains(&object))
        .collect();
    assert_eq!(hits.len(), usize::from(surviving < expected));
    if let Some(f) = hits.first() {
        assert!(f.object_ids.contains(&s.pcb.board.pours.polygons[0].id));
        assert!(
            f.explanation
                .starts_with(&format!("Only {surviving} of {expected} ")),
            "{}",
            f.explanation
        );
    }
}

#[test]
fn thermal_via_must_overlap_land_and_clear_entire_gap() {
    let mut s = board();
    let via = s.pcb.vias[0].id;
    let p = s.pcb.vias[0].position;
    s.pcb.board.routing.planning.check_thermals = true;
    let z = &mut s.pcb.board.pours.polygons[0];
    z.vias = Connect::Thermal;
    z.neck = 0;
    z.gap = 80000;
    z.spokes = 2;
    // A thin slit leaves the island connected around both ends.
    let slit = |a, b| {
        vec![
            Point::new(p.x + a, p.y - 10000),
            Point::new(p.x + b, p.y - 10000),
            Point::new(p.x + b, p.y + 10000),
            Point::new(p.x + a, p.y + 10000),
        ]
    };
    for (a, b, count) in [
        (150000, 199999, 2),
        (150000, 200000, 1),
        (150000, 200001, 1),
        (200000, 200001, 1),
        (230000, 230001, 1),
        (280000 - mm(0.005), 290000, 1),
        (279999, 280000, 1),
        (280000, 280001, 1),
        (280002, 290000, 2),
    ] {
        s.pcb.board.pours.polygons[0].voids = vec![slit(a, b)];
        check_arms(&s, via, count, 2);
    }
    s.pcb.board.pours.polygons[0].voids.clear();
    s.pcb.board.pours.polygons.push(Polygon::new(
        Layer::BottomCopper,
        Zone::Cutout,
        rect(4, 9, 6, 11),
    ));
    check_arms(&s, via, 2, 2);
    s.pcb.board.pours.polygons.pop();
    use eda_model::primitive::{Face, Kind, Primitive};
    s.pcb.board.primitives.push(Primitive {
        kind: Kind::Cutout,
        face: Face::Mechanical,
        points: rect(4, 9, 6, 11),
        ..Default::default()
    });
    check_arms(&s, via, 2, 2);
}

#[test]
fn thermal_routed_tp2_counts_only_generated_arms() {
    use eda_model::pcb::SameNet::*;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_preview/power_io.edaproj");
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "TP2")
        .unwrap();
    let pad = s.pcb.pads.iter().find(|p| p.component_id == c.id).unwrap();
    let (object, land, net) = (pad.id, pad.footprint_pad_id, pad.net_id.unwrap());
    s.pcb.board.routing.planning.check_thermals = true;
    let outline = |x| vec![xy(x, 21.), xy(30., 21.), xy(30., 27.), xy(x, 27.)];
    let mut z = Polygon::new(Layer::TopCopper, Zone::Pour(net), outline(24.));
    z.neck = 0;
    z.remove_dead = false;
    z.clearance = mm(0.2);
    z.gap = mm(0.2);
    z.width = mm(0.25);
    s.pcb.board.pours.polygons = vec![z];
    for (mode, left, count) in [
        (PolygonsOnly, 24., 2),
        (PolygonsOnly, 26.8, 1),
        (All, 26.8, 2),
        (All, 24., 4),
    ] {
        let z = &mut s.pcb.board.pours.polygons[0];
        z.same_net = Some(mode);
        z.outline = outline(left);
        check_arms(&reopen(&s), object, count, 4);
    }
    let c = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "TP2")
        .unwrap();
    c.rotation = 90.into();
    let p = c.position;
    let pad = s
        .footprints
        .footprints
        .iter_mut()
        .flat_map(|f| &mut f.pads)
        .find(|f| f.id == land)
        .unwrap();
    pad.shape = eda_model::PadShape::Obround;
    pad.width = 600000;
    pad.height = 300000;
    // After rotation the +Y edge is 300000 units from the pad center.
    for (end, count) in [(299999, 4), (300001, 3)] {
        s.pcb.board.pours.polygons[0].voids = vec![vec![
            Point::new(p.x - 10000, p.y + 200000),
            Point::new(p.x + 10000, p.y + 200000),
            Point::new(p.x + 10000, p.y + end),
            Point::new(p.x - 10000, p.y + end),
        ]];
        check_arms(&s, object, count, 4);
    }
}

#[test]
fn incomplete_connections_use_generated_copper_and_resolved_connect_style() {
    use eda_model::{
        pcb::SameNet,
        primitive::{Face, Kind, Primitive},
    };
    let mut s = board();
    s.pcb.board.routing.planning.check_incomplete = true;
    s.pcb.vias.truncate(1);
    let net = s.pcb.nets[0].id;
    let via = s.pcb.vias[0].id;
    let pad = Id::new_v4();
    let track = Id::new_v4();
    let arc = Id::new_v4();
    for (id, kind, points, width) in [
        (pad, Kind::Pad, vec![at(10, 10)], 400000),
        (track, Kind::Line, vec![at(12, 10), at(15, 10)], 120000),
        (arc, Kind::Arc, vec![at(20, 9), at(21, 9)], 120000),
    ] {
        s.pcb.board.primitives.push(Primitive {
            id,
            kind,
            face: Face::Bottom,
            points,
            width,
            height: width,
            net_id: Some(net),
            ..Default::default()
        });
    }
    let poor = |s: &ProjectState| {
        let z = s.pcb.board.pours.polygons[0].id;
        let mut ids = vec![];
        for f in eda_engine::checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_INCOMPLETE_CONNECTION")
        {
            assert_eq!(f.foil, Some(Layer::BottomCopper));
            assert!(f.object_ids.contains(&z));
            ids.push(*f.object_ids.iter().find(|&&id| id != z).unwrap());
        }
        ids.sort();
        ids
    };
    let zone = &mut s.pcb.board.pours.polygons[0];
    zone.pads = Connect::Direct;
    zone.same_net = Some(SameNet::All);
    zone.remove_dead = false;
    zone.neck = 0;
    zone.outline = rect(2, 10, 25, 16);
    assert!(poor(&s).is_empty());
    for p in &mut s.pcb.board.pours.polygons[0].outline {
        p.y += 30000;
    }
    let mut expected = [via, pad, track, arc];
    expected.sort();
    assert_eq!(poor(&s), expected);
    let zone = &mut s.pcb.board.pours.polygons[0];
    zone.pads = Connect::Thermal;
    zone.vias = Connect::Thermal;
    let mut expected = [track, arc];
    expected.sort();
    assert_eq!(poor(&s), expected);
    let zone = &mut s.pcb.board.pours.polygons[0];
    zone.pads = Connect::Direct;
    zone.vias = Connect::Direct;
    zone.outline = rect(2, 4, 25, 16);
    assert!(poor(&s).is_empty());
    // A user void inside a via drill still excludes its center.
    let c = at(5, 10);
    let ring = |r: i64| {
        [(-r, -r), (r, -r), (r, r), (-r, r)]
            .map(|(x, y)| Point::new(c.x + x, c.y + y))
            .to_vec()
    };
    s.pcb.board.pours.polygons[0].voids = vec![ring(50000_i64)];
    assert_eq!(poor(&s), [via]);
    s.pcb.board.pours.polygons[0].voids = vec![ring(240000)];
    assert!(poor(&s).is_empty());
    s.pcb.board.pours.polygons[0].voids.clear();
    s.pcb.board.pours.polygons[0].outline = ring(50000);
    assert!(poor(&s).is_empty());
}

#[test]
fn incomplete_connections_test_centers_on_common_foil_without_splitting_the_net() {
    use eda_engine::{checks, reporting::unavailable};
    use eda_model::primitive::{Kind, Primitive};
    let mut s = board();
    let limits = checks::constraints(&s);
    assert!(unavailable(&s, &limits, "DRC_UNROUTED").is_none());
    assert!(unavailable(&s, &limits, "DRC_INCOMPLETE_CONNECTION").is_some());
    s.pcb.board.routing.planning.check_incomplete = true;
    assert!(unavailable(&s, &limits, "DRC_INCOMPLETE_CONNECTION").is_none());
    s.pcb.board.pours.polygons.clear();
    s.pcb.vias.truncate(2);
    let net = s.pcb.nets[0].id;
    let poor = |s: &ProjectState| {
        eda_engine::checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_INCOMPLETE_CONNECTION")
            .count()
    };
    let c = at(5, 10);
    let offset = |x, y| Point::new(c.x + x, c.y + y);
    for (d, count) in [(200000, 0), (200001, 1), (399999, 1), (400001, 0)] {
        s.pcb.vias[1].position = offset(d, 0);
        assert_eq!(poor(&s), count);
    }
    s.pcb.vias.truncate(1);
    let item = Primitive {
        id: Id::new_v4(),
        net_id: Some(net),
        kind: Kind::Pad,
        width: 600000,
        height: 600000,
        drill: 200000,
        points: vec![c],
        ..Default::default()
    };
    s.pcb.board.primitives.push(item);
    for (d, count) in [(300000, 0), (300001, 1), (499999, 1), (500001, 0)] {
        s.pcb.board.primitives[0].points[0] = offset(d, 0);
        assert_eq!(poor(&s), count);
    }
    s.pcb.board.primitives[0].points[0] = offset(1000000, 0);
    let mut track = eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: net,
        layer: Layer::TopCopper,
        locked: false,
        width: 120000,
        vertices: vec![offset(220000, 0), offset(680000, 0)],
    };
    s.pcb.tracks.push(track.clone());
    assert_eq!(poor(&s), 2);
    // A second, well terminated path changes neither poor contact.
    track.id = Id::new_v4();
    track.vertices = vec![c, offset(500000, 700000), offset(1000000, 0)];
    s.pcb.tracks.push(track);
    assert_eq!(poor(&s), 2);
    s.pcb.tracks[0].vertices = vec![c, offset(1000000, 0)];
    assert_eq!(poor(&s), 0);
    s.pcb.vias.clear();
    s.pcb.board.primitives.clear();
    s.pcb.tracks[1].vertices = vec![offset(500000, 60000), offset(700000, 230000)];
    assert_eq!(poor(&s), 1);
    s.pcb.tracks[1].vertices[0] = offset(500000, 0);
    assert_eq!(poor(&s), 0);
    s.pcb.tracks[1].vertices[0] = offset(500000, 60000);
    s.pcb.tracks[1].layer = Layer::BottomCopper;
    assert_eq!(poor(&s), 0);
    s.pcb.tracks[1].layer = Layer::TopCopper;
    s.pcb.tracks[1].net_id = s.pcb.nets[1].id;
    assert_eq!(poor(&s), 0);
}

#[test]
fn incomplete_connections_exclude_empty_slot_but_accept_centered_termination() {
    let mut s = dual();
    s.pcb.board.routing.planning.check_incomplete = true;
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.pads.iter().any(|p| p.number == "A"))
        .unwrap();
    let pad = fp.pads.iter_mut().find(|p| p.number == "A").unwrap();
    pad.layer_mask = 3;
    pad.drill = mm(0.2);
    pad.width = mm(0.5);
    fp.details.slots.push(eda_model::schematic::PlatedSlot {
        pad: pad.id,
        width: pad.drill,
        height: mm(1.2),
    });
    let net = s.pcb.nets[0].id;
    let z = &mut s.pcb.board.pours.polygons[0];
    z.pads = Connect::Direct;
    z.neck = 0;
    z.remove_dead = false;
    z.outline = vec![
        xy(9.95, 10.3),
        xy(10.05, 10.3),
        xy(10.05, 10.4),
        xy(9.95, 10.4),
    ];
    let poor = |s: &ProjectState| {
        eda_engine::checks::drc(s)
            .iter()
            .filter(|f| f.rule_id == "DRC_INCOMPLETE_CONNECTION")
            .count()
    };
    assert!(contains(&s, xy(10., 10.35)));
    assert_eq!(poor(&s), 0);
    let z = &mut s.pcb.board.pours.polygons[0];
    z.outline[1].x = mm(10.2);
    z.outline[2].x = mm(10.2);
    assert_eq!(poor(&s), 1);
    s.pcb.board.pours.polygons.clear();
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: net,
        layer: Layer::TopCopper,
        width: mm(0.1),
        vertices: vec![xy(8., 10.), xy(10., 10.)],
        locked: false,
    });
    assert_eq!(poor(&s), 0);
    s.pcb.tracks[0].vertices[1] = xy(9.73, 10.);
    assert_eq!(poor(&s), 1);
}

#[test]
fn incomplete_connections_use_true_arc_tangents_and_deduplicate_chords() {
    use eda_model::primitive::{Kind, Primitive};
    let mut s = board();
    s.pcb.vias.clear();
    s.pcb.board.pours.polygons.clear();
    s.pcb.board.routing.planning.check_incomplete = true;
    let net = s.pcb.nets[0].id;
    let arc = Primitive {
        id: Id::new_v4(),
        net_id: Some(net),
        kind: Kind::Arc,
        points: vec![at(10, 10), at(15, 10), at(15, 10), at(5, 10)],
        width: 100000,
        ..Default::default()
    };
    s.pcb.board.primitives.push(arc.clone());
    let mut second = arc.clone();
    second.id = Id::new_v4();
    second.points = vec![at(20, 10), at(25, 10), at(25, 10), at(15, 10)];
    s.pcb.board.primitives.push(second);
    let poor = |s: &ProjectState| {
        eda_engine::checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_INCOMPLETE_CONNECTION")
            .count()
    };
    assert_eq!(poor(&s), 0);
    for p in &mut s.pcb.board.primitives[1].points {
        p.x += 50000;
    }
    assert_eq!(poor(&s), 1);
    s.pcb.board.primitives.pop();
    // Three-point imports preserve an endpoint even if rounding the
    // center shifts its projected position by a native unit.
    s.pcb.board.primitives[0].points[2].x += 1;
    let anchor = s.pcb.board.primitives[0].points[2];
    // Exact 3:4:5 tangent at (13,14). A chord-only test misses it.
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: net,
        layer: Layer::TopCopper,
        width: 100000,
        vertices: vec![at(9, 17), at(17, 11)],
        locked: false,
    });
    assert_eq!(poor(&s), 0);
    for p in &mut s.pcb.tracks[0].vertices {
        p.y += 1;
    }
    assert_eq!(poor(&s), 1);
    s.pcb.tracks[0].vertices = vec![anchor, at(17, 10)];
    assert_eq!(poor(&s), 0);
    s.pcb.tracks.clear();
    let pad = Primitive {
        id: Id::new_v4(),
        net_id: Some(net),
        kind: Kind::Pad,
        points: vec![Point::new(at(10, 15).x, at(10, 15).y + 100000)],
        width: 200000,
        height: 200000,
        ..Default::default()
    };
    s.pcb.board.primitives.push(pad);
    assert_eq!(poor(&s), 0);
    s.pcb.board.primitives[1].points[0].y += 1;
    assert_eq!(poor(&s), 1);
    s.pcb.board.primitives[1].points[0] = at(10, 5);
    assert_eq!(poor(&s), 0);
}

fn stroke_fixture() -> ProjectState {
    let mut s = board();
    s.pcb.board.routing.planning.check_incomplete = true;
    s.pcb.vias.clear();
    s.pcb.board.pours.polygons.clear();
    s
}

fn leg(s: &mut ProjectState, vertices: &[(i64, i64)]) -> Id {
    let id = Id::new_v4();
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id,
        layer: Layer::TopCopper,
        net_id: s.pcb.nets[0].id,
        width: 80000,
        locked: false,
        vertices: vertices
            .iter()
            .map(|(x, y)| Point::new(5000000 + x, 5000000 + y))
            .collect(),
    });
    id
}

fn poor_pair(s: &ProjectState, a: Id, b: Id) -> Option<Point> {
    let hits: Vec<_> = eda_engine::checks::drc(s)
        .into_iter()
        .filter(|f| {
            f.rule_id == "DRC_INCOMPLETE_CONNECTION"
                && f.object_ids.contains(&a)
                && f.object_ids.contains(&b)
        })
        .collect();
    assert!(hits.len() <= 1);
    hits.first().map(|f| f.position.unwrap())
}

#[test]
fn incomplete_connections_distinguish_short_strokes_from_branches() {
    let mut s = stroke_fixture();
    let a = leg(&mut s, &[(-300000, 0), (0, 0)]);
    leg(&mut s, &[(80000, 0), (0, 0)]); // reversed native record, exactly one width
    let b = leg(&mut s, &[(80000, 0), (400000, 0)]);
    assert!(poor_pair(&s, a, b).is_none());
    for x in [0, 40000] {
        leg(&mut s, &[(x, 0), (x, 150000)]);
        assert!(poor_pair(&s, a, b).is_some());
        s.pcb.tracks.last_mut().unwrap().layer = Layer::BottomCopper;
        assert!(poor_pair(&s, a, b).is_none());
        s.pcb.tracks.pop();
    }
    s.pcb.tracks[1].width += 1;
    assert!(poor_pair(&s, a, b).is_some());
    s.pcb.tracks[1].width -= 1;
    s.pcb.tracks[1].vertices[0].x -= 1;
    assert!(poor_pair(&s, a, b).is_some());
    s.pcb.tracks[1].vertices[0].x += 1;
    let mut via = board().pcb.vias.remove(0);
    via.position = Point::new(5040000, 5000000);
    via.net_id = s.pcb.nets[0].id;
    s.pcb.vias.push(via);
    assert!(poor_pair(&s, a, b).is_some());
}

#[test]
fn incomplete_connections_check_all_directions_in_a_faceted_turn() {
    let mut s = stroke_fixture();
    let a = leg(&mut s, &[(-400000, 0), (0, 0)]);
    leg(&mut s, &[(0, 0), (10000, 10000)]);
    leg(&mut s, &[(10000, 10000), (10000, 20000)]);
    let b = leg(&mut s, &[(10000, 20000), (10000, 40000)]);
    assert!(poor_pair(&s, a, b).is_none());
    s.pcb.tracks.pop();
    leg(&mut s, &[(10000, 20000), (0, 30000)]);
    let b = leg(&mut s, &[(0, 30000), (-400000, 30000)]);
    assert!(poor_pair(&s, a, b).is_some());
    // Monotone direction and short chord, but the detour exceeds one width.
    s.pcb.tracks.truncate(1);
    leg(&mut s, &[(0, 0), (60000, 0)]);
    leg(&mut s, &[(60000, 0), (60000, 50000)]);
    let b = leg(&mut s, &[(60000, 50000), (60000, 200000)]);
    assert!(poor_pair(&s, a, b).is_some());
}

#[test]
fn incomplete_connections_do_not_merge_distant_joints_between_same_objects() {
    let mut s = stroke_fixture();
    let a = leg(&mut s, &[(0, 0), (2000000, 0)]);
    let b = leg(
        &mut s,
        &[(0, 0), (0, 900000), (2000000, 900000), (2000000, 50000)],
    );
    for y in [5000000, 5200000] {
        s.pcb.tracks[1].vertices[0].y = y;
        assert!(poor_pair(&s, a, b).unwrap().x > 6900000);
    }
    s.pcb.tracks[1].vertices[3].y = 5000000;
    assert!(poor_pair(&s, a, b).is_none());

    // Repeat against one connected polygon. A sound entry at the left
    // cannot bless the bare edge touched at the right.
    s.pcb.tracks.remove(0);
    s.pcb.tracks[0].vertices[0].y = 5000000;
    s.pcb.tracks[0].vertices[3].y = 5020000;
    let mut z = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(s.pcb.nets[0].id),
        vec![
            Point::new(4000000, 4000000),
            Point::new(7500000, 4000000),
            Point::new(7500000, 5000000),
            Point::new(4000000, 5000000),
        ],
    );
    z.remove_dead = false;
    z.same_net = Some(eda_model::pcb::SameNet::All);
    z.neck = 0;
    let id = z.id;
    s.pcb.board.pours.polygons.push(z);
    assert!(poor_pair(&s, b, id).unwrap().x > 6900000);
}

fn automatic_hatch(hatch: Hatch, style: Connect, at: Point) -> ProjectState {
    let mut s = patterned(hatch);
    let z = &mut s.pcb.board.pours.polygons[0];
    z.pattern.automatic_links = true;
    z.vias = style;
    let mut v = board().pcb.vias.remove(0);
    v.net_id = s.pcb.nets[0].id;
    v.position = at;
    s.pcb.vias.push(v);
    s
}

#[test]
fn hatch_diamond_links_band_and_gap() {
    use std::f64::consts::SQRT_2;
    let c = Point::new(
        (10. * SQRT_2 * 400000.).round() as i64,
        (8. * SQRT_2 * 400000.).round() as i64,
    );
    for style in [Connect::Direct, Connect::Thermal, Connect::None] {
        let s = reopen(&automatic_hatch(Hatch::Grid45, style, c));
        for dx in [-1, 1] {
            for dy in [-1, 1] {
                let sample = |d| contains(&s, Point::new(c.x + dx * d, c.y + dy * d));
                assert_eq!(
                    sample(420000),
                    style != Connect::None,
                    "link {style:?} {dx} {dy}"
                );
                assert_eq!(sample(245000), style != Connect::None, "band {style:?}");
                assert_eq!(sample(180000), style == Connect::Direct, "gap {style:?}");
                assert!(!sample(173000) || style == Connect::Direct);
            }
            for d in [250000, 350000] {
                assert_eq!(
                    contains(&s, Point::new(c.x + dx * d, c.y)),
                    style == Connect::Thermal
                );
                assert_eq!(
                    contains(&s, Point::new(c.x, c.y + dx * d)),
                    style == Connect::Thermal
                );
            }
        }
        assert_eq!(
            pours::fill(&s)[0].contacts.len(),
            usize::from(style != Connect::None)
        );
        assert!(
            !eda_engine::checks::drc(&s)
                .iter()
                .any(|f| f.rule_id.starts_with("DRC_HATCH"))
        );
    }
}

#[test]
fn hatch_obstruction_rejects_only_blocked_links_and_reports_local_failures() {
    let mut s = automatic_hatch(Hatch::Horizontal, Connect::Direct, at(10, 10));
    assert!(contains(&s, at(10, 9)) && contains(&s, at(10, 11)));
    s.pcb.board.pours.polygons[0].voids.push(vec![
        at(9, 9),
        at(11, 9),
        Point::new(11 * 400000, 3700000),
        Point::new(9 * 400000, 3700000),
    ]);
    assert!(!contains(&s, Point::new(4000000, 3750000)));
    assert!(contains(&s, at(10, 11)));
    s.pcb.board.pours.polygons[0].vias = Connect::Thermal;
    let drc = |s: &ProjectState| {
        eda_engine::checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id.starts_with("DRC_HATCH"))
            .collect::<Vec<_>>()
    };
    assert_eq!(drc(&s).len(), 1, "{:?}", drc(&s));
    assert_eq!(drc(&s)[0].rule_id, "DRC_HATCH_RELIEF");
    assert!(
        pours::fill(&s)
            .iter()
            .any(|i| i.contacts.contains(&s.pcb.vias[0].id))
    );
    s.pcb.board.pours.polygons[0]
        .voids
        .push(rect(9, 11, 11, 12));
    assert!(drc(&s).iter().any(|f| f.rule_id == "DRC_HATCH_CONNECTION"));
    assert!(!contains(&s, at(10, 10)));
    s.pcb.board.pours.polygons[0].vias = Connect::None;
    assert!(drc(&s).is_empty());
}

#[test]
fn hatch_native_migration_and_atomic_pair_limit() {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    let mut s = automatic_hatch(Hatch::Vertical, Connect::Direct, at(10, 10));
    let mut doc = encode_pcb(&s.pcb).unwrap();
    let marker = doc
        .streams
        .values_mut()
        .flatten()
        .find(|r| r.tag == 40)
        .unwrap()
        .fields
        .iter_mut()
        .find(|f| f.id == 30)
        .unwrap();
    assert!(marker.required);
    marker.id = 8;
    assert!(decode_pcb(&doc).is_err());
    s.pcb.board.pours.polygons[0].pattern.automatic_links = false;
    let mut s = reopen(&s);
    assert!(!contains(&s, at(9, 10)));
    let via = s.pcb.vias[0].clone();
    s.pcb.vias.extend((0..4096).map(|_| Via {
        id: Id::new_v4(),
        ..via.clone()
    }));
    let mut polygons = s.pcb.board.pours.polygons.clone();
    polygons[0].pattern.automatic_links = true;
    let mut engine = Engine::new(s);
    let rev = engine.revision();
    assert!(
        engine
            .execute(
                rev,
                Command::SetPolygons {
                    polygons: polygons.clone()
                }
            )
            .unwrap_err()
            .to_string()
            .contains("4096")
    );
    assert_eq!(rev, engine.revision());
    assert_eq!(engine.undo_tip(), None);
    polygons[0].outline = rect(12, 2, 28, 18);
    engine
        .execute(rev, Command::SetPolygons { polygons })
        .unwrap();
}

#[test]
fn hatch_nearby_lands_and_via_use_real_contacts() {
    for style in [Connect::Direct, Connect::Thermal, Connect::None] {
        let mut s = dual();
        let net = s.pcb.nets[0].id;
        let mut v = board().pcb.vias.remove(0);
        v.net_id = net;
        v.position = xy(15., 10.);
        s.pcb.vias.push(v);
        let mut z = Polygon::new(
            Layer::TopCopper,
            Zone::Pour(net),
            vec![xy(2., 2.), xy(28., 2.), xy(28., 18.), xy(2., 18.)],
        );
        z.remove_dead = false;
        z.pads = style;
        z.vias = style;
        z.pattern = PourPattern {
            mode: PourMode::Hatched,
            hatch: Hatch::Horizontal,
            grid_size: mm(4.),
            track_width: mm(0.3),
            ..Default::default()
        };
        s.pcb.board.pours.polygons = vec![z];
        s = reopen(&s);
        assert_eq!(
            pours::fill(&s)[0].contacts.len(),
            if style == Connect::None { 0 } else { 5 },
            "{style:?}"
        );
        s.pcb.vias[0].position = xy(14.14213562, 11.3137085);
        s.pcb.board.pours.polygons[0].pattern.hatch = Hatch::Grid45;
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                assert_eq!(
                    contains(&s, xy(14.14213562 + x, 11.3137085 + y)),
                    style != Connect::None,
                    "{style:?} {x} {y}"
                );
            }
        }
    }
}

#[test]
fn hatch_grid_movement_override_and_history() {
    let mut s = dual();
    let component_id = s
        .pcb
        .components
        .iter()
        .find(|c| c.position == xy(10., 10.))
        .unwrap()
        .id;
    let mut z = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(s.pcb.nets[0].id),
        vec![xy(2., 2.), xy(28., 2.), xy(28., 18.), xy(2., 18.)],
    );
    z.pattern.mode = PourMode::Hatched;
    z.pattern.hatch = Hatch::Grid90;
    z.pattern.grid_size = mm(4.);
    z.surface = Some(Connect::Direct);
    z.pads = Connect::None;
    s.pcb.board.pours.polygons = vec![z];
    let mut e = Engine::new(s);
    assert!(contains(e.snapshot(), xy(10., 9.)));
    e.execute(
        e.revision(),
        Command::MovePcbComponent {
            component_id,
            position: eda_engine::Coordinate {
                x: "14".into(),
                y: "14".into(),
                unit: eda_model::Unit::Millimeter,
            },
            rotation: 30.into(),
            bottom: false,
        },
    )
    .unwrap();
    assert!(!contains(e.snapshot(), xy(10., 9.)));
    assert!(contains(e.snapshot(), xy(14., 13.)));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(contains(e.snapshot(), xy(10., 9.)));
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(contains(&reopen(e.snapshot()), xy(14., 13.)));
}

#[test]
fn hatch_foreign_via_and_track_do_not_fake_a_local_contact() {
    let mut s = automatic_hatch(Hatch::Vertical, Connect::Direct, at(10, 10));
    let mut foreign = board().pcb.vias.remove(0);
    foreign.net_id = s.pcb.nets[1].id;
    foreign.position = at(9, 10);
    s.pcb.vias.push(foreign);
    assert!(contains(&s, at(11, 10)));
    assert!(!contains(&s, at(9, 10)));
    s.pcb.vias[0].position = at(14, 10);
    assert!(contains(&s, at(13, 10)));
    assert!(!contains(&s, at(11, 10)));
    s.pcb.board.pours.polygons[0].pattern.min_length = 20_000_000;
    s.pcb.tracks.push(eda_model::Track {
        id: Id::new_v4(),
        layer: Layer::BottomCopper,
        net_id: s.pcb.nets[0].id,
        locked: false,
        vertices: vec![at(14, 10), at(16, 10)],
        width: 120000,
        width_nm: None,
    });
    assert!(geometry::connected_copper(&s, s.pcb.vias[0].id).contains(&s.pcb.tracks[0].id));
    assert!(
        eda_engine::checks::drc(&s).iter().any(
            |f| f.rule_id == "DRC_HATCH_CONNECTION" && f.object_ids.contains(&s.pcb.vias[0].id)
        )
    );
}

#[test]
fn hatch_oversized_spokes_cannot_short_the_relief() {
    let mut s = automatic_hatch(Hatch::Grid90, Connect::Thermal, xy(10., 10.));
    for (count, width, diameter, gap) in
        [(4, 1.2, 1., 0.25), (2, 1.8, 1., 0.25), (4, 0.6, 0.5, 0.15)]
    {
        let radius = (diameter + gap) / 2.;
        s.pcb.vias[0].diameter = mm(diameter);
        s.pcb.vias[0].drill = mm(diameter / 2.);
        for angle in [0, 45] {
            let p = &mut s.pcb.board.pours.polygons[0];
            p.width = mm(width);
            p.gap = mm(gap);
            p.thermal_angle = Some(angle);
            p.spokes = count;
            let mut saved = reopen(&s);
            let contact = |s: &ProjectState| {
                pours::fill(s)
                    .iter()
                    .any(|i| i.contacts.contains(&s.pcb.vias[0].id))
            };
            let reported = |s: &ProjectState| {
                eda_engine::checks::drc(s).iter().any(|f| {
                    f.rule_id == "DRC_HATCH_RELIEF" && f.object_ids.contains(&s.pcb.vias[0].id)
                })
            };
            assert!(!contact(&saved) && reported(&saved));
            for a in 0..360 {
                let (y, x) = (a as f64).to_radians().sin_cos();
                assert!(!contains(&saved, xy(10. + radius * x, 10. + radius * y)));
            }
            saved.pcb.board.pours.polygons[0].width = mm(0.3);
            assert!(contact(&saved) && !reported(&saved));
        }
    }
}
