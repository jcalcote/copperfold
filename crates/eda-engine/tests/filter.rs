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
