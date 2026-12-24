use super::*;
use serde_json::json;
fn capture() -> Capture {
    let (mut catalog, template) = fixture();
    catalog.get_mut("R1").unwrap().pins =
        [("1".into(), "a".into()), ("2".into(), "b".into())].into();
    catalog
        .get_mut("R2")
        .unwrap()
        .pins
        .insert("1".into(), "b".into());
    let setup = Setup {
        parts: template.parts,
        analysis: Analysis::Ac,
        sources: vec![super::super::Source {
            current: true,
            positive: "a".into(),
            ..Default::default()
        }],
        probes: vec!["a".into(), "b".into()],
        start_hz: 2.,
        end_hz: 8.,
        spacing: Spacing::Linear,
        per_decade: 3,
        variation: variation::Variation {
            temperature: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let plot = Plot {
        analysis: setup.analysis,
        axis: vec![2., 5., 8.],
        traces: vec![
            Trace {
                label: "a [V]".into(),
                values: vec![2., 3., 4.],
                phase_deg: vec![-1., -2., -3.],
            },
            Trace {
                label: "b [V]".into(),
                values: vec![2.; 3],
                phase_deg: vec![0.; 3],
            },
        ],
        comparisons: vec![],
        readings: vec![],
        varied: BTreeMap::new(),
        operating: None,
        more: vec![],
    };
    let deck = prepare(&catalog, &setup).unwrap();
    let mut a = plot.clone();
    a.varied.clone_from(&deck.varied);
    let mut b = plot;
    b.varied.clone_from(&deck.more[0].varied);
    Capture {
        project: "Control".into(),
        design: String::new(),
        date: "2026-12-24".into(),
        solver: "ngspice".into(),
        setup,
        catalog,
        decks: deck.inputs(),
        expected: 4,
        failure: Some("Aborted pass 3".into()),
        passes: vec![a, b],
    }
}
#[test]
fn partial_history_and_immutable_ac_sources() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("saved.cfsdf");
    let mut d = Document::default();
    d.accept(Chart::new(capture()));
    let c = &mut d.charts[0];
    c.locked = true;
    c.view.cursors = [
        Some(Cursor { line: 0, x: 2.5 }),
        Some(Cursor { line: 2, x: 7. }),
    ];
    c.remove(&[1].into());
    assert_eq!(c.view.cursors[1].unwrap().line, 1);
    let original = digest(&c.run)?;
    c.lines[0].source = Source::Expression(0);
    c.lines[0].output.y = "v(a)/v(b)".into();
    c.lines[0].output.axis = 2;
    assert!((c.render()?[0].wave.y[1] - 1.5).abs() < 1e-10);
    assert_eq!(original, digest(&c.run)?);
    d.accept(Chart::new(capture()));
    assert_eq!(d.charts.len(), 2);
    save(&path, &d, false)?;
    let mut copy = load(&path)?;
    assert_eq!(digest(&d)?, digest(&copy)?);
    assert_eq!(copy.charts[0].render()?[1].phase, [-1., -2., -3.]);
    assert!(copy.charts[0].run.status().contains("missing 3–4"));
    assert!(save(&path, &copy, false).is_err());
    copy.charts[0].lines[0].output.y = "v(gone)".into();
    assert!(save(&path, &copy, true).is_err());
    assert_eq!(digest(&d)?, digest(&load(&path)?)?);
    d.charts[0].view.selected.insert(99);
    assert!(d.validate().is_err());
    let mut bytes = fs::read(&path)?;
    bytes.pop();
    fs::write(&path, bytes)?;
    assert!(load(&path).is_err());
    Ok(())
}
#[test]
fn malformed_pass_identity_and_axes_rejected() {
    let mut run = capture();
    run.passes[0].traces[0].phase_deg.pop();
    assert!(run.check().is_err());
    run = capture();
    run.passes[1].axis[1] = 2.;
    assert!(run.check().is_err());
    run = capture();
    run.failure = None;
    assert!(run.check().is_err());
}
fn fixture() -> (Catalog, Setup) {
    let parts=serde_json::from_value(json!({"R1":{"value":"3k","pins":{"1":"in","2":"out"}},"R2":{"value":"1k","pins":{"1":"out","2":"GND"}}})).unwrap();
    let setup=serde_json::from_value(json!({"sources":[{"positive":"in","dc":5}],"parts":[{"reference":"R1","positive":"1","negative":"2","model":"Resistor"},{"reference":"R2","positive":"1","negative":"2","model":"Resistor"}],"probes":["out"],"variation":{"sweep":true,"rows":[{"target":"Source 1 DC","from":"4","to":"6","step":"1"},{"target":"Part R2","spacing":"List","list":"1k 3k"}]}})).unwrap();
    (parts, setup)
}
#[test]
fn cartesian_spacing_conflicts_and_limits() -> Result<()> {
    let (parts, mut s) = fixture();
    let deck = prepare(&parts, &s)?;
    assert_eq!(deck.expected(), 6);
    assert_eq!(deck.more[0].varied["Part R2 [Ω]"], 3000.);
    assert_eq!(deck.more[1].varied["Source 1 DC [V]"], 5.);
    s.variation.temperature = true;
    assert!(prepare(&parts, &s).is_err());
    s.variation.temperature = false;
    s.variation.rows[1] = serde_json::from_value(
        json!({"target":"Part R2","spacing":"Decade","from":"10k","to":"100","step":"1"}),
    )?;
    let deck = prepare(&parts, &s)?;
    assert_eq!(deck.expected(), 9);
    assert_eq!(deck.more[0].varied["Part R2 [Ω]"], 1000.);
    s.variation.rows[1].spacing = variation::Grid::Octave;
    s.variation.rows[1].step = "10".into();
    assert!(prepare(&parts, &s).is_err());
    s.variation.rows[1].step = "1".into();
    s.variation.rows[1].to = "0".into();
    assert!(prepare(&parts, &s).is_err());
    s.variation.rows[1].to = "100".into();
    s.advanced.values.insert("R2".into(), "1k".into());
    assert!(prepare(&parts, &s).is_err());
    Ok(())
}
#[test]
fn replay_monte_carlo_with_independent_targets() -> Result<()> {
    let (mut parts, mut s) = fixture();
    parts.get_mut("R1").unwrap().value = "1k".into();
    s.sources[0].dc = -5.;
    s.variation = serde_json::from_value(json!({"monte_carlo":true,"groups":{"R":10,"DC":10}}))?;
    for dist in [
        variation::Distribution::Uniform,
        variation::Distribution::Gaussian,
        variation::Distribution::WorstCase,
    ] {
        s.variation.distribution = dist;
        let deck = prepare(&parts, &s)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("seed.cfsim");
        super::super::save(&path, &s)?;
        let restored = super::super::load(&path)?;
        assert_eq!(deck.inputs(), prepare(&parts, &restored)?.inputs());
        assert!(
            deck.more
                .iter()
                .any(|d| d.varied["Part R1 [Ω]"] != d.varied["Part R2 [Ω]"])
        );
        s.variation.seed += 1;
        assert_ne!(deck.inputs(), prepare(&parts, &s)?.inputs());
    }
    s.variation.overrides.insert("Part R1".into(), None);
    s.variation.overrides.insert("Part R2".into(), Some(0.));
    let pass = prepare(&parts, &s)?.varied;
    assert!(!pass.contains_key("Part R1 [Ω]"));
    assert_eq!(pass["Part R2 [Ω]"], 1000.);
    assert!([-5.5, -4.5].contains(&pass["Source 1 DC [V]"]));
    s.sources[0].dc = 0.;
    assert!(prepare(&parts, &s).is_err());
    Ok(())
}
#[test]
#[ignore = "requires ngspice"]
fn solve_divider_and_diode_temperatures() -> Result<()> {
    let (mut parts, mut s) = fixture();
    let plot = prepare(&parts, &s)?.run()?;
    for (i, p) in plot.passes().enumerate() {
        let out = p
            .traces
            .iter()
            .find(|t| t.label == "out [V]")
            .unwrap()
            .values[0];
        assert!((out - (4. + (i / 2) as f64) / if i % 2 == 0 { 4. } else { 2. }).abs() < 1e-7);
    }
    parts
        .get_mut("R1")
        .unwrap()
        .pins
        .insert("2".into(), "GND".into());
    s.parts.truncate(1);
    let asset = spice::discover("diode.lib", ".model SIMPLE D (IS=1e-12 N=1.5)\n")?.remove(0);
    let mut assignment = spice::Assignment::suggest(asset, &parts["R1"])?;
    assignment.reviewed = true;
    assignment.pins = vec!["1".into(), "2".into()];
    s.parts[0].model = Model::Spice(Box::new(assignment));
    s.probes = vec!["in".into()];
    s.sources[0].dc = 0.5;
    s.variation.rows = serde_json::from_value(
        json!([{"target":"Device R1 TEMP","spacing":"List","list":"0 27 50 75"}]),
    )?;
    let deck = prepare(&parts, &s)?;
    let result = deck.run()?;
    for (p, expected) in result
        .passes()
        .zip([-69.204e-9, -395.327e-9, -1.40309e-6, -4.64765e-6])
    {
        let amps = p
            .traces
            .iter()
            .find(|t| t.label == "I(V1) [A]")
            .unwrap()
            .values[0];
        assert!((amps / expected - 1.).abs() < 0.001, "{amps}");
    }
    s.variation.rows[0].target = "Model R1 IS".into();
    s.variation.rows[0].list = "1p 2p".into();
    let inputs = prepare(&parts, &s)?.inputs();
    assert_ne!(inputs[0], inputs[1]);
    Ok(())
}

#[test]
fn contradictory_readings_decks_modes_and_channels_fail_closed() -> Result<()> {
    let mut doc = Document::default();
    doc.accept(Chart::new(capture()));
    doc.validate()?;
    for i in 0..6 {
        let run = Arc::get_mut(&mut doc.charts[0].run).unwrap();
        *run = capture();
        match i {
            0 => run.decks[0].clear(),
            1 => run.setup.start_hz = 1e8,
            2 => run.setup.probes.clear(),
            3 => run.setup.variation.monte_carlo = true,
            4 => {
                run.setup.limits.push(analysis::Limit {
                    trace: "a [V]".into(),
                    min: 42.,
                    max: 43.,
                });
                for p in &mut run.passes {
                    p.readings.push(analysis::Reading {
                        trace: "a [V]".into(),
                        minimum: 42.,
                        maximum: 43.,
                        passed: true,
                    });
                }
            }
            _ => run.passes[0].axis[1] = 4.,
        }
        assert!(doc.validate().is_err(), "mutation {i}");
    }
    Ok(())
}
#[test]
fn same_pass_measurements_reject_ambiguous_names() {
    let mut c = Chart::new(capture());
    c.lines[0].output.name = "Gain".into();
    c.lines[1].output.name = "Gain".into();
    c.lines[1]
        .output
        .measurements
        .push(measurements::Measurement::default());
    assert!(
        c.render()
            .unwrap_err()
            .to_string()
            .contains("Duplicate waveform")
    );
}
#[test]
#[ignore = "requires ngspice"]
fn verify_recompiled_numeric_inputs_and_checks_offline() -> Result<()> {
    let (catalog, mut s) = fixture();
    s.limits = vec![analysis::Limit {
        trace: "out [V]".into(),
        min: 0.,
        max: 3.,
    }];
    s.dc_checks = vec![DcCheck {
        trace: "out [V]".into(),
        expected: 1.,
        tolerance: 1e-4,
        source: "divider".into(),
    }];
    let deck = prepare(&catalog, &s)?;
    let mut passes = vec![];
    deck.run_into(&analysis::Progress::default(), &mut passes)?;
    let mut run = Capture {
        setup: s,
        catalog,
        decks: deck.inputs(),
        expected: deck.expected(),
        passes,
        failure: None,
        ..capture()
    };
    run.check()?;
    run.passes[0].comparisons[0].passed = false;
    assert!(run.check().is_err());
    run.passes[0].comparisons[0].passed = true;
    run.passes[0].readings[0].passed = false;
    assert!(run.check().is_err());
    run.passes[0].readings[0].passed = true;
    run.check()?;
    run.setup.sources[0].positive = "GND".into();
    assert!(run.check().is_err());
    Ok(())
}
