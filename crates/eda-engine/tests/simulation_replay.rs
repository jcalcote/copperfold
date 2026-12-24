//! S12. See docs/verification/012-replay.md for desktop copies and solver checks.
use eda_engine::{
    Command, Coordinate, Engine, fixture,
    simulation::{expressions::Output, virtual_parts as vp, *},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, Point, ProjectState, Unit,
    schematic::PowerStyle::{Ground, Positive},
};
use std::{fs, path::Path};

fn run(e: &mut Engine, c: Command) {
    e.execute(e.revision(), c).unwrap();
}
// Coordinates in 100 mil grid steps.
fn p(x: i64, y: i64) -> Coordinate {
    Coordinate {
        x: (x * 100).to_string(),
        y: (y * 100).to_string(),
        unit: Unit::Mil,
    }
}

fn place(e: &mut Engine, sheet_id: Id, items: &[(&str, &str, &str, i64, i64, u16)]) {
    for &(k, r, v, x, y, rotation) in items {
        let (symbol, _) = vp::generic(k).unwrap();
        let add = Command::AddComponent {
            sheet_id,
            symbol_id: symbol.id,
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: None,
            position: p(x, y),
            rotation,
            designator: r.into(),
            value: v.into(),
        };
        run(
            e,
            Command::PutSimulationSymbol {
                symbol: Box::new(symbol),
                placement: Some(Box::new(add)),
            },
        );
    }
}
fn wire(e: &mut Engine, sheet_id: Id, name: &str, points: &[(i64, i64)]) {
    let (x, y) = points[0];
    run(
        e,
        Command::PlaceWire {
            sheet_id,
            vertices: points.iter().map(|&(x, y)| p(x, y)).collect(),
        },
    );
    match name {
        "" => (),
        "GND" | "VCC" | "LINE" => run(
            e,
            Command::PlacePowerPort {
                mirrored: false,
                hide_name: false,
                sheet_id,
                position: p(x, y),
                style: if name == "GND" { Ground } else { Positive },
                rotation: 0,
                name: Some(name.into()),
            },
        ),
        _ => run(
            e,
            Command::PlaceNetLabel {
                sheet_id,
                name: name.into(),
                position: p(x, y),
            },
        ),
    }
}

fn bindings(parts: &Catalog, t: &Targets) -> Vec<Binding> {
    parts
        .iter()
        .map(|(r, part)| {
            Binding::suggest(r, part).unwrap_or_else(|| Binding {
                reference: r.clone(),
                positive: String::new(),
                negative: String::new(),
                instance: Default::default(),
                model: Model::Spice(Box::new(spice::Assignment {
                    asset: t.models[r][0].clone(),
                    pins: part.pins.keys().cloned().collect(),
                    reviewed: true,
                })),
            })
        })
        .map(|mut b| {
            t.track(&mut b);
            b
        })
        .collect()
}

fn output(name: &str, y: &str, plot: u16) -> Output {
    Output {
        name: name.into(),
        y: y.into(),
        plot,
        color: if y.contains("OUT") {
            [227, 159, 45]
        } else {
            [75, 185, 238]
        },
        ..Default::default()
    }
}

fn on_wire(t: &Targets, net: &str, x: i64, y: i64) -> (Id, Point) {
    let at = Point::new(x * 1_000_000, y * 1_000_000);
    let id = t
        .wires
        .keys()
        .find(|&&id| t.voltage_at(net, id, at))
        .unwrap();
    (*id, at)
}
fn filter() -> (ProjectState, Setup) {
    let mut e = Engine::new(fixture::empty_project("Filter"));
    let id = e.snapshot().schematic.sheets[0].id;
    place(
        &mut e,
        id,
        &[
            ("Resistor", "R1", "100k", 28, 35, 0),
            ("Resistor", "R2", "100k", 45, 35, 0),
            ("Capacitor", "C1", "112p", 45, 10, 0),
            ("Capacitor", "C2", "56p", 56, 46, 90),
            ("OpAmp", "U1", "1Meg", 76, 34, 0),
        ],
    );
    let mut w = |name: &str, v: &[_]| wire(&mut e, id, name, v);
    w("IN", &[(9, 35), (26, 35)]);
    w("", &[(30, 35), (34, 35)]);
    w("", &[(34, 35), (43, 35)]);
    w("A", &[(34, 35), (34, 10), (43, 10)]);
    w("", &[(47, 35), (56, 35)]);
    w("", &[(56, 35), (73, 35)]);
    w("B", &[(56, 35), (56, 44)]);
    w("VSS", &[(56, 56), (56, 48)]);
    w("", &[(76, 37), (76, 56), (56, 56)]);
    w("VDD", &[(76, 26), (76, 31)]);
    w("", &[(79, 34), (92, 34)]);
    w("OUT", &[(92, 34), (101, 34)]);
    w("", &[(73, 33), (65, 33), (65, 18), (92, 18)]);
    w("", &[(92, 18), (92, 34)]);
    w("", &[(47, 10), (92, 10), (92, 18)]);
    w("GND", &[(9, 56), (9, 49)]);
    for (x, n) in [(32, "VDD"), (69, "VSS")] {
        w(n, &[(x, 59), (x, 61)]);
        w("GND", &[(x, 78), (x, 75)]);
    }
    let state = e.snapshot();
    let (parts, t) = schematic_targets(state);
    let sources =
        [("IN", 9, 35, 0.), ("VDD", 32, 61, 5.), ("VSS", 69, 61, -5.)].map(|(n, x, y, dc)| {
            let mut v = Source {
                positive: n.into(),
                dc,
                ac: if n == "IN" { 1. } else { 0. },
                sine: n == "IN",
                high: 5.,
                period: 20e-6,
                ..Default::default()
            };
            v.drive.offset = Point::new(5_000_000, 4_000_000);
            v.drive.designator = if n == "IN" { "VIN" } else { n }.into();
            v.drive.anchors = [(n, y), ("GND", y + 14)].map(|(net, row)| {
                let (id, at) = on_wire(&t, net, x, row);
                Some(t.drive_anchor(id, at, None))
            });
            v
        });
    use Analysis::{Ac, Transient};
    let s = Setup {
        parts: bindings(&parts, &t),
        sources: sources.into(),
        probes: ["OUT", "IN", "B", "VSS", "VDD"].map(String::from).into(),
        voltage_anchors: [
            ("IN", 10, 35),
            ("OUT", 93, 34),
            ("B", 56, 41),
            ("VDD", 32, 60),
            ("VSS", 69, 60),
        ]
        .map(|(n, x, y)| (n.into(), on_wire(&t, n, x, y)))
        .into(),
        display: ProbeDisplay {
            offsets: [
                ("IN [V]".into(), Point::new(-2_000_000, -2_000_000)),
                ("B [V]".into(), Point::new(0, 6_000_000)),
                ("OUT [V]".into(), Point::new(0, -2_000_000)),
            ]
            .into(),
            ..Default::default()
        },
        analysis: Transient,
        enabled: Some([Transient, Ac].into()),
        step: 100e-9,
        stop: 60e-6,
        start_hz: 0.1,
        end_hz: 1e6,
        per_decade: 100,
        outputs: [
            (
                Transient,
                vec![output("Input", "v(IN)", 1), output("Output", "v(OUT)", 2)],
            ),
            (
                Ac,
                vec![
                    output("Input", "db(v(IN))", 1),
                    output("Output", "db(v(OUT))", 1),
                    output("Phase input", "phase(v(IN))", 2),
                    output("Phase output", "phase(v(OUT))", 2),
                ],
            ),
        ]
        .into(),
        ..Default::default()
    };
    (state.clone(), s)
}

fn relay() -> (ProjectState, Setup) {
    let mut e = Engine::new(fixture::empty_project("Relay"));
    let parent = e.snapshot().schematic.sheets[0].id;
    run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "Channel".into(),
            position: p(20, 15),
        },
    );
    let id = e.snapshot().schematic.sheets[1].id;
    place(
        &mut e,
        id,
        &[
            ("Darlington sink", "U1", "Sink", 29, 34, 0),
            ("Relay NO", "K1", "Relay NO", 57, 34, 0),
            ("Load", "J1", "Load", 91, 34, 0),
        ],
    );
    let mut w = |name: &str, v: &[_]| wire(&mut e, id, name, v);
    w("EN", &[(9, 33), (24, 33)]);
    w("", &[(9, 33), (9, 56)]);
    w(
        "OUT",
        &[(24, 35), (20, 35), (20, 44), (46, 44), (46, 35), (50, 35)],
    );
    w("GND", &[(37, 29), (37, 33), (34, 33)]);
    w("VCC", &[(37, 39), (37, 35), (34, 35)]);
    w("VCC", &[(46, 23), (46, 33), (50, 33)]);
    w("LINE", &[(67, 23), (67, 33), (64, 33)]);
    w("LOAD", &[(64, 35), (74, 35), (74, 34), (85, 34)]);
    w("GND", &[(102, 40), (102, 34), (97, 34)]);
    w("VCC", &[(39, 53), (39, 56)]);
    w("LINE", &[(71, 53), (71, 56)]);
    for x in [9, 39, 71] {
        w("GND", &[(x, 74), (x, 70)]);
    }
    run(
        &mut e,
        Command::PlaceSheetInstance {
            parent,
            child: id,
            name: "Two".into(),
            position: p(47, 15),
        },
    );
    let state = e.snapshot();
    let (parts, t) = schematic_targets(state);
    let mut s = Setup {
        parts: bindings(&parts, &t),
        analysis: Analysis::Transient,
        step: 10e-6,
        stop: 0.07,
        sources: [("LINE", 12.), ("VCC", 5.), ("EN", 0.), ("EN_Two", 0.)]
            .map(|(n, dc)| Source {
                positive: n.into(),
                dc,
                ac: 0.,
                ..Default::default()
            })
            .into(),
        probes: ["EN", "EN_Two", "LOAD", "LOAD_Two", "OUT", "OUT_Two", "VCC"]
            .map(String::from)
            .into(),
        differential: vec![["VCC".into(), "OUT".into()], ["OUT".into(), "VCC".into()]],
        currents: ["K1", "K1_Two", "J1", "J1_Two"]
            .map(|r| PinProbe {
                reference: r.into(),
                pin: "1".into(),
            })
            .into(),
        pin_modes: [("I(J1-1) [A]".into(), PinMode::Both)].into(),
        sweep: Some(analysis::Sweep {
            target: "Source 1 DC".into(),
            from: 10.,
            to: 14.,
            step: 2.,
            ..Default::default()
        }),
        outputs: [(Analysis::Transient, vec![output("Divided", "v(LOAD)/2", 1)])].into(),
        ..Default::default()
    };
    // Repeated wires have identical geometry. Resolve the shared returns
    // and coil probe to a specific physical occurrence, just like the drives.
    let second = eda_engine::channels::views(&state.schematic, id)[1].0;
    let site = |x: i64, y: i64, two: bool| {
        let at = Point::new(x * 1_000_000, y * 1_000_000);
        let wire = state
            .schematic
            .wires
            .iter()
            .find(|w| w.vertices.contains(&at))
            .unwrap();
        let key = if two {
            eda_engine::channels::scoped(second, wire.id)
        } else {
            wire.id
        };
        (key, at)
    };
    for (src, x) in s.sources.iter_mut().zip([71, 39, 9, 9]) {
        src.drive.anchors = [56, 70].map(|y| {
            let (id, at) = site(x, y, src.positive == "EN_Two");
            Some(t.drive_anchor(id, at, None))
        });
        src.drive.offset = Point::new(5_000_000, 4_000_000);
    }
    let vcc = site(46, 33, false);
    let out = site(46, 35, false);
    for pair in &s.differential {
        let anchors = if pair[0] == "VCC" {
            [vcc, out]
        } else {
            [out, vcc]
        };
        s.difference_anchors.insert(difference_label(pair), anchors);
    }
    s.voltage_anchors.insert("VCC".into(), site(37, 39, false));
    for (net, x, y, dx, dy) in [
        ("EN", 13, 33, -4, -4),
        ("OUT", 21, 44, -6, 7),
        ("LOAD", 76, 34, -4, -4),
    ] {
        for suffix in ["", "_Two"] {
            let n = format!("{net}{suffix}");
            s.voltage_anchors.insert(n.clone(), on_wire(&t, &n, x, y));
            s.display.offsets.insert(
                format!("{n} [V]"),
                Point::new(dx * 1_000_000, dy * 1_000_000),
            );
        }
    }
    for (label, x, y) in [
        ("I(K1-1) [A]", 4, -19),
        ("I(K1_Two-1) [A]", 4, -19),
        ("I(J1-1) [A]", 0, -11),
        ("I(J1_Two-1) [A]", 0, -11),
        ("P(J1-1) [W]", 0, 11),
        ("VCC [V]", 3, 12),
        ("VCC − OUT [V]", -16, -16),
        ("minus VCC − OUT [V]", 1, 10),
        ("OUT − VCC [V]", 25, 15),
        ("minus OUT − VCC [V]", -16, -11),
    ] {
        s.display
            .offsets
            .insert(label.into(), Point::new(x * 1_000_000, y * 1_000_000));
    }
    for pair in &s.differential {
        s.display.styles.insert(
            difference_label(pair),
            ProbeStyle {
                alias: if pair[0] == "VCC" { "Coil" } else { "Reverse" }.into(),
                ..Default::default()
            },
        );
    }
    let mut signal = s.sources[2].signal();
    signal.params.family = drives::Family::Pwl;
    signal.params.points =
        drives::table("0,0\n0.01,0\n0.01001,3.3\n0.04,3.3\n0.04001,0\n0.07,0").unwrap();
    for source in &mut s.sources[2..] {
        source.assign(&signal, "tick").unwrap();
    }
    s.stimuli.insert("tick".into(), signal);
    (state.clone(), s)
}

fn reopen(dir: &Path, name: &str, (state, s): (ProjectState, Setup)) -> (ProjectState, Setup) {
    let folder = dir.join(name);
    fs::create_dir(&folder).unwrap();
    let path = folder.join(format!("{name}.cfproj"));
    save_all(&path, &state).unwrap();
    let file = path.with_extension("cfsim");
    save(&file, &s).unwrap();
    let loaded = load_project(&path).unwrap();
    let setup = load(&file).unwrap();
    assert_eq!(s, setup);
    let (parts, t) = schematic_targets(&loaded);
    assert_eq!(
        data::digest(&parts).unwrap(),
        data::digest(&catalog(&state)).unwrap()
    );
    for src in &setup.sources {
        for (anchor, n) in src.drive.anchors.iter().zip([&src.positive, &src.negative]) {
            let a = anchor.as_ref().unwrap();
            assert_eq!(t.resolve_drive(a), Some((a.at, n.as_str())));
        }
    }
    t.prepare(&parts, &setup).unwrap();
    (loaded, setup)
}

#[test]
fn replay_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::env::var_os("COPPERFOLD_REPLAY_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| tmp.path().into());
    let (f, s) = reopen(&root, "Filter", filter());
    let (c, t) = schematic_targets(&f);
    for (r, nets) in [
        ("R1", vec!["IN", "A"]),
        ("R2", vec!["A", "B"]),
        ("C1", vec!["A", "OUT"]),
        ("C2", vec!["B", "VSS"]),
        ("U1", vec!["B", "OUT", "OUT", "VDD", "VSS"]),
    ] {
        assert_eq!(mapped(&c, &s, r), nets);
    }
    assert_eq!(c["U1"].value, "1Meg");
    assert_eq!(c["C2"].value, "56p");
    let mut broken = s.clone();
    broken.sources[0].drive.anchors[1].as_mut().unwrap().id = Id::nil();
    assert!(t.prepare(&c, &broken).is_err());
    broken = s.clone();
    broken.ground = "Absent".into();
    assert!(t.prepare(&c, &broken).is_err());
    broken = s.clone();
    broken.probes[0] = "Absent".into();
    assert!(t.prepare(&c, &broken).is_err());
    t.study(&c, &s, Analysis::Ac).unwrap();

    let (d, s) = reopen(&root, "Relay", relay());
    for state in [&d, &f] {
        for finding in eda_engine::checks::erc(state) {
            println!("{} {}", state.manifest.name, finding.rule_id);
            assert!(!matches!(
                finding.rule_id.as_str(),
                "ERC_OUTSIDE_SHEET" | "ERC_FLOATING_NET_LABEL"
            ));
        }
    }
    let (c, t) = schematic_targets(&d);
    let second = eda_engine::channels::views(&d.schematic, d.schematic.sheets[1].id)[1].0;
    for src in &s.sources {
        for anchor in &src.drive.anchors {
            let id = anchor.as_ref().unwrap().id;
            let is_second = d
                .schematic
                .wires
                .iter()
                .any(|w| eda_engine::channels::scoped(second, w.id) == id);
            assert_eq!(is_second, src.positive == "EN_Two");
        }
    }
    for pair in &s.differential {
        for (net, (id, at)) in pair
            .iter()
            .zip(s.difference_anchors[&difference_label(pair)])
        {
            assert!(d.schematic.wires.iter().any(|w| w.id == id));
            assert!(t.voltage_at(net, id, at));
        }
    }
    assert_eq!(c.len(), 6);
    for suffix in ["", "_Two"] {
        let out = format!("OUT{suffix}");
        let load = format!("LOAD{suffix}");
        assert_eq!(
            mapped(&c, &s, &format!("K1{suffix}")),
            ["VCC", &out, "LINE", &load]
        );
        assert_eq!(
            mapped(&c, &s, &format!("U1{suffix}")),
            [format!("EN{suffix}"), out, "GND".into(), "VCC".into()]
        );
        assert_eq!(mapped(&c, &s, &format!("J1{suffix}")), [load, "GND".into()]);
    }
    let mut bad = s.clone();
    bad.parts.retain(|b| b.reference != "K1_Two");
    assert!(
        t.summary(&c, &bad)
            .iter()
            .any(|line| line.contains("no model") && line.ends_with("K1_Two"))
    );
    assert!(t.prepare(&c, &bad).is_err());
    bad = s.clone();
    assignment(&mut bad, "K1_Two").pins.swap(2, 3);
    assert_eq!(
        mapped(&c, &bad, "K1_Two"),
        ["VCC", "OUT_Two", "LOAD_Two", "LINE"]
    );
    assignment(&mut bad, "K1_Two").pins[3] = "4".into();
    t.track(
        bad.parts
            .iter_mut()
            .find(|b| b.reference == "K1_Two")
            .unwrap(),
    );
    assert!(t.prepare(&c, &bad).is_err());
    let mut anchored = s.clone();
    let (wire_id, at) = on_wire(&t, "LOAD", 74, 35);
    anchored
        .voltage_anchors
        .insert("LOAD".into(), (wire_id, at));
    t.prepare(&c, &anchored).unwrap();
    let mut e = Engine::new(d.clone());
    run(
        &mut e,
        Command::SetWireVertices {
            wire_id,
            vertices: vec![p(64, 35), p(73, 35), p(73, 34), p(85, 34)],
        },
    );
    let (moved, after) = schematic_targets(e.snapshot());
    after.prepare(&moved, &s).unwrap();
    assert!(
        after
            .prepare(&moved, &anchored)
            .unwrap_err()
            .to_string()
            .contains("LOAD anchor")
    );
    let transaction_id = e.undo_tip().unwrap();
    run(&mut e, Command::Undo { transaction_id });
    let (restored, after) = schematic_targets(e.snapshot());
    after.prepare(&restored, &anchored).unwrap();
    let selected = channel(&d, &s);
    let (one, targets) = scoped_targets(&d, &selected.scope);
    assert_eq!(one.len(), 3);
    assert!(one.contains_key("K1"));
    let mut floating = selected.clone();
    floating.ground = "Absent".into();
    assert!(targets.prepare(&one, &floating).is_err());
    targets.prepare(&one, &selected).unwrap();
    t.prepare(&c, &s).unwrap();
}
fn mapped<'a>(c: &'a Catalog, s: &Setup, r: &str) -> Vec<&'a str> {
    s.parts
        .iter()
        .find(|b| b.reference == r)
        .unwrap()
        .pins()
        .iter()
        .map(|&pin| c[r].pins[pin].as_str())
        .collect()
}
fn assignment<'a>(s: &'a mut Setup, r: &str) -> &'a mut spice::Assignment {
    let b = s.parts.iter_mut().find(|b| b.reference == r).unwrap();
    let Model::Spice(a) = &mut b.model else {
        panic!()
    };
    a
}
fn channel(d: &ProjectState, s: &Setup) -> Setup {
    let mut a = s.clone();
    let child = d.schematic.sheets[1].id;
    a.scope.document = Some(child);
    a.scope.occurrence = Some(eda_engine::channels::views(&d.schematic, child)[0].0);
    a.sources[3].enabled = false;
    a.probes.retain(|n| !n.ends_with("_Two"));
    a.currents.retain(|p| !p.reference.ends_with("_Two"));
    a
}

fn trace<'a>(p: &'a Plot, label: &str) -> &'a Trace {
    p.traces
        .iter()
        .find(|v| v.label == label)
        .unwrap_or_else(|| panic!("missing {label}"))
}
fn near(y: f64, want: f64, tolerance: f64) {
    assert!(
        (y - want).abs() <= tolerance,
        "{y} expected {want} ± {tolerance}"
    );
}

fn acquire(state: &ProjectState, s: &Setup) -> data::Chart {
    let (c, t) = scoped_targets(state, &s.scope);
    let d = t.prepare(&c, s).unwrap();
    let active = t.active_setup(s).unwrap();
    let mut passes = vec![];
    d.run_into(&analysis::Progress::default(), &mut passes)
        .unwrap();
    let info = std::process::Command::new(solver())
        .arg("--version")
        .output()
        .unwrap();
    let version = String::from_utf8(info.stdout)
        .unwrap()
        .lines()
        .find(|l| l.contains("ngspice-"))
        .unwrap()
        .to_owned();
    println!("{version}");
    let chart = data::Chart::new(data::Capture {
        project: state.manifest.name.clone(),
        design: data::digest(&c).unwrap(),
        date: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string(),
        solver: version,
        catalog: c,
        setup: active,
        decks: d.inputs(),
        expected: d.expected(),
        failure: None,
        passes,
    });
    assert!(chart.errors.is_empty(), "{:?}", chart.errors);
    chart
}

use std::f64::consts::TAU;
fn transient(p: &Plot) {
    let vin = |t: f64| 5. * (TAU * 50_000. * t).sin();
    // Ideal follower, x = V(A)-V(OUT), y = V(B). KCL at A and B.
    // Integrate by midpoint independently of the solver's adaptive time mesh.
    let derivative = |t, x: f64, y: f64| ((vin(t) - 2. * x - y) / 11.2e-6, x / 5.6e-6);
    let (mut t, mut x, mut y) = (0., 0., 0.);
    let get = |n: &str, i: usize| trace(p, n).values[i];
    assert_eq!(p.axis[0], 0.);
    near(get("B [V]", 0) - get("VSS [V]", 0), 5., 1e-6);
    near(get("OUT [V]", 0), 0., 1e-6);
    let mut extrema = [(f64::INFINITY, f64::NEG_INFINITY); 3];
    let mut max_err: f64 = 0.;
    for (i, &u) in p.axis.iter().enumerate() {
        near(get("VSS [V]", i), -5., 1e-6);
        near(get("VDD [V]", i), 5., 1e-6);
        near(get("IN [V]", i), vin(u), 1e-7);
        while t < u {
            let h = (u - t).min(1e-9);
            let (a, b) = derivative(t, x, y);
            let (dx, dy) = derivative(t + h / 2., x + h * a / 2., y + h * b / 2.);
            x += dx * h;
            y += dy * h;
            t += h;
        }
        let out = get("OUT [V]", i);
        near(out, y, 0.002);
        max_err = max_err.max((out - y).abs());
        let e = &mut extrema[((u / 20e-6) as usize).min(2)];
        e.0 = e.0.min(out);
        e.1 = e.1.max(out);
    }
    near(t, 60e-6, 1e-12);
    near(extrema[0].1, 1.663, 0.003);
    near(extrema[2].0, -0.843, 0.003);
    near(extrema[2].1, 0.773, 0.003);
    println!("Transient max error {max_err} V, cycle extrema {extrema:?}");
}

fn response(chart: &mut data::Chart, r: f64) -> f64 {
    let p = &chart.run.passes[0];
    let v = trace(p, "OUT [V]");
    assert_eq!(p.axis.len(), 701);
    let mut worst: f64 = 0.;
    let lines = chart.render().unwrap();
    let db = &lines[1].wave;
    for (i, &f) in p.axis.iter().enumerate() {
        near(f, 0.1 * 10f64.powf(i as f64 / 100.), f * 1e-7);
        let w = TAU * f;
        let a = 1. - (w * r).powi(2) * 56e-12 * 112e-12;
        let b = w * 56e-12 * 2. * r;
        let den = a * a + b * b;
        let (sin, cos) = v.phase_deg[i].to_radians().sin_cos();
        let err = (v.values[i] * cos - a / den).hypot(v.values[i] * sin + b / den);
        near(err, 0., 1e-5);
        worst = worst.max(err);
        near(db.y[i], 20. * v.values[i].log10(), 1e-8);
        near(lines[3].wave.y[i], v.phase_deg[i], 1e-7);
    }
    near(v.values[0], 1e6 / 1_000_001., 1e-8);
    let i = db.y.iter().position(|&y| y <= db.y[0] - 3.).unwrap();
    let corner = 1. / (TAU * r * (56e-12_f64 * 112e-12).sqrt());
    near(v.phase_deg[i], -90., 2.);
    let mut lo = p.axis[i - 1];
    let mut hi = p.axis[i];
    for _ in 0..32 {
        let mid = (lo + hi) / 2.;
        if db.sample(mid).unwrap() - db.y[0] < -3. {
            hi = mid
        } else {
            lo = mid
        }
    }
    near(lo, corner, 0.003 * corner);
    near(
        db.sample(lo).unwrap() - db.sample(p.axis[0]).unwrap(),
        -3.,
        1e-8,
    );
    chart.view.cursors = [p.axis[0], lo].map(|x| Some(data::Cursor { line: 1, x }));
    println!("AC worst complex error {worst}, -3 dB at {lo} Hz");
    lo
}

#[test]
#[ignore = "requires ngspice"]
fn powered_filter() {
    let dir = tempfile::tempdir().unwrap();
    let (state, mut s) = reopen(dir.path(), "Filter", filter());
    let mut doc = data::Document::default();
    doc.accept(acquire(&state, &s));
    transient(&doc.charts[0].run.passes[0]);
    s.analysis = Analysis::Ac;
    let (parts, targets) = schematic_targets(&state);
    let stop = analysis::Progress::default();
    stop.cancel();
    let mut partial = vec![];
    assert!(
        targets
            .prepare(&parts, &s)
            .unwrap()
            .run_into(&stop, &mut partial)
            .is_err()
    );
    assert!(partial.is_empty());
    let mut ac = acquire(&state, &s);
    let first = response(&mut ac, 100e3);
    ac.locked = true;
    doc.accept(ac);
    let file = dir.path().join("Filter.cfsdf");
    data::save(&file, &doc, false).unwrap();
    let mut opened = data::load(&file).unwrap();
    assert_eq!(data::digest(&opened).unwrap(), data::digest(&doc).unwrap());
    let component_ids = state
        .schematic
        .components
        .iter()
        .filter(|c| c.designator.starts_with('R'))
        .map(|c| c.id)
        .collect();
    let mut e = Engine::new(state);
    run(
        &mut e,
        Command::SetComponentValues {
            component_ids,
            value: "200k".into(),
        },
    );
    let (parts, t) = schematic_targets(e.snapshot());
    assert!(t.prepare(&parts, &s).is_err());
    s.parts = bindings(&parts, &t);
    let mut revised = acquire(e.snapshot(), &s);
    near(response(&mut revised, 200e3), first / 2., 2.);
    opened.accept(revised);
    assert_eq!(opened.charts.len(), 3);
    assert_eq!(
        data::digest(&opened.charts[1]).unwrap(),
        data::digest(&doc.charts[1]).unwrap()
    );
}

fn check_load(chart: &data::Chart, ohms: f64, both: bool) {
    assert_eq!(chart.run.passes.len(), 3);
    for (k, p) in chart.run.passes.iter().enumerate() {
        let feed = 10. + k as f64 * 2.;
        let selected = chart.run.setup.scope.document.is_some();
        if selected {
            assert!(!p.traces.iter().any(|t| t.label.contains("_Two")));
        }
        let derived = chart.project(&chart.lines[k]).unwrap();
        for when in [0.005, 0.035, 0.07] {
            let i = p
                .axis
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (*a - when).abs().total_cmp(&(*b - when).abs()))
                .unwrap()
                .0;
            near(p.axis[i], when, 10e-6);
            let get = |n: &str| trace(p, n).values[i];
            for (suffix, r) in [("", ohms), ("_Two", 240.)] {
                if selected && !suffix.is_empty() {
                    continue;
                }
                let active = when == 0.035 && (suffix.is_empty() || both);
                let want = if active { feed * r / (r + 0.1) } else { 0. };
                let coil = if active { 5. / 73. } else { 0. };
                near(
                    get(&format!("EN{suffix} [V]")),
                    if active { 3.3 } else { 0. },
                    1e-6,
                );
                near(get(&format!("LOAD{suffix} [V]")), want, 1e-5);
                near(get(&format!("I(K1{suffix}-1) [A]")), coil, 1e-6);
                near(get(&format!("I(J1{suffix}-1) [A]")), want / r, 1e-6);
                if suffix.is_empty() {
                    near(get("P(J1-1) [W]"), want * want / r, 1e-6);
                    near(get("VCC − OUT [V]"), 63. * coil, 1e-5);
                    near(get("OUT − VCC [V]"), -63. * coil, 1e-5);
                    near(derived.wave.y[i], want / 2., 1e-5);
                }
            }
        }
    }
}

#[test]
#[ignore = "requires ngspice"]
fn repeated_relay() {
    let root = tempfile::tempdir().unwrap();
    let (state, mut s) = reopen(root.path(), "Relay", relay());
    let board = data::digest(&state.pcb).unwrap();
    check_load(&acquire(&state, &channel(&state, &s)), 240., false);
    let shared = s.sources[3].clone();
    for [t, y] in &shared.params.points {
        near(shared.sample(*t), *y, 1e-8);
    }
    check_load(&acquire(&state, &s), 240., true);
    s.sources[3] = Source {
        positive: "EN_Two".into(),
        drive: drives::Drive {
            anchors: shared.drive.anchors.clone(),
            offset: shared.drive.offset,
            ..Default::default()
        },
        ac: 0.,
        ..Default::default()
    };
    let mut old = acquire(&state, &s);
    check_load(&old, 240., false);
    old.locked = true;
    let exported = data::exchange::export(&old.render().unwrap(), false, b',').unwrap();
    let mut doc = data::Document::default();
    doc.accept(old);
    let load = generic::LIBRARY.iter().find(|k| k.name == "Load").unwrap();
    assignment(&mut s, "J1").asset = load.asset(&[120.]).unwrap();
    let (_, t) = schematic_targets(&state);
    t.track(s.parts.iter_mut().find(|b| b.reference == "J1").unwrap());
    let (updated, mut s) = reopen(root.path(), "Revised", (state, s));
    assert_eq!(data::digest(&updated.pcb).unwrap(), board);
    let revised = acquire(&updated, &s);
    check_load(&revised, 120., false);
    doc.accept(revised);
    assert_eq!(doc.charts.len(), 2);
    assert_eq!(
        data::exchange::export(&doc.charts[0].render().unwrap(), false, b',').unwrap(),
        exported
    );
    s.sources[3] = shared;
    check_load(&acquire(&updated, &s), 120., true);
}

#[test]
#[ignore = "requires ngspice"]
fn power_io_revision() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state = load_project(&root.join("power_io_routed/power_io.edaproj")).unwrap();
    let mut s = load(&root.join("simulation/power-io-divider.edasim")).unwrap();
    let (parts, t) = schematic_targets(&state);
    for (drive, expected, pass) in [(5., 1.25, true), (4., 1.25, false), (4., 1., true)] {
        s.sources[0].dc = drive;
        s.dc_checks[0].expected = expected;
        if expected == 1. {
            s.dc_checks[0].source = "4 V times 1/4".into();
        }
        let plot = t.prepare(&parts, &s).unwrap().run().unwrap();
        assert_eq!(plot.comparisons[0].passed, pass);
        near(trace(&plot, "IO_IN [V]").values[0], drive / 4., 1e-8);
        near(trace(&plot, "I(V1) [A]").values[0], -drive / 4000., 1e-9);
    }
}

// Exercise runtime absence separately without mutating process-wide environment.
#[test]
fn missing_solver() {
    if std::env::var_os("COPPERFOLD_REPLAY_MISSING").is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "missing_solver"])
                .env("COPPERFOLD_REPLAY_MISSING", "1")
                .env("COPPERFOLD_NGSPICE", dir.path().join("missing"))
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let (state, s) = filter();
    let (parts, t) = schematic_targets(&state);
    let d = t.prepare(&parts, &s).unwrap();
    let error = d.run().unwrap_err();
    assert!(format!("{error:#}").contains("COPPERFOLD_NGSPICE"));
    t.prepare(&parts, &s).unwrap();
}

#[test]
fn release_erc_identifies_virtual_placements() {
    let mut engine = Engine::new(fixture::empty_project("Virtual"));
    let sheet = engine.snapshot().schematic.sheets[0].id;
    let flagged = |s: &ProjectState| {
        eda_engine::checks::erc(s)
            .into_iter()
            .filter(|f| f.rule_id == "ERC_VIRTUAL_COMPONENT")
            .flat_map(|f| f.object_ids)
            .collect::<Vec<_>>()
    };
    assert!(flagged(engine.snapshot()).is_empty());
    place(&mut engine, sheet, &[("Resistor", "R1", "100k", 28, 35, 0)]);
    assert_eq!(
        flagged(engine.snapshot()),
        vec![engine.snapshot().schematic.components[0].id]
    );
}
