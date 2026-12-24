use anyhow::Result;
use eda_engine::simulation::{extraction::*, virtual_parts as vp, *};
#[test]
fn generics_and_discretes() -> Result<()> {
    for name in vp::GENERICS
        .iter()
        .copied()
        .chain(generic::LIBRARY.iter().map(|g| g.name))
    {
        let (sym, _) = vp::generic(name)?;
        assert!(sym.simulation_only());
        assert!(sym.import.as_ref().unwrap().footprint_id.is_nil());
    }
    for (kind, attr) in [
        ("NPN", "BF=100"),
        ("PNP", "BF=100"),
        ("NJF", "IS=1p"),
        ("PJF", "IS=1p"),
        ("NMOS", "LEVEL=1"),
        ("PMOS", "LEVEL=1"),
        ("D", "IS=1p"),
        ("SW", "RON=1"),
    ] {
        let a = spice::discover("a.lib", &format!(".model X {kind}({attr})"))?.remove(0);
        let s = vp::generate(a.clone(), None)?;
        assert_eq!(
            s.pins.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            spice::definition(&a)?.terminals
        );
        for angle in [0, 90, 180, 270] {
            for flip in [false, true] {
                let tips = s
                    .pins
                    .iter()
                    .map(|p| eda_engine::geometry::rotate(p.position, angle, flip))
                    .map(|p| (p.x, p.y))
                    .collect::<std::collections::BTreeSet<_>>();
                assert_eq!(tips.len(), s.pins.len());
            }
        }
    }
    Ok(())
}
fn curve() -> Curve {
    let d = Diode {
        saturation: 2e-12,
        ideality: 1.8,
        resistance: 3.3,
    };
    Curve {
        temperature: "27".into(),
        reference: "Test µ".into(),
        conditions: "pulsed".into(),
        volts: "V".into(),
        amps: "mA".into(),
        points: [0.01, 0.03, 0.1, 0.3, 1., 3., 10., 30., 50.]
            .map(|ma| Sample {
                voltage: format!("{:.9}", d.voltage(ma / 1000.)),
                current: ma.to_string(),
                withheld: ma == 3. || ma == 50.,
            })
            .into(),
        ..Default::default()
    }
}
#[test]
fn profile_and_holdout() -> Result<()> {
    let mut c = curve();
    let d = c.fit()?;
    assert!(
        (d.resistance - 3.3).abs() < 0.01
            && (d.ideality - 1.8).abs() < 0.001
            && (d.saturation - 2e-12).abs() < 1e-14
    );
    let r = c.evaluate(d)?;
    assert!(r.rms_mv < 1e-4 && r.points[8].extrapolated && !r.points[5].extrapolated);
    c.points[8].voltage = "1.5".into();
    assert_eq!(d.fields(), c.fit()?.fields());
    assert_eq!(r.rms_mv, c.evaluate(d)?.rms_mv);
    let recipe = Recipe {
        name: "D1".into(),
        description: "μΑ".into(),
        family: Family::Forward {
            curve: c.clone(),
            adjusted: d.fields(),
        },
    };
    let src = recipe.source()?;
    assert_eq!(Recipe::reopen(&recipe.preview(&src)?)?, recipe);
    assert!(Recipe::reopen(&recipe.preview(&format!("* edit\n{src}"))?).is_err());
    assert!(c.csv(b"V,A\n1,1").is_err());
    assert!(c.csv(b"V,mA\n1,NaN").is_err());
    assert_eq!(c.csv(b"V,mA,check\n1,1,1")?.len(), 1);
    c.points[0].current = "3".into();
    assert!(c.fit().is_err());
    Ok(())
}
fn amp(gain: &str, input: f64, rail: f64) -> Result<(Catalog, Setup)> {
    let p = Part {
        value: gain.into(),
        pins: ["IN", "OUT", "OUT", "VP", "VN"]
            .into_iter()
            .enumerate()
            .map(|(j, n)| ((j + 1).to_string(), n.into()))
            .collect(),
    };
    let mut model = spice::Assignment::suggest(vp::amplifier(gain)?, &p)?;
    model.reviewed = true;
    let setup = Setup {
        parts: vec![Binding {
            reference: "U1".into(),
            instance: Default::default(),
            positive: String::new(),
            negative: String::new(),
            model: Model::Spice(Box::new(model)),
        }],
        sources: [("IN", input), ("VP", rail), ("VN", -5.)]
            .map(|(net, dc)| Source {
                positive: net.into(),
                dc,
                ..Default::default()
            })
            .into(),
        probes: vec!["OUT".into()],
        ..Default::default()
    };
    Ok(([("U1".into(), p)].into(), setup))
}
#[test]
fn rail_checks() -> Result<()> {
    let (p, mut s) = amp("1Meg", 1., 5.)?;
    prepare(&p, &s)?;
    s.sources[1].dc = -7.;
    assert!(prepare(&p, &s).is_err());
    s.sources.pop();
    assert!(prepare(&p, &s).is_err());
    Ok(())
}
#[test]
#[ignore = "requires ngspice"]
fn ngspice_follower() -> Result<()> {
    for (gain, input, rail, y) in [
        ("9", 1., 5., 0.9),
        ("1Meg", 1., 5., 1.),
        ("1Meg", 7., 5., 5.),
        ("1Meg", -7., 5., -5.),
        ("1Meg", 7., 3., 3.),
    ] {
        let (p, s) = amp(gain, input, rail)?;
        let deck = prepare(&p, &s)?;
        let plot = deck.run()?;
        let out = plot
            .traces
            .iter()
            .find(|t| t.label == "OUT [V]")
            .unwrap()
            .values[0];
        assert!((out - y).abs() < 0.002, "{out} vs {y}");
    }
    Ok(())
}

#[test]
fn declaration_order_and_supplier_identity() -> Result<()> {
    let names = (0..32)
        .rev()
        .map(|n| format!("VERY_LONG_SIGNAL_NAME_{n}"))
        .collect::<Vec<_>>();
    let source = format!(
        ".subckt MANY {}\nR1 {} {} 1k\n.ends",
        names.join(" "),
        names[0],
        names[31]
    );
    let asset = spice::discover("big.lib", &source)?.remove(0);
    let s = vp::generate(asset, None)?;
    for (i, p) in s.pins.iter().enumerate() {
        assert_eq!(p.number, (i + 1).to_string());
        assert_eq!(p.name, names[i]);
        assert!(p.valid_lead() && p.position.x % 1_000_000 == 0 && p.position.y % 1_000_000 == 0);
    }
    let mut vendor = spice::discover("part.mdl", ".model D2 D(IS=2p)")?.remove(0);
    vendor.pin_hints = [("A".into(), "2".into()), ("K".into(), "1".into())].into();
    let rect = vp::generate(vendor.clone(), Some("Manufacturer · 12475"))?;
    assert_eq!(vendor.pin_hints["A"], "2");
    let o = rect.import.unwrap();
    assert!(o.footprint_id.is_nil() && o.source_notice.as_ref().unwrap().contains("12475"));
    assert_eq!(o.spice_models[0].pin_hints["A"], "1");
    Ok(())
}
fn switch(on: &str) -> Recipe {
    Recipe {
        name: "GATE".into(),
        description: "± control".into(),
        family: Family::Switch(["2", "0.1", on, "1Meg"].map(str::to_owned)),
    }
}
#[test]
fn wizard_defaults_and_identity() -> Result<()> {
    let mut recipe = switch("10");
    let src = recipe.source()?;
    assert!(recipe.preview(&src.replace("GATE", "OTHER")).is_err());
    assert!(recipe.preview(".model GATE D(IS=1p)").is_err());
    assert!(recipe.preview(".model GATE SW(VT=1 VH=-1)").is_err());
    assert!(switch("1Meg").source().is_err());
    recipe.family = Family::Switch(Default::default());
    let a = recipe.preview(&recipe.source()?)?;
    let d = spice::definition(&a)?;
    assert_eq!(d.terminals, ["P", "N", "CP", "CN"]);
    for (k, v) in [("VH", 0.), ("VT", 0.), ("RON", 1.), ("ROFF", 1e12)] {
        assert_eq!(d.parameters.iter().find(|p| p.name == k).unwrap().value, v);
    }
    Ok(())
}
fn test_circuit(recipe: &Recipe, nets: &[&str]) -> Result<(Catalog, Setup)> {
    let part = Part {
        value: recipe.name.clone(),
        pins: nets
            .iter()
            .enumerate()
            .map(|(j, n)| ((j + 1).to_string(), n.to_string()))
            .collect(),
    };
    let mut a = spice::Assignment::suggest(recipe.preview(&recipe.source()?)?, &part)?;
    assert!(!a.reviewed);
    a.reviewed = true;
    let setup = Setup {
        parts: vec![Binding {
            reference: "X1".into(),
            positive: String::new(),
            negative: String::new(),
            model: Model::Spice(Box::new(a)),
            instance: Default::default(),
        }],
        probes: vec!["OUT".into()],
        ..Default::default()
    };
    Ok(([("X1".into(), part)].into(), setup))
}
#[test]
#[ignore = "requires ngspice"]
fn ngspice_generated_models() -> Result<()> {
    let c = curve();
    let d = Recipe {
        name: "DUT".into(),
        description: String::new(),
        family: Family::Forward {
            adjusted: c.fit()?.fields(),
            curve: c,
        },
    };
    let (parts, mut setup) = test_circuit(&d, &["OUT", "GND"])?;
    let out = |plot: &Plot| {
        plot.traces
            .iter()
            .find(|t| t.label == "OUT [V]")
            .unwrap()
            .values
            .clone()
    };
    for (dc, y) in [(0.003, 0.993588), (0.05, 1.279671)] {
        setup.sources[0] = Source {
            current: true,
            positive: "GND".into(),
            negative: "OUT".into(),
            dc,
            ..Default::default()
        };
        let v = out(&prepare(&parts, &setup)?.run()?)[0];
        assert!((v - y).abs() < 0.001, "{v} vs {y}");
    }
    for (ron, on) in [("10", 0.049505), ("100", 0.454545)] {
        let (mut parts, mut setup) = test_circuit(&switch(ron), &["OUT", "GND", "CTRL", "GND"])?;
        let r = Part {
            value: "1k".into(),
            pins: [("1".into(), "SUP".into()), ("2".into(), "OUT".into())].into(),
        };
        setup.parts.push(Binding::suggest("R1", &r).unwrap());
        parts.insert("R1".into(), r);
        setup.sources = vec![
            Source {
                positive: "SUP".into(),
                dc: 5.,
                ..Default::default()
            },
            Source {
                positive: "CTRL".into(),
                pulse: true,
                period: 0.004,
                high: 5.,
                ..Default::default()
            },
        ];
        setup.analysis = Analysis::Transient;
        setup.step = 1e-5;
        setup.stop = 0.004;
        let transient = prepare(&parts, &setup)?.run()?;
        for (at, y) in [(0.001, on), (0.003, 4.995)] {
            let v = out(&transient)[transient.axis.partition_point(|x| *x < at)];
            assert!((v - y).abs() < 0.001, "{v} vs {y}");
        }
    }
    Ok(())
}

#[test]
fn s5_edited_amplifier_keeps_reviewed_circuit() -> Result<()> {
    let (mut parts, mut setup) = amp("9", 1., 5.)?;
    let edited = vp::amplifier("9")?
        .contents
        .replace("100MEG", "50MEG")
        .replace("V(PLUS,MINUS)*", "V(PLUS,MINUS)*0.1*");
    let mut m = spice::Assignment::suggest(
        spice::discover("edited.mdl", &edited)?.remove(0),
        &parts["U1"],
    )?;
    m.reviewed = true;
    let original = std::mem::replace(&mut setup.parts[0].model, Model::Spice(Box::new(m)));
    parts.get_mut("U1").unwrap().value = "custom".into();
    let text = prepare(&parts, &setup)?.text;
    assert!(text.contains("5e7") && text.contains("1e-1"), "{text}");
    setup.parts[0].model = original;
    for bad in ["", "custom", "0", "-0.1", "inf"] {
        parts.get_mut("U1").unwrap().value = bad.into();
        assert!(prepare(&parts, &setup).is_err());
    }
    parts.get_mut("U1").unwrap().value = "12".into();
    assert!(prepare(&parts, &setup)?.text.contains("1.2e1"));
    Ok(())
}
