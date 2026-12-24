use eda_engine::simulation::{drives::*, *};
fn bench() -> (Catalog, Setup) {
    let mut c = Catalog::new();
    for n in ["A", "B"] {
        c.insert(
            format!("R{n}"),
            Part {
                value: "1k".into(),
                pins: [("1".into(), n.into()), ("2".into(), "GND".into())].into(),
            },
        );
    }
    let s = Setup {
        parts: c
            .iter()
            .map(|(n, p)| Binding::suggest(n, p).unwrap())
            .collect(),
        sources: vec![Source {
            positive: "A".into(),
            dc: 1.,
            period: 0.004,
            high: 4.,
            ..Default::default()
        }],
        probes: vec!["A".into(), "B".into()],
        stop: 0.008,
        step: 1e-5,
        ..Default::default()
    };
    (c, s)
}
#[test]
fn bounded_snapshots_are_portable_and_units_are_fixed() {
    let (_, mut s) = bench();
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("data.csv");
    std::fs::write(&csv, "0,0\n0.001,4\n0.003,0\n").unwrap();
    let v = &mut s.sources[0];
    v.params.family = Family::File;
    v.params.path = csv.display().to_string();
    v.params.points = table(&snapshot(&csv).unwrap()).unwrap();
    let signal = v.signal();
    v.assign(&signal, "Ramp").unwrap();
    s.stimuli.insert("Ramp".into(), signal.clone());
    let file = dir.path().join("test.cfsim");
    save(&file, &s).unwrap();
    std::fs::remove_file(&csv).unwrap();
    assert!(snapshot(&csv).is_err());
    let loaded = load(&file).unwrap();
    assert_eq!(loaded, s);
    for (t, y) in [
        (0., 0.),
        (0.0005, 2.),
        (0.001, 4.),
        (0.002, 2.),
        (0.003, 0.),
        (0.004, 0.),
    ] {
        assert_eq!(loaded.sources[0].sample(t), y);
    }
    for text in [
        "1,0\n0,1",
        "0,1\n0,2",
        "0,0\n1,NaN",
        "-1,0\n0,0",
        "0,1,2\n1,0",
        "",
        "0,1\n1,inf",
    ] {
        assert!(table(text).is_err())
    }
    let mut current = Source {
        current: true,
        ..Default::default()
    };
    assert!(current.assign(&signal, "Ramp").is_err());
    s.stimuli.insert("ramp".into(), signal);
    assert!(s.check_drives().is_err());
    s.stimuli.clear();
    assert!(s.check_drives().is_err());
}
#[test]
fn digital_words_and_clock_phase() {
    let mut b = digital::Bus {
        nets: vec!["A".into(), "B".into()],
        reference: "GND".into(),
        low: 0.,
        high: 1.,
        period: 1.,
        words: "".into(),
    };
    b.import(" 01\n01\n10 \n").unwrap();
    for malformed in ["1", "01 01", "01\n\n10", "1Z", "X0", ""] {
        assert!(b.import(malformed).is_err());
    }
    let bits = b.compile().unwrap();
    for (t, y) in [(0.5, 0.), (1.5, 0.), (2.5, 1.), (20., 1.)] {
        assert_eq!(bits[0].sample(t), y);
        assert_eq!(bits[1].sample(t), 1. - y)
    }
    let mut s = clock();
    assert_eq!(s.sample(0.0015), 1.);
    assert_eq!(s.sample(0.0025), 4.);
    assert_eq!(s.sample(0.0035), 1.);
    s.params.phase = 360.;
    assert!(s.declaration().is_err());
    s.params.phase = 0.;
    s.params.width = Some(s.period);
    assert!(s.declaration().is_err());
}
fn clock() -> Source {
    let mut v = bench().1.sources.remove(0);
    v.pulse = true;
    v.params.delay = 0.001;
    v.params.phase = 90.;
    v.params.rise = Some(1e-5);
    v.params.fall = Some(1e-5);
    v.params.width = Some(0.001);
    v
}
#[test]
#[ignore = "requires ngspice"]
fn transient_declarations_match_preview_and_ac_phase() {
    let (c, mut s) = bench();
    s.analysis = Analysis::Transient;
    for k in 0..7 {
        let mut v = bench().1.sources.remove(0);
        match k {
            0 => v = clock(),
            1 => {
                v.sine = true;
                v.params.phase = 40.;
                v.params.delay = 1e-3;
                v.params.damping = 150.;
                v.params.offset = Some(0.2);
            }
            2 => {
                v.params.family = Family::Exponential;
                v.params.delay = 0.001;
                v.params.rise = Some(0.001);
                v.params.fall = Some(0.0005);
            }
            3 => {
                v.params.family = Family::Fm;
                v.params.index = 2.;
            }
            4 | 5 => {
                v.params.family = if k == 4 { Family::File } else { Family::Pwl };
                v.params.path = "absent.csv".into();
                v.params.points = table("0,0\n0.001,4\n0.003,0").unwrap();
            }
            _ => v.pattern = "001010".into(),
        }
        for current in [true, false] {
            v.current = current;
            s.sources[0] = v.clone();
            let plot = prepare(&c, &s).unwrap().run().unwrap();
            let t = plot.traces.iter().find(|t| t.label == "A [V]").unwrap();
            for (&x, &y) in plot.axis.iter().zip(&t.values) {
                let expected = v.sample(x);
                let y = if current { -0.001 * y } else { y };
                assert!(
                    (expected - y).abs() < 1e-5,
                    "k={k} at {x}, {expected} vs {y}"
                );
            }
        }
    }
    s.analysis = Analysis::Ac;
    s.sources[0].params.ac_phase = 33.;
    let plot = prepare(&c, &s).unwrap().run().unwrap();
    let t = plot.traces.iter().find(|t| t.label == "A [V]").unwrap();
    assert!((t.phase_deg[0] - 33.).abs() < 1e-5);
}
#[test]
#[ignore = "requires ngspice"]
fn controlled_polarity_and_gain() {
    for (current, control, expected) in [
        (false, Control::Voltage(["A".into(), "GND".into()]), 2.),
        (true, Control::Voltage(["A".into(), "GND".into()]), -2000.),
        (false, Control::Current("V1".into()), -0.002),
        (true, Control::Current("V1".into()), 2.),
    ] {
        let (c, mut s) = bench();
        let mut v = Source {
            positive: "B".into(),
            current,
            ..Default::default()
        };
        v.drive.control = Some(control);
        v.drive.gain = 2.;
        s.sources.push(v);
        let deck = prepare(&c, &s).unwrap();
        let plot = deck.run().unwrap_or_else(|e| panic!("{e:#} {}", deck.text));
        let t = plot.traces.iter().find(|t| t.label == "B [V]").unwrap();
        assert!((t.values[0] - expected).abs() < 1e-8);
    }
}

#[test]
fn voltage_control_cannot_sense_its_own_output_in_either_direction() {
    for current in [true, false] {
        for pair in [["A", "GND"], ["GND", "A"]] {
            let (catalog, mut setup) = bench();
            setup.sources[0].current = current;
            setup.sources[0].drive.control = Some(Control::Voltage(pair.map(str::to_string)));
            let error = prepare(&catalog, &setup).unwrap_err().to_string();
            assert!(error.contains("own output pair"), "{error}");
        }
    }
}
