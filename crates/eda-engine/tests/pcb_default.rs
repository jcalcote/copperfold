use eda_engine::{
    Command, Engine,
    board_default::configuration,
    checks, export, fixture, mechanical,
    outputs::{Edit, profile},
};
use eda_format::{
    model_codec::{decode_pcb_template, encode_pcb},
    project_io::{load_project, save_all},
};
use eda_model::{
    Board,
    DocumentKind::*,
    Id, Layer, Point,
    pcb::{MountingHole, Polygon, Zone},
    primitive::{Face, Kind, Primitive},
    stack::{ViaType, preset},
};
use std::fs;
fn p(x: i64, y: i64) -> Point {
    Point::new(x * 1_000_000, y * 1_000_000)
}
fn shape() -> Board {
    use Kind::*;
    let mut s = fixture::power_io();
    let b = &mut s.pcb.board;
    b.outline = vec![p(-1, -2), p(24, -2), p(24, 12), p(20, 15), p(-1, 15)];
    b.copper_layers = 4;
    b.stack = preset(4);
    b.stack.swap(1, 2);
    b.stack[1].name = "GND".into();
    b.stack[1].material = "Custom".into();
    b.stack[1].dielectric_um =
        eda_model::Microns::from_nm(b.stack[1].dielectric_um.nm() + 300_000).unwrap();
    b.stack[1].dk_milli = 3100;
    b.stack[0].via_types.push(ViaType {
        end: Layer::Inner(2),
        micro: true,
        lands_um: vec![(Layer::TopCopper, 300)],
    });
    b.via_tenting = [false, true];
    b.mounting_holes = vec![MountingHole {
        id: Id::new_v4(),
        position: p(2, 2),
        diameter: 500_000,
        mask_open: [true, false],
    }];
    let ring = vec![p(9, 4), p(10, 4), p(11, 6), p(9, 6)];
    let prim = |kind, face, points| Primitive {
        id: Id::new_v4(),
        kind,
        face,
        points,
        width: 200_000,
        locked: true,
        clockwise: true,
        restrictions: [true, false, true, false, false],
        ..Default::default()
    };
    b.primitives = vec![
        prim(Cutout, Face::Mechanical, ring.clone()),
        prim(Slot, Face::Mechanical, vec![p(5, 4), p(6, 6)]),
        prim(KeepoutTrack, Face::Inner(2), vec![p(12, 3), p(13, 3)]),
        prim(
            KeepoutArc,
            Face::Bottom,
            vec![p(18, 3), p(19, 3), p(18, 4), p(19, 3)],
        ),
        prim(KeepoutFill, Face::Top, vec![p(14, 3), p(15, 4)]),
        prim(KeepoutRegion, Face::Multi, ring.clone()),
        prim(Line, Face::Top, vec![p(12, 3), p(13, 3)]),
    ];
    let mut z = Polygon::new(
        Layer::Inner(1),
        Zone::Keepout,
        vec![p(7, 1), p(12, 1), p(12, 9), p(7, 9)],
    );
    z.voids.push(ring.clone());
    b.pours.polygons = vec![z, Polygon::new(Layer::TopCopper, Zone::Cutout, ring)];
    let net = Id::new_v4();
    s.pcb.nets.push(eda_model::Net {
        id: net,
        name: "Power".into(),
        member_pad_ids: vec![],
        preserve_loops: false,
        color: None,
    });
    let mut pour = b.pours.polygons[0].clone();
    pour.id = Id::new_v4();
    pour.zone = Zone::Pour(net);
    b.pours.polygons.push(pour);
    b.pours.imported_rules = Some(eda_model::pcb::BoardRules {
        minima: None,
        internal: Default::default(),
        clearance: 500_000,
        edge: 200_000,
        hole: 300_000,
        min_track: 500_000,
    });
    let mut file = encode_pcb(&s.pcb).unwrap();
    let decoded = decode_pcb_template(&file).unwrap();
    let board = configuration(&decoded.board).unwrap();
    assert_eq!(board.primitives, decoded.board.primitives[..6]);
    assert_eq!(board.pours.polygons, decoded.board.pours.polygons[..2]);
    assert!(board.pours.imported_rules.is_none());
    let stack = file.streams.get_mut("Board/Data").unwrap()[0]
        .fields
        .iter_mut()
        .find(|f| f.id == 10)
        .unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&stack.bytes).unwrap();
    json[0]["future"] = true.into();
    stack.bytes = serde_json::to_vec(&json).unwrap();
    assert!(decode_pcb_template(&file).is_err());
    board
}
#[test]
fn transfer_physical_configuration_and_render_after_reopen() -> anyhow::Result<()> {
    let b = shape();
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("test.edaproj");
    let mut e = Engine::new(fixture::project_only("Board"));
    save_all(&path, e.snapshot())?;
    let mut bad = b.clone();
    bad.stack[1].plane = Some(Id::new_v4());
    assert!(e.add_pcb(&path, &bad).is_err());
    assert!(e.pending().is_empty());
    let id = e.add_pcb(&path, &b)?.id;
    assert!(!e.snapshot().manifest.has(OutputJob));
    assert!(e.add_pcb(&path, &b).is_err());
    e.add_document(&path, OutputJob, Some("Fabrication"), None)?;
    e.add_document(&path, Schematic, Some("Sheet1"), None)?;
    e.resolve_pending(&path, &[id], &[], &[(id, "Multivibrator".into())].into())?;
    let mut s = load_project(&path)?;
    assert_eq!(s.pcb, e.snapshot().pcb);
    assert_eq!(s.output_job, e.snapshot().output_job);
    let mut expected = b.clone();
    let actual = &s.pcb.board;
    let fresh = |a: &mut Id, b: Id| {
        assert_ne!(*a, b);
        *a = b;
    };
    fresh(&mut expected.id, actual.id);
    fresh(
        &mut expected.mounting_holes[0].id,
        actual.mounting_holes[0].id,
    );
    for (a, o) in expected.primitives.iter_mut().zip(&actual.primitives) {
        fresh(&mut a.id, o.id);
    }
    for (a, o) in expected
        .pours
        .polygons
        .iter_mut()
        .zip(&actual.pours.polygons)
    {
        fresh(&mut a.id, o.id);
    }
    assert_eq!(&expected, actual);
    assert_eq!(mechanical::rules(&s)[0], 1.9);
    let out = tmp.path().join("outputs");
    export::generate(&s, e.revision(), &out)?;
    for i in [1, 2] {
        assert!(out.join(format!("inner_{i}_copper.gbr")).is_file());
    }
    let profile = fs::read_to_string(out.join("board_outline.gbr"))?;
    assert_eq!(
        profile.matches("D01*").count(),
        b.outline.len()
            + b.primitives
                .iter()
                .filter(|o| o.cut())
                .map(|o| o.path().len())
                .sum::<usize>()
    );
    assert!(profile.contains("X0050800Y0038100"));
    assert!(profile.contains("X0027940Y0015240"));
    for point in b.primitives[1].path() {
        let microns = |v: i64| (v as f64 * 0.00254).round() as i64;
        assert!(profile.contains(&format!("X{:07}Y{:07}", microns(point.x), microns(point.y))));
    }
    let hits = fs::read_to_string(out.join("nonplated.drl"))?;
    assert_eq!(hits.lines().filter(|l| l.starts_with('X')).count(), 1);
    for (layer, count) in [("top", 1), ("bottom", 0)] {
        assert_eq!(
            fs::read_to_string(out.join(format!("{layer}_mask.gbr")))?
                .matches("D03*")
                .count(),
            count
        );
    }
    for (face, hit) in [
        (Face::Top, false),
        (Face::Inner(1), false),
        (Face::Inner(2), true),
        (Face::Bottom, false),
    ] {
        let id = Id::new_v4();
        s.pcb.board.primitives.push(Primitive {
            id,
            kind: Kind::Line,
            face,
            points: vec![p(12, 3), p(13, 3)],
            width: 50_000,
            ..Default::default()
        });
        assert_eq!(
            checks::drc(&s)
                .iter()
                .any(|f| f.rule_id == "DRC_BOARD_KEEPOUT" && f.object_ids.contains(&id)),
            hit
        );
        s.pcb.board.primitives.pop();
    }
    Ok(())
}
#[test]
fn implicit_stack_and_destination_rule_precedence() -> anyhow::Result<()> {
    let mut source = fixture::empty_project("Source");
    let mut b = source.pcb.board.clone();
    for x in [1_000_000, 1_250_000] {
        b.mounting_holes.push(MountingHole {
            id: Id::new_v4(),
            position: Point::new(x, 1_000_000),
            diameter: 200_000,
            mask_open: [false; 2],
        });
    }
    source.pcb.board = b;
    let mut ids = std::collections::HashSet::new();
    for (value, violation) in [("0.1", false), ("0.2", true)] {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("board.edaproj");
        let mut d = fixture::project_only("Destination");
        d.manifest
            .extensions
            .entry("extension.mechanical".into())
            .or_default()
            .insert("ThicknessUm".into(), "2300".into());
        let mut rule = source
            .manifest
            .constraints
            .iter()
            .find(|c| c.rule_id == "DRC_HOLE_CLEARANCE")
            .unwrap()
            .clone();
        rule.scope_id = d.manifest.id;
        rule.value = value.into();
        d.manifest.constraints.push(rule);
        save_all(&path, &d)?;
        let mut e = Engine::new(d);
        let id = e.add_pcb(&path, &configuration(&source.pcb.board)?)?.id;
        e.resolve_pending(&path, &[id], &[], &[(id, "Filter".into())].into())?;
        let s = load_project(&path)?;
        assert!(ids.insert(s.pcb.board.id) && ids.insert(s.pcb.id));
        assert!(s.pcb.board.stack.is_empty());
        assert_eq!(mechanical::rules(&s)[0], 2.3);
        assert_eq!(s.pcb.applied_constraints.len(), 1);
        assert_eq!(s.pcb.applied_constraints[0].scope_id, s.manifest.id);
        assert_ne!(
            s.pcb.applied_constraints[0].id,
            s.manifest.constraints[0].id
        );
        let findings = checks::drc(&s);
        let issue = findings.iter().find(|f| f.rule_id == "DRC_HOLE_CLEARANCE");
        assert_eq!(issue.is_some(), violation);
        if let Some(f) = issue {
            assert_eq!(f.measured, Some(50_000));
            assert_eq!(f.required, Some(78_740));
        }
    }
    Ok(())
}
#[test]
fn saved_jobs_migrate_once_and_rollback_with_draft() -> anyhow::Result<()> {
    use eda_model::outputs::Generator::Drill;
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("jobs.edaproj");
    let mut e = Engine::new(fixture::project_only("Job first"));
    save_all(&path, e.snapshot())?;
    let id = e.add_document(&path, OutputJob, Some("Fab"), None)?.id;
    e.add_document(&path, Schematic, Some("Filter"), None)?;
    for edit in [
        Edit::DuplicateJob {
            name: "Only top".into(),
        },
        Edit::ConfigurePlots {
            registration: Default::default(),
            layers: vec!["top_copper".into()],
        },
        Edit::AddJob {
            name: "Drill".into(),
        },
        Edit::Add { generator: Drill },
        Edit::SetLinks { links: vec![Drill] },
        Edit::ConfigurePlots {
            registration: Default::default(),
            layers: vec![],
        },
    ] {
        e.execute(e.revision(), Command::EditOutputs { edit })?;
    }
    assert_ne!(profile(e.snapshot()).id, id);
    e.resolve_pending(&path, &[id], &[], &Default::default())?;
    let before = load_project(&path)?;
    let original = fs::read(tmp.path().join("Fab.cfoutjob"))?;
    let mut e = Engine::new(before.clone());
    let b = shape();
    let pcb = e.add_pcb(&path, &b)?.id;
    assert!(e.dirty_documents().contains(&id));
    assert!(e.related_documents(&[id]).contains(&pcb));
    assert!(
        e.resolve_pending(&path, &[], &[id], &Default::default())
            .unwrap_err()
            .to_string()
            .contains("Close the PCB tab")
    );
    e.resolve_pending(&path, &[], &[pcb], &Default::default())?;
    assert_eq!(e.snapshot().output_job.layout, before.output_job.layout);
    assert!(!e.dirty_documents().contains(&id));
    let pcb = e.add_pcb(&path, &b)?.id;
    let name = [(pcb, "Board".into())].into();
    let occupied = tmp.path().join("Board.cfpcb");
    fs::write(&occupied, b"foreign")?;
    assert!(e.resolve_pending(&path, &[id], &[], &name).is_err());
    assert_eq!(fs::read(tmp.path().join("Fab.cfoutjob"))?, original);
    fs::remove_file(occupied)?;
    e.resolve_pending(&path, &[pcb], &[], &name)?;
    let s = load_project(&path)?;
    let j = &s.output_job;
    assert!(j.gerber_layers.is_empty());
    let inactive = &j.layout.as_ref().unwrap().inactive;
    assert_eq!(inactive[1].1.gerber_layers, ["top_copper"]);
    assert!(
        b.layers()
            .iter()
            .all(|l| inactive[0].1.gerber_layers.contains(&l.gerber()))
    );
    assert_eq!(s.output_job, e.snapshot().output_job);
    Ok(())
}

#[test]
fn unchanged_subset_job_remains_independently_dirty() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("subset.edaproj");
    let mut e = Engine::new(fixture::project_only("Subset"));
    save_all(&path, e.snapshot())?;
    let id = e.add_document(&path, OutputJob, Some("Fab"), None)?.id;
    e.execute(
        e.revision(),
        Command::EditOutputs {
            edit: Edit::ConfigurePlots {
                registration: Default::default(),
                layers: vec!["top_copper".into()],
            },
        },
    )?;
    e.resolve_pending(&path, &[id], &[], &Default::default())?;
    let original = load_project(&path)?.output_job;
    e.execute(
        e.revision(),
        Command::EditOutputs {
            edit: Edit::DuplicateJob {
                name: "Unrelated".into(),
            },
        },
    )?;
    let edited = e.snapshot().output_job.clone();
    let pcb = e.add_pcb(&path, &shape())?.id;
    assert!(!e.pending_job());
    assert!(!e.related_documents(&[id]).contains(&pcb));
    e.resolve_pending(&path, &[pcb], &[], &[(pcb, "Board".into())].into())?;
    assert_eq!(load_project(&path)?.output_job, original);
    assert_eq!(e.snapshot().output_job, edited);
    assert!(e.dirty_documents().contains(&id));
    Ok(())
}

#[test]
fn discarding_board_restores_reversed_plot_order_but_keeps_job_edits() -> anyhow::Result<()> {
    for edit_after in [false, true] {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("jobs.edaproj");
        let mut e = Engine::new(fixture::project_only("Jobs first"));
        save_all(&path, e.snapshot())?;
        let id = e.add_document(&path, OutputJob, Some("Fab"), None)?.id;
        let layers = vec![
            "bottom_copper".into(),
            "top_mask".into(),
            "top_copper".into(),
            "board_outline".into(),
        ];
        for edit in [
            Edit::ConfigurePlots {
                registration: Default::default(),
                layers: layers.clone(),
            },
            Edit::DuplicateJob {
                name: "Review".into(),
            },
        ] {
            e.execute(e.revision(), Command::EditOutputs { edit })?;
        }
        e.resolve_pending(&path, &[id], &[], &Default::default())?;
        let before = e.snapshot().output_job.clone();
        let pcb = e.add_pcb(&path, &shape())?.id;
        if edit_after {
            for edit in [
                Edit::RenameJob {
                    name: "Edited".into(),
                },
                Edit::ConfigurePlots {
                    registration: Default::default(),
                    layers: vec!["top_copper".into()],
                },
            ] {
                e.execute(e.revision(), Command::EditOutputs { edit })?;
            }
        }
        let staged = e.stage_pending_discard(&path, &[pcb])?;
        e.resolve_pending(&path, &[], &[pcb], &Default::default())?;
        let j = &e.snapshot().output_job;
        assert_eq!(&staged.snapshot().output_job, j);
        assert_eq!(e.dirty_documents().contains(&id), edit_after);
        assert_eq!(j.layout, before.layout);
        if edit_after {
            assert_eq!(j.name, "Edited");
            assert_eq!(j.gerber_layers, ["top_copper"]);
        } else {
            assert_eq!(j.gerber_layers, layers);
        }
    }
    Ok(())
}

#[test]
fn repeated_stack_migrations_keep_draft_plot_order_through_history() -> anyhow::Result<()> {
    for (initial, last) in [(2, 6), (4, 2), (4, 4), (4, 6)] {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("draft.edaproj");
        let mut e = Engine::new(fixture::project_only("Jobs first"));
        save_all(&path, e.snapshot())?;
        let id = e.add_document(&path, OutputJob, Some("Fab"), None)?.id;
        let plots = |layers| Command::EditOutputs {
            edit: Edit::ConfigurePlots {
                registration: Default::default(),
                layers,
            },
        };
        e.execute(
            e.revision(),
            plots(vec![
                "bottom_copper".into(),
                "top_mask".into(),
                "top_copper".into(),
                "board_outline".into(),
            ]),
        )?;
        e.execute(
            e.revision(),
            Command::EditOutputs {
                edit: Edit::DuplicateJob {
                    name: "Review".into(),
                },
            },
        )?;
        e.resolve_pending(&path, &[id], &[], &Default::default())?;
        let prior = e.snapshot().output_job.clone();
        let mut board = fixture::power_io().pcb.board;
        board.stack = preset(initial);
        board.copper_layers = initial;
        let pcb = e.add_pcb(&path, &board)?.id;
        e.execute(
            e.revision(),
            Command::PublishStack {
                stack: preset(6),
                details: Default::default(),
            },
        )?;
        let mut rows = preset(last);
        if last > 2 {
            rows.swap(1, 2);
        }
        e.execute(e.revision(), Command::SetStack { stack: rows })?;
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )?;
        e.execute(
            e.revision(),
            Command::Redo {
                transaction_id: e.redo_tip().unwrap(),
            },
        )?;
        e.execute(e.revision(), plots(vec!["bottom_copper".into()]))?;
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )?;
        let staged = e.stage_pending_discard(&path, &[pcb])?;
        assert_eq!(staged.snapshot().output_job.layout, prior.layout);
        assert_eq!(
            staged.snapshot().output_job.gerber_layers,
            prior.gerber_layers
        );
        assert!(!staged.dirty_documents().contains(&id));
        e.execute(
            e.revision(),
            Command::Redo {
                transaction_id: e.redo_tip().unwrap(),
            },
        )?;
        e.resolve_pending(&path, &[], &[pcb], &Default::default())?;
        assert_eq!(e.snapshot().output_job.gerber_layers, ["bottom_copper"]);
        assert_eq!(e.snapshot().output_job.layout, prior.layout);
        assert!(e.dirty_documents().contains(&id));
    }
    Ok(())
}
