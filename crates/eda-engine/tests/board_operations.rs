use eda_engine::{Command, Coordinate, Engine, checks, geometry, solder_mask};
use eda_format::model_codec::{decode_pcb, encode_pcb};
use eda_model::{Point, ProjectState, Unit, pcb::PadFaces, placement::Room};
fn fixture() -> ProjectState {
    eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn mm(x: i32, y: i32) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Millimeter,
    }
}
#[test]
fn translate_routed_room_and_reject_locked_member() {
    let mut s = fixture();
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap();
    let id = c.id;
    let room = Room {
        locked: false,
        members_locked: false,
        placement_only: true,
        name: "Probes".into(),
        outline: [(40, 6), (45, 6), (45, 10), (40, 10)]
            .map(|(x, y)| mm(x, y).to_native().unwrap())
            .to_vec(),
        members: vec![id],
        max_height_um: 0,
        exclude_others: false,
    };
    s.pcb.board.placement.rooms.push(room.clone());
    let command = Command::MoveBoard { offset: mm(1, 2) };
    let mut engine = Engine::new(s.clone());
    engine.execute(engine.revision(), command.clone()).unwrap();
    let d = mm(1, 2).to_native().unwrap();
    let t = |a: Point| Point::new(a.x + d.x, a.y + d.y);
    let after = engine.snapshot();
    assert_eq!(
        after.pcb.board.placement.rooms[0].outline,
        room.outline.into_iter().map(t).collect::<Vec<_>>()
    );
    for (a, b) in s.pcb.components.iter().zip(&after.pcb.components) {
        assert_eq!((a.id, t(a.position)), (b.id, b.position));
    }
    assert!(checks::drc(after).is_empty());
    assert_eq!(
        decode_pcb(&encode_pcb(&after.pcb).unwrap()).unwrap(),
        after.pcb
    );
    s.pcb.board.placement.locked.push(id);
    let mut engine = Engine::new(s.clone());
    assert!(engine.execute(engine.revision(), command).is_err());
    assert_eq!(engine.snapshot().pcb, s.pcb);
}

#[test]
fn per_face_apertures_roundtrip_and_flip() {
    let s = fixture();
    let lands = geometry::lands(&s);
    let pad = lands.iter().find(|p| p.drill.is_some()).unwrap().object_id;
    let mut engine = Engine::new(s);
    engine
        .execute(
            engine.revision(),
            Command::SetPadFaces {
                pad_id: pad,
                faces: PadFaces {
                    solder: [Some(0), None],
                    tented: [false, true],
                    no_paste: false,
                },
                paste_expansion: None,
            },
        )
        .unwrap();
    let mut s = engine.snapshot().clone();
    assert_eq!(decode_pcb(&encode_pcb(&s.pcb).unwrap()).unwrap(), s.pcb);
    let parent = s
        .pcb
        .pads
        .iter()
        .find(|p| p.id == pad)
        .unwrap()
        .component_id;
    for bottom in [false, true] {
        s.pcb
            .components
            .iter_mut()
            .find(|c| c.id == parent)
            .unwrap()
            .bottom = bottom;
        let lands = geometry::lands(&s);
        for layer in [1, 2] {
            let open = solder_mask::openings(&s, &lands, layer, 10000);
            assert_eq!(
                open.iter().any(|o| o.object_id == pad),
                (layer == 2) == bottom
            );
        }
    }
}
#[test]
fn invalid_or_coincident_bore_is_atomic() {
    let mut e = Engine::new(fixture());
    for (x, y, ok) in [(0, 0, false), (3, 3, true), (3, 3, false), (42, 8, false)] {
        let rev = e.revision();
        let result = e.execute(
            rev,
            Command::SetMountingHole {
                hole_id: None,
                position: mm(x, y),
                diameter: "3.2".into(),
                unit: Unit::Millimeter,
                mask_open: Some([true, true]),
            },
        );
        assert_eq!(result.is_ok(), ok, "{result:?}");
        if !ok {
            assert_eq!(e.revision(), rev);
        }
    }
    assert_eq!(e.snapshot().pcb.board.mounting_holes.len(), 1);
}

#[test]
fn rigid_move_preserves_generated_membership() {
    let mut s = fixture();
    let trial = eda_model::Id::new_v4();
    for id in [s.pcb.tracks[0].id, s.pcb.vias[0].id] {
        s.pcb.board.routing.generated.insert(id, trial);
    }
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), Command::MoveBoard { offset: mm(1, 0) })
        .unwrap();
    assert_eq!(
        e.snapshot().pcb.board.routing.generated,
        s.pcb.board.routing.generated
    );
    assert!(checks::drc(e.snapshot()).is_empty());
}

#[test]
fn board_move_guards_locks_and_each_foil() {
    use eda_model::{
        Layer,
        primitive::{Face, Kind, Primitive},
        stack::ViaType,
    };
    let mut s = fixture();
    let command = Command::MoveBoard { offset: mm(1, 0) };
    let blocked = |s: &ProjectState| {
        let mut e = Engine::new(s.clone());
        let rev = e.revision();
        assert!(e.execute(rev, command.clone()).is_err());
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot().pcb, s.pcb);
    };
    s.pcb.board.primitives.push(Primitive {
        id: eda_model::Id::new_v4(),
        kind: Kind::Line,
        face: Face::TopOverlay,
        points: vec![
            Point::new(2_000_000, 2_000_000),
            Point::new(3_000_000, 2_000_000),
        ],
        width: 40000,
        locked: true,
        ..Default::default()
    });
    blocked(&s);
    s.pcb.board.primitives.clear();
    s.pcb.components.clear();
    s.pcb.pads.clear();
    s.pcb.tracks.clear();
    let mut via = s.pcb.vias.pop().unwrap();
    s.pcb.vias.clear();
    s.pcb.board.outline[0].x = 787402;
    s.pcb.board.outline[3].x = 787402;
    let position = Point::new(1181103, 2_000_000);
    let lands_um = vec![(Layer::TopCopper, 3500)];
    s.pcb.board.primitives.push(Primitive {
        id: eda_model::Id::new_v4(),
        kind: Kind::Pad,
        face: Face::Multi,
        points: vec![position],
        width: 400000,
        height: 400000,
        drill: 200000,
        lands_um: lands_um.clone(),
        ..Default::default()
    });
    blocked(&s);
    s.pcb.board.primitives.clear();
    via.position = position;
    via.layer_mask = 3;
    via.diameter = 400000;
    via.drill = 200000;
    s.pcb.vias.push(via);
    s.pcb.board.stack = s.pcb.board.stackup();
    s.pcb.board.stack[0].via_types = vec![ViaType {
        micro: false,
        end: Layer::BottomCopper,
        lands_um,
    }];
    assert!(geometry::lands(&s).len() > 1);
    blocked(&s);
}
