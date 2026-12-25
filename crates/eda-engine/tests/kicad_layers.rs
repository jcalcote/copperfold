use eda_engine::{
    checks,
    kicad_project::{convert_project, remap_layers},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Layer::{self, *},
    primitive::Face,
};
use std::fs;

const FOUR: &str = include_str!("../../../fixtures/kicad_layers/Four.kicad_pcb");
const SWAP: [Layer; 4] = [TopCopper, Inner(2), Inner(1), BottomCopper];

#[test]
fn changed_artwork_reopens_without_source_and_preserves_stack() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Layer test.kicad_pcb");
    fs::write(
        &path,
        FOUR.replace("In1.Cu signal", "In1.Cu power \"Power rail\"")
            .replace("(31 B.Cu signal)", "(31 B.Cu signal)(49 F.Fab user)"),
    )?;
    let (state, report) = convert_project(&path)?;
    fs::remove_file(path)?;
    assert!(
        report.layers.rows.iter().any(|r| r.name == "F.Fab"
            && r.destination.contains("Assembly")
            && r.warning.is_none())
    );
    assert!(report.layers.rows[1].label().contains("Power rail"));
    assert!(
        report
            .layers
            .rows
            .iter()
            .any(|r| r.name == "F.Mask" && r.key.is_none())
    );
    for invalid in [
        &SWAP[..3],
        &[TopCopper, Inner(2), Inner(2), BottomCopper],
        &[TopCopper, Inner(2), Inner(3), BottomCopper],
        &[BottomCopper, Inner(2), Inner(1), TopCopper],
    ] {
        assert!(remap_layers(&state, &report, invalid).is_err());
    }
    let (mapped, review) = remap_layers(&state, &report, &SWAP)?;
    assert!(review.layers.changed && review.drc_count == 0);
    assert!(
        review
            .copper_mapping
            .contains(&"In1.Cu to Mid-Layer 2".into())
    );
    assert_eq!(
        state
            .pcb
            .board
            .stack
            .iter()
            .map(|r| r.copper_um)
            .collect::<Vec<_>>(),
        [35, 18, 35, 35]
    );
    let file = dir.path().join("offline/Native.edaproj");
    save_all(&file, &mapped)?;
    let saved = load_project(&file)?;
    let mut expected = state.pcb.clone();
    assert_eq!(expected.tracks[0].layer, Inner(1));
    assert_eq!(expected.tracks[1].layer, Inner(2));
    expected.tracks[0].layer = Inner(2);
    expected.tracks[1].layer = Inner(1);
    assert_eq!(saved.pcb, expected);
    assert!(checks::drc(&saved).is_empty());
    assert!(remap_layers(&mapped, &review, &SWAP).is_err());
    Ok(())
}

#[test]
fn unknown_foils_and_ambiguous_stacks_block_identity() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Review.kicad_pcb");
    for (old, new, reason) in [
        (
            "(layer In2.Cu",
            "(layer Ghost.Cu (thickness 0.025))(layer In2.Cu",
            "Ghost.Cu",
        ),
        ("2 In2.Cu", "1 In2.Cu", "Duplicate layer key"),
        ("2 In2.Cu", "2 In1.Cu", "duplicate layer name"),
        ("2 In2.Cu", "2 In02.Cu", "Ambiguous copper"),
        (
            "layer In2.Cu (thickness",
            "layer In2.Cu (type plane)(thickness",
            "type",
        ),
        (
            "dielectric 1\"",
            "dielectric 1\" (type copper)",
            "Unknown foil",
        ),
        (
            "(setup(stackup",
            "(setup(stackup)(stackup",
            "ambiguous stackup",
        ),
        (
            "layer In2.Cu (thickness",
            "layer In1.Cu (thickness",
            "Duplicate stack",
        ),
        ("1 In1.Cu signal", "1 In1.Cu signal B.Cu", "alias"),
    ] {
        fs::write(&path, FOUR.replacen(old, new, 1))?;
        let err = convert_project(&path)
            .err()
            .expect("invalid identity mapping");
        let message = format!("{err:#}");
        assert!(
            message.contains("Review.kicad_pcb") && message.contains(reason),
            "{message}"
        );
    }
    fs::write(&path, FOUR)?;
    convert_project(&path)?;
    Ok(())
}

#[test]
fn partial_drills_and_scoped_rules_lock_but_keep_identity() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for f in fs::read_dir(source)? {
        let f = f?;
        fs::copy(f.path(), dir.path().join(f.file_name()))?;
    }
    let pro = dir.path().join("Dual.kicad_pro");
    let pcb = pro.with_extension("kicad_pcb");
    let (state, report) = convert_project(&pro)?;
    assert!(report.layers.locks.iter().any(|s| s.contains("via span")));
    assert!(remap_layers(&state, &report, &SWAP).is_err());
    remap_layers(&state, &report, &state.pcb.board.layers())?;
    let text = fs::read_to_string(&pcb)?
        .replace("via blind", "via")
        .replace("layers F.Cu In1.Cu)(net 1)", "layers F.Cu B.Cu)(net 1)")
        .replace("(layer F.Cu)(width 0.2)", "(layer In1.Cu)(width 0.2)")
        .replace(
            "(layers F.Cu B.Cu)(name Barrier)",
            "(layers In1.Cu B.Cu)(name Barrier)",
        );
    fs::write(&pcb, text)?;
    let (state, report) = convert_project(&pro)?;
    assert!(report.layers.locks.iter().any(|s| s.contains("rule")));
    assert!(remap_layers(&state, &report, &SWAP).is_err());
    fs::remove_file(pro.with_extension("kicad_dru"))?;
    let (state, report) = convert_project(&pro)?;
    let (result, review) = remap_layers(&state, &report, &SWAP)?;
    assert_eq!(review.drc_count, report.drc_count);
    assert!(review.layers.rows[1].artwork.contains("2 tracks · 1 arcs"));
    assert!(review.layers.rows[2].artwork.contains("0 tracks · 0 arcs"));
    assert_eq!(result.pcb.vias, state.pcb.vias);
    let b = &result.pcb.board;
    assert!(
        b.primitives
            .iter()
            .any(|p| p.face == Face::Inner(2) && p.arc())
    );
    assert!(
        b.primitives
            .iter()
            .any(|p| p.face == Face::Inner(2) && p.keepout())
    );
    assert!(b.pours.polygons.iter().any(|p| p.layer == Inner(2)));
    Ok(())
}

#[test]
fn only_boards_get_mappings_in_mixed_library_imports() -> anyhow::Result<()> {
    use eda_engine::kicad_project::convert_selection;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Review.kicad_pcb");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let files = [root.join("libraries/copperfold-kicad-sample/CF-D2.kicad_sym")];
    let pro = root.join("kicad_rules/Dual.kicad_pro");
    let sch = pro.with_extension("kicad_sch");
    for (design, only) in [
        (None, false),
        (Some(pro.as_path()), true),
        (Some(sch.as_path()), false),
    ] {
        let (_, report) = convert_selection(design, only, &files)?;
        assert!(report.layers.rows.is_empty());
    }
    let abbreviated = format!(
        "{}(setup(tenting front back)){}",
        FOUR.split_once("(layers").unwrap().0,
        FOUR.split_once("(tenting front back))").unwrap().1
    )
    .replace("In1.Cu", "F.Cu")
    .replace("In2.Cu", "B.Cu");
    fs::write(&path, &abbreviated)?;
    let (s, report) = convert_selection(Some(&path), false, &files)?;
    assert_eq!(s.pcb.board.layers(), [TopCopper, BottomCopper]);
    assert!(report.layers.rows.iter().all(|r| r.key.is_none()));
    fs::write(&path, abbreviated.replace("(layer B.Cu)", "(layer In1.Cu)"))?;
    assert!(convert_project(&path).is_err());
    fs::write(
        &path,
        FOUR.replace(
            "(1 In1.Cu signal)(2 In2.Cu signal)(31 B.Cu signal)",
            "(4 In1.Cu signal)(6 In2.Cu signal)(2 B.Cu signal)",
        ),
    )?;
    let (s, r) = convert_selection(Some(&path), false, &files)?;
    remap_layers(&s, &r, &SWAP)?;
    Ok(())
}

// I1–I3. Exercise identical layer errors with and without a linked schematic.
#[test]
fn no_hidden_scope_land_override_or_invalid_surface_in_identity() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for f in fs::read_dir(source)? {
        let f = f?;
        fs::copy(f.path(), dir.path().join(f.file_name()))?;
    }
    let pro = dir.path().join("Dual.kicad_pro");
    let pcb = pro.with_extension("kicad_pcb");
    let dual = fs::read_to_string(&pcb)?;
    let laminate = FOUR
        .split_once("(setup")
        .unwrap()
        .1
        .split_once("(tenting")
        .unwrap()
        .0;
    let good = dual.replace("(setup(tenting", &format!("(setup{laminate}(tenting"));
    for path in [&pro, &pcb] {
        for (old, new) in [
            (
                "(layers F.Cu In1.Cu)(name Grid)",
                "(layer In2.Cu)(layers F.Cu In1.Cu)(name Grid)",
            ),
            (
                "(layers F.Cu In1.Cu)(name Grid)",
                "(layers In2.Cu)(layers F.Cu In1.Cu)(name Grid)",
            ),
            (
                "(layers F.Cu In1.Cu)(name Grid)",
                "(layers In1.Cu In1.Cu)(name Grid)",
            ),
            (
                "(layers F.Cu B.Cu)(name Barrier)",
                "(layers F.Cu B.Cu)(layer In1.Cu)(name Barrier)",
            ),
            (
                "(layer F.Cu)(width 0.2)",
                "(layers In1.Cu)(layer F.Cu)(width 0.2)",
            ),
            ("(via blind", "(via blind (layer In2.Cu)"),
            ("(via blind", "(via blind (remove_unused_layers yes)"),
            (
                "(via blind",
                "(via blind (remove_unused_layers no)(remove_unused_layers yes)",
            ),
            ("(via blind", "(via blind (zone_layer_connections In1.Cu)"),
            ("(via blind", "(via blind (start_end_only yes)"),
            (
                "(via blind",
                "(via blind (secondary_drill (size 1)(layers F.Cu B.Cu))",
            ),
            (
                "(setup(stackup",
                "(setup(stackup(layer F.Mask(type plane)(thickness 0.015))",
            ),
            (
                "(setup(stackup",
                "(setup(stackup(layer F.Mask(type \"Bottom Solder Mask\"))",
            ),
            (
                "(setup(stackup",
                "(setup(stackup(layer F.Paste(type core)(thickness -10))",
            ),
            (
                "(setup(stackup",
                "(setup(stackup(layer F.Paste(thickness -10))",
            ),
            (
                "(setup(stackup",
                "(setup(stackup(layer F.SilkS(thickness NaN))",
            ),
            (
                "(setup(stackup",
                "(setup(stackup(layer F.SilkS(thickness 0.05)(thickness 0.01))",
            ),
        ] {
            assert!(good.contains(old));
            fs::write(&pcb, good.replacen(old, new, 1))?;
            assert!(
                convert_project(path).is_err(),
                "{} accepted {new}",
                path.display()
            );
        }
        let modern=good.replace("(1 In1.Cu signal)(2 In2.Cu signal)(31 B.Cu signal)", "(4 In1.Cu signal)(6 In2.Cu signal)(2 B.Cu signal)")
            .replace("(via blind","(via blind (remove_unused_layers no)")
            .replace("(setup(stackup",r#"(setup(stackup(layer F.SilkS(type "Top Silk Screen"))(layer F.Paste(type "Top Solder Paste"))(layer F.Mask(type "Top Solder Mask")(thickness 0.015))"#);
        fs::write(&pcb, modern)?;
        convert_project(path)?;
    }
    for extra in [
        "(remove_unused_layers yes)",
        "(keep_end_layers yes)",
        "(start_end_only yes)",
    ] {
        fs::write(
            &pcb,
            FOUR.replacen("(drill 0.7)", &format!("(drill 0.7){extra}"), 1),
        )?;
        assert!(convert_project(&pcb).is_err());
        fs::write(
            &pcb,
            format!(
                "{}(via(at 55 51)(size 0.7)(drill 0.3)(layers F.Cu B.Cu){extra}(net 1)))",
                FOUR.trim_end().strip_suffix(')').unwrap()
            ),
        )?;
        assert!(convert_project(&pcb).is_err());
    }
    Ok(())
}
