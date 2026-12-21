use eda_engine::{Engine, cam::*, export, ipc_netlist};
use eda_model::{ProjectState, outputs::Registration};
use std::{collections::BTreeSet, fs, path::Path};

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/power_io_routed"
);
fn board() -> ProjectState {
    eda_format::project_io::load_project(&Path::new(ROOT).join("power_io.edaproj")).unwrap()
}
fn load(dir: &Path) -> Snapshot {
    Snapshot::load(
        &plan(dir).unwrap(),
        Input::Folder {
            gerber: true,
            drill: true,
        },
        None,
    )
    .unwrap()
}
fn reference(s: &str) -> anyhow::Result<Snapshot> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("board.ipc");
    fs::write(&p, s)?;
    Snapshot::load(&[p], Input::Netlist, None)
}
#[test]
fn power_io_matches_independent_pin_sets_with_offset_and_duplicate_hits() {
    let mut state = board();
    state.output_job.registration = Some(Registration {
        origin_nm: [12_345_678, -234567],
        ..Default::default()
    });
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::new(state);
    export::generate(e.snapshot(), e.revision(), dir.path()).unwrap();
    let mut s = load(dir.path());
    let a = s.assignments();
    let nets = s.extract(&a).unwrap();
    assert_eq!(nets.islands, [14, 10]);
    assert_eq!(nets.groups.len(), 8);
    assert!(s.compare(&a, &nets).is_err());
    let ipc = ipc_netlist::generate(e.snapshot()).unwrap();
    s.append(reference(&ipc).unwrap());
    let comparison = s.compare(&a, &nets).unwrap();
    assert_eq!(comparison.status, "Compared sites agree", "{comparison:?}");
    let rows = &s.ipc.as_ref().unwrap().terminals;
    assert_eq!(rows.len(), 43);
    assert_eq!(rows.iter().filter(|t| t.reference == "VIA").count(), 8);
    let fixture = |name: &str| {
        serde_json::from_slice::<serde_json::Value>(&fs::read(Path::new(ROOT).join(name)).unwrap())
            .unwrap()
    };
    let layout = fixture("board_layout.json");
    let footprints = fixture("footprint_geometry.json");
    let mut expected = BTreeSet::new();
    for net in layout["nets"].as_array().unwrap() {
        let pins = net["pads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                format!(
                    "{}.{}",
                    p["component"].as_str().unwrap(),
                    p["number"].as_str().unwrap()
                )
            })
            .collect::<BTreeSet<_>>();
        expected.insert(pins);
    }
    expected.insert(BTreeSet::from(["U2.1".to_string()]));
    let mut actual = BTreeSet::new();
    for group in &comparison.terminals {
        let mut pins = BTreeSet::new();
        for &n in group {
            let t = &rows[n];
            if t.reference == "VIA" {
                continue;
            }
            let part = layout["components"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["designator"] == t.reference)
                .unwrap();
            let fp = footprints
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["id"] == part["footprint_id"])
                .unwrap();
            let pad = fp["pads"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["number"] == t.pin)
                .unwrap();
            assert!(
                (pad["width_mm"].as_f64().unwrap() - t.width as f64 / MM as f64).abs() < 0.00128
            );
            pins.insert(format!("{}.{}", t.reference, t.pin));
        }
        actual.insert(pins);
    }
    assert_eq!(actual, expected);
}
#[test]
fn aliases_tenting_sides_and_invalid_inputs() {
    let mut s = board();
    s.pcb.nets[0].name = "N/C".into();
    s.pcb.nets[1].name = "NNAME1".into();
    s.pcb.nets[2].name = "Long name with spaces".into();
    s.pcb.vias[0].tented = [true, true];
    s.pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "F1")
        .unwrap()
        .bottom = true;
    let text = ipc_netlist::generate(&s).unwrap();
    let rows = reference(&text).unwrap().ipc.unwrap().terminals;
    for name in [
        None,
        Some("N/C"),
        Some("NNAME1"),
        Some("Long name with spaces"),
    ] {
        assert!(rows.iter().any(|r| r.net.as_deref() == name))
    }
    assert!(
        rows.iter()
            .any(|r| r.reference == "F1" && r.face == 2 && r.mask == 1)
    );
    assert!(
        rows.iter()
            .any(|r| r.reference == "VIA" && r.face == 0 && r.mask == 3)
    );
    for invalid in [
        text.replace("999\r\n", ""),
        text.replace("CUST 0", "CUST 1"),
        text.replacen("317", "318", 1),
        text.replacen("A00", "A02", 1),
        text.replacen("P  NNAME", "P  NNAME2 Bad\r\nP  NNAME", 1),
        text.replace("A01X", "A01Z"),
    ] {
        assert!(reference(&invalid).is_err());
    }
    s.pcb.vias[0].layer_mask = 1;
    assert!(ipc_netlist::generate(&s).is_err());
    s.pcb.vias[0].layer_mask = 3;
    s.pcb.board.stack = eda_model::stack::preset(4);
    assert!(ipc_netlist::generate(&s).is_err());
}
fn small(top: &str, bottom: &str) -> Snapshot {
    let d = tempfile::tempdir().unwrap();
    for (name, body) in [("top", top), ("bottom", bottom)] {
        fs::write(
            d.path().join(format!("{name}_copper.gbr")),
            format!("%FSLAX43Y43*%\n%MOMM*%\n%LPD*%\n%ADD10C,0.254*%\nG01*\nD10*\n{body}\nM02*\n"),
        )
        .unwrap();
    }
    load(d.path())
}
#[test]
fn crossings_isolation_and_ambiguous_tangency() {
    let x = "X0Y1000D02*\nX2000Y1000D01*";
    let y = "X1000Y0D02*\nX1000Y2000D01*";
    let s = small(&format!("{x}\n{y}"), y);
    let e = s.extract(&s.assignments()).unwrap();
    assert_eq!(e.islands, [1, 1]);
    assert_eq!(e.groups.len(), 2);
    for (v, count) in [(253, Some(1)), (254, None), (255, Some(2))] {
        let s = small(&format!("X0Y0D03*\nX{v}Y0D03*"), y);
        assert_eq!(
            s.extract(&s.assignments()).ok().map(|e| e.islands[0]),
            count
        )
    }
}
#[test]
fn no_connect_is_per_terminal_and_witnesses_are_bidirectional() {
    let mut s = small("X0Y0D03*\nX2540Y0D03*\nX0Y0D02*\nX2540Y0D01*", "X0Y0D03*");
    let a = s.assignments();
    let e = s.extract(&a).unwrap();
    let text = "C  Copperfold bare board electrical test\nP  JOB Copperfold\nP  UNITS CUST 0\n327N/C              J1    -1          A01X+000000Y+000000X0100Y0000R000 S2\n327N/C              J1    -2          A01X+001000Y+000000X0100Y0000R000 S2\n327GND              J1    -3          A02X+000000Y+000000X0100Y0000R000 S1\n999\n";
    for r in [text.to_owned(), text.replacen("N/C", "GND", 1)] {
        s.ipc = reference(&r).unwrap().ipc;
        let c = s.compare(&a, &e).unwrap();
        assert!(c.different.iter().any(|f| f.reason.contains("Short")));
        assert!(c.missing.is_empty());
    }
    s.ipc.as_mut().unwrap().terminals.pop();
    assert!(
        s.compare(&a, &e)
            .unwrap()
            .missing
            .iter()
            .any(|f| f.reason.contains("Unverified"))
    );
}
#[test]
fn repeated_pins_must_agree_on_net_in_both_directions() {
    let mut state = board();
    let text = ipc_netlist::generate(&state).unwrap();
    let conflict = text.replacen("J1    -2", "J1    -1", 1);
    assert_ne!(text, conflict);
    assert!(format!("{:#}", reference(&conflict).unwrap_err()).contains("conflicting nets"));
    let id = state
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "J1")
        .unwrap()
        .id;
    let pads = &mut state.pcb.pads;
    let n = pads
        .iter()
        .find(|p| p.component_id == id && p.number == "1")
        .unwrap()
        .net_id;
    let idx = pads
        .iter()
        .position(|p| p.component_id == id && p.number == "2")
        .unwrap();
    pads[idx].number = "1".into();
    assert!(ipc_netlist::generate(&state).is_err());
    state.pcb.pads[idx].net_id = n;
    let s = reference(&ipc_netlist::generate(&state).unwrap()).unwrap();
    assert_eq!(
        s.ipc
            .unwrap()
            .terminals
            .iter()
            .filter(|t| t.reference == "J1" && t.pin == "1")
            .count(),
        2
    );
}
#[test]
fn explicit_tool_precision_bounds_dimension_matching() {
    let d = tempfile::tempdir().unwrap();
    for foil in ["top", "bottom"] {
        fs::write(
            d.path().join(format!("{foil}_copper.gbr")),
            "%FSLAX41Y41*%\n%MOMM*%\n%LPD*%\n%ADD10C,0.490000*%\nG01*\nD10*\nX10Y10D03*\nM02*\n",
        )
        .unwrap();
    }
    let mut s = load(d.path());
    let a = s.assignments();
    let e = s.extract(&a).unwrap();
    let text = "C  Copperfold bare board electrical test\nP  JOB Copperfold\nP  UNITS CUST 0\n327NET1             TP1   -1          A01X+000394Y+000394X0178Y0000R000 S2\n327NET2             TP2   -1          A02X+000394Y+000394X0178Y0000R000 S1\n999\n";
    s.ipc = reference(text).unwrap().ipc;
    assert!(!s.compare(&a, &e).unwrap().missing.is_empty());
    s.ipc = reference(&text.replace("0178", "0193")).unwrap().ipc;
    assert!(s.compare(&a, &e).unwrap().missing.is_empty());
}
#[test]
fn profile_cutouts_and_changed_assignments_invalidate_results() {
    let mut s = load(&Path::new(ROOT).join("outputs"));
    let mut a = s.assignments();
    let e = s.extract(&a).unwrap();
    assert!(e.profile_checked);
    a.iter_mut().find(|v| v.role == Role::Through).unwrap().last = 1;
    assert!(
        s.compare(&a, &e)
            .unwrap_err()
            .to_string()
            .contains("stale extraction")
    );
    let l = s
        .layers
        .iter_mut()
        .find(|l| l.name == "board_outline.gbr")
        .unwrap();
    let mut cut = l.features[0].clone();
    cut.kind = Kind::Stroke(Point(5 * MM, 11 * MM), Point(6 * MM, 11 * MM));
    l.features.push(cut);
    assert!(
        s.extract(&s.assignments())
            .unwrap_err()
            .to_string()
            .contains("profile")
    );
}

#[test]
fn nonplated_bore_severs_stroke_and_preserves_both_query_targets() {
    let mut s = small("X0Y1000D02*\nX2000Y1000D01*", "X1000Y0D02*\nX1000Y2000D01*");
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("nonplated.drl");
    fs::write(
        &path,
        "M48\nMETRIC,TZ\n;FILE_FORMAT=4:3\nFMAT,2\nG90\nT01C0.600\n%\nT01\nX1000Y1000\nM30\n",
    )
    .unwrap();
    s.append(Snapshot::load(&[path], Input::Drill, Some(&s)).unwrap());
    let a = s.assignments();
    let top = a.iter().position(|v| v.role == Role::Top).unwrap();
    let e = s.extract(&a).unwrap();
    assert_eq!(e.islands, [2, 2]);
    assert_eq!(e.groups.len(), 4);
    let ends = [0, 2 * MM].map(|x| e.group_at((top, 0), Point(x, MM)).unwrap());
    assert_ne!(ends[0], ends[1]);
    assert_eq!(e.group_at((top, 0), Point(MM, MM)), None);
}
