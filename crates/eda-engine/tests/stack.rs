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
    assert_eq!(
        s.output_job
            .gerber_layers
            .iter()
            .filter_map(|name| Layer::from_plot(name))
            .collect::<Vec<_>>(),
        s.pcb.board.layers()
    );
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
    for (strip, expected, ps) in [(false, 66.62, 544.5), (true, 42.28, 683.6)] {
        let (z, delay) = estimate(4.2, 200., 200., 35., strip).unwrap();
        assert!((z - expected).abs() < 0.01 && (delay * 100. - ps).abs() < 0.1);
    }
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
    s.pcb.board.stack[1].dielectric_um =
        eda_model::Microns::from_nm(s.pcb.board.stack[1].dielectric_um.nm() + 100_000).unwrap();
    s.pcb.tracks.clear();
    let mut v = s.pcb.vias[0].clone();
    v.layer_mask = 5;
    let other = s.pcb.nets.iter().find(|net| net.id != v.net_id).unwrap().id;
    let p = v.position;
    let track = eda_model::Track {
        width_nm: None,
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
    stack[0].copper_um = eda_model::Microns::from_nm(stack[0].copper_um.nm() + 1_000).unwrap();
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

#[test]
fn stack_publication_preserves_placed_drills_and_lands() {
    use eda_model::stack::ViaType;
    let mut s = board().snapshot().clone();
    let mut rows = preset(4);
    rows[0].via_types.push(ViaType {
        end: Inner(1),
        micro: true,
        lands_um: vec![(Inner(1), 650)],
    });
    rows[0].via_types.push(ViaType {
        end: Inner(2),
        micro: false,
        lands_um: vec![],
    });
    s.pcb.board.stack = rows.clone();
    s.pcb.board.copper_layers = 4;
    s.pcb.vias[0].layer_mask = 5;
    let id = s.pcb.vias[0].id;
    let mut e = Engine::new(s);
    let rev = e.revision();
    assert_eq!(e.snapshot().pcb.board.transition(Inner(2), Inner(1)), 13);
    assert_eq!(e.snapshot().pcb.board.transition(Inner(1), TopCopper), 5);
    for index in 0..4 {
        let mut stack = rows.clone();
        match index {
            0 => stack[0].via_types.clear(),
            1 => stack[0].via_types[0].micro = false,
            2 => stack[0].via_types[0].lands_um[0].1 += 1,
            _ => stack.swap(1, 2),
        }
        for cmd in [
            Command::SetStack {
                stack: stack.clone(),
            },
            Command::PublishStack {
                stack,
                details: Default::default(),
            },
        ] {
            assert!(
                e.execute(rev, cmd)
                    .unwrap_err()
                    .to_string()
                    .contains(&id.to_string())
            );
            assert_eq!(rev, e.revision());
            assert_eq!(e.snapshot().pcb.board.stack, rows);
        }
    }
    rows[1].name = "Renamed".into();
    e.execute(rev, Command::SetStack { stack: rows }).unwrap();
}
#[test]
fn legacy_spans_recover_then_require_a_deliberate_edit() -> anyhow::Result<()> {
    use eda_model::{
        primitive::{Face, Kind, Primitive},
        stack::ViaType,
    };
    let mut s = board().snapshot().clone();
    s.pcb.board.stack = preset(6);
    s.pcb.board.copper_layers = 6;
    s.pcb.vias.truncate(1);
    let v = &mut s.pcb.vias[0];
    v.position = Point::new(15000000, 1800000);
    v.layer_mask = 28;
    let id = v.id;
    let item = Primitive {
        kind: Kind::Via,
        face: Face::Multi,
        net_id: Some(v.net_id),
        points: vec![v.position],
        width: v.diameter,
        drill: v.drill,
        tented: v.tented,
        span: Some([Inner(4), Inner(1)]),
        ..Default::default()
    };
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("Legacy.edaproj");
    eda_format::project_io::save_all(&path, &s)?;
    let mut e = Engine::new(eda_format::project_io::load_project(&path)?);
    let change = Command::EditPrimitive {
        object_id: Some(id),
        item: Some(item),
    };
    assert!(e.execute(e.revision(), change.clone()).is_err());
    let mut rows = preset(6);
    for end in [Inner(3), Inner(4)] {
        rows[1].via_types.push(ViaType {
            end,
            micro: false,
            lands_um: vec![],
        });
    }
    e.execute(
        e.revision(),
        Command::SetStack {
            stack: rows.clone(),
        },
    )?;
    assert_eq!(s.pcb.vias, e.snapshot().pcb.vias);
    rows[1].via_types.remove(0);
    assert!(
        e.execute(
            e.revision(),
            Command::SetStack {
                stack: rows.clone()
            }
        )
        .is_err()
    );
    e.execute(e.revision(), change)?;
    assert_eq!(e.snapshot().pcb.vias[0].layer_mask, 60);
    e.execute(e.revision(), Command::SetStack { stack: rows })?;
    Ok(())
}

#[test]
fn repeated_drills_are_one_advisory_with_all_members() {
    let mut s = board().snapshot().clone();
    s.pcb.board.stack = preset(6);
    s.pcb.board.copper_layers = 6;
    let mut copy = s.pcb.vias[0].clone();
    copy.id = eda_model::Id::new_v4();
    s.pcb.vias.push(copy);
    for v in &mut s.pcb.vias {
        v.layer_mask = 28
    }
    let review = checks::lamination::review(&s.pcb, &s.pcb.board.stack, false);
    assert_eq!(review.warnings.len(), 1);
    assert_eq!(review.warnings[0].object_ids.len(), s.pcb.vias.len());
}

#[test]
fn legacy_outer_subsets_stay_subsets_on_shrink_and_regrowth() -> anyhow::Result<()> {
    use eda_engine::outputs::Edit;
    for duplicate in [false, true] {
        let mut e = board();
        e.execute(e.revision(), Command::SetStack { stack: preset(4) })?;
        let layers = vec![TopCopper.gerber(), BottomCopper.gerber()];
        e.execute(
            e.revision(),
            Command::SetOutputJob {
                gerber_layers: layers.clone(),
                drill_enabled: true,
                drc_enabled: true,
            },
        )?;
        if duplicate {
            e.execute(
                e.revision(),
                Command::EditOutputs {
                    edit: Edit::DuplicateJob {
                        name: "Second".into(),
                    },
                },
            )?;
        }
        e.execute(e.revision(), Command::SetStack { stack: preset(2) })?;
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("Subset.edaproj");
        eda_format::project_io::save_all(&path, e.snapshot())?;
        let mut e = Engine::new(eda_format::project_io::load_project(&path)?);
        e.execute(e.revision(), Command::SetStack { stack: preset(4) })?;
        let profiles =
            eda_engine::job_default::profiles(&e.snapshot().output_job).collect::<Vec<_>>();
        assert_eq!(profiles.len(), 1 + usize::from(duplicate));
        for (profile, job) in profiles {
            assert_eq!(profile.all_copper, Some(false));
            assert_eq!(job.gerber_layers, layers);
        }
    }
    Ok(())
}

#[test]
fn manual_and_interactive_checks_cover_every_land_and_net() {
    use eda_engine::{Coordinate, RouteVia, commands::interactive::Step};
    use eda_model::{
        Unit,
        primitive::{Face, Kind, Primitive},
        stack::{ViaType, native_um},
    };
    let mut s = board().snapshot().clone();
    let v = s.pcb.vias[0].clone();
    let net = s.pcb.nets.iter().find(|n| n.id != v.net_id).unwrap().id;
    let b = &mut s.pcb.board;
    b.stack = preset(4);
    b.copper_layers = 4;
    b.stack[0].via_types.push(ViaType {
        end: Inner(1),
        micro: true,
        lands_um: vec![(Inner(1), 320)],
    });
    b.routing.via_ring_um = Some(eda_model::Microns::whole(100));
    b.routing.rules.push(eda_model::routing::Rule {
        name: "destination".into(),
        net: Some(net),
        diameter: Some([Some(eda_model::Microns::whole(1500)), None, None]),
        ..Default::default()
    });
    let p = Point::new(15000000, 1800000);
    let mut e = Engine::new(s);
    let rev = e.revision();
    for (span, width) in [
        (Some([TopCopper, Inner(1)]), 1000),
        (Some([TopCopper, BottomCopper]), 350),
        (None, 350),
    ] {
        let item = Primitive {
            kind: Kind::Via,
            face: Face::Multi,
            net_id: Some(v.net_id),
            span,
            points: vec![p],
            drill: native_um(300),
            width: native_um(width),
            ..Default::default()
        };
        let err = e
            .execute(
                rev,
                Command::EditPrimitive {
                    object_id: None,
                    item: Some(item),
                },
            )
            .unwrap_err();
        assert!(err.to_string().contains("annular ring"), "{err}");
    }
    let route = Command::RouteStep {
        step: Box::new(Step {
            net: Some(v.net_id),
            layer: TopCopper,
            vertices: vec![Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: Unit::Native,
            }],
            width: "0.3".into(),
            radius_um: None,
            transition: Some((
                Inner(1),
                RouteVia {
                    diameter: "1".into(),
                    drill: "0.3".into(),
                    unit: Unit::Millimeter,
                },
                5,
            )),
            origin: (p, TopCopper),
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
    assert!(eda_engine::commands::preview_route_copper(e.snapshot(), route.clone()).is_err());
    assert!(
        e.execute(rev, route)
            .unwrap_err()
            .to_string()
            .contains("annular ring")
    );
    let item = Primitive {
        kind: Kind::Via,
        face: Face::Multi,
        net_id: Some(net),
        points: vec![v.position],
        width: v.diameter,
        drill: v.drill,
        ..Default::default()
    };
    let err = e
        .execute(
            rev,
            Command::EditPrimitive {
                object_id: Some(v.id),
                item: Some(item),
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("diameter"), "{err}");
    assert_eq!(e.revision(), rev);
}

#[test]
fn destination_checks_honor_explicit_imported_process() {
    use eda_model::{
        primitive::{Face, Kind, Primitive},
        stack::ViaType,
    };
    for laser in [false, true] {
        let mut s = board().snapshot().clone();
        let b = &mut s.pcb.board;
        b.stack = preset(4);
        b.copper_layers = 4;
        b.stack[0].via_types.push(ViaType {
            end: Inner(1),
            micro: !laser,
            lands_um: vec![],
        });
        let v = &mut s.pcb.vias[0];
        v.layer_mask = 5;
        v.micro = Some(laser);
        let net = s.pcb.nets.iter().find(|n| n.id != v.net_id).unwrap().id;
        b.routing.rules.push(eda_model::routing::Rule {
            name: "process".into(),
            laser: Some(laser),
            net: Some(net),
            diameter: Some([Some(eda_model::Microns::whole(1500)), None, None]),
            ..Default::default()
        });
        let item = Primitive {
            kind: Kind::Via,
            face: Face::Multi,
            net_id: Some(net),
            points: vec![v.position],
            width: v.diameter,
            drill: v.drill,
            ..Default::default()
        };
        let cmd = Command::EditPrimitive {
            object_id: Some(v.id),
            item: Some(item),
        };
        let mut e = Engine::new(s);
        assert!(
            e.execute(e.revision(), cmd)
                .unwrap_err()
                .to_string()
                .contains("diameter")
        );
    }
}

#[test]
fn native_stack_span_and_explicit_process_cannot_be_optional() -> anyhow::Result<()> {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    let mut pcb = board().snapshot().pcb.clone();
    let legacy = encode_pcb(&pcb)?;
    assert!(
        legacy.streams["Board/Data"]
            .iter()
            .filter(|r| r.tag == 40)
            .all(|r| r.fields.iter().all(|f| f.id != 10))
    );
    assert!(
        legacy.streams["Vias/Data"]
            .iter()
            .all(|r| r.fields.iter().all(|f| f.id != 14))
    );
    assert_eq!(decode_pcb(&legacy)?, pcb);
    pcb.board.stack = preset(6);
    pcb.board.copper_layers = 6;
    pcb.vias[0].layer_mask = 5;
    pcb.vias[0].micro = Some(true);
    for (stream, tag, id) in [
        ("Board/Data", 40, 10),
        ("Vias/Data", 45, 6),
        ("Vias/Data", 45, 14),
    ] {
        let mut doc = encode_pcb(&pcb)?;
        assert_eq!(decode_pcb(&doc)?, pcb);
        let field = doc
            .streams
            .get_mut(stream)
            .unwrap()
            .iter_mut()
            .filter(|r| r.tag == tag)
            .flat_map(|r| &mut r.fields)
            .find(|f| f.id == id)
            .unwrap();
        assert!(field.required);
        field.required = false;
        assert!(decode_pcb(&doc).is_err(), "{stream} {id}");
    }
    Ok(())
}
