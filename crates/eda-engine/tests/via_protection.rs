use eda_engine::{
    Command, Engine, checks, export, geometry, kicad_project::convert_project, solder_mask,
};
use eda_format::model_codec::{decode_pcb, encode_pcb};
use eda_model::{ProjectRevision, ProjectState};
use std::fs;

fn source() -> String {
    include_str!("../../../fixtures/kicad_layers/Four.kicad_pcb")
        .replace("20241229","20250228")
        .replace("(tenting front back)","(tenting(front yes))(covering(back yes))(plugging(front yes))(filling yes)(capping yes)(pad_to_mask_clearance 0.05)")
        .replace("(segment (start 50 51)","(via blind(at 55 51)(size 0.8)(drill 0.4)(layers F.Cu In1.Cu)(net 1)(tenting(front none)(back no)))(segment (start 50 51)")
}
fn read(board: &str) -> anyhow::Result<ProjectState> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Test.kicad_pcb");
    fs::write(&path, board)?;
    Ok(convert_project(&path)?.0)
}
#[test]
fn exterior_only_instructions_and_span_drill_match() -> anyhow::Result<()> {
    for (span, expected, explicit) in [
        ("F.Cu In1.Cu", "L1-L2", false),
        ("In2.Cu B.Cu", "L3-L4", false),
        ("In1.Cu In2.Cu", "L2-L3", false),
        ("In1.Cu F.Cu", "L1-L2", true),
    ] {
        let mut board = source().replace("F.Cu In1.Cu", span);
        if explicit {
            board = board.replace("(via blind", "(via blind(covering(back yes))");
        }
        let state = read(&board)?;
        assert_eq!(
            checks::constraints(&state).bottom_mask_expansion,
            Some(19685)
        );
        let via = &state.pcb.vias[0];
        let lands = geometry::lands(&state);
        for face in [1, 2] {
            assert_eq!(
                solder_mask::openings(&state, &lands, face, 19685)
                    .iter()
                    .any(|s| s.object_id == via.id),
                face == 2 && span.contains("B.Cu")
            );
        }
        let root = tempfile::tempdir()?;
        let dest = root.path().join("out");
        export::generate(&state, ProjectRevision::new_session(), &dest)?;
        assert!(dest.join(format!("plated-{expected}.drl")).is_file());
        let csv = fs::read_to_string(dest.join("via-process.csv"))?;
        assert!(csv.contains(&format!(
            "{expected},Mechanical,Span,Filling,Board,On,Required"
        )));
        assert_eq!(
            csv.contains("Bottom,Covering,Board,On,Required"),
            span.contains("B.Cu")
        );
        assert_eq!(
            csv.contains("Top,Plugging,Board,On,Required"),
            span.contains("F.Cu")
        );
        assert_eq!(
            csv.contains("Review required - no exterior contact"),
            explicit
        );
        assert_eq!(csv.contains("Inactive - no exterior contact"), !explicit);
        let mut engine = Engine::new(state.clone());
        assert!(
            engine
                .execute(
                    engine.revision(),
                    Command::SetViaTenting {
                        via_ids: vec![via.id],
                        top: Some(false),
                        bottom: Some(false)
                    }
                )
                .is_err()
        );
        assert_eq!(engine.snapshot().pcb, state.pcb);
    }
    Ok(())
}

#[test]
fn schedule_follows_the_selected_container() -> anyhow::Result<()> {
    use eda_model::outputs::Generator::*;
    use export::protection::planned_schedule;
    let state = read(&source())?;
    for links in [
        &[Drill][..],
        &[Gerber],
        &[Fabrication],
        &[Gerber, Drill, Fabrication],
    ] {
        assert_eq!(planned_schedule(&state, links), Some("via-process.csv"));
    }
    for links in [
        &[][..],
        &[PcbPrints, SchematicPrints],
        &[Bom, CopyFiles, Drc],
    ] {
        assert_eq!(planned_schedule(&state, links), None);
    }
    let plain = read(include_str!(
        "../../../fixtures/kicad_layers/Four.kicad_pcb"
    ))?;
    assert_eq!(planned_schedule(&plain, &[Gerber, Drill]), None);
    Ok(())
}

#[test]
fn version_defaults_split_legacy_fields_and_downgrade_guard() -> anyhow::Result<()> {
    let src = source()
        .replace("(tenting(front yes))", "(tenting front)(tenting back)")
        .replace("(tenting(front none)(back no))", "");
    let state = read(&src.replace("20250228", "20250227"))?;
    assert_eq!(state.pcb.vias[0].tented, [false, true]);
    assert_eq!(
        state.pcb.vias[0].protection.process.covering,
        [Some(false); 2]
    );
    assert_eq!(state.pcb.vias[0].protection.process.filling, Some(false));
    let state = read(&src.replace("(tenting front)(tenting back)", ""))?;
    assert_eq!(state.pcb.vias[0].tented, [true; 2]);
    assert_eq!(state.pcb.vias[0].protection.process, Default::default());
    for (name, key) in [("Board/Data", 22), ("Vias/Data", 17)] {
        let mut doc = encode_pcb(&state.pcb)?;
        let field = doc.streams.get_mut(name).unwrap()[0]
            .fields
            .iter_mut()
            .find(|f| f.id == key)
            .unwrap();
        assert!(field.required);
        field.required = false;
        assert!(decode_pcb(&doc).is_err());
    }
    Ok(())
}
#[test]
fn reject_conflicting_process_grammar() {
    for field in [
        "(tenting(front yes))",
        "(plugging front)",
        "(covering(left no))",
        "(capping on)",
        "(filling yes no)",
        "(filling no)(filling yes)",
        "(free maybe)",
        "(covering(back yes)(back no))",
    ] {
        assert!(
            read(&source().replace("(via blind", &format!("(via blind{field}"))).is_err(),
            "{field}"
        );
    }
    for field in [
        "(tenting front none)",
        "(tenting(front no yes))",
        "(tenting front)(tenting front)",
        "(padstack(layer F.Mask(tenting front)))",
        "(padstack(layer F.Cu(tenting front)(size 1 2)))",
    ] {
        assert!(
            read(&source().replace(
                "(pad A thru_hole circle",
                &format!("(pad A thru_hole circle{field}")
            ))
            .is_err(),
            "{field}"
        );
    }
}

#[test]
fn nested_pad_intent_stays_local_and_mask_follows_flip_and_undo() -> anyhow::Result<()> {
    use eda_engine::kicad_project::convert_selection;
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Protection.kicad_mod");
    let pad = "(pad A thru_hole circle(at 1 0 90)(size 1.4 1.4)(drill 0.7)(layers *.Cu B.Mask)(padstack(mode custom)(layer B.Cu(tenting(front yes)(back no)))))";
    fs::write(&file, format!("(footprint Protection(layer F.Cu){pad})"))?;
    let (lib, _) = convert_selection(None, false, &[file])?;
    let saved = eda_format::model_codec::encode_footprints(&lib.footprints)?;
    let decoded = eda_format::model_codec::decode_footprints(&saved)?;
    let land = &decoded.footprints[0].pads[0];
    assert_eq!(land.mask_side, Some(true));
    assert_eq!(land.source_tenting, Some([Some(true), Some(false)]));
    let src=source().replacen("(pad A thru_hole circle(at 1 0 90)(size 1.4 1.4)(drill 0.7)(net 2 RET)(layers \"*.Cu\" \"*.Mask\"))",&pad.replace("(layers","(net 2 RET)(layers"),1);
    let mut state = read(&src)?;
    let pad = state
        .pcb
        .pads
        .iter()
        .find(|p| p.source_tenting.is_some())
        .unwrap()
        .clone();
    let visible = |s: &ProjectState| {
        [1, 2].map(|bit| {
            solder_mask::openings(s, &geometry::lands(s), bit, 0)
                .iter()
                .any(|c| c.object_id == pad.id)
        })
    };
    assert_eq!(visible(&state), [false, true]);
    state
        .pcb
        .components
        .iter_mut()
        .find(|c| c.id == pad.component_id)
        .unwrap()
        .bottom = true;
    assert_eq!(visible(&state), [true, false]);
    let mut engine = Engine::new(state);
    let change = engine.execute(
        engine.revision(),
        Command::SetPadFaces {
            pad_id: pad.id,
            faces: eda_model::pcb::PadFaces {
                solder: [None; 2],
                tented: [false, true],
                no_paste: false,
            },
            paste_expansion: None,
        },
    )?;
    assert_eq!(visible(engine.snapshot()), [false, false]);
    engine.execute(
        engine.revision(),
        Command::Undo {
            transaction_id: change.transaction_id.unwrap(),
        },
    )?;
    assert_eq!(visible(engine.snapshot()), [true, false]);
    assert!(engine.snapshot().pcb.pads.contains(&pad));
    Ok(())
}

#[test]
fn explicit_zero_mask_margin_changes_at_kicad_version_boundary() -> anyhow::Result<()> {
    for version in [20240201, 20240202, 20250513] {
        let legacy = version <= 20240201;
        let text = source().replace("20250228", &version.to_string());
        for (fp, pad, expected) in [
            ("", "0", if legacy { None } else { Some(0) }),
            ("0", "", if legacy { None } else { Some(0) }),
            ("0.03", "0", Some(if legacy { 11811 } else { 0 })),
        ] {
            let margin = |v: &str| {
                if v.is_empty() {
                    String::new()
                } else {
                    format!("(solder_mask_margin {v})")
                }
            };
            let board = text
                .replace("(path ", &format!("{}(path ", margin(fp)))
                .replace(
                    "(pad A thru_hole circle",
                    &format!("(pad A thru_hole circle{}", margin(pad)),
                );
            let state = read(&board)?;
            let pcb = decode_pcb(&encode_pcb(&state.pcb)?)?;
            let a = pcb.pads.iter().find(|p| p.number == "A").unwrap();
            assert_eq!(a.mask_expansion, expected, "{version} {fp} {pad}");
            for bit in [1, 2] {
                let lands = geometry::lands(&state);
                let mask = solder_mask::openings(&state, &lands, bit, 19685);
                let opening = mask.iter().find(|o| o.object_id == a.id).unwrap();
                let land = lands.iter().find(|o| o.object_id == a.id).unwrap();
                let (geometry::Shape::Circle(_, r), geometry::Shape::Circle(_, base)) =
                    (opening.shape, land.shape)
                else {
                    panic!()
                };
                assert_eq!(r - base, expected.unwrap_or(19685) as f64);
            }
        }
    }
    Ok(())
}
