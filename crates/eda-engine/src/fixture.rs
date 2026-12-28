use eda_model::schematic::PadShape;
use eda_model::units::parse_length;
use eda_model::{
    Board, Component, DocumentKind, DocumentRef, ElectricalType, Footprint, FootprintLibrary,
    FootprintPad, Id, Manifest, NetLabel, OutputJob, Pcb, Pin, PinBinding, Point, ProjectState,
    Schematic, Sheet, Symbol, SymbolLibrary, Unit, Wire,
};
use std::collections::{BTreeMap, HashMap};

pub(crate) const STARTER_PROVIDER: &str = "copperfold";

fn mm(value: &str) -> i64 {
    parse_length(value, Unit::Millimeter).expect("fixture dimension")
}
fn at(x: &str, y: &str) -> Point {
    Point::new(mm(x), mm(y))
}

fn pin(number: &str, name: &str, electrical_type: ElectricalType, index: usize) -> Pin {
    Pin {
        lead: None,
        additional_pad_numbers: Vec::new(),
        shared: false,
        hidden_net: None,
        inversion: None,
        hidden: false,
        id: Id::new_v4(),
        number: number.into(),
        name: name.into(),
        electrical_type,
        position: Point::new(0, (index as i64) * mm("2.54")),
        required: electrical_type != ElectricalType::NoConnect,
    }
}

fn pad(
    number: &str,
    position: Point,
    size: (&str, &str),
    drill: &str,
    shape: PadShape,
) -> FootprintPad {
    FootprintPad {
        source_tenting: None,
        mask_side: None,
        frame: Default::default(),
        package_um: None,
        clearance: None,
        paste_expansion: None,
        custom: None,
        zone_connect: None,
        zone_rules: Default::default(),
        thermal_angle: None,
        footprint_only: false,
        corner_radius: None,
        process: None,
        mask_expansion: None,
        id: Id::new_v4(),
        number: number.into(),
        position,
        width: mm(size.0),
        height: mm(size.1),
        drill: mm(drill),
        layer_mask: if drill == "0" { 1 } else { 3 },
        shape,
    }
}

pub(crate) fn two_pad(
    name: &str,
    pitch: &str,
    size: (&str, &str),
    drill: &str,
    shape: PadShape,
) -> Footprint {
    Footprint {
        details: Default::default(),
        mask_artwork: Vec::new(),
        paste_artwork: Vec::new(),
        keepouts: Vec::new(),
        holes: Vec::new(),
        process_windows: Vec::new(),
        legend: vec![],
        id: Id::new_v4(),
        name: name.into(),
        pads: vec![
            pad("1", Point::new(0, 0), size, drill, shape),
            pad("2", Point::new(mm(pitch), 0), size, drill, shape),
        ],
    }
}

fn footprints() -> Vec<Footprint> {
    vec![
        two_pad(
            "HDR_2P_2.54_THT",
            "2.54",
            ("1.8", "1.8"),
            "1.0",
            PadShape::Circle,
        ),
        Footprint {
            details: Default::default(),
            mask_artwork: Vec::new(),
            paste_artwork: Vec::new(),
            keepouts: Vec::new(),
            holes: Vec::new(),
            process_windows: Vec::new(),
            legend: vec![],
            id: Id::new_v4(),
            name: "HDR_4P_2.54_THT".into(),
            pads: (0..4)
                .map(|i| {
                    pad(
                        &(i + 1).to_string(),
                        Point::new(i64::from(i) * mm("2.54"), 0),
                        ("1.8", "1.8"),
                        "1.0",
                        PadShape::Circle,
                    )
                })
                .collect(),
        },
        two_pad(
            "PTC_1206",
            "3.0",
            ("1.4", "1.8"),
            "0",
            PadShape::RoundedRectangle,
        ),
        two_pad(
            "SMA_DO214AC",
            "4.6",
            ("2.3", "2.2"),
            "0",
            PadShape::RoundedRectangle,
        ),
        Footprint {
            details: Default::default(),
            mask_artwork: Vec::new(),
            paste_artwork: Vec::new(),
            keepouts: Vec::new(),
            holes: Vec::new(),
            process_windows: Vec::new(),
            legend: vec![],
            id: Id::new_v4(),
            name: "TO220_3_THT".into(),
            pads: (0..3)
                .map(|i| {
                    pad(
                        &(i + 1).to_string(),
                        Point::new((i64::from(i) - 1) * mm("2.54"), 0),
                        ("1.8", "1.8"),
                        "1.0",
                        PadShape::Circle,
                    )
                })
                .collect(),
        },
        two_pad(
            "C_0603",
            "1.6",
            ("0.8", "0.9"),
            "0",
            PadShape::RoundedRectangle,
        ),
        two_pad(
            "R_0603",
            "1.6",
            ("0.8", "0.9"),
            "0",
            PadShape::RoundedRectangle,
        ),
        two_pad(
            "LED_0603",
            "1.6",
            ("0.8", "0.9"),
            "0",
            PadShape::RoundedRectangle,
        ),
        Footprint {
            details: Default::default(),
            mask_artwork: Vec::new(),
            paste_artwork: Vec::new(),
            keepouts: Vec::new(),
            holes: Vec::new(),
            process_windows: Vec::new(),
            legend: vec![],
            id: Id::new_v4(),
            name: "SOT23_5".into(),
            pads: vec![
                pad(
                    "1",
                    at("-0.95", "0.65"),
                    ("0.6", "0.8"),
                    "0",
                    PadShape::RoundedRectangle,
                ),
                pad(
                    "2",
                    at("0", "0.65"),
                    ("0.6", "0.8"),
                    "0",
                    PadShape::RoundedRectangle,
                ),
                pad(
                    "3",
                    at("0.95", "0.65"),
                    ("0.6", "0.8"),
                    "0",
                    PadShape::RoundedRectangle,
                ),
                pad(
                    "4",
                    at("0.95", "-0.65"),
                    ("0.6", "0.8"),
                    "0",
                    PadShape::RoundedRectangle,
                ),
                pad(
                    "5",
                    at("-0.95", "-0.65"),
                    ("0.6", "0.8"),
                    "0",
                    PadShape::RoundedRectangle,
                ),
            ],
        },
        Footprint {
            details: Default::default(),
            mask_artwork: Vec::new(),
            paste_artwork: Vec::new(),
            keepouts: Vec::new(),
            holes: Vec::new(),
            process_windows: Vec::new(),
            legend: vec![],
            id: Id::new_v4(),
            name: "TP_1P0_SMD".into(),
            pads: vec![pad(
                "1",
                Point::new(0, 0),
                ("1.0", "1.0"),
                "0",
                PadShape::Circle,
            )],
        },
    ]
}

struct Part<'a> {
    designator: &'a str,
    value: &'a str,
    footprint: &'a str,
    pins: &'a [(&'a str, &'a str, ElectricalType, Option<&'a str>)],
}

pub fn power_io() -> ProjectState {
    build_power_io(false)
}

fn build_power_io(starter_library: bool) -> ProjectState {
    use ElectricalType::{Input, NoConnect, Output, Passive, PowerInput, PowerOutput};
    let parts = vec![
        Part {
            designator: "J1",
            value: "12V INPUT",
            footprint: "HDR_2P_2.54_THT",
            pins: &[
                ("1", "VIN", Passive, Some("VIN12")),
                ("2", "GND", Passive, Some("GND")),
            ],
        },
        Part {
            designator: "F1",
            value: "1206L010/30",
            footprint: "PTC_1206",
            pins: &[
                ("1", "IN", Passive, Some("VIN12")),
                ("2", "OUT", Passive, Some("VIN_FUSED")),
            ],
        },
        Part {
            designator: "D1",
            value: "SMAJ15A",
            footprint: "SMA_DO214AC",
            pins: &[
                ("1", "K", Passive, Some("VIN_FUSED")),
                ("2", "A", Passive, Some("GND")),
            ],
        },
        Part {
            designator: "U1",
            value: "LM7805CT/NOPB",
            footprint: "TO220_3_THT",
            pins: &[
                ("1", "IN", PowerInput, Some("VIN_FUSED")),
                ("2", "GND", PowerInput, Some("GND")),
                ("3", "OUT", PowerOutput, Some("+5V")),
            ],
        },
        Part {
            designator: "C1",
            value: "0.22uF 35V",
            footprint: "C_0603",
            pins: &[
                ("1", "1", Passive, Some("VIN_FUSED")),
                ("2", "2", Passive, Some("GND")),
            ],
        },
        Part {
            designator: "C2",
            value: "0.1uF 10V",
            footprint: "C_0603",
            pins: &[
                ("1", "1", Passive, Some("+5V")),
                ("2", "2", Passive, Some("GND")),
            ],
        },
        Part {
            designator: "C3",
            value: "0.1uF 10V",
            footprint: "C_0603",
            pins: &[
                ("1", "1", Passive, Some("+5V")),
                ("2", "2", Passive, Some("GND")),
            ],
        },
        Part {
            designator: "R1",
            value: "1k",
            footprint: "R_0603",
            pins: &[
                ("1", "1", Passive, Some("+5V")),
                ("2", "2", Passive, Some("LED_A")),
            ],
        },
        Part {
            designator: "D2",
            value: "LED",
            footprint: "LED_0603",
            pins: &[
                ("1", "K", Passive, Some("GND")),
                ("2", "A", Passive, Some("LED_A")),
            ],
        },
        Part {
            designator: "U2",
            value: "SN74LVC1G17DBVR",
            footprint: "SOT23_5",
            pins: &[
                ("1", "NC", NoConnect, None),
                ("2", "A", Input, Some("IO_IN")),
                ("3", "GND", PowerInput, Some("GND")),
                ("4", "Y", Output, Some("IO_OUT")),
                ("5", "VCC", PowerInput, Some("+5V")),
            ],
        },
        Part {
            designator: "J2",
            value: "5V OUTPUT",
            footprint: "HDR_2P_2.54_THT",
            pins: &[
                ("1", "+5V", Passive, Some("+5V")),
                ("2", "GND", Passive, Some("GND")),
            ],
        },
        Part {
            designator: "J3",
            value: "POWER IO",
            footprint: "HDR_4P_2.54_THT",
            pins: &[
                ("1", "+5V", Passive, Some("+5V")),
                ("2", "GND", Passive, Some("GND")),
                ("3", "IN", Passive, Some("IO_IN")),
                ("4", "OUT", Passive, Some("IO_OUT")),
            ],
        },
        Part {
            designator: "TP1",
            value: "VIN_FUSED",
            footprint: "TP_1P0_SMD",
            pins: &[("1", "TP", Passive, Some("VIN_FUSED"))],
        },
        Part {
            designator: "TP2",
            value: "+5V",
            footprint: "TP_1P0_SMD",
            pins: &[("1", "TP", Passive, Some("+5V"))],
        },
        Part {
            designator: "TP3",
            value: "GND",
            footprint: "TP_1P0_SMD",
            pins: &[("1", "TP", Passive, Some("GND"))],
        },
        Part {
            designator: "TP4",
            value: "IO_IN",
            footprint: "TP_1P0_SMD",
            pins: &[("1", "TP", Passive, Some("IO_IN"))],
        },
        Part {
            designator: "TP5",
            value: "IO_OUT",
            footprint: "TP_1P0_SMD",
            pins: &[("1", "TP", Passive, Some("IO_OUT"))],
        },
    ];
    let footprint_list = footprints();
    let sheet_id = Id::new_v4();
    let mut symbols = Vec::new();
    let mut components = Vec::new();
    let mut wires = Vec::new();
    let mut labels = Vec::new();
    let mut bindings = Vec::new();
    for (part_index, part) in parts.iter().enumerate() {
        let symbol_id = Id::new_v4();
        let pins: Vec<Pin> = part
            .pins
            .iter()
            .enumerate()
            .map(|(index, (number, name, electrical, _))| pin(number, name, *electrical, index))
            .collect();
        let footprint = footprint_list
            .iter()
            .find(|f| f.name == part.footprint)
            .expect("fixture footprint");
        let component_id = Id::new_v4();
        let component_position = Point::new(mm("10"), mm("5") + part_index as i64 * mm("10"));
        for (pin, (_, _, _, net_name)) in pins.iter().zip(part.pins.iter()) {
            let pad = footprint
                .pads
                .iter()
                .find(|pad| pad.number == pin.number)
                .expect("fixture pad");
            bindings.push(PinBinding {
                id: Id::new_v4(),
                component_id,
                symbol_pin_id: pin.id,
                footprint_pad_id: pad.id,
            });
            if let Some(name) = net_name {
                let start = Point::new(
                    component_position.x + pin.position.x,
                    component_position.y + pin.position.y,
                );
                let end = Point::new(start.x + mm("3"), start.y);
                wires.push(Wire {
                    width_um: None,
                    color: Default::default(),
                    id: Id::new_v4(),
                    sheet_id,
                    vertices: vec![start, end],
                });
                labels.push(NetLabel {
                    style: Default::default(),
                    color: Default::default(),
                    power: None,
                    global: false,
                    id: Id::new_v4(),
                    sheet_id,
                    position: end,
                    name: (*name).into(),
                });
            }
        }
        symbols.push(Symbol {
            display: Default::default(),
            view: None,
            unit: None,
            pin_name_offset: None,
            annotations: vec![],
            artwork: vec![],
            import: starter_library.then(|| eda_model::schematic::ImportOrigin {
                parameters: Default::default(),
                references: Default::default(),
                datasheet_pdf: vec![],
                bodies: vec![],
                spice_models: vec![],
                provider: STARTER_PROVIDER.into(),
                device_key: format!("power-io/{}", part.designator),
                revision: "1".into(),
                prefix: part
                    .designator
                    .trim_end_matches(|c: char| c.is_ascii_digit())
                    .into(),
                footprint_id: footprint.id,
                alternate_footprint_ids: vec![],
                source_notice: None,
                step_model: None,
            }),
            id: symbol_id,
            name: part.value.into(),
            pins,
        });
        components.push(Component {
            part_options: Default::default(),
            package_id: None,
            mirrored: false,
            id: component_id,
            sheet_id,
            symbol_id,
            position: component_position,
            rotation: 0,
            designator: part.designator.into(),
            value: part.value.into(),
            footprint_id: Some(footprint.id),
        });
    }
    let schematic = Schematic {
        id: Id::new_v4(),
        revision: 0,
        sheets: vec![Sheet {
            graphics: vec![],
            text_variables: Default::default(),
            notes: vec![],
            buses: vec![],
            directives: vec![],
            masks: vec![],
            pairs: vec![],
            net_colors: Default::default(),
            port_label_links: false,
            auto_net_names: false,
            file: None,
            symbols: vec![],
            ports: vec![],
            id: sheet_id,
            name: "Power IO".into(),
            width: mm("200"),
            height: mm("200"),
            snap_grid_native: eda_model::schematic::default_snap_grid_native(),
            visible_grid: true,
            page: Default::default(),
        }],
        components,
        wires,
        junctions: vec![],
        labels,
        bindings,
    };
    let pcb = Pcb {
        id: Id::new_v4(),
        revision: 0,
        board: Board {
            assembly: Default::default(),
            location_marks: None,
            land_policies: Default::default(),
            patterns: vec![],
            allow_soldermask_bridges_in_footprints: false,
            parameters: Default::default(),
            drawings: Default::default(),
            drops: Default::default(),
            primitives: vec![],
            fixed_copper: vec![],
            graphics: vec![],
            via_tenting: [false; 2],
            via_process: Default::default(),
            legend: vec![],
            pours: Default::default(),
            id: Id::new_v4(),
            outline: vec![at("0", "0"), at("50", "0"), at("50", "30"), at("0", "30")],
            timing: Default::default(),
            signals: Default::default(),
            placement: Default::default(),
            routing: Default::default(),
            stack: vec![],
            stack_details: Default::default(),
            copper_layers: 2,
            mounting_holes: vec![],
        },
        components: vec![],
        pads: vec![],
        nets: vec![],
        tracks: vec![],
        vias: vec![],
        applied_constraints: vec![],
    };
    let symbols = SymbolLibrary {
        view: None,
        solutions: vec![],
        swap_groups: Default::default(),
        catalog_parts: vec![],
        id: Id::new_v4(),
        revision: 0,
        symbols,
    };
    let footprints = FootprintLibrary {
        profile: None,
        id: Id::new_v4(),
        revision: 0,
        footprints: footprint_list,
    };
    let output_job = OutputJob {
        registration: None,
        layout: None,
        variant_id: None,
        id: Id::new_v4(),
        revision: 0,
        name: "Fabrication".into(),
        gerber_layers: [
            "top_copper",
            "bottom_copper",
            "top_mask",
            "bottom_mask",
            "top_silkscreen",
            "board_outline",
        ]
        .map(str::to_owned)
        .to_vec(),
        drill_enabled: true,
        drc_enabled: true,
        extensions: BTreeMap::new(),
    };
    let mut documents: Vec<DocumentRef> = [
        (schematic.id, DocumentKind::Schematic, "power_io.cfsch"),
        (pcb.id, DocumentKind::Pcb, "power_io.cfpcb"),
        (symbols.id, DocumentKind::SymbolLibrary, "symbols.cfschlib"),
        (
            footprints.id,
            DocumentKind::FootprintLibrary,
            "footprints.cfpcblib",
        ),
        (
            output_job.id,
            DocumentKind::OutputJob,
            "fabrication.cfoutjob",
        ),
    ]
    .into_iter()
    .map(|(id, kind, path)| DocumentRef {
        id,
        kind,
        path: path.into(),
        format_version: 1,
    })
    .collect();
    let addition_order = documents.iter().map(|d| d.id).collect();
    documents.sort_by_key(|doc| doc.id);
    let manifest = Manifest {
        attachments: Default::default(),
        display_order: Default::default(),
        addition_order,
        variant_groups: Default::default(),
        variants: Default::default(),
        id: Id::new_v4(),
        name: "Power IO".into(),
        format_version: 1,
        revision: 0,
        documents,
        constraints: vec![],
        extensions: BTreeMap::new(),
    };
    let mut state = ProjectState {
        manifest,
        schematic,
        pcb,
        symbols,
        footprints,
        active_bom: None,
        drawings: Default::default(),
        other_jobs: Default::default(),
        unavailable_jobs: Default::default(),
        output_job,
    };
    layout_power_io_schematic(&mut state);
    state
}

/// Lay out the software acceptance circuit as a readable, orthogonally wired sheet.
/// This also upgrades the original fixed-ID native fixture without changing its PCB.
pub fn layout_power_io_schematic(state: &mut ProjectState) {
    let places = [
        ("J1", "15", "35"),
        ("F1", "40", "35"),
        ("D1", "65", "55"),
        ("U1", "95", "35"),
        ("C1", "80", "55"),
        ("C2", "115", "55"),
        ("C3", "150", "55"),
        ("R1", "135", "78"),
        ("D2", "135", "100"),
        ("U2", "100", "125"),
        ("J2", "175", "35"),
        ("J3", "175", "125"),
        ("TP1", "70", "17"),
        ("TP2", "130", "17"),
        ("TP3", "65", "83"),
        ("TP4", "65", "125"),
        ("TP5", "145", "105"),
    ];
    let place_by_name: HashMap<_, _> = places
        .iter()
        .map(|(name, x, y)| (*name, at(x, y)))
        .collect();
    let mut pins = HashMap::<(String, String), Point>::new();
    for component in &mut state.schematic.components {
        component.position = place_by_name[component.designator.as_str()];
        component.rotation = 0;
        let symbol = state
            .symbols
            .symbols
            .iter_mut()
            .find(|item| item.id == component.symbol_id)
            .expect("fixture symbol");
        for pin in &mut symbol.pins {
            let (x, y) = match (component.designator.as_str(), pin.number.as_str()) {
                ("J1", "1") => ("7.54", "0"),
                ("J1", "2") => ("7.54", "7.62"),
                ("F1", "1") => ("-7.54", "0"),
                ("F1", "2") => ("7.54", "0"),
                ("D1", "1") => ("0", "-7.54"),
                ("D1", "2") => ("0", "7.54"),
                ("U1", "1") => ("-7.54", "0"),
                ("U1", "2") => ("0", "7.54"),
                ("U1", "3") => ("7.54", "0"),
                ("C1" | "C2" | "C3" | "R1", "1") => ("0", "-7.54"),
                ("C1" | "C2" | "C3" | "R1", "2") => ("0", "7.54"),
                ("D2", "1") => ("0", "7.54"),
                ("D2", "2") => ("0", "-7.54"),
                ("U2", "1") => ("-7.54", "-3.81"),
                ("U2", "2") => ("-7.54", "0"),
                ("U2", "3") => ("0", "7.54"),
                ("U2", "4") => ("7.54", "0"),
                ("U2", "5") => ("0", "-7.54"),
                ("J2", "1") => ("-7.54", "0"),
                ("J2", "2") => ("-7.54", "7.62"),
                ("J3", "1") => ("-7.54", "-7.62"),
                ("J3", "2") => ("-7.54", "-2.54"),
                ("J3", "3") => ("-7.54", "2.54"),
                ("J3", "4") => ("-7.54", "7.62"),
                ("TP1" | "TP2" | "TP5", "1") => ("0", "7.54"),
                ("TP3", "1") => ("0", "-7.54"),
                ("TP4", "1") => ("7.54", "0"),
                _ => panic!(
                    "unknown Power IO fixture pin {}.{}",
                    component.designator, pin.number
                ),
            };
            pin.position = at(x, y);
            pins.insert(
                (component.designator.clone(), pin.number.clone()),
                Point::new(
                    component.position.x + pin.position.x,
                    component.position.y + pin.position.y,
                ),
            );
        }
    }
    let p = |x: &str, y: &str| at(x, y);
    let pin = |component: &str, number: &str| pins[&(component.to_owned(), number.to_owned())];
    let sheet_id = state.schematic.sheets[0].id;
    let mut wires = Vec::new();
    let mut labels = Vec::new();
    let mut junctions = Vec::new();
    let mut wire = |vertices: Vec<Point>| {
        assert!(
            vertices
                .windows(2)
                .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
        );
        wires.push(Wire {
            width_um: None,
            color: Default::default(),
            id: Id::new_v4(),
            sheet_id,
            vertices,
        });
    };
    let mut label = |name: &str, position: Point| {
        labels.push(NetLabel {
            style: Default::default(),
            color: Default::default(),
            power: None,
            global: false,
            id: Id::new_v4(),
            sheet_id,
            position,
            name: name.into(),
        })
    };
    let mut junction = |position: Point| {
        junctions.push(eda_model::Junction {
            id: Id::new_v4(),
            sheet_id,
            position,
        })
    };
    // Input protection and regulator: physical left-to-right signal flow.
    wire(vec![pin("J1", "1"), pin("F1", "1")]);
    label("VIN12", p("27", "35"));
    wire(vec![pin("F1", "2"), pin("U1", "1")]);
    label("VIN_FUSED", p("52", "35"));
    for (x, target) in [
        ("65", pin("D1", "1")),
        ("80", pin("C1", "1")),
        ("70", pin("TP1", "1")),
    ] {
        wire(vec![p(x, "35"), target]);
        junction(p(x, "35"));
    }
    wire(vec![pin("U1", "3"), pin("J2", "1")]);
    label("+5V", p("108", "35"));
    for (x, target) in [
        ("115", pin("C2", "1")),
        ("150", pin("C3", "1")),
        ("135", pin("R1", "1")),
        ("130", pin("TP2", "1")),
    ] {
        wire(vec![p(x, "35"), target]);
        junction(p(x, "35"));
    }
    wire(vec![pin("R1", "2"), pin("D2", "2")]);
    label("LED_A", p("135", "89"));
    // The lower I/O block shares rails by named local stubs rather than long crossings.
    wire(vec![pin("TP4", "1"), pin("U2", "2")]);
    label("IO_IN", p("79", "125"));
    wire(vec![pin("J3", "3"), p("160", "127.54")]);
    label("IO_IN", p("160", "127.54"));
    wire(vec![
        pin("U2", "4"),
        p("155", "125"),
        p("155", "132.62"),
        pin("J3", "4"),
    ]);
    label("IO_OUT", p("120", "125"));
    wire(vec![pin("TP5", "1"), p("145", "125")]);
    junction(p("145", "125"));
    for (component, number, end, name) in [
        ("J1", "2", p("28", "42.62"), "GND"),
        ("D1", "2", p("65", "69"), "GND"),
        ("C1", "2", p("80", "69"), "GND"),
        ("U1", "2", p("95", "50"), "GND"),
        ("C2", "2", p("115", "69"), "GND"),
        ("C3", "2", p("150", "69"), "GND"),
        ("D2", "1", p("135", "114"), "GND"),
        ("J2", "2", p("160", "42.62"), "GND"),
        ("U2", "3", p("100", "139"), "GND"),
        ("J3", "2", p("160", "122.46"), "GND"),
        ("TP3", "1", p("65", "72"), "GND"),
        ("U2", "5", p("100", "110"), "+5V"),
        ("J3", "1", p("160", "117.38"), "+5V"),
    ] {
        wire(vec![pin(component, number), end]);
        label(name, end);
    }
    state.schematic.wires = wires;
    state.schematic.labels = labels;
    state.schematic.junctions = junctions;
    state.schematic.sheets[0].width = mm("200");
    state.schematic.sheets[0].height = mm("160");
}

/// Blank first-slice local project with the supported starter library.
pub fn empty_project(name: &str) -> ProjectState {
    let mut state = build_power_io(true);
    state.manifest.name = name.into();
    crate::connectivity::use_local_labels(&mut state.manifest);
    let hole_spacing = eda_model::Constraint {
        id: Id::new_v4(),
        scope_kind: "project".into(),
        scope_id: state.manifest.id,
        rule_id: "DRC_HOLE_CLEARANCE".into(),
        value: "0.25".into(),
        unit: "mm".into(),
    };
    state.manifest.constraints.push(hole_spacing.clone());
    state.pcb.applied_constraints.push(eda_model::Constraint {
        id: Id::new_v4(),
        ..hole_spacing
    });
    state.schematic.sheets[0].name = "Sheet1".into();
    state.schematic.sheets[0].width = mm("297");
    state.schematic.sheets[0].height = mm("210");
    state.schematic.components.clear();
    state.schematic.wires.clear();
    state.schematic.junctions.clear();
    state.schematic.labels.clear();
    state.schematic.bindings.clear();
    state.pcb.components.clear();
    state.pcb.pads.clear();
    state.pcb.nets.clear();
    state.pcb.tracks.clear();
    state.pcb.vias.clear();
    for reference in &mut state.manifest.documents {
        reference.path = match reference.kind {
            DocumentKind::Schematic => "Sheet1.cfsch",
            DocumentKind::Pcb => "PCB1.cfpcb",
            DocumentKind::SymbolLibrary => "symbols.cfschlib",
            DocumentKind::FootprintLibrary => "footprints.cfpcblib",
            DocumentKind::OutputJob => "fabrication.cfoutjob",
            DocumentKind::ActiveBom | DocumentKind::Drawing => continue,
        }
        .into();
    }
    state
}

/// A local PCB project with no documents, catalog or design defaults.
pub fn project_only(name: &str) -> ProjectState {
    let mut manifest = Manifest {
        attachments: Default::default(),
        display_order: Default::default(),
        addition_order: Default::default(),
        id: Id::new_v4(),
        name: name.into(),
        format_version: 1,
        revision: 0,
        documents: vec![],
        constraints: vec![],
        extensions: Default::default(),
        variant_groups: Default::default(),
        variants: Default::default(),
    };
    crate::connectivity::use_local_labels(&mut manifest);
    manifest.update_membership();
    ProjectState {
        manifest,
        schematic: Default::default(),
        pcb: Default::default(),
        symbols: Default::default(),
        footprints: Default::default(),
        active_bom: None,
        drawings: Default::default(),
        other_jobs: Default::default(),
        unavailable_jobs: Default::default(),
        output_job: Default::default(),
    }
}
