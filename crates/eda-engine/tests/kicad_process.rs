//! M8Q. Paired and loose controls derived solely from the project-owned Pair.
use eda_engine::{
    Command, Engine, assembly, cam, eco, export, kicad_project::convert_project, outputs::Edit,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    ProjectRevision, ProjectState,
    outputs::{Generator, Grid, Registration, Report},
    project::AssemblyOutput as Flag,
};
use std::fs;
const PAIR: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
const BOARD: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb");
const PROJECT: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro");

fn imported(sch: Option<&str>, board: &str) -> anyhow::Result<ProjectState> {
    let d = tempfile::tempdir()?;
    let pcb = d.path().join("Pair.kicad_pcb");
    fs::write(&pcb, board)?;
    let path = if let Some(s) = sch {
        fs::write(pcb.with_extension("kicad_sch"), s)?;
        let p = pcb.with_extension("kicad_pro");
        fs::write(&p, PROJECT)?;
        p
    } else {
        pcb
    };
    let (s, _) = convert_project(&path)?;
    let native = d.path().join("offline/Pair.cfproj");
    save_all(&native, &s)?;
    Ok(load_project(&native)?)
}
fn rev() -> ProjectRevision {
    ProjectRevision::new_session()
}
fn job(s: &ProjectState) -> export::DirectReport {
    export::DirectReport {
        generator: Generator::PickPlace,
        variant: None,
        report: Report {
            placement_origin_nm: s.output_job.registration.map(|r| r.origin_nm),
            no_bom: true,
            ..Default::default()
        },
        flags: vec![
            Flag::PlacementCenters,
            Flag::PlacementPadOne,
            Flag::FlipBottomY,
        ],
    }
}

#[test]
fn process_snapshot_and_origin_are_distinct_from_native_coordinates() -> anyhow::Result<()> {
    let stack = r#"(stackup
       (layer F.SilkS(color Green)(thickness 0))
       (layer F.Paste(thickness 0.12))
       (layer F.Mask(thickness 0.0125))
       (layer F.Cu(thickness 0.0152))
       (layer "dielectric 1"(type prepreg)(thickness 0.0994)(material A)(loss_tangent 0.02)
       addsublayer (thickness 0.0994)(material B))
       (layer B.Cu(thickness 0.035))
       (layer B.Paste(type "Bottom Solder Paste"))
       (copper_finish ENIG)(edge_plating yes)(dielectric_constraints no))"#;
    for paired in [None, Some(PAIR)] {
        let original = imported(paired, BOARD)?;
        for (aux, x, y) in [("yes", 8.5, -6.75), ("no", 50., -50.)] {
            let pcb=BOARD.replace("(setup",&format!(r#"(general(thickness 1.6))(setup{stack}(aux_axis_origin 41.5 43.25)(grid_origin 40.5 40.25)(pcbplotparams(useauxorigin {aux})(outputdirectory "/private/directory"))"#))
                .replace("(segment","(via(at 55 50)(size 0.7)(drill 0.3)(layers F.Cu B.Cu)(net 1))(segment");
            let s = imported(paired, &pcb)?;
            assert_eq!(s.pcb.board.outline, original.pcb.board.outline);
            let b = &s.pcb.board;
            let d = &b.stack_details;
            assert_eq!(d.finish, "ENIG");
            assert_eq!(d.masks[0].thickness_um.unwrap().nm(), 12500);
            assert_eq!(b.stack[0].copper_um.nm(), 15200);
            assert_eq!(b.stack[0].dielectric_um.nm(), 198800);
            let src = d.source.as_ref().unwrap();
            assert_eq!(src.grid_nm, Some([40500000, 40250000]));
            assert_eq!(
                s.output_job.registration.unwrap().origin_nm,
                src.reference(aux == "yes").unwrap()
            );
            assert!(!serde_json::to_string(src)?.contains("/private"));
            let t = job(&s).snapshot(&s).map_err(anyhow::Error::msg)?;
            let table = assembly::placement_table(&t);
            let row = &table.rows.iter().find(|(_, r)| r[0] == "R1").unwrap().1;
            for (i, expected) in [(3, x), (4, y), (9, x - 1.), (10, y)] {
                assert!(
                    (row[i].parse::<f64>()? - expected).abs() < 0.000005,
                    "{row:?}"
                );
            }
            let dir = tempfile::tempdir()?;
            let out = dir.path().join("cam");
            export::generate(&s, rev(), &out)?;
            let process = fs::read_to_string(out.join("process-notes.txt"))?;
            assert!(
                process.contains("sublayer 2")
                    && process.contains("differs")
                    && process.contains("ENIG")
            );
            assert!(
                fs::read_to_string(out.join("plated.drl"))?.contains(if aux == "yes" {
                    "X13500Y-6750"
                } else {
                    "X55000Y-50000"
                })
            );
        }
    }
    Ok(())
}

#[test]
fn unsafe_presets_refuse_before_publication_until_deliberate_review() -> anyhow::Result<()> {
    for issue in [
        "(useauxorigin yes)",
        "(layerselection 0x0001)",
        "(mirror yes)",
        "(outputformat 1000)",
        "(negative yes)",
        "(subtractmaskfromsilk yes)",
    ] {
        let pcb = BOARD.replace("(setup", &format!("(setup(pcbplotparams{issue})"));
        let mut e = Engine::new(imported(Some(PAIR), &pcb)?);
        let d = tempfile::tempdir()?;
        let out = d.path().join("films");
        assert!(
            export::generate(e.snapshot(), rev(), &out).is_err(),
            "{issue}"
        );
        assert!(!out.exists());
        fs::create_dir(&out)?;
        fs::write(out.join("prior"), "kept")?;
        assert!(export::generate(e.snapshot(), rev(), &out).is_err());
        assert_eq!(fs::read_dir(&out)?.count(), 1);
        let review = |layers| Command::EditOutputs {
            edit: Edit::ConfigureReviewedPlots {
                registration: Registration {
                    absolute: true,
                    ..Default::default()
                },
                layers,
                all_copper: None,
            },
        };
        assert!(
            e.execute(e.revision(), review(vec!["top_copper".into()]))
                .is_err()
        );
        let layers = e.snapshot().output_job.gerber_layers.clone();
        e.execute(e.revision(), review(layers))?;
        let path = d.path().join("Pair.cfproj");
        save_all(&path, e.snapshot())?;
        export::generate(&load_project(&path)?, rev(), &out)?;
        assert_eq!(fs::read_to_string(out.join("prior"))?, "kept");
    }
    let inactive = imported(
        None,
        &BOARD.replace(
            "(setup",
            "(setup(pcbplotparams(outputformat 4)(mirror yes)(layerselection 0x01))",
        ),
    )?;
    assert!(!eda_engine::outputs::pending_plot_review(
        &inactive.output_job,
        false
    ));
    Ok(())
}

#[test]
fn placement_disagreement_survives_until_explicit_eco() -> anyhow::Result<()> {
    for schematic in [true, false] {
        for board in [true, false] {
            let sch = PAIR.replacen(
                "(on_board yes)",
                if schematic {
                    "(on_board yes)(in_pos_files no)"
                } else {
                    "(on_board yes)(in_pos_files yes)"
                },
                1,
            );
            let pcb = BOARD.replace(
                "(at 50 50)",
                if board {
                    "(at 50 50)(attr exclude_from_pos_files)"
                } else {
                    "(at 50 50)"
                },
            );
            for paired in [None, Some(sch.as_str())] {
                let s = imported(paired, &pcb)?;
                let positions = |s: &ProjectState| assembly::pick_place(s).contains("R1");
                assert_eq!(positions(&s), !board);
                assert_eq!(positions(&job(&s).snapshot(&s).unwrap()), !board);
                if paired.is_none() {
                    continue;
                }
                assert!(assembly::bom_csv(&s).contains("R1"));
                let mut e = Engine::new(s);
                assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
                let r = e
                    .snapshot()
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.designator == "R1")
                    .unwrap();
                assert_eq!(r.part_options.source_in_pos_files, Some(!schematic));
                let mut options = r.part_options.clone();
                if board != schematic {
                    options.reconcile_assembly = true;
                } else {
                    options.exclude_from_pos_files = !schematic;
                }
                let edit = Command::SetPartOptions {
                    component_id: r.id,
                    options,
                };
                let stale = e.revision();
                e.execute(stale, edit)?;
                let proposal = eco::propose(e.snapshot(), e.revision());
                assert_eq!(proposal.rows.len(), 1);
                assert!(matches!(
                    proposal.rows[0].operation,
                    eco::EcoOperation::Assembly { .. }
                ));
                let enabled_row_ids = vec![proposal.rows[0].id];
                let (trial, _) = eco::preview(e.snapshot(), &proposal, &enabled_row_ids)
                    .map_err(anyhow::Error::msg)?;
                assert_eq!(positions(&trial), board);
                assert_eq!(positions(e.snapshot()), !board);
                let apply = Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                };
                assert!(e.execute(stale, apply.clone()).is_err());
                e.execute(e.revision(), apply)?;
                assert_eq!(positions(e.snapshot()), board);
                let transaction_id = e.undo_tip().unwrap();
                e.execute(e.revision(), Command::Undo { transaction_id })?;
                assert_eq!(positions(e.snapshot()), !board);
                e.execute(e.revision(), Command::Redo { transaction_id })?;
                assert_eq!(positions(e.snapshot()), board);
            }
        }
    }
    Ok(())
}

#[test]
fn x2_aperture_keys_are_per_function_even_on_identical_rectangles() -> anyhow::Result<()> {
    let source = BOARD
        .replacen("(size 1 1)", "(size 1.0 1)(property pad_prop_bga)", 1)
        .replacen("(size 1 1)", "(size 1.0 1)(property pad_prop_heatsink)", 1);
    for masked in [true, false] {
        let pcb = if masked {
            source.replace(
                "(property pad_prop_bga)",
                "(property pad_prop_bga)(solder_mask_margin -0.05)",
            )
        } else {
            source.clone()
        };
        let mut s = imported(Some(PAIR), &pcb)?;
        for x2 in [false, true] {
            s.output_job.registration = Some(Registration {
                x2,
                ..Default::default()
            });
            let d = tempfile::tempdir()?;
            let out = d.path().join("cam");
            export::generate(&s, rev(), &out)?;
            let file = out.join("top_copper.gbr");
            let film = fs::read_to_string(&file)?;
            for attr in [
                "SMDPad,CuDef",
                "HeatsinkPad",
                if masked {
                    "BGAPad,SMDef"
                } else {
                    "BGAPad,CuDef"
                },
            ] {
                assert_eq!(
                    film.contains(&format!("%TA.AperFunction,{attr}*%")),
                    x2,
                    "{film}"
                );
            }
            assert_eq!(film.matches("D03*").count(), 4);
            cam::Snapshot::load(&[file], cam::Input::Gerber, None)?;
        }
    }
    let bad = source
        .replacen("smd rect", "thru_hole circle(drill 0.5)", 1)
        .replacen("\"F.Cu\" \"F.Mask\" \"F.Paste\"", "*.Cu *.Mask", 1);
    for paired in [None, Some(PAIR)] {
        let msg = format!("{:#}", imported(paired, &bad).unwrap_err());
        assert!(msg.contains("R1") && msg.contains("BGA"), "{msg}");
    }
    Ok(())
}

#[test]
fn overlay_mesh_joins_before_rounding_and_retries_finer_grid() -> anyhow::Result<()> {
    let mut s=imported(None,&BOARD.replacen("(segment","(gr_poly(pts(xy 42 42)(xy 46 42)(xy 46 42.00042)(xy 42 42.00042))(stroke(width 0)(type solid))(fill yes)(layer B.SilkS))(segment",1))?;
    let d = tempfile::tempdir()?;
    let out = d.path().join("cam");
    s.output_job.registration = Some(Registration {
        format: Grid::Mm43,
        ..Default::default()
    });
    assert!(export::generate(&s, rev(), &out).is_err());
    assert!(!out.exists());
    s.output_job.registration.as_mut().unwrap().format = Grid::Mm46;
    export::generate(&s, rev(), &out)?;
    assert_eq!(
        fs::read_to_string(out.join("bottom_silkscreen.gbr"))?
            .matches("G36*")
            .count(),
        1
    );
    Ok(())
}

#[test]
fn angled_bottom_transforms_centers_separately_from_y_flip() -> anyhow::Result<()> {
    let pcb = BOARD
        .replace(
            "(setup",
            "(setup(aux_axis_origin 41.5 43.25)(pcbplotparams(useauxorigin yes))",
        )
        .replace(
            "(segment(start 51 50)(end 59 50)(layer \"F.Cu\")(width 0.2)(net 1))",
            "",
        )
        .replacen("(layer \"F.Cu\")", "(layer \"B.Cu\")", 1)
        .replacen("(at 50 50)", "(at 50 50 37)", 1)
        .replacen("(at -1 0)", "(at -1 0 54)", 1)
        .replacen("(at 1 0)", "(at 1 0.35 54)", 1)
        .replacen(
            "\"F.Cu\" \"F.Mask\" \"F.Paste\"",
            "\"B.Cu\" \"B.Mask\" \"B.Paste\"",
            2,
        );
    let s = imported(None, &pcb)?;
    let mut pick = job(&s);
    for sign in [-1., 1.] {
        let t = pick.snapshot(&s).map_err(anyhow::Error::msg)?;
        let table = assembly::placement_table(&t);
        let row = &table.rows[0].1;
        for (i, target) in [
            (3, 8.5),
            (4, -6.75 * sign),
            (7, 8.605318),
            (8, -6.889761),
            (9, 7.701364),
            (10, -7.351815 * sign),
        ] {
            assert!(
                (row[i].parse::<f64>()? - target).abs() < 0.000006,
                "{row:?}"
            );
        }
        assert!(assembly::pick_place(&t).contains(&row[7]));
        assert!(assembly::placement_text(&t).contains(&row[10]));
        pick.flags.retain(|&f| f != Flag::FlipBottomY);
    }
    Ok(())
}

#[test]
fn a_position_only_eco_preserves_board_dnp_and_no_bom_after_variant_refit() -> anyhow::Result<()> {
    let pcb = BOARD.replacen("(at 50 50)", "(at 50 50)(attr dnp exclude_from_bom)", 1);
    let s = imported(Some(PAIR), &pcb)?;
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let id = c.id;
    let mut options = c.part_options.clone();
    assert!(!options.dnp && !options.exclude_from_bom && !options.exclude_from_pos_files);
    assert!(!assembly::pick_place(&s).contains("R1"));
    let mut e = Engine::new(s);
    let variant_id = e
        .execute(
            e.revision(),
            Command::CreateVariant {
                name: "Refit".into(),
                description: String::new(),
                copy_from: None,
            },
        )?
        .changed_object_ids[0];
    e.execute(
        e.revision(),
        Command::VaryComponents {
            variant_id,
            component_ids: vec![id],
            change: eda_engine::variants::VariationEdit::NotFitted(false),
        },
    )?;
    let mut pick = job(e.snapshot());
    pick.variant = Some(variant_id);
    let enabled =
        |s: &ProjectState| assembly::pick_place(&pick.snapshot(s).unwrap()).contains("R1");
    assert!(enabled(e.snapshot()));
    options.exclude_from_pos_files = true;
    e.execute(
        e.revision(),
        Command::SetPartOptions {
            component_id: id,
            options,
        },
    )?;
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 1);
    let (trial, _) = eco::preview(e.snapshot(), &proposal, &[proposal.rows[0].id])
        .map_err(anyhow::Error::msg)?;
    let flags = trial
        .pcb
        .components
        .iter()
        .find(|c| c.source_component_id == id)
        .unwrap()
        .assembly_flags()
        .unwrap();
    assert!(flags.dnp && flags.exclude_from_bom && flags.exclude_from_pos_files);
    assert!(!enabled(&trial));
    Ok(())
}
