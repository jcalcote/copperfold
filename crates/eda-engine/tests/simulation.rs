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
    c.get_mut("C1").unwrap().value = "100nH".into();
    assert!(prepare(&c, &s).is_err());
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
    s.differential = vec![["IN".into(), "OUT".into()], ["OUT".into(), "IN".into()]];
    let ac = run(&s);
    // At the pole the two node phasors are 1 and 0.5 - 0.5j.
    for (name, phase) in [("IN − OUT [V]", 45.), ("OUT − IN [V]", -135.)] {
        let t = ac.traces.iter().find(|t| t.label == name).unwrap();
        assert!((t.values[0] - 0.5f64.sqrt()).abs() < 1e-6);
        assert!((t.phase_deg[0] - phase).abs() < 1e-5);
    }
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

fn divider() -> (Catalog, Setup) {
    let asset = spice::discover(
        "divider.lib",
        include_str!("../../../fixtures/simulation/divider.lib"),
    )
    .unwrap()
    .remove(0);
    let part = Part {
        value: "network".into(),
        pins: [
            ("1".into(), "GND".into()),
            ("2".into(), "IN".into()),
            ("3".into(), "OUT".into()),
        ]
        .into(),
    };
    let mut model = spice::Assignment::suggest(asset, &part).unwrap();
    assert_eq!(model.pins, ["1", "2", "3"]);
    assert!(!model.reviewed);
    model.pins = vec!["2".into(), "3".into(), "1".into()];
    model.reviewed = true;
    let setup = Setup {
        parts: vec![Binding {
            instance: Default::default(),
            reference: "U1".into(),
            positive: String::new(),
            negative: String::new(),
            model: Model::Spice(Box::new(model)),
        }],
        sources: vec![Source {
            positive: "IN".into(),
            dc: 4.,
            ..Default::default()
        }],
        probes: vec!["OUT".into()],
        currents: vec![PinProbe {
            reference: "U1".into(),
            pin: "1".into(),
        }],
        dc_checks: vec![DcCheck {
            trace: "OUT [V]".into(),
            expected: 1.,
            tolerance: 1e-5,
            source: "Divider ratio at 4 V".into(),
        }],
        ..Default::default()
    };
    ([("U1".into(), part)].into(), setup)
}
#[test]
fn reject_unsupported_spice_and_invalid_mapping() {
    for src in [
        ".include other.lib",
        ".model BAD D(IS={expr})",
        ".model BAD D(IS=1p)\n.control\n.endc",
        ".subckt a 1 2\nX1 1 2 nested\n.ends",
        ".model BAD D(N=1 N=2)",
        ".model BAD D(IS=NaN)",
        ".model BAD D(IS=1n",
        ".model BAD D(IS 1n)",
        ".subckt no 1 2\nR1 1 2 1k",
        ".model M NMOS(level=40)",
    ] {
        assert!(spice::discover("bad.lib", src).is_err(), "{src}");
    }
    let (c, s) = divider();
    let deck = prepare(&c, &s).unwrap();
    assert!(!deck.text.contains("DIVIDER"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mapped.edasim");
    save(&path, &s).unwrap();
    assert_eq!(load(&path).unwrap(), s);
    for action in 0..5 {
        let mut invalid = s.clone();
        let Model::Spice(m) = &mut invalid.parts[0].model else {
            unreachable!()
        };
        match action {
            0 => m.reviewed = false,
            1 => m.pins[0] = "3".into(),
            2 => m.pins[0] = "5".into(),
            3 => m.asset.contents.push_str("\n* changed"),
            _ => {
                m.pins.pop();
            }
        }
        assert!(prepare(&c, &invalid).is_err());
    }
}

#[test]
#[ignore = "requires ngspice"]
fn imported_divider_has_correct_voltage_and_third_pin_current() {
    let (c, mut s) = divider();
    let plot = prepare(&c, &s).unwrap().run().unwrap();
    assert!(plot.comparisons[0].passed);
    let amps = plot
        .traces
        .iter()
        .find(|t| t.label == "I(U1-1) [A]")
        .unwrap()
        .values[0];
    assert!((amps + 0.001).abs() < 1e-9);
    s.dc_checks[0].expected = 2.;
    assert!(!prepare(&c, &s).unwrap().run().unwrap().comparisons[0].passed);
    for analysis in [Analysis::Ac, Analysis::Transient] {
        s.analysis = analysis;
        let p = prepare(&c, &s).unwrap().run().unwrap();
        assert!(p.comparisons.is_empty());
        let t = p.traces.iter().find(|t| t.label == "OUT [V]").unwrap();
        assert!((t.values[0] - if analysis == Analysis::Ac { 0.25 } else { 1. }).abs() < 1e-7);
    }
}

#[test]
#[ignore = "requires ngspice"]
fn imported_diode_and_agent_fit_solve_without_source_text_execution() {
    let fit = Fit {
        source: "Test data, figure 1\n.include something".into(),
        volts: [0.5, 0.6],
        amps: [0.0001, 0.001],
        reviewed: false,
    };
    let (mut c, mut s) = rc();
    c.get_mut("C1")
        .unwrap()
        .pins
        .insert("1".into(), "IN".into());
    s.parts.retain(|b| b.reference == "C1");
    s.probes = vec!["IN".into()];
    s.sources[0].dc = 0.6;
    for asset in [
        spice::fitted_diode(&fit).unwrap(),
        spice::discover(
            "diode.lib",
            include_str!("../../../fixtures/simulation/diode.lib"),
        )
        .unwrap()
        .remove(0),
    ] {
        let estimated = asset.definition == "CF_ESTIMATE";
        let mut a = spice::Assignment::suggest(asset, &c["C1"]).unwrap();
        a.reviewed = true;
        s.parts[0].model = Model::Spice(Box::new(a));
        let deck = prepare(&c, &s).unwrap();
        assert!(!deck.text.contains(".include"));
        let p = deck.run().unwrap();
        let amps = p
            .traces
            .iter()
            .find(|t| t.label == "I(V1) [A]")
            .unwrap()
            .values[0];
        assert!(amps < 0.);
        if estimated {
            assert!((amps + 0.001).abs() < 2e-6, "{amps}");
        }
    }
}

#[test]
fn connector_experiment_round_trips_with_embedded_divider() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let parts = catalog(&state);
    let setup = load(&root.join("simulation/power-io-divider.edasim")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("demo.edasim");
    save(&file, &setup).unwrap();
    let reopened = load(&file).unwrap();
    assert_eq!(reopened, setup);
    assert_eq!(reopened.parts[0].pins(), vec!["1", "3", "2"]);
    prepare(&parts, &reopened).unwrap();
}

#[test]
#[ignore = "requires ngspice"]
fn transistor_terminals_drive_mapped_devices() {
    for (model, terms, gate) in [
        ("NJF(VTO=-2 BETA=1m)", vec!["D", "G", "S"], -1.),
        ("NPN(IS=1e-14 BF=100)", vec!["C", "B", "E"], 0.65),
        ("NMOS(LEVEL=1 VTO=1 KP=1m)", vec!["D", "G", "S", "B"], 2.0),
    ] {
        let (mut parts, mut setup) = divider();
        let part = parts.get_mut("U1").unwrap();
        part.pins.insert("4".into(), "GND".into());
        let asset = spice::discover("test.lib", &format!(".model DUT {model}"))
            .unwrap()
            .remove(0);
        assert_eq!(spice::definition(&asset).unwrap().terminals, terms);
        let mut assignment = spice::Assignment::suggest(asset, part).unwrap();
        assignment.pins = ["2", "3", "1", "4"][..terms.len()]
            .iter()
            .map(|p| p.to_string())
            .collect();
        assignment.reviewed = true;
        if model.starts_with("NMOS") {
            assignment.pins[3] = "1".into();
            assert!(
                spice::definition(&assignment.asset)
                    .unwrap()
                    .valid_mapping(&assignment.pins)
            );
        }
        setup.parts[0].model = Model::Spice(Box::new(assignment));
        setup.dc_checks.clear();
        setup.sources.push(Source {
            positive: "OUT".into(),
            dc: gate,
            ..Default::default()
        });
        let plot = prepare(&parts, &setup).unwrap().run().unwrap();
        let current = plot
            .traces
            .iter()
            .find(|t| t.label == "I(V1) [A]")
            .unwrap()
            .values[0];
        assert!((-0.01..-0.0001).contains(&current), "{model}: {current}");
    }
}

#[test]
fn generic_models_and_hierarchy_are_bounded() {
    for t in generic::LIBRARY {
        let a = t
            .asset(&t.defaults.iter().map(|p| p.1).collect::<Vec<_>>())
            .unwrap_or_else(|e| panic!("{}: {e}", t.name));
        assert!(spice::definition(&a).unwrap().terminals.len() >= 2);
    }
    for bad in [
        ".subckt a p n\nX1 p n a\n.ends",
        ".subckt a p n\nB1 p n V=shell(1)\n.ends",
        ".param A={1/0}\n.model X D(IS={A})",
    ] {
        assert!(spice::discover("bad", bad).is_err());
    }
}

#[test]
#[ignore = "requires ngspice"]
fn hierarchical_parameters_are_instance_local() {
    let (p, mut s) = divider();
    s.sources[0].dc = 5.;
    s.dc_checks[0].expected = 1.25;
    for calls in [
        "X1 H T CELL R=3K\nX2 T L CELL",
        "X2 T L CELL\nX1 H T CELL R=3K",
    ] {
        let Model::Spice(m) = &mut s.parts[0].model else {
            panic!()
        };
        m.asset = spice::discover(
            "nested.lib",
            &format!("{CELL}\n.subckt TOP H T L\n{calls}\n.ends"),
        )
        .unwrap()
        .into_iter()
        .find(|m| m.definition == "TOP")
        .unwrap();
        let plot = prepare(&p, &s).unwrap().run().unwrap();
        assert!(plot.comparisons[0].passed);
    }
}

const CELL: &str = ".subckt CELL A B PARAMS: R=1K HALF={R/2}
R1 A X {HALF}
R2 X B {HALF}
.ends";

#[test]
fn nested_and_behavioral_verification() {
    for body in [
        "X1 P N CELL R=2K r=3K",
        "X1 P N CELL Z=2K",
        "X1 P N CELL UNKNOWN=2K",
        "X1 P N O CELL",
        "B1 P N V=1+",
        "B1 P N V=1 2",
        "B1 P N V=V(P N)\nR1 PN N 1K",
        ".param A=2\nB1 P N V={A}2",
        ".param A=2\nR1 P N {A}2",
        ".param A=2\nR1 P N 1{A}",
        "B1 P N V=V(X)",
        "S1 P N CTRL N M\n.model M SW(RON=1 ROFF=1G VT=2)",
        "B1 P N V=V(X)\nE1 P N X N 1",
        "B1 P N V=sin(1,2)",
        "B1 P N I=min(1)",
        "B1 P N I=V(P,N)/(2-2)",
        "B1 P N V=sqrt(-1)",
        "B1 P N V=V(P,,N)",
        "S1 P N P N M\n.model M CSW",
        "W1 P N V1 M\nV1 P N 0\n.model M SW",
        "W1 P N V1 M\n.model M CSW",
        "R1 P N 1K\n.model M AKO:OTHER D",
        ".param A=1 A=2\nR1 P N {A}",
        "X1 P N ACTIVE",
    ] {
        let text = format!(
            ".param Z=1\n{CELL}\n.subckt ACTIVE A B\nB1 A B V=1\n.ends\n.subckt TOP P N\n{body}\n.ends"
        );
        assert!(spice::discover("invalid", &text).is_err(), "{body}");
    }
    let text = ".subckt GOOD P N\n.param A=1 B={A+1}\nB1 P N I=max(0,V(P,N))/{B}\n.ends";
    assert!(spice::discover("valid", text).is_ok());
    spice::discover(
        "spaced",
        ".subckt GOOD P N\nB1 P N V = max ( 0 , V ( X , N ) ) + 2 * 3\nR1 X N 1K\n.ends",
    )
    .unwrap();
    spice::discover(
        "switch",
        ".subckt GOOD P N\nS1 P N X N M\nR1 P X 1K\n.model M SW\n.ends",
    )
    .unwrap();
}

fn template(name: &str, reference: &str, pins: &str) -> Binding {
    let t = generic::LIBRARY.iter().find(|t| t.name == name).unwrap();
    let asset = t
        .asset(&t.defaults.iter().map(|x| x.1).collect::<Vec<_>>())
        .unwrap();
    Binding {
        instance: Default::default(),
        reference: reference.into(),
        positive: String::new(),
        negative: String::new(),
        model: Model::Spice(Box::new(spice::Assignment {
            asset,
            pins: pins.split_whitespace().map(String::from).collect(),
            reviewed: true,
        })),
    }
}
fn numbered(nets: &[&str]) -> Part {
    Part {
        value: String::new(),
        pins: nets
            .iter()
            .enumerate()
            .map(|(i, n)| ((i + 1).to_string(), n.to_string()))
            .collect(),
    }
}
#[test]
#[ignore = "requires ngspice"]
fn switched_load_releases_and_shared_pin_measures_both_channels() {
    let parts: Catalog = [
        (
            "U".into(),
            numbered(&["EN", "OUT", "GND", "VCC", "EN2", "OUT2"]),
        ),
        ("K".into(), numbered(&["VCC", "OUT", "LINE", "LOAD"])),
        ("J".into(), numbered(&["LOAD", "GND"])),
        ("J2".into(), numbered(&["VCC", "OUT2"])),
    ]
    .into();
    let mut s = Setup {
        parts: vec![
            template("Darlington sink", "U", "1 2 3 4"),
            template("Darlington sink", "U", "5 6 3 4"),
            template("Relay NO", "K", "1 2 3 4"),
            template("Load", "J", "1 2"),
            template("Load", "J2", "1 2"),
        ],
        sources: vec![
            Source {
                positive: "VCC".into(),
                dc: 5.,
                ..Default::default()
            },
            Source {
                positive: "EN".into(),
                pattern: "01110".into(),
                ..Default::default()
            },
            Source {
                positive: "EN2".into(),
                pattern: "00110".into(),
                ..Default::default()
            },
            Source {
                positive: "LINE".into(),
                sine: true,
                high: 34.,
                period: 1. / 60.,
                ..Default::default()
            },
        ],
        currents: vec![PinProbe {
            reference: "U".into(),
            pin: "3".into(),
        }],
        differential: vec![["LOAD".into(), "GND".into()]],
        analysis: Analysis::Transient,
        stop: 0.06,
        step: 2e-5,
        ..Default::default()
    };
    let plot = prepare(&parts, &s).unwrap().run().unwrap();
    let value = |label: &str, at: f64| {
        plot.traces
            .iter()
            .find(|t| t.label == label)
            .unwrap()
            .values[plot.axis.partition_point(|t| *t < at)]
    };
    assert!(value("LOAD − GND [V]", 0.005).abs() < 0.001);
    assert!(value("LOAD − GND [V]", 0.021) > 33.);
    assert!(value("LOAD − GND [V]", 0.051).abs() < 0.001);
    assert!((value("I(U-3) [A]", 0.03) + 5. / 73. + 5. / 250. + 6.6 / 2700.).abs() < 1e-5);
    // Disable each input separately, allowing the coil to settle.
    for (i, current) in [(1, 5. / 250.), (2, 5. / 73.)] {
        let mut one = s.clone();
        one.sources[i].pattern = "0".into();
        let plot = prepare(&parts, &one).unwrap().run().unwrap();
        let trace = plot
            .traces
            .iter()
            .find(|t| t.label == "I(U-3) [A]")
            .unwrap();
        let measured = trace.values[plot.axis.partition_point(|t| *t < 0.03)];
        assert!((measured + current + 3.3 / 2700.).abs() < 1e-5);
    }
    let mut copy = s.parts[0].clone();
    let Model::Spice(m) = &mut copy.model else {
        panic!()
    };
    m.pins.swap(0, 1);
    s.parts.push(copy);
    assert!(prepare(&parts, &s).is_err());
}
#[test]
#[ignore = "requires ngspice"]
fn current_switch_and_behavioral_sources_run() {
    for (model, expected) in [("Optotriac approximation", 5.), ("Comparator", 3.3)] {
        let parts: Catalog = [
            ("U".into(), numbered(&["IN", "GND", "OUT", "GND"])),
            (
                "R".into(),
                Part {
                    value: "1k".into(),
                    ..numbered(&["VCC", "OUT"])
                },
            ),
        ]
        .into();
        let mut s = Setup {
            parts: vec![
                template(model, "U", "1 2 3 4"),
                Binding::suggest("R", &parts["R"]).unwrap(),
            ],
            sources: vec![
                Source {
                    positive: "IN".into(),
                    current: model.starts_with("Opto"),
                    dc: if model.starts_with("Opto") {
                        -0.001
                    } else {
                        1.
                    },
                    ..Default::default()
                },
                Source {
                    positive: "VCC".into(),
                    dc: 5.,
                    ..Default::default()
                },
            ],
            probes: vec!["OUT".into()],
            ..Default::default()
        };
        let read = |s: &Setup| {
            prepare(&parts, s)
                .unwrap()
                .run()
                .unwrap()
                .traces
                .into_iter()
                .find(|t| t.label == "OUT [V]")
                .unwrap()
                .values[0]
        };
        assert!((read(&s) - expected).abs() < 0.1);
        if model.starts_with("Opto") {
            s.sources[0].dc = -0.01;
            assert!(read(&s) < 0.06);
        }
    }
}

#[test]
#[ignore = "requires ngspice"]
fn sweep_checks_limits_and_temperature_and_is_reproducible() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let s = load(&root.join("simulation/power-io-sweep.edasim")).unwrap();
    let p = prepare(&catalog(&state), &s).unwrap().run().unwrap();
    assert_eq!(
        p.passes().map(Plot::passed).collect::<Vec<_>>(),
        [false, true, true, true, false]
    );
    assert!((p.more[3].readings[0].maximum - 1.375).abs() < 1e-8);
    let (c, mut s) = rc();
    s.sweep = Some(analysis::Sweep::default());
    let d = prepare(&c, &s).unwrap();
    assert!(d.text.contains(".temp 0\n"));
    let p = d.run().unwrap();
    assert_eq!(p.more[2].varied["°C"], 75.);
    s.analysis = Analysis::Transient;
    s.sweep = Some(analysis::Sweep {
        target: "All passives".into(),
        monte_carlo: true,
        runs: 4,
        ..Default::default()
    });
    let run = || prepare(&c, &s).unwrap().run().unwrap();
    let a = run();
    let b = run();
    for (x, y) in a.passes().zip(b.passes()) {
        assert_eq!(x.varied, y.varied);
        assert!((950.0..1050.).contains(&x.varied["R1"]));
        assert!((0.95e-6..1.05e-6).contains(&x.varied["C1"]));
    }
    assert_ne!(a.varied, a.more[0].varied);
    s.sweep.as_mut().unwrap().runs = 65;
    assert!(prepare(&c, &s).is_err());
}

#[test]
#[ignore = "requires ngspice"]
fn logic_gates_follow_parallel_bus_truth_tables() {
    let parts: Catalog = [("U".into(), numbered(&["A", "B", "Y", "VCC", "GND"]))].into();
    let mut s = Setup {
        sources: vec![Source {
            positive: "VCC".into(),
            dc: 3.3,
            ..Default::default()
        }],
        buses: vec![digital::Bus {
            nets: vec!["A".into(), "B".into()],
            reference: "GND".into(),
            low: 0.,
            high: 3.3,
            period: 0.001,
            words: "00 01 10 11".into(),
        }],
        probes: vec!["Y".into()],
        analysis: Analysis::Transient,
        step: 0.00001,
        stop: 0.004,
        ..Default::default()
    };
    for (gate, truth) in [
        ("AND", "0001"),
        ("OR", "0111"),
        ("NAND", "1110"),
        ("NOR", "1000"),
        ("XOR", "0110"),
        ("XNOR", "1001"),
    ] {
        s.parts = vec![template(gate, "U", "1 2 3 4 5")];
        let p = prepare(&parts, &s).unwrap().run().unwrap();
        let trace = p.traces.iter().find(|t| t.label == "Y [V]").unwrap();
        for (i, bit) in truth.bytes().enumerate() {
            let y = trace.values[p.axis.partition_point(|x| *x < (i as f64 + 0.5) * 0.001)];
            assert!(
                (y - f64::from(bit - b'0') * 3.3).abs() < 0.01,
                "{gate} word {i} output {y}"
            );
        }
    }
    s.buses[0].words = "01 1".into();
    assert!(prepare(&parts, &s).is_err());
    s.buses[0].words = "01".into();
    s.buses[0].nets[1] = "A".into();
    assert!(prepare(&parts, &s).is_err());
}
#[test]
#[ignore = "requires ngspice"]
fn power_io_buffer_propagates_bits_with_hysteresis() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let mut s = load(&root.join("simulation/power-io-logic.edasim")).unwrap();
    let run = |setup: &Setup| prepare(&catalog(&state), setup).unwrap().run().unwrap();
    let p = run(&s);
    assert!(p.passed());
    let output = |plot: &Plot, at: f64| {
        plot.traces
            .iter()
            .find(|t| t.label == "IO_OUT [V]")
            .unwrap()
            .values[plot.axis.partition_point(|t| *t < at)]
    };
    for (i, b) in s.sources[1].pattern.bytes().enumerate() {
        assert!((output(&p, (i as f64 + 0.5) * 0.001) - f64::from(b - b'0') * 5.).abs() < 0.01);
    }
    s.sources[1].pattern.clear();
    s.sources[1].sine = true;
    s.sources[1].period = 0.004;
    s.sources[1].dc = 2.;
    s.sources[1].high = 2.;
    let p = run(&s);
    assert!(output(&p, 0.002) > 4.9);
    assert!(output(&p, 0.004) < 0.1);
}

#[test]
fn analysis_fields_sources_and_failed_save() {
    for (raw, expected) in [
        ("60u", 6e-5),
        ("100n", 1e-7),
        ("100M", 0.1),
        ("1meg", 1e6),
        ("1e-3", 0.001),
    ] {
        assert!((spice::analysis_number(raw).unwrap() / expected - 1.).abs() < 1e-14);
    }
    for bad in ["1ns", "abc", "1e999", "1.2.3", "2e-", "NaN"] {
        assert!(spice::analysis_number(bad).is_err());
    }
    let (c, mut s) = rc();
    let mut second = s.sources[0].clone();
    second.enabled = false;
    s.sources.insert(0, second);
    let text = prepare(&c, &s).unwrap().text;
    assert!(text.contains("\nV1 ") && !text.contains("\nV0 "));
    s.sources[0].enabled = true;
    assert!(prepare(&c, &s).is_err());
    s.sources[0].current = true;
    assert!(prepare(&c, &s).unwrap().text.contains("\nI0 "));
    s.sources[0].enabled = false;
    s.sources[1].ac = 0.;
    s.analysis = Analysis::Ac;
    assert!(prepare(&c, &s).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.edasim");
    save(&path, &s).unwrap();
    let mut invalid = s.clone();
    invalid.step = f64::NAN;
    assert!(save(&path, &invalid).is_err());
    assert_eq!(load(&path).unwrap(), s);
}

#[test]
#[ignore = "requires ngspice"]
fn revised_divider_and_subdecade() {
    let (mut c, mut s) = rc();
    c.get_mut("R1").unwrap().value = "3k".into();
    c.get_mut("C1").unwrap().value = "1k".into();
    s.parts[0].model = Model::Resistor;
    s.sources[0].dc = 4.;
    for (expected_v, expected_i) in [(1., -0.001), (2., -0.002)] {
        let p = prepare(&c, &s).unwrap().run().unwrap();
        let read = |name| p.traces.iter().find(|t| t.label == name).unwrap().values[0];
        assert!((read("OUT [V]") - expected_v).abs() < 1e-9);
        assert!((read("I(V1) [A]") - expected_i).abs() < 1e-9);
        let b = &mut s.parts[1];
        std::mem::swap(&mut b.positive, &mut b.negative);
        c.get_mut("R1").unwrap().value = "1k".into();
    }
    s.analysis = Analysis::Ac;
    s.start_hz = 10.;
    s.end_hz = 50.;
    s.per_decade = 10;
    let p = prepare(&c, &s).unwrap().run().unwrap();
    assert_eq!(p.axis.len(), 7);
    assert!((p.axis[6] - 39.810717).abs() < 1e-5);
}

#[test]
fn ideal_drive_cycle_fails_verification_even_when_voltages_sum_to_zero() {
    let (c, mut s) = rc();
    let source = |p: &str, n: &str, dc: f64| Source {
        positive: p.into(),
        negative: n.into(),
        dc,
        ..Default::default()
    };
    s.sources = vec![
        source("OUT", "GND", 0.),
        source("IN", "OUT", 3.),
        source("IN", "GND", 4.),
    ];
    assert!(prepare(&c, &s).unwrap_err().to_string().contains("loop"));
    s.sources[2].dc = 3.;
    assert!(prepare(&c, &s).is_err());
    s.sources[2].enabled = false;
    assert!(prepare(&c, &s).is_ok());
    s.sources[2].enabled = true;
    s.sources[2].current = true;
    assert!(prepare(&c, &s).is_ok());
}

#[test]
#[ignore = "requires ngspice"]
fn probe_divider_polarity_and_disabled_auxiliary_voltage() {
    let (mut c, mut s) = rc();
    c.get_mut("R1").unwrap().value = "3k".into();
    c.get_mut("C1").unwrap().value = "1k".into();
    s.parts
        .iter_mut()
        .find(|b| b.reference == "C1")
        .unwrap()
        .model = Model::Resistor;
    s.sources[0].dc = 4.;
    let read = |plot: &Plot, label: &str| {
        plot.traces
            .iter()
            .find(|t| t.label == label)
            .unwrap()
            .values[0]
    };
    let baseline = prepare(&c, &s).unwrap().run().unwrap();
    for (reference, pin) in [("R1", "1"), ("R1", "2"), ("C1", "2")] {
        s.currents.push(PinProbe {
            reference: reference.into(),
            pin: pin.into(),
        });
    }
    let p = prepare(&c, &s).unwrap().run().unwrap();
    assert!((read(&p, "OUT [V]") - read(&baseline, "OUT [V]")).abs() < 1e-12);
    for (label, expected) in [
        ("OUT [V]", 1.),
        ("I(R1-1) [A]", 0.001),
        ("I(R1-2) [A]", -0.001),
        ("P(R1-1) [W]", 0.004),
        ("P(R1-2) [W]", -0.001),
        ("I(C1-2) [A]", -0.001),
        ("P(C1-2) [W]", 0.),
    ] {
        assert!((read(&p, label) - expected).abs() < 1e-12, "{label}");
    }
    s.disabled_probes
        .extend(["OUT [V]".into(), "I(R1-1) [A]".into()]);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("probe.edasim");
    save(&file, &s).unwrap();
    let reopened = load(&file).unwrap();
    assert_eq!(s, reopened);
    let p = prepare(&c, &reopened).unwrap().run().unwrap();
    assert!(
        p.traces
            .iter()
            .all(|t| !s.disabled_probes.contains(&t.label) && t.label != "P(R1-1) [W]")
    );
    assert!((read(&p, "P(R1-2) [W]") + 0.001).abs() < 1e-12);
}

#[test]
fn probe_sensor_limit_counts_shared_auxiliary_nodes_once() {
    let (mut c, mut s) = rc();
    for n in 0..30 {
        let reference = format!("R{}", n + 2);
        c.insert(reference.clone(), c["R1"].clone());
        s.parts
            .push(Binding::suggest(&reference, &c[&reference]).unwrap());
        s.currents.push(PinProbe {
            reference,
            pin: "2".into(),
        });
    }
    // 30 sensors + one shared OUT voltage + one supply branch.
    let deck = prepare(&c, &s).unwrap();
    assert_eq!(
        deck.text.lines().filter(|l| l.starts_with("Vs")).count(),
        30
    );
    s.currents.push(PinProbe {
        reference: "R1".into(),
        pin: "2".into(),
    });
    assert!(prepare(&c, &s).unwrap_err().to_string().contains("1–32"));
}

#[test]
fn duplicate_designators_cannot_redirect_a_pin_sensor() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let mut setup = load(&root.join("simulation/power-io-bypass.edasim")).unwrap();
    let mut anchor = None;
    for c in &mut state.schematic.components {
        if c.designator == "C2" {
            anchor = Some(c.id);
        }
        if matches!(c.designator.as_str(), "C1" | "C2") {
            c.designator = "C?".into();
        }
    }
    let anchor = anchor.unwrap();
    setup.parts[1].reference = "C?".into();
    let pin = PinProbe {
        reference: "C?".into(),
        pin: "1".into(),
    };
    setup.current_anchors.insert(pin.label(), anchor);
    setup.currents.push(pin.clone());
    let (parts, targets) = schematic_targets(&state);
    assert!(!parts.contains_key("C?"));
    assert!(!targets.current_at(&setup, &pin, anchor));
    assert!(
        targets
            .prepare(&parts, &setup)
            .unwrap_err()
            .to_string()
            .contains("Ambiguous designator")
    );
    assert!(prepare(&parts, &setup).is_err());
    // A second unit from the same physical package is not a duplicate.
    let mut unit = state
        .schematic
        .components
        .iter()
        .find(|c| c.id == anchor)
        .unwrap()
        .clone();
    state
        .schematic
        .components
        .retain(|c| c.id == anchor || c.designator != "C?");
    unit.package_id = Some(anchor);
    unit.id = eda_model::Id::new_v4();
    state.schematic.components.push(unit);
    let (parts, targets) = schematic_targets(&state);
    assert_eq!(parts["C?"].pins["1"], "+5V");
    assert!(targets.current_at(&setup, &pin, anchor));
}

#[test]
fn model_scope_and_partial_mappings_require_connected_unique_pins() {
    let (mut c, mut s) = divider();
    let Model::Spice(a) = &mut s.parts[0].model else {
        panic!()
    };
    a.asset.pin_hints.insert("HI".into(), "2".into());
    let part = c.get_mut("U1").unwrap();
    let mut m = spice::Assignment::suggest(a.asset.clone(), part).unwrap();
    assert_eq!(m.pins, ["2", "", "3"]);
    m.pins.swap(0, 1);
    m.pins[0] = "1".into();
    let def = spice::definition(&m.asset).unwrap();
    assert_eq!(m.mapping_warnings(&def).len(), 1);
    let mut asset = m.asset.clone();
    asset.contents.push(' ');
    assert!(spice::definition(&asset).is_err());
    part.pins.remove("2");
    assert!(
        prepare(&c, &s)
            .unwrap_err()
            .to_string()
            .contains("no compiled net")
    );
    for source in [
        ".model A D\n.model a D".to_string(),
        (0..65).map(|i| format!(".model D{i} D\n")).collect(),
        format!("*{}\n.model D D", " ".repeat(spice::LIMIT)),
        format!(
            "*{}\n{}",
            " ".repeat(40000),
            (0..64)
                .map(|i| format!(".model D{i} D\n"))
                .collect::<String>()
        ),
    ] {
        assert!(spice::discover("bad.lib", &source).is_err());
    }
}

#[test]
#[ignore = "requires ngspice"]
fn dc_reference_identity_and_boundary() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let parts = catalog(&state);
    let mut s = load(&root.join("simulation/power-io-divider.edasim")).unwrap();
    s.dc_checks[0].expected = 1.5;
    s.dc_checks[0].tolerance = 0.25;
    s.dc_checks.push(DcCheck {
        trace: "I(J3-2) [A]".into(),
        expected: -0.00125,
        tolerance: 1e-9,
        source: "5 V / 4 kΩ return".into(),
    });
    let run = |s: &Setup| prepare(&parts, s).unwrap().run().unwrap();
    let result = run(&s);
    assert_eq!(result.comparisons.len(), 2);
    assert!(result.comparisons.iter().all(|x| x.passed));
    s.dc_checks[0].tolerance = 0.249;
    assert!(!run(&s).comparisons[0].passed);
    s.analysis = Analysis::Transient;
    assert!(run(&s).comparisons.is_empty());
    s.analysis = Analysis::OperatingPoint;
    s.disabled_probes.insert("IO_IN [V]".into());
    assert!(prepare(&parts, &s).is_err());
    s.disabled_probes.clear();
    s.currents.clear();
    assert!(prepare(&parts, &s).is_err());
    s.dc_checks.pop();
    for bad in [f64::NAN, -1., f64::INFINITY] {
        s.dc_checks[0].tolerance = bad;
        assert!(prepare(&parts, &s).is_err());
    }
    s.dc_checks[0].tolerance = 1.;
    s.dc_checks.resize(33, s.dc_checks[0].clone());
    assert!(prepare(&parts, &s).is_err());
}

#[test]
#[ignore = "requires ngspice"]
fn analog_template_operating_points() {
    // The remaining analog templates are exercised by the switched-load
    // and current-switch tests. Drive high into a 1k test load or pull-up.
    for (model, terminals, nets, bias, input, expected) in [
        (
            "Analog switch",
            "A B CTRL REF",
            "VCC OUT IN GND",
            "GND",
            3.3,
            5. / 1.001,
        ),
        (
            "Optocoupler",
            "A K C E",
            "IN GND OUT GND",
            "VCC",
            -0.002,
            4.,
        ),
        (
            "Op amp",
            "PLUS MINUS OUT REF",
            "IN GND OUT GND",
            "GND",
            1.,
            12. / 1.01,
        ),
        (
            "Linear regulator",
            "IN OUT REF",
            "IN OUT GND",
            "GND",
            5.,
            3.3,
        ),
        ("Transformer", "P N S T", "IN GND OUT GND", "GND", 1., 2.),
        ("NMOS", "D G S", "OUT IN GND", "VCC", 5., 0.014),
        ("PMOS", "D G S", "OUT IN VCC", "GND", 0., 4.986),
    ] {
        let nodes = nets.split_whitespace().collect::<Vec<_>>();
        let parts: Catalog = [
            ("U".into(), numbered(&nodes)),
            (
                "R".into(),
                Part {
                    value: "1k".into(),
                    ..numbered(&[bias, "OUT"])
                },
            ),
        ]
        .into();
        let pins = (1..=nodes.len())
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let b = template(model, "U", &pins);
        let Model::Spice(m) = &b.model else { panic!() };
        assert_eq!(
            spice::definition(&m.asset).unwrap().terminals.join(" "),
            terminals
        );
        let mut s = Setup {
            parts: vec![b, Binding::suggest("R", &parts["R"]).unwrap()],
            sources: vec![Source {
                positive: "IN".into(),
                dc: input,
                current: model == "Optocoupler",
                ..Default::default()
            }],
            probes: vec!["OUT".into()],
            ..Default::default()
        };
        if bias == "VCC" || nodes.contains(&"VCC") {
            s.sources.push(Source {
                positive: "VCC".into(),
                dc: 5.,
                ..Default::default()
            });
        }
        let plot = prepare(&parts, &s)
            .and_then(|deck| deck.run())
            .unwrap_or_else(|e| panic!("{model}: {e:#}"));
        let v = plot
            .traces
            .iter()
            .find(|t| t.label == "OUT [V]")
            .unwrap()
            .values[0];
        assert!((v - expected).abs() < 0.01, "{model} {v}");
    }
}

#[test]
fn pattern_ranges_and_transition() {
    let (c, mut s) = rc();
    s.analysis = Analysis::Transient;
    s.sources[0].dc = 0.;
    for bits in ["0", "1", &"1".repeat(256)] {
        s.sources[0].pattern = bits.into();
        prepare(&c, &s).unwrap();
    }
    for bits in ["10x", &"1".repeat(257)] {
        s.sources[0].pattern = bits.into();
        assert!(prepare(&c, &s).is_err());
    }
    s.sources[0].pattern = "01".into();
    s.sources[0].period = 1.;
    let deck = prepare(&c, &s).unwrap();
    assert!(
        deck.text.contains("PWL( 0e0 0e0 9.99e-1 0e0 1e0 1e0"),
        "{}",
        deck.text
    );
    s.sources[0].pulse = true;
    assert!(prepare(&c, &s).is_err());
    s.sources[0].pulse = false;
    s.sources[0].sine = true;
    assert!(prepare(&c, &s).is_err());
    s.sources[0].pattern.clear();
    s.sources[0].dc = f64::MAX;
    s.sources[0].high = f64::MAX;
    assert!(prepare(&c, &s).is_err());
}

#[test]
fn subcircuit_expansion_limits() {
    let hierarchy = |depth: usize| {
        let mut text = String::from(".subckt S0 A B\nR1 A B 1k\n.ends\n");
        for i in 1..=depth {
            text += &format!(".subckt S{i} A B\nX1 A B S{}\n.ends\n", i - 1);
        }
        text
    };
    spice::discover("depth", &hierarchy(12)).unwrap();
    assert!(spice::discover("depth", &hierarchy(13)).is_err());
    let parallel = |n: usize| {
        let mut text = format!("{CELL}\n.subckt TOP A B\n");
        for i in 0..n {
            text += &format!("X{i} A B CELL\n");
        }
        text + ".ends"
    };
    spice::discover("count", &parallel(510)).unwrap();
    assert!(spice::discover("count", &parallel(511)).is_err());
    assert!(spice::discover("size", &format!("{CELL}\n*{}", " ".repeat(256 * 1024))).is_err());
}

#[test]
#[ignore = "requires ngspice"]
fn behavioral_current_and_floating_domain() {
    let (mut parts, mut s) = divider();
    let Model::Spice(m) = &mut s.parts[0].model else {
        panic!()
    };
    m.asset = spice::discover(
        "current",
        ".subckt U H T L\nB1 L T I=V(H,L)/4000\nR1 T L 1K\n.ends",
    )
    .unwrap()
    .remove(0);
    assert!(prepare(&parts, &s).unwrap().run().unwrap().comparisons[0].passed);
    parts.insert("J".into(), numbered(&["A", "B"]));
    s.parts.push(template("Load", "J", "1 2"));
    s.sources.push(Source {
        positive: "A".into(),
        negative: "B".into(),
        dc: 2.,
        ..Default::default()
    });
    s.differential.push(["A".into(), "B".into()]);
    assert!(prepare(&parts, &s).is_err());
    parts.insert(
        "R".into(),
        Part {
            value: "1G".into(),
            ..numbered(&["B", "GND"])
        },
    );
    s.parts.push(Binding::suggest("R", &parts["R"]).unwrap());
    let plot = prepare(&parts, &s).unwrap().run().unwrap();
    let t = plot.traces.iter().find(|t| t.label == "A − B [V]").unwrap();
    assert!((t.values[0] - 2.).abs() < 1e-6);
}

#[test]
fn sweep_validates_whole_range_and_mode() {
    let (c, mut s) = rc();
    for (target, from, to, step) in [
        ("Temperature", 0., -273.15, -91.05),
        ("Part R1", 1., 0., -0.5),
        ("Source 1 DC", 0., 1., -1.),
        ("Source 1 DC", 0., 64., 1.),
        ("Source 1 DC", 0., 0., 1.),
        ("Source 1 DC", 0., 1., f64::NAN),
        ("Source 1 DC", 0., 1., 0.),
        ("Source 2 DC", 0., 1., 1.),
        ("All passives", 1., 2., 1.),
    ] {
        s.sweep = Some(analysis::Sweep {
            target: target.into(),
            from,
            to,
            step,
            ..Default::default()
        });
        assert!(prepare(&c, &s).is_err(), "{target} {from} {to} {step}");
    }
    for (target, runs, tolerance_pct) in [
        ("Part R1", 1, 5.),
        ("Part R1", 65, 5.),
        ("Part R1", 2, 100.),
        ("Part R1", 2, 0.),
        ("Temperature", 2, 5.),
        ("", 2, 5.),
    ] {
        s.sweep = Some(analysis::Sweep {
            target: target.into(),
            monte_carlo: true,
            runs,
            tolerance_pct,
            ..Default::default()
        });
        assert!(prepare(&c, &s).is_err());
    }
}

#[test]
#[ignore = "requires ngspice"]
fn sweep_passive_impedances_and_ac_magnitude() {
    for (target, model, value, from, step) in [
        ("R1", Model::Capacitor, "1u", 500., 500.),
        ("C1", Model::Capacitor, "1u", 0.5e-6, 0.5e-6),
        ("C1", Model::Inductor, "1H", 0.5, 0.5),
    ] {
        let (mut c, mut s) = rc();
        c.get_mut("C1").unwrap().value = value.into();
        s.parts
            .iter_mut()
            .find(|b| b.reference == "C1")
            .unwrap()
            .model = model.clone();
        s.sweep = Some(analysis::Sweep {
            target: format!("Part {target}"),
            from,
            to: from + 2. * step,
            step,
            ..Default::default()
        });
        s.analysis = Analysis::Ac;
        s.start_hz = 100.;
        s.end_hz = 1000.;
        s.limits.push(analysis::Limit {
            trace: "OUT [V]".into(),
            min: 0.,
            max: 1.,
        });
        let plot = prepare(&c, &s).unwrap().run().unwrap();
        for (i, p) in plot.passes().enumerate() {
            assert_eq!(p.varied[target], from + i as f64 * step);
            let r = p.varied.get("R1").copied().unwrap_or(1000.);
            let out = p.traces.iter().find(|t| t.label == "OUT [V]").unwrap();
            let mut lo = f64::INFINITY;
            let mut hi = 0f64;
            for ((hz, v), phase) in p.axis.iter().zip(&out.values).zip(&out.phase_deg) {
                let omega = std::f64::consts::TAU * hz;
                let ratio = if model == Model::Inductor {
                    -r / (omega * p.varied["C1"])
                } else {
                    omega * r * p.varied.get("C1").unwrap_or(&1e-6)
                };
                let expected = 1. / ratio.hypot(1.);
                assert!((v - expected).abs() < 1e-6);
                assert!((phase + ratio.atan().to_degrees()).abs() < 1e-4);
                lo = lo.min(expected);
                hi = hi.max(expected);
            }
            assert!(p.passed());
            assert!((p.readings[0].minimum - lo).abs() < 1e-6);
            assert!((p.readings[0].maximum - hi).abs() < 1e-6);
        }
    }
}

#[test]
#[ignore = "requires ngspice"]
fn sweep_negative_current_limits_and_independent_draws() {
    let (mut c, mut s) = rc();
    c.get_mut("C1").unwrap().value = "1k".into();
    for b in &mut s.parts {
        b.model = Model::Resistor;
    }
    s.sources[0].current = true;
    s.sources[0].dc = -0.001;
    s.probes.push("IN".into());
    s.sweep = Some(analysis::Sweep {
        target: "Source 1 DC".into(),
        from: -0.001,
        to: -0.003,
        step: -0.001,
        ..Default::default()
    });
    s.dc_checks.push(DcCheck {
        trace: "OUT [V]".into(),
        expected: 2.,
        tolerance: 0.01,
        source: "Ohm's law".into(),
    });
    for (trace, min, max) in [("OUT [V]", 1., 2.), ("IN [V]", 2., 4.)] {
        s.limits.push(analysis::Limit {
            trace: trace.into(),
            min,
            max,
        });
    }
    let run = |s: &Setup| prepare(&c, s).unwrap().run().unwrap();
    let plot = run(&s);
    assert_eq!(plot.passes().filter(|p| !p.passed()).count(), 2);
    for (i, p) in plot.passes().enumerate() {
        assert_eq!(p.comparisons[0].passed, i == 1);
        assert_eq!(
            p.readings.iter().filter(|r| !r.passed).count(),
            if i == 2 { 2 } else { 0 }
        );
        assert!((p.readings[0].minimum - (i + 1) as f64).abs() < 1e-9);
    }
    s.sweep = None;
    assert!(!run(&s).passed());
    s.limits[0].max = 0.;
    assert!(prepare(&c, &s).is_err());
    s.limits[0].max = 2.;
    s.disabled_probes.insert("IN [V]".into());
    assert!(prepare(&c, &s).is_err());
    s.disabled_probes.clear();
    for target in ["All passives", "Part R1", "Source 1 DC"] {
        s.sweep = Some(analysis::Sweep {
            target: target.into(),
            monte_carlo: true,
            runs: 3,
            ..Default::default()
        });
        let result = run(&s);
        for p in result.passes() {
            let r = p.varied.get("R1").copied().unwrap_or(1000.);
            let load = p.varied.get("C1").copied().unwrap_or(1000.);
            let amps = -p.varied.get("Source 1 DC").copied().unwrap_or(-0.001);
            assert!((950.0..=1050.).contains(&r) && (950.0..=1050.).contains(&load));
            assert!((0.00095..=0.00105).contains(&amps));
            if target == "All passives" {
                assert_ne!(r, load);
            }
            assert!((p.readings[0].minimum - amps * load).abs() < 1e-8);
            assert!((p.readings[1].maximum - amps * (load + r)).abs() < 1e-8);
        }
        s.sweep.as_mut().unwrap().seed += 1;
        assert_ne!(result.varied, run(&s).varied);
    }
}

#[test]
#[ignore = "requires ngspice"]
fn sweep_temperature_diode_keeps_model_nominal() {
    let (c, mut s) = rc();
    let asset = spice::discover(
        "temp.lib",
        ".MODEL DTEST D(IS=1e-12 N=1 EG=1.11 XTI=3 TNOM=20)\n",
    )
    .unwrap()
    .remove(0);
    let mut a = spice::Assignment::suggest(asset, &c["C1"]).unwrap();
    a.reviewed = true;
    s.parts.retain(|b| b.reference == "C1");
    s.parts[0].model = Model::Spice(Box::new(a));
    s.sources[0].positive = "OUT".into();
    s.sources[0].dc = 0.5;
    s.sweep = Some(analysis::Sweep {
        from: -20.,
        to: 40.,
        step: 20.,
        ..Default::default()
    });
    let plot = prepare(&c, &s).unwrap().run().unwrap();
    for (pass, temp) in plot.passes().zip([-20., 0., 20., 40.]) {
        assert_eq!(pass.varied["°C"], temp);
        let t = temp + 273.15;
        let nominal = 293.15;
        let vt = 8.61733e-5 * t;
        let saturation = 1e-12 * (t / nominal).powi(3) * (1.11 * (t / nominal - 1.) / vt).exp();
        let expected = saturation * (0.5 / vt).exp_m1();
        let amps = -pass
            .traces
            .iter()
            .find(|t| t.label == "I(V1) [A]")
            .unwrap()
            .values[0];
        assert!(
            (amps / expected - 1.).abs() < 0.001,
            "{temp}: {amps} vs {expected}"
        );
    }
}

#[test]
fn sweep_limit_roundtrips_exactly_in_file_and_json_arguments() {
    // Pass 46 of the seeded Power IO study. Rounding down by one ULP
    // would make an unchanged sample exceed its own inclusive bound.
    let watts = 0.0066763800661975604;
    let (_, mut setup) = rc();
    setup.limits.push(analysis::Limit {
        trace: "P(R1-1) [W]".into(),
        min: watts,
        max: watts,
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("limit.edasim");
    save(&path, &setup).unwrap();
    assert_eq!(load(&path).unwrap().limits, setup.limits);
    let json = serde_json::to_string(&setup).unwrap();
    let args: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        serde_json::from_value::<Setup>(args).unwrap().limits,
        setup.limits
    );
}

#[test]
#[ignore = "requires ngspice"]
fn sweep_saved_power_limit_includes_original_sample() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
            .unwrap();
    let parts = catalog(&state);
    let mut setup = load(&root.join("simulation/power-io-sweep.edasim")).unwrap();
    setup.currents[0].pin = "1".into();
    let sweep = setup.sweep.as_mut().unwrap();
    sweep.monte_carlo = true;
    sweep.runs = 48;
    setup.limits.clear();
    let run = |s: &Setup| prepare(&parts, s).unwrap().run().unwrap();
    let original = run(&setup);
    let power = original.more[44]
        .traces
        .iter()
        .find(|t| t.label == "P(J3-1) [W]")
        .unwrap();
    let watts = power.values[0];
    setup.limits.push(analysis::Limit {
        trace: power.label.clone(),
        min: watts,
        max: watts,
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("limit.edasim");
    save(&path, &setup).unwrap();
    let reopened = load(&path).unwrap();
    assert_eq!(reopened.limits, setup.limits);
    let repeated = run(&reopened);
    let reading = &repeated.more[44].readings[0];
    assert_eq!((reading.minimum, reading.maximum), (watts, watts));
    assert!(reading.passed);
    assert!(!repeated.readings[0].passed);
}

mod digital_drives {
    use super::*;

    fn voltage(net: &str, dc: f64) -> Source {
        Source {
            positive: net.into(),
            dc,
            ..Default::default()
        }
    }

    fn bus(lines: &[&str], words: &str) -> digital::Bus {
        digital::Bus {
            nets: lines.iter().map(|s| s.to_string()).collect(),
            reference: "GND".into(),
            low: 0.,
            high: 3.3,
            period: 0.001,
            words: words.into(),
        }
    }

    fn sample(plot: &Plot, name: &str, time: f64) -> f64 {
        let trace = plot.traces.iter().find(|t| t.label == name).unwrap();
        trace.values[plot.axis.partition_point(|v| *v < time)]
    }

    #[test]
    fn bus_bounds_include_disabled_slots_and_generated_targets() {
        let mut s = Setup {
            sources: vec![],
            ..Default::default()
        };
        let mut c = Catalog::new();
        let nets = (0..16).map(|i| format!("N{i}")).collect::<Vec<_>>();
        for name in &nets {
            c.insert(name.clone(), numbered(&[name, "GND"]));
            s.parts.push(template("Load", name, "1 2"));
        }
        let names = nets.iter().map(String::as_str).collect::<Vec<_>>();
        s.buses = vec![bus(&names, &("1010101010101010 ".repeat(256)))];
        prepare(&c, &s).unwrap();
        s.buses[0].words.push_str("1010101010101010");
        assert!(prepare(&c, &s).is_err());
        s.buses = names.chunks(2).map(|pair| bus(pair, "01")).collect();
        prepare(&c, &s).unwrap();
        s.buses[0].nets.pop();
        s.buses[0].words = "0".into();
        s.buses.push(bus(&["N1"], "1"));
        assert!(prepare(&c, &s).is_err());
        s.buses = vec![bus(&names[..7], "0000000"), bus(&names[7..14], "1111111")];
        s.sources = vec![
            voltage("N14", 1.),
            Source {
                enabled: false,
                ..voltage("N0", 0.)
            },
        ];
        prepare(&c, &s).unwrap();
        s.sources.push(voltage("N15", 1.));
        assert!(prepare(&c, &s).is_err());
        s.sources.pop();
        s.sweep = Some(analysis::Sweep {
            target: "Source 1 DC".into(),
            ..Default::default()
        });
        prepare(&c, &s).unwrap();
        s.sweep.as_mut().unwrap().target = "Source 3 DC".into();
        assert!(prepare(&c, &s).is_err());
        s.sweep = None;
        for words in ["", "0X", "01 1", "0 1", "11,00"] {
            assert!(bus(&["A", "B"], words).compile().is_err());
        }
        for (low, high, period) in [
            (1., 1., 1.),
            (2., 1., 1.),
            (f64::NAN, 1., 1.),
            (0., f64::INFINITY, 1.),
            (0., 1., 0.),
            (0., 1., 1e-320),
        ] {
            s.buses = vec![digital::Bus {
                low,
                high,
                period,
                ..bus(&["N0"], "1")
            }];
            assert!(prepare(&c, &s).is_err());
        }
    }

    #[test]
    #[ignore = "requires ngspice"]
    fn shifted_levels_clock_edges_and_dc() {
        let (parts, mut s) = rc();
        s.sources = vec![voltage("OUT", 1.)];
        s.buses = vec![digital::Bus {
            reference: "OUT".into(),
            low: 0.5,
            high: 2.5,
            ..bus(&["IN"], "1 0 0 1")
        }];
        s.differential = vec![["IN".into(), "OUT".into()]];
        let solve = |s: &Setup| prepare(&parts, s).unwrap().run().unwrap();
        let label = "IN − OUT [V]";
        assert!((sample(&solve(&s), label, 0.) - 0.5).abs() < 1e-6);
        s.analysis = Analysis::Ac;
        assert!(sample(&solve(&s), label, 0.).abs() < 1e-8);
        s.analysis = Analysis::Transient;
        s.step = 2e-7;
        s.stop = 0.005;
        let p = solve(&s);
        for (us, level) in [
            (0., 2.5),
            (998., 2.5),
            (1001., 0.5),
            (2001., 0.5),
            (2998., 0.5),
            (3001., 2.5),
            (4500., 2.5),
        ] {
            assert!((sample(&p, label, us * 1e-6) - level).abs() < 1e-6);
        }
        s.buses.clear();
        s.sources.push(Source {
            negative: "OUT".into(),
            high: 0.5,
            pulse: true,
            period: 0.001,
            ..voltage("IN", 2.5)
        });
        let p = solve(&s);
        for (us, level) in [
            (0., 2.5),
            (2., 0.5),
            (500., 0.5),
            (503., 2.5),
            (1002., 0.5),
            (1503., 2.5),
        ] {
            assert!((sample(&p, label, us * 1e-6) - level).abs() < 1e-6);
        }
    }

    #[test]
    #[ignore = "requires ngspice"]
    fn schmitt_remembers_both_directions() {
        let parts: Catalog = [
            ("U".into(), numbered(&["A", "Y", "VCC", "GND"])),
            ("R".into(), numbered(&["X", "GND"])),
        ]
        .into();
        let mut s = Setup {
            parts: vec![
                template("Schmitt buffer", "U", "1 2 3 4"),
                template("Load", "R", "1 2"),
            ],
            sources: vec![voltage("VCC", 3.3)],
            buses: vec![
                digital::Bus {
                    high: 2.,
                    ..bus(&["X"], "0 1 1 0 0")
                },
                digital::Bus {
                    high: 2.,
                    reference: "X".into(),
                    ..bus(&["A"], "0 0 1 1 0")
                },
            ],
            analysis: Analysis::Transient,
            step: 1e-5,
            stop: 0.005,
            probes: vec!["Y".into()],
            ..Default::default()
        };
        for (name, expected) in [
            ("Schmitt buffer", "00110"),
            ("Buffer", "01110"),
            ("Inverter", "10001"),
        ] {
            s.parts[0] = template(name, "U", "1 2 3 4");
            let p = prepare(&parts, &s).unwrap().run().unwrap();
            for (i, b) in expected.bytes().enumerate() {
                let got = sample(&p, "Y [V]", (i as f64 + 0.5) * 0.001);
                assert!(
                    (got - 3.3 * f64::from(b - b'0')).abs() < 0.01,
                    "{name} {i} {got}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires ngspice"]
    fn signed_drain_current_for_local_jfet_and_mos_body_bias() {
        let parts: Catalog = [("Q".into(), numbered(&["D", "G", "GND", "B"]))].into();
        for (prefix, sign) in [("N", 1.), ("P", -1.)] {
            let jfet = format!(".model F {prefix}JF(VTO=-2 BETA=1m)");
            let nested = format!(
                ".subckt INNER D G S\nJ1 D G S F\n{jfet}\n.ends\n.subckt OUTER D G S\nX1 D G S INNER\n.ends"
            );
            let mos = format!(".model F {prefix}MOS(LEVEL=1 VTO={sign} KP=1m GAMMA=0.5 PHI=1)");
            for (text, definition, gate, body, expected) in [
                (&jfet, "F", -1., None, 1e-3),
                (&nested, "OUTER", -1., None, 1e-3),
                (&mos, "F", 2., Some("3"), 0.5e-3),
                // Reverse bias of 3 V raises |Vth| by 0.5 * (sqrt(1+3)-1).
                (&mos, "F", 2., Some("4"), 0.125e-3),
            ] {
                let asset = spice::discover("fet.lib", text)
                    .unwrap()
                    .into_iter()
                    .find(|a| a.definition == definition)
                    .unwrap();
                let def = spice::definition(&asset).unwrap();
                let mut a = spice::Assignment::suggest(asset, &parts["Q"]).unwrap();
                a.reviewed = true;
                assert_eq!(def.is_mosfet(), body.is_some());
                let mut sources = vec![voltage("D", sign * 5.), voltage("G", sign * gate)];
                if let Some(pin) = body {
                    a.pins[3] = pin.into();
                    if pin == "4" {
                        sources.push(voltage("B", -sign * 3.));
                    }
                }
                let mut bad = a.pins.clone();
                bad[1] = "1".into();
                assert!(!def.valid_mapping(&bad));
                assert!(!def.valid_mapping(&a.pins[..2]));
                let setup = Setup {
                    parts: vec![Binding {
                        instance: Default::default(),
                        reference: "Q".into(),
                        positive: String::new(),
                        negative: String::new(),
                        model: Model::Spice(Box::new(a)),
                    }],
                    currents: vec![PinProbe {
                        reference: "Q".into(),
                        pin: "1".into(),
                    }],
                    sources,
                    ..Default::default()
                };
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("fet.edasim");
                save(&path, &setup).unwrap();
                let p = prepare(&parts, &load(&path).unwrap())
                    .unwrap()
                    .run()
                    .unwrap();
                let drain = sample(&p, "I(Q-1) [A]", 0.);
                assert!(
                    (drain - sign * expected).abs() < 1e-7,
                    "{text} {body:?}: {drain}"
                );
            }
            for bad in ["", ".model F D", ".model F NMOS"] {
                assert!(spice::discover("invalid.lib", &nested.replace(&jfet, bad)).is_err());
            }
        }
    }

    #[test]
    #[ignore = "requires ngspice"]
    fn shifted_buffer_load_halves_rail_and_output_time_constant() {
        let parts: Catalog = [
            ("U".into(), numbered(&["A", "Y", "VCC", "REF"])),
            ("R".into(), numbered(&["Y", "REF"])),
            ("R0".into(), numbered(&["REF", "GND"])),
        ]
        .into();
        let mut buffer = template("Buffer", "U", "1 2 3 4");
        let t = generic::LIBRARY
            .iter()
            .find(|t| t.name == "Buffer")
            .unwrap();
        let Model::Spice(m) = &mut buffer.model else {
            unreachable!()
        };
        m.asset = t.asset(&[1.65, 20., 240., 1e-9]).unwrap();
        let setup = Setup {
            parts: vec![
                buffer,
                template("Load", "R", "1 2"),
                template("Load", "R0", "1 2"),
            ],
            sources: vec![voltage("VCC", 4.3), voltage("REF", 1.)],
            buses: vec![digital::Bus {
                reference: "REF".into(),
                period: 1e-6,
                ..bus(&["A"], "0 1")
            }],
            analysis: Analysis::Transient,
            step: 2e-10,
            stop: 2e-6,
            differential: vec![["Y".into(), "REF".into()]],
            ..Default::default()
        };
        let p = prepare(&parts, &setup).unwrap().run().unwrap();
        // 240 Ω || 240 Ω into 1 nF. Count from the midpoint of the 1 ns edge.
        for (time, expected) in [
            (0., 0.),
            (999.5e-9 + 120e-9, 1.65 * (1. - (-1f64).exp())),
            (1.99e-6, 1.65),
        ] {
            let v = sample(&p, "Y − REF [V]", time);
            assert!((v - expected).abs() < 0.01, "{time} {v}");
        }
    }
}

const PAIR: &str = ".subckt PAIR IN OUT REF PARAMS: R=1k HALF={R/2}\nR1 IN M {HALF}\nR2 M OUT {HALF}\nR3 OUT REF 1k\n.ends PAIR\n.model STUB D (IS=1p)\n";
fn setting(name: &str, value: &str) -> spice::Setting {
    spice::Setting {
        name: name.into(),
        value: value.into(),
        show: false,
    }
}
#[test]
fn model_instances_overlay_dependent_defaults_and_inheritance() {
    let a = spice::discover("test.lib", PAIR).unwrap().remove(0);
    let def = spice::configured(&a, &[setting("r", "3k")]).unwrap();
    assert_eq!(def.parameters[1].expression, "{R/2}");
    assert_eq!(def.parameters[1].value, 1500.);
    assert_eq!(
        spice::configured(&a, &[setting("R", "")])
            .unwrap()
            .parameters[1]
            .value,
        500.
    );
    for values in [
        vec![setting("R", "2k"), setting("r", "1k")],
        vec![setting("foo", "2k")],
        vec![setting("HALF", "NaN")],
        vec![setting("R", "0")],
        vec![setting("R", "{R}")],
        vec![setting("R", "1kOhm")],
        vec![setting("R", "1e-900")],
    ] {
        assert!(spice::configured(&a, &values).is_err());
    }
    let diode = spice::discover(
        "test.lib",
        ".model BASE D(IS=1p N=1)\n.model CHILD AKO:BASE N=1.2",
    )
    .unwrap()
    .remove(1);
    let d = spice::configured(&diode, &[setting("IS", "100p")]).unwrap();
    assert_eq!(d.parameters[0].value, 1e-10);
    assert_eq!(d.parameters[1].value, 1.2);
    assert!(spice::configured(&diode, &[setting("N", "-1")]).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("child.lib");
    assert!(spice::save_revision(&a, ".control", &path).is_err());
    assert!(!path.exists());
    let child = spice::save_revision(&a, &PAIR.replace("1k HALF", "3k HALF"), &path).unwrap();
    assert_eq!(child.len(), 2);
    assert!(child[0].contents.contains(&a.sha256));
    assert_ne!(child[0].sha256, a.sha256);
    assert_eq!(
        spice::definition(&child[0]).unwrap().parameters[1].value,
        1500.
    );
    assert!(spice::save_revision(&a, PAIR, &path).is_err());
    assert_eq!(child, spice::read(&path).unwrap());
    assert_eq!(a.contents, PAIR);
}

#[test]
#[ignore = "requires ngspice"]
fn model_instances_share_one_physical_sensor() {
    let part = Part {
        value: "test".into(),
        pins: [
            ("14".into(), "VCC".into()),
            ("1".into(), "A".into()),
            ("4".into(), "B".into()),
            ("7".into(), "GND".into()),
        ]
        .into(),
    };
    let catalog: Catalog = [("U1".into(), part)].into();
    let mut setup = Setup {
        sources: vec![Source {
            positive: "VCC".into(),
            dc: 5.,
            ..Default::default()
        }],
        probes: vec!["A".into(), "B".into()],
        currents: vec![PinProbe {
            reference: "U1".into(),
            pin: "7".into(),
        }],
        ..Default::default()
    };
    for (unit, pin) in [(1, "1"), (2, "4")] {
        setup.parts.push(Binding {
            instance: Instance {
                unit: Some(unit),
                ..Default::default()
            },
            reference: "U1".into(),
            positive: String::new(),
            negative: String::new(),
            model: Model::Spice(Box::new(spice::Assignment {
                asset: spice::discover("test.lib", PAIR).unwrap().remove(0),
                pins: ["14", pin, "7"].map(String::from).to_vec(),
                reviewed: true,
            })),
        });
    }
    let check = |s: &Setup, a: f64, b: Option<f64>, i: f64| {
        let deck = prepare(&catalog, s).unwrap();
        assert_eq!(deck.text.lines().filter(|l| l.starts_with("Vs")).count(), 1);
        let plot = deck.run().unwrap();
        let value = |name| plot.traces.iter().find(|t| t.label == name).unwrap().values[0];
        assert!((value("A [V]") - a).abs() < 1e-5);
        if let Some(b) = b {
            assert!((value("B [V]") - b).abs() < 1e-5);
        }
        assert!((value("I(U1-7) [A]") - i).abs() < 1e-7);
    };
    check(&setup, 2.5, Some(2.5), -0.005);
    setup.parts[1].instance.excluded = true;
    assert!(prepare(&catalog, &setup).is_err());
    setup.probes.pop();
    check(&setup, 2.5, None, -0.0025);
    setup.parts[1].instance.excluded = false;
    setup.probes.push("B".into());
    setup.parts[0].instance.parameters.push(setting("R", "3k"));
    check(&setup, 1.25, Some(2.5), -0.00375);
    setup.parts[0].instance = Instance {
        package: true,
        ..Default::default()
    };
    assert!(prepare(&catalog, &setup).is_err());
    setup.parts.pop();
    setup.parts[0].model = Model::Spice(Box::new(spice::Assignment {
        asset: spice::discover(
            "wrapper.lib",
            ".subckt BOTH P A B G\nR1 P A 1k\nR2 A G 1k\nR3 P B 3k\nR4 B G 1k\n.ends",
        )
        .unwrap()
        .remove(0),
        pins: ["14", "1", "4", "7"].map(String::from).to_vec(),
        reviewed: true,
    }));
    check(&setup, 2.5, Some(1.25), -0.00375);
}

#[test]
#[ignore = "requires ngspice"]
fn model_instances_diode_overlay_matches_independent_flat_control() {
    let (catalog, targets) = schematic_targets(
        &eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap(),
    );
    let run = |text: &str, parameters: Vec<spice::Setting>| {
        let asset = spice::discover("test.lib", text).unwrap().pop().unwrap();
        let mut b = Binding {
            instance: Instance {
                parameters,
                ..Default::default()
            },
            reference: "D2".into(),
            positive: String::new(),
            negative: String::new(),
            model: Model::Spice(Box::new(spice::Assignment {
                asset,
                pins: vec!["2".into(), "1".into()],
                reviewed: true,
            })),
        };
        targets.track(&mut b);
        let setup = Setup {
            parts: vec![b],
            sources: vec![Source {
                positive: "GND".into(),
                negative: "LED_A".into(),
                dc: 0.001,
                current: true,
                ..Default::default()
            }],
            probes: vec!["LED_A".into()],
            ..Default::default()
        };
        targets
            .prepare(&catalog, &setup)
            .unwrap()
            .run()
            .unwrap()
            .traces[0]
            .values[0]
    };
    let source = ".param S=1p\n.model BASE D(IS={S} N=1)\n.model CHILD AKO:BASE N=1.2";
    let d = spice::discover("test.lib", source).unwrap().pop().unwrap();
    assert_eq!(
        spice::definition(&d).unwrap().parameters[0].expression,
        "{S}"
    );
    let child = run(source, vec![setting("IS", "100p")]);
    let flat = run(".model FLAT D(IS=1e-10 N=1.2)", vec![]);
    assert!((child - flat).abs() < 0.001 && (child - 0.500273).abs() < 0.001);
}

#[test]
#[ignore = "requires ngspice"]
fn independent_pin_power_and_operating_annotations() {
    let (mut c, mut s) = rc();
    c.get_mut("R1").unwrap().value = "3k".into();
    c.get_mut("C1").unwrap().value = "1k".into();
    s.parts
        .iter_mut()
        .find(|b| b.reference == "C1")
        .unwrap()
        .model = Model::Resistor;
    s.sources[0].dc = 4.;
    s.probes.clear();
    let solve = |s: &Setup| prepare(&c, s).unwrap().run().unwrap();
    let base = solve(&s);
    let op = base.operating.unwrap();
    assert_eq!(base.traces.len(), 1);
    for (actual, wanted) in [
        (op.volts["OUT"], 1.),
        (op.volts["GND"], 0.),
        (op.outward["I(R1-1) [A]"], -1e-3),
        (op.outward["I(R1-2) [A]"], 1e-3),
        (op.watts["R1"], 3e-3),
        (op.watts["C1"], 1e-3),
    ] {
        assert!((actual - wanted).abs() < 1e-12);
    }
    let pin = PinProbe {
        reference: "R1".into(),
        pin: "1".into(),
    };
    s.currents.push(pin.clone());
    for (mode, label, want) in [
        (PinMode::Power, pin.power_label(), 0.004),
        (PinMode::Current, pin.label(), 0.001),
    ] {
        s.pin_modes.insert(pin.label(), mode);
        let p = solve(&s);
        assert_eq!(p.traces.len(), 2);
        assert!(
            (p.traces.iter().find(|t| t.label == label).unwrap().values[0] - want).abs() < 1e-12
        );
    }
    s.pin_modes.insert(pin.label(), PinMode::Both);
    s.disabled_probes.insert(pin.label());
    let power = solve(&s);
    assert!(power.traces.iter().any(|t| t.label == pin.power_label()));
    assert!(!power.traces.iter().any(|t| t.label == pin.label()));
    s.disabled_probes.clear();
    s.analysis = Analysis::Transient;
    s.step = 1e-7;
    s.stop = 1.1e-3;
    s.sources[0].dc = 0.;
    s.sources[0].pulse = true;
    s.sources[0].high = 4.;
    s.sources[0].period = 0.002;
    s.probes.extend(["OUT".into(), "IN".into()]);
    for (part, pin) in [("R1", "2"), ("C1", "2")] {
        let p = PinProbe {
            reference: part.into(),
            pin: pin.into(),
        };
        s.pin_modes.insert(p.label(), PinMode::Both);
        s.currents.push(p);
    }
    let p = solve(&s);
    assert!(p.operating.is_none());
    let values = |label: &str| &p.traces.iter().find(|t| t.label == label).unwrap().values;
    for (i, &t) in p.axis.iter().enumerate() {
        let f = (t / 2e-6).min((0.001004 - t) / 2e-6).clamp(0., 1.);
        assert!((values("P(R1-1) [W]")[i] - f * f * 0.004).abs() < 1e-10);
        assert!((values("P(R1-2) [W]")[i] + f * f * 0.001).abs() < 1e-10);
        assert_eq!(
            values("P(R1-1) [W]")[i],
            values("I(R1-1) [A]")[i] * values("IN [V]")[i]
        );
        assert_eq!(values("P(C1-2) [W]")[i], 0.);
    }
    let i = p.axis.partition_point(|t| *t < 1e-6);
    let f = (1e-6 - p.axis[i - 1]) / (p.axis[i] - p.axis[i - 1]);
    let a = values("I(R1-1) [A]");
    let v = values("IN [V]");
    assert!(
        ((a[i - 1] + f * (a[i] - a[i - 1])) * (v[i - 1] + f * (v[i] - v[i - 1])) - 0.001).abs()
            < 1e-10
    );
    s.analysis = Analysis::Ac;
    assert!(
        prepare(&c, &s)
            .unwrap_err()
            .to_string()
            .contains("Instantaneous power")
    );
}

#[test]
#[ignore = "requires ngspice"]
fn complex_difference_is_signed_and_independently_disabled() {
    let (c, mut s) = rc();
    s.analysis = Analysis::Ac;
    s.sources.push(Source {
        positive: "OUT".into(),
        params: drives::Parameters {
            ac_phase: 90.,
            ..Default::default()
        },
        ..Default::default()
    });
    s.differential = vec![
        ["IN".into(), "OUT".into()],
        ["OUT".into(), "IN".into()],
        ["GND".into(), "OUT".into()],
    ];
    let run = |s: &Setup| prepare(&c, s).unwrap().run().unwrap();
    let p = run(&s);
    for (index, (mag, phi)) in [(2f64.sqrt(), -45.), (2f64.sqrt(), 135.), (1., -90.)]
        .into_iter()
        .enumerate()
    {
        let t = p
            .traces
            .iter()
            .find(|t| t.label == difference_label(&s.differential[index]))
            .unwrap();
        assert!(t.values.iter().all(|v| (v - mag).abs() < 1e-10));
        assert!(t.phase_deg.iter().all(|a| (a - phi).abs() < 1e-9));
    }
    let label = difference_label(&s.differential[0]);
    s.disabled_probes.insert(label.clone());
    assert!(run(&s).traces.iter().all(|t| t.label != label));
}
