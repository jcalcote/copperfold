#[path = "support/copper.rs"]
mod fixture;
use eda_engine::{
    Command, Engine, checks,
    pours::{self, Action},
};
use eda_model::{
    pcb::{Polygon, Zone},
    *,
};
use fixture::*;
#[test]
fn four_layer() {
    let s = board();
    assert!(checks::drc(&s).is_empty(), "{:?}", checks::drc(&s).first());
    let mut e = Engine::new(s.clone());
    for action in [stitch(&s), shield(&s)] {
        let old = e.snapshot().pcb.vias.len();
        apply(&mut e, action);
        assert!(e.snapshot().pcb.vias.len() > old);
        assert!(
            checks::drc(e.snapshot()).is_empty(),
            "{:?}",
            checks::drc(e.snapshot()).first()
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Copper.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    let next = eda_format::project_io::load_project(&file).unwrap();
    assert_eq!(next.pcb, e.snapshot().pcb);
    let islands = pours::report(&next);
    let orphan = islands.iter().find(|r| !r.pad_connected).unwrap();
    assert!(orphan.plane && orphan.area_mm2 < 0.1);
    let (clean, _) = pours::preview(
        &next,
        &Action::RemoveIsland {
            polygon: orphan.polygon,
            index: orphan.index,
        },
    )
    .unwrap();
    assert!(
        pours::report(&clean).iter().all(|r| r.pad_connected),
        "{:?}",
        pours::report(&clean)
    );
    assert!(checks::drc(&clean).is_empty());
    for _ in 0..2 {
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
    }
    assert_eq!(s.pcb.vias, e.snapshot().pcb.vias);
}
#[test]
fn clipping_and_order() {
    let mut s = board();
    let a = s.pcb.board.pours.polygons[0].clone();
    let mut b = Polygon::new(a.layer, a.zone, rect(20, 5, 30, 10));
    b.priority = 2;
    let base = a.id;
    let other = b.id;
    s.pcb.board.pours.polygons.push(b);
    let mut e = Engine::new(s);
    apply(&mut e, Action::Subtract { base, other });
    assert_eq!(e.snapshot().pcb.board.pours.polygons[0].voids.len(), 1);
    apply(
        &mut e,
        Action::Order {
            polygon: base,
            raise: true,
        },
    );
    apply(
        &mut e,
        Action::Shelve {
            polygons: vec![other],
            shelved: true,
        },
    );
    let r = pours::report(e.snapshot());
    assert!(!r.iter().any(|i| i.polygon == other));
    assert!(pours::preview(e.snapshot(), &Action::Combine { base, other }).is_err());
    apply(
        &mut e,
        Action::Shelve {
            polygons: vec![other],
            shelved: false,
        },
    );
    apply(&mut e, Action::Combine { base, other });
    assert!(e.snapshot().pcb.board.pours.polygons[0].voids.is_empty());
}
#[test]
fn recover_island() {
    let mut s = board();
    let gnd = net(&s, "GND");
    let mut z = Polygon::new(Layer::TopCopper, Zone::Pour(gnd), rect(10, 3, 25, 8));
    z.remove_dead = false;
    let polygon = z.id;
    s.pcb.board.pours.polygons.push(z);
    let i = pours::report(&s)
        .into_iter()
        .find(|r| r.polygon == polygon)
        .unwrap();
    assert!(!i.pad_connected);
    let (next, stats) = pours::preview(
        &s,
        &Action::Stitch {
            area: vec![],
            polygon,
            island: Some(i.index),
            pitch_um: 3500,
            stagger: false,
        },
    )
    .unwrap();
    assert!(!stats.ids.is_empty());
    assert!(
        pours::report(&next)
            .iter()
            .any(|r| r.polygon == polygon && r.pad_connected)
    );
    assert!(s.pcb.vias.is_empty());
}

#[test]
fn protect_connected_islands_and_reject_impossible_fields() {
    let s = board();
    let before = s.pcb.clone();
    let a = pours::report(&s)
        .into_iter()
        .find(|r| r.pad_connected)
        .unwrap();
    for op in [
        Action::RemoveIsland {
            polygon: a.polygon,
            index: a.index,
        },
        Action::Stitch {
            area: vec![],
            polygon: a.polygon,
            island: Some(a.index),
            pitch_um: 1,
            stagger: false,
        },
        Action::Shield {
            signal: net(&s, "DATA_P"),
            net: net(&s, "DATA_N"),
            paired: true,
            pitch_um: 2000,
            offset_um: 1500,
        },
        Action::Combine {
            base: before.board.pours.polygons[0].id,
            other: before.board.pours.polygons[1].id,
        },
    ] {
        assert!(pours::preview(&s, &op).is_err());
    }
    assert_eq!(s.pcb, before);
}

#[test]
fn subtraction_can_separate_two_editable_pours() {
    let mut s = board();
    let z = &s.pcb.board.pours.polygons[0];
    let base = z.id;
    let cutter = Polygon::new(z.layer, z.zone, rect(20, 0, 30, 30));
    let other = cutter.id;
    s.pcb.board.pours.polygons.push(cutter);
    let (next, summary) = pours::preview(&s, &Action::Subtract { base, other }).unwrap();
    assert_eq!(summary.ids.len(), 2);
    assert_eq!(summary.ids[0], base);
    assert_eq!(next.pcb.board.pours.polygons.len(), 4);
    assert!(summary.clearance_conflicts.is_empty());
    assert!(next.pcb.board.pours.polygons.iter().any(|z| z.id == other));
}

#[test]
fn constrain_stitching_to_an_optional_concave_area() {
    use eda_model::stack::native_um as u;
    let s = board();
    let op = Action::Stitch {
        polygon: s.pcb.board.pours.polygons[0].id,
        island: None,
        pitch_um: 3000,
        stagger: false,
        area: [(9, 3), (30, 3), (30, 8), (18, 8), (18, 14), (9, 14)]
            .map(|(x, y)| Point::new(u(x * 1000), u(y * 1000)))
            .to_vec(),
    };
    let (next, _) = pours::preview(&s, &op).unwrap();
    assert!(next.pcb.vias.len() > 5);
    for v in next.pcb.vias {
        let p = v.position;
        assert!((u(9000)..u(30000)).contains(&p.x) && (u(3000)..u(14000)).contains(&p.y));
        assert!(p.x < u(18000) || p.y < u(8000));
    }
}

#[test]
fn lower_left_grid_and_exact_shield_edges() {
    use eda_model::stack::native_um as u;
    let s = board();
    let polygon = s.pcb.board.pours.polygons[0].id;
    let grid = |pitch_um| Action::StitchGrid {
        polygon,
        island: None,
        area: vec![],
        pitch_um,
        stagger: false,
        x_um: 3000,
        y_um: 3000,
        clearance_um: 0,
        locked: true,
    };
    assert!(pours::preview(&s, &grid(599)).is_err());
    let (stitched, _) = pours::preview(&s, &grid(6000)).unwrap();
    assert!(stitched.pcb.vias.iter().all(|v| v.locked
        && (v.position.x - u(3000)) % u(6000) == 0
        && (v.position.y - u(3000)) % u(6000) == 0));
    let signal = net(&s, "DATA_P");
    let track = s.pcb.tracks.iter().find(|t| t.net_id == signal).unwrap();
    let op = Action::ShieldEdges {
        signal,
        net: net(&s, "GND"),
        pitch_um: 2900,
        offset_um: 775,
        paired: false,
        selected: vec![track.id],
        clearance_um: 0,
        locked: false,
    };
    let (shielded, _) = pours::preview(&s, &op).unwrap();
    let vias = &shielded.pcb.vias;
    assert!(vias.windows(2).any(|w| w[0].position.y == w[1].position.y
        && (w[0].position.x - w[1].position.x).abs() == u(2900) + w[0].diameter));
    assert!(
        vias.iter()
            .any(|v| track.vertices.windows(2).any(|w| w[0].y == w[1].y
                && (v.position.y - w[0].y).abs() == u(775) + (v.diameter + track.width + 1) / 2))
    );
}

#[test]
fn existing_drill_excludes_only_its_neighbor() {
    use eda_model::stack::native_um as u;
    let mut s = board();
    let action = stitch(&s);
    let (baseline, _) = pours::preview(&s, &action).unwrap();
    let mut obstacle = baseline.pcb.vias[0].clone();
    obstacle.position.x += u(700);
    s.pcb.vias.push(obstacle);
    s.pcb.applied_constraints.push(project::Constraint {
        id: Id::new_v4(),
        rule_id: "DRC_HOLE_CLEARANCE".into(),
        scope_id: s.manifest.id,
        scope_kind: "project".into(),
        value: "0.50".into(),
        unit: "mm".into(),
    });
    let (next, _) = pours::preview(&s, &action).unwrap();
    assert!(
        next.pcb.vias.iter().skip(1).map(|v| v.position).eq(baseline
            .pcb
            .vias
            .iter()
            .skip(1)
            .map(|v| v.position))
    );
}

#[test]
fn shielding_follows_outer_normals_at_wide_separation() {
    use eda_model::stack::native_um as u;
    let mut s = board();
    let signal = net(&s, "DATA_N");
    for t in &mut s.pcb.tracks {
        let y = u(if t.net_id == signal { 19000 } else { 13000 });
        t.vertices = vec![Point::new(u(9000), y), Point::new(u(39000), y)];
    }
    let op = Action::ShieldEdges {
        signal,
        net: net(&s, "GND"),
        pitch_um: 2900,
        offset_um: 775,
        paired: true,
        selected: vec![],
        clearance_um: 0,
        locked: false,
    };
    let (next, _) = pours::preview(&s, &op).unwrap();
    let rows = next
        .pcb
        .vias
        .iter()
        .map(|v| v.position.y)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(rows.len(), 2);
    assert!(rows.first().unwrap() < &u(13000) && rows.last().unwrap() > &u(19000));
    s.pcb.tracks[0].layer = Layer::BottomCopper;
    assert!(pours::preview(&s, &op).is_err());
}
