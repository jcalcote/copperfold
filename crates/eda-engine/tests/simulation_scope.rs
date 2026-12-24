use eda_engine::{Command, Coordinate, Engine, channels, checks, simulation::*};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, Point, ProjectState, Unit,
    project::{AssemblyVariant, PartVariation},
    schematic::CompileMask,
};
use std::path::Path;

fn mask(sheet_id: Id, start: Point, end: Point) -> CompileMask {
    CompileMask {
        id: Id::nil(),
        sheet_id,
        start,
        end,
        border: [128, 0, 0],
        fill: [176; 3],
        width_um: 100,
        collapsed: false,
        locked: false,
    }
}
fn bench() -> (ProjectState, Setup, Id, Id) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_hierarchical/power_io.edaproj");
    let mut engine = Engine::new(load_project(&src).unwrap());
    let root = engine
        .snapshot()
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    engine
        .execute(
            engine.revision(),
            Command::PlaceSheetInstance {
                parent,
                child,
                name: "Zone1".into(),
                position: Coordinate {
                    x: "36".into(),
                    y: "205".into(),
                    unit: Unit::Millimeter,
                },
            },
        )
        .unwrap();
    let symbol = engine
        .snapshot()
        .schematic
        .instances(child)
        .nth(1)
        .unwrap()
        .clone();
    for entry in symbol
        .entries
        .iter()
        .filter(|e| matches!(e.name.as_str(), "+5V" | "GND"))
    {
        let at = |dx: i64| Coordinate {
            x: (entry.position.x + dx).to_string(),
            y: entry.position.y.to_string(),
            unit: Unit::Native,
        };
        for command in [
            Command::PlaceWire {
                sheet_id: parent,
                vertices: vec![at(-500_000), at(0)],
            },
            Command::PlaceNetLabel {
                sheet_id: parent,
                name: entry.name.clone(),
                position: at(-500_000),
            },
        ] {
            engine.execute(engine.revision(), command).unwrap();
        }
    }
    let mut s = engine.snapshot().clone();
    let (_, zone, _, _) = channels::physical_occurrences(&s.schematic)
        .find(|(_, _, _, n)| n == "U2_Zone1")
        .unwrap();
    let variant = Id::new_v4();
    s.manifest.variants.insert(
        variant,
        AssemblyVariant {
            name: "Original only".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                zone,
                PartVariation {
                    not_fitted: true,
                    ..Default::default()
                },
            )]
            .into(),
        },
    );
    let asset = spice::discover(
        "pair.lib",
        ".subckt PAIR IN OUT REF\nR1 IN OUT 1k\nR2 OUT REF 1k\n.ends PAIR\n",
    )
    .unwrap()
    .remove(0);
    let setup = Setup {
        parts: ["U2", "U2_Zone1"]
            .map(|name| Binding {
                reference: name.into(),
                positive: String::new(),
                negative: String::new(),
                instance: Default::default(),
                model: Model::Spice(Box::new(spice::Assignment {
                    asset: asset.clone(),
                    pins: ["5", "4", "3"].map(String::from).into(),
                    reviewed: true,
                })),
            })
            .into(),
        sources: vec![Source {
            positive: "+5V".into(),
            negative: "GND".into(),
            dc: 5.,
            ..Default::default()
        }],
        probes: vec!["+5V".into()],
        ..Default::default()
    };
    (s, setup, child, variant)
}

fn deck(s: &ProjectState, a: &Setup) -> anyhow::Result<Deck> {
    let (parts, targets) = scoped_targets(s, &a.scope);
    targets.prepare(&parts, a)
}

#[test]
fn projected_occurrences_retain_their_nets_and_full_setup() {
    let (s, mut a, child, variant) = bench();
    let (parts, targets) = schematic_targets(&s);
    for net in a.active_nets() {
        targets.rebind(&mut a, &net);
    }
    for b in &mut a.parts {
        targets.track(b);
    }
    let full = targets.prepare(&parts, &a).unwrap().text;
    let temp = tempfile::tempdir().unwrap();
    let setup = temp.path().join("a.cfsim");
    a.scope.document = Some(child);
    assert!(deck(&s, &a).is_err());
    for (id, name) in channels::views(&s.schematic, child) {
        a.scope.occurrence = Some(id);
        save(&setup, &a).unwrap();
        let saved = load(&setup).unwrap();
        assert_eq!(a, saved);
        let (p, t) = scoped_targets(&s, &saved.scope);
        let active = t.active_setup(&saved).unwrap();
        assert_eq!(active.parts.len(), 1);
        let (r, n) = if name == "Zone1" {
            ("U2_Zone1", "IO_OUT_Zone1")
        } else {
            ("U2", "IO_OUT")
        };
        assert_eq!(p[r].pins["4"], n);
        assert_ne!(t.prepare(&p, &saved).unwrap().text, full);
        assert_eq!(saved.parts.len(), 2);
    }
    a.scope.occurrence = Some(Id::new_v4());
    assert!(deck(&s, &a).is_err());
    a.scope = Scope {
        variant: Some(variant),
        ..Default::default()
    };
    assert_ne!(deck(&s, &a).unwrap().text, full);
    a.scope.variant = Some(Id::new_v4());
    assert!(deck(&s, &a).is_err());
    a.scope = Default::default();
    assert_eq!(deck(&s, &a).unwrap().text, full);
}

#[test]
fn masking_parent_or_shared_source_preserves_native_and_physical_data() {
    let (s, a, child, _) = bench();
    let full = deck(&s, &a).unwrap().text;
    let parent = s
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let sym = &parent.symbols[1];
    let start = sym.position;
    let extent = sym.dimensions();
    let m = mask(
        parent.id,
        start,
        Point::new(start.x + extent.x, start.y + extent.y),
    );
    let mut engine = Engine::new(s.clone());
    let change = engine
        .execute(
            engine.revision(),
            Command::SetCompileMasks { masks: vec![m] },
        )
        .unwrap();
    let id = change.changed_object_ids[0];
    let one = engine.snapshot();
    assert_eq!(one.pcb, s.pcb);
    assert_eq!(one.schematic.components, s.schematic.components);
    assert_eq!(checks::erc(one), checks::erc(&s));
    assert!(
        checks::validate_circuit(one)
            .iter()
            .any(|f| f.rule_id == "ERC_COMPILE_MASK")
    );
    assert_ne!(deck(one, &a).unwrap().text, full);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("power_io.edaproj");
    save_all(&path, one).unwrap();
    let copy = load_project(&path).unwrap();
    assert_eq!(
        copy.schematic.sheets[0].masks,
        one.schematic.sheets[0].masks
    );
    engine
        .execute(
            engine.revision(),
            Command::SetCompileMasks {
                masks: vec![CompileMask {
                    id,
                    collapsed: true,
                    ..m
                }],
            },
        )
        .unwrap();
    assert_eq!(deck(engine.snapshot(), &a).unwrap().text, full);
    let child_mask = mask(child, Point::new(-1, -1), Point::new(200000000, 200000000));
    engine
        .execute(
            engine.revision(),
            Command::SetCompileMasks {
                masks: vec![child_mask],
            },
        )
        .unwrap();
    assert!(
        deck(engine.snapshot(), &a)
            .unwrap_err()
            .to_string()
            .contains("Empty circuit")
    );
}
#[test]
#[ignore = "requires ngspice"]
fn two_series_pairs_draw_five_milliamps_and_each_draws_half() {
    let (s, mut a, child, variant) = bench();
    let mut check = |scope, expected: f64| {
        a.scope = scope;
        let plot = deck(&s, &a).unwrap().run().unwrap();
        let current = plot
            .traces
            .iter()
            .find(|t| t.label == "I(V1) [A]")
            .unwrap()
            .values[0];
        assert!((current - expected).abs() < 1e-10);
    };
    check(Scope::default(), -0.005);
    for (id, _) in channels::views(&s.schematic, child) {
        check(
            Scope {
                document: Some(child),
                occurrence: Some(id),
                variant: None,
            },
            -0.0025,
        );
    }
    check(
        Scope {
            variant: Some(variant),
            ..Default::default()
        },
        -0.0025,
    );
}

#[test]
fn ideal_inductor_cannot_short_the_dc_supply() {
    let a = Setup {
        parts: vec![Binding {
            reference: "L1".into(),
            model: Model::Inductor,
            positive: "1".into(),
            negative: "2".into(),
            instance: Default::default(),
        }],
        sources: vec![Source {
            positive: "VIN".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let p = Part {
        pins: [("1".into(), "VIN".into()), ("2".into(), "GND".into())].into(),
        value: "1mH".into(),
    };
    assert!(
        prepare(&[("L1".into(), p)].into(), &a)
            .unwrap_err()
            .to_string()
            .contains("inductor")
    );
}

#[test]
fn no_stimulus_warns_before_dispatch_but_missing_reference_and_lost_sensors_block() {
    let (s, mut a, _, _) = bench();
    let (p, t) = schematic_targets(&s);
    a.sources[0].enabled = false;
    assert!(t.verify(&p, &a).unwrap().is_none());
    assert!(
        t.prepare(&p, &a)
            .unwrap_err()
            .to_string()
            .contains("No stimulus")
    );
    a.ground = "missing".into();
    assert!(t.verify(&p, &a).is_err());
    a.ground = "GND".into();
    a.currents.push(PinProbe {
        reference: "U2".into(),
        pin: "lost".into(),
    });
    assert!(t.verify(&p, &a).is_err());
}

#[test]
fn passive_verification_checks_duplicate_probes_and_expanded_inductor_loops() {
    let (s, mut a, _, _) = bench();
    let (p, t) = schematic_targets(&s);
    a.sources[0].enabled = false;
    a.probes.clear();
    assert!(t.verify(&p, &a).unwrap().is_none());
    assert!(prepare(&p, &a).is_err());
    a.probes = vec!["+5V".into(); 2];
    assert!(
        t.verify(&p, &a)
            .unwrap_err()
            .to_string()
            .contains("Duplicate")
    );
    a.probes.pop();
    let asset = spice::discover(
        "pair.lib",
        ".subckt PAIR IN OUT REF\nL1 IN OUT 1m\nL2 IN OUT 1m\nR3 OUT REF 1k\n.ends PAIR\n",
    )
    .unwrap()
    .remove(0);
    let Model::Spice(model) = &mut a.parts[0].model else {
        unreachable!()
    };
    model.asset = asset;
    assert!(
        t.verify(&p, &a)
            .unwrap_err()
            .to_string()
            .contains("inductor")
    );
}

#[test]
fn split_endpoints_cannot_silently_follow_surviving_name() {
    let mut s = eda_engine::fixture::power_io();
    let w = s.schematic.wires.remove(0);
    let [x, y] = [w.vertices[0], w.vertices[1]];
    let a = Point::new(x.x + (y.x - x.x) * 2 / 3, x.y);
    let b = Point::new(x.x + (y.x - x.x) * 3 / 4, x.y);
    for (start, end) in [(x, a), (a, b), (b, y)] {
        s.schematic.wires.push(eda_model::Wire {
            id: Id::new_v4(),
            vertices: vec![start, end],
            ..w.clone()
        });
    }
    let (_, whole) = schematic_targets(&s);
    let left = s.schematic.wires[s.schematic.wires.len() - 3].id;
    let right = s.schematic.wires.last().unwrap().id;
    let mut setup = Setup {
        ground: "VIN12".into(),
        ..Default::default()
    };
    assert_eq!(whole.circuit.nodes["VIN12"].len(), 2);
    whole.rebind(&mut setup, "VIN12");
    let m = mask(
        w.sheet_id,
        Point::new(a.x, x.y - 1000),
        Point::new(b.x, x.y + 1000),
    );
    s.schematic.sheets[0].masks.push(m);
    let (p, t) = schematic_targets(&s);
    assert_ne!(p["J1"].pins["1"], p["F1"].pins["1"]);
    assert_eq!(t.circuit.nodes["VIN12"].len(), 1);
    assert_eq!(
        t.anchored_net("VIN12", left, x),
        Some(p["J1"].pins["1"].as_str())
    );
    assert_eq!(
        t.anchored_net("VIN12", right, y),
        Some(p["F1"].pins["1"].as_str())
    );
    assert!(t.endpoint_issue(&setup, "VIN12"));
    assert!(t.endpoint_issue(&Setup::default(), "VIN12"));
    t.rebind(&mut setup, "VIN12");
    assert!(!t.endpoint_issue(&setup, "VIN12"));
    s.schematic.sheets[0].masks[0].end.x -= 1;
    let (p, t) = schematic_targets(&s);
    assert_eq!(p["J1"].pins["1"], p["F1"].pins["1"]);
    assert!(!t.endpoint_issue(&Setup::default(), "VIN12"));
}

#[test]
fn locked_masks_are_filtered_copied_and_edited_by_identity() {
    use eda_engine::schematic_selection::{Block, Transform};
    let s = eda_engine::fixture::power_io();
    let page = s.schematic.sheets[0].id;
    let mut e = Engine::new(s.clone());
    let mut m = mask(page, Point::new(0, 0), Point::new(100, 300));
    m.locked = true;
    let apply =
        |e: &mut Engine, m| e.execute(e.revision(), Command::SetCompileMasks { masks: vec![m] });
    m.id = apply(&mut e, m).unwrap().changed_object_ids[0];
    let t = Transform {
        anchor: m.start,
        destination: Point::new(1_000, 500),
        rotation: 90,
    };
    let drag = Command::RepositionSchematicSelection {
        object_ids: vec![m.id],
        transform: t,
        keep_connections: true,
    };
    let remove = Command::DeleteSchematicSelection {
        object_ids: vec![m.id],
    };
    assert!(e.execute(e.revision(), drag.clone()).is_err());
    assert!(e.execute(e.revision(), remove.clone()).is_err());
    m.locked = false;
    apply(&mut e, m).unwrap();
    for end in [m.start, Point::new(i64::MAX, 4)] {
        assert!(apply(&mut e, CompileMask { end, ..m }).is_err());
    }
    e.execute(e.revision(), drag).unwrap();
    let moved = e.snapshot().schematic.sheets[0].masks[0];
    assert_eq!(moved.id, m.id);
    assert_eq!(moved.start, Point::new(700, 500));
    assert_eq!(moved.end, Point::new(1000, 600));
    let block = Block::capture(e.snapshot(), &[m.id]).unwrap();
    e.execute(
        e.revision(),
        Command::PasteSchematicSelection {
            block: Box::new(block),
            sheet_id: page,
            transform: t,
            reset_designators: false,
        },
    )
    .unwrap();
    let ids = eda_engine::filter::matching(e.snapshot(), s.schematic.id, "IsCompileMask").unwrap();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&m.id));
    let copy = ids.into_iter().find(|id| *id != m.id).unwrap();
    e.execute(e.revision(), remove).unwrap();
    let remaining = &e.snapshot().schematic.sheets[0].masks;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, copy);
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
    assert_eq!(e.snapshot().schematic.components, s.schematic.components);
}

#[test]
fn mask_validation_preserves_automatic_hierarchy() {
    let (mut state, ..) = bench();
    let root = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap()
        .id;
    state.manifest.set_automatic(Some(root));
    let flags = |s: &ProjectState| {
        let notes = checks::validate_circuit(s);
        let has = |key: &str| notes.iter().any(|f| f.rule_id == key);
        (has("ERC_COMPILE_MASK"), has("ERC_MASK_SCOPE"))
    };
    let full = checks::erc(&state);
    assert_eq!(flags(&state), (false, false));
    let mut directive = mask(
        root,
        Point::new(-1, -1),
        Point::new(600_000_000, 600_000_000),
    );
    directive.id = Id::new_v4();
    let sheet = state
        .schematic
        .sheets
        .iter()
        .position(|p| p.id == root)
        .unwrap();
    state.schematic.sheets[sheet].masks.push(directive);
    assert_eq!(flags(&state), (true, true));
    assert_eq!(checks::erc(&state), full);
    state.schematic.sheets[sheet].masks[0].collapsed = true;
    assert_eq!(flags(&state), (true, false));
    state.schematic.sheets[sheet].masks.clear();
    assert_eq!(flags(&state), (false, false));
}
