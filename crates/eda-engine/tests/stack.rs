use eda_engine::{Command, Engine, checks, geometry, pours};
use eda_model::{
    Layer::{self, *},
    Point,
    pcb::{Polygon, Zone},
    stack::{estimate, preset},
};
fn board() -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    Engine::new(eda_format::project_io::load_project(&path).unwrap())
}
#[test]
fn stable_slots_and_output_job_change_together() {
    let mut e = board();
    let old = e.snapshot().output_job.gerber_layers.clone();
    assert!(e.snapshot().pcb.board.stack.is_empty());
    let mut stack = preset(4);
    stack.swap(1, 2);
    e.execute(
        e.revision(),
        Command::SetStack {
            stack: stack.clone(),
        },
    )
    .unwrap();
    let s = e.snapshot();
    assert_eq!(
        s.pcb.board.layers(),
        [TopCopper, Inner(2), Inner(1), BottomCopper]
    );
    assert_eq!(s.pcb.board.mask(), 15);
    assert!(s.output_job.gerber_layers.contains(&Inner(1).gerber()));
    assert!(checks::drc(s).is_empty());
    assert!(
        geometry::lands(s)
            .iter()
            .filter(|c| c.drill.is_some())
            .all(|c| c.layers == 15)
    );
    let rev = e.revision();
    stack[1].layer = Inner(1);
    assert!(e.execute(rev, Command::SetStack { stack }).is_err());
    assert_eq!(e.revision(), rev);
    e.execute(
        rev,
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().output_job.gerber_layers, old);
    assert!(e.snapshot().pcb.board.stack.is_empty());
}
#[test]
fn plane_is_copper_without_drawn_polygons_and_allows_a_split() {
    let mut e = board();
    let mut stack = preset(4);
    let net = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "GND")
        .unwrap()
        .id;
    let other = e
        .snapshot()
        .pcb
        .nets
        .iter()
        .find(|n| n.id != net)
        .unwrap()
        .id;
    stack[2].plane = Some(net);
    e.execute(e.revision(), Command::SetStack { stack })
        .unwrap();
    assert!(
        pours::fill(e.snapshot())
            .iter()
            .any(|i| i.net == net && i.bit == 8)
    );
    let mut z = Polygon::new(
        Inner(2),
        Zone::Pour(other),
        [(4, 23), (14, 23), (14, 27), (4, 27)]
            .map(|(x, y)| Point::new(x * 393701, y * 393701))
            .to_vec(),
    );
    z.remove_dead = false;
    e.execute(e.revision(), Command::SetPolygons { polygons: vec![z] })
        .unwrap();
    let fills = pours::fill(e.snapshot());
    assert!(fills.iter().any(|i| i.net == other && i.bit == 8));
    assert!(fills.iter().any(|i| i.net == net && i.bit == 8));
    assert!(!e.snapshot().pcb.board.signal(Inner(2)));
    assert!(
        e.execute(e.revision(), Command::SetStack { stack: preset(2) })
            .is_err()
    );
}
#[test]
fn extremes_and_line_estimates() {
    let mut b = board().snapshot().pcb.clone();
    b.board.stack = preset(64);
    b.board.copper_layers = 64;
    assert!(b.valid_stack());
    assert_eq!(b.board.mask(), u64::MAX);
    assert_eq!(Layer::from_plot("inner_63_copper"), None);
    assert_eq!(b.board.span(Inner(2), Inner(4)), Some(56));
    let (z, delay) = estimate(4.2, 200., 350., 35., false).unwrap();
    assert!((48.0..50.).contains(&z) && (5.4..5.5).contains(&delay));
    assert!(estimate(4.2, 0., 350., 35., true).is_none());
    assert!((estimate(4., 200., 250., 35., true).unwrap().1 - 6.67).abs() < 0.01);
}

#[test]
fn same_position_is_isolated_until_a_matching_drill_joins_the_layers() {
    let mut s = board().snapshot().clone();
    s.pcb.board.stack = preset(4);
    s.pcb.board.copper_layers = 4;
    s.pcb.board.stack[1].dielectric_um += 100;
    s.pcb.tracks.clear();
    let mut v = s.pcb.vias[0].clone();
    v.layer_mask = 5;
    let other = s.pcb.nets.iter().find(|net| net.id != v.net_id).unwrap().id;
    let p = v.position;
    let track = eda_model::Track {
        id: eda_model::Id::new_v4(),
        net_id: other,
        layer: Inner(2),
        locked: false,
        width: 98425,
        vertices: vec![p, Point::new(p.x + 393701, p.y)],
    };
    let short = |state: &eda_model::ProjectState| {
        checks::drc(state)
            .iter()
            .any(|f| f.object_ids.contains(&v.id) && f.object_ids.contains(&track.id))
    };
    s.pcb.tracks.push(track.clone());
    s.pcb.vias = vec![v.clone()];
    assert!(!short(&s));
    s.pcb.tracks[0].layer = Inner(1);
    assert!(short(&s));
    let scene = eda_engine::mechanical::Scene::build(&s, None).unwrap();
    assert!((scene.rules[0] - 1.7).abs() < 1e-6);
    assert!(
        scene
            .surfaces
            .iter()
            .flat_map(|s| &s.triangles)
            .flatten()
            .any(|v| (v[2] + 0.522).abs() < 1e-6)
    );
}

#[test]
fn round_pad_has_one_drill_and_is_not_removable_with_its_layer() {
    use eda_model::primitive::{Face, Kind, Primitive};
    let mut e = board();
    e.execute(e.revision(), Command::SetStack { stack: preset(4) })
        .unwrap();
    let pad = Primitive {
        kind: Kind::Pad,
        face: Face::Multi,
        points: vec![Point::new(4000000, 9000000)],
        width: 600000,
        height: 600000,
        drill: 200000,
        lands_um: vec![(Inner(1), 900)],
        ..Default::default()
    };
    let id = e
        .execute(
            e.revision(),
            Command::EditPrimitive {
                object_id: None,
                item: Some(pad),
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let shapes = geometry::lands(e.snapshot());
    let lands = shapes.iter().filter(|c| c.object_id == id);
    assert_eq!(lands.clone().filter(|c| c.drill.is_some()).count(), 1);
    assert!(lands.clone().any(|c|c.layers==15&&matches!(c.shape,geometry::Shape::Circle(_,r) if r*2.==eda_model::stack::native_um(900) as f64)));
    assert!(!lands.clone().any(|c| c.layers == 4));
    assert!(
        e.execute(e.revision(), Command::SetStack { stack: preset(2) })
            .is_err()
    );
}

#[test]
fn lamination_checks_placed_spans_and_recovers() {
    let mut s = board().snapshot().clone();
    s.pcb.board.stack = preset(6);
    s.pcb.board.copper_layers = 6;
    let mut a = s.pcb.vias[0].clone();
    let mut b = a.clone();
    b.id = eda_model::Id::new_v4();
    b.position.x += 2_000_000;
    a.layer_mask = s.pcb.board.span(Inner(1), Inner(3)).unwrap();
    b.layer_mask = s.pcb.board.span(Inner(2), Inner(4)).unwrap();
    let ids = [a.id, b.id];
    s.pcb.vias = vec![a, b];
    let hits = |s: &eda_model::ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_VIA_LAMINATION")
            .collect::<Vec<_>>()
    };
    let findings = hits(&s);
    let crossing = findings.iter().find(|f| f.object_ids.len() == 2).unwrap();
    assert!(crossing.explanation.contains("L2–L4") && crossing.explanation.contains("L3–L5"));
    assert!(ids.iter().all(|id| crossing.object_ids.contains(id)));
    assert_eq!(crossing.severity, eda_model::Severity::Warning);
    assert!(crossing.position.is_some());
    s.pcb.vias[0].layer_mask = s.pcb.board.span(Inner(1), Inner(2)).unwrap();
    s.pcb.vias[1].layer_mask = s.pcb.board.span(Inner(3), Inner(4)).unwrap();
    assert!(hits(&s).is_empty());
}

#[test]
fn lamination_distinguishes_core_builds_nesting_and_laser_drills() {
    use checks::lamination::review;
    use eda_model::stack::ViaType;
    let pcb = board().snapshot().pcb.clone();
    let drill = |end| ViaType {
        end,
        micro: false,
        lands_um: vec![],
    };
    let mut rows = preset(4);
    rows[0].via_types.push(drill(Inner(1)));
    rows[2].via_types.push(drill(BottomCopper));
    let reversed = review(&pcb, &rows, true);
    assert!(reversed.alignment.unwrap().starts_with("Reversed"));
    assert_eq!(reversed.stages, [["L1–L2", "L3–L4"]]);
    rows[1].via_types.push(drill(Inner(2)));
    assert!(!review(&pcb, &rows, true).warnings.is_empty());
    assert!(review(&pcb, &rows, false).warnings.is_empty());
    rows[0].via_types[0].micro = true;
    rows[2].via_types[0].micro = true;
    let standard = review(&pcb, &rows, true);
    assert!(standard.alignment.unwrap().starts_with("Standard"));
    assert_eq!(standard.micro, ["L1–L2", "L3–L4"]);
    let mut rows = preset(8);
    rows[1].via_types.push(drill(Inner(6)));
    rows[3].via_types.push(drill(Inner(4)));
    let nested = review(&pcb, &rows, true);
    assert_eq!(nested.stages, [["L4–L5"], ["L2–L7"]]);
    rows.swap(3, 4);
    assert!(review(&pcb, &rows, true).invalid);
}

#[test]
fn stack_labels_preserve_implicit_z_roundtrip_and_symmetry() -> anyhow::Result<()> {
    let mut s = eda_engine::fixture::power_io();
    s.manifest
        .extensions
        .entry("extension.mechanical".into())
        .or_default()
        .insert("ThicknessUm".into(), "2300".into());
    let mut e = Engine::new(s);
    let mut stack = preset(2);
    stack[0].material = "Core-043".into();
    let mut details = eda_model::stack::StackDetails {
        symmetry: true,
        ..Default::default()
    };
    for mask in &mut details.masks {
        mask.material = "SM-001".into();
    }
    for r in &stack {
        details.foils.insert(r.layer.key(), "CF-004".into());
    }
    e.execute(
        e.revision(),
        Command::PublishStack {
            stack: stack.clone(),
            details,
        },
    )?;
    let check = |e: &Engine| {
        assert_eq!(eda_engine::mechanical::rules(e.snapshot())[0], 2.3);
        assert!(e.snapshot().pcb.board.stack.is_empty());
    };
    check(&e);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )?;
    check(&e);
    assert!(e.snapshot().pcb.board.stack_details.empty());
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )?;
    check(&e);
    e.execute(
        e.revision(),
        Command::SetStack {
            stack: stack.clone(),
        },
    )?;
    check(&e);
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("Stack.edaproj");
    eda_format::project_io::save_all(&p, e.snapshot())?;
    let reopened = Engine::new(eda_format::project_io::load_project(&p)?);
    check(&reopened);
    assert_eq!(reopened.snapshot().pcb.board.stackup(), stack);
    assert_eq!(
        reopened.snapshot().pcb.board.stack_details,
        e.snapshot().pcb.board.stack_details
    );
    stack[0].copper_um += 1;
    assert!(
        e.execute(e.revision(), Command::SetStack { stack })
            .is_err()
    );
    Ok(())
}
#[test]
fn stack_details_retire_removed_identities() -> anyhow::Result<()> {
    let mut e = board();
    let mut details = eda_model::stack::StackDetails::default();
    details.foils.insert(Inner(1).key(), "Inner foil".into());
    let mut stack = preset(4);
    e.execute(
        e.revision(),
        Command::PublishStack {
            stack: stack.clone(),
            details,
        },
    )?;
    stack.swap(1, 2);
    e.execute(e.revision(), Command::SetStack { stack })?;
    assert_eq!(
        e.snapshot().pcb.board.stack_details.foils[&Inner(1).key()],
        "Inner foil"
    );
    for n in [2, 4] {
        e.execute(e.revision(), Command::SetStack { stack: preset(n) })?;
    }
    assert!(e.snapshot().pcb.board.stack_details.foils.is_empty());
    Ok(())
}
