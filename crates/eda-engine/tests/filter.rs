use eda_engine::filter::matching;
use eda_model::Id;
use std::path::Path;

#[test]
fn filter_queries_match_editable_board_and_sheet_objects() {
    let mut s = eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let pcb = s.pcb.id;
    let sch = s.schematic.id;
    s.pcb.vias[0].testpoints[3] = true;
    let q = |doc, expr| matching(&s, doc, expr).unwrap();
    assert_eq!(
        q(pcb, "IsVia And TestpointAssyBottom = 'True'"),
        [s.pcb.vias[0].id]
    );
    assert_eq!(
        q(pcb, "IsThruPin"),
        q(pcb, "IsPad And AsMM(HoleDiameter) > 0")
    );
    assert_eq!(q(pcb, "InComponent('J3')").len(), 4);
    assert!(q(pcb, "InComponent('J3') And OnLayer('Top Layer')").is_empty());
    assert_eq!(
        q(pcb, "InComponent('J3') And ExistsOnLayer('Bottom Layer')").len(),
        4
    );
    assert_eq!(q(sch, "IsPart And Designator Like 'j?'").len(), 3);
    assert_eq!(
        q(sch, "ObjectKind = 'Net Label' Or IsJunction").len(),
        s.schematic.labels.len() + s.schematic.junctions.len()
    );
    let n = q(pcb, "IsTrack And InNet('GND')").len();
    assert!(n > 0);
    assert_eq!(
        q(pcb, "IsVia Or IsTrack And InNet('GND')").len(),
        n + s.pcb.vias.len()
    );
    assert_eq!(
        q(pcb, "Not (IsPad Or IsVia)").len() + s.pcb.pads.len() + s.pcb.vias.len(),
        q(pcb, "All").len()
    );
    assert_eq!(
        q(pcb, "IsTrack And AsMM(Width) > 0"),
        q(pcb, "IsTrack And AsMils(Width) > 0")
    );
    for bad in [
        "",
        "IsPad And",
        "InNet('oops)",
        "All xyz",
        "AsMM(Width) >> 10",
        "MadeUp",
        "IsPad Or ()",
    ] {
        assert!(matching(&s, pcb, bad).is_err(), "{bad}");
    }
    assert!(matching(&s, Id::new_v4(), "All").is_err());
}

fn routed() -> eda_model::ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}

#[test]
fn typed_queries_project_named_sets_and_precedence() {
    let mut s = routed();
    let pcb = s.pcb.id;
    let sch = s.schematic.id;
    let ground = s.pcb.nets.iter().find(|n| n.name == "GND").unwrap().id;
    let sorted = |mut ids: Vec<Id>| {
        ids.sort();
        ids
    };
    let pads: Vec<_> = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.net_id == Some(ground))
        .map(|p| p.id)
        .collect();
    let vias: Vec<_> = s
        .pcb
        .vias
        .iter()
        .filter(|v| v.net_id == ground)
        .map(|v| v.id)
        .collect();
    let tracks: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| t.net_id == ground)
        .map(|t| t.id)
        .collect();
    let ground_pads_and_vias = sorted(pads.iter().chain(&vias).copied().collect());
    assert_eq!(
        matching(&s, pcb, "(IsPad Or IsVia) And InNet('GND')").unwrap(),
        ground_pads_and_vias
    );
    assert_eq!(
        matching(&s, pcb, "IsPad Or IsVia And InNet('GND')").unwrap(),
        sorted(s.pcb.pads.iter().map(|p| p.id).chain(vias).collect())
    );
    assert_eq!(
        matching(&s, pcb, "Not IsVia And IsTrack And Net = 'GND'").unwrap(),
        sorted(tracks)
    );
    assert_eq!(
        matching(&s, sch, "IsPart And Designator Like 'C*'").unwrap(),
        sorted(
            s.schematic
                .components
                .iter()
                .filter(|c| matches!(c.designator.as_str(), "C1" | "C2" | "C3"))
                .map(|c| c.id)
                .collect()
        )
    );
    let j = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J3")
        .unwrap()
        .id;
    assert_eq!(
        matching(&s, pcb, "InComponent('J3')").unwrap(),
        sorted(
            s.pcb
                .pads
                .iter()
                .filter(|p| p.component_id == j)
                .map(|p| p.id)
                .collect()
        )
    );
    let mut drills: Vec<_> = s.pcb.vias.iter().map(|v| v.id).collect();
    drills.extend(
        s.pcb
            .pads
            .iter()
            .filter(|p| {
                s.footprints
                    .footprints
                    .iter()
                    .flat_map(|f| &f.pads)
                    .any(|l| l.id == p.footprint_pad_id && l.drill > 0)
            })
            .map(|p| p.id),
    );
    drills.extend(s.pcb.board.mounting_holes.iter().map(|h| h.id));
    assert_eq!(
        matching(&s, pcb, "AsMM(HoleDiameter) > 0").unwrap(),
        sorted(drills)
    );
    s.pcb.tracks[0].width = 100_000;
    s.pcb.tracks[0].locked = true;
    for test in [
        "AsMM(Width) = 0.254",
        "AsMils(Width) >= 10 And AsMils(Width) <= 10",
        "AsMM(Width) <> 0.3 And AsMM(Width) < 0.255",
    ] {
        assert!(
            matching(
                &s,
                pcb,
                &format!("IsTrack And Locked <> False And ({test})")
            )
            .unwrap()
            .contains(&s.pcb.tracks[0].id)
        );
    }
    assert!(
        matching(&s, pcb, "IsPad And Locked = False")
            .unwrap()
            .is_empty()
    );
    assert!(
        matching(&s, pcb, "IsComponent And Net <> 'GND'")
            .unwrap()
            .is_empty()
    );
    let component = s.pcb.components[0].id;
    s.pcb.board.placement.locked = vec![component];
    assert_eq!(
        matching(&s, pcb, "IsComponent And Locked").unwrap(),
        [component]
    );
    let a = &mut s.schematic.components[0];
    a.value = "D’Ω's *?".into();
    a.part_options.comment = Some("Different".into());
    a.part_options.locked = true;
    let id = a.id;
    assert_eq!(
        matching(&s, sch, "Value = 'D’Ω''s *?' And True").unwrap(),
        [id]
    );
    assert_eq!(
        matching(&s, sch, "Comment Like 'Diff*' And Locked").unwrap(),
        [id]
    );
    assert!(
        !matching(&s, sch, "Has(Symbol) And Has(Footprint) And Rotation >= 0")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn context_limits_and_malformed_expressions_do_not_fall_back() {
    let s = routed();
    let pcb = s.pcb.id;
    for bad in [
        "Selected",
        "False And Has(Selected)",
        "IsPad <> 3",
        "AsMM(Net) = 1",
        "AsMM(Width) = 1+1",
        "Rotation = NaN",
        "Rotation = -1e4",
        "Layer > 'x'",
        "Designator = True",
        "Has(xyz)",
        "Locked > False",
        "Not",
        "ObjectKind = 'pad' And IsVia = missing",
    ] {
        assert!(matching(&s, pcb, bad).is_err(), "{bad}")
    }
    for bad in [
        "Not ".repeat(50) + "True",
        "(".repeat(56) + "True" + &")".repeat(56),
        "All Or ".repeat(150) + "True",
        " ".repeat(4097) + "True",
    ] {
        assert!(matching(&s, pcb, &bad).is_err())
    }
    let q = eda_engine::filter::Query::parse("Selected And IsPad", true).unwrap();
    let id = s.pcb.pads[0].id;
    let mut ids = vec![];
    eda_engine::filter::visit(
        &s,
        &s.schematic,
        pcb,
        Some(&std::collections::HashSet::from([id])),
        |k, r| {
            if q.matches(&r, false) {
                ids.push(k)
            }
        },
    )
    .unwrap();
    assert_eq!(ids, [id]);
}
