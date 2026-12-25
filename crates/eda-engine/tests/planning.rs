#[allow(dead_code)]
#[path = "support/signals.rs"]
mod fixture;
use eda_engine::{Command, Coordinate, Engine, RouteLeg, checks, planning::*};
use eda_model::{planning::*, stack::native_um as u, *};
fn straight(s: &ProjectState) -> Proposal {
    let n = &s.pcb.nets[0];
    let c = Graph::build(s, n).connections.remove(0);
    let vertices = [c.start.position, c.end.position]
        .map(|p| Coordinate {
            x: p.x.to_string(),
            y: p.y.to_string(),
            unit: Unit::Native,
        })
        .to_vec();
    Proposal {
        net_id: n.id,
        width: "0.25".into(),
        width_unit: Unit::Millimeter,
        legs: vec![RouteLeg {
            layer: Layer::TopCopper,
            width: None,
            via: None,
            vertices,
        }],
        replace: vec![],
        guided: true,
    }
}
#[test]
fn review_commit_and_undo() {
    let mut s = fixture::build(4, false);
    let proposal = straight(&s);
    let first = evaluate(&s, proposal.clone()).unwrap();
    assert_eq!(first.before, 2);
    assert_eq!(first.after, 1);
    assert_eq!(first.checked_nets, [proposal.net_id]);
    s.pcb
        .board
        .routing
        .planning
        .directions
        .push((Layer::TopCopper, 90));
    assert!(evaluate(&s, proposal.clone()).unwrap().score.total > first.score.total);
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let apply = |spec| Command::ApplyRouteTrial { spec };
    e.execute(rev, apply(proposal.clone())).unwrap();
    assert!(e.execute(rev, apply(proposal.clone())).is_err());
    let mut retry = proposal;
    let id = e.snapshot().pcb.tracks[0].id;
    retry.replace.push(id);
    let mut manual = e.snapshot().clone();
    manual.pcb.board.routing.generated.clear();
    assert!(evaluate(&manual, retry.clone()).is_err());
    e.execute(e.revision(), apply(retry)).unwrap();
    assert_eq!(e.snapshot().pcb.tracks.len(), 1);
    assert_eq!(e.snapshot().pcb.board.routing.generated.len(), 1);
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Test.edaproj");
    eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
    let loaded = eda_format::project_io::load_project(&file).unwrap();
    assert_eq!(loaded.pcb, e.snapshot().pcb);
    for _ in 0..2 {
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
    }
    assert_eq!(e.snapshot().pcb.tracks, s.pcb.tracks);
    assert!(e.snapshot().pcb.board.routing.generated.is_empty());
}
#[test]
fn planning_constraints() {
    let mut s = fixture::build(4, false);
    let spec = straight(&s);
    let rule = Intent {
        priority: 90,
        allowed: vec![Layer::BottomCopper],
        ..Default::default()
    };
    s.pcb.board.routing.planning.nets.insert(spec.net_id, rule);
    assert!(evaluate(&s, spec.clone()).is_err());
    let n = &s.pcb.nets[0];
    let c = Graph::build(&s, n).connections.remove(0);
    let t = Track {
        width_nm: None,
        id: Id::new_v4(),
        locked: false,
        net_id: n.id,
        layer: Layer::TopCopper,
        width: u(250),
        vertices: vec![c.start.position, c.end.position],
    };
    s.pcb.tracks.push(t);
    let violations = |s: &ProjectState| {
        checks::drc(s)
            .into_iter()
            .any(|f| f.rule_id == "DRC_ROUTING_PLAN")
    };
    assert!(violations(&s));
    s.pcb.board.routing.planning.nets.clear();
    assert!(!violations(&s));
    s.pcb.board.routing.planning.matrix.push(Matrix {
        first: Kind::Track,
        second: Kind::Pad,
        gap_um: 1600,
        ..Default::default()
    });
    assert!(violations(&s));
    s.pcb.board.routing.planning.matrix[0].gap_um = 300;
    assert!(!violations(&s));
    let esc = &mut s.pcb.board.routing.planning.escape;
    esc.neck_below_um = 260;
    esc.max_neck_um = 25000;
    let mut other = s.pcb.tracks[0].clone();
    other.id = Id::new_v4();
    let mid = Point::new(
        (c.start.position.x + c.end.position.x) / 2,
        c.start.position.y,
    );
    s.pcb.tracks[0].vertices[1] = mid;
    other.vertices[0] = mid;
    s.pcb.tracks.push(other);
    assert!(violations(&s));
}
#[test]
fn topology_and_scope() {
    let mut s = fixture::build(4, false);
    let mut n = s.pcb.nets.remove(0);
    for other in s.pcb.nets.drain(..) {
        n.member_pad_ids.extend(other.member_pad_ids)
    }
    for pad in &mut s.pcb.pads {
        pad.net_id = Some(n.id)
    }
    let source = n.member_pad_ids[4];
    let to = n.member_pad_ids[2];
    let plan = &mut s.pcb.board.routing.planning;
    plan.nets.insert(
        n.id,
        Intent {
            topology: Topology::Star,
            order: vec![source],
            ..Default::default()
        },
    );
    s.pcb.nets.push(n.clone());
    let g = Graph::build(&s, &n);
    assert_eq!(g.connections.len(), 7);
    assert!(g.connections.iter().all(|c| c.start.id == source));
    for topology in [
        Topology::Daisy,
        Topology::MidDriven,
        Topology::Balanced,
        Topology::Shortest,
    ] {
        let i = s.pcb.board.routing.planning.nets.get_mut(&n.id).unwrap();
        i.topology = topology;
        i.from_to = vec![[to, source]];
        let r = preflight(
            &s,
            &Scope {
                connection: Some([source, to]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.rows[0].selected, [0]);
        assert_eq!(r.rows[0].graph.connections.len(), 7);
    }
}
#[test]
fn smd_exit_and_drills() {
    let mut s = fixture::build(2, false);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.layer_mask = 1;
            p.drill = 0;
        }
    }
    let n = &s.pcb.nets[0];
    let c = Graph::build(&s, n).connections.remove(0);
    let q = c.start.position;
    let esc = &mut s.pcb.board.routing.planning.escape;
    esc.no_via_under_smd = true;
    esc.first_bend_um = 500;
    esc.axial = true;
    s.pcb.vias.push(Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        micro: None,
        id: Id::new_v4(),
        net_id: n.id,
        position: q,
        layer_mask: 3,
        drill: u(300),
        diameter: u(600),
        locked: false,
        tented: [false; 2],
        testpoints: [false; 4],
    });
    s.pcb.tracks.push(Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: n.id,
        layer: Layer::TopCopper,
        width: u(250),
        locked: false,
        vertices: vec![q, Point::new(q.x + u(400), q.y + u(400)), c.end.position],
    });
    let r = checks::planning::inspect(&s, None);
    for msg in ["Via", "axial", "bend"] {
        assert!(r.iter().any(|f| f.explanation.contains(msg)), "{r:?}")
    }
    let plan = &mut s.pcb.board.routing.planning;
    plan.escape = Default::default();
    plan.matrix.push(Matrix {
        first: Kind::Pad,
        second: Kind::Via,
        same_net: true,
        gap_um: 200,
        ..Default::default()
    });
    let row = |s: &ProjectState| {
        checks::planning::inspect(s, None)
            .into_iter()
            .any(|f| f.explanation.contains("Clearance row 1"))
    };
    assert!(row(&s));
    s.pcb.board.routing.planning.matrix[0].first = Kind::Via;
    s.pcb.board.routing.planning.matrix[0].second = Kind::Pad;
    assert!(row(&s));
    s.pcb.vias[0].position.x += u(1100) / 2 + u(600) / 2 + u(200) + 1;
    assert!(!row(&s));
    s.pcb.vias[0].position.x -= 2;
    assert!(row(&s));
}

fn tagged(s: &ProjectState, key: &str) -> Vec<Finding> {
    checks::drc(s)
        .into_iter()
        .filter(|f| f.rule_id == key)
        .collect()
}

fn test_track(net_id: Id, vertices: Vec<Point>) -> Track {
    Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id,
        layer: Layer::TopCopper,
        width: u(250),
        vertices,
        locked: false,
    }
}

#[test]
fn track_angles_use_the_same_junctions_in_interactive_and_batch() {
    let mut s = fixture::build(4, false);
    let net = s.pcb.nets[0].id;
    let p = |x, y| Point::new(u(x), u(y));
    let corner = p(20000, 15000);
    s.pcb
        .tracks
        .push(test_track(net, vec![p(10000, 15000), p(30000, 15000)]));
    let branch = test_track(net, vec![corner, p(21000, 16000)]);
    let id = branch.id;
    s.pcb.tracks.push(branch);
    let key = "DRC_ACUTE_ANGLE";
    for (min, count) in [(None, 0), (Some(45), 0), (Some(46), 1), (Some(90), 1)] {
        s.pcb.board.routing.planning.min_angle_deg = min;
        let batch = tagged(&s, key);
        let online = checks::planning::inspect(&s, Some(&[id].into_iter().collect()));
        assert_eq!(batch, online);
        assert_eq!(batch.len(), count);
        let branch = s.pcb.tracks.pop().unwrap();
        let preview = checks::route_preview_warning(
            &s,
            net,
            Layer::TopCopper,
            u(250),
            corner,
            &[p(21000, 16000)],
        );
        s.pcb.tracks.push(branch);
        assert_eq!(preview == Some("Below minimum track angle"), count > 0);
    }
    s.pcb.board.routing.planning.min_angle_deg = Some(60);
    s.pcb.tracks[1].vertices.reverse();
    for (y, count) in [(262086, 1), (262087, 0), (262088, 0)] {
        s.pcb.tracks[1].vertices[0] = Point::new(corner.x + 151316, corner.y + y);
        let violations = tagged(&s, key);
        assert_eq!(violations.len(), count);
        if count == 1 {
            assert!(violations[0].explanation.contains("59.999"));
        }
    }
    s.pcb.tracks[1].vertices = vec![corner, p(21000, 16000)];
    s.pcb.tracks[1].net_id = s.pcb.nets[1].id;
    assert!(tagged(&s, key).is_empty());
    s.pcb.tracks[1].net_id = net;
    s.pcb.tracks[1].layer = Layer::BottomCopper;
    assert!(tagged(&s, key).is_empty());
    s.pcb.tracks[1].layer = Layer::TopCopper;
    s.pcb.tracks[1].vertices[1] = p(25000, 15000);
    assert!(tagged(&s, key).is_empty());
    s.pcb.tracks[1].vertices[1] = p(20000, 16000);
    assert!(tagged(&s, key).is_empty());
}

#[test]
fn no_net_pin_requires_absent_copper_and_side_constraints_persist() {
    let mut s = fixture::build(4, false);
    let pad = s.pcb.pads[0].id;
    let net = s.pcb.pads[0].net_id.take().unwrap();
    let pos = eda_engine::geometry::lands(&s)
        .iter()
        .find(|l| l.object_id == pad)
        .unwrap()
        .shape
        .center();
    let key = "DRC_UNCONNECTED_PIN";
    assert!(tagged(&s, key).is_empty());
    s.pcb.board.routing.planning.check_unassigned = true;
    assert_eq!(tagged(&s, key)[0].object_ids[0], pad);
    s.pcb.tracks.push(test_track(
        net,
        vec![pos, Point::new(pos.x + u(1000), pos.y)],
    ));
    assert!(tagged(&s, key).is_empty());
    s.pcb.pads[0].net_id = Some(net);
    let c = s.pcb.components[0].clone();
    s.pcb
        .board
        .placement
        .required_bottom
        .insert(c.id, !c.bottom);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rules.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    assert!(s.pcb.board.routing.planning.check_unassigned);
    assert_eq!(tagged(&s, "DRC_PLACEMENT")[0].object_ids, [c.id]);
    s.pcb.board.placement.required_bottom.insert(c.id, c.bottom);
    assert!(tagged(&s, "DRC_PLACEMENT").is_empty());
}

#[test]
fn plane_reach_counts_bends_and_requires_actual_contact() {
    let mut s = fixture::build(4, false);
    assert!(tagged(&s, "DRC_SMD_TO_PLANE").is_empty());
    let pad = s.pcb.pads[0].clone();
    let net = pad.net_id.unwrap();
    s.pcb.board.stack[1].plane = Some(net);
    // Isolate the measured pad from other instances of its footprint.
    s.pcb
        .pads
        .retain(|p| p.id == pad.id || p.net_id != Some(net));
    let def = s
        .footprints
        .footprints
        .iter_mut()
        .flat_map(|f| &mut f.pads)
        .find(|p| p.id == pad.footprint_pad_id)
        .unwrap();
    def.drill = 0;
    def.layer_mask = 1;
    let pos = eda_engine::geometry::lands(&s)
        .iter()
        .find(|l| l.object_id == pad.id)
        .unwrap()
        .shape
        .center();
    let bend = Point::new(pos.x + u(2540), pos.y);
    let end = Point::new(bend.x, bend.y + u(2540));
    s.pcb.tracks.push(test_track(net, vec![pos, bend, end]));
    let bad = |s: &ProjectState| {
        tagged(s, "DRC_SMD_TO_PLANE")
            .into_iter()
            .find(|f| f.object_ids[0] == pad.id)
    };
    s.pcb.board.routing.planning.max_plane_um = Some(5080);
    assert!(bad(&s).unwrap().measured.is_none());
    s.pcb.vias.push(Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: Id::new_v4(),
        micro: None,
        locked: false,
        testpoints: [false; 4],
        tented: [false; 2],
        net_id: net,
        position: end,
        diameter: u(600),
        drill: u(300),
        layer_mask: 3,
    });
    assert!(tagged(&s, "DRC_SMD_TO_PLANE").is_empty());
    s.pcb.board.routing.planning.max_plane_um = Some(5079);
    assert_eq!(bad(&s).unwrap().measured, Some(u(5080)));
    let mut via = s.pcb.vias[0].clone();
    via.id = Id::new_v4();
    via.position = Point::new(bend.x, bend.y - u(1800));
    s.pcb.vias.push(via);
    assert_eq!(bad(&s).unwrap().measured, Some(u(5080)));
    s.pcb.vias[1].position = bend;
    assert!(bad(&s).is_none());
    s.pcb.board.routing.planning.max_plane_um = Some(2539);
    assert_eq!(bad(&s).unwrap().measured, Some(u(2540)));
    s.pcb.vias.truncate(1);
    s.pcb.vias[0].layer_mask = 1;
    assert!(bad(&s).unwrap().measured.is_none());
    s.pcb.vias.clear();
    s.pcb.board.primitives.push(primitive::Primitive {
        kind: primitive::Kind::Pad,
        face: primitive::Face::Multi,
        id: Id::new_v4(),
        net_id: Some(net),
        width: u(800),
        height: u(800),
        drill: u(300),
        points: vec![end],
        ..Default::default()
    });
    assert_eq!(bad(&s).unwrap().measured, Some(u(5080)));
    // No shared vertex. Turn from the horizontal run onto the intersecting trace.
    s.pcb.tracks[0].vertices = vec![pos, Point::new(bend.x + u(1000), pos.y)];
    s.pcb.tracks.push(test_track(
        net,
        vec![Point::new(bend.x, pos.y - u(2540)), end],
    ));
    assert_eq!(bad(&s).unwrap().measured, Some(u(5080)));
    s.pcb.tracks[1].vertices[0].x += 1;
    assert_eq!(bad(&s).unwrap().measured, Some(u(5080) + 1));
    s.pcb.tracks[1].layer = Layer::BottomCopper;
    assert!(bad(&s).unwrap().measured.is_none());
    s.pcb.board.stack[1].plane = None;
    assert!(bad(&s).is_none());
}

#[test]
fn scoped_pair_floor_is_symmetric_and_agrees_with_preview() {
    let mut s = fixture::build(4, false);
    let a = s.pcb.nets[0].id;
    let b = s.pcb.nets[1].id;
    let line = |y| vec![Point::new(u(15000), u(y)), Point::new(u(22000), u(y))];
    let first = test_track(a, line(15000));
    let second = test_track(b, line(15750));
    let ids = [first.id, second.id];
    s.pcb.tracks.push(first);
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Pair".into(),
        net: Some(b),
        opposing_net: Some(a),
        pair_um: [("track_track".into(), eda_model::Microns::whole(501))].into(),
        ..Default::default()
    });
    let preview = |s: &ProjectState| {
        checks::route_preview_warning(
            s,
            b,
            Layer::TopCopper,
            u(250),
            line(15750)[0],
            &line(15750)[1..],
        )
    };
    assert_eq!(preview(&s), Some("Copper clearance"));
    let shaded = |net, via| {
        checks::physical::route_boundaries(&s, net, Layer::TopCopper, via)
            .iter()
            .any(|(_, gap)| *gap == u(501))
    };
    assert!(shaded(b, false));
    assert!(!shaded(b, true));
    assert!(!shaded(s.pcb.nets[2].id, false));
    s.pcb.tracks.push(second);
    let hits = |s: &ProjectState| {
        tagged(s, "DRC_CLEARANCE")
            .into_iter()
            .filter(|f| ids.iter().all(|i| f.object_ids.contains(i)))
            .count()
    };
    assert_eq!(hits(&s), 1);
    s.pcb.tracks.reverse();
    assert_eq!(hits(&s), 1);
    s.pcb.board.routing.rules[0].opposing_net = Some(s.pcb.nets[2].id);
    assert_eq!(hits(&s), 0);
    let r = &mut s.pcb.board.routing.rules[0];
    r.opposing_net = Some(a);
    r.pair_um
        .insert("track_track".into(), eda_model::Microns::whole(500));
    assert_eq!(hits(&s), 0);
    s.pcb.tracks.remove(0);
    assert_eq!(preview(&s), None);
}

#[test]
fn region_pair_broad_phase_and_preview_use_scoped_reach() {
    use eda_model::pcb::{CopperKind, FixedCopper};
    let mut s = fixture::build(4, false);
    let a = s.pcb.nets[0].id;
    let b = s.pcb.nets[1].id;
    let pt = |x, y| Point::new(u(x), u(y));
    let region = |x, net| FixedCopper {
        id: Id::new_v4(),
        kind: CopperKind::Region,
        layer: Layer::TopCopper,
        net_id: Some(net),
        vertices: FixedCopper::rectangle(pt(x, 13000), pt(x + 1000, 16000)),
        locked: false,
    };
    let left = region(15000, a);
    let mut right = region(17000, b);
    let correction = u(16000) + u(1000) - u(17000);
    for vertex in &mut right.vertices {
        vertex.x += correction;
    }
    let ids = [left.id, right.id];
    s.pcb.board.fixed_copper = vec![left, right];
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Regions".into(),
        pair_um: [
            ("region_region".into(), eda_model::Microns::whole(1001)),
            ("track_region".into(), eda_model::Microns::whole(1001)),
        ]
        .into(),
        ..Default::default()
    });
    let hits = |s: &ProjectState| {
        tagged(s, "DRC_CLEARANCE")
            .into_iter()
            .filter(|f| ids.iter().all(|i| f.object_ids.contains(i)))
            .count()
    };
    assert_eq!(hits(&s), 1);
    s.pcb.board.routing.rules[0]
        .pair_um
        .insert("region_region".into(), eda_model::Microns::whole(1000));
    assert_eq!(hits(&s), 0);
    let preview = |x| {
        checks::route_preview_warning(
            &s,
            b,
            Layer::TopCopper,
            u(250),
            pt(x, 13000),
            &[pt(x, 16000)],
        )
    };
    assert_eq!(preview(13875), Some("Copper clearance"));
    assert_eq!(preview(13874), None);
}

#[test]
fn daisy_branch_length_follows_bends_and_stops_at_first_junction() {
    let mut s = fixture::build(4, false);
    let net = s.pcb.nets[0].id;
    let pos = |x, y| Point::new(u(x), u(y));
    let joint = pos(20000, 15000);
    // Use real pad centres for the trunk endpoints.
    let pads: Vec<_> = eda_engine::geometry::lands(&s)
        .iter()
        .filter(|c| c.net_id == Some(net))
        .map(|c| c.shape.center())
        .collect();
    s.pcb.tracks.push(test_track(
        net,
        vec![pads[0], pos(10000, 15000), pos(30000, 15000), pads[1]],
    ));
    let bend = Point::new(joint.x, joint.y + u(1000));
    let end = Point::new(joint.x + u(1000), bend.y);
    s.pcb.tracks.push(test_track(net, vec![joint, bend]));
    let candidate = test_track(net, vec![bend, end]);
    let dirty = [candidate.id].into_iter().collect();
    for (limit, count) in [(2001, 0), (1999, 1)] {
        s.pcb.board.routing.planning.nets.insert(
            net,
            Intent {
                topology: Topology::Daisy,
                max_stub_um: Some(limit),
                ..Default::default()
            },
        );
        let preview =
            checks::route_preview_warning(&s, net, Layer::TopCopper, u(250), bend, &[end]);
        assert_eq!(
            preview == Some("Daisy-chain stub exceeds maximum"),
            count == 1
        );
        s.pcb.tracks.push(candidate.clone());
        let hits = tagged(&s, "DRC_DAISY_STUB");
        assert_eq!(hits.len(), count);
        assert_eq!(hits, checks::planning::inspect(&s, Some(&dirty)));
        s.pcb.tracks.pop();
    }
}

#[test]
fn reject_duplicate_allowlist_and_check_bends_across_records() {
    let mut s = fixture::build(2, false);
    let (id, a, b) = ratsnest(&s)[0];
    let mut plan = s.pcb.board.routing.planning.clone();
    plan.nets.entry(id).or_default().allowed = vec![Layer::TopCopper; 2];
    let mut engine = Engine::new(s.clone());
    assert!(
        engine
            .execute(engine.revision(), Command::SetRoutingPlan { spec: plan })
            .is_err()
    );
    assert_eq!(engine.snapshot().pcb, s.pcb);
    for f in &mut s.footprints.footprints {
        for p in &mut f.pads {
            p.drill = 0;
            p.layer_mask = 1;
        }
    }
    s.pcb.board.routing.planning.escape.first_bend_um = 500;
    let point = |x, y| Point::new(a.x + (b.x - a.x).signum() * u(x), a.y + u(y));
    let bend = point(700, 0);
    let end = point(1200, 500);
    let count = |s: &ProjectState, dirty: Option<&std::collections::HashSet<Id>>| {
        checks::planning::inspect(s, dirty)
            .into_iter()
            .filter(|f| f.explanation.starts_with("First bend"))
            .count()
    };
    s.pcb.tracks.push(test_track(id, vec![a, bend, end]));
    assert_eq!(count(&s, None), 1);
    s.pcb.tracks[0].vertices.pop();
    s.pcb.tracks.push(test_track(id, vec![end, bend]));
    assert_eq!(count(&s, None), 1);
    assert_eq!(
        count(
            &s,
            Some(&std::collections::HashSet::from([s.pcb.tracks[1].id]))
        ),
        1
    );
    s.pcb.tracks[1].vertices[0] = point(1400, 0);
    assert_eq!(count(&s, None), 0);
}

#[test]
fn split_and_unsplit_crossings_share_a_single_violation_and_waiver() {
    let mut s = fixture::build(4, false);
    let net = s.pcb.nets[0].id;
    let p = Point::new;
    let mut t = test_track(net, vec![p(3_000_000, 3_000_000), p(5_000_000, 5_000_000)]);
    let trunk = test_track(net, vec![p(2_000_000, 4_000_000), p(6_000_000, 4_000_000)]);
    s.pcb.tracks.push(trunk.clone());
    s.pcb.board.routing.planning.min_angle_deg = Some(60);
    let mut keys = vec![];
    for split in [false, true] {
        if split {
            t.vertices.insert(1, p(4_000_000, 4_000_000));
        }
        assert_eq!(
            checks::route_preview_warning(
                &s,
                net,
                t.layer,
                t.width,
                t.vertices[0],
                &t.vertices[1..]
            ),
            Some("Below minimum track angle")
        );
        s.pcb.tracks.push(t.clone());
        let f = tagged(&s, "DRC_ACUTE_ANGLE");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].position, Some(p(4_000_000, 4_000_000)));
        for id in [trunk.id, t.id] {
            assert_eq!(
                checks::planning::inspect(&s, Some(&[id].into_iter().collect())),
                f
            );
        }
        keys.push(eda_engine::reporting::finding_key(&f[0]));
        s.pcb.tracks.pop();
    }
    assert_eq!(keys[0], keys[1]);
    t.vertices.remove(1);
    t.vertices[1].x += 1;
    t.vertices.reverse();
    s.pcb.tracks.push(t.clone());
    assert_eq!(tagged(&s, "DRC_ACUTE_ANGLE").len(), 1);
    s.pcb.tracks[1].layer = Layer::BottomCopper;
    assert!(tagged(&s, "DRC_ACUTE_ANGLE").is_empty());
    s.pcb.tracks[1].layer = Layer::TopCopper;
    s.pcb.tracks[1].net_id = s.pcb.nets[1].id;
    assert!(tagged(&s, "DRC_ACUTE_ANGLE").is_empty());
}

#[test]
fn matrix_region_clearance_matches_commit_in_both_directions() {
    use eda_model::pcb::{CopperKind, FixedCopper};
    let mut s = fixture::build(4, false);
    let a = s.pcb.nets[0].id;
    let b = s.pcb.nets[1].id;
    let region = Id::new_v4();
    let x = u(15000);
    s.pcb.board.fixed_copper.push(FixedCopper {
        id: region,
        kind: CopperKind::Region,
        layer: Layer::TopCopper,
        net_id: Some(a),
        vertices: FixedCopper::rectangle(Point::new(x, u(13000)), Point::new(u(16000), u(16000))),
        locked: false,
    });
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Edges".into(),
        net: Some(a),
        opposing_net: Some(b),
        layer: Some(Layer::TopCopper),
        pair_um: [("track_region".into(), eda_model::Microns::whole(500))].into(),
        ..Default::default()
    });
    let width = u(250);
    for (gap, blocked) in [(500, false), (499, true), (0, true), (501, false)] {
        let at = if gap == 0 {
            x + u(500)
        } else {
            x - u(gap) - width / 2
        };
        for (from, to) in [(13500, 15500), (15500, 13500)] {
            let vertices = [Point::new(at, u(from)), Point::new(at, u(to))];
            let mut engine = Engine::new(s.clone());
            let rev = engine.revision();
            assert_eq!(
                checks::route_preview_warning(
                    &s,
                    b,
                    Layer::TopCopper,
                    width,
                    vertices[0],
                    &vertices[1..]
                ),
                blocked.then_some("Copper clearance")
            );
            let command = Command::CommitRoute {
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
                net_id: b,
                layer: Layer::TopCopper,
                width: width.to_string(),
                width_unit: Unit::Native,
                vertices: vertices
                    .iter()
                    .map(|p| Coordinate {
                        x: p.x.to_string(),
                        y: p.y.to_string(),
                        unit: Unit::Native,
                    })
                    .collect(),
            };
            let result = engine.execute(rev, command);
            assert_eq!(result.is_err(), blocked, "{gap} {result:?}");
            if blocked {
                assert_eq!(engine.revision(), rev);
                assert_eq!(engine.snapshot().pcb, s.pcb);
            } else {
                let state = engine.snapshot();
                let track = state.pcb.tracks.last().unwrap().id;
                let p = &checks::physical::pair_limits(state, track, region)[0];
                assert_eq!(p.matrix, Some((0, "track_region")));
                assert_eq!(p.gap, u(gap));
            }
        }
    }
}

#[test]
fn route_shading_respects_scoped_region_and_open_notch() {
    use eda_engine::geometry::{Shape, separation};
    use eda_model::pcb::{CopperKind, FixedCopper};
    let mut s = fixture::build(4, false);
    let a = s.pcb.nets[0].id;
    let b = s.pcb.nets[1].id;
    let pos = |x, y| Point::new(u(x), u(y));
    let vertices = [
        (15000, 13000),
        (19000, 13000),
        (19000, 17000),
        (18000, 17000),
        (18000, 14000),
        (16000, 14000),
        (16000, 17000),
        (15000, 17000),
    ]
    .map(|(x, y)| pos(x, y));
    s.pcb.board.fixed_copper.push(FixedCopper {
        id: Id::new_v4(),
        kind: CopperKind::Region,
        layer: Layer::TopCopper,
        net_id: Some(a),
        vertices: vertices.to_vec(),
        locked: false,
    });
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Notch".into(),
        net: Some(a),
        opposing_net: Some(b),
        layer: Some(Layer::TopCopper),
        pair_um: [
            ("track_region".into(), eda_model::Microns::whole(501)),
            ("via_region".into(), eda_model::Microns::whole(701)),
        ]
        .into(),
        ..Default::default()
    });
    let boundaries = |net, side, via, gap| {
        checks::physical::route_boundaries(&s, net, side, via)
            .into_iter()
            .filter(|(_, d)| *d == u(gap))
            .collect::<Vec<_>>()
    };
    let route = Shape::Capsule(
        pos(17000, 18000).into(),
        pos(17000, 15000).into(),
        u(250) as f64 / 2.,
    );
    let edges = boundaries(b, Layer::TopCopper, false, 501);
    assert_eq!(edges.len(), vertices.len());
    assert!(
        edges
            .iter()
            .all(|(edge, d)| separation(*edge, route) >= *d as f64)
    );
    assert_eq!(
        boundaries(b, Layer::TopCopper, true, 701).len(),
        vertices.len()
    );
    assert!(boundaries(b, Layer::BottomCopper, false, 501).is_empty());
    assert!(boundaries(s.pcb.nets[2].id, Layer::TopCopper, false, 501).is_empty());
    assert!(boundaries(a, Layer::TopCopper, false, 501).is_empty());
}

#[test]
fn daisy_via_transition_excludes_barrel_and_respects_ordered_ends() {
    let mut s = fixture::build(4, false);
    // Move two extra pads onto the test net to exercise ordered end exemptions.
    let net = s.pcb.nets[0].id;
    let extra = std::mem::take(&mut s.pcb.nets[1].member_pad_ids);
    for p in &mut s.pcb.pads {
        if extra.contains(&p.id) {
            p.net_id = Some(net);
        }
    }
    s.pcb.nets[0].member_pad_ids.extend(&extra);
    let order = s.pcb.nets[0].member_pad_ids.clone();
    let lands = eda_engine::geometry::lands(&s);
    let pad = |i: usize| {
        lands
            .iter()
            .find(|c| c.object_id == order[i])
            .unwrap()
            .shape
            .center()
    };
    let end = pad(1);
    let bend = Point::new(end.x + u(1000), end.y);
    let joint = Point::new(bend.x, bend.y + u(1000));
    let left = Point::new(joint.x - u(1000), joint.y);
    let right = Point::new(joint.x + u(1000), joint.y);
    s.pcb.tracks = vec![
        test_track(net, vec![left, right]),
        test_track(net, vec![joint, bend]),
        test_track(net, vec![end, bend]),
    ];
    s.pcb.tracks[2].layer = Layer::BottomCopper;
    let via = Id::new_v4();
    s.pcb.vias.push(Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: via,
        micro: None,
        locked: false,
        testpoints: [false; 4],
        tented: [false; 2],
        net_id: net,
        position: bend,
        diameter: u(600),
        drill: u(300),
        layer_mask: 3,
    });
    let hits = |s: &ProjectState| tagged(s, "DRC_DAISY_STUB");
    let set = |s: &mut ProjectState, topology, branches, max_stub_um, order: Vec<Id>| {
        s.pcb.board.routing.planning.nets.insert(
            net,
            Intent {
                topology,
                branches,
                max_stub_um,
                order,
                ..Default::default()
            },
        );
    };
    for topology in [Topology::Daisy, Topology::MidDriven, Topology::Balanced] {
        set(&mut s, topology, 2, Some(2000), order.clone());
        assert!(hits(&s).is_empty());
        set(&mut s, topology, 2, Some(1999), order.clone());
        let findings = hits(&s);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].position, Some(end));
        assert_eq!(findings[0].measured, Some(2 * u(1000)));
        assert!(
            s.pcb.tracks[1..]
                .iter()
                .all(|t| findings[0].object_ids.contains(&t.id))
        );
        let dirty = [via].into_iter().collect();
        assert_eq!(
            checks::planning::inspect(&s, Some(&dirty))
                .into_iter()
                .filter(|f| f.rule_id == "DRC_DAISY_STUB")
                .collect::<Vec<_>>(),
            findings
        );
        for i in [0, 2, 3] {
            let mut swapped = order.clone();
            swapped.swap(1, i);
            set(&mut s, topology, 2, Some(1999), swapped);
            assert_eq!(
                hits(&s).len(),
                usize::from(i == 2 && topology == Topology::Daisy)
            );
        }
        for t in &mut s.pcb.tracks {
            t.vertices.reverse();
        }
    }
    set(&mut s, Topology::Balanced, 3, Some(1999), order.clone());
    assert!(hits(&s).is_empty());
    set(&mut s, Topology::Daisy, 1, None, order.clone());
    assert!(hits(&s).is_empty());
    set(&mut s, Topology::Star, 1, Some(1999), order.clone());
    assert!(hits(&s).is_empty());
    // A free tail adds no length but cannot hide the stub from the load.
    set(&mut s, Topology::Daisy, 1, Some(1999), order.clone());
    let stub = hits(&s);
    assert_eq!(stub.len(), 1);
    s.pcb.tracks.push(Track {
        layer: Layer::BottomCopper,
        ..test_track(net, vec![end, Point::new(end.x - u(3000), end.y)])
    });
    assert_eq!(hits(&s), stub);
    let dirty = |id| {
        checks::planning::inspect(&s, Some(&[id].into_iter().collect()))
            .into_iter()
            .filter(|f| f.rule_id == "DRC_DAISY_STUB")
            .collect::<Vec<_>>()
    };
    assert_eq!(dirty(via), stub);
    assert_eq!(dirty(s.pcb.tracks[1].id), stub);
    assert!(dirty(s.pcb.tracks[3].id).is_empty());
    set(&mut s, Topology::Daisy, 1, Some(2000), order.clone());
    assert!(hits(&s).is_empty());
    // Continuing through the load to another pad makes this a chain.
    set(&mut s, Topology::Daisy, 1, Some(1999), order.clone());
    s.pcb.tracks[3].vertices = vec![
        end,
        Point::new(end.x, end.y - u(4000)),
        Point::new(pad(0).x, end.y - u(4000)),
        pad(0),
    ];
    assert!(hits(&s).is_empty());
}
