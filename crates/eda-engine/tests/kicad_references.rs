//! M8T. Inspect the bytes owned by each placement after retiring the sources.
use base64::Engine as _;
use eda_engine::{
    Command, Coordinate, Engine,
    kicad_project::{convert_project, convert_selection},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{ProjectState, Unit, schematic::ImportOrigin};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const PAIR: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
const BOARD: &str = include_str!("../../../fixtures/kicad_names/Pair.kicad_pcb");
const PROJECT: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro");
const LIB: &str =
    include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym");
const MODEL: &str =
    ".subckt ONE A B\nR1 A B 1k\n.ends ONE\n.subckt TWO A B\nR2 A B 2k\n.ends TWO\n";
const PDF: &[u8] = b"%PDF-1.7\n%\xff\n%%EOF";
fn write(folder: &Path, fields: &str, second: &str, default: &str) -> anyhow::Result<()> {
    let sch = PAIR
        .replace(
            "(property \"Reference\" \"R1\")",
            &format!("(property Reference R1){fields}"),
        )
        .replace(
            "(property \"Reference\" \"R2\")",
            &format!("(property Reference R2){second}"),
        )
        .replace("(symbol \"R_1_1\"", &format!("{default}(symbol \"R_1_1\""));
    fs::write(folder.join("Pair.kicad_pro"), PROJECT)?;
    fs::write(folder.join("Pair.kicad_pcb"), BOARD)?;
    fs::write(folder.join("Pair.kicad_sch"), sch)?;
    Ok(())
}
fn owner<'a>(s: &'a ProjectState, r: &str) -> Option<&'a ImportOrigin> {
    let id = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == r)?
        .symbol_id;
    s.symbols
        .symbols
        .iter()
        .find(|x| x.id == id)?
        .import
        .as_ref()
}
fn reopen(state: &ProjectState) -> anyhow::Result<ProjectState> {
    let dst = tempfile::tempdir()?;
    let f = dst.path().join(format!("{}.cfproj", state.manifest.name));
    save_all(&f, state)?;
    Ok(load_project(&f)?)
}

#[test]
fn distinct_devices_stay_distinct_across_both_routes() -> anyhow::Result<()> {
    for ext in ["kicad_sch", "kicad_pro"] {
        let src = tempfile::tempdir()?;
        let dir = src.path();
        fs::create_dir(dir.join("同名"))?;
        fs::write(dir.join("a.PDF"), PDF)?;
        fs::write(dir.join("a.lib"), MODEL)?;
        fs::write(dir.join("同名/a.PDF"), b"%PDF-second")?;
        fs::write(dir.join("同名/a.lib"), MODEL.replace("2k", "3k"))?;
        write(
            dir,
            "(property Sim.Name ONE)(property Sim.Pins \"1=B 2=A\")",
            "(property Datasheet 同名/a.PDF)(property Sim.Library 同名/a.lib)",
            "(property Datasheet \"${KIPRJMOD}/a.PDF\")(property Sim.Library a.lib)(property Sim.Name TWO)",
        )?;
        let (s, report) = convert_project(&dir.join(format!("Pair.{ext}")))?;
        drop(src);
        report.verify_sources()?;
        let s = reopen(&s)?;
        let (_, targets) = eda_engine::simulation::schematic_targets(&s);
        assert!(targets.has_source_model("R1"));
        let a = owner(&s, "R1").unwrap();
        let b = owner(&s, "R2").unwrap();
        assert_eq!(a.datasheet_pdf, PDF);
        assert_eq!(b.datasheet_pdf, b"%PDF-second");
        assert_eq!(a.spice_models[0].contents, MODEL);
        assert_eq!(b.spice_models[0].contents, MODEL.replace("2k", "3k"));
        assert_eq!(a.spice_models[0].definition, "ONE");
        assert_eq!(a.spice_models[0].pin_hints["B"], "1");
        assert_eq!(b.spice_models[0].definition, "TWO");
        assert!(b.spice_models[0].pin_hints.is_empty());
        assert_eq!(b.spice_models[0].source, "同名/a.lib");
        if ext == "kicad_pro" {
            use eda_engine::component_library::updates::{Action, Edit, Plan};
            let part = |name: &str| {
                s.schematic
                    .components
                    .iter()
                    .find(|c| c.designator == name)
                    .unwrap()
            };
            let id = part("R1").id;
            let plan = Plan {
                entries: vec![],
                edits: vec![Edit {
                    component_id: id,
                    action: Action::Replace {
                        symbol_id: part("R2").symbol_id,
                        footprint_id: part("R2").footprint_id.unwrap(),
                        value: "1k".into(),
                        pin_map: [("1".into(), "1".into()), ("2".into(), "2".into())].into(),
                    },
                }],
            };
            let mut engine = Engine::new(s.clone());
            engine.execute(
                engine.revision(),
                Command::UpdateFromLibraries {
                    function_approvals: Default::default(),
                    plan: Box::new(plan),
                },
            )?;
            assert_eq!(owner(engine.snapshot(), "R1"), Some(b));
            let updated = engine
                .snapshot()
                .schematic
                .components
                .iter()
                .find(|c| c.id == id)
                .unwrap();
            assert!(
                updated
                    .part_options
                    .fields
                    .iter()
                    .all(|f| f.key != "Sim.Pins")
            );
            let transaction_id = engine.undo_tip().unwrap();
            engine.execute(engine.revision(), Command::Undo { transaction_id })?;
            assert_eq!(owner(engine.snapshot(), "R1"), Some(a));
            engine.execute(engine.revision(), Command::Redo { transaction_id })?;
            let copy = reopen(engine.snapshot())?;
            assert_eq!(owner(&copy, "R1"), Some(b));
            assert_eq!(owner(&copy, "R2"), Some(b));
        }
        assert!(
            !report
                .notices
                .iter()
                .any(|n| n.contains("datasheets are not imported"))
        );
    }
    Ok(())
}

#[test]
fn unsupported_settings_never_select_a_fallback() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let dir = src.path();
    fs::write(dir.join("a.lib"), MODEL)?;
    fs::write(dir.join("a.pdf"), PDF)?;
    for (settings, reason) in [
        (
            "(property Sim.Name TWO)(property Sim.Pins \"3=A 2=B\")",
            "Sim.Pins",
        ),
        (
            "(property Sim.Name ONE)(property Sim.Params \"r=3\")",
            "Sim.Params",
        ),
        ("(property Sim.Name ONE)(exclude_from_sim yes)", "Excluded"),
        (
            "(property Sim.Name ONE)(property Spice_Model TWO)",
            "Conflicting",
        ),
        (
            "(property Sim.Name ONE)(property Sim.Enable 0)",
            "Sim.Enable",
        ),
        ("(property Sim.Name ~)", "cleared"),
        ("", "Missing model name"),
    ] {
        write(
            dir,
            settings,
            "(property Datasheet ~)(property Sim.Library \"\")",
            "(property Datasheet a.pdf)(property Sim.Library a.lib)",
        )?;
        let (s, r) = convert_project(&dir.join("Pair.kicad_sch"))?;
        let s = reopen(&s)?;
        let (_, targets) = eda_engine::simulation::schematic_targets(&s);
        if reason == "Excluded" {
            assert!(targets.circuit.skipped.contains("R1"));
        } else {
            assert!(targets.has_source_model("R1"), "{settings}");
        }
        let a = owner(&s, "R1").unwrap();
        assert!(a.spice_models.is_empty());
        assert_eq!(a.references.links[1].source, MODEL.as_bytes());
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("R1") && n.contains(reason)),
            "{:?}",
            r.notices
        );
        assert!(owner(&s, "R2").is_none());
    }
    Ok(())
}

#[test]
fn unsupported_sources_with_relative_dependencies_are_inert() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("models"))?;
    let main = b".include \"models/sub.inc\"\r\n.model RES R(R=1)\r\n";
    let dep = b".lib extra.lib FAST\n.include missing.lib\n.include ../../outside.lib\n";
    let extra = b".include sub.inc\n";
    let ibis = b"[IBIS Ver] 1.1\n[End]\n";
    fs::write(root.join("main.lib"), main)?;
    fs::write(root.join("models/sub.inc"), dep)?;
    fs::write(root.join("models/extra.lib"), extra)?;
    fs::write(root.join("device.ibs"), ibis)?;
    fs::write(root.join("unrelated.lib"), "secret")?;
    write(
        root,
        "(property Sim.Library main.lib)(property Sim.Name RES)",
        "(property Sim.Library device.ibs)(property Sim.Device IBIS)(property Sim.Ibis.Pin 3)",
        "",
    )?;
    let (s, r) = convert_project(&root.join("Pair.kicad_pro"))?;
    drop(dir);
    let s = reopen(&s)?;
    let a = owner(&s, "R1").unwrap();
    let b = owner(&s, "R2").unwrap();
    assert!(a.spice_models.is_empty() && b.spice_models.is_empty());
    assert_eq!(b.references.links[0].source, ibis);
    assert_eq!(b.parameters["Sim.Ibis.Pin"], "3");
    assert_eq!(a.references.links[0].source, main);
    assert_eq!(a.references.links[1].source, dep);
    assert_eq!(a.references.links[2].source, extra);
    for text in ["cycle", "missing.lib", "unsafe traversal"] {
        assert!(r.notices.iter().any(|s| s.contains(text)));
    }
    assert_eq!(a.references.links.len(), 6);
    Ok(())
}

#[test]
fn library_inheritance_and_placement_without_footprints() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let file = src.path().join("Parts.kicad_sym");
    fs::write(src.path().join("a.pdf"), PDF)?;
    fs::write(src.path().join("a.model"), ".model DTEST D(IS=1n)\n")?;
    let lib=LIB.replace("(property \"MP\"","(property Datasheet a.pdf)(property Sim.Library a.model)(property Sim.Name DTEST)(property Sim.Pins \"A=K K=A\")(property \"MP\"");
    fs::write(
        &file,
        format!(
            "{} (symbol Derived(extends CF-D2)(property Datasheet https://example.invalid)(property Sim.Library ~)))",
            lib.trim().strip_suffix(')').unwrap()
        ),
    )?;
    let (s, _) = convert_selection(None, false, &[file])?;
    drop(src);
    let s = reopen(&s)?;
    let d = s
        .symbols
        .symbols
        .iter()
        .find(|s| s.name == "Derived")
        .unwrap()
        .import
        .as_ref()
        .unwrap();
    assert!(d.spice_models.is_empty() && d.datasheet_pdf.is_empty());
    assert_eq!(d.references.links[0].locator, "https://example.invalid");
    let id = s
        .symbols
        .symbols
        .iter()
        .find(|s| s.name == "CF-D2")
        .unwrap()
        .id;
    let dst = tempfile::tempdir()?;
    let mut e = Engine::new(s);
    e.add_document(
        &dst.path().join("Parts.cfproj"),
        eda_model::DocumentKind::Schematic,
        None,
        None,
    )?;
    e.execute(
        e.revision(),
        Command::AddComponent {
            symbol_id: id,
            sheet_id: e.snapshot().schematic.sheets[0].id,
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: None,
            position: Coordinate {
                x: "10".into(),
                y: "20".into(),
                unit: Unit::Millimeter,
            },
            rotation: 0,
            designator: "D1".into(),
            value: "LED".into(),
        },
    )?;
    let s = reopen(e.snapshot())?;
    assert!(s.schematic.components[0].footprint_id.is_none());
    let a = owner(&s, "D1").unwrap();
    assert_eq!(a.datasheet_pdf, PDF);
    assert_eq!(a.spice_models[0].pin_hints["A"], "K");
    Ok(())
}

#[test]
fn check_embedded_scope_and_checksum() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let zipped = zstd::stream::encode_all(PDF, 1)?;
    let data = base64::engine::general_purpose::STANDARD.encode(zipped);
    let payload = format!(
        "(embedded_files(file(name a.pdf)(type datasheet)(data |{data}|)(checksum {:x})))",
        Sha256::digest(PDF)
    );
    for (local, root, reason) in [
        ("", payload.as_str(), ""),
        (payload.as_str(), "", ""),
        (payload.as_str(), payload.as_str(), "Ambiguous"),
        (
            &payload.replace("checksum ", "checksum 0"),
            "",
            "checksum mismatch",
        ),
    ] {
        write(
            dir.path(),
            "(property Datasheet kicad-embed://a.pdf)",
            "",
            local,
        )?;
        let file = dir.path().join("Pair.kicad_sch");
        fs::write(
            &file,
            fs::read_to_string(&file)?.replace("(paper \"A4\")", &format!("(paper A4){root}")),
        )?;
        let (s, r) = convert_project(&file)?;
        let a = owner(&s, "R1").unwrap();
        if reason.is_empty() {
            assert_eq!(a.datasheet_pdf, PDF);
        } else {
            assert!(a.datasheet_pdf.is_empty() && r.notices.iter().any(|n| n.contains(reason)));
        }
    }
    Ok(())
}

#[test]
fn split_packages_keep_unit_exclusions_on_repeat() -> anyhow::Result<()> {
    for ext in ["kicad_sch", "kicad_pro"] {
        for masks in [[true, false], [false, true]] {
            let dir = tempfile::tempdir()?;
            let flag = |i: usize| {
                if masks[i] {
                    "(exclude_from_sim yes)"
                } else {
                    "(exclude_from_sim no)"
                }
            };
            write(dir.path(), flag(0), flag(1), "")?;
            let file = dir.path().join("Pair.kicad_sch");
            let sheet = fs::read_to_string(&file)?.replace(
                "(pin passive line(at 2.54",
                r#")(symbol "R_2_1"(pin passive line(at 2.54"#,
            );
            let (a, b) = sheet.split_once("(at 76.2 50.8 0)").unwrap();
            let b = b.replace("R2", "R1").replace("(unit 1)", "(unit 2)");
            fs::write(&file, format!("{a}(at 76.2 50.8 0){b}"))?;
            let (front, rest) = BOARD.split_once("(segment").unwrap();
            let fp = rest.split("(footprint").nth(1).unwrap();
            fs::write(
                dir.path().join("Pair.kicad_pcb"),
                format!("{front}(footprint{fp})").replace("(net 1 \"LINK\")", ""),
            )?;
            let (s, _) = convert_project(&dir.path().join(format!("Pair.{ext}")))?;
            let s = reopen(&s)?;
            let mut engine = Engine::new(s.clone());
            let mut package_id = None;
            for (i, mask) in masks.into_iter().enumerate() {
                let symbol = s
                    .symbols
                    .symbols
                    .iter()
                    .find(|sym| sym.unit.is_some_and(|u| usize::from(u.number) == i + 1))
                    .unwrap();
                assert_eq!(
                    symbol.import.as_ref().unwrap().references.exclude_from_sim,
                    mask
                );
                assert_eq!(
                    s.schematic
                        .components
                        .iter()
                        .find(|c| c.symbol_id == symbol.id)
                        .unwrap()
                        .part_options
                        .exclude_from_sim,
                    mask
                );
                engine.execute(
                    engine.revision(),
                    Command::AddComponent {
                        symbol_id: symbol.id,
                        sheet_id: s.schematic.sheets[0].id,
                        catalog_part: None,
                        package_id,
                        mirrored: false,
                        cut_wire: None,
                        footprint_id: None,
                        position: Coordinate {
                            x: (10 + i * 20).to_string(),
                            y: "20".into(),
                            unit: Unit::Millimeter,
                        },
                        rotation: 0,
                        designator: "R3".into(),
                        value: "1k".into(),
                    },
                )?;
                let part = engine
                    .snapshot()
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.designator == "R3" && c.symbol_id == symbol.id)
                    .unwrap();
                package_id = part.package_id;
                assert_eq!(part.part_options.exclude_from_sim, mask);
            }
            assert_eq!(reopen(engine.snapshot())?.schematic.components.len(), 4);

            // A shared electrical model still needs all of its terminals.
            let model_fields = "(property Sim.Library pair.lib)(property Sim.Name ONE)";
            let shared = fs::read_to_string(&file)?.replace(
                "(exclude_from_sim",
                &format!("{model_fields}(exclude_from_sim"),
            );
            fs::write(&file, &shared)?;
            fs::write(dir.path().join("pair.lib"), MODEL)?;
            let project = dir.path().join(format!("Pair.{ext}"));
            let (s, report) = convert_project(&project)?;
            assert!(
                report
                    .notices
                    .iter()
                    .any(|n| n.contains("Excluded from simulation"))
            );
            assert_eq!(s.schematic.components.len(), 2);
            for part in &s.schematic.components {
                let symbol = s
                    .symbols
                    .symbols
                    .iter()
                    .find(|sym| sym.id == part.symbol_id)
                    .unwrap();
                let origin = symbol.import.as_ref().unwrap();
                assert!(origin.spice_models.is_empty());
                assert_eq!(origin.references.links[0].source, MODEL.as_bytes());
            }
            fs::write(&file, shared.replacen("Sim.Name ONE", "Sim.Name TWO", 1))?;
            assert!(convert_project(&project).is_err());
        }
    }
    Ok(())
}

#[test]
fn relative_dependencies_can_return_to_root_but_never_escape() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let root = src.path().join("src");
    fs::create_dir_all(root.join("subdir"))?;
    write(&root, "(property Sim.Library pair.lib)", "", "")?;
    fs::write(root.join("pair.lib"), ".include subdir/bias.inc\n")?;
    fs::write(
        root.join("subdir/bias.inc"),
        ".include ../common.inc\n.include ../pair.lib\n.include ../../outside.inc\n.include ../link/../secret.inc\n",
    )?;
    fs::write(root.join("common.inc"), MODEL)?;
    fs::write(src.path().join("outside.inc"), "never read")?;
    fs::write(root.join("secret.inc"), "never read")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(src.path(), root.join("link"))?;
    let (s, r) = convert_project(&root.join("Pair.kicad_sch"))?;
    drop(src);
    let s = reopen(&s)?;
    let links = &owner(&s, "R1").unwrap().references.links;
    assert_eq!(links.len(), 6, "{links:?}");
    assert_eq!(links[2].locator, "common.inc");
    assert_eq!(links[2].source, MODEL.as_bytes());
    assert!(links[3..].iter().all(|l| l.source.is_empty()));
    for text in ["cycle", "unsafe traversal"] {
        assert!(
            r.notices.iter().any(|n| n.contains(text)),
            "{:?}",
            r.notices
        );
    }
    #[cfg(unix)]
    assert!(links[5].status.contains("Unsafe dependency folder"));
    Ok(())
}
