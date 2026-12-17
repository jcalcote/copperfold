#[path = "support/layout.rs"]
mod layout;
use eda_engine::{
    Command, Engine, checks,
    library::packages::{self, Family},
    placement::{self, Action},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{stack::native_um as u, *};
use layout::{dual, field};
fn run(e: &mut Engine, spec: Action) {
    e.execute(e.revision(), Command::BoardTools { spec })
        .unwrap();
}
fn reopen(e: &Engine) -> ProjectState {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("example.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let s = load_project(&path).unwrap();
    assert_eq!(s.pcb, e.snapshot().pcb);
    s
}
#[test]
fn room_limits() {
    let mut s = dual();
    let id = s.pcb.components[0].id;
    s.pcb.board.placement.rooms[0].max_height_um = 2000;
    let bad = |s: &ProjectState| checks::drc(s).iter().any(|f| f.rule_id == "DRC_PLACEMENT");
    assert!(bad(&s));
    s.pcb.board.placement.heights_um.insert(id, 2100);
    assert!(bad(&s));
    s.pcb.board.placement.heights_um.insert(id, 1900);
    assert!(!bad(&s));
    s.pcb.board.placement.clearance_um = 12000;
    assert!(bad(&s));
    s.pcb.board.placement.clearance_um = 100;
    assert!(!bad(&s));
    let mut plan = s.pcb.board.placement.clone();
    plan.locked.push(s.pcb.components[1].id);
    let spec = Action::Transform {
        members: plan.locked.clone(),
        origin: s.pcb.components[1].position,
        delta: Point::new(u(200), 0),
        rotation: 90,
        flip: true,
        room: Some("B".into()),
    };
    assert!(placement::preview(&s, &spec).unwrap().pcb.components[1].bottom);
    let mut e = Engine::new(s);
    run(&mut e, Action::Configure { plan });
    let before = e.revision();
    assert!(e.execute(before, Command::BoardTools { spec }).is_err());
    assert_eq!(e.revision(), before);
    reopen(&e);
}
#[test]
fn channel_tracks() {
    let mut s = dual();
    s.pcb.components[1].position.x += u(400);
    let mut e = Engine::new(s);
    let action = Action::Replicate {
        source: "A".into(),
        target: "B".into(),
        routing: true,
    };
    run(&mut e, action.clone());
    let s = reopen(&e);
    assert_eq!(s.pcb.tracks.len(), 2);
    let dx = s.pcb.components[1].position.x - s.pcb.components[0].position.x;
    assert!(dx.abs_diff(u(10000)) <= 1);
    for (a, b) in s.pcb.tracks[0]
        .vertices
        .iter()
        .zip(&s.pcb.tracks[1].vertices)
    {
        assert_eq!(Point::new(a.x + dx, a.y), *b)
    }
    assert!(placement::preview(&s, &action).is_err());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.tracks.len(), 1);
}
#[test]
fn patterns() {
    for family in packages::FAMILIES {
        let mut g = family.preset();
        let p = packages::generate(&g).unwrap();
        assert_eq!(p.footprint.pads.len(), p.symbol.pins.len());
        let first = &p.footprint.pads[0];
        assert!(
            first.position.x < 0 && first.position.y > 0,
            "pin one must be at upper left in board coordinates"
        );
        if family == Family::Qfn {
            assert_eq!(p.footprint.process_windows.len(), 4)
        }
        if family == Family::Pga {
            g.slot_um = 1200;
            assert_eq!(
                packages::generate(&g)
                    .unwrap()
                    .footprint
                    .details
                    .slots
                    .len(),
                36
            )
        }
        g.pitch_um = 1;
        assert!(packages::generate(&g).is_err());
    }
}
#[test]
fn escape() {
    let s = field(Family::Bga);
    let pads = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.number.starts_with('C'))
        .map(|p| p.id)
        .collect::<Vec<_>>();
    assert_eq!(pads.len(), 6);
    let action = Action::Fanout {
        pads,
        dx_um: 635,
        dy_um: 635,
        layer: Layer::Inner(1),
        run_um: 5000,
        horizontal: false,
    };
    let mut e = Engine::new(s);
    run(&mut e, action.clone());
    let s = reopen(&e);
    assert_eq!((s.pcb.tracks.len(), s.pcb.vias.len()), (12, 6));
    assert!(placement::preview(&s, &action).is_err());
    let findings = checks::drc(&s);
    assert!(findings.is_empty(), "{:?}", findings.first());
}
#[test]
fn thermal() {
    let s = field(Family::Qfn);
    let pad = s.pcb.pads.last().unwrap().id;
    let action = |pitch_um| Action::Thermal {
        pad,
        rows: 2,
        columns: 2,
        pitch_um,
    };
    assert!(placement::preview(&s, &action(4000)).is_err());
    let mut e = Engine::new(s);
    run(&mut e, action(1200));
    assert_eq!(reopen(&e).pcb.vias.len(), 4);
}

#[test]
fn shield_pair_and_collision() {
    let mut s = field(Family::Bga);
    let id = Id::new_v4();
    let n = s.pcb.nets[1].id;
    s.pcb.tracks.push(Track {
        locked: false,
        id,
        net_id: s.pcb.nets[0].id,
        layer: Layer::TopCopper,
        width: u(250),
        vertices: vec![Point::new(u(5000), u(6000)), Point::new(u(15000), u(6000))],
    });
    let action = |offset_um| Action::Shield {
        track_id: id,
        segment: 0,
        net: n,
        offset_um,
        pitch_um: 2000,
        both: true,
    };
    assert!(placement::preview(&s, &action(100)).is_err());
    let mut guard = action(1200);
    if let Action::Shield { pitch_um, .. } = &mut guard {
        *pitch_um = 0
    }
    let plain = placement::preview(&s, &guard).unwrap();
    assert_eq!((plain.pcb.tracks.len(), plain.pcb.vias.len()), (3, 0));
    let mut e = Engine::new(s);
    run(&mut e, action(1200));
    let s = reopen(&e);
    assert_eq!((s.pcb.tracks.len(), s.pcb.vias.len()), (3, 12));
    assert!(s.pcb.vias.iter().all(|v| v.net_id == n));
}
#[test]
fn inner_land_diameter_and_drill_limit() {
    let s = field(Family::Pga);
    let pad = s.pcb.pads[0].id;
    let action = |d| {
        let mut plan = s.pcb.board.placement.clone();
        plan.inner
            .insert(pad, vec![(Layer::Inner(1), d), (Layer::Inner(2), 0)]);
        Action::Configure { plan }
    };
    assert!(placement::preview(&s, &action(700)).is_err());
    let mut e = Engine::new(s.clone());
    run(&mut e, action(1900));
    let state = reopen(&e);
    assert!(eda_engine::geometry::lands(&state).iter().any(|c|c.object_id==pad&&c.layers==4&&matches!(c.shape,eda_engine::geometry::Shape::Circle(_,r) if r==u(1900) as f64/2.)));
}
#[test]
fn import_placement_lock() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    let tmp = tempfile::tempdir().unwrap();
    for p in std::fs::read_dir(root).unwrap() {
        let path = p.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, tmp.path().join(path.file_name().unwrap())).unwrap();
        }
    }
    let path = tmp.path().join("Dual.kicad_pcb");
    let old = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        path,
        old.replacen(
            "(footprint \"Board:Edited\"",
            "(footprint \"Board:Edited\" (locked yes)",
            1,
        ),
    )
    .unwrap();
    let (s, _) =
        eda_engine::kicad_project::convert_project(&tmp.path().join("Dual.kicad_pro")).unwrap();
    assert_eq!(reopen(&Engine::new(s)).pcb.board.placement.locked.len(), 1);
}
#[test]
fn routed_room_translation_and_cancel() {
    let s = dual();
    let a = &s.pcb.board.placement.rooms[0];
    let spec = Action::Transform {
        members: a.members.clone(),
        origin: a.outline[0],
        delta: Point::new(0, u(200)),
        rotation: 0,
        flip: false,
        room: Some(a.name.clone()),
    };
    let next = placement::preview(&s, &spec).unwrap();
    assert_eq!(
        next.pcb.tracks[0].vertices[0].y,
        s.pcb.tracks[0].vertices[0].y + u(200)
    );
    let mut locked = s;
    locked.pcb.tracks[0].locked = true;
    assert!(placement::preview(&locked, &spec).is_err());
}

#[test]
fn replicate_remaps_local_net_and_via() {
    let mut s = dual();
    let mut local = s.pcb.nets[0].clone();
    local.id = Id::new_v4();
    local.name = "LOCAL_B".into();
    local.member_pad_ids.clear();
    for p in s
        .pcb
        .pads
        .iter_mut()
        .filter(|p| p.component_id == s.pcb.components[1].id && p.net_id.is_some())
    {
        p.net_id = Some(local.id);
        local.member_pad_ids.push(p.id);
        s.pcb.nets[0].member_pad_ids.retain(|&id| id != p.id);
    }
    s.pcb.nets.push(local.clone());
    let t = &s.pcb.tracks[0];
    s.pcb.vias.push(Via {
        micro: None,
        locked: false,
        id: Id::new_v4(),
        net_id: t.net_id,
        position: t.vertices[1],
        diameter: u(600),
        drill: u(300),
        layer_mask: 3,
        tented: [true; 2],
        testpoints: [false; 4],
    });
    let mut engine = Engine::new(s);
    run(
        &mut engine,
        Action::Replicate {
            source: "A".into(),
            target: "B".into(),
            routing: true,
        },
    );
    let result = reopen(&engine);
    assert_eq!(result.pcb.tracks[1].net_id, local.id);
    assert_eq!(result.pcb.vias[1].net_id, local.id);
    assert_eq!(
        result.pcb.vias[1].position,
        result.pcb.tracks[1].vertices[1]
    );
}
