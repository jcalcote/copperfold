use eda_engine::{Command, Engine, eco, geometry, pours, solder_mask};
use eda_model::{
    Id, Layer, Point,
    pcb::{Polygon, Zone},
    primitive::{Face, Kind, Primitive},
};
fn at(x: i64, y: i64) -> Point {
    Point::new(x * 393701, y * 393701)
}
fn board() -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    Engine::new(eda_format::project_io::load_project(&path).unwrap())
}
fn place(e: &mut Engine, p: Primitive) -> Id {
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: None,
            item: Some(p),
        },
    )
    .unwrap()
    .changed_object_ids[0]
}
fn reopen(e: &Engine) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Power.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let s = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(s.pcb.board, e.snapshot().pcb.board);
    assert_eq!(s.pcb.vias, e.snapshot().pcb.vias);
}
#[test]
fn free_lands_connect_pours_without_a_component() {
    let mut e = board();
    let net = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .unwrap()
        .id;
    let polygons = [Layer::TopCopper, Layer::BottomCopper]
        .map(|l| {
            Polygon::new(
                l,
                Zone::Pour(net),
                vec![at(2, 22), at(20, 22), at(20, 28), at(2, 28)],
            )
        })
        .to_vec();
    e.execute(e.revision(), Command::SetPolygons { polygons })
        .unwrap();
    let via = Primitive {
        kind: Kind::Via,
        face: Face::Multi,
        points: vec![at(6, 25)],
        net_id: Some(net),
        width: 320000,
        drill: 120000,
        ..Default::default()
    };
    let v = place(&mut e, via.clone());
    assert_eq!(
        pours::fill(e.snapshot())
            .iter()
            .filter(|i| i.contacts.contains(&v))
            .count(),
        2
    );
    let pad = Primitive {
        kind: Kind::Pad,
        points: vec![at(11, 25)],
        height: 630000,
        width: 630000,
        drill: 310000,
        ..via
    };
    let hole = place(&mut e, pad.clone());
    let smd = place(
        &mut e,
        Primitive {
            face: Face::Top,
            points: vec![at(16, 25)],
            drill: 0,
            rectangular: true,
            ..pad.clone()
        },
    );
    let s = e.snapshot();
    let copper = geometry::copper(s);
    assert!(geometry::connected_copper(s, v).contains(&hole));
    assert!(
        copper
            .iter()
            .any(|p| p.object_id == hole && p.drill.is_some())
    );
    for layer in [1, 2] {
        let mask = solder_mask::openings(s, &copper, layer, 0);
        assert!(mask.iter().any(|p| p.object_id == hole));
        let paste = solder_mask::paste_openings(s, &copper, layer, 0);
        assert_eq!(paste.iter().any(|p| p.object_id == smd), layer == 1);
        assert!(!paste.iter().any(|p| p.object_id == hole));
    }
    assert!(eco::propose(s, e.revision()).rows.is_empty());
    reopen(&e);
    let rev = e.revision();
    assert!(
        e.execute(
            rev,
            Command::EditPrimitive {
                object_id: Some(hole),
                item: Some(Primitive {
                    drill: pad.width,
                    ..pad
                })
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), rev);
}
#[test]
fn arcs_preserve_radius_direction_and_net() {
    let mut e = board();
    let net_id = Some(e.snapshot().pcb.nets[0].id);
    let line = Primitive {
        kind: Kind::Line,
        net_id,
        width: 120000,
        points: vec![at(4, 24), at(10, 24)],
        ..Default::default()
    };
    let l = place(&mut e, line);
    let mut arc = Primitive {
        kind: Kind::Arc,
        net_id,
        width: 120000,
        points: vec![at(10, 22), at(12, 22), at(10, 26), at(8, 22)],
        ..Default::default()
    };
    let path = arc.path();
    assert_eq!(path[0], at(10, 24));
    assert_eq!(path.last(), Some(&at(8, 22)));
    let id = place(&mut e, arc.clone());
    assert!(geometry::connected_copper(e.snapshot(), l).contains(&id));
    arc.clockwise = true;
    assert!(arc.path().len() > 2 * path.len());
    arc.face = Face::BottomOverlay;
    arc.net_id = None;
    let id = place(&mut e, arc);
    assert!(
        eda_engine::legend::strokes(e.snapshot(), true)
            .iter()
            .any(|s| s.owner == id)
    );
    assert!(
        !geometry::copper(e.snapshot())
            .iter()
            .any(|s| s.object_id == id)
    );
    reopen(&e);
}
#[test]
fn selective_keepout_uses_layer_and_object_type() {
    let mut e = board();
    assert!(
        !eda_engine::checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_BOARD_KEEPOUT")
    );
    let net = e.snapshot().pcb.nets[0].id;
    let net_id = Some(net);
    let via = place(
        &mut e,
        Primitive {
            kind: Kind::Via,
            face: Face::Multi,
            points: vec![at(5, 25)],
            net_id,
            width: 320000,
            drill: 120000,
            ..Default::default()
        },
    );
    let line = place(
        &mut e,
        Primitive {
            kind: Kind::Line,
            points: vec![at(4, 25), at(10, 25)],
            net_id,
            width: 120000,
            ..Default::default()
        },
    );
    let mut area = Primitive {
        kind: Kind::KeepoutFill,
        face: Face::Multi,
        points: vec![at(3, 23), at(12, 27)],
        restrictions: [false, true, false, false, false],
        width: 100000,
        ..Default::default()
    };
    let id = place(&mut e, area.clone());
    let hits = |e: &Engine| {
        eda_engine::keepout::violations(e.snapshot(), &geometry::copper(e.snapshot()))
            .into_iter()
            .map(|(_, id, _)| id)
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(&e), vec![via]);
    assert!(
        eda_engine::checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_BOARD_KEEPOUT" && f.object_ids.contains(&via))
    );
    area.restrictions = [true, false, false, false, true];
    for f in [Face::Bottom, Face::Top] {
        area.face = f;
        e.execute(
            e.revision(),
            Command::EditPrimitive {
                object_id: Some(id),
                item: Some(area.clone()),
            },
        )
        .unwrap();
        assert_eq!(hits(&e), if f == Face::Top { vec![line] } else { vec![] });
    }
    assert!(
        eda_engine::checks::route_preview_warning(
            e.snapshot(),
            net,
            Layer::TopCopper,
            100000,
            at(5, 25),
            &[at(8, 25)]
        )
        .unwrap()
        .contains("keepout")
    );
    let mut z = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(net),
        vec![at(4, 24), at(10, 24), at(10, 26), at(4, 26)],
    );
    z.remove_dead = false;
    e.execute(e.revision(), Command::SetPolygons { polygons: vec![z] })
        .unwrap();
    assert!(pours::fill(e.snapshot()).is_empty());
    reopen(&e);
}
#[test]
fn physical_voids_and_rounded_outline() {
    let mut e = board();
    let pts = vec![at(0, 0), at(50, 0), at(50, 30), at(0, 30)];
    let rounded = eda_engine::board_shape::round_corner(&pts, 0, at(2, 2)).unwrap();
    assert_eq!(rounded.first(), Some(&at(0, 2)));
    assert!(rounded.contains(&at(2, 0)));
    assert!(rounded.iter().all(|q| q.x >= 0 && q.y >= 0));
    let cut = Primitive {
        kind: Kind::Cutout,
        face: Face::Mechanical,
        width: 393701,
        points: vec![at(4, 23), at(9, 23), at(9, 27), at(4, 27)],
        ..Default::default()
    };
    place(&mut e, cut.clone());
    let slot = Primitive {
        kind: Kind::Slot,
        points: vec![at(12, 25), at(18, 25)],
        ..cut.clone()
    };
    let id = place(&mut e, slot.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::EditPrimitive {
                object_id: Some(id),
                item: Some(Primitive {
                    points: vec![at(6, 25), at(15, 25)],
                    ..slot
                })
            }
        )
        .is_err()
    );
    let mut z = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(e.snapshot().pcb.nets[0].id),
        cut.points,
    );
    z.remove_dead = false;
    e.execute(e.revision(), Command::SetPolygons { polygons: vec![z] })
        .unwrap();
    assert!(pours::fill(e.snapshot()).is_empty());
    let scene = eda_engine::mechanical::Scene::build(e.snapshot(), None).unwrap();
    let board = scene
        .surfaces
        .iter()
        .find(|s| s.layer == eda_engine::mechanical::Layer::Board)
        .unwrap();
    assert!(!board.triangles.iter().any(|t| {
        let sides = [0, 1, 2].map(|i| {
            let [x, y, _] = t[i];
            let [a, b, _] = t[(i + 1) % 3];
            (a - x) * (25.1 - y) - (b - y) * (15.16 - x)
        });
        sides.iter().all(|s| *s > 0.) || sides.iter().all(|s| *s < 0.)
    }));
    reopen(&e);
}
#[test]
fn layer_marks_are_independent_of_copper_and_survive_undo() {
    let mut e = board();
    let old = geometry::copper(e.snapshot()).len();
    let mask = Primitive {
        kind: Kind::Mask,
        face: Face::Bottom,
        points: vec![at(6, 24)],
        width: 800000,
        height: 400000,
        rectangular: true,
        ..Default::default()
    };
    let m = place(&mut e, mask.clone());
    let p = place(
        &mut e,
        Primitive {
            kind: Kind::Paste,
            face: Face::Top,
            ..mask
        },
    );
    let text = Primitive {
        kind: Kind::Text,
        face: Face::BottomOverlay,
        points: vec![at(9, 26)],
        width: 55000,
        height: 390000,
        text: "REV 2".into(),
        mirror_x: true,
        ..Default::default()
    };
    let t = place(&mut e, text);
    let dim = place(
        &mut e,
        Primitive {
            kind: Kind::Dimension,
            face: Face::Mechanical,
            points: vec![at(0, 0), at(50, 0), at(20, -3)],
            height: 393701,
            width: 50000,
            ..Default::default()
        },
    );
    let s = e.snapshot();
    let copper = geometry::copper(s);
    assert_eq!(copper.len(), old);
    for bit in [1, 2] {
        let mask = solder_mask::openings(s, &copper, bit, 0);
        assert_eq!(mask.iter().any(|c| c.object_id == m), bit == 2);
        let paste = solder_mask::paste_openings(s, &copper, bit, 0);
        assert_eq!(paste.iter().any(|c| c.object_id == p), bit == 1);
        assert!(!paste.iter().any(|c| c.object_id == m));
    }
    let ink = eda_engine::legend::strokes(s, true)
        .into_iter()
        .filter(|l| l.owner == t)
        .collect::<Vec<_>>();
    assert!(!ink.is_empty() && ink.iter().all(|l| l.to.x < l.from.x));
    let lines = eda_engine::legend::drawing(s, Face::Mechanical);
    assert!(lines.iter().all(|l| l.owner == dim));
    assert!(lines.len() > 20);
    reopen(&e);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(eda_engine::legend::drawing(e.snapshot(), Face::Mechanical).is_empty());
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(
        eda_engine::legend::drawing(e.snapshot(), Face::Mechanical).len(),
        lines.len()
    );
}
#[test]
fn arc_clearance_is_one_finding_per_object_pair() {
    let mut e = board();
    let a = place(
        &mut e,
        Primitive {
            kind: Kind::Arc,
            points: vec![at(10, 25), at(12, 25), at(12, 25), at(12, 25)],
            width: 120000,
            ..Default::default()
        },
    );
    let b = place(
        &mut e,
        Primitive {
            kind: Kind::Line,
            points: vec![at(7, 25), at(13, 25)],
            width: 120000,
            ..Default::default()
        },
    );
    let findings = eda_engine::checks::drc(e.snapshot());
    let hits: Vec<_> = findings
        .iter()
        .filter(|f| {
            f.rule_id == "DRC_CLEARANCE" && f.object_ids.contains(&a) && f.object_ids.contains(&b)
        })
        .collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].measured, Some(0));
}
