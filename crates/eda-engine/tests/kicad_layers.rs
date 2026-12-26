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
        [35, 18, 35, 35].map(eda_model::Microns::whole)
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
            ("(via blind", "(via blind (remove_unused_layers invalid)"),
            (
                "(via blind",
                "(via blind (remove_unused_layers no)(remove_unused_layers yes)",
            ),
            ("(via blind", "(via blind (zone_layer_connections In2.Cu)"),
            ("(via blind", "(via blind (start_end_only yes no)"),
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
        assert_eq!(
            convert_project(&pcb).is_err(),
            extra.contains("start_end_only")
        );
        fs::write(
            &pcb,
            format!(
                "{}(via(at 55 51)(size 0.7)(drill 0.3)(layers F.Cu B.Cu){extra}(net 1)))",
                FOUR.trim_end().strip_suffix(')').unwrap()
            ),
        )?;
        convert_project(&pcb)?;
    }
    Ok(())
}

#[test]
fn copper_lettering_oblique_reference_and_inner_swap_preserve_angle() -> anyhow::Result<()> {
    use eda_engine::{captions::pending, legend};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Text.kicad_pcb");
    let source = FOUR
        .replace(
            "(property Reference D1 (layer F.SilkS))",
            r#"(property Reference D1 (at 0 2 127.500001)(layer F.SilkS))
    (fp_text user "Owner" (at 0 4 22.5)(layer F.Cu))"#,
        )
        .replace(
            "(gr_rect",
            r#"(gr_text "T" (at 55 55 -15.125) (layer In1.Cu))
    (gr_text "Overlay" (at 55 45 45) (layer F.SilkS))
    (gr_rect"#,
        );
    fs::write(&path, source)?;
    let (s, r) = convert_project(&path)?;
    fs::remove_file(path)?;
    let (s, _) = remap_layers(&s, &r, &SWAP)?;
    let native = dir.path().join("offline/Text.cfproj");
    save_all(&native, &s)?;
    let s = load_project(&native)?;
    let find = |text: &str| {
        s.pcb
            .board
            .primitives
            .iter()
            .find(|p| p.lettering() == text)
            .unwrap()
    };
    let p = find("T");
    assert_eq!(p.face, Face::Inner(2));
    assert!(pending(&s.pcb, p));
    let c = p.caption.as_ref().unwrap();
    assert_eq!(c.copper_source.as_ref().unwrap().face, Face::Inner(1));
    assert_eq!(c.rotation_residual, -125_000);
    assert_eq!(p.text_angle(), 344.875);
    let stroke = &legend::marks(p)[0];
    let angle = (stroke.to.y - stroke.from.y)
        .atan2(stroke.to.x - stroke.from.x)
        .to_degrees();
    assert!((angle + 15.125).abs() < 1e-7, "{angle}");
    assert_eq!(find("Overlay").text_angle(), 45.);
    assert_eq!(find("Owner").text_angle(), 22.5);
    let component = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "D1")
        .unwrap();
    assert!(!component.legend.unwrap().visible);
    assert_eq!(find("D1").caption_owner(), Some(component.id));
    assert_eq!(find("D1").text_angle(), 127.500001);
    Ok(())
}

#[test]
fn copper_lettering_layer_expression_regenerates_during_swap() -> anyhow::Result<()> {
    use eda_engine::{captions::pending, legend};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Live.kicad_pcb");
    let source = FOUR.replace(
        "(gr_rect",
        r#"(gr_text "${LAYER}" (at 55 55 -15.125)(layer In1.Cu)(effects(font(size 1 1)(thickness 0.15)))) (gr_rect"#,
    );
    fs::write(&path, &source)?;
    let (state, report) = convert_project(&path)?;
    let (mapped, _) = remap_layers(&state, &report, &SWAP)?;
    let text = |s: &eda_model::ProjectState| {
        s.pcb
            .board
            .primitives
            .iter()
            .find(|p| p.copper_text())
            .unwrap()
            .clone()
    };
    let before = text(&state);
    let after = text(&mapped);
    assert_eq!(before.lettering(), "In1.Cu");
    assert_eq!(after.lettering(), "In2.Cu");
    assert_ne!(legend::marks(&before).len(), legend::marks(&after).len());
    assert_eq!(after.text_angle(), 344.875);
    assert_eq!(before.id, after.id);
    assert!(pending(&mapped.pcb, &after));

    // A separate short dash touches the shoulder of the new 2, but misses
    // the original 1. Changing that contact must still reject the swap.
    let contact = source.replace(
        "(gr_rect",
        r#"(gr_text "-" (at 54.935 54.59)(layer In1.Cu)(effects(font(size 0.1 0.1)(thickness 0.02)))) (gr_rect"#,
    );
    fs::write(&path, contact)?;
    let (state, report) = convert_project(&path)?;
    let Err(error) = remap_layers(&state, &report, &SWAP) else {
        panic!("swap changed copper contact");
    };
    assert!(
        error.to_string().contains("changes copper connectivity"),
        "{error}"
    );
    Ok(())
}

// M12 Q7.1. Bare and explicit controls from the KiCad 10.0.6 film probes.
// Two through pads and the via initially touch front copper only.
fn conditional_board(pad: &str, via: &str, extra: &str) -> String {
    let s = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pcb")
        .split("  (zone")
        .next()
        .unwrap();
    format!("{s}{extra})")
        .replace("blind (at 58", &format!("{via} (at 58"))
        .replace("layers F.Cu In1.Cu", "layers F.Cu B.Cu")
        .replace(
            "smd rect(at -1 0)(size 3 1)(net 1 VCC)(layers F.Cu F.Mask F.Paste)",
            &format!(
                "thru_hole circle(at -1 0)(size 1 1)(drill 0.4)(net 1 VCC)(layers *.Cu *.Mask){pad}"
            ),
        )
}
fn land_bits(s: &eda_model::ProjectState) -> (u64, u64) {
    let copper = eda_engine::geometry::copper(s);
    let get = |id| {
        copper
            .iter()
            .find(|c| c.object_id == id && c.drill.is_some())
            .unwrap()
            .layers
    };
    (
        get(s.pcb.vias[0].id),
        get(s.pcb.pads.iter().find(|p| p.number == "K").unwrap().id),
    )
}
#[test]
fn conditional_ki10_flashes_preserve_mask_drill_and_native_state() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let pcb = dir.path().join("Probe.kicad_pcb");
    for (flag, base) in [
        ("", 15),
        ("(remove_unused_layers no)", 15),
        ("(remove_unused_layers yes)", 1),
        ("(remove_unused_layers yes)(keep_end_layers yes)", 3),
        ("(remove_unused_layers yes)(keep_end_layers no)", 1),
        ("(remove_unused_layers)", 1),
        ("(remove_unused_layers)(keep_end_layers)", 3),
    ] {
        for (zone, bit) in [
            ("", 0),
            ("(zone_layer_connections)", 0),
            ("(zone_layer_connections In2.Cu)", 8),
        ] {
            let settings = format!("{flag}{zone}");
            fs::write(&pcb, conditional_board(&settings, &settings, ""))?;
            let (s, _) = convert_project(&pcb)?;
            assert_eq!(land_bits(&s), (base | bit, base | bit), "{settings}");
            let copper = eda_engine::geometry::copper(&s);
            for layer in [1, 2] {
                let mask = eda_engine::solder_mask::openings(&s, &copper, layer, 0);
                for p in s.pcb.pads.iter().filter(|p| p.number == "K") {
                    assert!(mask.iter().any(|m| m.object_id == p.id));
                    assert!(
                        !eda_engine::solder_mask::paste_openings(&s, &copper, layer, 0)
                            .iter()
                            .any(|m| m.object_id == p.id)
                    );
                }
            }
            assert_eq!(copper.iter().filter(|c| c.drill.is_some()).count(), 3);
            assert_eq!(s.pcb.vias[0].layer_mask, 3);
            let doc = eda_format::model_codec::encode_pcb(&s.pcb)?;
            assert_eq!(eda_format::model_codec::decode_pcb(&doc)?, s.pcb);
        }
    }
    for (flag, bits) in [
        ("(keep_end_layers no)", (15, 1)),
        ("(keep_end_layers yes)", (3, 3)),
        ("(keep_end_layers yes)(remove_unused_layers yes)", (1, 1)),
    ] {
        fs::write(&pcb, conditional_board(flag, flag, ""))?;
        assert_eq!(land_bits(&convert_project(&pcb)?.0), bits);
    }
    Ok(())
}

const INNER_ZONE: &str = "(zone(net 1)(net_name VCC)(layer In1.Cu)(hatch edge 0.5)(connect_pads yes(clearance 0.2))(min_thickness 0.2)(fill yes(thermal_gap 0.4)(thermal_bridge_width 0.4)(island_removal_mode 1))(polygon(pts(xy 45 47)(xy 64 47)(xy 64 55)(xy 45 55)))(filled_polygon(layer In1.Cu)(pts(xy 45 47)(xy 64 47)(xy 64 55)(xy 45 55))))";

#[test]
fn conditional_saved_flashes_and_live_repours_are_distinct() -> anyhow::Result<()> {
    use eda_engine::{Command, Engine, pours};
    let dir = tempfile::tempdir()?;
    let pcb = dir.path().join("Saved.kicad_pcb");
    for (zone, bit) in [
        ("", None),
        ("(zone_layer_connections)", Some(0)),
        ("(zone_layer_connections In1.Cu)", Some(4)),
    ] {
        let flag = format!("(remove_unused_layers yes){zone}");
        fs::write(&pcb, conditional_board(&flag, &flag, INNER_ZONE))?;
        let (s, _) = convert_project(&pcb)?;
        let via = s.pcb.vias[0].id;
        assert_eq!(s.pcb.board.land_policies[&via].source_zones, bit);
        let saved = bit.unwrap_or(0) | 1;
        assert_eq!(land_bits(&s), (saved, saved));
        let mut engine = Engine::new(s);
        let tx = engine
            .execute(
                engine.revision(),
                Command::RepourPolygons { selected: None },
            )?
            .transaction_id
            .unwrap();
        assert_eq!(land_bits(engine.snapshot()), (5, 5));
        assert!(
            pours::fill(engine.snapshot())
                .iter()
                .any(|z| z.bit == 4 && z.contacts.contains(&via))
        );
        engine.execute(engine.revision(), Command::Undo { transaction_id: tx })?;
        assert_eq!(land_bits(engine.snapshot()), (saved, saved));
        engine.execute(engine.revision(), Command::Redo { transaction_id: tx })?;
        assert_eq!(land_bits(engine.snapshot()), (5, 5));
    }
    fs::write(
        &pcb,
        conditional_board(
            "(remove_unused_layers yes)",
            "(start_end_only)(zone_layer_connections In1.Cu)",
            INNER_ZONE,
        ),
    )?;
    let mut s = convert_project(&pcb)?.0;
    s.pcb.tracks[1].layer = Inner(1);
    let via = &s.pcb.vias[0];
    assert_eq!(land_bits(&s).0, 3);
    assert!(
        pours::fill(&s)
            .iter()
            .all(|i| !i.contacts.contains(&via.id) && !i.contains(via.position))
    );
    Ok(())
}

#[test]
fn conditional_blind_and_buried_drills_have_independent_films() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let dir = d.path();
    for f in fs::read_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/kicad_rules"
    ))? {
        let f = f?;
        fs::copy(f.path(), dir.join(f.file_name()))?;
    }
    let file = dir.join("Dual.kicad_pcb");
    let source = fs::read_to_string(&file)?;
    for (i, (flags, span, bits)) in [
        ("(remove_unused_layers yes)", "F.Cu In1.Cu", 1),
        (
            "(remove_unused_layers yes)(zone_layer_connections In1.Cu)",
            "F.Cu In1.Cu",
            5,
        ),
        ("(keep_end_layers)", "F.Cu In2.Cu", 9),
        ("(start_end_only yes)", "In1.Cu In2.Cu", 12),
    ]
    .into_iter()
    .enumerate()
    {
        fs::write(
            &file,
            source
                .replace("(via blind", &format!("(via blind {flags}"))
                .replace(
                    "(layers F.Cu In1.Cu)(net 1)",
                    &format!("(layers {span})(net 1)"),
                ),
        )?;
        for ext in ["kicad_pcb", "kicad_pro"] {
            let (s, _) = convert_project(&file.with_extension(ext))?;
            let id = s.pcb.vias[0].id;
            assert_eq!(
                eda_engine::geometry::copper(&s)
                    .iter()
                    .find(|c| c.object_id == id)
                    .unwrap()
                    .layers,
                bits
            );
            let out = dir.join(format!("out{i}-{ext}"));
            eda_engine::export::generate(&s, eda_engine::Engine::new(s.clone()).revision(), &out)?;
            for (layer, mask) in [("top", 1), ("inner_1", 4), ("inner_2", 8), ("bottom", 2)] {
                let film = fs::read_to_string(out.join(format!("{layer}_copper.gbr")))?;
                assert_eq!(
                    film.contains("X0018000Y0009000D03*"),
                    bits & mask != 0,
                    "{flags} {layer}"
                );
            }
            if i == 0 {
                assert!(out.join("plated-L1-L2.drl").exists());
            }
        }
    }
    Ok(())
}

#[test]
fn conditional_foil_changes_follow_track_and_arc_contacts() -> anyhow::Result<()> {
    use eda_engine::{Command, Engine};
    let d = tempfile::tempdir()?;
    let path = d.path().join("Route.kicad_pcb");
    let flags = "(remove_unused_layers yes)(zone_layer_connections In2.Cu)";
    fs::write(&path, conditional_board(flags, flags, ""))?;
    let (s, r) = convert_project(&path)?;
    assert_eq!(land_bits(&s), (9, 9));
    let (mapped, _) = remap_layers(&s, &r, &SWAP)?;
    assert_eq!(land_bits(&mapped), (5, 5));
    let id = s.pcb.tracks.last().unwrap().id;
    let mut e = Engine::new(s);
    let tx = e
        .execute(
            e.revision(),
            Command::DeleteRoutedCopper {
                object_ids: vec![id],
            },
        )?
        .transaction_id
        .unwrap();
    assert_eq!(land_bits(e.snapshot()).0, 8);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })?;
    assert_eq!(land_bits(e.snapshot()).0, 9);
    e.execute(e.revision(), Command::Redo { transaction_id: tx })?;
    let native = d.path().join("offline/Native.cfproj");
    save_all(&native, e.snapshot())?;
    assert_eq!(land_bits(&load_project(&native)?).0, 8);
    // A real interactive routing step can pick up an absent inner land.
    let via = &e.snapshot().pcb.vias[0];
    let from = via.position;
    let to = eda_model::Point::new(from.x, from.y + 1_000_000);
    let step = eda_engine::commands::interactive::Step {
        net: Some(via.net_id),
        layer: Inner(1),
        origin: (from, Inner(1)),
        width: "0.4".into(),
        vertices: [from, to]
            .into_iter()
            .map(|p| eda_engine::Coordinate {
                x: p.x.to_string(),
                y: p.y.to_string(),
                unit: eda_model::Unit::Native,
            })
            .collect(),
        radius_um: None,
        transition: None,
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
    };
    let routed = e
        .execute(
            e.revision(),
            Command::RouteStep {
                step: Box::new(step),
            },
        )?
        .transaction_id
        .unwrap();
    assert_eq!(land_bits(e.snapshot()).0, 12);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: routed,
        },
    )?;
    assert_eq!(land_bits(e.snapshot()).0, 8);
    for (point, bits) in [("55 49", 1), ("55 46", 0)] {
        fs::write(
            &path,
            conditional_board("", "(remove_unused_layers)", "").replace("58 51", point),
        )?;
        let (s, _) = convert_project(&path)?;
        assert_eq!(land_bits(&s).0, bits);
    }
    Ok(())
}

#[test]
fn conditional_slot_and_forbidden_via_still_obstruct_drilling() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("Slots.kicad_pcb");
    let flag = "(remove_unused_layers)";
    let text = conditional_board(flag, "(start_end_only)", "").replace(
        "circle(at -1 0)(size 1 1)(drill 0.4)",
        "oval(at -1 0)(size 1.6 1)(drill oval 0.8 0.4)",
    );
    fs::write(&path, text)?;
    let (mut s, _) = convert_project(&path)?;
    assert_eq!(land_bits(&s), (3, 1));
    let out = d.path().join("out");
    eda_engine::export::generate(&s, eda_engine::Engine::new(s.clone()).revision(), &out)?;
    assert!(
        fs::read_dir(&out)?
            .flatten()
            .any(|f| f.path().extension().is_some_and(|e| e == "drl")
                && fs::read_to_string(f.path()).unwrap().contains("G85"))
    );
    let via = s.pcb.vias[0].id;
    let track = s.pcb.tracks.last_mut().unwrap();
    track.layer = Inner(1);
    let id = track.id;
    assert_eq!(land_bits(&s).0, 3);
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_DRILL_COPPER"
                && f.object_ids.contains(&via)
                && f.object_ids.contains(&id))
    );
    Ok(())
}

#[test]
fn conditional_contacts_require_barrel_overlap_before_flashing() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("Contact.kicad_pcb");
    let remove = "(remove_unused_layers yes)";
    // KiCad 10.0.6, 0.30 mm bore versus 0.20 mm track or arc.
    // Nominal 0.70 mm copper cannot bootstrap its own flash.
    for (at, bits) in [
        ("58 50.6", 0),
        ("58 50.7", 0),
        ("58 50.75", 0),
        ("58 50.76", 1),
        ("59.2 51", 1),
        ("54.8 49.4", 0),
        ("55 49", 1),
    ] {
        fs::write(
            &path,
            conditional_board(remove, remove, "").replace("58 51", at),
        )?;
        let (s, _) = convert_project(&path)?;
        assert_eq!(land_bits(&s).0, bits, "{at}");
    }
    // A permanent endpoint can establish contact. A zone hint cannot.
    for (a, b, x, bits) in [
        (remove, remove, "58.62", [0, 0]),
        (remove, remove, "58.4", [0, 0]),
        ("(keep_end_layers yes)", remove, "58.4", [15, 15]),
        ("(start_end_only)", remove, "58.4", [3, 15]),
        (
            "(remove_unused_layers yes)(zone_layer_connections In1.Cu)",
            remove,
            "58.4",
            [4, 0],
        ),
        ("", remove, "58.4", [15, 15]),
    ] {
        let other = format!("(via {b} (at {x} 48)(size 0.7)(drill 0.3)(layers F.Cu B.Cu)(net 1))");
        fs::write(
            &path,
            conditional_board(remove, a, &other).replace("58 51", "58 48"),
        )?;
        let (s, _) = convert_project(&path)?;
        let copper = eda_engine::geometry::copper(&s);
        let actual: Vec<_> = s
            .pcb
            .vias
            .iter()
            .map(|v| copper.iter().find(|c| c.object_id == v.id).unwrap().layers)
            .collect();
        assert_eq!(actual, bits, "{a} {b} {x}");
    }
    Ok(())
}

#[test]
fn conditional_no_net_vias_keep_physical_span_and_assignment_identity() -> anyhow::Result<()> {
    use eda_engine::{Command, Engine};
    let d = tempfile::tempdir()?;
    let path = d.path().join("NoNet.kicad_pcb");
    for (i, (kind, span, net, mask, tool)) in [
        ("", "F.Cu B.Cu", "", 15, "plated.drl"),
        ("", "F.Cu B.Cu", "(net 0)", 15, "plated.drl"),
        ("blind", "F.Cu In1.Cu", "(net 0)", 5, "plated-L1-L2.drl"),
        ("blind", "In1.Cu In2.Cu", "", 12, "plated-L2-L3.drl"),
        ("micro", "F.Cu In1.Cu", "(net 0)", 5, "micro-L1-L2.drl"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = conditional_board("", &format!("{kind} (remove_unused_layers yes)"), "")
            .replace("tenting front back", "tenting")
            .replace("58 51", "58 49")
            .replace(
                "(layers F.Cu B.Cu)(net 1)",
                &format!("(layers {span}){net}"),
            );
        fs::write(&path, source)?;
        let (s, report) = convert_project(&path)?;
        let id = s.pcb.via_ids().next().unwrap();
        assert!(s.pcb.vias.is_empty());
        if mask != 15 {
            assert!(remap_layers(&s, &report, &SWAP).is_err());
        }
        let dir = d.path().join(i.to_string());
        let native = dir.join("NoNet.cfproj");
        save_all(&native, &s)?;
        let s = load_project(&native)?;
        let copper = eda_engine::geometry::copper(&s);
        let c = copper.iter().find(|c| c.object_id == id).unwrap();
        assert_eq!((c.layers, c.physical_layers(&s), c.net_id), (0, mask, None));
        for side in [1, 2] {
            assert_eq!(
                eda_engine::solder_mask::openings(&s, &copper, side, 0)
                    .iter()
                    .any(|p| p.object_id == id),
                mask & side != 0
            );
        }
        let out = dir.join("out");
        let mut e = Engine::new(s);
        eda_engine::export::generate(e.snapshot(), e.revision(), &out)?;
        assert!(out.join(tool).exists(), "{tool}");
        let mut p = e
            .snapshot()
            .pcb
            .board
            .primitives
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .clone();
        p.net_id = Some(e.snapshot().pcb.nets[0].id);
        let tx = e
            .execute(
                e.revision(),
                Command::EditPrimitive {
                    object_id: Some(id),
                    item: Some(p),
                },
            )?
            .transaction_id
            .unwrap();
        let board = &e.snapshot().pcb;
        assert_eq!(board.vias[0].id, id);
        assert_eq!(board.board.laser(&board.vias[0]), kind == "micro");
        assert_eq!(board.board.expand(board.vias[0].layer_mask), mask);
        assert!(board.board.land_policies.contains_key(&id));
        e.execute(e.revision(), Command::Undo { transaction_id: tx })?;
        assert_eq!(e.snapshot().pcb.via_ids().next(), Some(id));
        assert!(e.snapshot().pcb.vias.is_empty());
    }
    Ok(())
}

#[test]
fn conditional_unassigned_pickup_obeys_free_flag_and_conflicts() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("Pickup.kicad_pcb");
    for (free, y, conflict, pickup) in [
        ("", "51", false, true),
        ("(free yes)", "51", false, false),
        ("", "50.75", false, false),
        ("", "50.76", false, true),
        ("", "51", true, false),
    ] {
        let mut source = conditional_board("", &format!("{free}(remove_unused_layers yes)"), "")
            .replace("58 51", &format!("58 {y}"))
            .replace("(layers F.Cu B.Cu)(net 1)", "(layers F.Cu B.Cu)(net 0)");
        if conflict {
            source=source.replace("(net 1 VCC) (footprint","(net 1 VCC)(net 2 OTHER) (segment(start 58 50)(end 58 52)(layer In1.Cu)(width 0.2)(net 2)) (footprint");
        }
        fs::write(&path, source)?;
        let (s, report) = convert_project(&path)?;
        let id = s.pcb.via_ids().next().unwrap();
        let copper = eda_engine::geometry::copper(&s);
        let via = copper.iter().find(|c| c.object_id == id).unwrap();
        assert_eq!(via.layers, u64::from(pickup));
        assert_eq!(via.net_id.is_some(), pickup);
        if pickup {
            assert_eq!(via.net_id, Some(s.pcb.tracks[0].net_id));
        }
        if conflict {
            assert!(
                report
                    .notices
                    .iter()
                    .any(|n| n.contains("Multiple nets touch"))
            );
            assert!(
                checks::drc(&s)
                    .iter()
                    .any(|f| f.rule_id == "DRC_DRILL_COPPER" && f.object_ids.contains(&id))
            );
        }
    }
    Ok(())
}
