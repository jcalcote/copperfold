use eda_engine::simulation::*;
fn rc() -> (Catalog, Setup) {
    let part = |v: &str, a: &str, b: &str| Part {
        value: v.into(),
        pins: [("1".into(), a.into()), ("2".into(), b.into())].into(),
    };
    let c: Catalog = [
        ("R1".into(), part("1k", "IN", "OUT")),
        ("C1".into(), part("1uF", "OUT", "GND")),
    ]
    .into();
    let s = Setup {
        parts: c
            .iter()
            .map(|(k, v)| Binding::suggest(k, v).unwrap())
            .collect(),
        sources: vec![Source {
            positive: "IN".into(),
            dc: 1.,
            high: 1.,
            ..Default::default()
        }],
        probes: vec!["OUT".into()],
        ..Default::default()
    };
    (c, s)
}
#[test]
fn typed_models_and_untrusted_names() {
    let (mut c, mut s) = rc();
    assert_eq!(passive("4K7").unwrap(), 4700.);
    assert_eq!(passive("2M").unwrap(), 2e6);
    assert_eq!(passive("0.1µF").unwrap(), 1e-7);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("design.edasim");
    save(&file, &s).unwrap();
    assert_eq!(load(&file).unwrap(), s);
    assert!(prepare(&c, &s).unwrap().text.contains(".op"));
    c.get_mut("C1").unwrap().value = "100n\n.end".into();
    assert!(prepare(&c, &s).is_err());
    s.ground = "UNKNOWN".into();
    assert!(prepare(&c, &s).is_err());
}
#[test]
fn datasheet_fit_needs_review_and_has_no_raw_model_statements() {
    let (c, mut s) = rc();
    let mut f = Fit {
        volts: [0.6, 0.7],
        amps: [0.001, 0.01],
        source: "Synthetic test\n.control".into(),
        reviewed: false,
    };
    let (sat, n) = f.parameters().unwrap();
    assert!((sat - 1e-9).abs() < 1e-16 && (n - 1.68).abs() < 0.01);
    s.parts[0].model = Model::Diode(f.clone());
    assert!(prepare(&c, &s).is_err());
    f.reviewed = true;
    s.parts[0].model = Model::Diode(f);
    assert!(!prepare(&c, &s).unwrap().text.contains(".control"));
}
#[test]
#[ignore = "requires ngspice"]
fn ngspice_rc_dc_ac_and_step_response() {
    let (c, mut s) = rc();
    let run = |s: &Setup| prepare(&c, s).unwrap().run().unwrap();
    let out = |p: &Plot| p.traces.iter().position(|t| t.label == "OUT [V]").unwrap();
    let op = run(&s);
    assert!((op.traces[out(&op)].values[0] - 1.).abs() < 1e-6);
    s.analysis = Analysis::Ac;
    s.start_hz = 1. / (std::f64::consts::TAU * 0.001);
    s.end_hz = s.start_hz * 10.;
    let ac = run(&s);
    assert!((ac.traces[out(&ac)].values[0] - 0.5f64.sqrt()).abs() < 1e-6);
    assert!((ac.traces[out(&ac)].phase_deg[0] + 45.).abs() < 1e-5);
    s.analysis = Analysis::Transient;
    s.sources[0].dc = 0.;
    s.sources[0].pulse = true;
    let tr = run(&s);
    let i = tr.axis.partition_point(|&x| x < 0.001);
    assert!((tr.traces[out(&tr)].values[i] - 0.6321).abs() < 0.01);
}

#[test]
fn power_io_uses_the_compiled_schematic_and_preserves_ratings() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = eda_format::project_io::load_project(&path).unwrap();
    state.pcb.nets.clear();
    let c = catalog(&state);
    assert_eq!(c["C2"].pins["1"], "+5V");
    assert_eq!(passive(&c["C2"].value).unwrap(), 1e-7);
    assert!(passive("1k bogus").is_err());
    let temp = tempfile::tempdir().unwrap();
    assert!(save(&temp.path().join("other.edaproj"), &Setup::default()).is_err());
}

#[test]
#[ignore = "requires ngspice"]
fn current_source_drives_power_io_bypass_network() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let mut setup = load(&root.join("simulation/power-io-bypass.edasim")).unwrap();
    let parts = catalog(&state);
    let p = prepare(&parts, &setup).unwrap().run().unwrap();
    let t = p.traces.iter().find(|t| t.label == "+5V [V]").unwrap();
    assert!((p.axis[30] - 1000.).abs() < 1e-5);
    assert!((t.values[30] - 0.846733).abs() < 1e-5);
    assert!((t.phase_deg[30] + 32.1419).abs() < 1e-4);
    setup.sources.remove(0);
    assert!(prepare(&parts, &setup).is_err());
}

#[test]
fn probe_setup_round_trip_and_scope() {
    let (c, mut s) = rc();
    s.currents.push(PinProbe {
        reference: "R1".into(),
        pin: "2".into(),
    });
    s.voltage_anchors.insert(
        "OUT".into(),
        (eda_model::Id::new_v4(), eda_model::Point::new(120, 300)),
    );
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("demo.edasim");
    save(&f, &s).unwrap();
    assert_eq!(load(&f).unwrap(), s);
    assert!(prepare(&c, &s).is_ok());
    s.currents[0].pin = "3".into();
    assert!(prepare(&c, &s).is_err());
}

#[test]
#[ignore = "requires ngspice"]
fn current_into_each_pin_and_dc_pin_power() {
    let (mut c, mut s) = rc();
    c.get_mut("C1").unwrap().value = "1k".into();
    s.parts
        .iter_mut()
        .find(|b| b.reference == "C1")
        .unwrap()
        .model = Model::Resistor;
    for pin in ["1", "2"] {
        s.currents.push(PinProbe {
            reference: "R1".into(),
            pin: pin.into(),
        });
    }
    let plot = prepare(&c, &s).unwrap().run().unwrap();
    for (label, expected) in [
        ("OUT [V]", 0.5),
        ("I(R1-1) [A]", 0.0005),
        ("I(R1-2) [A]", -0.0005),
        ("P(R1-1) [W]", 0.0005),
        ("P(R1-2) [W]", -0.00025),
    ] {
        let t = plot.traces.iter().find(|t| t.label == label).unwrap();
        assert!((t.values[0] - expected).abs() < 1e-10, "{label}");
    }
    for analysis in [Analysis::Transient, Analysis::Ac] {
        s.analysis = analysis;
        s.sources[0].ac = 1.;
        let p = prepare(&c, &s).unwrap().run().unwrap();
        assert!(
            p.traces
                .iter()
                .any(|t| t.label == "I(R1-2) [A]" && t.values.len() == p.axis.len())
        );
        assert!(!p.traces.iter().any(|t| t.label.ends_with("[W]")));
    }
}
