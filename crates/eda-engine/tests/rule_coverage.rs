use eda_engine::{
    Command, Engine, checks, fixture,
    reporting::{self, ReportMode},
};
use eda_model::{
    ElectricalType::{self, *},
    Id, Point, ProjectState, Severity, Wire,
    schematic::{SheetTerminal, SymbolUnit},
};

// Build real schematic contacts on a common wire, independent of the classifier.
fn contacts(kinds: &[ElectricalType]) -> ProjectState {
    let mut s = fixture::power_io();
    let c = s.schematic.components[0].clone();
    let def = s
        .symbols
        .symbols
        .iter()
        .find(|d| d.id == c.symbol_id)
        .unwrap()
        .clone();
    s.schematic.components.clear();
    s.schematic.wires.clear();
    s.schematic.junctions.clear();
    s.schematic.labels.clear();
    s.schematic.bindings.clear();
    s.symbols.symbols.clear();
    for (i, &kind) in kinds.iter().enumerate() {
        let mut part = c.clone();
        part.designator = format!("P{}", i + 1);
        part.position = Point::new(1_000_000 + i as i64 * 500_000, 1_000_000);
        part.id = Id::new_v4();
        let mut d = def.clone();
        d.id = Id::new_v4();
        d.pins.truncate(1);
        let p = &mut d.pins[0];
        p.id = Id::new_v4();
        p.position = Point::default();
        p.required = false;
        p.electrical_type = kind;
        part.symbol_id = d.id;
        s.symbols.symbols.push(d);
        s.schematic.components.push(part);
    }
    if kinds.len() > 1 {
        s.schematic.wires.push(Wire {
            id: Id::new_v4(),
            sheet_id: c.sheet_id,
            vertices: s.schematic.components.iter().map(|c| c.position).collect(),
        });
    }
    s
}
fn mode(s: &mut ProjectState, rule: &str, mode: ReportMode) {
    let mut engine = Engine::new(s.clone());
    engine
        .execute(
            engine.revision(),
            Command::SetErcMode {
                rule_id: rule.into(),
                mode,
            },
        )
        .unwrap();
    *s = engine.snapshot().clone();
}

#[test]
fn every_pair_is_checked_in_both_orders() {
    // Columns and rows use the same order. X strong conflict, N forbidden NC,
    // U no explicit source (opt in), . no pair diagnosis.
    let kinds = [
        Bidirectional,
        Input,
        Output,
        Passive,
        PowerInput,
        PowerOutput,
        NoConnect,
        OpenCollector,
        OpenEmitter,
        TriState,
        Free,
        Unspecified,
    ];
    let grid = [
        "......N.....",
        ".U.UU.N...UU",
        "..X..XN.....",
        ".U.UU.N...UU",
        ".U.UU.N...UU",
        "..X..XN.....",
        "NNNNNNNNNNNN",
        "......N.....",
        "......N.....",
        "......N.....",
        ".U.UU.N...UU",
        ".U.UU.N...UU",
    ];
    for (i, &a) in kinds.iter().enumerate() {
        for (j, &b) in kinds.iter().enumerate() {
            let mut s = contacts(&[a, b]);
            mode(&mut s, "ERC_UNDRIVEN_NET", ReportMode::Warning);
            let f = checks::erc(&s);
            let expected = match grid[i].as_bytes()[j] {
                b'X' => vec!["ERC_OUTPUT_CONFLICT"],
                b'N' => vec!["ERC_NO_CONNECT_WIRED"; if a == b { 2 } else { 1 }],
                b'U' => vec!["ERC_UNDRIVEN_NET"],
                b'.' => vec![],
                _ => unreachable!(),
            };
            assert_eq!(
                f.iter().map(|v| v.rule_id.as_str()).collect::<Vec<_>>(),
                expected,
                "{a:?} / {b:?}"
            );
            assert!(f.iter().all(|v| v.position.is_some()
                && !v.object_ids.is_empty()
                && v.document_id == s.schematic.id));
        }
    }
    let mut s = contacts(&[Output, Input, PowerOutput]);
    assert_eq!(checks::erc(&s)[0].object_ids.len(), 2);
    s.symbols.symbols[2].pins[0].electrical_type = Passive;
    assert!(checks::erc(&s).is_empty());
}

#[test]
fn pin_wire_and_mode_recovery() {
    let mut s = contacts(&[Input]);
    assert_eq!(checks::erc(&s)[0].rule_id, "ERC_FLOATING_INPUT");
    s.symbols.symbols[0].pins[0].required = true;
    assert_eq!(checks::erc(&s)[0].rule_id, "ERC_REQUIRED_PIN_UNCONNECTED");
    let c = &s.schematic.components[0];
    s.schematic.wires.push(Wire {
        id: Id::new_v4(),
        sheet_id: c.sheet_id,
        vertices: vec![c.position, Point::new(1_500_000, 1_000_000)],
    });
    assert_eq!(checks::erc(&s)[0].rule_id, "ERC_SINGLE_PIN_NET");
    s.schematic.wires[0].vertices[0].x += 1;
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_FLOATING_WIRE" && f.object_ids == [s.schematic.wires[0].id])
    );
    let mut s = contacts(&[Input, Passive]);
    assert!(checks::erc(&s).is_empty());
    for (m, severity) in [
        (ReportMode::Warning, Severity::Warning),
        (ReportMode::Fatal, Severity::Fatal),
        (ReportMode::Error, Severity::Error),
    ] {
        mode(&mut s, "ERC_UNDRIVEN_NET", m);
        assert_eq!(checks::erc(&s)[0].severity, severity);
    }
    mode(&mut s, "ERC_UNDRIVEN_NET", ReportMode::NoReport);
    assert!(checks::erc(&s).is_empty());
    for &(rule, _) in reporting::ERC_RULES {
        let original = reporting::mode(&s.manifest, rule);
        for m in [
            ReportMode::NoReport,
            ReportMode::Warning,
            ReportMode::Error,
            ReportMode::Fatal,
            original,
        ] {
            mode(&mut s, rule, m);
            assert_eq!(reporting::mode(&s.manifest, rule), m);
        }
    }
    assert!(!s.manifest.extensions.contains_key("extension.erc"));
}

#[test]
fn annotation_mapping_package_and_interface_defects_are_located() {
    let mut s = contacts(&[Input, Output]);
    let check = |s: &ProjectState, id: &str| {
        let f = checks::erc(s);
        assert!(
            f.iter()
                .any(|v| v.rule_id == id && v.position.is_some() && !v.object_ids.is_empty()),
            "{id} {f:?}"
        );
    };
    let comp = &mut s.schematic.components[1];
    comp.designator = "p1".into();
    check(&s, "ERC_DUPLICATE_DESIGNATOR");
    s.schematic.components[1].designator = "P?".into();
    check(&s, "ERC_UNANNOTATED");
    s.schematic.components[1].designator = "P2".into();
    let number = std::mem::replace(&mut s.symbols.symbols[0].pins[0].number, "999".into());
    check(&s, "ERC_UNMAPPED_PIN");
    s.symbols.symbols[0].pins[0].number = number;
    let family = Id::new_v4();
    s.symbols.symbols[1].pins[0].number = "2".into();
    for (i, d) in s.symbols.symbols.iter_mut().enumerate() {
        d.unit = Some(SymbolUnit {
            family,
            locked_by_default: false,
            number: i as u16 + 1,
            style: 1,
        });
    }
    s.schematic.components[0].package_id = Some(Id::new_v4());
    mode(&mut s, "ERC_UNUSED_SUBPART", ReportMode::Error);
    check(&s, "ERC_UNUSED_SUBPART");
    s.schematic.components[0].package_id = None;
    for name in ["A", "a"] {
        s.schematic.sheets[0].ports.push(SheetTerminal {
            id: Id::new_v4(),
            name: name.into(),
            position: Point::default(),
            io: Default::default(),
        });
    }
    check(&s, "ERC_DUPLICATE_TERMINAL");
    s.schematic.sheets[0].ports.clear();
    assert!(checks::erc(&s).is_empty());
}

#[derive(Clone, Copy, Debug)]
enum Primitive {
    Track,
    Via,
    Pad,
    LandRegion,
    Artwork,
    Hole,
}
fn put(s: &mut ProjectState, kind: Primitive, x: i64) -> Id {
    use eda_model::{
        pcb::{BoardGraphic, GraphicMaterial, MountingHole},
        schematic::{CopperRegion, SymbolStroke},
    };
    let at = Point::new(x, 4_000_000);
    let id = Id::new_v4();
    let net_id = Id::new_v4();
    s.pcb.nets.push(eda_model::Net {
        member_pad_ids: vec![],
        id: net_id,
        name: net_id.to_string(),
    });
    let triangle = |p: Point| {
        [
            Point::new(p.x - 200_000, p.y - 200_000),
            Point::new(p.x + 200_000, p.y - 200_000),
            Point::new(p.x, p.y + 200_000),
        ]
    };
    match kind {
        Primitive::Track => s.pcb.tracks.push(eda_model::Track {
            id,
            net_id,
            layer: eda_model::Layer::TopCopper,
            width: 100_000,
            vertices: vec![at, Point::new(x + 100_000, at.y)],
        }),
        Primitive::Via => s.pcb.vias.push(eda_model::Via {
            layer_mask: 3,
            id,
            net_id,
            position: at,
            diameter: 240_000,
            drill: 100_000,
            testpoints: [false; 4],
            tented: [true; 2],
        }),
        Primitive::Hole => s.pcb.board.mounting_holes.push(MountingHole {
            id,
            position: at,
            diameter: 100_000,
            mask_open: [false; 2],
        }),
        Primitive::Artwork => s.pcb.board.graphics.push(BoardGraphic {
            id,
            material: GraphicMaterial::Copper,
            bottom: false,
            triangles: vec![triangle(at)],
        }),
        Primitive::Pad | Primitive::LandRegion => {
            let mut fp = s.footprints.footprints[0].clone();
            fp.id = Id::new_v4();
            fp.pads.truncate(1);
            let pad = &mut fp.pads[0];
            pad.id = Id::new_v4();
            pad.position = Point::default();
            pad.width = 400_000;
            pad.height = 400_000;
            pad.shape = eda_model::PadShape::Rectangle;
            pad.drill = 0;
            pad.layer_mask = 1;
            let component = Id::new_v4();
            if matches!(kind, Primitive::LandRegion) {
                fp.details.copper.push(CopperRegion {
                    pad: None,
                    outline: SymbolStroke {
                        id: Id::new_v4(),
                        vertices: triangle(Point::default()).to_vec(),
                        filled: true,
                        width: 0,
                    },
                });
            } else {
                s.pcb.pads.push(eda_model::pcb::PcbPad {
                    id,
                    component_id: component,
                    footprint_pad_id: pad.id,
                    number: pad.number.clone(),
                    net_id: None,
                    mask_expansion: None,
                    paste_expansion: None,
                    testpoints: [false; 4],
                    assembly_accessible: false,
                });
            }
            s.pcb.components.push(eda_model::BoardComponent {
                id: if matches!(kind, Primitive::LandRegion) {
                    id
                } else {
                    component
                },
                footprint_id: fp.id,
                source_component_id: component,
                position: at,
                rotation: 0,
                bottom: false,
                designator: "X".into(),
                legend: None,
                pending_gate_swap: None,
            });
            s.footprints.footprints.push(fp);
        }
    }
    id
}

#[test]
fn all_copper_and_mechanical_pairs_detect_overlap_and_repair() {
    use Primitive::*;
    let kinds = [Track, Via, Pad, LandRegion, Artwork, Hole];
    let base = fixture::empty_project("Pairs");
    for (i, &a) in kinds.iter().enumerate() {
        for &b in &kinds[i..] {
            let rule = match (a, b) {
                (Hole, Hole) => "DRC_HOLE_CLEARANCE",
                (_, Hole) => "DRC_DRILL_COPPER",
                _ => "DRC_CLEARANCE",
            };
            for overlap in [true, false] {
                let mut s = base.clone();
                let x = put(&mut s, a, 4_000_000);
                let y = put(&mut s, b, if overlap { 4_000_000 } else { 6_000_000 });
                let findings = checks::drc(&s);
                let pair =
                    |f: &eda_model::Finding| f.object_ids.contains(&x) && f.object_ids.contains(&y);
                assert_eq!(
                    findings
                        .iter()
                        .any(|f| pair(f) && f.position.is_some() && f.rule_id == rule),
                    overlap,
                    "{a:?} {b:?} {findings:?}"
                );
                if !overlap {
                    assert!(!findings.iter().any(pair));
                }
            }
        }
    }
}
#[test]
fn slot_end_controls_annular_ring() {
    let mut s = fixture::empty_project("Slot");
    let pad = put(&mut s, Primitive::Pad, 4_000_000);
    let fp = s.footprints.footprints.last_mut().unwrap();
    fp.pads[0].drill = 100_000;
    fp.pads[0].layer_mask = 3;
    fp.details.slots.push(eda_model::schematic::PlatedSlot {
        pad: fp.pads[0].id,
        width: 360_000,
        height: 100_000,
    });
    s.pcb.applied_constraints.push(eda_model::Constraint {
        id: Id::new_v4(),
        rule_id: "DRC_ANNULAR_RING".into(),
        scope_id: s.manifest.id,
        scope_kind: "project".into(),
        value: "0.1".into(),
        unit: "mm".into(),
    });
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_ANNULAR_RING"
                && f.object_ids == [pad]
                && f.measured == Some(20_000))
    );
    s.footprints.footprints.last_mut().unwrap().details.slots[0].width = 200_000;
    assert!(
        !checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_ANNULAR_RING")
    );
}
