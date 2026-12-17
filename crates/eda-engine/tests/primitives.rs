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
