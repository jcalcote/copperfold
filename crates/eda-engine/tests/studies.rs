use eda_engine::simulation::{expressions::*, measurements::*, studies::*, *};
use serde_json::json;
fn circuit() -> (Catalog, Setup) {
    let mut parts = Catalog::new();
    let mut setup = Setup {
        sources: vec![Source {
            positive: "IN".into(),
            dc: 1.,
            ..Default::default()
        }],
        probes: vec!["IN".into(), "OUT".into()],
        ..Default::default()
    };
    for (reference, model, value, a, b) in [
        ("R1", Model::Resistor, "1k", "IN", "OUT"),
        ("C2", Model::Capacitor, "100n", "OUT", "GND"),
    ] {
        parts.insert(
            reference.into(),
            Part {
                value: value.into(),
                pins: [("1".into(), a.into()), ("2".into(), b.into())].into(),
            },
        );
        setup.parts.push(Binding {
            reference: reference.into(),
            positive: "1".into(),
            negative: "2".into(),
            model,
            instance: Default::default(),
        });
    }
    (parts, setup)
}
fn trace<'a>(plot: &'a Plot, label: &str) -> &'a [f64] {
    &plot
        .traces
        .iter()
        .find(|t| t.label == label)
        .unwrap()
        .values
}
fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() < tolerance,
        "{actual} vs {expected}"
    );
}
#[test]
#[ignore = "requires ngspice"]
fn dc_family_and_shared_values() {
    let (p, mut s) = circuit();
    s.parts[1].model = Model::Resistor;
    s.advanced=serde_json::from_value(json!({"globals":[{"name":"pi","value":"1k"},{"name":"base","value":"{pi}"}],"values":{"R1":"{3*base}","C2":"{base}"}})).unwrap();
    for (v, i) in [("1k", -0.00025), ("2k", -0.000125)] {
        s.advanced.globals[0].value = v.into();
        let plot = prepare(&p, &s).unwrap().run().unwrap();
        close(trace(&plot, "OUT [V]")[0], 0.25, 1e-9);
        close(trace(&plot, "I(V1) [A]")[0], i, 1e-12);
    }
    s.advanced.globals[0].value = "1k".into();
    s.analysis = Analysis::DcSweep;
    s.dc=serde_json::from_value(json!([{"target":"Source 1 DC","from":4,"to":6,"step":1},{"target":"Part C2","from":1000,"to":3000,"step":2000}])).unwrap();
    let plot = prepare(&p, &s).unwrap().run().unwrap();
    assert_eq!(plot.axis, [4., 5., 6.]);
    for (curve, ratio) in plot.passes().zip([0.25, 0.5]) {
        for (&x, &y) in curve.axis.iter().zip(trace(curve, "OUT [V]")) {
            close(y, x * ratio, 1e-8);
        }
    }
    s.dc[1].enabled = false;
    s.dc[0].from = 6.;
    s.dc[0].to = 4.;
    s.dc[0].step = -0.75;
    assert_eq!(
        prepare(&p, &s).unwrap().run().unwrap().axis,
        [6., 5.25, 4.5]
    );
    for step in [0., 1., -0.001] {
        s.dc[0].step = step;
        assert!(prepare(&p, &s).is_err());
    }
    s.dc[0].step = -1.;
    s.dc.push(s.dc[0].clone());
    assert!(prepare(&p, &s).is_err());
    assert_eq!(p["C2"].value, "100n");
}
#[test]
#[ignore = "requires ngspice"]
fn initial_response_and_grid() {
    let (p, mut s) = circuit();
    s.analysis = Analysis::Transient;
    s.step = 1e-6;
    s.stop = 500e-6;
    s.advanced = serde_json::from_value(
        json!({"method":"Gear","max_step":"500n","temperature":"31","reltol":"1e-5","itl1":"250"}),
    )
    .unwrap();
    let deck = prepare(&p, &s).unwrap();
    for key in ["method=gear", ".temp 31", "itl1=250", "reltol=1e-5"] {
        assert!(deck.text.contains(key), "{key} {}", deck.text);
    }
    close(
        deck.text
            .lines()
            .find(|l| l.starts_with(".tran"))
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap()
            .parse()
            .unwrap(),
        5e-7,
        1e-20,
    );
    let plot = deck.run().unwrap();
    close(trace(&plot, "OUT [V]")[0], 1., 1e-8);
    s.use_ic = true;
    s.initial.insert("C2".into(), "0".into());
    let plot = prepare(&p, &s).unwrap().run().unwrap();
    let wave = Wave {
        name: "OUT".into(),
        x: plot.axis.clone(),
        y: trace(&plot, "OUT [V]").to_vec(),
        unit: "V".into(),
        physical: "V".into(),
        x_unit: "s".into(),
    };
    close(wave.sample(100e-6).unwrap(), 0.63212, 2e-5);
    close(wave.sample(500e-6).unwrap(), 0.99326, 2e-5);
    s.period_mode = true;
    s.periods = 1;
    s.points = 500;
    assert!(prepare(&p, &s).is_err());
    s.frequency = "2k".into();
    assert_eq!(s.transient().unwrap(), (s.step, s.stop));
    s.from = 1e-4;
    let plot = prepare(&p, &s).unwrap().run().unwrap();
    assert_eq!(plot.axis[0], s.from);
    s.from = -1.;
    assert!(prepare(&p, &s).is_err());
}
#[test]
#[ignore = "requires ngspice"]
fn transfer_and_axes() {
    let (p, mut s) = circuit();
    s.analysis = Analysis::Ac;
    s.start_hz = 1000.;
    s.end_hz = 1591.55;
    s.spacing = Spacing::Linear;
    s.per_decade = 4;
    s.outputs.insert(Analysis::Ac,serde_json::from_value(json!([{"y":"db(v(OUT)/v(IN))"},{"y":"phase(v(OUT)/v(IN))","axis":2},{"y":"v(MISSING)","enabled":false},{"y":"1/0"},{"y":"v(MISSING)"},{"y":"v(IN)","x":"1"}])).unwrap());
    for scale in [1., 3.] {
        s.sources[0].ac = scale;
        s.sources[0].params.ac_phase = 45.;
        let plot = prepare(&p, &s).unwrap().run().unwrap();
        let chart = s.chart(&plot);
        assert_eq!(chart.errors.len(), 3, "{chart:?}");
        close(chart.waves[0].y[3], -3.0103, 1e-5);
        close(chart.waves[1].y[0], -32.1419, 1e-4);
        close(trace(&plot, "OUT [V]")[0] / scale, 0.846733, 1e-6);
    }
    s.spacing = Spacing::Octave;
    s.end_hz = 4000.;
    s.per_decade = 2;
    let plot = prepare(&p, &s).unwrap().run().unwrap();
    assert_eq!(plot.axis.len(), 5);
    close(plot.axis[1], 1000. * 2f64.sqrt(), 1e-7);
}
#[test]
fn interval_physics() {
    let mut wave = Wave {
        name: "test".into(),
        x: vec![0., 1., 1.1, 2., 4.],
        y: vec![0., 1., 1., 1., 0.],
        unit: "A".into(),
        physical: "A".into(),
        x_unit: "s".into(),
    };
    let mut m = Measurement {
        kind: Kind::Rise,
        ..Default::default()
    };
    for (kind, expected) in [
        (Kind::Rise, 0.8),
        (Kind::Fall, 1.6),
        (Kind::Integral, 2.5),
        (Kind::Average, 0.625),
    ] {
        m.kind = kind;
        let r = m
            .evaluate("test", std::slice::from_ref(&wave))
            .reading
            .unwrap();
        close(r.value, expected, 1e-12);
        if kind == Kind::Integral {
            assert_eq!(r.unit, "C");
        }
    }
    close(wave.statistics(0.25, 0.75).unwrap().average, 0.5, 1e-10);
    assert!(wave.statistics(1., 1.).is_err());
    m.level = "10".into();
    m.kind = Kind::Crossing;
    assert!(
        m.evaluate("test", std::slice::from_ref(&wave))
            .reading
            .is_err()
    );
    wave.x = (0..=1000).map(|i| f64::from(i) / 1000.).collect();
    wave.y = wave
        .x
        .iter()
        .map(|&x| (x * std::f64::consts::TAU).sin())
        .collect();
    close(
        wave.statistics(1., 0.).unwrap().rms,
        std::f64::consts::FRAC_1_SQRT_2,
        1e-5,
    );
}
#[test]
fn bad_globals() {
    for rows in [
        json!([{"name":"a","value":"b"},{"name":"b","value":"a"}]),
        json!([{"name":"a","value":"2"},{"name":"A","value":"1"}]),
        json!([{"name":"a.b","value":"1"}]),
        json!([{"name":"a","value":"missing"}]),
    ] {
        assert!(globals(&serde_json::from_value::<Vec<_>>(rows).unwrap()).is_err());
    }
    assert!(override_value("1uF", &Model::Resistor, &Globals::new()).is_err());
    for (s, x) in [("1M", 0.001), ("1meg", 1e6), ("1e-3", 0.001)] {
        assert_eq!(
            override_value(s, &Model::Resistor, &Globals::new()).unwrap(),
            x
        );
    }
}

#[test]
#[ignore = "requires ngspice"]
fn integrate_capacitor_current_and_keep_independent_rules() {
    let (p, mut s) = circuit();
    s.analysis = Analysis::Transient;
    s.use_ic = true;
    s.step = 2e-7;
    s.stop = 500e-6;
    s.initial.insert("C2".into(), "0".into());
    s.advanced.method = Method::Trapezoidal;
    s.currents.push(PinProbe {
        reference: "C2".into(),
        pin: "1".into(),
    });
    s.outputs.insert(
        Analysis::Transient,
        serde_json::from_value(json!([
            {"name":"Charge","y":"I(C2-1)","measurements":[
                {"name":"First","kind":"Integral","from":"10u","to":"100u"},
                {"name":"Last","kind":"Integral","from":"100u","to":"500u"},
                {"name":"Failed","kind":"Integral","from":"-1u"}
            ]},
            {"name":"Voltage","y":"v(OUT)","plot":2},
            {"name":"XY","x":"v(OUT)","y":"I(C2-1)","plot":3,"measurements":[{"kind":"Integral"}]},
            {"name":"Repeated","x":"v(IN)","y":"v(OUT)","plot":4},
            {"name":"Wrong","y":"v(OUT)","units":"A"}
        ]))
        .unwrap(),
    );
    let deck = prepare(&p, &s).unwrap();
    assert!(deck.text.contains("method=trap"));
    let p = deck.run().unwrap();
    let chart = s.chart(&p);
    assert_eq!(chart.errors.len(), 2, "{:?}", chart.errors);
    assert_eq!(chart.measurements.len(), 4);
    let voltage = &chart.waves[1];
    for outcome in &chart.measurements[..2] {
        let r = outcome.reading.as_ref().unwrap();
        let expected = 1e-7 * (voltage.sample(r.to).unwrap() - voltage.sample(r.from).unwrap());
        assert_eq!(r.unit, "C");
        close(r.value, expected, 1e-12);
    }
    assert!(chart.measurements[2].reading.is_err());
    assert!(chart.measurements[3].reading.is_err());
    assert_eq!(chart.waves[2].x, voltage.y);
    assert_eq!(chart.waves[2].x_unit, "V");
    let rules = &mut s.outputs.get_mut(&Analysis::Transient).unwrap()[0].measurements;
    rules[0].enabled = false;
    rules[1].to = "200u".into();
    rules.remove(2);
    let revised = s.chart(&p);
    assert_eq!(revised.measurements[0].name, "Last");
    close(
        revised.measurements[0].reading.as_ref().unwrap().to,
        200e-6,
        1e-16,
    );
    s.enabled = Some([Analysis::Ac, Analysis::Transient].into());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.cfsim");
    save(&file, &s).unwrap();
    assert_eq!(load(&file).unwrap(), s);
}
#[test]
fn delay_on_independent_grids_and_display_units() {
    let source = Wave {
        name: "A".into(),
        x: vec![0., 1., 2.],
        y: vec![0., 1., 1.],
        unit: "V".into(),
        physical: "V".into(),
        x_unit: "s".into(),
    };
    let target = Wave {
        name: "B".into(),
        x: vec![0., 0.5, 1.25, 1.5, 2.],
        y: vec![0., 0., 0.75, 1., 1.],
        unit: "V".into(),
        physical: "A".into(),
        x_unit: "s".into(),
    };
    assert!(!source.compatible_y(&target));
    let delay = Measurement {
        kind: Kind::Delay,
        level: "0.5".into(),
        end_level: "0.5".into(),
        other: "B".into(),
        ..Default::default()
    };
    let read = delay.evaluate("A", &[source, target]).reading.unwrap();
    close(read.value, 0.5, 1e-12);
    assert_eq!(read.unit, "s");
}

#[test]
fn repeated_global_multiplication_stops_before_unit_expansion() {
    let mut settings = vec![spice::Setting {
        name: "v0".into(),
        value: "1V".into(),
        show: false,
    }];
    for i in 1..64 {
        let n = i - 1;
        settings.push(spice::Setting {
            name: format!("v{i}"),
            value: format!("v{n}*v{n}"),
            show: false,
        });
    }
    assert!(globals(&settings[..5]).is_ok());
    assert!(globals(&settings).is_err());
}
#[test]
#[ignore = "requires ngspice"]
fn ac_roundoff_accepts_only_the_requested_grid_endpoint() {
    let (p, mut s) = circuit();
    s.analysis = Analysis::Ac;
    s.start_hz = 100.;
    s.per_decade = 10;
    for (spacing, end) in [(Spacing::Octave, 200.), (Spacing::Decade, 10000.)] {
        s.spacing = spacing;
        s.end_hz = end;
        let plot = prepare(&p, &s).unwrap().run().unwrap();
        let mut o = Output {
            y: "v(OUT)".into(),
            ..Default::default()
        };
        for t in [end, end + 1e-6] {
            o.measurements.push(Measurement {
                to: t.to_string(),
                ..Default::default()
            });
        }
        s.outputs.insert(s.analysis, vec![o]);
        let chart = s.chart(&plot);
        assert_eq!(plot.axis.last().copied(), Some(end));
        assert!(chart.measurements[0].reading.is_ok());
        assert!(chart.measurements[1].reading.is_err());
    }
}
