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
            width_um: None,
            color: Default::default(),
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
    let warning = |s: &ProjectState, key: &str, owner: Id, at: Point| {
        let findings = checks::erc(s);
        let f = findings
            .iter()
            .find(|f| f.rule_id == key && f.object_ids.contains(&owner))
            .unwrap();
        assert_eq!(f.position, Some(at));
        assert_eq!(f.severity, Severity::Warning);
        assert!(f.object_ids.contains(&owner));
    };
    let id = s.schematic.components[0].id;
    let at = s.schematic.components[0].position;
    for kind in [Input, PowerInput] {
        s.symbols.symbols[0].pins[0].electrical_type = kind;
        warning(&s, "ERC_FLOATING_INPUT", id, at);
    }
    let number = s.symbols.symbols[0].pins[0].number.clone();
    s.schematic.components[0]
        .part_options
        .no_connect
        .push(number);
    assert!(checks::erc(&s).is_empty());
    s.schematic.components[0].part_options.no_connect.clear();
    s.schematic.labels.push(eda_model::NetLabel {
        style: Default::default(),
        color: None,
        id: Id::new_v4(),
        power: None,
        global: false,
        sheet_id: s.schematic.sheets[0].id,
        position: at,
        name: "ONE".into(),
    });
    warning(&s, "ERC_SINGLE_PIN_NET", id, at);
    s.symbols.symbols[0].pins[0].hidden = true;
    assert!(!checks::erc(&s).iter().any(|f| matches!(
        f.rule_id.as_str(),
        "ERC_SINGLE_PIN_NET" | "ERC_FLOATING_INPUT"
    )));
    s.symbols.symbols[0].pins[0].hidden = false;
    s.schematic.labels.clear();
    s.symbols.symbols[0].pins[0].required = true;
    assert_eq!(checks::erc(&s)[0].rule_id, "ERC_REQUIRED_PIN_UNCONNECTED");
    let c = &s.schematic.components[0];
    s.schematic.wires.push(Wire {
        width_um: None,
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id: c.sheet_id,
        vertices: vec![c.position, Point::new(1_500_000, 1_000_000)],
    });
    warning(&s, "ERC_SINGLE_PIN_NET", id, at);
    s.schematic.wires[0].vertices[0].x += 1;
    let mut second = s.schematic.wires[0].clone();
    second.id = Id::new_v4();
    second.vertices[0] = second.vertices[1];
    second.vertices[1].y += 100_000;
    s.schematic.wires.push(second);
    for w in &s.schematic.wires {
        warning(&s, "ERC_FLOATING_WIRE", w.id, w.vertices[0]);
    }
    s.schematic.sheets[0].ports.push(SheetTerminal {
        off_sheet: false,
        hidden_reference: false,
        length: None,
        facing: Default::default(),
        id: Id::new_v4(),
        name: "CLK".into(),
        position: s.schematic.wires[0].vertices[1],
        io: Default::default(),
    });
    assert!(
        !checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_FLOATING_WIRE")
    );
    s.schematic.wires[0].vertices[0] = at;
    assert!(
        !checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_SINGLE_PIN_NET")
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
    s.symbols.symbols[1].pins[0].electrical_type = Output;
    assert!(checks::erc(&s).is_empty());
    s.symbols.symbols[1].pins[0].electrical_type = Passive;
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
    assert!(checks::erc(&s).is_empty());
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
    for name in ["P?", " "] {
        s.schematic.components[1].designator = name.into();
        check(&s, "ERC_UNANNOTATED");
        assert!(
            checks::erc(&s)
                .iter()
                .any(|f| f.rule_id == "ERC_UNANNOTATED" && f.severity == Severity::Error)
        );
    }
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
    s.schematic.components[1].package_id = s.schematic.components[0].package_id;
    s.schematic.components[1].designator = s.schematic.components[0].designator.clone();
    assert!(checks::erc(&s).is_empty());
    s.schematic.components[0].package_id = None;
    s.schematic.components[1].package_id = None;
    s.schematic.components[1].designator = "P2".into();
    for name in ["A", "a"] {
        s.schematic.sheets[0].ports.push(SheetTerminal {
            off_sheet: false,
            hidden_reference: false,
            length: None,
            facing: Default::default(),
            id: Id::new_v4(),
            name: name.into(),
            position: Point::default(),
            io: Default::default(),
        });
    }
    check(&s, "ERC_DUPLICATE_TERMINAL");
    let entries = s.schematic.sheets[0].ports.clone();
    s.schematic.sheets[0].ports.clear();
    assert!(checks::erc(&s).is_empty());
    let mut child = s.schematic.sheets[0].clone();
    child.id = Id::new_v4();
    child.name = "Child".into();
    let symbol = eda_model::schematic::SheetSymbol {
        id: Id::new_v4(),
        annotations: Default::default(),
        channel: None,
        child: child.id,
        position: Point::default(),
        size: None,
        entries,
    };
    s.schematic.sheets.push(child);
    s.schematic.sheets[0].symbols.push(symbol);
    check(&s, "ERC_DUPLICATE_TERMINAL");
    let duplicate = |s: &ProjectState| {
        checks::erc(s)
            .into_iter()
            .find(|f| f.rule_id == "ERC_DUPLICATE_TERMINAL")
    };
    assert_eq!(duplicate(&s).unwrap().severity, Severity::Error);
    let mut other = s.schematic.sheets[0].symbols[0].clone();
    other.id = Id::new_v4();
    other.entries.remove(0);
    s.schematic.sheets[0].symbols[0].entries.pop();
    s.schematic.sheets[0].symbols.push(other);
    let template = s.schematic.sheets[0].symbols[0].entries[0].clone();
    for sheet in &mut s.schematic.sheets {
        let mut port = template.clone();
        port.id = Id::new_v4();
        sheet.ports.push(port);
    }
    assert!(duplicate(&s).is_none());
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
        color: Default::default(),
        preserve_loops: false,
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
            width_nm: None,
            locked: false,
            id,
            net_id,
            layer: eda_model::Layer::TopCopper,
            width: 100_000,
            vertices: vec![at, Point::new(x + 100_000, at.y)],
        }),
        Primitive::Via => s.pcb.vias.push(eda_model::Via {
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
            micro: None,
            locked: false,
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
            locked: false,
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
                        ink: Default::default(),
                        id: Id::new_v4(),
                        vertices: triangle(Point::default()).to_vec(),
                        filled: true,
                        width: 0,
                    },
                });
            } else {
                s.pcb.pads.push(eda_model::pcb::PcbPad {
                    source_nc: false,
                    source_tenting: None,
                    faces: None,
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
                placement: None,
                standalone: None,
                hardware: None,
                kicad_id: None,
                fab_references: None,
                connections: Default::default(),
                condensed: false,
                id: if matches!(kind, Primitive::LandRegion) {
                    id
                } else {
                    component
                },
                footprint_id: fp.id,
                source_component_id: component,
                position: at,
                rotation: 0.into(),
                bottom: false,
                designator: "X".into(),
                legend: None,
                swap_enabled: None,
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
            let mut s = base.clone();
            let x = put(&mut s, a, 4_000_000);
            let y = put(&mut s, b, 4_000_000);
            for overlap in [true, false] {
                if !overlap {
                    let board = &mut s.pcb.board;
                    match b {
                        Track => {
                            for p in &mut s.pcb.tracks.last_mut().unwrap().vertices {
                                p.x += 2_000_000;
                            }
                        }
                        Via => s.pcb.vias.last_mut().unwrap().position.x += 2_000_000,
                        Hole => board.mounting_holes.last_mut().unwrap().position.x += 2_000_000,
                        Pad | LandRegion => {
                            s.pcb.components.last_mut().unwrap().position.x += 2_000_000
                        }
                        Artwork => {
                            for p in board
                                .graphics
                                .last_mut()
                                .unwrap()
                                .triangles
                                .iter_mut()
                                .flatten()
                            {
                                p.x += 2_000_000;
                            }
                        }
                    }
                }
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

#[test]
fn power_flags_drive_only_the_attached_net_without_joining_crossings() {
    use eda_model::schematic::{PowerPort, PowerStyle};
    let mut s = contacts(&[PowerInput, Passive, Passive, Input]);
    mode(&mut s, "ERC_UNDRIVEN_NET", ReportMode::Warning);
    let first = &mut s.schematic.wires[0];
    first.vertices.truncate(2);
    let sheet_id = first.sheet_id;
    let vertical = [
        Point::new(1_250_000, 500_000),
        Point::new(1_250_000, 1_500_000),
    ];
    for (p, pos) in s.schematic.components[2..].iter_mut().zip(vertical) {
        p.position = pos;
    }
    s.schematic.wires.push(Wire {
        width_um: None,
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id,
        vertices: vertical.to_vec(),
    });
    let sources = |s: &ProjectState| {
        checks::erc(s)
            .into_iter()
            .filter(|i| i.rule_id == "ERC_UNDRIVEN_NET")
            .collect::<Vec<_>>()
    };
    assert_eq!(sources(&s).len(), 2);
    let original = eda_engine::connectivity::compile(&s);
    let flag = |position| eda_model::NetLabel {
        style: Default::default(),
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id,
        position,
        name: "PWR_FLAG".into(),
        global: false,
        power: Some(PowerPort {
            custom: None,
            mirrored: false,
            hide_name: false,
            caption_rotation: None,
            caption_offset: None,
            style: PowerStyle::Flag,
            rotation: 0,
        }),
    };
    s.schematic
        .labels
        .push(flag(Point::new(1_250_000, 1_000_000)));
    assert_eq!(sources(&s).len(), 2);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_FLOATING_NET_LABEL")
    );
    s.schematic.labels[0].position = Point::new(1_100_000, 1_000_000);
    let remaining = sources(&s);
    assert_eq!(remaining.len(), 1);
    assert!(
        remaining[0]
            .object_ids
            .contains(&s.schematic.components[2].id)
    );
    s.schematic
        .labels
        .push(flag(Point::new(1_050_000, 1_000_000)));
    assert_eq!(sources(&s).len(), 1);
    s.schematic.labels.remove(0);
    assert_eq!(sources(&s).len(), 1);
    s.schematic.labels.push(flag(vertical[0]));
    assert!(sources(&s).is_empty());
    assert_eq!(original, eda_engine::connectivity::compile(&s));
}

#[test]
fn a_remote_power_flag_drives_only_exactly_matching_supply_pins() {
    use eda_model::schematic::{PowerPort, PowerStyle};
    let mut s = contacts(&[PowerInput, PowerInput, PowerInput, PowerInput]);
    mode(&mut s, "ERC_UNDRIVEN_NET", ReportMode::Warning);
    s.schematic.wires.clear();
    let mut child = s.schematic.sheets[0].clone();
    child.id = Id::new_v4();
    child.name = "Child".into();
    s.schematic.sheets.push(child.clone());
    for (index, c) in s.schematic.components.iter_mut().enumerate() {
        if index >= 2 {
            c.sheet_id = child.id;
        }
        s.schematic.labels.push(eda_model::NetLabel {
            style: Default::default(),
            color: Default::default(),
            id: Id::new_v4(),
            sheet_id: c.sheet_id,
            position: c.position,
            power: Some(PowerPort {
                custom: None,
                mirrored: false,
                hide_name: false,
                caption_rotation: None,
                caption_offset: None,
                style: PowerStyle::Positive,
                rotation: 0,
            }),
            global: true,
            name: if index % 2 == 0 {
                "SENSE_5V"
            } else {
                "sense_5v"
            }
            .into(),
        });
    }
    let nets = eda_engine::connectivity::compile(&s);
    assert_eq!(nets.len(), 2);
    assert!(nets.iter().all(|n| n.pins.len() == 2 && n.names.len() == 1));
    let mut flag = s.schematic.labels[2].clone();
    flag.id = Id::new_v4();
    flag.global = false;
    flag.name = "PWR_FLAG".into();
    flag.power.as_mut().unwrap().style = PowerStyle::Flag;
    s.schematic.labels.push(flag);
    let warnings: Vec<_> = checks::erc(&s)
        .into_iter()
        .filter(|f| f.rule_id == "ERC_UNDRIVEN_NET")
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].object_ids.len(), 2);
    for i in [1, 3] {
        assert!(
            warnings[0]
                .object_ids
                .contains(&s.schematic.components[i].id)
        );
    }
}

#[test]
fn connection_matrix_scopes_modes_and_reopens() {
    let mut s = contacts(&[Input, Passive, Output, PowerOutput]);
    let key = reporting::pair_key(Input, Passive);
    assert_eq!(key, reporting::pair_key(Passive, Input));
    mode(&mut s, &key, ReportMode::Fatal);
    let drivers = reporting::pair_key(Output, PowerOutput);
    mode(&mut s, &drivers, ReportMode::NoReport);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matrix.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    let f = checks::erc(&s);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].rule_id, "ERC_PIN_CONFLICT");
    assert_eq!(f[0].severity, Severity::Fatal);
    s.symbols.symbols[1].pins[0].electrical_type = Bidirectional;
    assert!(checks::erc(&s).is_empty());
    mode(&mut s, &drivers, ReportMode::Inherit);
    mode(&mut s, &key, ReportMode::Inherit);
    assert_eq!(checks::erc(&s)[0].rule_id, "ERC_OUTPUT_CONFLICT");
    assert!(!s.manifest.extensions.contains_key("extension.erc"));
}

#[test]
fn source_checks_distinguish_instances_and_geometry() {
    let mut s = contacts(&[Passive, Passive]);
    let has = |s: &ProjectState, key: &str| checks::erc(s).iter().any(|f| f.rule_id == key);
    let mut page = s.schematic.sheets[0].clone();
    page.id = Id::new_v4();
    s.schematic.sheets.push(page);
    assert!(has(&s, "ERC_SHEET_NAME"));
    assert!(!has(&s, "ERC_MULTIPLE_ROOTS"));
    s.schematic.sheets[1].name = "Child".into();
    let mut third = s.schematic.sheets[0].clone();
    third.id = Id::new_v4();
    third.name = "Extra".into();
    s.schematic.sheets.push(third);
    let child = s.schematic.sheets[1].id;
    s.schematic.sheets[0]
        .symbols
        .push(eda_model::schematic::SheetSymbol {
            id: Id::new_v4(),
            annotations: Default::default(),
            channel: None,
            child,
            position: Point::default(),
            size: None,
            entries: vec![],
        });
    assert!(has(&s, "ERC_MULTIPLE_ROOTS"));
    s.schematic.sheets.pop();
    assert!(!has(&s, "ERC_MULTIPLE_ROOTS"));
    let width = s.schematic.sheets[0].width;
    s.schematic.components[0].position.x = width;
    assert!(!has(&s, "ERC_OUTSIDE_SHEET"));
    s.schematic.components[0].position.x += 1;
    assert!(has(&s, "ERC_OUTSIDE_SHEET"));
    s.schematic.components[0].position.x = 1234;
    s.schematic.sheets[0].snap_grid_native = 100_000;
    assert!(!has(&s, "ERC_OFF_GRID"));
    mode(&mut s, "ERC_OFF_GRID", ReportMode::Warning);
    assert!(has(&s, "ERC_OFF_GRID"));
    s.schematic.components[0].position.x = 1_000_000;
    assert!(!has(&s, "ERC_OFF_GRID"));
    let package = Some(Id::new_v4());
    for c in &mut s.schematic.components {
        c.package_id = package;
    }
    s.symbols.symbols[0].pins[0].hidden = true;
    assert!(has(&s, "ERC_PIN_VISIBILITY"));
    s.symbols.symbols[1].pins[0].hidden = true;
    s.symbols.symbols[1].pins[0].hidden_net = Some("VCC".into());
    assert!(has(&s, "ERC_HIDDEN_NET"));
    s.symbols.symbols[0].pins[0].hidden_net = Some("VCC".into());
    assert!(!has(&s, "ERC_HIDDEN_NET"));
}

#[test]
fn separate_port_nets_and_power_scope_are_independent() {
    use eda_model::schematic::{PowerPort, PowerStyle};
    let mut s = contacts(&[Passive, Passive]);
    s.schematic.wires.clear();
    for c in &s.schematic.components {
        s.schematic.sheets[0].ports.push(SheetTerminal {
            off_sheet: false,
            hidden_reference: false,
            length: None,
            facing: Default::default(),
            id: Id::new_v4(),
            name: "VCC".into(),
            position: c.position,
            io: Default::default(),
        });
    }
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_DUPLICATE_NET")
    );
    s.schematic.sheets[0].ports.pop();
    s.schematic.labels.push(eda_model::NetLabel {
        style: Default::default(),
        color: None,
        id: Id::new_v4(),
        sheet_id: s.schematic.sheets[0].id,
        position: s.schematic.components[0].position,
        name: "VCC".into(),
        global: true,
        power: Some(PowerPort {
            custom: None,
            mirrored: false,
            hide_name: false,
            caption_rotation: None,
            caption_offset: None,
            style: PowerStyle::Positive,
            rotation: 0,
        }),
    });
    mode(&mut s, "ERC_POWER_PORT_SCOPE", ReportMode::Warning);
    let findings = checks::erc(&s);
    assert!(findings.iter().any(|f| f.rule_id == "ERC_POWER_PORT_SCOPE"));
    assert!(!findings.iter().any(|f| f.rule_id == "ERC_DUPLICATE_NET"));
    s.schematic.sheets[0].ports.clear();
    assert!(
        !checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_POWER_PORT_SCOPE")
    );
}

#[test]
fn pair_members_require_distinct_compiled_nets() {
    let mut s = contacts(&[Passive; 4]);
    let mut other = s.schematic.wires[0].clone();
    other.id = Id::new_v4();
    other.vertices = s.schematic.wires[0].vertices.split_off(2);
    s.schematic.wires.push(other);
    assert_eq!(eda_engine::connectivity::compile(&s).len(), 2);
    let id = s.schematic.wires[0].id;
    s.schematic.sheets[0]
        .pairs
        .push(eda_model::signals::Directive {
            name: "USB".into(),
            positive: id,
            negative: id,
            class: String::new(),
        });
    let count = |s: &ProjectState| {
        checks::erc(s)
            .iter()
            .filter(|f| f.rule_id == "ERC_PAIR_MEMBER")
            .count()
    };
    assert_eq!(count(&s), 1);
    s.schematic.sheets[0].pairs[0].negative = Id::new_v4();
    assert_eq!(count(&s), 1);
    s.schematic.sheets[0].pairs[0].negative = s.schematic.components[0].id;
    let missing = checks::erc(&s)
        .into_iter()
        .find(|f| f.rule_id == "ERC_PAIR_MEMBER")
        .unwrap();
    assert!(missing.targets.is_empty());
    assert!(missing.explanation.contains("anchor"));
    s.schematic.sheets[0].pairs[0].negative = s.schematic.wires[1].id;
    assert_eq!(count(&s), 0);
}

#[test]
fn multipart_units_keep_distinct_slots_and_consistent_bindings() {
    let mut s = contacts(&[Passive, Passive]);
    let package = Id::new_v4();
    let family = Id::new_v4();
    for (i, (part, def)) in s
        .schematic
        .components
        .iter_mut()
        .zip(&mut s.symbols.symbols)
        .enumerate()
    {
        part.package_id = Some(package);
        part.designator = "U1".into();
        def.unit = Some(SymbolUnit {
            style: 1,
            number: 1,
            locked_by_default: false,
            family,
        });
        def.pins[0].number = (i + 1).to_string();
    }
    let bad = |s: &ProjectState| {
        checks::erc(s)
            .iter()
            .any(|f| f.rule_id == "ERC_PACKAGE_CONFLICT")
    };
    assert!(bad(&s));
    s.symbols.symbols[1].unit.as_mut().unwrap().number = 2;
    assert!(!bad(&s));
    s.schematic.components[1].footprint_id = None;
    assert!(bad(&s));
}

#[test]
fn pad_extension_needs_continuous_copper_to_the_land() {
    use eda_model::schematic::{CopperRegion, SymbolStroke};
    let mut s = fixture::empty_project("Extensions");
    let pad = put(&mut s, Primitive::Pad, 4_000_000);
    let track = put(&mut s, Primitive::Track, 5_000_000);
    let net = s.pcb.tracks[0].net_id;
    s.pcb.pads[0].net_id = Some(net);
    s.pcb.nets.last_mut().unwrap().member_pad_ids.push(pad);
    let extension = |a, b| CopperRegion {
        pad: Some(s.pcb.pads[0].footprint_pad_id),
        outline: SymbolStroke {
            id: Id::new_v4(),
            ink: Default::default(),
            vertices: eda_model::pcb::FixedCopper::rectangle(
                Point::new(a, -120000),
                Point::new(b, 120000),
            ),
            filled: true,
            width: 0,
        },
    };
    let open = |s: &ProjectState| checks::drc(s).iter().any(|r| r.rule_id == "DRC_UNROUTED");
    s.footprints
        .footprints
        .last_mut()
        .unwrap()
        .details
        .copper
        .push(extension(600000, 1100000));
    assert!(open(&s));
    s.footprints
        .footprints
        .last_mut()
        .unwrap()
        .details
        .copper
        .push(extension(100000, 700000));
    assert!(!open(&s));
    assert!(eda_engine::geometry::connected_copper(&s, pad).contains(&track));
    s.pcb.tracks[0].layer = eda_model::Layer::BottomCopper;
    assert!(open(&s));

    s.pcb.board.routing.planning.check_unassigned = true;
    s.pcb.pads[0].net_id = None;
    s.pcb.nets.last_mut().unwrap().member_pad_ids.clear();
    s.pcb
        .board
        .primitives
        .push(eda_model::primitive::Primitive {
            id: Id::new_v4(),
            kind: eda_model::primitive::Kind::Pad,
            face: eda_model::primitive::Face::Top,
            width: 100_000,
            height: 100_000,
            points: vec![Point::new(2_000_000, 2_000_000)],
            ..Default::default()
        });
    let spare = |s: &ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_UNCONNECTED_PIN")
            .map(|f| f.object_ids[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(spare(&s), [pad]);
    s.pcb.tracks[0].layer = eda_model::Layer::TopCopper;
    assert!(spare(&s).is_empty());
    assert!(s.pcb.pads[0].net_id.is_none());
    s.footprints
        .footprints
        .last_mut()
        .unwrap()
        .details
        .copper
        .pop();
    assert_eq!(spare(&s), [pad]);
}

#[test]
fn passive_unconnected_counts_contactless_stubs_and_respects_no_connect() {
    let mut s = contacts(&[Passive, Passive, Passive]);
    let key = reporting::unconnected_key(Passive);
    mode(&mut s, &key, ReportMode::Error);
    assert!(checks::erc(&s).is_empty());
    s.schematic.wires[0].vertices.truncate(2);
    s.schematic.wires[0].vertices[1].x -= 200_000;
    let f = checks::erc(&s);
    let disconnected = |f: &Vec<eda_model::Finding>| {
        f.iter()
            .filter(|r| r.rule_id == "ERC_PIN_CONFLICT" && r.severity == Severity::Error)
            .count()
    };
    assert_eq!(disconnected(&f), 3);
    assert_eq!(
        f.iter()
            .filter(|r| r.rule_id == "ERC_SINGLE_PIN_NET")
            .count(),
        1
    );
    s.schematic.components[1]
        .part_options
        .no_connect
        .push(s.symbols.symbols[1].pins[0].number.clone());
    assert_eq!(disconnected(&checks::erc(&s)), 2);
    mode(&mut s, &key, ReportMode::Inherit);
    assert_eq!(checks::erc(&s).len(), 1);
}

#[test]
fn two_output_targets_retain_same_owner_and_transformed_pin_anchors() {
    let mut s = contacts(&[Output]);
    let c = &mut s.schematic.components[0];
    c.rotation = 90;
    c.mirrored = true;
    let mut pin = s.symbols.symbols[0].pins[0].clone();
    pin.id = Id::new_v4();
    pin.number = "2".into();
    pin.position = Point::new(500_000, 0);
    let at = eda_engine::connectivity::pin_position(c, pin.position);
    s.symbols.symbols[0].pins.push(pin);
    s.schematic.wires.push(Wire {
        width_um: None,
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id: c.sheet_id,
        vertices: vec![c.position, at],
    });
    let f = checks::erc(&s)
        .into_iter()
        .find(|f| f.rule_id == "ERC_OUTPUT_CONFLICT")
        .unwrap();
    assert_eq!(f.targets.len(), 2);
    assert_ne!(f.targets[0].pin_id, f.targets[1].pin_id);
    assert_ne!(f.targets[0].position, f.targets[1].position);
    assert!(f.targets.iter().any(|t| t.position == at));
    assert!(
        f.targets
            .iter()
            .all(|t| t.object_id == s.schematic.components[0].id)
    );
}

#[test]
fn project_options_invalid_pair_rolls_back_parameters_and_valid_rule() {
    let s = fixture::power_io();
    let mut engine = Engine::new(s.clone());
    let rev = engine.revision();
    let cmd = |key: &str| Command::SetProjectOptions {
        references: None,
        automatic: None,
        buses: None,
        net_colors: None,
        parameters: Some(vec![eda_model::parameters::Parameter {
            name: "Engineer".into(),
            value: "Test".into(),
        }]),
        modes: [
            ("ERC_MULTIPLE_NET_NAMES".into(), ReportMode::Warning),
            (key.into(), ReportMode::Error),
        ]
        .into(),
    };
    assert!(
        engine
            .execute(rev, cmd("pair_Invalid_Unconnected"))
            .is_err()
    );
    assert_eq!(engine.revision(), rev);
    assert_eq!(engine.snapshot().manifest, s.manifest);
    engine
        .execute(rev, cmd("pair_Passive_Unconnected"))
        .unwrap();
    assert_eq!(engine.revision().sequence, rev.sequence + 1);
    assert_eq!(
        engine.snapshot().manifest.parameters().unwrap()[0].value,
        "Test"
    );
    assert_eq!(
        reporting::unconnected(&engine.snapshot().manifest, Passive),
        (ReportMode::Error, true)
    );
    assert!(engine.execute(rev, cmd("pair_Input_Unconnected")).is_err());
}

#[test]
fn matching_labels_join_distinct_stubs_and_repeated_symbol_targets_keep_owners() {
    let mut s = contacts(&[Passive, Passive]);
    let key = reporting::unconnected_key(Passive);
    mode(&mut s, &key, ReportMode::Error);
    s.schematic.wires.clear();
    let mut child = s.schematic.sheets[0].clone();
    child.id = Id::new_v4();
    child.name = "Second".into();
    let doc = Id::new_v4();
    child.file = Some((doc, 1));
    s.schematic.components[1].sheet_id = child.id;
    s.schematic.components[1].symbol_id = s.schematic.components[0].symbol_id;
    s.schematic.sheets.push(child);
    for c in &s.schematic.components {
        let mut end = c.position;
        end.y += 100_000;
        s.schematic.wires.push(Wire {
            width_um: None,
            color: Default::default(),
            id: Id::new_v4(),
            sheet_id: c.sheet_id,
            vertices: vec![c.position, end],
        });
        s.schematic.labels.push(eda_model::schematic::NetLabel {
            style: Default::default(),
            color: None,
            power: None,
            global: true,
            id: Id::new_v4(),
            sheet_id: c.sheet_id,
            position: end,
            name: c.designator.clone(),
        });
    }
    let f = checks::erc(&s);
    let targets: Vec<_> = f
        .iter()
        .filter(|r| r.rule_id == "ERC_PIN_CONFLICT")
        .map(|r| &r.targets[0])
        .collect();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].pin_id, targets[1].pin_id);
    assert_ne!(targets[0].object_id, targets[1].object_id);
    assert_ne!(targets[0].document_id, targets[1].document_id);
    assert!(targets.iter().any(|t| t.document_id == doc));
    s.schematic.labels[1].name = s.schematic.labels[0].name.clone();
    assert!(checks::erc(&s).is_empty());
}

#[test]
fn duplicate_pad_identifies_both_pin_targets_and_accepts_multiple_lands() {
    let mut s = fixture::power_io();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap();
    let d = s
        .symbols
        .symbols
        .iter()
        .find(|d| d.id == c.symbol_id)
        .unwrap();
    let mut pins = d.pins.iter();
    let first = pins.next().unwrap();
    let second = pins.next().unwrap();
    let fp = s
        .footprints
        .footprints
        .iter()
        .find(|fp| Some(fp.id) == c.footprint_id)
        .unwrap();
    let pad = fp.pads.iter().find(|p| p.number == first.number).unwrap();
    let binding = |pin| eda_model::schematic::PinBinding {
        id: Id::new_v4(),
        component_id: c.id,
        symbol_pin_id: pin,
        footprint_pad_id: pad.id,
    };
    s.schematic.bindings.retain(|b| b.component_id != c.id);
    s.schematic.bindings.push(binding(second.id));
    let f = checks::erc(&s)
        .into_iter()
        .find(|f| f.rule_id == "ERC_UNMAPPED_PIN")
        .unwrap();
    assert_eq!(f.targets.len(), 2);
    for pin in [first, second] {
        assert!(f.targets.iter().any(|t| t.pin_id == Some(pin.id)
            && t.object_id == c.id
            && t.position == eda_engine::connectivity::pin_position(c, pin.position)));
    }
    s.schematic.bindings.pop();
    let mut extra = pad.clone();
    extra.id = Id::new_v4();
    s.footprints
        .footprints
        .iter_mut()
        .find(|fp| Some(fp.id) == c.footprint_id)
        .unwrap()
        .pads
        .push(extra);
    assert!(
        !checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_UNMAPPED_PIN")
    );
}

#[test]
fn lone_wired_no_connect_obeys_reporting_and_recovers() {
    const RULE: &str = "ERC_NO_CONNECT_WIRED";
    for kind in [NoConnect, Passive] {
        let mut s = contacts(&[kind]);
        let pin = &s.symbols.symbols[0].pins[0];
        let c = &mut s.schematic.components[0];
        if kind == Passive {
            c.part_options.no_connect.push(pin.number.clone());
        }
        let ids = [c.id, pin.id];
        let wire = Wire {
            width_um: None,
            color: None,
            id: Id::new_v4(),
            sheet_id: c.sheet_id,
            vertices: vec![c.position, Point::new(1_500_000, 1_000_000)],
        };
        let result = |s: &ProjectState| checks::erc(s).into_iter().find(|f| f.rule_id == RULE);
        assert!(result(&s).is_none());
        s.schematic.wires.push(wire);
        mode(&mut s, RULE, ReportMode::Warning);
        let f = result(&s).unwrap();
        assert_eq!(f.object_ids, ids);
        assert_eq!(f.severity, Severity::Warning);
        mode(&mut s, RULE, ReportMode::NoReport);
        assert!(result(&s).is_none());
        mode(&mut s, RULE, ReportMode::Error);
        assert_eq!(result(&s).unwrap().severity, Severity::Error);
        s.schematic.wires.clear();
        assert!(result(&s).is_none());
    }
}

#[test]
fn matrix_precedence_groups_contacts_and_keeps_projects_independent() {
    let mut s = contacts(&[Output, Output, Output, OpenCollector, OpenCollector]);
    let initial = s.clone();
    let drivers = "pair_Output_Output";
    let mixed = "pair_OpenCollector_Output";
    assert_eq!(reporting::pair_key(Output, OpenCollector), mixed);
    assert!(
        reporting::set(
            &mut s.manifest,
            "pair_Output_OpenCollector",
            ReportMode::Fatal
        )
        .is_err()
    );
    assert_eq!(checks::erc(&s).len(), 1);
    mode(&mut s, mixed, ReportMode::Error);
    for (setting, severity) in [
        (ReportMode::Warning, Some(Severity::Warning)),
        (ReportMode::NoReport, None),
        (ReportMode::Inherit, Some(Severity::Error)),
    ] {
        mode(&mut s, drivers, setting);
        let results = checks::erc(&s);
        assert_eq!(results.len(), 1 + usize::from(severity.is_some()));
        let mixed = results
            .iter()
            .find(|f| f.rule_id == "ERC_PIN_CONFLICT")
            .unwrap();
        assert_eq!(mixed.severity, Severity::Error);
        assert_eq!(mixed.targets.len(), 5);
        assert!(mixed.targets.iter().all(|t| t.pin_id.is_some()));
        let outputs = results.iter().find(|f| f.rule_id == "ERC_OUTPUT_CONFLICT");
        assert_eq!(outputs.map(|f| f.severity), severity);
        if let Some(f) = outputs {
            assert_eq!(f.targets.len(), 3);
        }
    }
    mode(&mut s, drivers, ReportMode::Error);
    mode(&mut s, "ERC_OUTPUT_CONFLICT", ReportMode::NoReport);
    assert_eq!(checks::erc(&s).len(), 2);
    mode(&mut s, drivers, ReportMode::Inherit);
    assert_eq!(checks::erc(&s).len(), 1);
    assert_eq!(checks::erc(&initial)[0].rule_id, "ERC_OUTPUT_CONFLICT");
}

#[test]
fn shared_supplies_and_visibility_have_independent_transformed_targets() {
    let mut s = contacts(&[PowerInput; 3]);
    let package = Id::new_v4();
    let family = Id::new_v4();
    for (i, (part, sym)) in s
        .schematic
        .components
        .iter_mut()
        .zip(&mut s.symbols.symbols)
        .enumerate()
    {
        part.designator = "U1".into();
        part.package_id = Some(package);
        part.rotation = 90;
        part.mirrored = true;
        sym.unit = Some(SymbolUnit {
            style: 1,
            number: i as u16 + 1,
            locked_by_default: false,
            family,
        });
        let pin = &mut sym.pins[0];
        pin.shared = true;
        pin.position = Point::new(2000, 4000);
        pin.hidden = i != 0;
        pin.hidden_net = [None, Some("VCC"), Some("VDD")][i].map(String::from);
    }
    let faults = |s: &ProjectState| {
        let mut counts = [0; 2];
        for f in checks::erc(s) {
            let idx = match f.rule_id.as_str() {
                "ERC_PIN_VISIBILITY" => 0,
                "ERC_HIDDEN_NET" => 1,
                "ERC_PACKAGE_CONFLICT" => panic!("{f:?}"),
                _ => continue,
            };
            counts[idx] += 1;
            let expected = s
                .symbols
                .symbols
                .iter()
                .filter(|d| idx == 0 || d.pins[0].hidden)
                .count();
            assert_eq!(f.targets.len(), expected);
            for t in f.targets {
                let part = s
                    .schematic
                    .components
                    .iter()
                    .find(|p| p.id == t.object_id)
                    .unwrap();
                let pin = &s
                    .symbols
                    .symbols
                    .iter()
                    .find(|d| d.id == part.symbol_id)
                    .unwrap()
                    .pins[0];
                assert_eq!(t.pin_id, Some(pin.id));
                assert_eq!(
                    t.position,
                    eda_engine::connectivity::pin_position(part, pin.position)
                );
                assert!(idx == 0 || pin.hidden);
            }
        }
        counts
    };
    assert_eq!(faults(&s), [1, 1]);
    s.schematic.components.reverse();
    assert_eq!(faults(&s), [1, 1]);
    s.symbols.symbols[0].pins[0].hidden = true;
    s.symbols.symbols[0].pins[0].hidden_net = Some("VCC".into());
    assert_eq!(faults(&s), [0, 1]);
    s.symbols.symbols[2].pins[0].hidden_net = Some("VCC".into());
    assert_eq!(faults(&s), [0, 0]);
    s.symbols.symbols[0].pins[0].hidden = false;
    s.symbols.symbols[0].pins[0].hidden_net = None;
    assert_eq!(faults(&s), [1, 0]);
}

#[test]
fn blank_pages_and_later_wire_vertices_are_located_without_changing_sources() {
    let mut s = contacts(&[Passive; 2]);
    let page = &mut s.schematic.sheets[0];
    page.name = "  ".into();
    page.snap_grid_native = 100_000;
    let outside = Point::new(-2, 1_000_000);
    s.schematic.wires[0].vertices.push(outside);
    mode(&mut s, "ERC_OFF_GRID", ReportMode::Fatal);
    let report = checks::erc(&s);
    for rule in ["ERC_OUTSIDE_SHEET", "ERC_OFF_GRID", "ERC_SHEET_NAME"] {
        let f = report.iter().find(|f| f.rule_id == rule).unwrap();
        let t = &f.targets[0];
        if rule == "ERC_SHEET_NAME" {
            assert_eq!(t.object_id, s.schematic.sheets[0].id);
        } else {
            assert_eq!(t.object_id, s.schematic.wires[0].id);
            assert_eq!(t.position, outside);
        }
        assert_eq!(
            eda_engine::channels::locate_target(&s.schematic, t),
            Some((t.object_id, None))
        );
        let mut missing = t.clone();
        missing.object_id = Id::new_v4();
        assert_eq!(
            eda_engine::channels::locate_target(&s.schematic, &missing),
            None
        );
    }
    s.schematic.sheets[0].name = "Control".into();
    s.schematic.wires[0].vertices[2].x = 1;
    assert!(!checks::erc(&s).iter().any(|f| matches!(
        f.rule_id.as_str(),
        "ERC_OFF_GRID" | "ERC_OUTSIDE_SHEET" | "ERC_SHEET_NAME"
    )));
}

#[test]
fn outline_and_cutout_distinguish_outside_crossing_touch_and_positive_gaps() {
    use eda_model::{
        pcb::BoardRules,
        primitive::{Face, Kind},
    };
    for cut in [false, true] {
        let mut s = fixture::empty_project("Clearance");
        s.pcb.board.pours.imported_rules = Some(BoardRules {
            minima: None,
            internal: Default::default(),
            clearance: 0,
            hole: 0,
            min_track: 0,
            edge: 0,
        });
        let origin = if cut { 3_000_000 } else { 0 };
        if cut {
            s.pcb
                .board
                .primitives
                .push(eda_model::primitive::Primitive {
                    id: Id::new_v4(),
                    kind: Kind::Cutout,
                    face: Face::Mechanical,
                    width: 1,
                    points: eda_model::pcb::FixedCopper::rectangle(
                        Point::new(1_000_000, 1_000_000),
                        Point::new(origin, 7_000_000),
                    ),
                    ..Default::default()
                });
        }
        let pad = put(&mut s, Primitive::Pad, 0);
        let track = put(&mut s, Primitive::Track, 0);
        let hole = put(&mut s, Primitive::Hole, 0);
        let width = 200_000;
        s.pcb.tracks[0].width = width;
        let net = s.pcb.tracks[0].net_id;
        for (limit, gap, issue) in [
            (0, -700_000, Some("outside")),
            (0, -1, Some("crosses")),
            (0, 0, None),
            (100, 0, Some("too close")),
            (100, 99, Some("too close")),
            (100, 100, None),
            (100, 101, None),
        ] {
            s.pcb.board.pours.imported_rules.as_mut().unwrap().edge = limit;
            s.pcb.components[0].position.x = origin + gap + 200_000;
            s.pcb.board.mounting_holes[0].position = Point::new(origin + gap + 50_000, 6_000_000);
            let x = origin + gap + width / 2;
            let start = Point::new(x, 2_000_000);
            let end = Point::new(x, 3_000_000);
            s.pcb.tracks[0].vertices = vec![start, end];
            let f = checks::drc(&s);
            for id in [track, pad, hole] {
                let found = f
                    .iter()
                    .find(|r| r.rule_id == "DRC_BOARD_EDGE" && r.object_ids == [id]);
                assert_eq!(
                    found.is_some(),
                    issue.is_some(),
                    "{cut} {gap} {limit} {found:?}"
                );
                if let Some(f) = found {
                    assert!(f.explanation.contains(if id == hole && gap >= 0 {
                        "approaches"
                    } else {
                        issue.unwrap()
                    }));
                    assert_eq!(f.measured, (gap >= 0).then_some(gap));
                    assert_eq!(f.required, Some(limit));
                    assert!(f.position.is_some());
                }
            }
            let warning = checks::route_preview_warning(
                &s,
                net,
                eda_model::Layer::TopCopper,
                width,
                start,
                &[end],
            );
            assert_eq!(warning, issue.map(|_| "Board edge clearance"));
        }
    }
}

#[test]
fn zero_and_half_native_unit_clearances_agree_on_route_and_batch() {
    let mut s = fixture::empty_project("Rounded gap");
    let id = put(&mut s, Primitive::Track, 4_000_000);
    put(&mut s, Primitive::Track, 4_000_000);
    let mut t = s.pcb.tracks.remove(0);
    t.width = 200_001;
    s.pcb.board.pours.imported_rules = Some(eda_model::pcb::BoardRules {
        minima: None,
        internal: Default::default(),
        clearance: 0,
        hole: 0,
        min_track: 0,
        edge: 0,
    });
    for (minimum, dy, blocked) in [
        (0, 150000, true),
        (0, 150001, false),
        (100, 150100, false),
        (100, 150099, true),
    ] {
        s.pcb.board.pours.imported_rules.as_mut().unwrap().clearance = minimum;
        for v in &mut t.vertices {
            v.y = 4_000_000 + dy;
        }
        let preview = checks::route_preview_warning(
            &s,
            t.net_id,
            t.layer,
            t.width,
            t.vertices[0],
            &t.vertices[1..],
        );
        assert_eq!(preview.is_some(), blocked);
        let mut trial = s.clone();
        trial.pcb.tracks.push(t.clone());
        assert_eq!(
            eda_engine::route_nodes::validate(&s, &trial, &[id]).is_err(),
            blocked
        );
        assert_eq!(
            checks::drc(&trial)
                .iter()
                .any(|f| f.rule_id == "DRC_CLEARANCE"),
            blocked
        );
    }
}

#[test]
fn pad_extension_containment_uses_filled_area_at_zero_and_positive_gaps() {
    use eda_model::{
        pcb::{BoardRules, FixedCopper},
        primitive::{Face, Kind},
        schematic::{CopperRegion, SymbolStroke},
    };
    for cut in [false, true] {
        let mut s = fixture::empty_project("Extended land");
        s.pcb.board.pours.imported_rules = Some(BoardRules {
            minima: None,
            internal: Default::default(),
            edge: 0,
            clearance: 0,
            hole: 0,
            min_track: 0,
        });
        let origin = if cut { 3_000_000 } else { 0 };
        if cut {
            s.pcb
                .board
                .primitives
                .push(eda_model::primitive::Primitive {
                    id: Id::new_v4(),
                    kind: Kind::Cutout,
                    face: Face::Mechanical,
                    width: 1,
                    points: FixedCopper::rectangle(
                        Point::new(origin - 100_000, 3_950_000),
                        Point::new(origin, 4_050_000),
                    ),
                    ..Default::default()
                });
        }
        let pad = put(&mut s, Primitive::Pad, origin + 500_000);
        for (minimum, gap) in [
            (0, 1),
            (0, 0),
            (0, -1),
            (10, 0),
            (10, 9),
            (10, 10),
            (0, -150_000),
        ] {
            s.pcb.board.pours.imported_rules.as_mut().unwrap().edge = minimum;
            let fp = s.footprints.footprints.last_mut().unwrap();
            fp.details.copper = vec![CopperRegion {
                pad: Some(fp.pads[0].id),
                outline: SymbolStroke {
                    id: Id::new_v4(),
                    ink: Default::default(),
                    vertices: FixedCopper::rectangle(
                        Point::new(-500_000 + gap, -100_000),
                        Point::new(0, 100_000),
                    ),
                    filled: true,
                    width: 0,
                },
            }];
            let f = checks::drc(&s)
                .into_iter()
                .find(|f| f.rule_id == "DRC_BOARD_EDGE" && f.object_ids == [pad]);
            assert_eq!(f.is_some(), gap < minimum, "{cut} {minimum} {gap} {f:?}");
            if let Some(f) = f {
                assert_eq!(f.required, Some(minimum));
                assert_eq!(f.measured, (gap >= 0).then_some(gap));
                assert_eq!(f.explanation.contains("crosses"), gap < 0);
            }
        }
    }
}

#[test]
fn half_tick_clearance_uses_only_the_winning_rules_precision() {
    use eda_model::{Layer, Microns, pcb::BoardRules, routing::Rule};
    let mut s = fixture::empty_project("Clearance precision");
    let id = put(&mut s, Primitive::Track, 4_000_000);
    put(&mut s, Primitive::Track, 4_000_000);
    let mut t = s.pcb.tracks.remove(0);
    t.width = 200001;
    for v in &mut t.vertices {
        v.y += 150100;
    }
    // Real gap 99.5 native ticks = 252.73 nm. A native 100-tick
    // floor and an explicit 254 nm rule project to the same grid mark.
    s.pcb.board.pours.imported_rules = Some(BoardRules {
        minima: None,
        internal: Default::default(),
        clearance: 100,
        hole: 0,
        min_track: 0,
        edge: 0,
    });
    for (floor, limit, layer, disabled, blocked) in [
        (100, 254, Layer::BottomCopper, false, false),
        (100, 254, Layer::TopCopper, true, false),
        (100, 254, Layer::TopCopper, false, true),
        (0, 253, Layer::TopCopper, false, false),
        (0, 254, Layer::TopCopper, false, true),
    ] {
        s.pcb.board.pours.imported_rules.as_mut().unwrap().clearance = floor;
        s.pcb.board.routing.rules = vec![Rule {
            name: "Exact".into(),
            layer: Some(layer),
            disabled,
            net: Some(t.net_id),
            clearance: Microns::from_nm(limit),
            ..Default::default()
        }];
        let preview = checks::route_preview_warning(
            &s,
            t.net_id,
            t.layer,
            t.width,
            t.vertices[0],
            &t.vertices[1..],
        );
        assert_eq!(
            preview.is_some(),
            blocked,
            "preview {layer:?} {limit} {disabled}"
        );
        let mut trial = s.clone();
        trial.pcb.tracks.push(t.clone());
        assert_eq!(
            eda_engine::route_nodes::validate(&s, &trial, &[id]).is_err(),
            blocked,
            "commit {layer:?} {limit} {disabled}"
        );
        let hits = checks::drc(&trial);
        let hit = hits.iter().find(|f| f.rule_id == "DRC_CLEARANCE");
        assert_eq!(hit.is_some(), blocked, "batch {layer:?} {limit} {disabled}");
        if let Some(f) = hit {
            assert_eq!(f.dimensions_pm, Some([252730, 254000]));
            assert!(f.explanation.contains("Exact"));
        }
    }
}
