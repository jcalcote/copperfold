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
        exact_span: false,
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
        width_nm: None,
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
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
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

#[test]
fn room_geometry_group_and_position_locks_have_separate_lifetimes() {
    let mut s = dual();
    let c = s.pcb.components[1].id;
    let mut plan = s.pcb.board.placement.clone();
    plan.rooms[1].members_locked = true;
    s.pcb.board.placement = plan.clone();
    let mut engine = Engine::new(s);
    let rev = engine.revision();
    assert!(
        engine
            .execute(
                rev,
                Command::MovePcbComponent {
                    component_id: c,
                    position: eda_engine::Coordinate {
                        x: "20".into(),
                        y: "10.2".into(),
                        unit: Unit::Millimeter
                    },
                    rotation: 90,
                    bottom: false
                }
            )
            .is_err()
    );
    assert_eq!(engine.revision(), rev);
    let whole = Action::Transform {
        members: vec![c],
        origin: engine.snapshot().pcb.components[1].position,
        delta: Point::new(0, u(100)),
        rotation: 90,
        flip: false,
        room: Some("B".into()),
    };
    run(&mut engine, whole.clone());
    let mut plan = reopen(&engine).pcb.board.placement;
    plan.rooms[1].locked = true;
    run(&mut engine, Action::Configure { plan: plan.clone() });
    assert!(placement::preview(engine.snapshot(), &whole).is_err());
    let mut remove = plan.clone();
    remove.rooms.pop();
    assert!(placement::preview(engine.snapshot(), &Action::Configure { plan: remove }).is_err());
    plan.rooms[1].locked = false;
    plan.locked.push(c);
    run(&mut engine, Action::Configure { plan: plan.clone() });
    plan.rooms.pop();
    run(&mut engine, Action::Configure { plan });
    assert!(reopen(&engine).pcb.board.placement.locked.contains(&c));
}

#[test]
fn copy_requires_contiguous_owned_copper_and_preserves_references() {
    let mut s = dual();
    let copy = Action::Replicate {
        source: "A".into(),
        target: "B".into(),
        routing: true,
    };
    let mut stray = s.pcb.tracks[0].clone();
    stray.id = Id::new_v4();
    for p in &mut stray.vertices {
        p.y += u(1500);
    }
    s.pcb.tracks.push(stray);
    assert!(placement::preview(&s, &copy).is_err());
    s.pcb.tracks.pop();
    let mut branch = s.pcb.tracks[0].clone();
    branch.id = Id::new_v4();
    branch.vertices[1].y += u(6000);
    s.pcb.tracks.push(branch);
    assert!(placement::preview(&s, &copy).is_err());
    s.pcb.tracks.pop();
    let reference = s.pcb.components[1].designator.clone();
    s.pcb.board.placement.rooms[1].outline[2].y += u(300);
    s.pcb.components[1].bottom = true;
    let next = placement::preview(&s, &copy).unwrap();
    assert_eq!(next.schematic, s.schematic);
    assert_eq!(next.pcb.components[1].designator, reference);
    assert!(!next.pcb.components[1].bottom);
    let rooms = &next.pcb.board.placement.rooms;
    assert_eq!(rooms[0].outline[2].y, rooms[1].outline[2].y);
    s.pcb.board.placement.locked.push(s.pcb.components[1].id);
    assert!(placement::preview(&s, &copy).is_err());
}

#[test]
fn two_rows_are_ordered_and_exact_span_is_never_downgraded() {
    let mut s = field(Family::Bga);
    let row = |letter: char| {
        s.pcb
            .pads
            .iter()
            .filter(|p| p.component_id == s.pcb.components[0].id && p.number.starts_with(letter))
            .map(|p| p.id)
            .collect::<Vec<_>>()
    };
    let (c, d) = (row('C'), row('D'));
    let fan = |pads, dy_um, exact_span| Action::Fanout {
        pads,
        dx_um: 635,
        dy_um,
        layer: Layer::Inner(1),
        run_um: 0,
        horizontal: false,
        exact_span,
    };
    let first = fan(c.clone(), 635, true);
    assert!(placement::preview(&s, &first).is_err());
    s.pcb.board.stack[0].via_types.push(stack::ViaType {
        end: Layer::Inner(1),
        micro: false,
        lands_um: vec![],
    });
    let next = placement::preview(&s, &first).unwrap();
    assert!(next.pcb.vias.iter().all(|v| v.layer_mask == 5));
    let mut e = Engine::new(next);
    let before = e.revision();
    let mixed = fan(vec![d[0], c[0]], 635, true);
    assert!(
        e.execute(before, Command::BoardTools { spec: mixed })
            .is_err()
    );
    assert_eq!(e.revision(), before);
    assert_eq!(e.snapshot().pcb.vias.len(), 6);
    run(&mut e, fan(d.clone(), -635, true));
    let next = reopen(&e);
    assert_eq!(next.pcb.vias.len(), 12);
    assert_eq!(next.pcb.tracks.len(), 12);
    for (id, t) in d.iter().zip(&next.pcb.tracks[6..]) {
        assert_eq!(
            next.pcb.pads.iter().find(|p| p.id == *id).unwrap().net_id,
            Some(t.net_id)
        );
        assert_eq!(t.vertices[1].y - t.vertices[0].y, -u(635));
    }
}

#[test]
fn omitted_grid_positions_and_slot_limits() {
    let mut g = Family::Pga.preset();
    g.omit = vec!["A1".into(), "B2".into()];
    g.slot_um = 1200;
    let f = packages::generate(&g).unwrap().footprint;
    assert_eq!(f.pads[0].number, "A2");
    assert_eq!(f.details.slots.len(), 34);
    g.omit.push("A1".into());
    assert!(packages::generate(&g).is_err());
    let mut s = field(Family::Pga);
    let p = &s.pcb.pads[0];
    s.footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == s.pcb.components[0].footprint_id)
        .unwrap()
        .details
        .slots
        .push(eda_model::schematic::PlatedSlot {
            pad: p.footprint_pad_id,
            width: u(800),
            height: u(1200),
        });
    let mut plan = s.pcb.board.placement.clone();
    plan.inner.insert(p.id, vec![(Layer::Inner(1), 0)]);
    assert!(placement::preview(&s, &Action::Configure { plan }).is_err());
}

#[test]
fn unused_land_requests_retain_contacts_and_planes() {
    let mut s = field(Family::Pga);
    let id = s.pcb.pads[0].id;
    let center = eda_engine::geometry::lands(&s)
        .into_iter()
        .find(|c| c.object_id == id)
        .unwrap()
        .shape
        .center();
    let layer = Layer::Inner(2);
    let net_id = s.pcb.pads[0].net_id.unwrap();
    s.pcb.board.placement.inner.insert(id, vec![(layer, 0)]);
    assert_eq!(eda_engine::export::omitted_lands(&s), vec![(id, layer)]);
    s.pcb.tracks.push(Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id,
        layer,
        width: u(250),
        vertices: vec![center, Point::new(center.x - u(1000), center.y)],
    });
    assert!(eda_engine::export::omitted_lands(&s).is_empty());
    s.pcb.tracks.clear();
    s.pcb.board.stack[2].plane = Some(net_id);
    assert!(eda_engine::export::omitted_lands(&s).is_empty());
    s.pcb.board.stack[2].plane = None;
    s.pcb.board.placement.inner.clear();
    assert!(eda_engine::export::omitted_lands(&s).is_empty());
}

#[test]
fn copy_requires_distinct_occurrences_unobstructed_rooms_and_matching_stacks() {
    let copy = Action::Replicate {
        source: "A".into(),
        target: "B".into(),
        routing: true,
    };
    let mut bad = dual();
    bad.pcb.components[1].source_component_id = bad.pcb.components[0].source_component_id;
    assert!(placement::preview(&bad, &copy).is_err());
    for x in [12000, 22000] {
        let mut bad = dual();
        bad.pcb.board.fixed_copper.push(pcb::FixedCopper {
            id: Id::new_v4(),
            kind: pcb::CopperKind::Fill,
            layer: Layer::TopCopper,
            net_id: Some(bad.pcb.tracks[0].net_id),
            locked: false,
            vertices: pcb::FixedCopper::rectangle(
                Point::new(u(x), u(8500)),
                Point::new(u(x + 500), u(9500)),
            ),
        });
        assert!(placement::preview(&bad, &copy).is_err());
    }
    let mut s = dual();
    let b = &mut s.pcb;
    b.board.copper_layers = 4;
    b.board.stack = stack::preset(4);
    let pad = b
        .pads
        .iter()
        .find(|p| p.component_id == b.components[0].id && p.number == "K")
        .unwrap();
    let def = s
        .footprints
        .footprints
        .iter_mut()
        .flat_map(|f| &mut f.pads)
        .find(|d| d.id == pad.footprint_pad_id)
        .unwrap();
    def.layer_mask = 3;
    def.drill = u(400);
    def.shape = PadShape::Circle;
    def.width = u(850);
    def.height = u(850);
    b.board.placement.inner.insert(
        pad.id,
        vec![(Layer::Inner(1), 1800), (Layer::Inner(2), 1600)],
    );
    b.tracks[0].layer = Layer::Inner(1);
    b.tracks[0].vertices[0].x += u(800);
    assert!(placement::preview(&s, &copy).is_err());
    let other = s
        .pcb
        .pads
        .iter()
        .find(|p| p.component_id == s.pcb.components[1].id && p.number == "K")
        .unwrap();
    s.pcb.board.placement.inner.insert(
        other.id,
        vec![(Layer::Inner(2), 1600), (Layer::Inner(1), 1800)],
    );
    let next = placement::preview(&s, &copy).unwrap();
    assert!(
        eda_engine::geometry::connected_copper(&next, other.id).contains(&next.pcb.tracks[1].id)
    );
    for entries in s.pcb.board.placement.inner.values_mut() {
        entries.push((Layer::Inner(1), 1800));
    }
    assert!(placement::preview(&s, &copy).is_err());
}

#[test]
fn stacked_barrel_and_foil_land_are_one_contact_for_preview_and_fanout() {
    let mut s = field(Family::Pga);
    let pad = &s.pcb.pads[0];
    let id = pad.id;
    let p = eda_engine::geometry::lands(&s)[0].shape.center();
    s.pcb
        .board
        .placement
        .inner
        .insert(id, vec![(Layer::Inner(1), 1100), (Layer::Inner(2), 0)]);
    let fanout = Action::Fanout {
        pads: vec![id],
        dx_um: -1270,
        dy_um: 0,
        layer: Layer::Inner(1),
        run_um: 0,
        horizontal: true,
        exact_span: false,
    };
    assert!(placement::preview(&s, &fanout).is_err());
    s.pcb.tracks.push(Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        layer: Layer::Inner(2),
        net_id: pad.net_id.unwrap(),
        width: u(250),
        vertices: vec![
            Point::new(p.x - u(800), p.y),
            Point::new(p.x - u(1300), p.y),
        ],
    });
    assert!(eda_engine::export::omitted_lands(&s).is_empty());
}

#[test]
fn thermal_containment_checks_the_actual_land_on_the_package_foil() {
    let mut s = field(Family::Qfn);
    let thermal = Action::Thermal {
        pad: s.pcb.pads[32].id,
        rows: 2,
        columns: 2,
        pitch_um: 2100,
    };
    assert!(placement::preview(&s, &thermal).is_ok());
    s.pcb.board.stack[0].via_types.push(stack::ViaType {
        end: Layer::BottomCopper,
        micro: false,
        lands_um: vec![(Layer::TopCopper, 1000)],
    });
    assert!(placement::preview(&s, &thermal).is_err());
}
