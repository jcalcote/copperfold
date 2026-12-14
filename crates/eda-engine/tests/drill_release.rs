use eda_engine::{drill_drawing::Plot, ipc_netlist};
use eda_model::{Id, Point, project::FabricationOutput as F};
use std::path::Path;
fn board() -> eda_model::ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
#[test]
fn plots_group_by_program_and_diameter_and_preserve_symbols_under_filters() {
    let mut s = board();
    s.pcb
        .board
        .mounting_holes
        .push(eda_model::pcb::MountingHole {
            mask_open: [false; 2],
            id: Id::new_v4(),
            position: Point::new(123, 567),
            diameter: s.pcb.vias[0].drill,
        });
    let p = Plot::new(&s).unwrap();
    assert_eq!(p.tools.len(), 3);
    assert_eq!(p.tools.iter().map(|t| t.hits.len()).sum::<usize>(), 20);
    let np = &p.tools[2];
    assert_eq!(np.number, 1);
    assert_eq!(np.program, "nonplated");
    s.output_job.set_fabrication_enabled(F::HidePlated, true);
    let filtered = Plot::new(&s).unwrap();
    assert_eq!(filtered.tools.len(), 1);
    assert_eq!(filtered.tools[0].symbol, np.symbol);
    assert_eq!(filtered.coordinates().lines().count(), 2);
    assert!(filtered.svg(true, false).contains("Bottom drill drawing"));
}
#[test]
fn electrical_report_keeps_long_net_names_independent_and_rejects_unrepresentable_pins() {
    let mut s = board();
    s.pcb.nets[0].name = "Long_net_label_one".into();
    s.pcb.nets[1].name = "Long_net_label_two".into();
    let data = ipc_netlist::generate(&s).unwrap();
    for n in ["Long_net_label_one", "Long_net_label_two"] {
        assert!(
            data.lines()
                .any(|l| l.starts_with("P  NNAME") && l.ends_with(n))
        );
    }
    let count = |v: &str| v.lines().filter(|l| l.starts_with('3')).count();
    assert_eq!(count(&data), s.pcb.pads.len() + s.pcb.vias.len());
    s.pcb.pads[0].net_id = None;
    assert!(ipc_netlist::generate(&s).unwrap().contains("N/C"));
    s.output_job
        .set_fabrication_enabled(F::OmitUnconnected, true);
    assert_eq!(
        count(&ipc_netlist::generate(&s).unwrap()),
        s.pcb.vias.len() + s.pcb.pads.iter().filter(|p| p.net_id.is_some()).count()
    );
    s.pcb.nets[0].name = "Power  A".into();
    assert!(ipc_netlist::generate(&s).is_err());
    s.pcb.nets[0].name = "Power A".into();
    assert!(ipc_netlist::generate(&s).is_ok());
    s.pcb.pads[1].number = "12345".into();
    assert!(ipc_netlist::generate(&s).is_err());
}
