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
    assert!(pours::fill(e.snapshot()).is_empty()); // via alone has no path to a pad
    let pad = Primitive {
        kind: Kind::Pad,
        points: vec![at(11, 25)],
        height: 630000,
        width: 630000,
        drill: 310000,
        ..via
    };
    let hole = place(&mut e, pad.clone());
    assert_eq!(
        pours::fill(e.snapshot())
            .iter()
            .filter(|i| i.contacts.contains(&v))
            .count(),
        2
    );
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

fn replace(e: &mut Engine, id: Id, item: Primitive) {
    e.execute(
        e.revision(),
        Command::EditPrimitive {
            object_id: Some(id),
            item: Some(item),
        },
    )
    .unwrap();
}

#[test]
fn unassigned_through_via_keeps_bore_tenting_clearance_and_identity() {
    let mut e = board();
    let net = e.snapshot().pcb.nets[0].id;
    let mut via = Primitive {
        kind: Kind::Via,
        face: Face::Multi,
        points: vec![at(37, 4)],
        width: 314960,
        drill: 157480,
        tented: [true, false],
        ..Default::default()
    };
    assert!(eda_engine::primitive::touching_nets(e.snapshot(), &via).is_empty());
    let id = place(&mut e, via.clone());
    let s = e.snapshot();
    let copper = geometry::copper(s);
    let land = copper.iter().find(|c| c.object_id == id).unwrap();
    assert!(land.drill.is_some() && land.net_id.is_none());
    assert_eq!(land.layers, 3);
    for bit in [1, 2] {
        assert_eq!(
            solder_mask::openings(s, &copper, bit, 0)
                .iter()
                .any(|c| c.object_id == id),
            bit == 2
        );
        assert!(
            !solder_mask::paste_openings(s, &copper, bit, 0)
                .iter()
                .any(|c| c.object_id == id)
        );
    }
    reopen(&e);
    via.net_id = Some(net);
    replace(&mut e, id, via.clone());
    assert!(
        e.snapshot()
            .pcb
            .vias
            .iter()
            .any(|v| v.id == id && v.net_id == net)
    );
    assert!(!e.snapshot().pcb.board.primitives.iter().any(|v| v.id == id));
    via.net_id = None;
    replace(&mut e, id, via);
    let mut area = Primitive {
        kind: Kind::KeepoutFill,
        face: Face::Multi,
        points: vec![at(37, 3), at(39, 5)],
        restrictions: [false, true, false, false, false],
        width: 1,
        ..Default::default()
    };
    let owner = place(&mut e, area.clone());
    for (gap, blocked) in [(100, true), (210, false)] {
        area.points[0].x = at(37, 3).x + 157480 + eda_model::stack::native_um(gap);
        replace(&mut e, owner, area.clone());
        assert_eq!(
            eda_engine::checks::drc(e.snapshot())
                .iter()
                .any(|f| f.rule_id == "DRC_BOARD_KEEPOUT" && f.object_ids.contains(&id)),
            blocked
        );
    }
    reopen(&e);
}

fn route(net_id: Id) -> Command {
    use eda_model::Unit;
    Command::CommitRoute {
        net_id,
        layer: Layer::TopCopper,
        width: "0.50".into(),
        width_unit: Unit::Millimeter,
        vertices: [at(34, 4), at(40, 4)]
            .into_iter()
            .map(|p| eda_engine::Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: Unit::Native,
            })
            .collect(),
        radius_um: None,
        auto_neck: false,
        remove_antennas: false,
        loop_removal: eda_engine::LoopRemoval::Off,
        push_vias: false,
        push_obstacles: false,
        walkaround: false,
    }
}

#[test]
fn keepout_preview_commit_and_batch_use_the_stroke_edge() {
    let mut e = board();
    let net = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .unwrap()
        .id;
    let mut area = Primitive {
        kind: Kind::KeepoutFill,
        points: vec![at(36, 4), at(38, 6)],
        restrictions: [true, false, false, false, false],
        width: 1,
        ..Default::default()
    };
    area.points[0].y += eda_model::stack::native_um(350);
    let owner = place(&mut e, area.clone());
    let blocked = |e: &Engine| {
        eda_engine::checks::route_preview_warning(
            e.snapshot(),
            net,
            Layer::TopCopper,
            196850,
            at(34, 4),
            &[at(40, 4)],
        )
        .is_some_and(|r| r.contains("keepout"))
    };
    assert!(blocked(&e));
    let rev = e.revision();
    assert!(e.execute(rev, route(net)).is_err());
    assert_eq!(rev, e.revision());
    area.points[0].y += eda_model::stack::native_um(110);
    replace(&mut e, owner, area.clone());
    assert!(!blocked(&e));
    let id = e
        .execute(e.revision(), route(net))
        .unwrap()
        .changed_object_ids[0];
    area.points[0].y -= eda_model::stack::native_um(110);
    replace(&mut e, owner, area);
    assert!(
        eda_engine::checks::drc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "DRC_BOARD_KEEPOUT" && f.object_ids.contains(&id))
    );
}

#[test]
fn pad_auto_and_connected_drag_retain_route_and_refuse_locked_arm() {
    let mut e = board();
    let net = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .unwrap()
        .id;
    let track = e
        .execute(e.revision(), route(net))
        .unwrap()
        .changed_object_ids[0];
    let pad = Primitive {
        kind: Kind::Pad,
        points: vec![at(40, 4)],
        width: 590550,
        height: 393700,
        rotation: 90,
        rectangular: true,
        net_id: Some(net),
        ..Default::default()
    };
    assert_eq!(
        eda_engine::primitive::touching_nets(e.snapshot(), &pad),
        [net].into()
    );
    let id = place(&mut e, pad);
    let mask_geometry = |e: &Engine| {
        let s = e.snapshot();
        let mask = solder_mask::openings(s, &geometry::copper(s), 1, 0);
        let land = mask.iter().find(|c| c.object_id == id).unwrap();
        let geometry::Shape::Rect(a, b) = land.shape else {
            panic!("expected rectangular aperture")
        };
        assert_eq!((b.x - a.x, b.y - a.y), (393700., 590550.));
        land.shape.center()
    };
    assert_eq!(mask_geometry(&e), at(40, 4));
    e.execute(
        e.revision(),
        Command::DragFreePad {
            id,
            position: at(40, 5),
        },
    )
    .unwrap();
    let t = e
        .snapshot()
        .pcb
        .tracks
        .iter()
        .find(|t| t.id == track)
        .unwrap();
    assert_eq!(*t.vertices.last().unwrap(), at(40, 5));
    assert_eq!(mask_geometry(&e), at(40, 5));
    assert!(geometry::connected_copper(e.snapshot(), id).contains(&track));
    let mut state = e.snapshot().clone();
    state
        .pcb
        .tracks
        .iter_mut()
        .find(|t| t.id == track)
        .unwrap()
        .locked = true;
    let mut locked = Engine::new(state);
    let rev = locked.revision();
    assert!(
        locked
            .execute(
                rev,
                Command::DragFreePad {
                    id,
                    position: at(40, 6)
                }
            )
            .is_err()
    );
    assert_eq!(locked.revision(), rev);
    reopen(&e);
}

fn through_pad() -> Primitive {
    Primitive {
        kind: Kind::Pad,
        points: vec![at(37, 4)],
        face: Face::Multi,
        width: 393701,
        height: 393701,
        drill: 118110,
        ..Default::default()
    }
}

#[test]
fn drag_checks_only_changed_bores_including_free_pads() {
    let mut e = board();
    let pad = Primitive {
        net_id: Some(e.snapshot().pcb.nets[0].id),
        ..through_pad()
    };
    let id = place(&mut e, pad.clone());
    place(
        &mut e,
        Primitive {
            kind: Kind::Via,
            points: vec![at(40, 4)],
            ..pad
        },
    );
    let rev = e.revision();
    assert!(
        e.execute(
            rev,
            Command::DragFreePad {
                id,
                position: at(40, 4)
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), rev);
    e.execute(
        rev,
        Command::DragFreePad {
            id,
            position: at(38, 4),
        },
    )
    .unwrap();
    reopen(&e);
}
#[test]
fn wide_land_auto_and_restrictions_follow_actual_foil_and_owner() {
    let mut e = board();
    let nets = [e.snapshot().pcb.nets[0].id, e.snapshot().pcb.nets[1].id];
    for (face, net) in [(Face::Top, nets[0]), (Face::Bottom, nets[1])] {
        place(
            &mut e,
            Primitive {
                kind: Kind::Line,
                points: vec![at(38, 3), at(38, 5)],
                width: 118110,
                net_id: Some(net),
                face,
                ..Default::default()
            },
        );
    }
    let p = Primitive {
        lands_um: vec![(Layer::TopCopper, 2400)],
        ..through_pad()
    };
    assert_eq!(
        eda_engine::primitive::touching_nets(e.snapshot(), &p),
        [nets[0]].into()
    );
    let id = place(&mut e, p);
    for (face, i, violation) in [
        (Face::Top, 2, false),
        (Face::Top, 3, true),
        (Face::Bottom, 3, false),
    ] {
        let mut restrictions = [false; 5];
        restrictions[i] = true;
        let k = place(
            &mut e,
            Primitive {
                kind: Kind::KeepoutFill,
                points: vec![at(38, 3), at(39, 5)],
                width: 1,
                face,
                restrictions,
                ..Default::default()
            },
        );
        assert_eq!(
            eda_engine::checks::drc(e.snapshot())
                .iter()
                .any(|f| f.object_ids.contains(&id)
                    && f.object_ids.contains(&k)
                    && f.rule_id == "DRC_BOARD_KEEPOUT"),
            violation
        );
    }
    reopen(&e);
}
#[test]
fn net_assignment_cannot_change_via_process_or_lands() {
    for micro in [true, false] {
        let mut state = board().snapshot().clone();
        state.pcb.board.stack = eda_model::stack::preset(2);
        state.pcb.board.stack[0]
            .via_types
            .push(eda_model::stack::ViaType {
                end: Layer::BottomCopper,
                micro,
                lands_um: if micro {
                    vec![]
                } else {
                    vec![(Layer::TopCopper, 1200)]
                },
            });
        let mut e = Engine::new(state);
        let net = e.snapshot().pcb.nets[0].id;
        for assigned in [true, false] {
            let mut p = Primitive {
                kind: Kind::Via,
                net_id: assigned.then_some(net),
                ..through_pad()
            };
            let id = place(&mut e, p.clone());
            p.net_id = (!assigned).then_some(net);
            let rev = e.revision();
            assert!(
                e.execute(
                    rev,
                    Command::EditPrimitive {
                        object_id: Some(id),
                        item: Some(p)
                    }
                )
                .is_err()
            );
            assert_eq!(e.revision(), rev);
            reopen(&e);
        }
    }
}

#[test]
fn dimension_reference_lifetime_and_measurements() {
    use eda_model::primitive::{Axis, Reference, Units};
    let mut e = board();
    let a = Point::new(1181102, 1574803);
    let b = Point::new(2362205, 3149606);
    let pad = Primitive {
        kind: Kind::Pad,
        face: Face::Top,
        width: 100000,
        height: 100000,
        points: vec![a],
        ..Default::default()
    };
    let owner = place(&mut e, pad.clone());
    let substitute = place(&mut e, pad.clone());
    let mut dim = Primitive {
        kind: Kind::Dimension,
        face: Face::Mechanical,
        width: 39000,
        height: 390000,
        points: vec![a, b, at(5, 10)],
        ..Default::default()
    };
    assert_eq!(dim.value().unwrap(), "5.00 MM");
    dim.axis = Axis::Horizontal;
    assert_eq!(dim.value().unwrap(), "3.00 MM");
    let marks = eda_engine::legend::marks(&dim);
    assert_eq!(marks[2].from.y, marks[2].to.y);
    dim.axis = Axis::Vertical;
    assert_eq!(dim.value().unwrap(), "4.00 MM");
    dim.axis = Axis::Aligned;
    dim.units = Units::Mil;
    dim.precision = Some(3);
    assert_eq!(dim.value().unwrap(), "196.850 MIL");
    dim.references = [Some(Reference { owner, feature: 0 }), None];
    let id = place(&mut e, dim.clone());
    reopen(&e);
    let primitive = |e: &Engine, id| {
        e.snapshot()
            .pcb
            .board
            .primitives
            .iter()
            .find(|q| q.id == id)
            .cloned()
    };
    let edit = |id, item| Command::EditPrimitive {
        object_id: Some(id),
        item,
    };
    let shifted = Primitive {
        points: vec![at(4, 4)],
        ..pad
    };
    e.execute(e.revision(), edit(substitute, Some(shifted.clone())))
        .unwrap();
    assert_eq!(primitive(&e, id).unwrap().points[0], a);
    e.execute(e.revision(), edit(owner, Some(shifted.clone())))
        .unwrap();
    dim = primitive(&e, id).unwrap();
    assert_eq!(dim.points, vec![at(4, 4), b, at(5, 10)]);
    dim.locked = true;
    e.execute(e.revision(), edit(id, Some(dim.clone())))
        .unwrap();
    let rev = e.revision();
    assert!(e.execute(rev, edit(owner, None)).is_err());
    assert!(
        e.execute(
            rev,
            edit(
                owner,
                Some(Primitive {
                    points: vec![a],
                    ..shifted
                })
            )
        )
        .is_err()
    );
    assert_eq!(e.revision(), rev);
    dim.locked = false;
    e.execute(rev, edit(id, Some(dim.clone()))).unwrap();
    let rev = e.revision();
    assert!(e.execute(rev, edit(owner, None)).is_err());
    assert_eq!(e.revision(), rev);
    for delete in [false, true] {
        let result = e
            .execute(
                e.revision(),
                Command::ResolveDimensions {
                    command: Box::new(edit(owner, None)),
                    delete,
                },
            )
            .unwrap();
        assert!(primitive(&e, owner).is_none());
        let d = primitive(&e, id);
        assert_eq!(d.is_none(), delete);
        if let Some(d) = d {
            assert_eq!(d.references, [None; 2]);
            assert_eq!(d.points, dim.points)
        }
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
        assert_eq!(primitive(&e, id), Some(dim.clone()));
    }
    reopen(&e);
    let mut invalid = e.snapshot().clone();
    invalid
        .pcb
        .board
        .primitives
        .iter_mut()
        .find(|q| q.id == id)
        .unwrap()
        .points[0] = a;
    assert!(eda_format::project_io::validate_project(&invalid).is_err());
}

#[test]
fn profile_curves_clear_true_radius_and_revise() {
    let board_points = [at(0, 0), at(50, 0), at(50, 30), at(0, 30)];
    let arc = eda_engine::board_shape::revise_corner(&board_points, 3, at(1, 29)).unwrap();
    let revised = eda_engine::board_shape::revise_corner(&arc, 5, at(2, 28)).unwrap();
    assert_eq!(
        revised,
        eda_engine::board_shape::round_corner(&board_points, 3, at(2, 28)).unwrap()
    );
    let mut e = board();
    let cut = Primitive {
        kind: Kind::Cutout,
        face: Face::Mechanical,
        width: 1,
        points: vec![at(12, 2), at(16, 2), at(16, 5), at(12, 5)],
        corner_radii: vec![0, 0, 0, 196850],
        ..Default::default()
    };
    assert!(cut.path().len() > 10);
    place(&mut e, cut);
    for b in [at(25, 3), at(25, 5)] {
        let slot = Primitive {
            kind: Kind::Slot,
            face: Face::Mechanical,
            width: 393701,
            points: vec![at(20, 3), b],
            ..Default::default()
        };
        let path = slot.path();
        let ring = path.iter().copied().map(Into::into).collect::<Vec<_>>();
        for i in 0..360 {
            let t = (i as f64).to_radians();
            let q = geometry::P {
                x: b.x as f64 + t.cos() * 196850.5,
                y: b.y as f64 + t.sin() * 196850.5,
            };
            assert!(geometry::inside_polygon(q, &ring));
        }
        if b.y == at(25, 3).y {
            place(&mut e, slot);
        }
    }
    reopen(&e)
}

#[test]
fn kicad_internal_profiles_and_process_rectangles() {
    let dir = tempfile::tempdir().unwrap();
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for file in std::fs::read_dir(&source).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    let original = std::fs::read_to_string(source.join("Dual.kicad_pcb")).unwrap();
    let convert = |extra: &str| {
        std::fs::write(
            dir.path().join("Dual.kicad_pcb"),
            format!(
                "{} {extra})",
                original.trim_end().strip_suffix(')').unwrap()
            ),
        )
        .unwrap();
        eda_engine::kicad_project::convert_project(&dir.path().join("Dual.kicad_pro"))
    };
    let slot = "(gr_line(start 42 42)(end 46 42)(layer Edge.Cuts))
(gr_arc(start 46 42)(mid 46.5 42.5)(end 46 43)(layer Edge.Cuts))
(gr_line(start 46 43)(end 42 43)(layer Edge.Cuts))
(gr_arc(start 42 43)(mid 41.5 42.5)(end 42 42)(layer Edge.Cuts))";
    let rect = "(gr_rect(start 42 45)(end 46 48)(layer Edge.Cuts))";
    let windows=["F.Mask","B.Mask","F.Paste","B.Paste"].map(|layer|format!("(gr_rect(start 42 42)(end 46 45)(stroke(width 0)(type solid))(fill yes)(layer {layer}))")).join("");
    let (s, _) = convert(&format!("{slot}{rect}{windows}")).unwrap();
    let items = &s.pcb.board.primitives;
    let slot_item = items.iter().find(|o| o.kind == Kind::Slot).unwrap();
    assert_eq!(slot_item.width, 393701);
    assert_eq!(
        slot_item.profile.iter().filter(|s| s.mid.is_some()).count(),
        2
    );
    assert!(
        slot_item.points[0]
            .x
            .abs_diff(slot_item.points[1].x)
            .abs_diff(1574803)
            <= 1
    );
    assert_eq!(items.iter().filter(|o| o.cut()).count(), 2);
    assert_eq!(items.iter().filter(|o| o.aperture()).count(), 4);
    reopen(&Engine::new(s));
    for bad in [
        format!("{rect}{rect}"),
        format!("{rect}(gr_rect(start 43 46)(end 45 47)(layer Edge.Cuts))"),
        format!("{rect}(gr_line(start 42 42)(end 43 43)(layer Edge.Cuts))"),
        windows.replace("width 0", "width 0.01"),
        rect.replace("42 45", "24 15"),
    ] {
        assert!(convert(&bad).is_err(), "{bad}")
    }
}

#[test]
fn move_board_with_external_dimension_and_revision_guard() {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    use eda_model::primitive::Reference;
    let mut e = board();
    let pcb = &e.snapshot().pcb;
    let dimension = Primitive {
        kind: Kind::Dimension,
        face: Face::Mechanical,
        width: 35000,
        height: 350000,
        points: vec![pcb.board.outline[0], pcb.board.outline[1], at(22, -3)],
        references: [0, 1].map(|feature| {
            Some(Reference {
                owner: pcb.id,
                feature,
            })
        }),
        text_position: Some(at(21, -4)),
        ..Default::default()
    };
    let id = place(&mut e, dimension.clone());
    let original = e.snapshot().pcb.board.clone();
    let tx = e
        .execute(
            e.revision(),
            Command::MoveBoard {
                offset: eda_engine::Coordinate {
                    x: "1".into(),
                    y: "2".into(),
                    unit: eda_model::Unit::Millimeter,
                },
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    let moved = e.snapshot().pcb.board.clone();
    let d = moved.primitives.iter().find(|o| o.id == id).unwrap();
    assert_eq!(d.references, dimension.references);
    let shift = |q: &Point| Point::new(q.x + 393701, q.y + 787402);
    assert_eq!(
        d.points,
        dimension.points.iter().map(shift).collect::<Vec<_>>()
    );
    assert_eq!(d.text_position, dimension.text_position.as_ref().map(shift));
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.board, original);
    e.execute(e.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.board, moved);
    reopen(&e);
    for (id, required) in [(18, false), (9, true)] {
        let mut doc = encode_pcb(&e.snapshot().pcb).unwrap();
        let f = doc
            .streams
            .get_mut("Board/Data")
            .unwrap()
            .iter_mut()
            .find(|r| r.tag == 40)
            .unwrap()
            .fields
            .iter_mut()
            .find(|f| f.id == 18)
            .unwrap();
        f.required = required;
        f.id = id;
        assert!(decode_pcb(&doc).is_err());
    }
}

#[test]
fn legacy_slots_read_and_intersecting_profiles_cannot_publish() {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    let mut e = board();
    place(
        &mut e,
        Primitive {
            kind: Kind::Slot,
            face: Face::Mechanical,
            width: 393701,
            points: vec![at(20, 3), at(25, 3)],
            ..Default::default()
        },
    );
    let mut doc = encode_pcb(&e.snapshot().pcb).unwrap();
    doc.streams
        .get_mut("Board/Data")
        .unwrap()
        .iter_mut()
        .find(|r| r.tag == 40)
        .unwrap()
        .fields
        .iter_mut()
        .find(|f| f.id == 18)
        .unwrap()
        .id = 9;
    assert_eq!(decode_pcb(&doc).unwrap().board, e.snapshot().pcb.board);
    let mut cut = Primitive {
        kind: Kind::Cutout,
        face: Face::Mechanical,
        width: 1,
        points: vec![at(12, 2), at(16, 2), at(16, 5), at(12, 5)],
        corner_radii: vec![0, 0, 0, 200000],
        ..Default::default()
    };
    place(&mut e, cut.clone());
    let mut bad = e.snapshot().clone();
    cut.id = Id::new_v4();
    bad.pcb.board.primitives.push(cut);
    assert!(eda_format::project_io::validate_project(&bad).is_err());
    assert!(encode_pcb(&bad.pcb).is_err());
    assert!(
        eda_engine::checks::drc(&bad)
            .iter()
            .any(|f| f.rule_id == "DRC_BOARD_EDGE")
    );
    let path = tempfile::tempdir().unwrap();
    assert!(eda_format::project_io::save_all(&path.path().join("Bad.edaproj"), &bad).is_err());
}
