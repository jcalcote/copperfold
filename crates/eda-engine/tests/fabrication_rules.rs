use eda_engine::checks;
use eda_model::{Finding, Id, ProjectState, project::Constraint};
use std::path::Path;
fn board() -> ProjectState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    eda_format::project_io::load_project(&path).unwrap()
}
fn check_rule(s: &mut ProjectState, rule: &str, value: &str) -> Vec<Finding> {
    s.pcb.applied_constraints.retain(|c| c.rule_id != rule);
    s.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        rule_id: rule.into(),
        scope_id: s.manifest.id,
        scope_kind: "project".into(),
        value: value.into(),
        unit: "mm".into(),
    });
    checks::drc(s)
        .into_iter()
        .filter(|f| f.rule_id == rule)
        .collect()
}
#[test]
fn annular_ring_equality_passes_and_smaller_rings_identify_the_vias() {
    let mut s = board();
    assert!(check_rule(&mut s, "DRC_ANNULAR_RING", "0.15").is_empty());
    let issues = check_rule(&mut s, "DRC_ANNULAR_RING", "0.16");
    assert_eq!(issues.len(), 8);
    for f in issues {
        assert!(
            s.pcb
                .vias
                .iter()
                .any(|v| f.object_ids == [v.id] && f.position == Some(v.position))
        );
    }
}

#[test]
fn drill_range_includes_nonplated_holes_and_accepts_the_limits() {
    let mut s = board();
    let hole = eda_model::pcb::MountingHole {
        mask_open: [false; 2],
        id: Id::new_v4(),
        position: eda_model::Point::new(1000000, 1000000),
        diameter: eda_model::units::parse_length("3.2", eda_model::Unit::Millimeter).unwrap(),
    };
    let id = hole.id;
    s.pcb.board.mounting_holes.push(hole);
    assert!(check_rule(&mut s, "DRC_MIN_HOLE_SIZE", "0.30").is_empty());
    assert!(check_rule(&mut s, "DRC_MAX_HOLE_SIZE", "3.2").is_empty());
    let f = check_rule(&mut s, "DRC_MAX_HOLE_SIZE", "1.0");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].object_ids, [id]);
    assert_eq!(check_rule(&mut s, "DRC_MIN_HOLE_SIZE", "0.31").len(), 8);
}

#[test]
fn mask_sliver_uses_each_sides_actual_openings() {
    let mut s = board();
    let a = check_rule(&mut s, "DRC_MASK_SLIVER", "0.10");
    assert!(a.iter().any(|f| f.explanation.starts_with("bottom")));
    check_rule(&mut s, "MASK_EXPANSION_BOTTOM", "-2");
    let b = check_rule(&mut s, "DRC_MASK_SLIVER", "0.10");
    assert!(!b.is_empty() && b.iter().all(|f| f.explanation.starts_with("top")));
    assert_eq!(
        b.len(),
        a.iter()
            .filter(|f| f.explanation.starts_with("top"))
            .count()
    );
}

#[test]
fn silk_checks_use_plotted_strokes_and_separate_board_faces() {
    let mut s = board();
    let issues = check_rule(&mut s, "DRC_SILK_TEXT_WIDTH", "0.13");
    assert_eq!(issues.len(), s.pcb.components.len());
    assert!(check_rule(&mut s, "DRC_SILK_TEXT_WIDTH", "0.12").is_empty());
    let p = s.pcb.components[0].position;
    s.pcb.components[1].position = p;
    let mut owners = vec![s.pcb.components[0].id, s.pcb.components[1].id];
    owners.sort_unstable();
    assert!(
        check_rule(&mut s, "DRC_SILK_CLEARANCE", "0.1")
            .iter()
            .any(|f| f.object_ids == owners && f.measured == Some(0))
    );
    s.pcb.components[1].bottom = true;
    assert!(
        !check_rule(&mut s, "DRC_SILK_CLEARANCE", "0.1")
            .iter()
            .any(|f| f.object_ids == owners)
    );
    let issues = check_rule(&mut s, "DRC_SILK_MASK", "2.0");
    assert!(issues.iter().any(|f| f.explanation.starts_with("bottom")
        && f.position.is_some()
        && f.object_ids.len() == 2));
    check_rule(&mut s, "MASK_EXPANSION_BOTTOM", "-3");
    assert!(
        check_rule(&mut s, "DRC_SILK_MASK", "2.0")
            .iter()
            .all(|f| f.explanation.starts_with("top"))
    );
}

#[test]
fn manual_legend_round_trips_and_follows_component_without_changing_connectivity() {
    use eda_engine::{Command, Engine, legend};
    use eda_model::pcb::DesignatorStyle;
    let mut state = board();
    let id = state.pcb.components[0].id;
    let style = DesignatorStyle {
        offset: eda_model::Point::new(123456, 456789),
        rotation: 90.into(),
        height: 600000,
        stroke: 60000,
        visible: true,
    };
    let mut engine = Engine::new(state.clone());
    engine
        .execute(
            engine.revision(),
            Command::SetDesignatorStyle {
                component_id: id,
                style: Some(style),
            },
        )
        .unwrap();
    let edited = &engine.snapshot().pcb;
    assert_eq!(edited.tracks, state.pcb.tracks);
    assert_eq!(edited.pads, state.pcb.pads);
    assert_eq!(
        eda_format::model_codec::decode_pcb(&eda_format::model_codec::encode_pcb(edited).unwrap())
            .unwrap(),
        *edited
    );
    state.pcb = edited.clone();
    let part = &mut state.pcb.components[0];
    part.rotation = 0.into();
    let top = legend::designator(part);
    part.bottom = true;
    part.rotation = 90.into();
    for (a, b) in top.iter().zip(legend::designator(part)) {
        let x = a.from.x - part.position.x as f64;
        let y = a.from.y - part.position.y as f64;
        assert!(
            (b.from.x - part.position.x as f64 + y).abs() < 0.001
                && (b.from.y - part.position.y as f64 + x).abs() < 0.001
        );
    }
    part.legend.as_mut().unwrap().visible = false;
    assert!(legend::designator(part).is_empty());
    assert!(
        !check_rule(&mut state, "DRC_SILK_TEXT_WIDTH", "1")
            .iter()
            .any(|f| f.object_ids == [id])
    );
}

#[test]
fn tenting_preserves_copper_and_checks_every_selected_via_before_editing() {
    use eda_engine::{Command, Engine, geometry::copper, solder_mask::openings};
    let state = board();
    let mut engine = Engine::new(state.clone());
    let via = &state.pcb.vias[0];
    let tent = |ids| Command::SetViaTenting {
        via_ids: ids,
        top: Some(true),
        bottom: None,
    };
    assert!(
        engine
            .execute(engine.revision(), tent(vec![via.id, Id::new_v4()]))
            .is_err()
    );
    assert_eq!(engine.snapshot().pcb, state.pcb);
    engine
        .execute(engine.revision(), tent(vec![via.id]))
        .unwrap();
    let changed = engine.snapshot();
    let shapes = copper(changed);
    assert!(
        shapes
            .iter()
            .any(|s| s.object_id == via.id && s.layers == 3 && s.drill.is_some())
    );
    assert!(
        !openings(changed, &shapes, 1, 0)
            .iter()
            .any(|s| s.object_id == via.id)
    );
    assert!(
        openings(changed, &shapes, 2, 0)
            .iter()
            .any(|s| s.object_id == via.id)
    );
    let encoded = eda_format::model_codec::encode_pcb(&changed.pcb).unwrap();
    assert_eq!(
        eda_format::model_codec::decode_pcb(&encoded).unwrap(),
        changed.pcb
    );
}

#[test]
fn a_pad_can_inherit_or_override_each_process_independently() {
    use eda_engine::{
        Command, Engine,
        geometry::copper,
        solder_mask::{openings, paste_openings},
    };
    let state = board();
    let mut e = Engine::new(state.clone());
    let lands = copper(&state);
    let id = paste_openings(&state, &lands, 1, 0)[0].object_id;
    for (value, visible) in [(Some(-10000000), false), (None, true)] {
        e.execute(
            e.revision(),
            Command::SetPadExpansions {
                pad_id: id,
                mask_expansion: Some(5000),
                paste_expansion: value,
            },
        )
        .unwrap();
        assert_eq!(
            paste_openings(e.snapshot(), &lands, 1, 0)
                .iter()
                .any(|s| s.object_id == id),
            visible
        );
        assert!(
            openings(e.snapshot(), &lands, 1, -10000000)
                .iter()
                .any(|s| s.object_id == id)
        );
    }
    let hole = state
        .pcb
        .pads
        .iter()
        .find(|p| {
            lands
                .iter()
                .any(|s| s.object_id == p.id && s.drill.is_some())
        })
        .unwrap();
    assert!(
        e.execute(
            e.revision(),
            Command::SetPadExpansions {
                pad_id: hole.id,
                mask_expansion: None,
                paste_expansion: Some(0)
            }
        )
        .is_err()
    );
}

#[test]
fn editable_legacy_designator_preserves_every_stroke_on_both_faces() {
    use eda_engine::legend;
    let mut part = board().pcb.components.remove(0);
    for bottom in [false, true] {
        for rotation in [0, 90, 180, 270] {
            part.bottom = bottom;
            part.rotation = rotation.into();
            part.legend = None;
            let original = legend::designator(&part);
            part.legend = Some(legend::editable_style(&part));
            let editable = legend::designator(&part);
            assert_eq!(original.len(), editable.len());
            for (old, new) in original.iter().zip(editable) {
                for (a, b) in [(old.from, new.from), (old.to, new.to)] {
                    assert!((a.x - b.x).abs() < 3.0 && (a.y - b.y).abs() < 3.0);
                }
            }
        }
    }
}

#[test]
fn drill_only_output_job_reopens_with_no_artwork_and_invalid_layers_fail() {
    use eda_engine::{Engine, export};
    use eda_format::manifest::{parse_output_job, write_output_job};
    let mut state = board();
    state.output_job.gerber_layers.clear();
    state.output_job.drill_enabled = true;
    state.output_job.drc_enabled = false;
    state.output_job.extensions.clear();
    let text = write_output_job(&state.output_job).unwrap();
    state.output_job = parse_output_job(&text).unwrap();
    assert!(state.output_job.gerber_layers.is_empty());
    let temp = tempfile::tempdir().unwrap();
    let revision = Engine::new(state.clone()).revision();
    let result = export::generate(&state, revision, &temp.path().join("drill")).unwrap();
    let names: Vec<_> = result.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["drill-report.csv", "plated.drl"]);
    for bad in ["unknown", "top_mask,top_mask", "top_mask,"] {
        let corrupted = text.replace("layers = \"\"", &format!("layers = \"{bad}\""));
        assert_ne!(corrupted, text);
        assert!(parse_output_job(&corrupted).is_err());
        state.output_job.gerber_layers = bad.split(',').map(str::to_owned).collect();
        assert!(write_output_job(&state.output_job).is_err());
        assert!(matches!(
            export::generate(&state, revision, &temp.path().join("bad")),
            Err(export::ExportError::InvalidLayers)
        ));
        assert!(!temp.path().join("bad").exists());
    }
}

#[test]
fn batch_reference_stroke_rejects_partial_edits_and_undo_restores_mixed_styles() {
    use eda_engine::{Command, Engine};
    use eda_model::pcb::DesignatorStyle;
    let mut state = board();
    state.pcb.components[1].legend = Some(DesignatorStyle {
        height: 900_000,
        offset: eda_model::Point::new(-200_000, 300_000),
        rotation: 270.into(),
        visible: false,
        ..Default::default()
    });
    let original = state.pcb.components.clone();
    let ids = vec![original[0].id, original[1].id];
    let mut engine = Engine::new(state);
    let stroke = |component_ids| Command::SetDesignatorStroke {
        component_ids,
        width: "0.20".into(),
        unit: eda_model::Unit::Millimeter,
    };
    let rev = engine.revision();
    assert!(
        engine
            .execute(rev, stroke(vec![ids[0], Id::new_v4()]))
            .is_err()
    );
    assert_eq!(engine.revision(), rev);
    assert_eq!(engine.snapshot().pcb.components, original);
    let result = engine.execute(rev, stroke(ids)).unwrap();
    let edited = &engine.snapshot().pcb.components;
    let mut manual = original[1].legend.unwrap();
    manual.stroke = edited[0].legend.unwrap().stroke;
    assert_eq!(edited[1].legend, Some(manual));
    assert_eq!(edited[2..], original[2..]);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.components, original);
}

#[test]
fn maximum_track_width_reports_wide_copper_and_preferred_width_is_advisory() {
    let mut s = board();
    assert!(
        !checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_TRACK_WIDTH_MAX")
    );
    let max = "0.30";
    let limit = eda_model::units::parse_length(max, eda_model::Unit::Millimeter).unwrap();
    let mut wide = s
        .pcb
        .tracks
        .iter()
        .filter(|t| t.width > limit)
        .map(|t| t.id)
        .collect::<Vec<_>>();
    assert!(!wide.is_empty());
    let mut findings = check_rule(&mut s, "DRC_TRACK_WIDTH_MAX", max)
        .into_iter()
        .map(|f| {
            assert_eq!(f.required, Some(limit));
            f.object_ids[0]
        })
        .collect::<Vec<_>>();
    wide.sort_unstable();
    findings.sort_unstable();
    assert_eq!(findings, wide);
    for t in &mut s.pcb.tracks {
        t.width = t.width.min(limit);
    }
    assert!(
        !checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_TRACK_WIDTH_MAX")
    );
    assert!(check_rule(&mut s, "TRACK_WIDTH_PREFERRED", "0.27").is_empty());
    assert_eq!(
        checks::constraints(&s).preferred_track_width,
        eda_model::units::parse_length("0.27", eda_model::Unit::Millimeter).ok()
    );
}

#[test]
fn zero_spacing_does_not_permit_a_short() {
    let mut s = board();
    let mut via = s.pcb.vias[0].clone();
    via.id = Id::new_v4();
    via.net_id = s.pcb.nets.iter().find(|n| n.id != via.net_id).unwrap().id;
    let id = via.id;
    s.pcb.vias.push(via);
    assert!(
        check_rule(&mut s, "DRC_CLEARANCE", "0")
            .iter()
            .any(|f| f.object_ids.contains(&id))
    );
}
#[test]
fn connected_no_connect_and_mixed_drivers_are_reported() {
    use eda_model::ElectricalType::*;
    let mut s = board();
    let net = eda_engine::connectivity::compile(&s)
        .into_iter()
        .find(|n| n.pins.len() > 1 && n.pins[0].symbol_pin_id != n.pins[1].symbol_pin_id)
        .unwrap();
    let set = |s: &mut ProjectState, i: usize, t| {
        s.symbols
            .symbols
            .iter_mut()
            .flat_map(|x| &mut x.pins)
            .find(|p| p.id == net.pins[i].symbol_pin_id)
            .unwrap()
            .electrical_type = t
    };
    set(&mut s, 0, NoConnect);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_NO_CONNECT_WIRED")
    );
    set(&mut s, 0, Output);
    set(&mut s, 1, PowerOutput);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_OUTPUT_CONFLICT")
    );
}

#[test]
fn filled_artwork_checks_separation_containment_faces_and_repair() {
    use eda_model::{
        Point, Unit,
        pcb::{BoardGraphic, GraphicMaterial::*},
    };
    let mut s = eda_engine::fixture::empty_project("Surface");
    let gap = eda_model::units::parse_length("0.1", Unit::Millimeter).unwrap();
    let square = |material, x, y, size| {
        let [a, b, c, d] = [
            Point::new(x, y),
            Point::new(x + size, y),
            Point::new(x + size, y + size),
            Point::new(x, y + size),
        ];
        BoardGraphic {
            locked: false,
            id: Id::new_v4(),
            material,
            bottom: false,
            triangles: vec![[a, b, c], [c, d, a]],
        }
    };
    let a = square(SolderMask, 10 * gap, 10 * gap, 5 * gap);
    let b = square(SolderMask, 16 * gap, 10 * gap, 5 * gap);
    let ids = [a.id, b.id];
    s.pcb.board.graphics = vec![a, b];
    assert!(check_rule(&mut s, "DRC_MASK_SLIVER", "0.1").is_empty());
    for (material, rule) in [
        (Overlay, "DRC_SILK_CLEARANCE"),
        (SolderMask, "DRC_MASK_SLIVER"),
    ] {
        for g in &mut s.pcb.board.graphics {
            g.material = material;
        }
        assert!(check_rule(&mut s, rule, "0.099").is_empty());
        assert!(check_rule(&mut s, rule, "0.100").is_empty());
        let hits = check_rule(&mut s, rule, "0.101");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].measured, Some(gap));
    }
    let f = check_rule(&mut s, "DRC_MASK_SLIVER", "0.101");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].measured, Some(gap));
    assert!(f[0].position.is_some() && ids.iter().all(|id| f[0].object_ids.contains(id)));
    s.pcb.board.graphics[1].bottom = true;
    assert!(checks::drc(&s).is_empty());
    s.pcb
        .board
        .graphics
        .push(square(Overlay, 11 * gap, 11 * gap, gap));
    let f = check_rule(&mut s, "DRC_SILK_MASK", "0.1");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].measured, Some(0));
    assert!(check_rule(&mut s, "DRC_SILK_MASK", "0").is_empty());
    assert_eq!(check_rule(&mut s, "DRC_SILK_MASK", "0.001").len(), 1);
    s.pcb
        .applied_constraints
        .retain(|c| c.rule_id != "DRC_SILK_CLEARANCE");
    s.pcb.board.graphics[0].material = Overlay;
    assert!(checks::drc(&s).is_empty());
    assert_eq!(check_rule(&mut s, "DRC_SILK_CLEARANCE", "0.1").len(), 1);
    s.pcb.board.graphics.pop();
    assert!(checks::drc(&s).is_empty());
}

#[test]
fn clear_center_of_a_mask_frame_remains_clear() {
    use eda_model::{
        Point,
        pcb::{BoardGraphic, GraphicMaterial::*},
    };
    let mut s = eda_engine::fixture::empty_project("Frame");
    let p = |x: i64, y: i64| Point::new(x * 100_000, y * 100_000);
    let mut frame = BoardGraphic {
        locked: false,
        id: Id::new_v4(),
        material: SolderMask,
        bottom: false,
        triangles: vec![],
    };
    for (x, y, w, h) in [(1, 1, 10, 1), (1, 10, 10, 1), (1, 2, 1, 8), (10, 2, 1, 8)] {
        frame.triangles.extend([
            [p(x, y), p(x + w, y), p(x + w, y + h)],
            [p(x, y), p(x + w, y + h), p(x, y + h)],
        ]);
    }
    s.pcb.board.graphics.push(frame);
    s.pcb.board.legend.push(eda_model::schematic::LegendLine {
        id: Id::new_v4(),
        bottom: false,
        width: 10_000,
        vertices: vec![p(4, 5), p(8, 5)],
    });
    assert!(check_rule(&mut s, "DRC_SILK_MASK", "0.1").is_empty());
    // The centerline stays in the frame opening. A wide stroke touches
    // both walls, so this owner pair still gets just one closest witness.
    s.pcb.board.legend[0].width = 400_000;
    let hits = checks::drc(&s);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].measured, Some(0));
    assert_eq!(
        hits[0].object_ids,
        [s.pcb.board.legend[0].id, s.pcb.board.graphics[0].id]
    );
    s.pcb.board.legend[0].width = 10_000;
    s.pcb.board.legend[0].vertices[0] = p(1, 5);
    assert_eq!(checks::drc(&s).len(), 1);
}

#[test]
fn hole_spacing_threshold_and_repair() {
    use eda_model::{Point, Unit, pcb::MountingHole};
    let mut s = eda_engine::fixture::empty_project("Hole pair");
    let gap = eda_model::units::parse_length("0.25", Unit::Millimeter).unwrap();
    let hole = |x| MountingHole {
        id: Id::new_v4(),
        position: Point::new(x, 10 * gap),
        diameter: 2 * gap,
        mask_open: [false; 2],
    };
    s.pcb.board.mounting_holes = vec![hole(10 * gap), hole(13 * gap)];
    assert!(check_rule(&mut s, "DRC_HOLE_CLEARANCE", "0.25").is_empty());
    s.pcb.board.mounting_holes[1].position.x -= 1;
    let issues = check_rule(&mut s, "DRC_HOLE_CLEARANCE", "0.25");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].measured, Some(gap - 1));
    assert_eq!(issues[0].required, Some(gap));
    assert!(issues[0].position.is_some());
    s.pcb.board.mounting_holes[1].position.x += 1;
    assert!(check_rule(&mut s, "DRC_HOLE_CLEARANCE", "0.25").is_empty());
}

#[test]
fn mask_and_paste_process_faults_recover_without_changing_copper() {
    let mut s = board();
    let shapes = eda_engine::geometry::copper(&s);
    let id = eda_engine::solder_mask::paste_openings(&s, &shapes, 1, 0)[0].object_id;
    let index = s.pcb.pads.iter().position(|p| p.id == id).unwrap();
    let original = s.pcb.pads[index].clone();
    let count = |s: &ProjectState, key: &str| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == key && f.object_ids.contains(&id))
            .count()
    };
    s.pcb.pads[index].mask_expansion = Some(-4000000);
    s.pcb.pads[index].paste_expansion = Some(-4000000);
    assert_eq!(count(&s, "DRC_PROCESS_OPENING"), 0);
    s.pcb.board.routing.planning.check_apertures = true;
    assert_eq!(count(&s, "DRC_PROCESS_OPENING"), 2);
    s.pcb.pads[index].paste_expansion = Some(4000000);
    assert!(count(&s, "DRC_PASTE_BRIDGE") > 0);
    s.pcb.pads[index].faces = Some(eda_model::pcb::PadFaces {
        solder: [Some(-4_000_000), None],
        tented: [false; 2],
        no_paste: true,
    });
    assert_eq!(count(&s, "DRC_PASTE_BRIDGE"), 0);
    assert_eq!(count(&s, "DRC_PROCESS_OPENING"), 1);
    s.pcb.pads[index].faces.as_mut().unwrap().tented[0] = true;
    assert_eq!(count(&s, "DRC_PROCESS_OPENING"), 0);
    s.pcb.pads[index] = original;
    assert_eq!(count(&s, "DRC_PROCESS_OPENING"), 0);
    assert_eq!(count(&s, "DRC_PASTE_BRIDGE"), 0);
}

#[test]
fn resize_rejects_new_and_worse_violations_but_accepts_partial_repairs() {
    use eda_engine::{Command, Engine};
    use eda_model::Unit;
    let mut s = board();
    check_rule(&mut s, "DRC_ANNULAR_RING", "0.10");
    let id = s.pcb.vias[0].id;
    let resize = |d: &str, h: &str| Command::SetViaDimensions {
        via_id: id,
        diameter: d.into(),
        drill: h.into(),
        unit: Unit::Millimeter,
    };
    let mut e = Engine::new(s.clone());
    for cmd in [
        resize("0.60", "0.50"),
        resize("6", "0.35"),
        Command::SetViaDrills {
            via_ids: vec![id, s.pcb.vias[1].id],
            drill: "0.50".into(),
            unit: Unit::Millimeter,
        },
    ] {
        assert!(e.execute(e.revision(), cmd).is_err());
        assert_eq!(e.snapshot().pcb, s.pcb);
    }
    s.pcb.vias[0].drill = 190000;
    let mut e = Engine::new(s);
    e.execute(e.revision(), resize("0.60", "0.45")).unwrap();
    assert!(e.execute(e.revision(), resize("0.60", "0.48")).is_err());
    e.execute(e.revision(), resize("0.60", "0.30")).unwrap();
    assert!(checks::drc(e.snapshot()).is_empty());
}

#[test]
fn resize_cannot_mask_drill_failure_behind_existing_diameter_limit() {
    use eda_engine::{Command, Engine};
    let mut s = board();
    check_rule(&mut s, "VIA_DIAMETER_MIN", "0.70");
    check_rule(&mut s, "VIA_DRILL_MAX", "0.35");
    let via_id = s.pcb.vias[0].id;
    let mut e = Engine::new(s);
    let resize = |drill: &str| Command::SetViaDimensions {
        via_id,
        diameter: "0.65".into(),
        drill: drill.into(),
        unit: eda_model::Unit::Millimeter,
    };
    assert!(e.execute(e.revision(), resize("0.40")).is_err());
    e.execute(e.revision(), resize("0.33")).unwrap();
}

#[test]
fn mounting_hole_sliver_follows_only_the_open_face_and_its_expansion() {
    let mut s = board();
    let via = &s.pcb.vias[0];
    let id = Id::new_v4();
    let via_id = via.id;
    let mut position = via.position;
    // Leave 0.127 mm between the nominal edges.
    position.x += via.diameter / 2 + 150_000;
    s.pcb
        .board
        .mounting_holes
        .push(eda_model::pcb::MountingHole {
            id,
            position,
            diameter: 200_000,
            mask_open: [false, true],
        });
    let pair = |s: &mut ProjectState| {
        check_rule(s, "DRC_MASK_SLIVER", "0.1")
            .into_iter()
            .filter(|f| f.object_ids.contains(&id) && f.object_ids.contains(&via_id))
            .collect::<Vec<_>>()
    };
    check_rule(&mut s, "MASK_EXPANSION_TOP", "0.025");
    check_rule(&mut s, "MASK_EXPANSION_BOTTOM", "0");
    assert!(pair(&mut s).is_empty());
    s.pcb.board.mounting_holes.last_mut().unwrap().mask_open = [true, false];
    let hits = pair(&mut s);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].explanation.starts_with("top"));
    s.pcb.vias[0].tented[0] = true;
    assert!(pair(&mut s).is_empty());
}

#[test]
fn process_openings_follow_free_pad_and_via_faces() {
    use eda_model::primitive::{Face, Kind, Primitive};
    let mut s = board();
    let id = Id::new_v4();
    s.pcb.board.primitives.push(Primitive {
        id,
        kind: Kind::Pad,
        face: Face::Top,
        rectangular: true,
        points: vec![eda_model::Point::new(2000000, 2000000)],
        width: 200000,
        height: 200000,
        mask_expansion: Some(-100000),
        paste_expansion: Some(-100000),
        ..Default::default()
    });
    let check = |s: &ProjectState, id: Id, expected: &[&str]| {
        assert!(s.pcb.board.primitives.last().unwrap().valid());
        let hits: Vec<_> = checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_PROCESS_OPENING" && f.object_ids == [id])
            .collect();
        assert_eq!(hits.len(), expected.len(), "{hits:?}");
        for prefix in expected {
            assert!(hits.iter().any(|f| f.explanation.starts_with(prefix)));
        }
    };
    check(&s, id, &[]);
    s.pcb.board.routing.planning.check_apertures = true;
    check(&s, id, &["top solder mask", "top paste"]);
    s.pcb.board.primitives.last_mut().unwrap().face = Face::Bottom;
    check(&s, id, &["bottom solder mask", "bottom paste"]);
    let p = s.pcb.board.primitives.last_mut().unwrap();
    p.mask_expansion = Some(-99999);
    p.paste_expansion = Some(-99999);
    check(&s, id, &[]);
    let p = s.pcb.board.primitives.last_mut().unwrap();
    p.kind = Kind::Via;
    p.rectangular = false;
    p.face = Face::Multi;
    p.drill = 80000;
    p.mask_expansion = None;
    p.paste_expansion = None;
    p.tented = [true, false];
    check_rule(&mut s, "MASK_EXPANSION_TOP", "-0.254");
    check_rule(&mut s, "MASK_EXPANSION_BOTTOM", "-0.254");
    check(&s, id, &["bottom solder mask"]);
    let p = s.pcb.board.primitives.last_mut().unwrap();
    p.kind = Kind::Pad;
    p.tented = [false, false];
    p.lands_um = vec![(eda_model::Layer::TopCopper, 800)];
    check(&s, id, &["bottom solder mask"]);
    let via = s.pcb.vias[0].id;
    s.pcb.vias[0].tented = [false, true];
    check_rule(&mut s, "MASK_EXPANSION_TOP", "-1");
    check(&s, via, &["top solder mask"]);
    s.pcb.vias[0].tented = [true, true];
    check(&s, via, &[]);
}

#[test]
fn paste_gap_must_survive_direct_and_job_gerber_rounding() {
    use eda_engine::{Engine, export};
    use eda_model::{
        Point,
        outputs::{Grid, Registration},
        primitive::{Face, Kind, Primitive},
    };
    let mut s = board();
    let root = tempfile::tempdir().unwrap();
    let rev = Engine::new(s.clone()).revision();
    s.pcb.board.routing.planning.check_apertures = true;
    s.output_job.drc_enabled = false;
    s.output_job.gerber_layers = vec!["top_mask".into(), "top_paste".into()];
    let layers = s.output_job.gerber_layers.clone();
    let direct = |s: &ProjectState, dir: &Path, grid| {
        export::direct(s, rev, dir, grid, layers.clone(), false)
    };
    for x in [2_000_000, 2_200_001] {
        s.pcb.board.primitives.push(Primitive {
            id: Id::new_v4(),
            kind: Kind::Paste,
            face: Face::Top,
            rectangular: true,
            points: vec![Point::new(x, 2_000_000)],
            width: 200_000,
            height: 200_000,
            ..Default::default()
        });
    }
    let a = root.path().join("direct");
    let b = root.path().join("job");
    for gap in [-1, 0, 1, 400] {
        s.pcb.board.primitives.last_mut().unwrap().points[0].x = 2_200_000 + gap;
        assert_eq!(
            checks::drc(&s)
                .iter()
                .any(|f| f.rule_id == "DRC_PASTE_BRIDGE"),
            gap <= 0
        );
        let (d, j) = if gap <= 0 {
            (
                root.path().join(format!("d{gap}")),
                root.path().join(format!("j{gap}")),
            )
        } else {
            (a.clone(), b.clone())
        };
        for (dir, result) in [
            (&d, direct(&s, &d, Registration::default())),
            (&j, export::generate(&s, rev, &j)),
        ] {
            if gap == 1 {
                let message = result.unwrap_err().to_string();
                assert!(
                    message.contains("Top paste") && message.contains("precision"),
                    "{message}"
                );
                assert!(!dir.exists() || dir.read_dir().unwrap().next().is_none());
            } else {
                result.unwrap();
                let data = std::fs::read_to_string(dir.join("top_paste.gbr")).unwrap();
                assert!(data.contains("R,0.508X0.508"));
                assert!(data.contains(if gap == 400 { "5589Y" } else { "5588Y" }));
            }
        }
    }
    s.pcb.board.primitives.last_mut().unwrap().points[0].x = 2_200_001;
    // Origin falls just past the half-tick tie for the first flash.
    direct(
        &s,
        &root.path().join("offset"),
        Registration {
            origin_nm: [501, 0],
            ..Default::default()
        },
    )
    .unwrap();
    let prior_job = std::fs::read(b.join("top_paste.gbr")).unwrap();
    assert!(export::generate(&s, rev, &b).is_err());
    assert_eq!(prior_job, std::fs::read(b.join("top_paste.gbr")).unwrap());
    let prior = std::fs::read(a.join("top_paste.gbr")).unwrap();
    s.pcb.board.primitives.last_mut().unwrap().points[0].x = 2_200_040;
    assert!(direct(&s, &a, Registration::default()).is_err());
    assert_eq!(prior, std::fs::read(a.join("top_paste.gbr")).unwrap());
    direct(
        &s,
        &root.path().join("fine"),
        Registration {
            format: Grid::Mm44,
            ..Default::default()
        },
    )
    .unwrap();
    for p in s.pcb.board.primitives.iter_mut().rev().take(2) {
        p.face = Face::Bottom;
        p.rectangular = false;
    }
    direct(&s, &root.path().join("top"), Registration::default()).unwrap();
    let err = export::direct(
        &s,
        rev,
        &root.path().join("bottom"),
        Registration::default(),
        vec!["bottom_paste".into()],
        false,
    )
    .unwrap_err();
    assert!(err.to_string().contains("Bottom paste"), "{err}");
}

#[test]
fn diagonal_paste_strokes_touch_only_after_rounding() {
    use eda_engine::{Engine, export};
    use eda_model::{Point, schematic::SymbolStroke};
    let mut s = board();
    let root = tempfile::tempdir().unwrap();
    let rev = Engine::new(s.clone()).revision();
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| !c.bottom && c.rotation == 0.into())
        .unwrap();
    let index = s
        .footprints
        .footprints
        .iter()
        .position(|f| f.id == c.footprint_id)
        .unwrap();
    let p = |x: i64, y: i64| Point::new(2_000_000 + x - c.position.x, 2_000_000 + y - c.position.y);
    for (a, b, width) in [
        (p(0, 0), p(118110, 157480), 39300),
        (p(19685, 92520), p(19685, 131890), 40100),
    ] {
        s.footprints.footprints[index]
            .paste_artwork
            .push(SymbolStroke {
                ink: Default::default(),
                id: Id::new_v4(),
                width,
                vertices: vec![a, b],
                filled: false,
            });
    }
    let direct = |s: &ProjectState, name: &str| {
        export::direct(
            s,
            rev,
            &root.path().join(name),
            Default::default(),
            vec!["top_paste".into()],
            false,
        )
    };
    // 3:4 slope, native distance 39764 versus 39700 summed radii.
    assert!(
        direct(&s, "touch")
            .unwrap_err()
            .to_string()
            .contains("Top paste")
    );
    for (width, name) in [(40228, "native-tangent"), (39900, "positive")] {
        s.footprints.footprints[index]
            .paste_artwork
            .last_mut()
            .unwrap()
            .width = width;
        direct(&s, name).unwrap();
    }
}
