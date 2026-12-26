//! M9 uses disposable copies of the project-owned Pair circuit.
use eda_engine::{
    Command, Engine, checks, eco,
    kicad_project::{Prior, convert_project, inspect_analysis},
    pours,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Point, ProjectRevision};
use std::fs;

const PAIR: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
const BOARD: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb");
const SETTINGS: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro");
const PAD: &str = r#"(pad "1" smd rect(at -1 0)(size 1 1)(layers "F.Cu" "F.Mask" "F.Paste") )"#;

#[test]
fn omitted_terminal_needs_independent_evidence_and_remains_live() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let path = root.join("Pair.kicad_pro");
    let board = path.with_extension("kicad_pcb");
    let source = BOARD
        .replace(PAD, "")
        .replacen("Audit:Pair", "Audit:Short", 1);
    fs::write(&path, SETTINGS)?;
    fs::write(
        path.with_extension("kicad_sch"),
        PAIR.replacen("Audit:Pair", "Audit:Short", 2),
    )?;
    fs::write(&board, &source)?;
    let report = inspect_analysis(&path, Prior::Automatic)?;
    assert_eq!(report["conversion"], "refused");
    assert!(
        report["blocker"]["reason"]
            .as_str()
            .unwrap()
            .contains("unmatched symbol pin 1")
    );
    fs::create_dir(root.join("Audit.pretty"))?;
    fs::write(
        root.join("fp-lib-table"),
        r#"(fp_lib_table(lib(name Audit)(type KiCad)(uri "${KIPRJMOD}/Audit.pretty")))"#,
    )?;
    let file = root.join("Audit.pretty/Short.kicad_mod");
    let local = r#"(footprint "Short"(version 20241229)(layer "F.Cu")(pad "2" smd rect(at 1 0)(size 1 1)(layers "F.Cu" "F.Mask" "F.Paste")))"#;
    for bad in [
        local.replace("Short", "Long"),
        local.replace("(at 1", "(at 2"),
        local.replace("(pad", &format!("{PAD}(pad")),
    ] {
        fs::write(&file, bad)?;
        assert!(convert_project(&path).is_err());
    }
    fs::write(&file, local)?;
    let (s, r) = convert_project(&path)?;
    assert_eq!(r.membership.terminals.len(), 4);
    assert_eq!(r.membership.sites.len(), 3);
    assert!(
        r.nets
            .iter()
            .any(|g| g.contains(&("R1".into(), "1".into())))
    );
    assert_eq!(r.matching_groups, 1);
    r.verify_sources()?;
    fs::write(
        &board,
        source.replace(" (net 1 \"LINK\")))(footprint", " ))(footprint"),
    )?;
    assert!(convert_project(&path).is_err());
    fs::write(&file, local.replace("Short", "Long"))?;
    assert!(r.verify_sources().is_err());
    let native = root.join("Pair.cfproj");
    save_all(&native, &s)?;
    let mut engine = Engine::new(load_project(&native)?);
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert!(proposal.rows.is_empty());
    assert!(proposal.unplaced_terminals[0].contains("R1.1"));
    assert!(
        checks::erc(engine.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_UNMAPPED_PIN")
    );
    let label_id = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "LINK")
        .unwrap()
        .id;
    engine.execute(
        engine.revision(),
        Command::SetNetLabel {
            label_id,
            name: Some("IN".into()),
            position: None,
        },
    )?;
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(proposal.rows.len(), 1);
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine.execute(
        engine.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )?;
    assert!(eco::terminal_blocker(engine.snapshot()).is_some());
    let transaction_id = engine.undo_tip().unwrap();
    engine.execute(engine.revision(), Command::Undo { transaction_id })?;
    assert!(eco::terminal_blocker(engine.snapshot()).is_some());
    engine.execute(engine.revision(), Command::Redo { transaction_id })?;
    assert!(eco::terminal_blocker(engine.snapshot()).is_some());
    // A replacement resolves the schematic mapping. The as-installed
    // board remains pending until its own ECO is actually applied.
    let r1 = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let r2 = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R2")
        .unwrap();
    engine.execute(
        engine.revision(),
        Command::SetComponent {
            component_id: r1.id,
            designator: None,
            value: None,
            footprint_id: Some(r2.footprint_id),
        },
    )?;
    assert!(
        eco::terminal_blocker(engine.snapshot())
            .unwrap()
            .contains("installed")
    );
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine.execute(
        engine.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )?;
    assert!(eco::terminal_blocker(engine.snapshot()).is_none());
    let transaction_id = engine.undo_tip().unwrap();
    engine.execute(engine.revision(), Command::Undo { transaction_id })?;
    assert!(eco::terminal_blocker(engine.snapshot()).is_some());
    engine.execute(engine.revision(), Command::Redo { transaction_id })?;
    assert!(eco::terminal_blocker(engine.snapshot()).is_none());
    save_all(&native, engine.snapshot())?;
    assert!(eco::terminal_blocker(&load_project(&native)?).is_none());
    Ok(())
}

#[test]
fn geometry_and_drc_exclusions_do_not_depend_on_counts() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Pair.kicad_pro");
    let raw=SETTINGS.replace("\"rules\":",r#""drc_exclusions":[["clearance|123|456|bcf23f73-767f-4a02-97d2-c6a70ad58f03|bcf23f73-767f-4a02-97d2-c6a70ad58f04",""],["clearance|7|8|unknown","review"],["courtyards_overlap|1|2|abc",""]],"rules":"#);
    fs::write(&path, raw)?;
    fs::write(path.with_extension("kicad_sch"), PAIR)?;
    fs::write(path.with_extension("kicad_pcb"), BOARD)?;
    let (s, r) = convert_project(&path)?;
    assert_eq!(
        r.notices
            .iter()
            .filter(|n| n.starts_with("Source DRC exclusion"))
            .count(),
        3
    );
    assert!(
        r.notices
            .iter()
            .any(|n| n.contains("unresolved source identities") && n.contains("review"))
    );
    assert!(r.notices.iter().any(|n| n.contains("unsupported type")));
    assert!(eda_engine::reporting::waivers(&s.manifest).is_empty());
    assert_eq!(r.check_geometry(&s, None)?, r.geometry);
    for change in 0..8 {
        let mut v = s.clone();
        match change {
            0 => v.pcb.components[0].position.x += 1,
            1 => v.pcb.tracks[0].vertices[1].y += 1,
            2 => v.pcb.tracks[0].layer = eda_model::Layer::BottomCopper,
            3 => {
                v.footprints
                    .footprints
                    .iter_mut()
                    .find(|f| f.id == v.pcb.components[0].footprint_id)
                    .unwrap()
                    .pads[0]
                    .frame
                    .rotation = 90_000_000
            }
            4 => v.pcb.board.outline[0].x += 1,
            5 => v.pcb.tracks[0].width += 1,
            6 => {
                v.footprints
                    .footprints
                    .iter_mut()
                    .find(|f| f.id == v.pcb.components[0].footprint_id)
                    .unwrap()
                    .pads[0]
                    .layer_mask = 2
            }
            _ => {
                let (a, b) = v.pcb.pads.split_at_mut(1);
                std::mem::swap(&mut a[0].footprint_pad_id, &mut b[0].footprint_pad_id);
            }
        }
        assert!(r.check_geometry(&v, None).is_err(), "{change}");
    }
    let path = path.with_extension("kicad_pcb");
    let inspect = inspect_analysis(&path, Prior::Automatic)?;
    assert!(inspect["evidence"]["matching_groups"].is_null());
    assert_eq!(inspect["evidence"]["comparison"], "unavailable");
    assert!(
        eco::propose(&s, ProjectRevision::new_session())
            .rows
            .is_empty()
    );
    Ok(())
}

#[test]
fn opposing_spokes_require_mutual_reach_and_clearance() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Pair.kicad_pcb");
    for (offset, fence, expected) in [
        (0., false, true),
        (0.03, false, true),
        (0.12, false, false),
        (0., true, false),
    ] {
        let source = BOARD
            .replace(
                "(segment(start 51 50)(end 59 50)(layer \"F.Cu\")(width 0.2)(net 1))",
                "",
            )
            .replace("(at 50 50)", "(at 54 49.57)")
            .replace("(at 60 50)", &format!("(at {} 50.43)", 56. + offset))
            .replace("(size 1 1)", "(size 0.25 0.68)")
            .replacen("(net 1 \"LINK\")", "(net 1 \"LINK\")(net 2 OTHER)", 1);
        let crossing = if fence {
            "(segment(start 54 50)(end 56 50)(layer F.Cu)(width 0.1)(net 2))"
        } else {
            ""
        };
        fs::write(&path,format!("{}{}(zone(net 1)(net_name LINK)(layer F.Cu)(hatch edge 0.5)
            (connect_pads(clearance 0.15))(min_thickness 0.15)(fill yes(thermal_gap 0.13)(thermal_bridge_width 0.157)(island_removal_mode 1))
            (polygon(pts(xy 43 43)(xy 67 43)(xy 67 57)(xy 43 57)))))",source.trim_end().strip_suffix(')').unwrap(),crossing))?;
        let (s, _) = convert_project(&path)?;
        let mm = |x: f64| (x / 0.00000254).round() as i64;
        let center = Point::new(mm(15.), mm(10.));
        assert_eq!(
            pours::fill(&s).iter().any(|i| i.contains(center)),
            expected,
            "{offset} {fence}"
        );
    }
    Ok(())
}

#[test]
fn repeated_channel_omission_is_live_without_history() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = root.join("Dual.kicad_pro");
    let inputs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for item in fs::read_dir(inputs)? {
        let file = item?;
        fs::copy(file.path(), root.join(file.file_name()))?;
    }
    let sheet = root.join("Channel.kicad_sch");
    fs::write(
        &sheet,
        fs::read_to_string(&sheet)?
            .replace("Library:Unpublished", "Board:Edited")
            .replace(
                "(no_connect (at 47 50))",
                r#"(global_label "SENSOR" (at 47 50 0))"#,
            ),
    )?;
    let board = path.with_extension("kicad_pcb");
    let data = fs::read_to_string(&board)?;
    let (first, last) = data.split_once("(property Reference D2").unwrap();
    fs::write(
        &board,
        format!(
            "{first}(property Reference D2{}",
            last.replace(
                "(pad A smd rect(at 1 0 90)(size 2 1)(layers F.Cu F.Mask F.Paste))",
                ""
            )
        ),
    )?;
    fs::create_dir(root.join("Board.pretty"))?;
    fs::write(
        root.join("fp-lib-table"),
        r#"(fp_lib_table(lib(name Board)(type KiCad)(uri "${KIPRJMOD}/Board.pretty")))"#,
    )?;
    fs::write(
        root.join("Board.pretty/Edited.kicad_mod"),
        r#"(footprint "Edited"(version 20241229)(layer "F.Cu")(pad "K" smd rect(at -1 0 -90)(size 3 1)(layers F.Cu F.Mask F.Paste)))"#,
    )?;
    let (s, r) = convert_project(&path)?;
    assert_eq!(
        r.evidence()?["outstanding_terminals"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let native = root.join("Dual.cfproj");
    save_all(&native, &s)?;
    let s = load_project(&native)?;
    let hits = eco::unplaced_terminals(&s);
    assert_eq!(hits.len(), 1);
    let (_, channel, name) = eda_engine::channels::locate(&s.schematic, hits[0].0).unwrap();
    assert!(channel.is_some() && name == "D2");
    assert!(eco::terminal_blocker(&s).unwrap().contains("D2.A"));
    assert!(
        eco::propose(&s, ProjectRevision::new_session()).unplaced_terminals[0].contains("D2.A")
    );
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_UNMAPPED_PIN" && f.explanation.contains("D2"))
    );
    Ok(())
}
