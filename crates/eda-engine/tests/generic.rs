use eda_engine::{
    Command, Coordinate, Engine, assembly, checks, eco, export, fixture,
    generic::{self, Spec, Target},
    simulation::{self as sim, Analysis, Binding, Model, Setup, Source, spice},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, Unit};
fn at(x: i64, y: i64) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Native,
    }
}
fn add(e: &mut Engine, s: Spec, name: &str) -> Id {
    let sheet_id = e.snapshot().schematic.sheets[0].id;
    let i = e.snapshot().schematic.components.len() as i64;
    let target = Target::Place {
        sheet_id,
        designator: name.into(),
        position: at(
            15_000_000 + (i % 4) * 25_000_000,
            15_000_000 + (i / 4) * 25_000_000,
        ),
        rotation: 0,
        mirrored: false,
        cut_wire: None,
    };
    e.execute(
        e.revision(),
        Command::PutGeneric {
            spec: Box::new(s),
            target,
        },
    )
    .unwrap();
    e.snapshot().schematic.components.last().unwrap().id
}
fn edit(e: &mut Engine, s: Spec, component_id: Id) {
    e.execute(
        e.revision(),
        Command::PutGeneric {
            spec: Box::new(s),
            target: Target::Edit {
                component_id,
                reselected_order: false,
            },
        },
    )
    .unwrap();
}
#[test]
fn reviewed_order_identity_and_shared_definitions() {
    let mut e = Engine::new(fixture::empty_project("ratings"));
    let mut s = generic::search("20k 0805").remove(0);
    assert_eq!(s.value, "20k");
    assert_eq!(s.package, "0805");
    let id = add(&mut e, s.clone(), "R1");
    assert!(
        checks::erc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_GENERIC_COMPONENT")
    );
    let sym = e.snapshot().schematic.components[0].symbol_id;
    let example = &eda_engine::sourcing::examples().0[0];
    s.package = "0603".into();
    s.ratings.power_mw = 10000;
    assert!(s.match_resistor(&example.resistor, "Test", "A").is_err());
    s.ratings.power_mw = 10;
    let mut smaller = example.resistor.clone();
    smaller.package = "0201 (0603 Metric)".into();
    assert!(s.match_resistor(&smaller, "Test", "B").is_err());

    s.match_resistor(&example.resistor, "Test", "A").unwrap();
    s.ratings.reviewed = true;
    edit(&mut e, s.clone(), id);
    add(&mut e, s.clone(), "R2");
    assert_eq!(assembly::bill_of_materials(e.snapshot()).len(), 1);
    let mut stale = s.clone();
    stale.value = "33k".into();
    let rev = e.revision();
    assert!(
        e.execute(
            rev,
            Command::PutGeneric {
                spec: Box::new(stale),
                target: Target::Edit {
                    component_id: id,
                    reselected_order: false
                }
            }
        )
        .is_err()
    );
    assert_eq!(rev, e.revision());
    s.ratings.power_mw = 20;
    s.match_resistor(&example.resistor, "Test", "A").unwrap();
    s.ratings.reviewed = true;
    e.execute(
        rev,
        Command::PutGeneric {
            spec: Box::new(s.clone()),
            target: Target::Edit {
                component_id: id,
                reselected_order: true,
            },
        },
    )
    .unwrap();
    assert_eq!(
        e.snapshot().schematic.components[0].part_options.generic,
        Some(s.ratings.clone())
    );
    add(&mut e, s, "R3");
    assert_eq!(assembly::bill_of_materials(e.snapshot()).len(), 2);
    assert!(assembly::bom_csv(e.snapshot()).contains(&example.resistor.mpn));
    assert!(
        e.snapshot()
            .schematic
            .components
            .iter()
            .all(|c| c.symbol_id == sym)
    );
    assert!(
        !checks::erc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_GENERIC_COMPONENT")
    );
    e.execute(
        e.revision(),
        Command::SetComponent {
            component_id: id,
            value: Some("1k".into()),
            designator: None,
            footprint_id: None,
        },
    )
    .unwrap();
    let r = e.snapshot().schematic.components[0]
        .part_options
        .generic
        .as_ref()
        .unwrap();
    assert!(!r.reviewed && r.mpn.is_empty());
}
type Device = (&'static str, &'static str, &'static str, &'static str);
const CIRCUITS: &[(&str, &[Device])] = &[
    (
        "timer",
        &[
            ("555", "U1", "", "GND TIME OUT VCC CTRL TIME DIS VCC"),
            ("r", "R1", "1k", "VCC DIS"),
            ("r", "R2", "10k", "DIS TIME"),
            ("c", "C1", "100nF", "TIME GND"),
            ("c", "C2", "10nF", "CTRL GND"),
            ("r", "R3", "10k", "OUT GND"),
        ],
    ),
    (
        "regulator",
        &[
            ("reg", "U1", "", "VCC GND OUT"),
            ("c", "C1", "330nF", "VCC GND"),
            ("c", "C2", "100nF", "OUT GND"),
            ("r", "R1", "1k", "OUT GND"),
        ],
    ),
    (
        "driver",
        &[
            ("npn", "Q1", "", "BASE GND COIL"),
            ("r", "R1", "470", "VCC BASE"),
            ("relay", "K1", "", "VCC COIL VCC OUT"),
            ("r", "R2", "1k", "OUT GND"),
        ],
    ),
    (
        "amplifier",
        &[
            ("opamp", "U1", "", "- FB IN GND - OUT VCC -"),
            ("r", "R1", "10k", "OUT FB"),
            ("r", "R2", "10k", "FB GND"),
            ("r", "R3", "40k", "VCC IN"),
            ("r", "R4", "10k", "IN GND"),
        ],
    ),
    (
        "logic",
        &[
            ("nand", "U1", "", "VCC GND GND OUT VCC"),
            ("r", "R1", "10k", "OUT GND"),
        ],
    ),
];
fn circuit(name: &str, devices: &[Device]) -> Engine {
    let mut e = Engine::new(fixture::empty_project(name));
    let sheet_id = e.snapshot().schematic.sheets[0].id;
    for &(key, reference, value, nets) in devices.iter().chain(
        [(
            "dc",
            "V1",
            if name == "regulator" { "9V" } else { "5V" },
            "VCC GND",
        )]
        .iter(),
    ) {
        let mut spec = generic::family(key).unwrap().draft();
        if !value.is_empty() {
            spec.value = value.into()
        }
        spec.ratings.reviewed = true;
        let pins = generic::family(key)
            .unwrap()
            .part(&spec.package)
            .unwrap()
            .symbol
            .pins;
        add(&mut e, spec, reference);
        let Point { x, y } = e.snapshot().schematic.components.last().unwrap().position;
        assert_eq!(pins.len(), nets.split_whitespace().count());
        for (pin, net) in pins.iter().zip(nets.split_whitespace()) {
            if net == "-" {
                continue;
            }
            e.execute(
                e.revision(),
                Command::PlaceNetLabel {
                    sheet_id,
                    position: at(x + pin.position.x, y + pin.position.y),
                    name: net.into(),
                },
            )
            .unwrap();
        }
    }
    e
}
fn deck(name: &str, e: &Engine) -> sim::Deck {
    let (catalog, targets) = sim::schematic_targets(e.snapshot());
    let mut setup = Setup {
        sources: vec![Source {
            positive: "VCC".into(),
            dc: if name == "regulator" { 9. } else { 5. },
            ..Default::default()
        }],
        probes: vec!["OUT".into()],
        ..Default::default()
    };
    for (reference, p) in &catalog {
        if reference == "V1" {
            continue;
        }
        if let Some(models) = targets.models.get(reference) {
            let mut m = spice::Assignment::suggest(models[0].clone(), p).unwrap();
            m.reviewed = true;
            setup.parts.push(Binding {
                instance: Default::default(),
                reference: reference.clone(),
                positive: String::new(),
                negative: String::new(),
                model: Model::Spice(Box::new(m)),
            });
        } else {
            setup.parts.push(Binding::suggest(reference, p).unwrap())
        }
    }
    if name == "timer" {
        setup.analysis = Analysis::Transient;
        setup.step = 1e-6;
        setup.stop = 0.01;
        setup.sources[0].pulse = true;
        setup.sources[0].period = 0.1;
        setup.sources[0].dc = 0.;
        setup.sources[0].high = 5.;
    }
    sim::prepare(&catalog, &setup).unwrap_or_else(|err| panic!("{name} {err}"))
}
#[test]
fn five_capture_to_board_workflows() {
    for &(name, devices) in CIRCUITS {
        let mut e = circuit(name, devices);
        let findings = checks::erc(e.snapshot());
        assert!(findings.is_empty(), "{name} {findings:?}");
        eprintln!(
            "{name} ERC {:?}",
            findings.iter().map(|f| &f.rule_id).collect::<Vec<_>>()
        );
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        let result = e
            .execute(
                e.revision(),
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .unwrap();
        assert!(result.pending_eco_row_ids.is_empty());
        assert_eq!(e.snapshot().pcb.components.len(), devices.len() + 1);
        let ids: Vec<_> = e.snapshot().pcb.components.iter().map(|c| c.id).collect();
        for (i, component_id) in ids.into_iter().enumerate() {
            let i = i as i64;
            e.execute(
                e.revision(),
                Command::MovePcbComponent {
                    component_id,
                    position: at(
                        3_000_000 + (i % 3) * 6_500_000,
                        2_200_000 + (i / 3) * 3_800_000,
                    ),
                    rotation: 0.into(),
                    bottom: false,
                },
            )
            .unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("circuit.edaproj");
        save_all(&project, e.snapshot()).unwrap();
        let loaded = Engine::new(load_project(&project).unwrap());
        assert_eq!(
            loaded.snapshot().schematic.components,
            e.snapshot().schematic.components
        );
        assert!(
            eco::propose(loaded.snapshot(), loaded.revision())
                .rows
                .is_empty()
        );
        assert!(assembly::bom_csv(loaded.snapshot()).contains("Reviewed"));
        let files = export::generate(
            loaded.snapshot(),
            loaded.revision(),
            &dir.path().join("outputs"),
        )
        .unwrap();
        assert!(!files.files.is_empty());
        for file in files.files {
            let bytes = std::fs::read(dir.path().join("outputs").join(file.path)).unwrap();
            assert_eq!(bytes.len(), file.size);
            assert!(!bytes.is_empty());
        }
        let drc = checks::drc(loaded.snapshot());
        assert!(
            drc.iter().all(|f| f.rule_id == "DRC_UNROUTED"),
            "{name} {drc:?}"
        );
        eprintln!(
            "{name} DRC {:?}",
            drc.iter()
                .map(|f| &f.rule_id)
                .collect::<std::collections::BTreeSet<_>>()
        );
        deck(name, &loaded);
    }
}
#[test]
#[ignore = "requires ngspice"]
fn five_operating_results() {
    for &(name, devices) in CIRCUITS {
        let plot = deck(name, &circuit(name, devices)).run().unwrap();
        let out = &plot
            .traces
            .iter()
            .find(|t| t.label == "OUT [V]")
            .unwrap()
            .values;
        let low = out.iter().copied().fold(f64::INFINITY, f64::min);
        let high = out.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        eprintln!("{name} {low}..{high}");
        match name {
            "timer" => assert!(
                low < 0.1
                    && high > 4.5
                    && out.windows(2).filter(|w| w[0] < 2.5 && w[1] >= 2.5).count() >= 3
            ),
            "amplifier" => assert!((high - 2.).abs() < 0.01),
            _ => assert!((high - 5.).abs() < 0.05),
        }
    }
}

#[test]
fn routed_rc_board_exports_after_reopening() {
    let mut e = circuit(
        "rc",
        &[
            ("r", "R1", "1k", "VCC OUT"),
            ("c", "C1", "100nF", "OUT GND"),
        ],
    );
    assert!(checks::erc(e.snapshot()).is_empty());
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    let half = generic::pattern("0603").unwrap().pads[1].position.x;
    for (name, x, y) in [
        ("R1", 6_000_000 + half, 8_000_000),
        ("C1", 10_000_000 - half, 8_000_000),
        ("V1", 8_000_000, 4_000_000),
    ] {
        let component_id = e
            .snapshot()
            .pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap()
            .id;
        e.execute(
            e.revision(),
            Command::MovePcbComponent {
                component_id,
                position: at(x, y),
                rotation: 0.into(),
                bottom: false,
            },
        )
        .unwrap();
    }
    for (name, vertices) in [
        (
            "VCC",
            vec![
                at(7_500_000, 4_000_000),
                at(6_000_000, 5_500_000),
                at(6_000_000, 8_000_000),
            ],
        ),
        (
            "OUT",
            vec![
                at(6_000_000 + 2 * half, 8_000_000),
                at(10_000_000 - 2 * half, 8_000_000),
            ],
        ),
        (
            "GND",
            vec![
                at(8_500_000, 4_000_000),
                at(10_000_000, 5_500_000),
                at(10_000_000, 8_000_000),
            ],
        ),
    ] {
        let net_id = e
            .snapshot()
            .pcb
            .nets
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .id;
        e.execute(
            e.revision(),
            Command::CommitRoute {
                net_id,
                vertices,
                layer: eda_model::Layer::TopCopper,
                width: "0.25".into(),
                width_unit: Unit::Millimeter,
                radius_um: None,
                auto_neck: false,
                remove_antennas: false,
                loop_removal: Default::default(),
                walkaround: false,
                push_vias: false,
                push_obstacles: false,
            },
        )
        .unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let before = e.snapshot().clone();
    let c = &before
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let mut s = Spec::from_component(&before, c).unwrap();
    s.mode = generic::SymbolMode::Iec;
    edit(&mut e, s, c.id);
    assert_eq!(e.snapshot().pcb, before.pcb);
    assert_eq!(e.snapshot().symbols, before.symbols);
    assert_eq!(
        eda_engine::connectivity::compile(&before),
        eda_engine::connectivity::compile(e.snapshot())
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let path = dir.path().join("rc.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = Engine::new(load_project(&path).unwrap());
    assert_eq!(
        reopened.snapshot().schematic.components,
        e.snapshot().schematic.components
    );
    let findings = checks::drc(reopened.snapshot());
    assert!(findings.is_empty(), "{findings:?}");
    let output = export::generate(
        reopened.snapshot(),
        reopened.revision(),
        &dir.path().join("out"),
    )
    .unwrap();
    assert_eq!(output.validation_status, "passed");
    assert!(output.files.iter().any(|f| f.path.ends_with(".gbr")));
    assert!(output.files.iter().any(|f| f.path.ends_with(".drl")));
}

#[test]
fn topology_and_undo_are_atomic() {
    let mut engine = Engine::new(fixture::empty_project("undo"));
    let sheet_id = engine.snapshot().schematic.sheets[0].id;
    let before = engine.snapshot().clone();
    let mut spec = generic::family("header").unwrap().draft();
    let result = engine
        .execute(
            engine.revision(),
            Command::PutGeneric {
                spec: Box::new(spec.clone()),
                target: Target::Place {
                    sheet_id,
                    designator: "J1".into(),
                    rotation: 90,
                    position: at(10_000_000, 10_000_000),
                    mirrored: false,
                    cut_wire: None,
                },
            },
        )
        .unwrap();
    spec.package = "Row3".into();
    let rev = engine.revision();
    assert!(
        engine
            .execute(
                rev,
                Command::PutGeneric {
                    spec: Box::new(spec),
                    target: Target::Edit {
                        reselected_order: false,
                        component_id: result.changed_object_ids[0]
                    }
                }
            )
            .is_err()
    );
    assert_eq!(engine.revision(), rev);
    engine
        .execute(
            rev,
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    let after = engine.snapshot();
    assert_eq!(after.schematic.components, before.schematic.components);
    assert_eq!(after.symbols.symbols, before.symbols.symbols);
    assert_eq!(after.footprints.footprints, before.footprints.footprints);
}

#[test]
fn symbol_modes_preserve_all_electrical_and_simulation_details() {
    use generic::SymbolMode::*;
    assert!(Inherit.iec(true) && !Inherit.iec(false) && Iec.iec(false) && !Ansi.iec(true));
    let mut count = 0;
    for f in generic::ALL {
        let spec = f.draft();
        let part = f.part(&spec.package).unwrap();
        let a = generic::display_symbol(&part.symbol, false);
        let b = generic::display_symbol(&part.symbol, true);
        for display in [&a, &b] {
            assert_eq!(display.pins, part.symbol.pins);
            assert_eq!(display.import, part.symbol.import);
            assert_eq!(display.id, part.symbol.id);
            assert!(display.annotations.iter().all(|t| t.valid()));
        }
        let differs = a
            .artwork
            .iter()
            .map(|s| &s.vertices)
            .ne(b.artwork.iter().map(|s| &s.vertices));
        assert_eq!(differs, generic::has_modes(f), "{}", f.key);
        if differs {
            count += 1;
            let copy = f.custom_copy(&spec.package, true).unwrap();
            assert_eq!(copy.symbol.annotations, b.annotations);
        }
        if let Some(mark) = match f.key {
            "nand" | "and" => Some("&"),
            "xor" | "xnor" => Some("=1"),
            "or" | "nor" => Some("≥1"),
            "buffer" | "tri" | "not" | "schmitt" => Some("1"),
            _ => None,
        } {
            assert_eq!(b.annotations[0].value, mark);
        }
    }
    assert_eq!(count, 30);
    assert_eq!(generic::ALL.len(), 98);
}
#[test]
fn graphical_mode_is_per_placement_and_undoable() {
    use generic::SymbolMode::*;
    let mut e = Engine::new(fixture::empty_project("modes"));
    let mut spec = generic::family("r").unwrap().draft();
    spec.ratings.reviewed = true;
    spec.mode = Ansi;
    let first = add(&mut e, spec.clone(), "R1");
    spec.mode = Iec;
    add(&mut e, spec, "R2");
    let before = e.snapshot().clone();
    let result = e
        .execute(
            e.revision(),
            Command::SetSymbolMode {
                component_id: first,
                mode: Inherit,
            },
        )
        .unwrap();
    assert_eq!(
        e.snapshot().schematic.components[0]
            .part_options
            .symbol_mode,
        Inherit
    );
    assert_eq!(
        e.snapshot().schematic.components[1]
            .part_options
            .symbol_mode,
        Iec
    );
    assert_eq!(assembly::bill_of_materials(e.snapshot()).len(), 1);
    assert_eq!(assembly::bom_csv(&before), assembly::bom_csv(e.snapshot()));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: result.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(
        before.schematic.components,
        e.snapshot().schematic.components
    );
}

#[test]
fn optical_and_diode_variants_have_distinct_strokes() {
    let mut drawings = Vec::new();
    for key in [
        "d",
        "photo",
        "phototransistor",
        "zener",
        "schottky",
        "varactor",
        "led",
    ] {
        let f = generic::family(key).unwrap();
        let strokes: Vec<_> = f
            .part(&f.draft().package)
            .unwrap()
            .symbol
            .artwork
            .into_iter()
            .map(|line| line.vertices)
            .collect();
        assert!(!drawings.contains(&strokes), "{key}");
        drawings.push(strokes);
    }
}

#[test]
fn nominal_pad_clearances_and_clock_pin_order() {
    use eda_engine::library::authoring::mm;
    for f in generic::ALL {
        for pkg in f.packages.split_whitespace() {
            let pads = generic::pattern(pkg).unwrap().pads;
            for (i, p) in pads.iter().enumerate() {
                assert_eq!(p.number, (i + 1).to_string());
                assert!(p.width.min(p.height) - p.drill >= mm(0.30), "{pkg}");
                for q in &pads[..i] {
                    let x = 2 * (p.position.x - q.position.x).abs() - p.width - q.width;
                    let y = 2 * (p.position.y - q.position.y).abs() - p.height - q.height;
                    assert!(x.max(y) >= 2 * mm(0.2), "{pkg}");
                }
            }
        }
    }
    let clock = generic::pattern("DIP14Osc").unwrap();
    let p = &clock.pads;
    assert_eq!(p[0].position.y - p[1].position.y, mm(15.24));
    assert_eq!(p[2].position.x - p[1].position.x, mm(7.62));
}

#[test]
fn magnetic_windings_are_joined_semicircles_between_the_leads() {
    for key in ["l", "core", "transformer", "choke"] {
        let f = generic::family(key).unwrap();
        let symbol = f.part(&f.draft().package).unwrap().symbol;
        let turns: Vec<_> = symbol
            .artwork
            .iter()
            .filter(|s| s.vertices.len() > 2)
            .collect();
        let sides: &[i64] = if matches!(key, "l" | "core") {
            &[0]
        } else {
            &[-1, 1]
        };
        assert_eq!(turns.len(), 4 * sides.len(), "{key}");
        for (&side, winding) in sides.iter().zip(turns.as_chunks::<4>().0) {
            let orient = |along: i64, rise: i64| {
                if side == 0 {
                    Point::new(along, -rise)
                } else {
                    Point::new(side * (600_000 - rise), along)
                }
            };
            for (turn, center) in winding.iter().zip([-750_000, -250_000, 250_000, 750_000]) {
                let pts = &turn.vertices;
                assert!(pts.len() >= 25);
                assert_eq!(pts[0], orient(center - 250_000, 0));
                assert_eq!(*pts.last().unwrap(), orient(center + 250_000, 0));
                assert_eq!(pts[pts.len() / 2], orient(center, 250_000));
                let origin = orient(center, 0);
                for p in pts {
                    let radius = ((p.x - origin.x) as f64).hypot((p.y - origin.y) as f64);
                    assert!((radius - 250_000.).abs() < 1., "{key}");
                }
            }
            for end in [-1_000_000, 1_000_000] {
                assert!(
                    symbol
                        .artwork
                        .iter()
                        .any(|s| s.vertices.len() == 2 && s.vertices[1] == orient(end, 0))
                );
            }
        }
    }
}

#[test]
fn battery_centerline_contains_only_the_two_outer_leads() {
    let f = generic::family("battery").unwrap();
    let symbol = f.part(&f.draft().package).unwrap().symbol;
    let mut leads: Vec<_> = symbol
        .artwork
        .iter()
        .flat_map(|stroke| stroke.vertices.windows(2))
        .filter(|pair| pair[0].y == 0 && pair[1].y == 0)
        .map(|pair| (pair[0].x.min(pair[1].x), pair[0].x.max(pair[1].x)))
        .collect();
    leads.sort_unstable();
    assert_eq!(leads, [(-2_000_000, -600_000), (600_000, 2_000_000)]);
}

#[test]
fn generic_wave_symbols_have_two_joined_semicircles() {
    for (key, radius) in [("fuse", 500_000), ("poly", 500_000), ("ac", 350_000)] {
        let f = generic::family(key).unwrap();
        let symbol = f.part(&f.draft().package).unwrap().symbol;
        let ansi = generic::display_symbol(&symbol, false);
        let wave = &ansi
            .artwork
            .iter()
            .find(|s| {
                s.vertices.first() == Some(&Point::new(-2 * radius, 0)) && s.vertices.len() > 2
            })
            .unwrap()
            .vertices;
        assert_eq!(wave.last(), Some(&Point::new(2 * radius, 0)));
        assert_eq!(wave.iter().filter(|p| p.x == 0).count(), 1);
        for p in wave {
            let sign = p.x.signum();
            if sign == 0 {
                assert_eq!(p.y, 0);
                continue;
            }
            assert!(p.y * sign >= 0);
            let r = ((p.x - sign * radius) as f64).hypot(p.y as f64);
            assert!((r - radius as f64).abs() < 1.);
        }
    }
}

#[test]
fn ansi_logic_gates_have_round_fronts_and_connected_inputs() {
    for key in ["and", "nand", "or", "nor", "xor", "xnor"] {
        let f = generic::family(key).unwrap();
        let s = f.part(&f.draft().package).unwrap().symbol;
        let body = &s.artwork.iter().find(|line| line.filled).unwrap().vertices;
        assert_eq!(body.first(), body.last());
        let and = matches!(key, "and" | "nand");
        let exclusive = matches!(key, "xor" | "xnor");
        for y in [-1_500_000, 1_500_000] {
            assert!(body.contains(&Point::new(-1_500_000, y)));
            assert!(body.contains(&Point::new(0, y)));
        }
        let nose: Vec<_> = body.iter().filter(|p| p.x >= 0).collect();
        assert!(nose.len() >= 49);
        let radius = if and {
            1_500_000.
        } else {
            (2_200_000_f64.powi(2) + 1_500_000_f64.powi(2)) / 3_000_000.
        };
        for p in nose {
            let measured = (p.x as f64).hypot(p.y.abs() as f64 + radius - 1_500_000.);
            assert!((measured - radius).abs() < 1.);
        }
        for y in [-1_000_000, 1_000_000] {
            let edge = Point::new(if exclusive { -1_800_000 } else { -1_500_000 }, y);
            assert!(
                s.artwork
                    .iter()
                    .any(|l| l.vertices == [Point::new(-3_000_000, y), edge])
            );
            if !and {
                let contact = Point::new(-1_200_000, y);
                assert!(body.contains(&contact));
                assert!(s.artwork.iter().any(|l| l.vertices == [edge, contact]));
            }
        }
    }
}

#[test]
fn resettable_fuse_adds_only_the_ptc_mark_in_both_modes() {
    let symbol = |key| generic::family(key).unwrap().part("1812").unwrap().symbol;
    let ordinary = symbol("fuse");
    let resettable = symbol("poly");
    let mark =
        [(-10, 7), (-7, 7), (7, -7), (10, -7)].map(|(x, y)| Point::new(x * 100_000, y * 100_000));
    for iec in [false, true] {
        let base = generic::display_symbol(&ordinary, iec);
        let marked = generic::display_symbol(&resettable, iec);
        let mut paths: Vec<_> = marked
            .artwork
            .iter()
            .map(|s| s.vertices.as_slice())
            .collect();
        assert_eq!(paths.iter().filter(|p| **p == mark).count(), 1);
        paths.retain(|p| *p != mark);
        assert!(
            paths
                .into_iter()
                .eq(base.artwork.iter().map(|s| s.vertices.as_slice()))
        );
        assert_eq!(marked.pins, resettable.pins);
    }
}

#[test]
fn relay_windings_span_the_coil_terminals_in_ansi_only() {
    for key in ["relay", "relay5", "relay8"] {
        let f = generic::family(key).unwrap();
        let s = f.part(&f.draft().package).unwrap().symbol;
        let ansi = generic::display_symbol(&s, false);
        let iec = generic::display_symbol(&s, true);
        let turns = |symbol: &eda_model::Symbol| {
            symbol
                .artwork
                .iter()
                .filter(|l| l.vertices.len() > 20 && l.vertices.first() != l.vertices.last())
                .map(|l| l.vertices.clone())
                .collect::<Vec<_>>()
        };
        assert!(turns(&iec).is_empty());
        let arcs = turns(&ansi);
        assert_eq!(arcs.len(), 4);
        let start = arcs[0][0];
        for (i, arc) in arcs.iter().enumerate() {
            let top = start.y + i as i64 * 250_000;
            assert_eq!(arc[0], Point::new(start.x, top));
            assert_eq!(
                arc[arc.len() / 2],
                Point::new(start.x + 125_000, top + 125_000)
            );
            assert_eq!(*arc.last().unwrap(), Point::new(start.x, top + 250_000));
        }
        for pin in &ansi.pins[..2] {
            let end = ansi
                .artwork
                .iter()
                .find(|l| l.vertices.first() == Some(&pin.position))
                .unwrap()
                .vertices[1];
            assert!(
                ansi.artwork
                    .iter()
                    .any(|l| l.vertices == [end, Point::new(start.x, pin.position.y)])
            );
        }
        assert_eq!(start.y, ansi.pins[0].position.y);
        assert_eq!(start.y + 1_000_000, ansi.pins[1].position.y);
    }
}

#[test]
fn array_connector_survives_eco_edit_and_reopen() {
    use generic::{ArrayOrder, PadArray};
    let mut e = Engine::new(fixture::empty_project("array"));
    let mut s = generic::family("header").unwrap().draft();
    s.arrays = vec![PadArray {
        columns: 4,
        rows: 2,
        numbering: ArrayOrder::Columns,
        ..Default::default()
    }];
    s.ratings.reviewed = true;
    let id = add(&mut e, s.clone(), "J1");
    add(&mut e, s.clone(), "J2");
    let original = e.snapshot().schematic.components[0].clone();
    let apply = |e: &mut Engine| {
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    };
    apply(&mut e);
    assert_eq!(e.snapshot().pcb.components.len(), 2);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let old = e.snapshot().pcb.clone();
    s.arrays[0].pitch_x_um = 2000;
    edit(&mut e, s.clone(), id);
    let tx = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().schematic.components[0], original);
    let revision = e.revision();
    for (pitch, names) in [(1270, ""), (2000, "2 1 3 4 5 6 7 8")] {
        let mut bad = s.clone();
        bad.arrays[0].pitch_x_um = pitch;
        bad.arrays[0].names = names.into();
        assert!(
            e.execute(
                revision,
                Command::PutGeneric {
                    spec: Box::new(bad),
                    target: Target::Edit {
                        component_id: id,
                        reselected_order: false
                    }
                }
            )
            .is_err()
        );
        assert_eq!(revision, e.revision());
        assert_eq!(Some(tx), e.redo_tip());
    }
    e.execute(revision, Command::Redo { transaction_id: tx })
        .unwrap();
    assert_eq!(old, e.snapshot().pcb);
    assert_eq!(
        original.symbol_id,
        e.snapshot().schematic.components[0].symbol_id
    );
    assert_eq!(
        original.footprint_id,
        e.snapshot().schematic.components[1].footprint_id
    );
    assert_ne!(
        original.footprint_id,
        e.snapshot().schematic.components[0].footprint_id
    );
    assert!(!eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    apply(&mut e);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("array.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = Engine::new(load_project(&path).unwrap());
    let state = reopened.snapshot();
    assert!(eco::propose(state, reopened.revision()).rows.is_empty());
    let c = state
        .schematic
        .components
        .iter()
        .find(|c| c.id == id)
        .unwrap();
    assert_eq!(Spec::from_component(state, c).unwrap().arrays, s.arrays);
    let fp = s.footprint().unwrap();
    assert!(state.footprints.footprints.contains(&fp));
    assert_eq!(fp.pads[0].position.x, fp.pads[1].position.x);
    assert!(fp.pads[0].position.y > fp.pads[1].position.y);
    assert!(fp.pads[0].position.x < fp.pads[2].position.x);
}

#[test]
fn composed_pad_arrays_and_invalid_inputs() {
    use generic::{ArrayMount, PadArray, array_pattern};
    let left = PadArray {
        rows: 3,
        first: "A1".into(),
        step: 2,
        x_um: -3000,
        slot_um: 1200,
        ..Default::default()
    };
    let right = PadArray {
        first: "A2".into(),
        x_um: 3000,
        rotation: 180,
        ..left.clone()
    };
    let npth = PadArray {
        mount: ArrayMount::NonPlated,
        ..Default::default()
    };
    let mut s = generic::family("socket").unwrap().draft();
    s.arrays = vec![left.clone(), right, npth];
    let part = s.part().unwrap();
    assert_eq!(part.footprint.holes.len(), 1);
    assert_eq!(part.footprint.details.slots.len(), 6);
    assert_eq!(part.symbol.pins[2].number, "A5");
    assert_eq!(part.footprint.pads[5].number, "A6");
    assert_eq!(
        part.footprint.pads[0].position.y,
        part.footprint.pads[5].position.y
    );
    assert!(
        s.custom_copy(false)
            .unwrap()
            .footprint
            .valid_process_geometry()
    );
    let mut bad = left.clone();
    bad.x_um = 3000;
    assert!(array_pattern(&[left, bad]).is_err());
    for array in [
        PadArray {
            columns: 2,
            pitch_x_um: 1500,
            ..Default::default()
        },
        PadArray {
            rows: 0,
            ..Default::default()
        },
        PadArray {
            rows: 1025,
            ..Default::default()
        },
        PadArray {
            drill_um: 1740,
            ..Default::default()
        },
        PadArray {
            mount: ArrayMount::NonPlated,
            ..Default::default()
        },
        PadArray {
            columns: 2,
            first: "4294967295".into(),
            ..Default::default()
        },
    ] {
        assert!(array_pattern(&[array]).is_err());
    }
    s.family = "r".into();
    assert!(s.part().is_err());
}

#[test]
fn top_view_stock_patterns_and_arrays_agree_on_pin_order() {
    for name in [
        "DIP4", "DIP8", "DIP14Osc", "SOIC8", "SOIC14", "Grid6", "SOT23", "SOT23-5",
    ] {
        let fp = generic::pattern(name).unwrap();
        let p = &fp.pads;
        assert!(
            p[0].position.y > p[1].position.y && p[0].position.x < p.last().unwrap().position.x,
            "{name}"
        );
        let generated = generic::array_pattern(&generic::array_preset(name).unwrap()).unwrap();
        assert!(
            p.iter()
                .map(|p| p.position)
                .eq(generated.pads.iter().map(|p| p.position)),
            "{name}"
        );
    }
}

#[test]
fn array_slot_and_mounting_hole_reach_separate_drill_outputs() {
    use generic::{ArrayMount, PadArray};
    let mut e = Engine::new(fixture::empty_project("array-cam"));
    let mut s = generic::family("header").unwrap().draft();
    s.arrays = vec![
        PadArray {
            slot_um: 1300,
            rotation: 90,
            ..Default::default()
        },
        PadArray {
            mount: ArrayMount::NonPlated,
            x_um: 4000,
            drill_um: 2000,
            ..Default::default()
        },
    ];
    s.ratings.reviewed = true;
    add(&mut e, s, "J1");
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        Command::MovePcbComponent {
            component_id: e.snapshot().pcb.components[0].id,
            position: at(6_000_000, 6_000_000),
            rotation: 0.into(),
            bottom: false,
        },
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("test.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let state = load_project(&file).unwrap();
    assert_eq!(state.pcb.pads.len(), 1);
    let out = tmp.path().join("cam");
    export::generate(&state, e.revision(), &out).unwrap();
    let read = |file: &str| std::fs::read_to_string(out.join(file)).unwrap();
    assert_eq!(read("plated.drl").matches("G85").count(), 1);
    assert!(read("nonplated.drl").contains("C2.000"));
}

#[test]
fn advanced_array_sites_and_orientation() {
    use eda_engine::library::authoring::mm;
    use generic::{PadArray, array_pattern};
    let mut a = PadArray {
        columns: 8,
        ring_um: 5000,
        start_mdeg: 90000,
        spacing_mdeg: -45000,
        rotate_items: true,
        ..Default::default()
    };
    let ring = array_pattern(&[a.clone()]).unwrap();
    assert_eq!(ring.pads.len(), 8);
    for (i, x, y) in [(0, 0., 5.), (2, 5., 0.), (4, 0., -5.), (6, -5., 0.)] {
        assert_eq!(ring.pads[i].position, Point::new(mm(x), mm(y)));
    }
    a.width_um = 2000;
    a.shape = eda_model::PadShape::Rectangle;
    assert!(array_pattern(&[a.clone()]).is_err());
    a.columns = 4;
    a.spacing_mdeg = 0;
    assert_eq!(array_pattern(&[a]).unwrap().pads[1].height, mm(2.));
    let mut grid = PadArray {
        columns: 3,
        rows: 3,
        bga: true,
        stagger_x_um: 500,
        stagger_y_um: -500,
        omit: "1,5".into(),
        ..Default::default()
    };
    let fp = array_pattern(&[grid.clone()]).unwrap();
    assert_eq!(
        fp.pads
            .iter()
            .map(|p| p.number.as_str())
            .collect::<Vec<_>>(),
        ["A2", "A3", "B1", "B3", "C1", "C2", "C3"]
    );
    assert_eq!(fp.pads[0].position, Point::new(0, mm(2.04)));
    assert_eq!(fp.pads[2].position, Point::new(mm(-2.04), 0));
    grid.bga = false;
    grid.names = "P K A G V1 V2 V3".into();
    assert_eq!(array_pattern(&[grid.clone()]).unwrap().pads[6].number, "V3");
    for names in ["P K", "P K A G V1 V1 V3"] {
        grid.names = names.into();
        assert!(array_pattern(&[grid.clone()]).is_err());
    }
}

#[test]
fn large_grid_roundtrip() {
    let mut s = generic::family("header").unwrap().draft();
    s.arrays = vec![generic::PadArray {
        columns: 32,
        rows: 32,
        bga: true,
        ..Default::default()
    }];
    s.ratings.reviewed = true;
    let mut e = Engine::new(fixture::empty_project("large"));
    let start = std::time::Instant::now();
    let part = s.part().unwrap();
    assert_eq!(part.footprint.pads.len(), 1024);
    assert_eq!(part.footprint.pads[640].number, "AA1");
    eprintln!("Preview {:?}", start.elapsed());
    let id = add(&mut e, s.clone(), "J1");
    s.arrays[0].pitch_x_um = 2200;
    let start = std::time::Instant::now();
    edit(&mut e, s.clone(), id);
    eprintln!("Edit {:?}", start.elapsed());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("grid.edaproj");
    let start = std::time::Instant::now();
    save_all(&path, e.snapshot()).unwrap();
    let state = load_project(&path).unwrap();
    eprintln!("Save and load {:?}", start.elapsed());
    assert_eq!(
        Spec::from_component(&state, &state.schematic.components[0])
            .unwrap()
            .arrays,
        s.arrays
    );
}

#[test]
fn array_mechanical_artwork_isolated_in_cam() {
    use eda_engine::library::authoring::mm;
    use generic::{PackageBody, PackageMark, PadArray};
    let mut s = generic::family("electro").unwrap().draft();
    s.arrays = vec![PadArray {
        columns: 2,
        pitch_x_um: 5000,
        body: Some(PackageBody {
            width_um: 8000,
            height_um: 8000,
            round: true,
            mark: PackageMark::Positive,
            ..Default::default()
        }),
        ..Default::default()
    }];
    s.ratings.reviewed = true;
    let fp = s.footprint().unwrap();
    assert_eq!(fp.details.assembly.len(), 65);
    assert_eq!(fp.details.assembly[0], *fp.details.assembly.last().unwrap());
    assert!((fp.details.courtyard[0].x + mm(4.25)).abs() <= 1);
    assert_eq!(fp.legend.len(), 66);
    let mut state = fixture::empty_project("art");
    state.output_job.gerber_layers.extend([
        "top_paste".into(),
        "bottom_paste".into(),
        "bottom_silkscreen".into(),
    ]);
    let mut e = Engine::new(state);
    add(&mut e, s, "C1");
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    for bottom in [false, true] {
        e.execute(
            e.revision(),
            Command::MovePcbComponent {
                component_id: e.snapshot().pcb.components[0].id,
                position: at(6_000_000, 6_000_000),
                rotation: 90.into(),
                bottom,
            },
        )
        .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("test.edaproj");
        save_all(&file, e.snapshot()).unwrap();
        let mut state = load_project(&file).unwrap();
        assert!(state.footprints.footprints.contains(&fp));
        // At 90 degrees, mirror the local X on bottom before rotating.
        // The bottom drawing also reflects the board about its X midpoint.
        let xs = state.pcb.board.outline.iter().map(|p| p.x);
        let sum = xs.clone().min().unwrap() + xs.max().unwrap();
        let points = fp
            .details
            .assembly
            .iter()
            .map(|p| {
                let x = 6_000_000 - p.y;
                let y = 6_000_000 + if bottom { -p.x } else { p.x };
                let x = if bottom { sum - x } else { x };
                format!(
                    "{:.6},{:.6}",
                    x as f64 * 0.00000254,
                    -(y as f64) * 0.00000254
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let svg = eda_engine::assembly_drawing::drawing(&state, bottom);
        assert!(svg.contains(&format!(r#"class="assembly-body" points="{points}""#)));
        assert!(!eda_engine::assembly_drawing::drawing(&state, !bottom).contains("assembly-body"));
        let cam = |state: &eda_model::ProjectState, name: &str| {
            let out = tmp.path().join(name);
            export::generate(state, e.revision(), &out).unwrap();
            [
                "top_copper.gbr",
                "bottom_copper.gbr",
                "plated.drl",
                "top_mask.gbr",
                "bottom_mask.gbr",
                "top_paste.gbr",
                "bottom_paste.gbr",
                "top_silkscreen.gbr",
                "bottom_silkscreen.gbr",
            ]
            .map(|f| std::fs::read(out.join(f)).unwrap())
        };
        let original = cam(&state, "one");
        let lookup = |s: &eda_model::ProjectState| {
            s.footprints
                .footprints
                .iter()
                .position(|f| f.id == fp.id)
                .unwrap()
        };
        let i = lookup(&state);
        state.footprints.footprints[i].details.assembly.clear();
        state.footprints.footprints[i].details.courtyard.clear();
        assert_eq!(original, cam(&state, "two"));
        state.footprints.footprints[i].legend.clear();
        let no_silk = cam(&state, "three");
        for (i, (before, after)) in original.iter().zip(no_silk).enumerate() {
            assert_eq!(
                before != &after,
                i == 7 + usize::from(bottom),
                "side {bottom} output {i}"
            );
        }
    }
}

#[test]
fn array_offset_body_clips_silk_clear_of_terminals() {
    use eda_engine::library::authoring::mm;
    use generic::{PackageBody, PadArray};
    let mut a = PadArray {
        columns: 2,
        body: Some(PackageBody {
            x_um: 1000,
            ..Default::default()
        }),
        ..Default::default()
    };
    let fp = generic::array_pattern(&[a.clone()]).unwrap();
    assert!((fp.details.assembly[0].x + mm(2.)).abs() <= 1);
    assert!((fp.details.courtyard[0].x + mm(2.395)).abs() <= 1);
    assert_eq!(fp.legend.len(), 6);
    for line in &fp.legend {
        for edge in line.vertices.windows(2) {
            for pad in &fp.pads {
                let clear = mm(0.2) + line.width / 2;
                let (p, q) = (edge[0], edge[1]);
                assert!(
                    p.x.min(q.x) >= pad.position.x + pad.width / 2 + clear
                        || p.x.max(q.x) <= pad.position.x - pad.width / 2 - clear
                        || p.y.min(q.y) >= pad.position.y + pad.height / 2 + clear
                        || p.y.max(q.y) <= pad.position.y - pad.height / 2 - clear
                );
            }
        }
    }
    a.body.as_mut().unwrap().clearance_um = 5000;
    assert!(generic::array_pattern(&[a]).is_err());
}

#[test]
fn guided_contacts_and_explicit_housings() {
    use eda_engine::library::authoring::mm;
    use generic::{PackageGuide::*, PackageMark, follow_pitch};
    let mut header = generic::guides(generic::family("header").unwrap(), "Row2").remove(0);
    let initial = header.clone();
    header.columns = 5;
    header.rows = 2;
    follow_pitch(&initial, &mut header);
    let body = header.body.as_ref().unwrap();
    assert_eq!((body.width_um, body.height_um), (12700, 5080));
    let fp = generic::array_pattern(&[header.clone()]).unwrap();
    for (i, p) in fp.pads.iter().enumerate() {
        assert_eq!(p.number, (i + 1).to_string());
        assert_eq!(
            p.position,
            Point::new(
                mm((i / 2) as f64 * 2.54 - 5.08),
                mm(if i % 2 == 0 { 1.27 } else { -1.27 })
            )
        );
    }
    header.body.as_mut().unwrap().width_um = 13200;
    let before = header.clone();
    header.columns = 6;
    follow_pitch(&before, &mut header);
    assert_eq!(header.body.unwrap().width_um, 13200);
    let mut examples = generic::guide_examples();
    assert_eq!(examples.len(), 10);
    let terminal = examples
        .iter_mut()
        .find(|v| v.guide == Some(Terminal))
        .unwrap();
    terminal.body.as_mut().unwrap().height_um = 8200;
    let fp = generic::array_pattern(std::slice::from_ref(terminal)).unwrap();
    assert_eq!(fp.pads[3].position.x, mm(7.62));
    assert!((fp.details.assembly[0].y + mm(4.1)).abs() <= 1);
    for a in examples {
        let fp = generic::array_pattern(std::slice::from_ref(&a)).unwrap();
        let p = &fp.pads[0];
        match a.guide.unwrap() {
            Dip => {
                assert_eq!(p.position, Point::new(mm(-3.81), mm(7.62)));
                assert_eq!(fp.pads[6].position, Point::new(mm(-3.81), mm(-7.62)));
                assert_eq!(fp.pads[7].position, Point::new(mm(3.81), mm(-7.62)));
                assert_eq!(fp.pads[13].position, Point::new(mm(3.81), mm(7.62)));
            }
            Sip | Socket => assert_eq!(
                p.position,
                Point::new(mm(-1.27 * (fp.pads.len() - 1) as f64), 0)
            ),
            Axial => assert_eq!((p.position.x, p.drill), (mm(-5.08), mm(0.9))),
            Radial => assert_eq!(
                (p.position.x, a.body.unwrap().mark),
                (mm(-2.5), PackageMark::Positive)
            ),
            g @ (Soic | Sop | Tssop) => {
                let (span, pitch, length, width) = match g {
                    Soic => (5.4, 1.27, 1.6, 0.65),
                    Sop => (6., 1.27, 1.8, 0.65),
                    _ => (5.8, 0.65, 1.5, 0.35),
                };
                assert_eq!(p.position.x, mm(-span / 2.));
                assert!((p.position.y - fp.pads[1].position.y - mm(pitch)).abs() <= 1);
                assert_eq!((p.width, p.height, p.drill), (mm(length), mm(width), 0));
            }
            _ => {}
        }
    }
}

#[test]
fn guided_presets_match_inventory_and_reopen() {
    for f in generic::ALL {
        let mut s = f.draft();
        for a in generic::guides(f, &s.package) {
            s.arrays = vec![a];
            s.part()
                .unwrap_or_else(|err| panic!("{} {:?}: {err}", f.name, s.arrays[0].guide));
        }
    }
    let mut e = Engine::new(fixture::empty_project("guided"));
    use generic::PackageGuide::*;
    let mut expected = Vec::new();
    for (i, a) in generic::guide_examples().into_iter().enumerate() {
        let family = generic::family(match a.guide.unwrap() {
            Header | Socket | Terminal | Sip => "header",
            Axial => "r",
            Radial => "electro",
            Dip | Tssop => "quadamp",
            Soic | Sop => "555",
        })
        .unwrap();
        let mut s = family.draft();
        s.arrays = vec![a];
        s.ratings.reviewed = true;
        let id = add(&mut e, s.clone(), &format!("{}{}", family.prefix, i + 1));
        expected.push((id, s));
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("guided.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let state = load_project(&file).unwrap();
    for (id, s) in expected {
        let component = state
            .schematic
            .components
            .iter()
            .find(|c| c.id == id)
            .unwrap();
        let mut saved = Spec::from_component(&state, component).unwrap();
        assert_eq!(saved.arrays, s.arrays);
        let fp = s.footprint().unwrap();
        assert_eq!(saved.footprint().unwrap(), fp);
        assert!(state.footprints.footprints.contains(&fp));
        if saved.arrays[0].guide == Some(Tssop) {
            saved.arrays[0].rows = 8;
            assert!(saved.part().is_err());
        }
    }
}

#[test]
fn stock_presets_preserve_pre_consolidation_geometry_and_identities() {
    use sha2::{Digest, Sha256};
    // Snapshot from 2184e79. Detect changes in pad and artwork IDs as well as geometry.
    for row in include_str!("../../../docs/verification/0.4.0/stock-patterns.sha256").lines() {
        let (expected, name) = row.split_once("  ").unwrap();
        let stock = generic::pattern(name).unwrap();
        let banks = generic::array_preset(name).unwrap();
        let bytes = serde_json::to_vec(&(&stock, &banks)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(bytes)), expected, "{name}");
        let mut custom = generic::array_pattern(&banks).unwrap();
        assert_ne!(stock.id, custom.id);
        assert_eq!(stock.pads.len(), custom.pads.len());
        for (p, q) in stock.pads.iter().zip(&mut custom.pads) {
            q.id = p.id;
            assert_eq!(p, q, "{name} pad {}", p.number);
        }
    }
}

#[test]
fn stock_and_custom_headers_reopen_with_distinct_bindings() {
    let mut e = Engine::new(fixture::empty_project("stock"));
    let mut stock = generic::family("header").unwrap().draft();
    stock.package = "Row6".into();
    stock.ratings.reviewed = true;
    let mut custom = stock.clone();
    custom.arrays = generic::array_preset(&stock.package).unwrap();
    custom.arrays[0].pitch_x_um = 2000;
    let first = add(&mut e, stock.clone(), "J1");
    let second = add(&mut e, custom.clone(), "J2");
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stock.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = Engine::new(load_project(&path).unwrap());
    let state = reopened.snapshot();
    assert!(eco::propose(state, reopened.revision()).rows.is_empty());
    for (id, s) in [(first, stock), (second, custom)] {
        let component = state
            .schematic
            .components
            .iter()
            .find(|c| c.id == id)
            .unwrap();
        let spec = Spec::from_component(state, component).unwrap();
        assert_eq!(spec.arrays, s.arrays);
        assert_eq!(spec.footprint().unwrap(), s.footprint().unwrap());
        assert!(spec.ratings.reviewed);
    }
}

#[test]
fn passive_guides_retain_selected_land_dimensions() {
    for (family, package, guide) in [
        ("r", "Axial7.62", generic::PackageGuide::Axial),
        ("r", "Axial20.32", generic::PackageGuide::Axial),
        ("electro", "Radial2.5", generic::PackageGuide::Radial),
        ("film", "Radial15", generic::PackageGuide::Radial),
    ] {
        let a = generic::guides(generic::family(family).unwrap(), package)
            .into_iter()
            .find(|a| a.guide == Some(guide))
            .unwrap();
        let stock = generic::pattern(package).unwrap();
        let guided = generic::array_pattern(&[a]).unwrap();
        for (p, q) in stock.pads.iter().zip(&guided.pads) {
            assert_eq!(
                (p.position, p.width, p.height, p.drill),
                (q.position, q.width, q.height, q.drill)
            );
        }
    }
}

#[test]
fn triac_has_opposed_solid_triangles_and_gate_on_mt1() {
    let f = generic::family("triac").unwrap();
    let s = f.part("TO220").unwrap().symbol;
    let p = |x: i64, y: i64| Point::new(x * 100_000, y * 100_000);
    for iec in [false, true] {
        let d = generic::display_symbol(&s, iec);
        assert_eq!(
            d.pins
                .iter()
                .map(|pin| (pin.number.as_str(), pin.name.as_str(), pin.position))
                .collect::<Vec<_>>(),
            [
                ("1", "MT1", p(20, 0)),
                ("2", "MT2", p(-20, 0)),
                ("3", "G", p(10, 20))
            ]
        );
        let solid: Vec<_> = d
            .artwork
            .iter()
            .filter(|a| a.filled && !a.ink.background)
            .collect();
        assert_eq!(solid.len(), 2);
        for sign in [-1, 1] {
            let x = sign * 5;
            assert!(
                solid
                    .iter()
                    .any(|a| a.vertices == [p(x, 0), p(x, sign * 10), p(-x, sign * 5), p(x, 0)])
            );
            assert!(
                d.artwork
                    .iter()
                    .any(|a| a.vertices == [p(x, -10), p(x, 10)])
            );
        }
        assert!(d.artwork.iter().any(|a| a.vertices == [p(5, 5), p(10, 10)]));
    }
}

#[test]
fn optocoupler_shows_internal_paths_without_overprinting_pin_names() {
    use eda_model::schematic::ElectricalType::*;
    let s = generic::family("opto")
        .unwrap()
        .part("DIP4")
        .unwrap()
        .symbol;
    assert_eq!(s.pin_name_offset, None);
    for (pin, (name, kind, x, y)) in s.pins.iter().zip([
        ("A", Passive, -30, -10),
        ("K", Passive, -30, 0),
        ("E", OpenEmitter, 30, 0),
        ("C", OpenCollector, 30, -10),
    ]) {
        assert_eq!((&*pin.name, pin.electrical_type), (name, kind));
        assert_eq!(pin.position, Point::new(x * 100_000, y * 100_000));
        let lead = s
            .artwork
            .iter()
            .find(|l| l.vertices.first() == Some(&pin.position))
            .unwrap();
        let shoulder = lead.vertices[1];
        assert!(
            s.artwork
                .iter()
                .any(|l| !l.filled && l.vertices.len() > 2 && l.vertices.contains(&shoulder))
        );
    }
}

#[test]
fn tri_state_enable_bubble_meets_lead_and_clears_body() {
    let f = generic::family("tri").unwrap();
    let s = f.part(&f.draft().package).unwrap().symbol;
    for iec in [false, true] {
        let d = generic::display_symbol(&s, iec);
        use eda_model::ElectricalType::*;
        assert_eq!(d.pins.len(), 5);
        for (i, (name, role)) in [
            ("~{OE}", Input),
            ("A", Input),
            ("GND", PowerInput),
            ("Y", TriState),
            ("VCC", PowerInput),
        ]
        .into_iter()
        .enumerate()
        {
            let pin = &d.pins[i];
            assert_eq!(pin.number, (i + 1).to_string());
            assert_eq!((pin.name.as_str(), pin.electrical_type), (name, role));
        }
        let pin = &d.pins[0];
        assert_eq!(pin.position, Point::new(-1_000_000, -3_000_000));
        let ring = d.artwork.iter().find(|a| a.vertices.len() == 33).unwrap();
        let top = *ring.vertices.iter().min_by_key(|p| p.y).unwrap();
        assert!(d.artwork.iter().any(|a| a.vertices == [pin.position, top]));
        let body = d.artwork.iter().find(|a| a.ink.background).unwrap();
        assert!(!ring.filled);
        let distance = |p: Point, a: Point, b: Point| {
            let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            let (x, y) = ((p.x - a.x) as f64, (p.y - a.y) as f64);
            let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            (x - t * dx).hypot(y - t * dy)
        };
        for rotation in [0, 90, 180, 270] {
            for mirror in [false, true] {
                let transform = |p| eda_engine::geometry::rotate(p, rotation, mirror);
                let a = transform(body.vertices[0]);
                let b = transform(body.vertices[1]);
                let center = transform(Point::new(top.x, top.y + 200_000));
                let gap = distance(center, a, b) - 200_000.;
                assert!(gap.abs() <= body.width as f64 / 2., "gap {gap}");
                assert!(
                    ring.vertices
                        .iter()
                        .any(|&p| distance(transform(p), a, b) <= body.width as f64 / 2.)
                );
                for stroke in &d.artwork {
                    for pair in stroke.vertices.windows(2) {
                        assert!(
                            distance(center, transform(pair[0]), transform(pair[1]))
                                > stroke.width as f64 / 2.
                        );
                    }
                }
            }
        }
    }
}

fn radial_spec(recipe: eda_model::physical::Recipe) -> Spec {
    let mut spec = generic::family("electro").unwrap().draft();
    spec.ratings.voltage_mv = 25000;
    spec.ratings.reviewed = true;
    spec.value = "470uF".into();
    spec.physical = Some(Box::new(recipe));
    spec
}

#[test]
fn radial_variants_compare_against_board_and_preserve_copper() {
    use eda_model::{physical::Recipe, stack::native_um as u};
    let mut state = fixture::empty_project("Radial");
    state
        .manifest
        .extensions
        .entry("extension.mechanical".into())
        .or_default()
        .insert("HeightUm".into(), "16000".into());
    let mut e = Engine::new(state);
    let [base, high, wide] = Recipe::examples().map(radial_spec);
    let id = add(&mut e, base.clone(), "C1");
    add(&mut e, base.clone(), "C2");
    wire_terminals(&mut e, id);
    let apply = |e: &mut Engine| {
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    };
    apply(&mut e);
    for i in 0..2 {
        let cid = e.snapshot().pcb.components[i].id;
        e.execute(
            e.revision(),
            Command::MovePcbComponent {
                component_id: cid,
                position: at(u(15000 + 11000 * i as u32), u(15000)),
                rotation: 0.into(),
                bottom: false,
            },
        )
        .unwrap();
    }
    let saved = e.snapshot().clone();
    let review = |s: &Spec| generic::physical::review(&saved, Some(id), s).unwrap();
    assert!(review(&base).mechanical.is_empty());
    assert!(
        review(&high)
            .mechanical
            .iter()
            .any(|m| m.contains("height"))
    );
    assert!(
        review(&wide)
            .mechanical
            .iter()
            .any(|m| m.contains("clearance"))
    );
    assert!(review(&wide).electrical.is_empty());
    let mut low = high.clone();
    low.ratings.voltage_mv = 16000;
    assert!(!review(&low).electrical.is_empty());
    assert_eq!(e.snapshot(), &saved);
    let fp = base.footprint().unwrap();
    assert_eq!(fp.pads[0].drill, u(900));
    assert_eq!(fp.pads[0].position.x, -u(2500));
    assert!(!fp.legend.is_empty() && !fp.details.courtyard.is_empty());
    edit(&mut e, high.clone(), id);
    assert_eq!(e.snapshot().pcb, saved.pcb);
    assert_eq!(
        e.snapshot().schematic.components[1],
        saved.schematic.components[1]
    );
    assert_eq!(
        e.snapshot().schematic.components[0].symbol_id,
        saved.schematic.components[0].symbol_id
    );
    apply(&mut e);
    assert_eq!(saved.pcb.pads.len(), e.snapshot().pcb.pads.len());
    for a in &saved.pcb.pads {
        let b = e.snapshot().pcb.pads.iter().find(|p| p.id == a.id).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(a.net_id, b.net_id);
    }
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("radial.edaproj");
    save_all(&file, e.snapshot()).unwrap();
    let mut reopened = load_project(&file).unwrap();
    let cam = |s: &eda_model::ProjectState, name: &str| {
        let out = tmp.path().join(name);
        export::generate(s, e.revision(), &out).unwrap();
        [
            "top_copper.gbr",
            "bottom_copper.gbr",
            "plated.drl",
            "top_silkscreen.gbr",
        ]
        .map(|f| std::fs::read_to_string(out.join(f)).unwrap())
    };
    let first = cam(&saved, "before");
    let next = cam(&reopened, "after");
    assert!(next[2].contains("C0.900"));
    assert!(next[3].matches("D01*").count() > 40);
    for (a, b) in first.iter().zip(&next) {
        let geometry = |data: &str| {
            let mut commands: Vec<_> = data
                .lines()
                .filter(|l| l.starts_with('X') || l.starts_with('T'))
                .map(str::to_owned)
                .collect();
            commands.sort();
            commands
        };
        assert_eq!(geometry(a), geometry(b));
    }
    let c = &reopened.schematic.components[0];
    assert_eq!(Spec::from_component(&reopened, c).unwrap(), high);
    assert_eq!(reopened.footprints, e.snapshot().footprints);
    assert_eq!(
        eda_engine::mechanical::Scene::build(&reopened, None)
            .unwrap()
            .missing(),
        0
    );
    let fp_id = c.footprint_id.unwrap();
    reopened
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == fp_id)
        .unwrap()
        .legend
        .clear();
    let mut e = Engine::new(reopened.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::PutGeneric {
                spec: Box::new(high),
                target: Target::Edit {
                    component_id: id,
                    reselected_order: false
                }
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &reopened);
    let mut retry = Spec::from_component(&reopened, &reopened.schematic.components[0]).unwrap();
    assert!(!retry.ratings.reviewed);
    let recipe = retry.physical.as_mut().unwrap();
    recipe.revision = "B".into();
    let eda_model::physical::Housing::RadialCan(can) = &mut recipe.housing else {
        unreachable!()
    };
    can.pitch = eda_model::physical::Dimension::nominal(7500);
    retry.ratings.reviewed = true;
    edit(&mut e, retry.clone(), id);
    assert_eq!(e.snapshot().pcb, reopened.pcb);
    apply(&mut e);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    save_all(&file, e.snapshot()).unwrap();
    let revised = load_project(&file).unwrap();
    let board = revised
        .pcb
        .components
        .iter()
        .find(|b| b.source_component_id == id)
        .unwrap();
    let fp = revised
        .footprints
        .footprints
        .iter()
        .find(|fp| fp.id == board.footprint_id)
        .unwrap();
    assert_eq!(fp.id, retry.footprint().unwrap().id);
    assert_eq!(fp.pads[1].position.x - fp.pads[0].position.x, u(7500));
    for p in &fp.pads {
        let pad = revised
            .pcb
            .pads
            .iter()
            .find(|a| a.component_id == board.id && a.number == p.number)
            .unwrap();
        assert_eq!(pad.footprint_pad_id, p.id);
        assert!(pad.net_id.is_some());
        assert!(
            saved
                .pcb
                .pads
                .iter()
                .any(|a| a.id == pad.id && a.net_id == pad.net_id)
        );
    }
    assert_eq!(
        revised.schematic.components[1],
        saved.schematic.components[1]
    );
}

#[test]
fn radial_checks_limits_drill_pitch_and_polarity() {
    use eda_model::physical::*;
    let mut r = Recipe::radial(10000, 12500);
    r.lands = Lands::Custom {
        finished_hole_um: 900,
        land_um: 1700,
    };
    let Housing::RadialCan(c) = &mut r.housing else {
        unreachable!()
    };
    c.lead.max_um = Some(950);
    assert!(generic::physical::generate(&r).is_err());
    let Housing::RadialCan(c) = &mut r.housing else {
        unreachable!()
    };
    c.lead.max_um = Some(550);
    assert!(generic::physical::generate(&r).is_err());
    let Housing::RadialCan(c) = &mut r.housing else {
        unreachable!()
    };
    c.lead.max_um = Some(650);
    c.standoff.nominal_um = None;
    assert!(generic::physical::generate(&r).is_err());
    let Housing::RadialCan(c) = &mut r.housing else {
        unreachable!()
    };
    c.standoff.max_um = Some(500);
    c.pitch = Dimension::nominal(7500);
    c.positive_right = true;
    let fp = generic::physical::generate(&r).unwrap();
    assert_eq!(fp.pads[0].position.x, eda_model::stack::native_um(3750));
    let mut e = Engine::new(fixture::empty_project("variant"));
    let id = add(&mut e, radial_spec(Recipe::examples()[0].clone()), "C1");
    let mut spec = radial_spec(r);
    spec.ratings.reviewed = false;
    let review = generic::physical::review(e.snapshot(), Some(id), &spec).unwrap();
    assert!(review.changes.iter().any(|m| m.contains("Pitch")));
    assert!(review.electrical.iter().any(|m| m.contains("Polarity")));
    assert!(
        e.execute(
            e.revision(),
            Command::PutGeneric {
                spec: Box::new(spec),
                target: Target::Edit {
                    component_id: id,
                    reselected_order: false
                }
            }
        )
        .is_err()
    );
}

#[test]
fn radial_drawing_history_and_tolerances_are_preserved() {
    use eda_model::physical::*;
    let mut recipe = Recipe::radial(10000, 12500);
    recipe.source = Source {
        document: "Illustrative example".into(),
        page: Some(12),
        method: Origin::Datasheet,
        confirmed: true,
        ..Default::default()
    };
    let Housing::RadialCan(can) = &mut recipe.housing else {
        unreachable!()
    };
    can.pitch.min_um = Some(4500);
    can.pitch.max_um = Some(5250);
    can.lead.max_um = Some(650);
    can.lead.source = Some(Source {
        drawing: "Lead d".into(),
        method: Origin::Agent,
        ..Default::default()
    });
    recipe.lands = Lands::Manufacturer {
        finished_hole_um: 900,
        land_um: 1700,
    };
    let s = radial_spec(recipe.clone());
    let mut e = Engine::new(fixture::empty_project("drawing"));
    let id = add(&mut e, s.clone(), "C1");
    let check = generic::physical::review(e.snapshot(), Some(id), &s).unwrap();
    assert!(
        check
            .mechanical
            .iter()
            .any(|v| v.contains("pitch tolerance"))
    );
    assert!(
        check
            .unknown
            .iter()
            .any(|v| v.contains("Source unverified · Lead diameter"))
    );
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("drawing.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let state = load_project(&path).unwrap();
    let f = state
        .footprints
        .footprints
        .iter()
        .find(|f| Some(f.id) == state.schematic.components[0].footprint_id)
        .unwrap();
    let p = f.details.physical.as_ref().unwrap();
    assert_eq!(p.recipe, recipe);
    assert_eq!(
        p.terminals[0].shape,
        TerminalShape::RoundLead { diameter_um: 650 }
    );
    assert_eq!(p.terminals[0].center, f.pads[0].position);
    assert_eq!(*f, generic::physical::generate(&recipe).unwrap());
    recipe.revision = "B".into();
    assert_ne!(f.id, generic::physical::generate(&recipe).unwrap().id);
}

fn physical_spec(key: &str, i: usize) -> Spec {
    let f = generic::family(key).unwrap();
    let mut s = f.draft();
    s.physical = Some(Box::new(f.physical_presets().remove(i)));
    s
}

#[test]
fn physical_families_roundtrip_eco_and_reconstruct() {
    let mut engine = Engine::new(fixture::empty_project("Packages"));
    let mut expected = vec![];
    for (k, i, name, count) in [
        ("r", 0, "R1", 2),
        ("d", 0, "D1", 2),
        ("film", 0, "C1", 2),
        ("r", 1, "R2", 2),
        ("c", 0, "C2", 2),
        ("terminal", 1, "J1", 3),
        ("555", 0, "U1", 8),
        ("555", 1, "U2", 8),
        ("qfn", 0, "U3", 17),
        ("qfn", 1, "U4", 33),
    ] {
        let spec = physical_spec(k, i);
        spec.validate().unwrap();
        let fp = spec.footprint().unwrap();
        assert_eq!(fp.pads.len(), count);
        assert_eq!(fp.details.physical.as_ref().unwrap().terminals.len(), count);
        assert!(
            !fp.details.assembly.is_empty()
                && !fp.details.courtyard.is_empty()
                && !fp.legend.is_empty()
        );
        let id = add(&mut engine, spec.clone(), name);
        assert!(
            generic::physical::review(engine.snapshot(), Some(id), &spec)
                .unwrap()
                .changes
                .is_empty()
        );
        expected.push((id, fp));
    }
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("packages.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let s = load_project(&path).unwrap();
    assert_eq!(s.pcb.components.len(), expected.len());
    assert_eq!(
        s.pcb.pads.len(),
        expected.iter().map(|(_, fp)| fp.pads.len()).sum::<usize>()
    );
    for (id, fp) in expected {
        let comp = s.schematic.components.iter().find(|c| c.id == id).unwrap();
        assert_eq!(
            Spec::from_component(&s, comp).unwrap().footprint().unwrap(),
            fp
        );
        assert_eq!(
            s.footprints.footprints.iter().find(|a| a.id == fp.id),
            Some(&fp)
        );
    }
    assert!(eco::propose(&s, engine.revision()).rows.is_empty());
}

#[test]
fn physical_contacts_are_not_land_dimensions() {
    use eda_model::{physical::*, stack::native_um as u};
    let chip = physical_spec("r", 1).footprint().unwrap();
    assert_eq!(chip.pads[0].position.x, -u(750));
    assert_eq!(
        chip.details.physical.unwrap().terminals[0].center.x,
        -u(650)
    );
    let term = physical_spec("terminal", 1).footprint().unwrap();
    assert_eq!(term.details.physical.unwrap().envelope.center.y, -u(1000));
    assert_eq!(term.pads[0].drill, u(1432));
    assert_eq!(term.pads[2].position.x, u(5080));
    let dip = physical_spec("555", 0).footprint().unwrap();
    assert_eq!(dip.pads[0].position, Point::new(-u(3810), u(3810)));
    assert_eq!(dip.pads[7].position, Point::new(u(3810), u(3810)));
    let soic = physical_spec("555", 1).footprint().unwrap();
    assert_eq!(soic.pads[0].drill, 0);
    assert_eq!(soic.pads[4].position, Point::new(u(2700), -u(1905)));
    let q = physical_spec("qfn", 0).footprint().unwrap();
    let terms = &q.details.physical.as_ref().unwrap().terminals;
    for (i, x, y) in [
        (0, -1500_i32, 750_i32),
        (4, -750, -1500),
        (8, 1500, -750),
        (12, 750, 1500),
        (16, 0, 0),
    ] {
        assert_eq!(
            q.pads[i].position,
            Point::new(
                i64::from(x.signum()) * u(x.unsigned_abs()),
                i64::from(y.signum()) * u(y.unsigned_abs())
            )
        );
        assert_eq!(q.pads[i].number, (i + 1).to_string());
    }
    assert_eq!(terms[4].center.y, -u(1300));
    assert_eq!(
        terms[4].shape,
        TerminalShape::Contact {
            width_um: 250,
            depth_um: 400
        }
    );
    assert_eq!(q.process_windows.len(), 4);
    assert_eq!(
        q.pads[16].process.as_ref().unwrap().paste,
        eda_model::schematic::Aperture::Closed
    );
    assert!(
        q.process_windows
            .iter()
            .all(|w| w.paste && !w.mask && w.width == w.height && w.width.abs_diff(u(450)) <= 1)
    );
}

#[test]
fn physical_templates_reject_bad_geometry_and_cross_family_assignments() {
    use eda_model::physical::*;
    for f in generic::ALL {
        for r in f.physical_presets() {
            let mut spec = f.draft();
            spec.physical = Some(Box::new(r));
            spec.validate().unwrap_or_else(|e| panic!("{}: {e}", f.key));
        }
    }
    for (k, i, key, value) in [
        ("r", 0, Measure::Pitch, 6500),
        ("film", 0, Measure::Width, 7000),
        ("terminal", 0, Measure::Front, 10000),
        ("555", 0, Measure::Span, 3000),
        ("555", 1, Measure::Lead, 1300),
        ("qfn", 0, Measure::Exposed, 2500),
        ("c", 0, Measure::ContactLength, 900),
    ] {
        let mut spec = physical_spec(k, i);
        let Housing::Pattern(p) = &mut spec.physical.as_mut().unwrap().housing else {
            unreachable!()
        };
        p.dimensions.insert(key, Dimension::nominal(value));
        assert!(spec.validate().is_err(), "{k} {key:?}");
    }
    let mut spec = physical_spec("qfn", 0);
    let Housing::Pattern(p) = &mut spec.physical.as_mut().unwrap().housing else {
        unreachable!()
    };
    p.dimensions.clear();
    assert!(spec.validate().is_err());
    let mut spec = physical_spec("r", 0);
    spec.physical = physical_spec("d", 0).physical;
    assert!(spec.validate().is_err());
}

#[test]
fn physical_qfn_exports_windowed_paste_and_keeps_the_center_pad_electrical() {
    use eda_model::stack::native_um as u;
    let mut state = fixture::empty_project("Stencil");
    state.output_job.gerber_layers = vec!["top_paste".into(), "top_copper".into()];
    let mut e = Engine::new(state);
    add(&mut e, physical_spec("qfn", 0), "U1");
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        Command::MovePcbComponent {
            component_id: e.snapshot().pcb.components[0].id,
            position: at(u(15000), u(15000)),
            rotation: 90.into(),
            bottom: false,
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stencil.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let state = load_project(&path).unwrap();
    assert_eq!(state.pcb.pads.len(), 17);
    let out = dir.path().join("cam");
    export::generate(&state, e.revision(), &out).unwrap();
    let paste = std::fs::read_to_string(out.join("top_paste.gbr")).unwrap();
    let aperture = paste
        .lines()
        .find_map(|line| line.strip_prefix("%ADD")?.strip_suffix("R,0.450X0.450*%"))
        .unwrap();
    assert_eq!(paste.matches("D03*").count(), 20);
    for x in [14675, 15325] {
        for y in [14675, 15325] {
            assert!(paste.contains(&format!("D{aperture}*\nX{x:07}Y{y:07}D03*")));
        }
    }
    assert!(!paste.contains("X0015000Y0015000D03*"));
}

#[test]
fn physical_substitutions_review_ratings_and_topology_without_mutation() {
    let mut e = Engine::new(fixture::empty_project("Substitutes"));
    let mut r = physical_spec("r", 0);
    r.ratings.power_mw = 500;
    let id = add(&mut e, r, "R1");
    let mut smd = physical_spec("r", 1);
    smd.value = "20k".into();
    let check = generic::physical::review(e.snapshot(), Some(id), &smd).unwrap();
    assert!(check.electrical.iter().any(|s| s.contains("Resistance")));
    assert!(check.electrical.iter().any(|s| s.contains("Power")));
    assert!(check.changes.iter().any(|s| s.contains("Mounting")));
    edit(&mut e, smd, id);
    let j = add(&mut e, physical_spec("terminal", 0), "J1");
    let before = e.snapshot().clone();
    let spec = physical_spec("terminal", 2);
    let check = generic::physical::review(e.snapshot(), Some(j), &spec).unwrap();
    assert!(check.changes.iter().any(|s| s.contains("Pin count")));
    assert!(
        e.execute(
            e.revision(),
            Command::PutGeneric {
                spec: Box::new(spec),
                target: Target::Edit {
                    component_id: j,
                    reselected_order: false
                }
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &before);
}

#[test]
fn physical_terminal_pitch_tolerance_accumulates_across_poles() {
    use eda_model::physical::*;
    let mut spec = physical_spec("terminal", 0);
    let state = fixture::empty_project("Pitch");
    let warning = |spec: &Spec| {
        generic::physical::review(&state, None, spec)
            .unwrap()
            .mechanical
            .iter()
            .any(|s| s.contains("pitch tolerance"))
    };
    for n in [2, 4] {
        let Housing::Pattern(p) = &mut spec.physical.as_mut().unwrap().housing else {
            unreachable!()
        };
        p.pins = n;
        p.dimensions
            .insert(Measure::Width, Dimension::nominal(u32::from(n) * 5080));
        p.dimensions.get_mut(&Measure::Pitch).unwrap().max_um = Some(5200);
        assert_eq!(warning(&spec), n == 4);
    }
}

fn calculated_spec(key: &str) -> Spec {
    let f = generic::family(key).unwrap();
    let mut spec = f.draft();
    spec.physical = Some(Box::new(generic::physical::calculation_example(f).unwrap()));
    spec
}

#[test]
fn density_worked_examples_match_copper_and_courtyard() {
    use Density::*;
    use eda_model::{physical::*, stack::native_um as u};
    // Independent decimal calculations recorded in parametric-packaging.md.
    for (key, density, z, g, span, len, width, margin, cx, cy) in [
        ("r", Most, 2846, 774, 1810, 1036, 1024, 500, 3846, 2024),
        ("r", Nominal, 2446, 774, 1610, 836, 924, 250, 2946, 1424),
        ("c", Least, 2046, 774, 1410, 636, 824, 120, 2286, 1090),
        ("555", Most, 7326, 3486, 5406, 1920, 633, 500, 8326, 6080),
        ("555", Nominal, 6926, 3686, 5306, 1620, 593, 250, 7426, 5580),
        ("555", Least, 6526, 3886, 5206, 1320, 553, 100, 6726, 5280),
    ] {
        let mut spec = calculated_spec(key);
        let r = spec.physical.as_mut().unwrap();
        r.calculation.as_mut().unwrap().density = density;
        let check = generic::physical::calculate(r).unwrap().unwrap();
        assert_eq!((check.outer_um, check.gap_um), (z, g));
        assert_eq!(
            check.applied,
            LandSize {
                span_um: span,
                length_um: len,
                width_um: width,
                courtyard_um: margin
            }
        );
        let f = spec.footprint().unwrap();
        assert!(f.name.contains(check.label()));
        assert_eq!(f.pads[0].position.x, -u(span / 2));
        assert_eq!((f.pads[0].width, f.pads[0].height), (u(len), u(width)));
        let c = &f.details.courtyard;
        assert!((c[2].x - c[0].x).abs_diff(u(cx)) <= 3);
        assert!((c[2].y - c[0].y).abs_diff(u(cy)) <= 3);
        assert!(!f.legend.is_empty());
    }
}

#[test]
fn density_limits_reject_missing_inconsistent_or_unsupported_inputs() {
    use eda_model::physical::*;
    for key in ["qfn", "terminal", "electro", "d"] {
        let mut spec = physical_spec(key, 0);
        spec.physical.as_mut().unwrap().calculation = Some(Calculation::default());
        assert!(spec.validate().is_err());
    }
    let mut manual = physical_spec("c", 0);
    manual.physical.as_mut().unwrap().calculation = Some(Calculation::default());
    assert!(
        manual
            .footprint()
            .unwrap_err()
            .to_string()
            .contains("minimum")
    );
    for (m, v) in [
        (Measure::Width, Some(1800)),
        (Measure::Depth, None),
        (Measure::ContactLength, Some(0)),
    ] {
        let mut s = calculated_spec("c");
        let Housing::Pattern(p) = &mut s.physical.as_mut().unwrap().housing else {
            unreachable!()
        };
        p.dimensions.get_mut(&m).unwrap().min_um = v;
        assert!(s.validate().is_err());
    }
    let mut s = calculated_spec("555");
    let r = s.physical.as_mut().unwrap();
    let Housing::Pattern(p) = &mut r.housing else {
        unreachable!()
    };
    p.dimensions.insert(Measure::Span, Dimension::nominal(5400));
    assert!(generic::physical::generate(r).is_err());
    let Housing::Pattern(p) = &mut r.housing else {
        unreachable!()
    };
    p.dimensions.remove(&Measure::OuterSpan);
    let span = p.dimensions.get_mut(&Measure::Span).unwrap();
    span.min_um = Some(5300);
    span.max_um = Some(5500);
    assert_eq!(
        generic::physical::calculate(r).unwrap().unwrap().gap_um,
        3874
    );
    assert!(s.validate().is_ok());
}

#[test]
fn density_override_is_frozen_reviewable_and_reversible() {
    use eda_model::{physical::*, stack::native_um as u};
    let mut spec = calculated_spec("r");
    let original = spec.footprint().unwrap();
    let mut e = Engine::new(fixture::empty_project("Density"));
    let id = add(&mut e, spec.clone(), "R1");
    let mut change = spec.clone();
    let policy = change
        .physical
        .as_mut()
        .unwrap()
        .calculation
        .as_mut()
        .unwrap();
    policy.fabrication_um = 0;
    policy.placement_um = 0;
    let calculated = generic::physical::calculate(change.physical.as_ref().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            calculated.outer_um,
            calculated.gap_um,
            calculated.applied.width_um
        ),
        (2400, 800, 850)
    );
    let fixed = LandSize {
        width_um: 980,
        ..calculated.applied
    };
    let policy = change
        .physical
        .as_mut()
        .unwrap()
        .calculation
        .as_mut()
        .unwrap();
    policy.override_size = Some(fixed);
    policy.placement_um = 150;
    let check = generic::physical::review(e.snapshot(), Some(id), &change).unwrap();
    let report = check.sizing.unwrap();
    assert!(report.overridden && report.applied == fixed && report.calculated != fixed);
    assert!(check.changes.iter().any(|s| s.contains("override")));
    let new = change.footprint().unwrap();
    assert!(new.name.contains("Override"));
    assert_eq!(new.pads[0].height, u(980));
    assert_ne!(new.id, original.id);
    edit(&mut e, change.clone(), id);
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("review.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let state = load_project(&path).unwrap();
    let restored = Spec::from_component(&state, &state.schematic.components[0]).unwrap();
    assert_eq!(restored.physical, change.physical);
    assert_eq!(restored.footprint().unwrap(), new);
    assert!(state.footprints.footprints.contains(&original));
    let policy = spec
        .physical
        .as_mut()
        .unwrap()
        .calculation
        .as_mut()
        .unwrap();
    policy.override_size = Some(LandSize {
        span_um: 100,
        ..fixed
    });
    assert!(spec.validate().is_err());
    spec.physical
        .as_mut()
        .unwrap()
        .calculation
        .as_mut()
        .unwrap()
        .override_size = None;
    assert_eq!(spec.footprint().unwrap(), original);
    spec.physical.as_mut().unwrap().calculation = None;
    assert_eq!(spec.footprint().unwrap().pads[0].width, u(800));
}

#[test]
fn density_change_reaches_cam_only_after_reviewed_eco() {
    use eda_model::{physical::Density, stack::native_um as u};
    let mut state = fixture::empty_project("Density ECO");
    state.output_job.gerber_layers = vec!["top_copper".into(), "top_paste".into()];
    let mut e = Engine::new(state);
    let id = add(&mut e, calculated_spec("r"), "R1");
    add(&mut e, calculated_spec("555"), "U1");
    let apply = |e: &mut Engine| {
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    };
    apply(&mut e);
    for i in 0..2 {
        e.execute(
            e.revision(),
            Command::MovePcbComponent {
                component_id: e.snapshot().pcb.components[i].id,
                position: at(u(10000 + i as u32 * 15000), u(14000)),
                rotation: 0.into(),
                bottom: false,
            },
        )
        .unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let check = |e: &Engine, name: &str, chip: &str| {
        let out = dir.path().join(name);
        export::generate(e.snapshot(), e.revision(), &out).unwrap();
        for layer in ["top_copper.gbr", "top_paste.gbr"] {
            let data = std::fs::read_to_string(out.join(layer)).unwrap();
            assert!(
                data.contains(chip) && data.contains("1.620X0.593"),
                "{layer} {data}"
            );
        }
    };
    let board = e.snapshot().pcb.clone();
    let mut spec = calculated_spec("r");
    spec.physical
        .as_mut()
        .unwrap()
        .calculation
        .as_mut()
        .unwrap()
        .density = Density::Most;
    edit(&mut e, spec, id);
    assert_eq!(board, e.snapshot().pcb);
    check(&e, "pending", "0.836X0.924");
    apply(&mut e);
    assert_eq!(e.snapshot().pcb.pads.len(), 10);
    check(&e, "approved", "1.036X1.024");
}

fn body_spec(key: &str, i: usize) -> Spec {
    use eda_model::physical::*;
    let mut spec = physical_spec(key, i);
    let r = spec.physical.as_mut().unwrap();
    let below_face_um = if matches!(r.lands, Lands::Surface { .. }) {
        0
    } else {
        3000
    };
    r.body = Some(GeneratedBody { below_face_um });
    spec
}
fn close_bounds(actual: eda_engine::mechanical::Bounds, expected: eda_engine::mechanical::Bounds) {
    for (a, b) in actual
        .into_iter()
        .flatten()
        .zip(expected.into_iter().flatten())
    {
        assert!((a - b).abs() < 0.00002, "{actual:?} != {expected:?}");
    }
}

#[test]
fn package_step_roundtrips_all_families_and_preserves_lands() {
    use eda_engine::mechanical::{decode, package_model};
    for (key, i) in [
        ("electro", 0),
        ("film", 0),
        ("r", 0),
        ("d", 0),
        ("r", 1),
        ("c", 0),
        ("terminal", 1),
        ("555", 0),
        ("555", 1),
        ("qfn", 0),
    ] {
        let plain = physical_spec(key, i).footprint().unwrap();
        let fp = body_spec(key, i).footprint().unwrap();
        assert_ne!(plain.id, fp.id);
        assert_eq!(plain.details.pad_arrays, fp.details.pad_arrays);
        assert_eq!(plain.details.courtyard, fp.details.courtyard);
        for (a, b) in plain.pads.iter().zip(&fp.pads) {
            let mut a = a.clone();
            a.id = b.id;
            assert_eq!(&a, b);
        }
        let m = package_model(fp.details.physical.as_ref().unwrap()).unwrap();
        assert_eq!(m.solids.len(), 1 + fp.pads.len());
        for shell in &m.solids {
            let mut edges = std::collections::HashMap::new();
            let mut volume = 0.;
            for [a, b, c] in shell {
                for (v, w) in [(a, b), (b, c), (c, a)] {
                    let bits = |v: &[f64; 3]| v.map(|x| if x == 0. { 0 } else { x.to_bits() });
                    *edges.entry((bits(v), bits(w))).or_insert(0) += 1;
                }
                volume += a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
            }
            assert!(volume > 0., "{key} inverted");
            for (&(a, b), n) in &edges {
                assert!(
                    a != b && *n == 1 && edges.get(&(b, a)) == Some(&1),
                    "{key} open shell"
                );
            }
        }
        let data = m.package_step(&fp.name).unwrap();
        assert!(!data.contains("NaN"));
        let step = eda_model::schematic::StepModel {
            bindings: vec![],
            assets: vec![],
            missing: false,
            additional_placements: vec![],
            name: "part.step".into(),
            contents: data,
            placement: String::new(),
        };
        let loaded = decode(&step).unwrap_or_else(|e| panic!("{key} {i}: {e}"));
        assert_eq!(loaded.solids.len(), m.solids.len());
        close_bounds(loaded.bounds(), m.bounds());
    }
}

#[test]
fn package_step_mount_and_override_survive_reopen() {
    use eda_engine::mechanical::{self, Scene};
    use eda_model::{physical::*, stack::native_um as u};
    let mut spec = body_spec("terminal", 1);
    let r = spec.physical.as_mut().unwrap();
    let Housing::Pattern(p) = &mut r.housing else {
        unreachable!()
    };
    p.dimensions
        .insert(Measure::Standoff, Dimension::nominal(750));
    let f = spec.footprint().unwrap();
    let model = mechanical::package_model(f.details.physical.as_ref().unwrap()).unwrap();
    close_bounds(model.bounds(), [[-7.62, -5.5, -3.], [7.62, 3.5, 11.25]]);
    let mut engine = Engine::new(fixture::empty_project("STEP"));
    let component = add(&mut engine, spec.clone(), "J1");
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    let id = engine.snapshot().pcb.components[0].id;
    engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: id,
                position: at(u(20000), u(20000)),
                rotation: 90.into(),
                bottom: true,
            },
        )
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("step.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let s = load_project(&path).unwrap();
    let scene = Scene::build(&s, None).unwrap();
    let expected = [[16.5, 12.38, -12.85], [25.5, 27.62, 1.4]];
    assert_eq!(scene.parts[0].model, "Generated package");
    close_bounds(scene.parts[0].bounds.unwrap(), expected);
    let (contents, approx) = scene.step(&s).unwrap();
    assert_eq!(approx, ["J1"]);
    let assembly = eda_model::schematic::StepModel {
        bindings: vec![],
        assets: vec![],
        missing: false,
        additional_placements: vec![],
        name: "assembly.step".into(),
        placement: String::new(),
        contents,
    };
    let parsed = mechanical::decode(&assembly).unwrap();
    let housing = parsed
        .solids
        .iter()
        .find(|s| s.iter().flatten().any(|v| v[2] < -12.))
        .unwrap();
    close_bounds(
        mechanical::bounds(housing.iter().flatten().copied()),
        [[16.5, 12.38, -12.85], [25.5, 27.62, -2.35]],
    );
    let step = eda_model::schematic::StepModel {
        bindings: vec![],
        assets: vec![],
        missing: false,
        additional_placements: vec![],
        name: "override.step".into(),
        contents: model.package_step("terminal").unwrap(),
        placement: "(offset (xyz 1 0 0))".into(),
    };
    engine
        .execute(
            engine.revision(),
            Command::SetStepModel {
                footprint: f.id,
                model: Some(step),
            },
        )
        .unwrap();
    save_all(&path, engine.snapshot()).unwrap();
    let mut update = spec.clone();
    update.value = "Field connector".into();
    edit(&mut engine, update, component);
    assert!(mechanical::linked(engine.snapshot(), f.id).is_some());
    let review = generic::physical::review(engine.snapshot(), Some(component), &spec).unwrap();
    assert!(review.changes.iter().any(|v| v.contains("override.step")));
    let override_scene = Scene::build(&load_project(&path).unwrap(), None).unwrap();
    assert_eq!(override_scene.parts[0].model, "override.step");
    close_bounds(
        override_scene.parts[0].bounds.unwrap(),
        [[16.5, 11.38, -12.85], [25.5, 26.62, 1.4]],
    );
    // A new body depth creates a new footprint. Only the original ID
    // owns the linked model and its offset, including after undo and ECO.
    let apply = |engine: &mut Engine| {
        let proposal = eco::propose(engine.snapshot(), engine.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        engine
            .execute(
                engine.revision(),
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .unwrap();
    };
    let mut deeper = spec.clone();
    deeper
        .physical
        .as_mut()
        .unwrap()
        .body
        .as_mut()
        .unwrap()
        .below_face_um = 4000;
    let other = deeper.footprint().unwrap().id;
    edit(&mut engine, deeper, component);
    apply(&mut engine);
    assert!(mechanical::linked(engine.snapshot(), other).is_none());
    let transaction_id = engine.undo_tip().unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(
        Scene::build(engine.snapshot(), None).unwrap().parts[0].model,
        "override.step"
    );
    engine
        .execute(engine.revision(), Command::Redo { transaction_id })
        .unwrap();
    save_all(&path, engine.snapshot()).unwrap();
    let changed = Scene::build(&load_project(&path).unwrap(), None).unwrap();
    assert_eq!(changed.parts[0].model, "Generated package");
    close_bounds(
        changed.parts[0].bounds.unwrap(),
        [[16.5, 12.38, -12.85], [25.5, 27.62, 2.4]],
    );
    edit(&mut engine, spec, component);
    apply(&mut engine);
    assert_eq!(
        Scene::build(engine.snapshot(), None).unwrap().parts[0].bounds,
        override_scene.parts[0].bounds
    );
    engine
        .execute(
            engine.revision(),
            Command::SetStepModel {
                footprint: f.id,
                model: None,
            },
        )
        .unwrap();
    close_bounds(
        Scene::build(engine.snapshot(), None).unwrap().parts[0]
            .bounds
            .unwrap(),
        expected,
    );
}

#[test]
fn package_step_lead_limits_and_frozen_copy() {
    use eda_engine::mechanical::{decode, package_model};
    let mut spec = body_spec("electro", 0);
    let copy = spec.custom_copy(false).unwrap();
    let recipe = spec.physical.as_mut().unwrap();
    for below in [9, 10, 100000, 100001] {
        recipe.body.as_mut().unwrap().below_face_um = below;
        let generated = generic::physical::generate(recipe);
        if matches!(below, 9 | 100001) {
            assert!(generated.is_err());
        } else {
            let fp = generated.unwrap();
            let model = package_model(fp.details.physical.as_ref().unwrap()).unwrap();
            assert!((model.bounds()[0][2] + f64::from(below) / 1000.).abs() < 0.00002);
        }
    }
    recipe.body = None;
    let fp = generic::physical::generate(recipe).unwrap();
    assert!(package_model(fp.details.physical.as_ref().unwrap()).is_err());
    let frozen = decode(copy.footprint.details.step.as_ref().unwrap()).unwrap();
    assert!((frozen.bounds()[0][2] + 3.).abs() < 0.00002);
}

#[test]
fn generated_body_is_optional_and_custom_copy_freezes_step() {
    let mut spec = body_spec("555", 1);
    let custom = spec.custom_copy(false).unwrap();
    assert!(custom.footprint.details.physical.is_none());
    assert!(custom.footprint.details.step.is_some());
    let r = spec.physical.as_mut().unwrap();
    r.body.as_mut().unwrap().below_face_um = 1200;
    assert!(generic::physical::generate(r).is_err());
    r.body = None;
    assert!(spec.validate().is_ok());
    let f = body_spec("r", 0).footprint().unwrap();
    let m = eda_engine::mechanical::package_model(f.details.physical.as_ref().unwrap()).unwrap();
    close_bounds(m.bounds(), [[-5.38, -1.25, -3.], [5.38, 1.25, 2.5]]);
}

#[test]
fn batch_templates_reuse_wizard_and_reopen() {
    use generic::batch::*;
    let mut engine = Engine::new(fixture::empty_project("batch"));
    let templates = templates();
    assert_eq!(templates.len(), 11);
    let tables: Vec<_> = templates.into_values().collect();
    let plan = preview(engine.snapshot(), &tables).unwrap();
    for row in &plan.rows {
        assert_ne!(row.status, "error", "{}", row.message);
    }
    assert_eq!(plan.created, 15);
    for fp in &plan.footprints {
        let recipe = &fp.details.physical.as_ref().unwrap().recipe;
        assert_eq!(fp, &generic::physical::generate(recipe).unwrap());
    }
    let before = engine.snapshot().clone();
    let transaction = engine
        .execute(
            engine.revision(),
            Command::GenerateFootprints {
                tables: tables.clone(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().schematic, before.schematic);
    assert_eq!(engine.snapshot().pcb, before.pcb);
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("batch.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let loaded = load_project(&path).unwrap();
    assert_eq!(loaded.footprints, engine.snapshot().footprints);
    let next = preview(&loaded, &tables).unwrap();
    assert_eq!(next.created, 0);
    assert!(next.rows.iter().all(|r| r.status == "reuse"));
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: transaction.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(
        engine.snapshot().footprints.footprints,
        before.footprints.footprints
    );
    let mut reused = Engine::new(loaded);
    let mut spec = generic::search("electro")
        .into_iter()
        .find(|s| s.family == "electro")
        .unwrap();
    spec.physical = Some(Box::new(eda_model::physical::Recipe::examples()[0].clone()));
    let id = spec.footprint().unwrap().id;
    add(&mut reused, spec, "C1");
    assert_eq!(
        reused
            .snapshot()
            .footprints
            .footprints
            .iter()
            .filter(|p| p.id == id)
            .count(),
        1
    );
}
#[test]
fn batch_conflicts_and_recovery() {
    use generic::batch::*;
    let mut e = Engine::new(fixture::empty_project("reject"));
    let t = &templates()["radial"];
    let valid = t.replace("Radial", "\"Can, blue\"");
    let mut tables = vec![
        valid.clone(),
        valid.clone(),
        valid.replace(",600,", ",800,"),
    ];
    let plan = preview(e.snapshot(), &tables).unwrap();
    assert_eq!(plan.rows[0].status, "create");
    assert_eq!(plan.rows[1].status, "reuse");
    assert_eq!(
        plan.rows[2].status, "error",
        "{} {valid}",
        plan.rows[2].message
    );
    let revision = e.revision();
    assert!(
        e.execute(
            revision,
            Command::GenerateFootprints {
                tables: tables.clone()
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), revision);
    tables[2] = tables[2].replace("blue", "green");
    assert_eq!(preview(e.snapshot(), &tables).unwrap().created, 2);
    for bad in [
        t.replace("diameter.", "pitch."),
        t.replace("10000", "100.0"),
        t.replace("5000", "0"),
        String::new(),
    ] {
        assert!(preview(e.snapshot(), &[bad]).unwrap().errors > 0);
    }
}

#[test]
fn offer_limits_partial_orders_and_production_rows() {
    use eda_model::project::{AssemblyVariant, PartVariation};
    let mut e = Engine::new(fixture::empty_project("Orders"));
    let catalog = eda_engine::sourcing::examples();
    let r = &catalog.0[0].resistor;
    let mut spec = generic::search("20k 0603").remove(0);
    spec.ratings.tolerance_ppm = r.tolerance_ppm;
    spec.ratings.power_mw = r.power_milliwatts;
    spec.ratings.voltage_mv = 3500;
    spec.ratings.tempco_ppm = 50;
    spec.match_resistor(r, "Test", "SKU1").unwrap();
    let mut bad = r.clone();
    bad.tolerance_ppm += 1;
    assert!(spec.match_resistor(&bad, "Test", "BAD").is_err());
    bad = r.clone();
    bad.power_milliwatts -= 1;
    assert!(spec.match_resistor(&bad, "Test", "BAD").is_err());
    bad = r.clone();
    bad.resistance_milliohms += 1;
    assert!(spec.match_resistor(&bad, "Test", "BAD").is_err());
    assert_eq!(spec.ratings.order_code, "SKU1");
    let id = add(&mut e, spec.clone(), "R1");
    spec.ratings.order_code = "SKU2".into();
    add(&mut e, spec.clone(), "R2");
    let rev = e.revision();
    spec.ratings.tempco_ppm = 100;
    assert!(
        e.execute(
            rev,
            Command::PutGeneric {
                spec: Box::new(spec.clone()),
                target: Target::Edit {
                    component_id: id,
                    reselected_order: false
                }
            }
        )
        .is_err()
    );
    assert!(
        e.execute(
            rev,
            Command::SetComponent {
                component_id: id,
                value: Some("100nF 5V".into()),
                designator: None,
                footprint_id: None
            }
        )
        .is_err()
    );
    assert_eq!(e.revision(), rev);
    add(&mut e, spec.clone(), "R3");
    spec.ratings.invalidate();
    spec.ratings.reviewed = true;
    add(&mut e, spec.clone(), "R4");
    let mut s = e.snapshot().clone();
    let findings: Vec<_> = checks::erc(&s)
        .into_iter()
        .filter(|f| f.rule_id == "ERC_GENERIC_COMPONENT")
        .collect();
    assert_eq!(findings.len(), 3);
    assert!(
        findings
            .iter()
            .any(|f| f.targets.iter().any(|target| target.object_id == id))
    );
    s.manifest.variants.insert(
        Id::new_v4(),
        AssemblyVariant {
            name: "Reduced".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                id,
                PartVariation {
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
                    alternate: None,
                    not_fitted: true,
                    comment: None,
                },
            )]
            .into(),
        },
    );
    let consolidated = eda_engine::variants::consolidated_bom(&s);
    for csv in [assembly::bom_csv(&s), consolidated.clone()] {
        assert_eq!(csv.lines().count(), 5, "{csv}");
        for expected in [
            "SKU1",
            "SKU2",
            "Reviewed",
            "Placeholder",
            "Power (mW)",
            "Tolerance (ppm)",
            "Tempco (ppm/K)",
            "3500",
        ] {
            assert!(csv.contains(expected), "{csv}");
        }
    }
    assert!(
        consolidated
            .lines()
            .any(|l| l.contains("SKU1") && l.contains("R1,1,0,")),
        "{consolidated}"
    );
    let fp = s.schematic.components[0].footprint_id.unwrap();
    s.footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == fp)
        .unwrap()
        .pads[0]
        .width += 1;
    assert!(spec.check_geometry(&s).is_err());
}

#[test]
fn separated_units_survive_matching_and_catalog_edits_restore_review() {
    let mut e = Engine::new(fixture::empty_project("Catalog"));
    let mut spec = generic::search("20 k 0603").remove(0);
    let catalog = eda_engine::sourcing::examples();
    let p = &catalog.0[0];
    let mut wrong = p.resistor.clone();
    wrong.resistance_milliohms = 20_000;
    assert!(spec.match_resistor(&wrong, "Test", "20OHM").is_err());
    spec.match_resistor(&p.resistor, "Test", "20K").unwrap();
    spec.ratings.reviewed = true;
    add(&mut e, spec.clone(), "R1");
    let c = &e.snapshot().schematic.components[0];
    let cat = eda_model::schematic::CatalogPart {
        id: Id::new_v4(),
        resistor: p.resistor.clone(),
        supplier: p.supplier.clone(),
        order_code: p.offers[0].sku.clone(),
        packing: p.offers[0].packing.clone(),
        source: p.source.clone(),
        symbol_id: c.symbol_id,
        footprint_id: c.footprint_id.unwrap(),
    };
    e.execute(
        e.revision(),
        Command::AcquireResistor {
            part: Box::new(cat.clone()),
        },
    )
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Catalog.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    let bom = assembly::bom_csv(e.snapshot());
    assert!(bom.contains("20k") && bom.contains("20K") && !bom.contains("20OHM"));
    for i in 2..=5 {
        e.execute(
            e.revision(),
            Command::AddComponent {
                catalog_part: Some(cat.id),
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: Some(cat.footprint_id),
                sheet_id: e.snapshot().schematic.sheets[0].id,
                symbol_id: cat.symbol_id,
                position: at(25_000_000 * i, 30_000_000),
                rotation: 0,
                designator: format!("R{i}"),
                value: cat.resistor.value_label(),
            },
        )
        .unwrap();
    }
    let ids: Vec<_> = e
        .snapshot()
        .schematic
        .components
        .iter()
        .map(|c| c.id)
        .collect();
    let acquired = &e.snapshot().schematic.components[1];
    assert!(Spec::from_component(e.snapshot(), acquired).is_none());
    let before = assembly::bom_csv(e.snapshot());
    e.execute(
        e.revision(),
        Command::SetSymbolMode {
            component_id: ids[1],
            mode: generic::SymbolMode::Iec,
        },
    )
    .unwrap();
    assert_eq!(before, assembly::bom_csv(e.snapshot()));
    let single = |i: usize, value: &str| Command::SetComponent {
        component_id: ids[i],
        designator: None,
        footprint_id: None,
        value: Some(value.into()),
    };
    let bulk = |value: &str| Command::SetComponentValues {
        component_ids: vec![ids[2]],
        value: value.into(),
    };
    let rev = e.revision();
    for invalid in [single(1, "100nF"), bulk("100nF")] {
        assert!(e.execute(rev, invalid).is_err());
        assert_eq!(rev, e.revision());
    }
    e.execute(rev, single(1, "10k")).unwrap();
    e.execute(e.revision(), bulk("22k")).unwrap();
    e.execute(
        e.revision(),
        Command::SetComponent {
            component_id: ids[3],
            designator: None,
            value: None,
            footprint_id: Some(Some(generic::pattern("0805").unwrap().id)),
        },
    )
    .unwrap();
    save_all(&path, e.snapshot()).unwrap();
    let saved = load_project(&path).unwrap();
    let findings = checks::erc(&saved);
    for c in &saved.schematic.components[1..4] {
        assert!(c.part_options.catalog_part.is_none());
        assert!(!Spec::from_component(&saved, c).unwrap().ratings.reviewed);
        assert!(
            findings
                .iter()
                .any(|f| f.rule_id == "ERC_GENERIC_COMPONENT" && f.object_ids.contains(&c.id))
        );
        assert_eq!(
            saved
                .schematic
                .bindings
                .iter()
                .filter(|b| b.component_id == c.id)
                .count(),
            2
        );
    }
    assert_eq!(
        saved.schematic.components[4].part_options.catalog_part,
        Some(cat.id)
    );
    let bom = assembly::bom_csv(&saved);
    assert_eq!(bom.matches("Placeholder").count(), 3, "{bom}");
    assert_eq!(bom.matches(&cat.order_code).count(), 1, "{bom}");
}

#[test]
fn mode_guard_checks_stock_drawing_and_numbered_anchors() {
    use generic::SymbolMode::*;
    let mut e = Engine::new(fixture::empty_project("mode guard"));
    let mut spec = generic::family("r").unwrap().draft();
    let component_id = add(&mut e, spec.clone(), "R1");
    let cmd = |mode| Command::SetSymbolMode { component_id, mode };
    let rev = e.revision();
    let result = e.execute(rev, cmd(Inherit)).unwrap();
    assert!(result.transaction_id.is_none());
    assert_eq!(e.revision(), rev);
    let source = e.snapshot().clone();
    let symbol_id = source.schematic.components[0].symbol_id;
    let original = source
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == symbol_id)
        .unwrap();
    assert!(generic::supports_modes(original));
    for mode in [Inherit, Ansi] {
        spec.mode = mode;
        let copy = spec.project_copy(&source, true).unwrap();
        assert!(!generic::supports_modes(&copy.symbol));
        assert_ne!(copy.symbol.id, original.id);
        assert!(
            copy.symbol
                .artwork
                .iter()
                .map(|g| &g.vertices)
                .eq(generic::display_symbol(original, mode.iec(true))
                    .artwork
                    .iter()
                    .map(|g| &g.vertices))
        );
        assert_eq!(
            generic::display_symbol(&copy.symbol, false),
            generic::display_symbol(&copy.symbol, true)
        );
    }
    for change in 0..6 {
        let mut state = source.clone();
        let symbol = state
            .symbols
            .symbols
            .iter_mut()
            .find(|s| s.id == symbol_id)
            .unwrap();
        match change {
            0 => symbol.artwork[0].vertices[0].x += 500,
            1 => symbol.pins[0].position.x += 500,
            2 => {
                symbol.pins[0].number = "2".into();
                symbol.pins[1].number = "1".into();
            }
            3 => symbol.import.as_mut().unwrap().provider = "import".into(),
            4 => symbol.import = None,
            _ => symbol.import.as_mut().unwrap().device_key = "r:other".into(),
        }
        assert!(!generic::supports_modes(symbol));
        assert_eq!(generic::display_symbol(symbol, true).as_ref(), symbol);
        assert!(spec.check_geometry(&state).is_err());
        if change >= 3 {
            assert!(spec.project_copy(&state, true).is_err());
            assert!(spec.project_part(&state).is_err());
        }
        let mut e = Engine::new(state);
        let rev = e.revision();
        let before = e.snapshot().clone();
        assert!(e.execute(rev, cmd(Iec)).is_err());
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot(), &before);
    }
    let mut styled = original.clone();
    styled.artwork[0].ink.local = true;
    styled.artwork[0].ink.line = Some([1, 2, 3]);
    assert!(generic::supports_modes(&styled));
}

#[test]
fn caption_clearance_indexes_final_wire_approach_and_manual_sibling() {
    use eda_engine::alignment::{PinLeads, caption_left};
    let mut sheet = fixture::empty_project("clearance").schematic;
    let sheet_id = sheet.sheets[0].id;
    let pin = Point::new(0, 0);
    let bend = Point::new(0, 5_000_000);
    sheet.wires.push(eda_model::schematic::Wire {
        id: Id::new_v4(),
        sheet_id,
        vertices: vec![Point::new(500, 5_000_000), bend, pin],
        width_um: Some(400),
        color: None,
    });
    let index = PinLeads::new(&sheet);
    assert_eq!(index.at(sheet_id, pin).collect::<Vec<_>>(), [(bend, 0.2)]);
    let field = [-1., 1., 5., 3.];
    assert_eq!(caption_left(field, &[], 0.5), -1.);
    let lead = [-0.2, 0., 0.2, 10.];
    assert_eq!(caption_left(field, &[lead], 0.5), 0.7);
    assert_eq!(caption_left(field, &[lead, [0., 1., 9., 4.]], 0.5), -6.7);
}

#[test]
fn mode_preview_and_copy_keep_project_strokes_on_numbered_leads() {
    let family = generic::family("r").unwrap();
    let mut e = Engine::new(fixture::empty_project("styled"));
    let mut spec = family.draft();
    spec.mode = generic::SymbolMode::Iec;
    add(&mut e, spec.clone(), "R1");
    let stock = spec.part().unwrap().symbol;
    let edits = stock
        .artwork
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let mut ink = g.ink;
            ink.line = Some([i as u8, 2, 3]);
            eda_engine::appearance::Edit::Graphic {
                id: g.id,
                ink,
                filled: g.filled,
            }
        })
        .collect();
    e.execute(e.revision(), Command::SetSchematicAppearance { edits })
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("styled.PrjPcb");
    save_all(&path, e.snapshot()).unwrap();
    let mut state = load_project(&path).unwrap();
    let mut decoy = stock.clone();
    decoy.id = Id::new_v4();
    state.symbols.symbols.insert(0, decoy);
    assert!(family.mode_available(&state));
    let preview = spec.project_part(&state).unwrap();
    let copy = spec.project_copy(&state, false).unwrap();
    for symbol in [
        generic::display_symbol(&preview.symbol, true).as_ref(),
        &copy.symbol,
    ] {
        assert_ne!(symbol.artwork[0].vertices, stock.artwork[0].vertices);
        for (i, stroke) in symbol.artwork.iter().enumerate() {
            assert!(stroke.ink.local);
            assert_eq!(stroke.ink.line, Some([i as u8, 2, 3]));
        }
    }
}

#[test]
fn automatic_comment_avoids_downward_lead_in_print() {
    let mut e = Engine::new(fixture::empty_project("comment"));
    let spec = generic::family("r").unwrap().draft();
    let pin = spec.part().unwrap().symbol.pins[1].position;
    add(&mut e, spec, "R1");
    let mut state = e.snapshot().clone();
    let c = &mut state.schematic.components[0];
    c.rotation = 90;
    c.part_options.comment = Some("LongComment".into());
    c.part_options.hide_comment = false;
    let at = eda_engine::connectivity::pin_position(c, pin);
    state.schematic.wires.push(eda_model::schematic::Wire {
        id: Id::new_v4(),
        sheet_id: c.sheet_id,
        vertices: vec![at, Point::new(at.x, at.y + 5_000_000)],
        color: None,
        width_um: None,
    });
    for hide in [true, false] {
        state.schematic.components[0].part_options.hide_value = hide;
        let page = eda_engine::publishing::schematic_page(&state, &Default::default(), 0).unwrap();
        let x: f64 = page
            .svg
            .split_once(">LongComment</text>")
            .unwrap()
            .0
            .rsplit_once("<text x=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(x > at.x as f64 * 0.00000254 + 0.4);
    }
}

#[test]
fn array_terminal_mark_follows_identity_and_clear_side() {
    use generic::{ArrayOrder, PadArray, array_mark_warning, array_pattern};
    let mut a = PadArray {
        columns: 2,
        names: "2 1".into(),
        ..Default::default()
    };
    for names in ["2 1", "A2 A1", "A1 1"] {
        a.names = names.into();
        let fp = array_pattern(&[a.clone()]).unwrap();
        assert_eq!(fp.pads[0].shape, eda_model::PadShape::Rectangle);
        let line = &fp.legend[0].vertices;
        assert_eq!(line[0].x + line[1].x, 2 * fp.pads[1].position.x);
    }
    a.names.clear();
    a.columns = 3;
    a.rows = 2;
    a.numbering = ArrayOrder::Counterclockwise;
    a.mirror = true;
    let fp = array_pattern(&[a.clone()]).unwrap();
    let first = fp.pads[0].position;
    assert!(first.x > 0 && first.y < 0);
    assert!(fp.legend[0].vertices[0].y < first.y);
    a.rotation = 180;
    let fp = array_pattern(&[a]).unwrap();
    assert!(fp.legend[0].vertices[0].y > fp.pads[0].position.y);
    let center = PadArray {
        columns: 3,
        rows: 3,
        names: "2 3 4 5 1 6 7 8 9".into(),
        ..Default::default()
    };
    let fp = array_pattern(&[center]).unwrap();
    assert!(fp.legend.is_empty() && array_mark_warning(&fp).is_some());
    let banks = [
        PadArray {
            first: "2".into(),
            ..Default::default()
        },
        PadArray {
            y_um: -3000,
            slot_um: 1300,
            ..Default::default()
        },
    ];
    let fp = array_pattern(&banks).unwrap();
    assert_eq!(fp.details.slots[0].pad, fp.pads[1].id);
    assert!(fp.legend[0].vertices[0].y < fp.pads[1].position.y);
    let mut e = Engine::new(fixture::empty_project("mark"));
    let mut s = generic::family("header").unwrap().draft();
    s.arrays = banks.into();
    add(&mut e, s, "J1");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mark.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    assert!(
        load_project(&path)
            .unwrap()
            .footprints
            .footprints
            .contains(&fp)
    );
}

#[test]
fn array_omission_rotation_and_numbering() {
    use eda_engine::library::authoring::mm;
    use generic::{ArrayOrder, PadArray, array_pattern};
    let mut a = PadArray {
        columns: 8,
        ring_um: 5000,
        rotate_items: true,
        omit: "1".into(),
        ..Default::default()
    };
    let run = |a: &PadArray| array_pattern(std::slice::from_ref(a));
    assert!(run(&a).unwrap_err().to_string().contains("Site 2"));
    a.square_first = false;
    assert!(run(&a).is_ok());
    a.slot_um = 1300;
    assert!(run(&a).is_err());
    a.omit = "2 4 6 8".into();
    assert_eq!(run(&a).unwrap().details.slots[1].width, mm(1.3));
    a.rotate_items = false;
    a.first = "001".into();
    for bad in ["0", "9", "1,1", "+2", "3.1", "1 2 3 4 5 6 7 8"] {
        a.omit = bad.into();
        assert!(run(&a).is_err());
    }
    a.omit = "3".into();
    let fp = run(&a).unwrap();
    assert_eq!(
        fp.pads
            .iter()
            .map(|p| p.number.as_str())
            .collect::<Vec<_>>(),
        ["1", "2", "4", "5", "6", "7", "8"]
    );
    assert_eq!(fp.pads[3].position, Point::new(mm(-5.), 0));
    a.step = 3;
    a.first = "P007".into();
    assert_eq!(run(&a).unwrap().pads[2].number, "P16");
    a.first = "4294967295".into();
    assert!(run(&a).is_err());
    a.first = "0".into();
    assert!(run(&a).is_err());
    a.first = "1".into();
    a.step = 0;
    assert!(run(&a).is_err());
    a.names = "A B C D E F G".into();
    assert_eq!(run(&a).unwrap().pads[2].number, "C");
    let mut grid = PadArray {
        rows: 2,
        columns: 2,
        numbering: ArrayOrder::Counterclockwise,
        mirror: true,
        pitch_x_um: 2541,
        ..Default::default()
    };
    let fp = run(&grid).unwrap();
    assert_eq!(fp.pads[1].position, Point::new(mm(1.2705), mm(-1.27)));
    grid.columns = 1025;
    grid.rows = 1;
    assert!(run(&grid).unwrap_err().to_string().contains("1024"));
}

#[test]
fn array_reopened_edit_reviews_sheet_and_both_libraries() {
    use eda_format::project_io::save_documents;
    let mut e = Engine::new(fixture::empty_project("linked"));
    let mut s = generic::family("header").unwrap().draft();
    s.arrays = vec![generic::PadArray {
        columns: 5,
        rows: 2,
        numbering: generic::ArrayOrder::Columns,
        ..Default::default()
    }];
    s.ratings.reviewed = true;
    let id = add(&mut e, s.clone(), "J1");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("linked.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    for (pitch, width) in [(2000, 1750), (2000, 1600)] {
        let mut e = Engine::new(load_project(&path).unwrap());
        s.arrays[0].pitch_x_um = pitch;
        s.arrays[0].width_um = width;
        s.arrays[0].height_um = width;
        edit(&mut e, s.clone(), id);
        let state = e.snapshot();
        let sheet = state.schematic.id;
        let mut expected = vec![sheet, state.footprints.id, state.symbols.id];
        expected.sort();
        for &doc in &expected {
            assert_eq!(e.save_dependencies(&[doc]), expected);
        }
        assert!(e.validate_library_save(&[sheet]).is_err());
        assert!(
            e.validate_library_save(&[sheet, state.footprints.id])
                .is_err()
        );
        assert!(e.prepare_discard(&[state.symbols.id]).is_err());
        e.validate_library_save(&expected).unwrap();
        save_documents(&path, state, Some(&expected)).unwrap();
        let next = load_project(&path).unwrap();
        assert_eq!(
            Spec::from_component(&next, &next.schematic.components[0])
                .unwrap()
                .arrays,
            s.arrays
        );
    }
}

#[test]
fn guided_polarity_follows_symbol_pin_number() {
    use generic::{PackageGuide, PackageMark};
    let mut s = generic::family("electro").unwrap().draft();
    s.arrays = generic::guide_examples()
        .into_iter()
        .filter(|a| a.guide == Some(PackageGuide::Radial))
        .collect();
    let mut e = Engine::new(fixture::empty_project("polar"));
    let component_id = add(&mut e, s.clone(), "C1");
    s.arrays[0].body.as_mut().unwrap().mark = PackageMark::Negative;
    assert!(s.footprint().unwrap_err().to_string().contains("pad 1 (+)"));
    assert!(s.project_part(e.snapshot()).is_err());
    assert!(s.project_copy(e.snapshot(), false).is_err());
    let before = e.snapshot().clone();
    let rev = e.revision();
    assert!(
        e.execute(
            rev,
            Command::PutGeneric {
                spec: Box::new(s.clone()),
                target: Target::Edit {
                    component_id,
                    reselected_order: false
                }
            }
        )
        .is_err()
    );
    assert_eq!(rev, e.revision());
    assert_eq!(&before, e.snapshot());
    s.arrays[0].guide = None;
    s.arrays[0].names = "2 1".into();
    let fp = s.footprint().unwrap();
    assert_eq!(fp.pads[0].number, "2");
    assert!(fp.legend.last().unwrap().vertices[0].x < fp.pads[0].position.x);
    edit(&mut e, s.clone(), component_id);
    s.arrays[0].body.as_mut().unwrap().mark = PackageMark::Positive;
    assert!(s.footprint().unwrap_err().to_string().contains("pad 2 (-)"));
    s.family = "header".into();
    assert!(s.part().is_ok());
}

#[test]
fn guided_family_and_topology_checked_before_authoring() {
    use generic::PackageGuide::*;
    let mut s = generic::family("header").unwrap().draft();
    let e = Engine::new(fixture::empty_project("family"));
    for a in generic::guide_examples() {
        let guide = a.guide.unwrap();
        s.arrays = vec![a];
        if matches!(guide, Header | Socket | Terminal | Sip) {
            assert!(s.validate().is_ok());
            s.arrays[0].mirror = true;
        }
        assert!(s.project_part(e.snapshot()).is_err());
        assert!(s.validate().is_err());
        s.arrays[0].guide = None;
        s.validate().unwrap();
    }
}

#[test]
fn guided_package_mark_needs_clear_corridor() {
    use generic::{PackageMark, PadArray, array_pattern};
    let mut a = PadArray {
        columns: 3,
        names: "2 1 3".into(),
        body: Some(Default::default()),
        ..Default::default()
    };
    for names in ["2 1 3", "A2 A1 A3", "A1 1 A3"] {
        a.names = names.into();
        for rotation in [0, 90, 180, 270] {
            a.rotation = rotation;
            a.mirror = rotation >= 180;
            let fp = array_pattern(&[a.clone()]).unwrap();
            let tip = fp.legend.last().unwrap().vertices[1];
            let p = fp.pads[1].position;
            assert_eq!(tip.x == p.x, rotation.is_multiple_of(180));
            assert_eq!(tip.y == p.y, !rotation.is_multiple_of(180));
        }
    }
    a.rows = 3;
    a.names = "2 3 4 5 1 6 7 8 9".into();
    assert!(
        array_pattern(&[a.clone()])
            .unwrap_err()
            .to_string()
            .contains("No mark")
    );
    a.body.as_mut().unwrap().mark = PackageMark::None;
    array_pattern(&[a]).unwrap();
}

#[test]
fn physical_mark_follows_mapped_terminal() {
    use eda_model::physical::{Dimension, Housing, Measure};
    for (key, index) in [
        ("r", 0),
        ("r", 1),
        ("film", 0),
        ("d", 0),
        ("terminal", 0),
        ("555", 0),
        ("555", 1),
        ("qfn", 0),
        ("qfn", 1),
    ] {
        let mut spec = physical_spec(key, index);
        if key == "terminal" {
            let Housing::Pattern(p) = &mut spec.physical.as_mut().unwrap().housing else {
                unreachable!()
            };
            p.pins = 64;
            p.dimensions
                .insert(Measure::Width, Dimension::nominal(147200));
            p.dimensions
                .insert(Measure::Pitch, Dimension::nominal(2300));
        }
        let part = spec.part().unwrap();
        let fp = &part.footprint;
        // Silk trimmed from the body consists solely of two-point segments.
        let marks: Vec<_> = fp.legend.iter().filter(|l| l.vertices.len() > 2).collect();
        if matches!(key, "r" | "film") {
            assert!(marks.is_empty());
            continue;
        }
        assert_eq!(marks.len(), 1);
        let pin = part.symbol.pins.iter().find(|p| p.number == "1").unwrap();
        if key == "d" {
            assert_eq!(pin.name, "K");
        }
        let pad = fp
            .pads
            .iter()
            .find(|p| pin.pad_numbers().any(|n| *n == p.number))
            .unwrap();
        let terminal = fp
            .details
            .physical
            .as_ref()
            .unwrap()
            .terminals
            .iter()
            .find(|t| t.pad_number == pad.number)
            .unwrap();
        let tip = marks[0].vertices[1];
        assert_eq!(tip.y, terminal.center.y);
        assert!(tip.x < terminal.center.x);
        assert!(
            fp.pads
                .iter()
                .all(|p| tip.x + marks[0].width / 2 < p.position.x - p.width / 2)
        );
    }
    for mut recipe in eda_model::physical::Recipe::examples() {
        for side in [-1, 1] {
            let Housing::RadialCan(can) = &mut recipe.housing else {
                unreachable!()
            };
            can.positive_right = side > 0;
            let part = radial_spec(recipe.clone()).part().unwrap();
            let pos = part.symbol.pins.iter().find(|p| p.name == "+").unwrap();
            let fp = &part.footprint;
            let pad = fp
                .pads
                .iter()
                .find(|p| pos.pad_numbers().any(|n| *n == p.number))
                .unwrap();
            assert_eq!(pad.position.x.signum(), side);
            let plus = &fp.legend[fp.legend.len() - 2..];
            assert_eq!(plus[0].vertices[0].y, pad.position.y);
            assert_eq!(plus[1].vertices[0].x, plus[1].vertices[1].x);
            assert!(plus.iter().all(|l| {
                l.vertices
                    .iter()
                    .all(|v| side * v.x - l.width / 2 > side * pad.position.x + pad.width / 2)
            }));
        }
    }
}

#[test]
fn physical_extremes_reject_contact_collisions_and_missed_lands() {
    use eda_model::physical::{Housing, Lands, Measure::*};
    for (family, index, key, minimum, maximum) in [
        ("qfn", 0, Width, Some(2900), None),
        ("qfn", 0, Depth, Some(2900), None),
        ("qfn", 0, Pitch, Some(240), None),
        ("qfn", 0, Pitch, None, Some(680)),
        ("qfn", 0, ContactLength, None, Some(550)),
        ("555", 1, Pitch, Some(400), None),
        ("555", 1, Span, Some(3800), None),
        ("555", 1, Span, None, Some(7800)),
        ("555", 0, Pitch, Some(490), None),
        ("terminal", 0, Pitch, Some(780), None),
        ("c", 0, Width, Some(600), None),
        ("c", 0, Width, None, Some(3200)),
        ("r", 0, Pitch, Some(7400), None),
    ] {
        let mut s = physical_spec(family, index);
        let r = s.physical.as_mut().unwrap();
        let Housing::Pattern(p) = &mut r.housing else {
            unreachable!()
        };
        let d = p.dimensions.get_mut(&key).unwrap();
        d.min_um = minimum;
        d.max_um = maximum;
        if family == "qfn"
            && let Lands::Surface { exposed_um, .. } = &mut r.lands
        {
            *exposed_um = if key == ContactLength {
                1950
            } else if matches!(key, Width | Depth) {
                2150
            } else {
                1500
            };
        }
        assert!(
            s.footprint().is_err(),
            "{family} {key:?} {minimum:?} {maximum:?}"
        );
    }
    let mut r = eda_model::physical::Recipe::radial(10000, 12500);
    let Housing::RadialCan(can) = &mut r.housing else {
        unreachable!()
    };
    can.pitch.min_um = Some(550);
    assert!(generic::physical::generate(&r).is_err());
}

#[test]
fn physical_qfn_rejects_ep_contact_shorts_before_placement() {
    use eda_model::physical::Lands;
    let mut e = Engine::new(fixture::empty_project("QFN"));
    let before = e.snapshot().clone();
    for (span_um, exposed_um) in [(3200, 0), (3200, 2300), (2600, 1200)] {
        let mut spec = physical_spec("qfn", 0);
        spec.physical.as_mut().unwrap().lands = Lands::Surface {
            span_um,
            exposed_um,
            length_um: 800,
            width_um: 250,
        };
        // Last case: a larger EP contact on the part reaches inward lands.
        if span_um == 2600 {
            use eda_model::physical::{Dimension, Housing, Measure};
            let Housing::Pattern(p) = &mut spec.physical.as_mut().unwrap().housing else {
                unreachable!()
            };
            p.dimensions
                .insert(Measure::Exposed, Dimension::nominal(1900));
        }
        assert!(generic::physical::review(e.snapshot(), None, &spec).is_err());
        let target = Target::Place {
            sheet_id: before.schematic.sheets[0].id,
            designator: "U1".into(),
            position: at(0, 0),
            rotation: 0,
            mirrored: false,
            cut_wire: None,
        };
        assert!(
            e.execute(
                e.revision(),
                Command::PutGeneric {
                    target,
                    spec: Box::new(spec)
                }
            )
            .is_err()
        );
        assert_eq!(e.snapshot(), &before);
    }
}

#[test]
fn physical_qfn_preserves_side_mark_and_identity() {
    use eda_model::physical::Lands;
    for (index, id) in [(0, "faf3c3ba"), (1, "f2decafa")] {
        let mut s = physical_spec("qfn", index);
        for wide in [false, true] {
            if wide {
                let Lands::Surface { width_um, .. } = &mut s.physical.as_mut().unwrap().lands
                else {
                    unreachable!()
                };
                *width_um = 350;
            }
            let fp = s.footprint().unwrap();
            if !wide {
                assert!(fp.id.to_string().starts_with(id), "{}", fp.id);
            }
            let tip = fp.legend.last().unwrap().vertices[1];
            assert_eq!(tip.y, fp.pads[0].position.y);
            assert!(tip.x < fp.pads[0].position.x - fp.pads[0].width / 2);
        }
    }
}

#[test]
fn guided_tssop_uses_native_grid_for_mark_clearance() {
    use eda_engine::library::authoring::mm;
    let mut a = generic::guide_examples().remove(9);
    let before = a.clone();
    a.pitch_y_um = 800;
    a.height_um = 400;
    generic::follow_pitch(&before, &mut a);
    let fp = generic::array_pattern(&[a]).unwrap();
    let tip = fp.legend.last().unwrap().vertices[1];
    assert!((tip.x - mm(-4.125)).abs() <= 4);
    assert_eq!(tip.y, mm(2.4));
}

// V18. Reconstruct the project drawings shipped before 8ebb487, b9bfcbc
// and 92d36bb without consulting the project's compatibility resolver.
fn former_terminal(key: &str) -> eda_model::Symbol {
    let f = *generic::family(key).unwrap();
    if key != "tri" {
        let boxed = generic::Family { glyph: "box", ..f };
        let s = boxed.part(f.packages).unwrap().symbol;
        assert_eq!(s.pins[0].position, Point::new(-3_000_000, -1_000_000));
        assert_eq!(s.pins[1].position, Point::new(-3_000_000, 0));
        assert_eq!(
            s.pins[2].position,
            Point::new(3_000_000, if key == "triac" { -1_000_000 } else { 0 })
        );
        assert_eq!(s.artwork.len(), s.pins.len() + 1);
        return s;
    }
    let mut s = f.draft().part().unwrap().symbol;
    for (i, p) in s.artwork[1].vertices.iter_mut().enumerate() {
        let angle = std::f64::consts::TAU * (i % 32) as f64 / 32.;
        *p = Point::new(
            -1_000_000 + (200_000. * angle.cos()).round() as i64,
            -1_300_000 + (200_000. * angle.sin()).round() as i64,
        );
    }
    s.artwork[2].vertices[1] = Point::new(-1_000_000, -1_500_000);
    s
}

fn wire_terminals(e: &mut Engine, component_id: Id) {
    use eda_engine::connectivity::pin_position;
    let c = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.id == component_id)
        .unwrap()
        .clone();
    let s = e
        .snapshot()
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == c.symbol_id)
        .unwrap()
        .clone();
    for pin in &s.pins {
        let a = pin_position(&c, pin.position);
        let lead = s
            .artwork
            .iter()
            .find(|l| l.vertices.first() == Some(&pin.position))
            .unwrap();
        let b = pin_position(&c, lead.vertices[1]);
        let end = at(
            a.x + (a.x - b.x).signum() * 2_000_000,
            a.y + (a.y - b.y).signum() * 2_000_000,
        );
        e.execute(
            e.revision(),
            Command::PlaceWire {
                sheet_id: c.sheet_id,
                vertices: vec![at(a.x, a.y), end.clone()],
            },
        )
        .unwrap();
        e.execute(
            e.revision(),
            Command::PlaceNetLabel {
                sheet_id: c.sheet_id,
                position: end,
                name: format!("{}_{}", c.designator, pin.number),
            },
        )
        .unwrap();
    }
}

#[test]
fn terminal_stock_survives_wired_sibling_eco_and_reopen() {
    use generic::SymbolMode::{Ansi, Iec};
    for key in ["triac", "opto", "tri"] {
        let mut spec = generic::family(key).unwrap().draft();
        spec.ratings.reviewed = true;
        let mut e = Engine::new(fixture::empty_project(key));
        let old = add(&mut e, spec.clone(), "U1");
        let mut state = e.snapshot().clone();
        let former = former_terminal(key);
        *state
            .symbols
            .symbols
            .iter_mut()
            .find(|s| s.id == former.id)
            .unwrap() = former.clone();
        let mut e = Engine::new(state);
        wire_terminals(&mut e, old);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prior.edaproj");
        save_all(&path, e.snapshot()).unwrap();
        let mut e = Engine::new(load_project(&path).unwrap());
        assert_eq!(
            spec.project_part_for(e.snapshot(), Some(old))
                .unwrap()
                .symbol,
            former
        );
        let fresh = spec.project_part(e.snapshot()).unwrap().symbol;
        assert_ne!(fresh.id, former.id);
        assert_eq!(
            fresh.pins[0].position,
            spec.part().unwrap().symbol.pins[0].position
        );
        let sheet_id = e.snapshot().schematic.sheets[0].id;
        e.execute(
            e.revision(),
            Command::PutGeneric {
                spec: Box::new(spec.clone()),
                target: Target::Place {
                    sheet_id,
                    designator: "U2".into(),
                    position: at(40_000_000, 15_000_000),
                    rotation: 90,
                    mirrored: true,
                    cut_wire: None,
                },
            },
        )
        .unwrap();
        let new = e.snapshot().schematic.components.last().unwrap().id;
        wire_terminals(&mut e, new);
        for id in [old, new] {
            let mut changed = spec.clone();
            changed.value.push('X');
            edit(&mut e, changed, id);
        }
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
        assert!(eda_engine::connectivity::schematic_junctions(e.snapshot()).is_empty());
        let pcb = &e.snapshot().pcb;
        assert_eq!(pcb.nets.len(), 2 * fresh.pins.len());
        for c in &pcb.components {
            assert_eq!(c.footprint_id, spec.footprint().unwrap().id);
            for pin in &fresh.pins {
                let pad = pcb
                    .pads
                    .iter()
                    .find(|p| p.component_id == c.id && p.number == pin.number)
                    .unwrap();
                let net = pcb.nets.iter().find(|n| Some(n.id) == pad.net_id).unwrap();
                assert_eq!(net.member_pad_ids, [pad.id]);
                assert_eq!(net.name, format!("{}_{}", c.designator, pin.number));
            }
        }
        let before = e.snapshot().clone();
        let mode = |component_id, mode| Command::SetSymbolMode { component_id, mode };
        let rev = e.revision();
        if key == "tri" {
            e.execute(rev, mode(new, Iec)).unwrap();
            let tx = e.undo_tip().unwrap();
            let after = e.snapshot().clone();
            e.execute(e.revision(), Command::Undo { transaction_id: tx })
                .unwrap();
            assert_eq!(
                e.snapshot().schematic.components,
                before.schematic.components
            );
            assert!(e.execute(rev, mode(old, Ansi)).is_err());
            assert_eq!(e.redo_tip(), Some(tx));
            e.execute(e.revision(), Command::Redo { transaction_id: tx })
                .unwrap();
            assert_eq!(
                e.snapshot().schematic.components,
                after.schematic.components
            );
            e.execute(e.revision(), mode(old, Iec)).unwrap();
            e.execute(e.revision(), mode(old, Ansi)).unwrap();
            assert_eq!(generic::display_symbol(&former, false).as_ref(), &former);
        } else {
            let dirty = e.dirty_documents().clone();
            let undo = e.undo_tip();
            for id in [old, new] {
                assert!(e.execute(rev, mode(id, Iec)).is_err());
            }
            assert_eq!(e.revision(), rev);
            assert_eq!(e.undo_tip(), undo);
            assert_eq!(e.dirty_documents(), &dirty);
            assert_eq!(e.snapshot(), &before);
        }
        save_all(&path, e.snapshot()).unwrap();
        let mut e = Engine::new(load_project(&path).unwrap());
        assert_eq!(e.snapshot().pcb, before.pcb);
        assert_eq!(e.snapshot().schematic.wires, before.schematic.wires);
        assert!(e.snapshot().symbols.symbols.contains(&former));
        assert!(e.snapshot().symbols.symbols.contains(&fresh));
        assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
        add(&mut e, spec.clone(), "U3");
        assert_eq!(
            e.snapshot().schematic.components.last().unwrap().symbol_id,
            fresh.id
        );
    }
}

#[test]
fn terminal_opto_erc_tracks_disconnected_emitter_and_imported_mark() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("Isolation.kicad_pro");
    let path = dir.path().join("Isolation.edaproj");
    let [root, symbol, footprint] = std::array::from_fn(|_| Id::new_v4());
    fs::write(&project, "{}").unwrap();
    fs::write(
        project.with_extension("kicad_sch"),
        format!(
            r#"(kicad_sch (uuid {root})(paper "A4")
        (lib_symbols (symbol "CF-Opto" (property Reference U)(property Footprint CF:DIP4)
          (symbol "CF-Opto_1_1"
            (rectangle (start -3 -1)(end 3 4)(stroke(width 0.15))(fill(type none)))
            (pin passive line (at -7.62 2.54 0)(length 4.62)(name A)(number 1))
            (pin passive line (at -7.62 0 0)(length 4.62)(name K)(number 2))
            (pin open_emitter line (at 7.62 0 180)(length 4.62)(name E)(number 3))
            (pin open_collector line (at 7.62 2.54 180)(length 4.62)(name C)(number 4)))))
        (no_connect (at 45.72 38.1))
        (symbol (at 38.1 38.1 0)(uuid {symbol})(lib_id CF:Opto)(lib_name CF-Opto)(on_board yes)
          (property Reference U1)(property Value Opto)(property Footprint CF:DIP4)
          (instances (project Isolation (path "/{root}"(reference U1)(unit 1))))))"#
        ),
    )
    .unwrap();
    fs::write(
        project.with_extension("kicad_pcb"),
        format!(
            r#"(kicad_pcb (footprint CF:DIP4 (layer F.Cu)(uuid {footprint})(at 50 50 0)
        (path "/{symbol}")(property Reference U1 (layer F.SilkS))
        (pad 1 thru_hole circle(at 0 0)(size 1.6 1.6)(drill 0.8)(layers *.Cu *.Mask))
        (pad 2 thru_hole circle(at 0 2.54)(size 1.6 1.6)(drill 0.8)(layers *.Cu *.Mask))
        (pad 3 thru_hole circle(at 7.62 2.54)(size 1.6 1.6)(drill 0.8)(layers *.Cu *.Mask))
        (pad 4 thru_hole circle(at 7.62 0)(size 1.6 1.6)(drill 0.8)(layers *.Cu *.Mask))))"#
        ),
    )
    .unwrap();
    let (state, _) = eda_engine::kicad_project::convert_schematic(&project).unwrap();
    let mut e = Engine::new(state);
    let c = &e.snapshot().schematic.components[0];
    let component_id = c.id;
    let sheet_id = c.sheet_id;
    assert_eq!(c.part_options.no_connect, ["3"]);
    let mut options = c.part_options.clone();
    let flagged = |e: &Engine, rule: &str| {
        checks::erc(e.snapshot())
            .iter()
            .any(|f| f.rule_id == rule && f.position == Some(Point::new(18_000_000, 15_000_000)))
    };
    let nc = "ERC_NO_CONNECT_WIRED";
    let open = "ERC_REQUIRED_PIN_UNCONNECTED";
    assert!(!flagged(&e, nc) && !flagged(&e, open));
    e.execute(
        e.revision(),
        Command::PlaceWire {
            sheet_id,
            vertices: vec![at(18_000_000, 15_000_000), at(20_000_000, 15_000_000)],
        },
    )
    .unwrap();
    assert!(flagged(&e, nc));
    let wire_id = e.snapshot().schematic.wires[0].id;
    e.execute(e.revision(), Command::DeleteSchematicWire { wire_id })
        .unwrap();
    assert!(!flagged(&e, nc) && !flagged(&e, open));
    options.no_connect.clear();
    let set = |options| Command::SetPartOptions {
        component_id,
        options,
    };
    e.execute(e.revision(), set(options.clone())).unwrap();
    assert!(flagged(&e, open));
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert!(!flagged(&e, open));
    save_all(&path, e.snapshot()).unwrap();
    let marked = Engine::new(load_project(&path).unwrap());
    assert_eq!(
        marked.snapshot().schematic.components[0]
            .part_options
            .no_connect,
        ["3"]
    );
    assert!(!flagged(&marked, open));
    let before = e.snapshot().clone();
    options.no_connect.push("99".into());
    let rev = e.revision();
    assert!(e.execute(rev, set(options)).is_err());
    assert_eq!(e.snapshot(), &before);
    assert_eq!(e.revision(), rev);
    assert_eq!(e.redo_tip(), Some(transaction_id));
    e.execute(rev, Command::Redo { transaction_id }).unwrap();
    save_all(&path, e.snapshot()).unwrap();
    assert!(flagged(&Engine::new(load_project(&path).unwrap()), open));
}

#[test]
fn terminal_shared_step_survives_new_drawing_and_history() {
    let mut e = Engine::new(fixture::empty_project("step"));
    let spec = generic::family("triac").unwrap().draft();
    add(&mut e, spec.clone(), "Q1");
    let mut state = e.snapshot().clone();
    let old = former_terminal("triac");
    *state
        .symbols
        .symbols
        .iter_mut()
        .find(|s| s.id == old.id)
        .unwrap() = old.clone();
    let mut e = Engine::new(state);
    let body = body_spec("terminal", 1).footprint().unwrap();
    let model =
        eda_engine::mechanical::package_model(body.details.physical.as_ref().unwrap()).unwrap();
    let step = eda_model::schematic::StepModel {
        bindings: vec![],
        assets: vec![],
        missing: false,
        additional_placements: vec![],
        name: "override.step".into(),
        contents: model.package_step("terminal").unwrap(),
        placement: String::new(),
    };
    let footprint = spec.footprint().unwrap().id;
    e.execute(
        e.revision(),
        Command::SetStepModel {
            footprint,
            model: Some(step),
        },
    )
    .unwrap();
    let saved = e.snapshot().footprints.clone();
    spec.check_geometry(e.snapshot()).unwrap();
    add(&mut e, spec, "Q2");
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().footprints, saved);
    assert_eq!(e.snapshot().schematic.components.len(), 1);
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("step.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(reopened.footprints, saved);
    assert!(reopened.symbols.symbols.contains(&old));
    let cs = &reopened.schematic.components;
    assert_eq!(cs.len(), 2);
    assert_ne!(cs[0].symbol_id, cs[1].symbol_id);
    assert!(cs.iter().all(|c| c.footprint_id == Some(footprint)));
}

#[test]
fn terminal_old_iec_style_preserves_mode() {
    let mut e = Engine::new(fixture::empty_project("style"));
    let spec = generic::family("tri").unwrap().draft();
    let component_id = add(&mut e, spec.clone(), "U1");
    let mut state = e.snapshot().clone();
    let old = former_terminal("tri");
    *state
        .symbols
        .symbols
        .iter_mut()
        .find(|s| s.id == old.id)
        .unwrap() = old.clone();
    let mut e = Engine::new(state);
    e.execute(
        e.revision(),
        Command::SetSymbolMode {
            component_id,
            mode: generic::SymbolMode::Iec,
        },
    )
    .unwrap();
    let mut ink = old.artwork[0].ink;
    ink.line = Some([4, 5, 6]);
    e.execute(
        e.revision(),
        Command::SetSchematicAppearance {
            edits: vec![eda_engine::appearance::Edit::Graphic {
                id: old.artwork[0].id,
                ink,
                filled: true,
            }],
        },
    )
    .unwrap();
    let changed = spec
        .project_part_for(e.snapshot(), Some(component_id))
        .unwrap()
        .symbol;
    let iec = generic::display_symbol(&changed, true);
    assert_eq!(
        iec.annotations,
        generic::display_symbol(&old, true).annotations
    );
    assert_eq!(iec.artwork[0].ink.line, ink.line);
    assert_ne!(spec.project_part(e.snapshot()).unwrap().symbol.id, old.id);
    spec.check_geometry_for(e.snapshot(), Some(component_id))
        .unwrap();
}

#[test]
fn terminal_prior_local_edits_refuse_reconfiguration() {
    for key in ["triac", "opto", "tri"] {
        let mut e = Engine::new(fixture::empty_project(key));
        let spec = generic::family(key).unwrap().draft();
        let component_id = add(&mut e, spec.clone(), "U1");
        let mut state = e.snapshot().clone();
        let mut old = former_terminal(key);
        old.artwork[1].vertices[0].x += 1;
        *state
            .symbols
            .symbols
            .iter_mut()
            .find(|s| s.id == old.id)
            .unwrap() = old.clone();
        assert!(!generic::supports_modes(&old));
        assert_eq!(spec.project_part(&state).unwrap().symbol, old);
        assert!(spec.check_geometry(&state).is_err());
        let mut e = Engine::new(state);
        let before = e.snapshot().clone();
        let rev = e.revision();
        assert!(
            e.execute(
                rev,
                Command::PutGeneric {
                    spec: Box::new(spec),
                    target: Target::Edit {
                        component_id,
                        reselected_order: false
                    }
                }
            )
            .is_err()
        );
        assert_eq!(e.snapshot(), &before);
        assert_eq!(e.revision(), rev);
        assert!(e.undo_tip().is_none() && e.dirty_documents().is_empty());
    }
}

#[test]
fn batch_bounds_include_empty_malformed_and_repeated_rows() {
    use generic::batch::*;
    let state = fixture::empty_project("limits");
    let mut inputs = vec![templates()["chip_calc"].clone(); 85];
    inputs.push(String::new());
    let report = preview(&state, &inputs).unwrap();
    assert_eq!(report.rows.len(), LIMIT);
    assert_eq!(report.errors, 1);
    inputs.push(String::new());
    assert!(preview(&state, &inputs).is_err());
    assert!(preview(&state, &[format!("missing\n{}", "bad\n".repeat(257))]).is_err());
    let invalid = templates()["chip"].replace("package_v1", "incorrect");
    let report = preview(&state, &[invalid]).unwrap();
    assert_eq!((report.errors, report.rows[0].row), (1, 1));
    assert!(preview(&state, &vec![String::new(); LIMIT + 1]).is_err());
    assert!(preview(&state, &[" ".repeat(MAX_BYTES + 1)]).is_err());
}
