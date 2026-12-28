mod electrical;
pub mod lamination;
pub mod physical;
pub mod planning;
pub mod via;

use crate::geometry::{P, Shape, board_distance, copper, gap_position, separation};
use eda_model::units::parse_length;
use eda_model::{ElectricalType, Finding, Id, ProjectState, RuleSettings, Severity, Unit};
use std::collections::{HashMap, HashSet};

fn finding(rule_id: &str, document_id: Id, object_ids: Vec<Id>, explanation: String) -> Finding {
    Finding {
        foil: None,
        dimensions_pm: None,
        probe_rule: None,
        targets: vec![],
        rule_id: rule_id.into(),
        severity: Severity::Error,
        document_id,
        object_ids,
        position: None,
        measured: None,
        required: None,
        explanation,
    }
}

/// Projected input for explicit ERC and its matching Navigator index.
pub fn validation_view(state: &ProjectState) -> Option<ProjectState> {
    if !state
        .schematic
        .sheets
        .iter()
        .flat_map(|p| &p.masks)
        .any(|m| !m.collapsed)
    {
        return None;
    }
    let mut view = crate::channels::expanded(state).into_owned();
    crate::compile_mask::project(&mut view, None);
    Some(view)
}

/// Explicit Validate Project follows compile directives. Release, PCB,
/// library and other whole-design callers continue to use erc directly.
pub fn validate_circuit(state: &ProjectState) -> Vec<Finding> {
    let mut notes = Vec::new();
    for p in &state.schematic.sheets {
        if !p.directives.is_empty() {
            let scope = crate::directives::analyze(state);
            for d in &p.directives {
                if let Some(message) = scope.scopes.get(&d.id).and_then(|v| v.warning.clone()) {
                    let mut note = finding(
                        "ERC_DIRECTIVE",
                        state.schematic.file_id(p),
                        vec![d.id],
                        message,
                    );
                    note.severity = Severity::Warning;
                    note.position = Some(d.origin());
                    notes.push(note);
                }
            }
        }
        for mask in &p.masks {
            let mut note = finding(
                "ERC_COMPILE_MASK",
                state.schematic.file_id(p),
                vec![mask.id],
                format!(
                    "{} · Compile Mask {} · scoped validation only. Manufacturing checks always include the full design.",
                    p.name,
                    if mask.collapsed { "disabled" } else { "active" }
                ),
            );
            note.position = Some(mask.start);
            note.severity = Severity::Warning;
            notes.push(note);
        }
    }
    electrical::targets(state, &mut notes);
    if let Some(view) = validation_view(state) {
        if crate::compile_mask::changes_mode(state, &view) {
            notes.push(finding("ERC_MASK_SCOPE",state.schematic.id,vec![],"Mask changes automatic connectivity mode. Disable it or preserve the sheet hierarchy before validation.".into()));
        } else {
            notes.extend(erc(&view));
        }
    } else {
        notes.extend(erc(state));
    }
    #[cfg(feature = "rule-audit")]
    audit_results(state, "ERC", &notes, true);
    notes
}

pub fn erc(state: &ProjectState) -> Vec<Finding> {
    if let Err(e) = state
        .manifest
        .require(&[eda_model::DocumentKind::Schematic])
    {
        return vec![finding("MISSING_DOCUMENT", state.manifest.id, vec![], e)];
    }
    let mut findings = electrical::source(state);
    findings.extend(
        crate::connections::pin_groups(state)
            .1
            .into_iter()
            .map(|(id, msg)| finding("ERC_PIN_CONNECTIONS", state.schematic.id, vec![id], msg)),
    );

    let mut pairs = Vec::new();
    // Invalid source graphs cannot be expanded safely. Keep other source
    // diagnostics available even if a recursive edge is a repeated channel.
    let physical = if findings.iter().any(|f| f.rule_id == "ERC_SHEET_REFERENCE") {
        std::borrow::Cow::Borrowed(state)
    } else {
        crate::channels::expanded(state)
    };
    let state = physical.as_ref();
    let discrete: HashSet<_> = state
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.jumper)
        .map(|c| c.id)
        .collect();
    let document_id = state.schematic.id;

    let mut designators: HashMap<String, Id> = HashMap::new();
    let mut seen_packages = HashSet::new();
    for component in &state.schematic.components {
        if component
            .part_options
            .generic
            .as_ref()
            .is_some_and(|r| !r.reviewed)
        {
            findings.push(located(
                finding(
                    "ERC_GENERIC_COMPONENT",
                    document_id,
                    vec![component.id],
                    format!(
                        "{} needs generic value, package and pin review",
                        component.designator
                    ),
                ),
                component.position,
            ));
        }
        let key = component.designator.trim().to_lowercase();
        if key.is_empty() || key.ends_with('?') {
            findings.push(located(
                finding(
                    "ERC_UNANNOTATED",
                    document_id,
                    vec![component.id],
                    "Component needs a designator".into(),
                ),
                component.position,
            ));
        }
        if seen_packages.insert(component.physical_id())
            && !key.is_empty()
            && let Some(previous) = designators.insert(key, component.id)
        {
            findings.push(located(
                finding(
                    "ERC_DUPLICATE_DESIGNATOR",
                    document_id,
                    vec![previous, component.id],
                    format!("duplicate designator {}", component.designator),
                ),
                component.position,
            ));
        }
        let symbol = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == component.symbol_id);
        let footprint = component
            .footprint_id
            .and_then(|id| state.footprints.footprints.iter().find(|f| f.id == id));
        if !component.part_options.on_board() {
            continue;
        }
        if symbol.is_some_and(|s| s.simulation_only()) {
            findings.push(located(
                finding(
                    "ERC_VIRTUAL_COMPONENT",
                    document_id,
                    vec![component.id],
                    format!(
                        "{} · {}",
                        component.designator,
                        crate::simulation::virtual_parts::WARNING
                    ),
                ),
                component.position,
            ));
            continue;
        }
        if footprint.is_none() {
            findings.push(located(
                finding(
                    "ERC_MISSING_FOOTPRINT",
                    document_id,
                    vec![component.id],
                    format!("{} has no available footprint", component.designator),
                ),
                component.position,
            ));
            continue;
        }
        if let Some(symbol) = symbol {
            let mut used_pads = HashMap::new();
            for pin in &symbol.pins {
                let pads =
                    crate::eco::mapped_footprint_pads(state, component.id, pin.id, &pin.number);
                let pin_position = || {
                    let delta = crate::geometry::rotate(
                        pin.position,
                        component.rotation,
                        component.mirrored,
                    );
                    eda_model::Point::new(
                        component.position.x + delta.x,
                        component.position.y + delta.y,
                    )
                };
                for &pad in &pads {
                    if let Some(previous) = used_pads.insert(pad, pin.id)
                        && previous != pin.id
                    {
                        findings.push(located(
                            finding(
                                "ERC_UNMAPPED_PIN",
                                document_id,
                                vec![component.id, previous, pin.id, pad],
                                format!("{} pins share a footprint pad", component.designator),
                            ),
                            pin_position(),
                        ));
                    }
                }
                if pads.is_empty() {
                    findings.push(located(
                        finding(
                            "ERC_UNMAPPED_PIN",
                            document_id,
                            vec![component.id, pin.id],
                            format!(
                                "{} pin {} has no matching pad. Correct the footprint or pin mapping and revalidate before manufacture.",
                                component.designator, pin.number
                            ),
                        ),
                        pin_position(),
                    ));
                }
            }
        }
    }
    let mut checked = HashSet::new();
    for c in &state.schematic.components {
        if let Some(id) = c.package_id
            && checked.insert(id)
            && let Some(unit) = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .and_then(|s| s.unit)
        {
            let missing: Vec<_> = state
                .symbols
                .symbols
                .iter()
                .filter_map(|s| {
                    s.unit
                        .filter(|u| {
                            u.family == unit.family
                                && !s.pins.is_empty()
                                && u.style == 1
                                && !state.schematic.components.iter().any(|p| {
                                    p.package_id == Some(id)
                                        && state.symbols.symbols.iter().any(|other| {
                                            other.id == p.symbol_id && other.overlaps_unit(s)
                                        })
                                })
                        })
                        .map(|u| u.suffix())
                })
                .collect();
            if !missing.is_empty() {
                findings.push(located(
                    finding(
                        "ERC_UNUSED_SUBPART",
                        document_id,
                        vec![c.id],
                        format!("{} has unused parts {}", c.designator, missing.join(", ")),
                    ),
                    c.position,
                ));
            }
        }
    }
    let nets = crate::connectivity::compile_islands(state, true);
    electrical::names(state, &nets, &mut findings);
    electrical::directives(state, &nets, &mut findings);
    let sheets: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|part| (part.id, part.sheet_id))
        .collect();
    let pins: HashSet<_> = nets
        .iter()
        .flat_map(|net| &net.pins)
        .filter(|pin| !pin.hidden)
        .map(|pin| (sheets[&pin.component_id], pin.position))
        .collect();
    let wire_nets: HashMap<_, _> = nets
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.drawing_ids.iter().map(move |id| (*id, i)))
        .collect();
    let mut driven = HashSet::new();
    for label in &state.schematic.labels {
        if label.is_power_flag() {
            // Match after compilation so an annotation cannot solder a crossing.
            let mut attached: HashSet<_> = nets
                .iter()
                .enumerate()
                .filter(|(_, net)| {
                    net.pins.iter().any(|p| {
                        !p.hidden
                            && sheets[&p.component_id] == label.sheet_id
                            && p.position == label.position
                    })
                })
                .map(|(i, _)| i)
                .collect();
            for wire in &state.schematic.wires {
                if wire.sheet_id == label.sheet_id
                    && wire.vertices.windows(2).any(|pair| {
                        crate::connectivity::on_segment(label.position, pair[0], pair[1])
                    })
                    && let Some(&i) = wire_nets.get(&wire.id)
                {
                    attached.insert(i);
                }
            }
            if attached.len() == 1
                && !crate::connectivity::ambiguous_crossing(state, label.sheet_id, label.position)
            {
                driven.extend(attached);
            } else {
                findings.push(located(
                    finding(
                        "ERC_FLOATING_NET_LABEL",
                        document_id,
                        vec![label.id],
                        "Power flag needs an unambiguous wire or pin connection".into(),
                    ),
                    label.position,
                ));
            }
            continue;
        }
        if crate::bus::label(state, label) {
            continue;
        }
        let attached = pins.contains(&(label.sheet_id, label.position))
            || state.schematic.wires.iter().any(|wire| {
                wire.sheet_id == label.sheet_id
                    && wire.vertices.windows(2).any(|pair| {
                        crate::connectivity::on_segment(label.position, pair[0], pair[1])
                    })
            });
        if !attached {
            let mut item = finding(
                "ERC_FLOATING_NET_LABEL",
                document_id,
                vec![label.id],
                format!(
                    "{} {} has no wire or pin at its anchor",
                    label.kind(),
                    label.name
                ),
            );
            item.position = Some(label.position);
            findings.push(item);
        }
    }
    let labels: HashMap<_, _> = state.schematic.labels.iter().map(|l| (l.id, l)).collect();
    let owners = electrical::PinOwners::new(state);
    let physical: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c.physical_id()))
        .collect();
    let intentional: HashSet<_> = state
        .schematic
        .components
        .iter()
        .flat_map(|c| {
            c.part_options
                .no_connect
                .iter()
                .map(move |number| (c.id, number.as_str()))
        })
        .collect();
    let wires: HashMap<_, _> = state.schematic.wires.iter().map(|w| (w.id, w)).collect();
    let terminals: HashSet<_> = state
        .schematic
        .sheets
        .iter()
        .flat_map(|s| {
            s.ports
                .iter()
                .chain(s.symbols.iter().flat_map(|sym| &sym.entries))
        })
        .map(|t| t.id)
        .collect();
    for (net_index, net) in nets.into_iter().enumerate() {
        let has_terminal = net.drawing_ids.iter().any(|id| terminals.contains(id));
        if net.pins.is_empty() && !has_terminal {
            for wire in net.drawing_ids.iter().filter_map(|id| wires.get(id)) {
                if let Some(&at) = wire.vertices.first() {
                    findings.push(located(
                        finding(
                            "ERC_FLOATING_WIRE",
                            document_id,
                            vec![wire.id],
                            "Wire network has no pin or sheet terminal".into(),
                        ),
                        at,
                    ));
                }
            }
        }
        // Distinguish multiple drawings of a shared package pin from distinct contacts.
        let mut unique = HashSet::new();
        let contacts: Vec<_> = net
            .pins
            .iter()
            .filter(|p| unique.insert((physical[&p.component_id], &p.number)))
            .collect();
        if !has_terminal
            && let [p] = contacts.as_slice()
            && !discrete.contains(&p.component_id)
            && !p.hidden
            && p.electrical_type != ElectricalType::NoConnect
            && !intentional.contains(&(p.component_id, p.number.as_str()))
        {
            if let Some(severity) =
                crate::reporting::unconnected(&state.manifest, p.electrical_type)
                    .0
                    .severity()
            {
                let mut item = located(
                    finding(
                        "ERC_PIN_CONFLICT",
                        document_id,
                        vec![p.component_id, p.symbol_pin_id],
                        format!(
                            "Connection Matrix · {:?} pin {} × Unconnected",
                            p.electrical_type, p.number
                        ),
                    ),
                    p.position,
                );
                item.severity = severity;
                pairs.push(item);
            }
            if net.wired || !net.names.is_empty() {
                findings.push(located(
                    finding(
                        "ERC_SINGLE_PIN_NET",
                        document_id,
                        vec![p.component_id, p.symbol_pin_id],
                        format!("Pin {} is the only contact on this net", p.number),
                    ),
                    p.position,
                ));
            } else if !p.required
                && matches!(
                    p.electrical_type,
                    ElectricalType::Input | ElectricalType::PowerInput
                )
            {
                findings.push(located(
                    finding(
                        "ERC_FLOATING_INPUT",
                        document_id,
                        vec![p.component_id, p.symbol_pin_id],
                        format!("Input {} is floating", p.number),
                    ),
                    p.position,
                ));
            }
        }
        if !has_terminal
            && !driven.contains(&net_index)
            && (contacts.len() > 1
                || matches!(contacts.as_slice(),[p] if
                !p.hidden && (net.wired || !net.names.is_empty()
                    || state.manifest.exact_names() && p.electrical_type==ElectricalType::PowerInput)
                && matches!(p.electrical_type,ElectricalType::Input|ElectricalType::PowerInput)
                && !intentional.contains(&(p.component_id,p.number.as_str()))))
            && contacts.iter().all(|p| {
                matches!(
                    p.electrical_type,
                    ElectricalType::Input
                        | ElectricalType::PowerInput
                        | ElectricalType::Passive
                        | ElectricalType::Free
                        | ElectricalType::Unspecified
                )
            })
        {
            let mut undriven = located(
                finding(
                    "ERC_UNDRIVEN_NET",
                    document_id,
                    contacts.iter().map(|p| p.component_id).collect(),
                    "No explicit source on net. Check external or passive drive".into(),
                ),
                contacts[0].position,
            );
            undriven.targets = contacts.iter().map(|p| owners.target(p)).collect();
            findings.push(undriven);
        }

        if net.implicit_supplies.len() > 1 {
            let supplies = contacts
                .iter()
                .copied()
                .filter(|p| p.hidden && p.electrical_type == ElectricalType::PowerInput)
                .collect::<Vec<_>>();
            if let Some(p) = supplies.first() {
                let mut conflict = located(
                    finding(
                        "ERC_MULTIPLE_NET_NAMES",
                        document_id,
                        supplies.iter().map(|p| p.component_id).collect(),
                        format!(
                            "Connected hidden supplies: {}",
                            net.implicit_supplies.join(", ")
                        ),
                    ),
                    p.position,
                );
                conflict.targets = supplies.iter().map(|p| owners.target(p)).collect();
                findings.push(conflict);
            }
        }
        if net.names.len() > 1 {
            let mut members: Vec<_> = net
                .drawing_ids
                .iter()
                .filter_map(|id| labels.get(id).copied())
                .collect();
            members.sort_by_key(|l| (l.name.to_lowercase(), l.id));
            if let Some(first) = members.first() {
                findings.push(located(
                    finding(
                        "ERC_MULTIPLE_NET_NAMES",
                        document_id,
                        members.iter().map(|l| l.id).collect(),
                        format!("Net has multiple names: {}", net.names.join(", ")),
                    ),
                    first.position,
                ));
            }
        }

        electrical::connections(state, &net, &owners, &mut pairs);
        for pin in &net.pins {
            if (pin.electrical_type == ElectricalType::NoConnect
                || intentional.contains(&(pin.component_id, pin.number.as_str())))
                && (net.wired || has_terminal || !net.names.is_empty() || contacts.len() > 1)
            {
                findings.push(located(
                    finding(
                        "ERC_NO_CONNECT_WIRED",
                        document_id,
                        vec![pin.component_id, pin.symbol_pin_id],
                        format!(
                            "Pin {} is marked no connect but has a connection",
                            pin.number
                        ),
                    ),
                    pin.position,
                ));
            }
        }
        let mut seen_contacts = HashSet::new();
        let mut contacts = net
            .pins
            .iter()
            .filter(|p| !p.hidden && seen_contacts.insert((physical[&p.component_id], &p.number)));
        if net.names.is_empty()
            && !net.wired
            && let Some(pin) = contacts.next()
            && contacts.next().is_none()
            && pin.required
            && !discrete.contains(&pin.component_id)
            && !intentional.contains(&(pin.component_id, pin.number.as_str()))
            && pin.electrical_type != ElectricalType::NoConnect
        {
            findings.push(located(
                finding(
                    "ERC_REQUIRED_PIN_UNCONNECTED",
                    document_id,
                    vec![pin.component_id, pin.symbol_pin_id],
                    {
                        let c = state
                            .schematic
                            .components
                            .iter()
                            .find(|c| c.id == pin.component_id)
                            .unwrap();
                        let label = state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| s.id == c.symbol_id)
                            .map_or_else(
                                || c.designator.clone(),
                                |s| s.part_designator(&c.designator),
                            );
                        format!("{label} pin {} is unconnected", pin.number)
                    },
                ),
                pin.position,
            ));
        }
    }
    for sheet in &state.schematic.sheets {
        for group in std::iter::once(&sheet.ports).chain(sheet.symbols.iter().map(|s| &s.entries)) {
            let mut names = HashMap::new();
            for t in group {
                if let Some(prev) = names.insert(state.manifest.signal_key(&t.name), t.id)
                    && !(state.manifest.exact_names() && sheet.repeated_bus_port(t))
                {
                    findings.push(located(
                        finding(
                            "ERC_DUPLICATE_TERMINAL",
                            state.schematic.file_id(sheet),
                            vec![prev, t.id],
                            format!("Duplicate sheet terminal {}", t.name),
                        ),
                        t.position,
                    ));
                }
            }
        }
    }
    findings.extend(crate::hierarchy::interface_findings(state));
    for (sheet, id, p, order, msg) in crate::bus::analyze(state).errors {
        let doc = state
            .schematic
            .sheets
            .iter()
            .find(|v| v.id == sheet)
            .map_or(document_id, |v| state.schematic.file_id(v));
        findings.push(located(
            finding(
                if order { "ERC_BUS_ORDER" } else { "ERC_BUS" },
                doc,
                vec![id],
                msg,
            ),
            p,
        ));
    }
    findings.retain_mut(|f| {
        if let Some(severity) = crate::reporting::mode(&state.manifest, &f.rule_id).severity() {
            f.severity = severity;
            true
        } else {
            false
        }
    });
    findings.extend(pairs);
    electrical::targets(state, &mut findings);
    findings.sort_by(|a, b| {
        a.rule_id
            .cmp(&b.rule_id)
            .then(a.document_id.cmp(&b.document_id))
            .then(a.object_ids.cmp(&b.object_ids))
            .then(a.explanation.cmp(&b.explanation))
    });
    #[cfg(feature = "rule-audit")]
    audit_results(state, "ERC", &findings, false);
    findings
}

fn located(mut finding: Finding, point: eda_model::Point) -> Finding {
    finding.position = Some(point);
    finding
}

fn measured_finding(
    rule_id: &str,
    document_id: Id,
    object_ids: Vec<Id>,
    measured: f64,
    required: i64,
    explanation: &str,
) -> Finding {
    let mut result = finding(rule_id, document_id, object_ids, explanation.into());
    result.measured = Some(measured.round() as i64);
    result.required = Some(required);
    result
}

pub fn constraints(state: &ProjectState) -> RuleSettings {
    let mut settings = project_constraints(state);
    physical::apply_profile(&state.pcb, &mut settings);
    settings
}
fn project_constraints(state: &ProjectState) -> RuleSettings {
    let mut settings = RuleSettings::default();
    if let Some(r) = &state.pcb.board.pours.imported_rules {
        settings.copper_clearance = r.clearance;
        settings.board_edge_clearance = r.edge;
        settings.drill_copper_clearance = r.hole;
    }
    for constraint in &state.pcb.applied_constraints {
        if constraint.scope_kind != "project" {
            continue;
        }
        let unit = match constraint.unit.as_str() {
            "mm" => Unit::Millimeter,
            "mil" => Unit::Mil,
            _ => continue,
        };
        let Ok(value) = parse_length(&constraint.value, unit) else {
            continue;
        };
        match constraint.rule_id.as_str() {
            "VIA_DIAMETER_MIN" => settings.via_diameter[0] = Some(value),
            "VIA_DIAMETER_PREFERRED" => settings.via_diameter[1] = Some(value),
            "VIA_DIAMETER_MAX" => settings.via_diameter[2] = Some(value),
            "VIA_DRILL_MIN" => settings.via_drill[0] = Some(value),
            "VIA_DRILL_PREFERRED" => settings.via_drill[1] = Some(value),
            "VIA_DRILL_MAX" => settings.via_drill[2] = Some(value),
            "DRC_CLEARANCE" => settings.copper_clearance = value,
            "DRC_TRACK_WIDTH" => settings.default_track_width = value,
            "TRACK_WIDTH_PREFERRED" => settings.preferred_track_width = Some(value),
            "DRC_TRACK_WIDTH_MAX" => settings.maximum_track_width = Some(value),
            "DRC_DRILL_COPPER" => settings.drill_copper_clearance = value,
            "DRC_BOARD_EDGE" => settings.board_edge_clearance = value,
            "DRC_ANNULAR_RING" => settings.annular_ring = Some(value),
            "DRC_MIN_HOLE_SIZE" => settings.minimum_hole = Some(value),
            "DRC_MAX_HOLE_SIZE" => settings.maximum_hole = Some(value),
            "MASK_EXPANSION_TOP" => settings.top_mask_expansion = Some(value),
            "MASK_EXPANSION_BOTTOM" => settings.bottom_mask_expansion = Some(value),
            "PASTE_EXPANSION_TOP" => settings.top_paste_expansion = Some(value),
            "PASTE_EXPANSION_BOTTOM" => settings.bottom_paste_expansion = Some(value),
            "DRC_SILK_MASK" => settings.silk_mask_clearance = Some(value),
            "DRC_SILK_CLEARANCE" => settings.silk_clearance = Some(value),
            "DRC_SILK_TEXT_WIDTH" => settings.silk_text_width = Some(value),
            "DRC_MASK_SLIVER" => settings.mask_sliver = Some(value),
            "DRC_NET_ANTENNAE" if value >= 0 => settings.antenna_tolerance = value,
            "DRC_HOLE_CLEARANCE" => settings.hole_clearance = Some(value),
            _ => {}
        }
    }
    settings
}

pub fn applied_widths(s: &ProjectState, id: Id, base: &RuleSettings) -> [Option<i64>; 3] {
    applied_on(s, id, base, None)
}
pub fn applied_on(
    s: &ProjectState,
    id: Id,
    base: &RuleSettings,
    layer: Option<eda_model::Layer>,
) -> [Option<i64>; 3] {
    let rows = &s.pcb.applied_constraints;
    let project = crate::requirements::project_cells(rows, layer);
    let mut values = [
        Some(route_width(s, id, base)),
        base.preferred_track_width,
        base.maximum_track_width,
    ];
    if s.manifest.managed().is_some() {
        let name = s
            .pcb
            .nets
            .iter()
            .find(|n| n.id == id)
            .map_or("", |n| n.name.as_str());
        values[0] = Some(crate::requirements::inherited_minimum(
            s,
            name,
            project[0].as_ref().map(|v| v.0),
        ));
        for i in 1..3 {
            if let Some((v, _)) = project[i] {
                values[i] = Some(v);
            }
        }
    } else if let Some(imported) = &s.pcb.board.pours.imported_rules
        && project[0].is_none()
    {
        values[0] = Some(imported.min_track);
    }
    if let Ok(cells) = crate::requirements::scoped_on(rows, id, layer) {
        for (cell, source) in values.iter_mut().zip(cells) {
            if let Some((v, _)) = source {
                *cell = Some(v);
            }
        }
    }
    values
}

pub fn route_width(state: &ProjectState, net_id: Id, rules: &RuleSettings) -> i64 {
    if let Ok(cells) = crate::requirements::scoped(&state.pcb.applied_constraints, net_id)
        && let Some((v, _)) = cells[0]
    {
        return v;
    }
    let name = state
        .pcb
        .nets
        .iter()
        .find(|n| n.id == net_id)
        .map_or("", |n| n.name.as_str());
    let explicit = state
        .pcb
        .applied_constraints
        .iter()
        .any(|c| c.rule_id == "DRC_TRACK_WIDTH" && c.scope_kind == "project");
    if state.manifest.managed().is_some() {
        return crate::requirements::inherited_minimum(
            state,
            name,
            explicit.then_some(rules.default_track_width),
        );
    }
    if matches!(name, "VIN12" | "VIN_FUSED" | "+5V") {
        rules.power_track_width
    } else {
        rules.default_track_width
    }
}

/// Advisory during manual routing. The full DRC also checks drills and connectivity.
pub fn route_preview_warning(
    state: &ProjectState,
    net: Id,
    layer: eda_model::Layer,
    width: i64,
    start: eda_model::Point,
    bends: &[eda_model::Point],
) -> Option<&'static str> {
    let mask = layer.bit();
    let plan = &state.pcb.board.routing.planning;
    if !plan.permits_layer(net, layer) {
        return Some("Track on forbidden layer");
    }
    let rules = physical::candidate_settings(state, net, mask);
    if width < rules.default_track_width || rules.maximum_track_width.is_some_and(|m| width > m) {
        return Some("Outside routing width limits");
    }
    if let Some(limit) = plan.min_angle_deg
        && board_rules::preview(
            state,
            eda_model::Track {
                width_nm: None,
                id: Id::nil(),
                locked: false,
                net_id: net,
                layer,
                width,
                vertices: std::iter::once(start)
                    .chain(bends.iter().copied())
                    .collect(),
            },
            limit,
        )
    {
        return Some("Below minimum track angle");
    }
    let outline: Vec<_> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    if plan.nets.get(&net).is_some_and(|i| i.max_stub_um.is_some()) {
        let candidate = eda_model::Track {
            width_nm: None,
            id: Id::nil(),
            net_id: net,
            layer,
            width,
            vertices: std::iter::once(start)
                .chain(bends.iter().copied())
                .collect(),
            locked: false,
        };
        let mut issues = vec![];
        board_rules::stubs(
            state,
            Some(&HashSet::from([Id::nil()])),
            Some(&candidate),
            &mut issues,
        );
        if !issues.is_empty() {
            return Some("Daisy-chain stub exceeds maximum");
        }
    }
    let shapes = copper(state);
    let art = crate::artwork::placed(state);
    let mut from = start;
    for &to in bends {
        let track = Shape::Capsule(from.into(), to.into(), width as f64 / 2.0);
        if crate::keepout::blocks_track(state, track, mask) {
            return Some("Track keepout");
        }
        if !crate::board_shape::edge(state, &outline, track).clears(rules.board_edge_clearance) {
            return Some("Board edge clearance");
        }
        let candidate = crate::geometry::Copper {
            object_id: Id::nil(),
            net_id: Some(net),
            layers: mask,
            shape: track,
            drill: None,
            clearance: 0,
        };
        if physical::blocked_by_art(&state.pcb, candidate, &art, rules.copper_clearance) {
            return Some("Copper clearance");
        }
        if shapes.iter().any(|other| {
            if other.physical_layers(state) & mask == 0
                || (other.net_id == Some(net) && !other.forbids(state, mask))
            {
                return false;
            }
            if let Some((center, radius)) = other.drill
                && physical::violates_clearance(
                    separation(track, art.bore(other.object_id, center, radius)),
                    rules.drill_copper_clearance,
                )
            {
                return true;
            }
            if other.layers & mask == 0 {
                return false;
            }
            let required = physical::exact_gap(
                &state.pcb,
                Some(net),
                other.net_id,
                mask,
                rules.copper_clearance.max(other.clearance),
                || [physical::TRACK, physical::kind(&state.pcb, other)],
            );
            physical::violates_limit(
                &state.pcb,
                separation(track, crate::geometry::measured_copper(&state.pcb, other)),
                required,
            )
        }) {
            return Some("Copper clearance");
        }
        from = to;
    }
    None
}

mod antennas;
mod incomplete;

/// Online Net Antennae uses the batch detector without running unrelated rules.
pub fn net_antennae(state: &ProjectState) -> Vec<Finding> {
    let shapes = copper(state);
    let via_ids = state.pcb.via_ids().collect();
    let tolerance = constraints(state).antenna_tolerance;
    let mut findings = Vec::new();
    let mut by_net = HashMap::new();
    for c in &shapes {
        if let Some(id) = c.net_id {
            by_net.entry(id).or_insert_with(Vec::new).push(c);
        }
    }
    for net in &state.pcb.nets {
        if let Some(members) = by_net.get(&net.id) {
            antennas::check(state, net, members, &via_ids, tolerance, &mut findings);
        }
    }
    findings.sort_by(|a, b| a.object_ids.cmp(&b.object_ids));
    findings
}
pub use antennas::antenna_delete_preserves_connections;
mod board_rules;
mod surface;
pub(crate) use surface::check_plotted_paste;

pub(crate) fn line_joints(state: &ProjectState) -> HashSet<(Id, Id)> {
    let lines: HashMap<_, _> = state
        .pcb
        .board
        .primitives
        .iter()
        .map(|p| (p.id, p))
        .collect();
    let mut joints = HashSet::new();
    for line in lines.values() {
        if let Some(previous) = line.joined_from.and_then(|id| lines.get(&id))
            && line.joined_to(previous)
        {
            joints.insert((line.id, previous.id));
            joints.insert((previous.id, line.id));
        }
    }
    joints
}

fn copper_edge_finding(
    doc: Id,
    id: Id,
    edge: crate::board_shape::Edge,
    required: i64,
    at: eda_model::Point,
) -> Finding {
    use crate::board_shape::Edge;
    let message = match edge {
        Edge::Inside(..) => "copper is too close to the board edge",
        Edge::Outside => "Copper is outside the board or inside a cutout",
        Edge::Crossing => "Copper crosses the board outline or a cutout",
    };
    let mut issue = finding("DRC_BOARD_EDGE", doc, vec![id], message.into());
    if let Edge::Inside(gap, _) = edge {
        issue.measured = Some(gap.round() as i64);
    }
    issue.required = Some(required);
    located(issue, at)
}

fn explain_clearance(
    finding: &mut Finding,
    pcb: &eda_model::Pcb,
    gap: f64,
    limit: eda_model::Microns,
    rule: Option<usize>,
) {
    if physical::precise_limit(pcb, (limit, rule)) {
        finding.dimensions_pm = Some([(gap * 2540.).round() as i64, limit.nm() as i64 * 1000]);
        finding.explanation.push_str(&format!(
            " · {:.6} mm vs {} mm",
            gap * 0.00000254,
            limit.mm()
        ));
    }
    physical::explain(finding, pcb, rule);
}

pub fn drc(state: &ProjectState) -> Vec<Finding> {
    if let Err(e) = state.manifest.require(&[eda_model::DocumentKind::Pcb]) {
        return vec![finding("MISSING_DOCUMENT", state.manifest.id, vec![], e)];
    }
    let document_id = state.pcb.id;
    let rules = constraints(state);
    let shapes = copper(state);
    let outline: Vec<P> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    let lettering: HashSet<_> = state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|p| p.copper_text() || p.mark.is_some())
        .map(|p| p.id)
        .collect();
    let track_ids: HashSet<_> = state.pcb.tracks.iter().map(|track| track.id).collect();
    let via_ids: HashSet<_> = state.pcb.via_ids().collect();
    let measured = shapes
        .iter()
        .map(|c| crate::geometry::measured_copper(&state.pcb, c))
        .collect::<Vec<_>>();
    let board = physical::board_minima(&state.pcb);
    let edge_limit = board
        .and_then(|b| b.edge)
        .filter(|v| v.native() == rules.board_edge_clearance);
    let drill_limit = board
        .and_then(|b| b.hole)
        .filter(|v| v.native() == rules.drill_copper_clearance);
    let largest_override = physical::max_gap(&state.pcb);
    let search_gap = rules.copper_clearance.max(largest_override);
    let mut findings = surface::findings(state, &rules, &shapes);
    for (&id, issue) in &state.pcb.board.drops.unresolved {
        findings.push(finding(
            "DRC_TEARDROP_HOST",
            document_id,
            vec![id],
            issue.clone(),
        ));
    }
    findings.extend(
        crate::connections::board_groups(state)
            .1
            .into_iter()
            .map(|(id, msg)| finding("DRC_PAD_CONNECTIONS", document_id, vec![id], msg)),
    );
    if let Err((rule, reason)) = crate::requirements::board_conflict(state) {
        findings.push(finding(
            rule,
            document_id,
            vec![state.pcb.board.id],
            format!("Repair PCB rules before routing · {reason}"),
        ));
    }
    if !state.pcb.board.valid_profiles() {
        findings.push(finding(
            "DRC_BOARD_EDGE",
            document_id,
            vec![state.pcb.board.id],
            "Invalid or intersecting board profiles".into(),
        ));
    }
    board_rules::batch(state, &shapes, &mut findings);
    let signal_finding =
        |rule: &str, mut ids: Vec<Id>, message: String, dimensions: Option<[i64; 2]>| {
            if dimensions.is_some() {
                ids.sort_by_key(|id| !track_ids.contains(id));
            }
            let mut hit = finding(rule, document_id, ids, message);
            if let Some([actual, required]) = dimensions {
                hit.dimensions_pm = dimensions;
                hit.measured = Some((actual + 1270) / 2540);
                hit.required = Some((required + 1270) / 2540);
                hit.position = state
                    .pcb
                    .tracks
                    .iter()
                    .find(|t| Some(&t.id) == hit.object_ids.first())
                    .and_then(|t| t.vertices.first().copied());
            }
            hit
        };
    for row in crate::signals::timing::reports(state) {
        for msg in row.issues {
            let dimensions = row
                .length_problem
                .as_ref()
                .filter(|(m, _)| *m == msg)
                .map(|(_, d)| *d);
            findings.push(signal_finding(
                "DRC_HIGH_SPEED",
                row.objects.clone(),
                format!("{} · {msg}", row.name),
                dimensions,
            ));
        }
    }
    for issue in crate::signals::issues(state) {
        findings.push(signal_finding(
            "DRC_DIFFERENTIAL_PAIR",
            issue.objects,
            issue.message,
            issue.dimensions,
        ));
    }
    for (ids, msg) in crate::placement::issues(state) {
        findings.push(finding("DRC_PLACEMENT", document_id, ids, msg));
    }
    let art = crate::artwork::placed(state);
    let measured_bore = |object: &crate::geometry::Copper, center, radius| {
        crate::geometry::measured_copper(
            &state.pcb,
            &crate::geometry::Copper {
                shape: art.bore(object.object_id, center, radius),
                ..*object
            },
        )
    };
    for conflict in crate::pours::clearance_errors(state, &shapes, &rules, &art) {
        findings.push(located(
            finding(
                "DRC_POLYGON_CLEARANCE",
                document_id,
                std::iter::once(conflict.polygon)
                    .chain(conflict.contact)
                    .collect(),
                if conflict.contact.is_some() {
                    "Poured copper touches foreign copper · possible short".into()
                } else {
                    "Poured copper violates foreign-net clearance".into()
                },
            ),
            conflict.at,
        ));
    }
    let owners: HashMap<_, _> = state
        .pcb
        .pads
        .iter()
        .map(|p| (p.id, p.component_id))
        .collect();

    let holes = crate::geometry::bore_obstacles(state, rules.drill_copper_clearance);
    let mut reported = HashSet::new();
    // Group by owner first so a detailed graphic never compares its own
    // triangles with one another. Use the X extent to reject distant marks.
    let mut regions_by_owner = HashMap::new();
    for r in art
        .regions
        .iter()
        .filter(|r| !r.legend && !r.points.is_empty())
    {
        let left = r.points.iter().map(|p| p.x).min().unwrap() - r.width / 2;
        let right = r.points.iter().map(|p| p.x).max().unwrap() + r.width / 2;
        regions_by_owner
            .entry((r.id, r.bit))
            .or_insert_with(Vec::new)
            .push((left, right, r));
    }
    for group in regions_by_owner.values_mut() {
        group.sort_by_key(|v| v.0);
    }
    for region in art
        .regions
        .iter()
        .filter(|r| !r.legend && !r.points.is_empty())
    {
        let poly: Vec<P> = region.points.iter().copied().map(Into::into).collect();

        let distance = |shape| region.distance(&poly, shape);
        {
            let at = region.points[0];
            let cut_inside = region.filled
                && state
                    .pcb
                    .board
                    .primitives
                    .iter()
                    .filter(|o| o.cut())
                    .any(|o| crate::geometry::inside_polygon(o.points[0].into(), &poly));
            if region.filled && region.width == 0 && poly.len() >= 3 {
                let (edge, at) = crate::board_shape::area_edge(state, &outline, &poly);
                if !edge.clears(rules.board_edge_clearance)
                    && reported.insert((region.id, state.pcb.board.id))
                {
                    findings.push(copper_edge_finding(
                        document_id,
                        region.id,
                        edge,
                        rules.board_edge_clearance,
                        at,
                    ));
                }
            } else if (cut_inside
                || region.edges(&poly).any(|edge| {
                    if region.width > 0 {
                        return !crate::board_shape::edge(state, &outline, edge)
                            .clears(rules.board_edge_clearance);
                    }
                    // A filled graphic has zero-width contour segments. Retain
                    // the conservative boundary check on the full segment.
                    let (inside, d) = board_distance(edge, &outline);
                    !inside
                        || d.min(crate::board_shape::cut_gap(state, edge))
                            < rules.board_edge_clearance.max(1) as f64
                }))
                && reported.insert((region.id, state.pcb.board.id))
            {
                findings.push(located(
                    finding(
                        "DRC_BOARD_EDGE",
                        document_id,
                        vec![region.id],
                        "Copper graphic crosses the board edge or its clearance".into(),
                    ),
                    at,
                ));
            }
            for h in &holes {
                let gap = distance(h.shape);
                if gap < h.required as f64 && reported.insert((region.id, h.id)) {
                    findings.push(located(
                        measured_finding(
                            "DRC_DRILL_COPPER",
                            document_id,
                            vec![region.id, h.id],
                            gap,
                            h.required,
                            "Copper graphic too close to mounting hole",
                        ),
                        at,
                    ));
                }
            }
            let left =
                region.points.iter().map(|p| p.x).min().unwrap() - search_gap - region.width / 2;
            let right =
                region.points.iter().map(|p| p.x).max().unwrap() + search_gap + region.width / 2;
            for r in regions_by_owner
                .iter()
                .filter(|&(&(id, bit), _)| bit == region.bit && id < region.id)
                .flat_map(|(_, v)| {
                    v.iter()
                        .take_while(|r| r.0 <= right)
                        .filter(|r| r.1 >= left)
                        .map(|r| r.2)
                })
            {
                if (region.net.is_some() && region.net == r.net)
                    || reported.contains(&(region.id, r.id))
                {
                    continue;
                }
                let other: Vec<P> = r.points.iter().copied().map(Into::into).collect();
                let gap = if r.filled && crate::geometry::inside_polygon(at.into(), &other) {
                    0.
                } else {
                    r.edges(&other).map(distance).fold(f64::INFINITY, f64::min)
                };
                let (required, source) = physical::exact_gap(
                    &state.pcb,
                    region.net,
                    r.net,
                    region.bit,
                    rules
                        .copper_clearance
                        .max(region.clearance())
                        .max(r.clearance()),
                    || [region.kind(), r.kind()],
                );
                if physical::violates_limit(&state.pcb, gap, (required, source)) {
                    reported.insert((region.id, r.id));
                    findings.push(located(
                        measured_finding(
                            "DRC_CLEARANCE",
                            document_id,
                            vec![region.id, r.id],
                            gap,
                            required.native(),
                            if gap == 0.
                                && (region.pad_clearance.is_some() || r.pad_clearance.is_some())
                                && (region.net.is_none() || r.net.is_none())
                            {
                                "Short involving an unassigned pad"
                            } else if gap == 0. && region.net.is_some() && r.net.is_some() {
                                "Short between copper regions on different nets"
                            } else {
                                "Copper region clearance"
                            },
                        ),
                        at,
                    ));
                    explain_clearance(
                        findings.last_mut().unwrap(),
                        &state.pcb,
                        gap,
                        required,
                        source,
                    );
                }
            }
        }
        for other in shapes.iter().filter(|c| {
            c.physical_layers(state) & region.bit != 0
                && c.object_id != region.id
                && (region.net.is_none() || c.net_id != region.net || c.forbids(state, region.bit))
        }) {
            if let Some((center, radius)) = other.drill
                && distance(art.bore(other.object_id, center, radius))
                    < rules.drill_copper_clearance as f64
                && reported.insert((other.object_id, region.id))
            {
                findings.push(located(
                    finding(
                        "DRC_DRILL_COPPER",
                        document_id,
                        vec![region.id, other.object_id],
                        "Drill too close to copper graphic".into(),
                    ),
                    other.shape.center(),
                ));
            }
            if other.layers & region.bit == 0 {
                continue;
            }
            let gap = distance(crate::geometry::measured_copper(&state.pcb, other));
            let (required, source) = physical::exact_gap(
                &state.pcb,
                region.net,
                other.net_id,
                region.bit,
                rules
                    .copper_clearance
                    .max(other.clearance)
                    .max(region.clearance()),
                || [region.kind(), physical::kind(&state.pcb, other)],
            );
            if physical::violates_limit(&state.pcb, gap, (required, source))
                && reported.insert((region.id, other.object_id))
            {
                findings.push(located(
                    measured_finding(
                        "DRC_CLEARANCE",
                        document_id,
                        vec![region.id, other.object_id],
                        gap,
                        required.native(),
                        if gap == 0.
                            && region.pad_clearance.is_some()
                            && (region.net.is_none() || other.net_id.is_none())
                        {
                            "Short involving an unassigned pad"
                        } else if gap == 0. && region.net.is_some() && other.net_id.is_some() {
                            "Short between a copper region and a different net"
                        } else {
                            "Copper region clearance"
                        },
                    ),
                    other.shape.center(),
                ));
                explain_clearance(
                    findings.last_mut().unwrap(),
                    &state.pcb,
                    gap,
                    required,
                    source,
                );
            }
        }
    }
    findings.extend(crate::keepout::violations(state, &shapes).into_iter().map(
        |(owner, id, at)| {
            let board = state.pcb.board.primitives.iter().any(|o| o.id == owner);
            located(
                finding(
                    if board {
                        "DRC_BOARD_KEEPOUT"
                    } else {
                        "DRC_FOOTPRINT_KEEPOUT"
                    },
                    document_id,
                    vec![owner, id],
                    if board {
                        "Object enters a restricted board area".into()
                    } else {
                        "Object enters a restricted footprint region".into()
                    },
                ),
                at,
            )
        },
    ));
    if state.pcb.pads.iter().any(|p| p.testpoints.contains(&true))
        || state.pcb.vias.iter().any(|p| p.testpoints.contains(&true))
        || state
            .pcb
            .applied_constraints
            .iter()
            .any(|c| c.rule_id.starts_with("TESTPOINT_"))
    {
        let sites = crate::testpoints::sites(state);
        for stage in [
            crate::testpoints::Stage::Fabrication,
            crate::testpoints::Stage::Assembly,
        ] {
            let counts = crate::testpoints::coverage(&sites, stage);
            for net in &state.pcb.nets {
                let Some(required) = crate::probe_rules::usage(state, stage, net.id) else {
                    continue;
                };
                let valid = counts.get(&net.id).map_or(0, |c| c.valid);
                if valid < usize::from(required) {
                    let at = counts.get(&net.id).and_then(|c| c.first);
                    let mut hit = finding(
                        "DRC_TESTPOINT_USAGE",
                        document_id,
                        at.map_or_else(|| vec![net.id], |(id, _)| vec![id, net.id]),
                        format!(
                            "{stage:?} testpoints on {}: {valid} accessible sites, {required} required",
                            net.name
                        ),
                    );
                    hit.probe_rule = Some(stage.usage_key().into());
                    hit.position = at.map(|(_, p)| p);
                    findings.push(hit);
                }
            }
        }
        for site in sites {
            for (index, reason) in site.reason.iter().enumerate() {
                if site.assigned[index]
                    && let Some(reason) = reason
                {
                    let mut hit = finding(
                        "DRC_TESTPOINT_ACCESS",
                        document_id,
                        vec![site.id],
                        format!(
                            "{} {} testpoint on {}: {reason}",
                            if index < 2 { "Fabrication" } else { "Assembly" },
                            if index % 2 == 0 { "top" } else { "bottom" },
                            site.name
                        ),
                    );
                    let stage = if index < 2 {
                        crate::testpoints::Stage::Fabrication
                    } else {
                        crate::testpoints::Stage::Assembly
                    };
                    let prohibited = site
                        .net
                        .is_some_and(|net| crate::probe_rules::usage(state, stage, net) == Some(0));
                    hit.probe_rule = Some(
                        if prohibited {
                            stage.usage_key()
                        } else {
                            stage.style_key()
                        }
                        .into(),
                    );
                    hit.position = site.position;
                    findings.push(hit);
                }
            }
        }
    }
    via::inspect(state, &rules, &mut findings);
    findings.extend(lamination::review(&state.pcb, &state.pcb.board.stack, false).warnings);
    physical::inspect(state, &mut findings);
    findings.extend(planning::inspect(state, None));
    let widths = state.pcb.tracks.iter().map(|t| {
        (
            t.id,
            t.net_id,
            t.layer.bit(),
            t.width,
            t.width_nm,
            t.vertices.as_slice(),
        )
    });
    let patterns = state.pcb.board.pours.polygons.iter().filter_map(|z| {
        let eda_model::pcb::Zone::Pour(net) = z.zone else {
            return None;
        };
        (!z.shelved && z.pattern.mode != eda_model::pcb::PourMode::Solid).then_some((
            z.id,
            net,
            z.bit(),
            z.pattern.track_width,
            None,
            z.outline.as_slice(),
        ))
    });
    for (id, net, mask, width, nm, vertices) in widths.chain(patterns).chain(
        state
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.stroke() && p.layers() != 0)
            .map(|p| {
                (
                    p.id,
                    p.net_id.unwrap_or_default(),
                    p.layers(),
                    p.width,
                    p.width_nm,
                    p.points.as_slice(),
                )
            }),
    ) {
        let resolved = physical::resolve(state, net, mask, &rules);
        // Keep the controlling rule or profile last for the DRC owner link.
        let describe = |hit: &mut Finding, index: usize| {
            if let Some(l) = state
                .pcb
                .board
                .layers()
                .into_iter()
                .find(|l| l.bit() == mask)
            {
                hit.explanation
                    .push_str(&format!(" · {}", state.pcb.board.title(l)));
                let rows = &state.pcb.applied_constraints;
                if resolved.sources[0][index].is_none()
                    && let Ok(cells) = crate::requirements::scoped_on(rows, net, Some(l))
                    && let Some((_, name)) = cells[index]
                        .clone()
                        .or_else(|| {
                            crate::requirements::project_cells(rows, Some(l))[index].clone()
                        })
                        .filter(|(v, _)| Some(*v) == hit.required)
                {
                    hit.explanation.push_str(&format!(" · Source {name}"));
                }
            }
        };
        let actual = eda_model::dimension::scalar(width, nm);
        let required = resolved.sizes[0][0].unwrap();
        if let Some(maximum) = resolved.sizes[0][2]
            && actual > maximum
        {
            let mut hit = measured_finding(
                "DRC_TRACK_WIDTH_MAX",
                document_id,
                vec![id],
                width as f64,
                maximum.native(),
                &format!(
                    "track exceeds its maximum width · {} mm > {} mm",
                    actual.mm(),
                    maximum.mm()
                ),
            );
            hit.dimensions_pm = Some([actual, maximum].map(|v| v.nm() as i64 * 1000));
            describe(&mut hit, 2);
            physical::explain(&mut hit, &state.pcb, resolved.sources[0][2]);
            hit.position = vertices.first().copied();
            findings.push(hit);
        }
        if actual < required {
            let mut hit = measured_finding(
                "DRC_TRACK_WIDTH",
                document_id,
                vec![id],
                width as f64,
                required.native(),
                &format!(
                    "track is narrower than its effective rule · {} mm < {} mm",
                    actual.mm(),
                    required.mm()
                ),
            );
            hit.dimensions_pm = Some([actual, required].map(|v| v.nm() as i64 * 1000));
            describe(&mut hit, 0);
            physical::explain(
                &mut hit,
                &state.pcb,
                if state
                    .pcb
                    .board
                    .routing
                    .profile()
                    .is_some_and(|p| p.width == required)
                    || physical::board_minima(&state.pcb).is_some_and(|b| b.width == Some(required))
                {
                    None
                } else {
                    resolved.sources[0][0]
                },
            );
            hit.position = vertices
                .windows(2)
                .next()
                .map(|edge| Shape::Capsule(edge[0].into(), edge[1].into(), 0.).center())
                .or_else(|| vertices.first().copied());
            findings.push(hit);
        }
    }
    for (shape, &actual_shape) in shapes.iter().zip(&measured) {
        let ring = if via_ids.contains(&shape.object_id) {
            rules.annular_ring.max(
                state
                    .pcb
                    .board
                    .routing
                    .via_ring_um
                    .map(eda_model::Microns::native),
            )
        } else {
            rules.annular_ring
        };
        if shape.layers != 0
            && let (Some(required), Some((center, radius))) = (ring, shape.drill)
        {
            let ring = shape
                .shape
                .annulus(art.bore(shape.object_id, center, radius));
            let is_via = via_ids.contains(&shape.object_id);
            let exact = state
                .pcb
                .board
                .routing
                .profile()
                .map(|p| p.ring)
                .max(if is_via {
                    state.pcb.board.routing.via_ring_um
                } else {
                    None
                })
                .filter(|v| v.native() == required);
            let deficit = if let Some(limit) = exact {
                (ring * 2.54 * 2.).round() < (2 * limit.nm()) as f64
            } else {
                ring + if is_via { 1. } else { 0. } < required as f64
            };
            if deficit {
                findings.push(located(
                    measured_finding(
                        "DRC_ANNULAR_RING",
                        document_id,
                        vec![shape.object_id],
                        ring,
                        required,
                        &format!(
                            "plated hole has insufficient annular ring · {:.7} mm < {} mm",
                            ring * 0.00000254,
                            exact
                                .unwrap_or_else(|| eda_model::dimension::scalar(required, None))
                                .mm()
                        ),
                    ),
                    eda_model::Point::new(center.x as i64, center.y as i64),
                ));
                let f = findings.last_mut().unwrap();
                if let Some(limit) = exact {
                    f.dimensions_pm =
                        Some([(ring * 2540.).round() as i64, limit.nm() as i64 * 1000]);
                }
                physical::explain(f, &state.pcb, None);
            }
        }
        use crate::board_shape::Edge;
        if lettering.contains(&shape.object_id) {
            let electrical = physical::gap(
                &state.pcb,
                None,
                None,
                shape.layers,
                rules.copper_clearance.max(
                    state
                        .pcb
                        .board
                        .routing
                        .profile()
                        .map_or(0, |p| p.clearance.native()),
                ),
            )
            .0;
            if electrical > rules.board_edge_clearance {
                let gap = crate::board_shape::cut_gap(state, shape.shape);
                if gap > 0. && gap < electrical as f64 {
                    findings.push(located(measured_finding("DRC_BOARD_EDGE",document_id,vec![shape.object_id],gap,electrical,"Copper annotation at cutout uses the larger electrical and outline clearance"),shape.shape.center()));
                }
            }
        }
        let edge = crate::board_shape::edge(
            state,
            &outline,
            if edge_limit.is_some() {
                actual_shape
            } else {
                shape.shape
            },
        );
        if match (&edge, edge_limit) {
            (Edge::Inside(gap, _), Some(v)) => (gap * 2.54).round() >= v.nm() as f64,
            _ => edge.clears(rules.board_edge_clearance),
        } {
            continue;
        }
        let id = shape.object_id;
        let at = if let Edge::Inside(_, boundary) = edge {
            gap_position(shape.shape, boundary)
        } else {
            let at = shape.shape.center();
            if track_ids.contains(&id) || via_ids.contains(&id) {
                findings.push(located(
                    finding(
                        "DRC_OUTSIDE_BOARD",
                        document_id,
                        vec![id],
                        "track or via lies outside the board".into(),
                    ),
                    at,
                ));
            }
            at
        };
        let metric = match (&edge, edge_limit) {
            (Edge::Inside(gap, _), Some(v)) => {
                Some([(*gap * 2540.).round() as i64, v.nm() as i64 * 1000])
            }
            _ => None,
        };
        let mut issue = copper_edge_finding(document_id, id, edge, rules.board_edge_clearance, at);
        issue.dimensions_pm = metric;
        findings.push(issue);
    }
    if rules.minimum_hole.is_some() || rules.maximum_hole.is_some() {
        let plated = shapes.iter().filter_map(|s| {
            s.drill
                .map(|(_, r)| (s.object_id, s.anchor(), (2. * r).round() as i64))
        });
        let mechanical = crate::geometry::nonplated_holes(state)
            .into_iter()
            .map(|h| (h.id, h.position, h.diameter));
        let laser_ids: HashSet<_> = state
            .pcb
            .vias
            .iter()
            .filter(|v| state.pcb.board.laser(v))
            .map(|v| v.id)
            .chain(
                state
                    .pcb
                    .board
                    .primitives
                    .iter()
                    .filter(|p| p.via_micro)
                    .map(|p| p.id),
            )
            .collect();
        let laser_min = if state
            .pcb
            .board
            .routing
            .profile()
            .is_some_and(|f| f.mechanical_drill_only)
        {
            project_constraints(state).minimum_hole
        } else {
            rules.minimum_hole
        };
        for (id, at, diameter) in plated.chain(mechanical) {
            let minimum = if laser_ids.contains(&id) {
                laser_min
            } else {
                rules.minimum_hole
            };
            let limit = minimum
                .filter(|&min| diameter < min)
                .map(|v| {
                    (
                        "DRC_MIN_HOLE_SIZE",
                        v,
                        "drill is below the minimum hole size",
                    )
                })
                .or_else(|| {
                    rules.maximum_hole.filter(|&max| diameter > max).map(|v| {
                        (
                            "DRC_MAX_HOLE_SIZE",
                            v,
                            "drill exceeds the maximum hole size",
                        )
                    })
                });
            if let Some((rule, required, message)) = limit {
                findings.push(located(
                    measured_finding(
                        rule,
                        document_id,
                        vec![id],
                        diameter as f64,
                        required,
                        message,
                    ),
                    at,
                ));
                physical::explain(findings.last_mut().unwrap(), &state.pcb, None);
            }
        }
    }
    if let Some(clearance) = rules.hole_clearance {
        let exact = board
            .and_then(|_| {
                state
                    .pcb
                    .applied_constraints
                    .iter()
                    .find(|c| c.scope_kind == "project" && c.rule_id == "DRC_HOLE_CLEARANCE")
            })
            .and_then(|c| eda_model::Microns::parse(&c.value, &c.unit))
            .filter(|v| v.native() == clearance);
        let mut bores: Vec<_> = shapes
            .iter()
            .filter_map(|s| {
                s.drill.map(|(p, r)| {
                    (
                        s.object_id,
                        measured_bore(s, p, r),
                        s.physical_layers(state),
                    )
                })
            })
            .collect();
        bores.extend(
            crate::geometry::nonplated_holes(state)
                .into_iter()
                .map(|h| {
                    (
                        h.id,
                        Shape::Circle(h.position.into(), h.diameter as f64 / 2.),
                        u64::MAX,
                    )
                }),
        );
        for (i, &(a_id, a, mask)) in bores.iter().enumerate() {
            for &(b_id, b, other) in &bores[i + 1..] {
                if mask & other == 0 {
                    continue;
                }
                let gap = separation(a, b);
                if a_id != b_id
                    && exact.map_or(gap < clearance as f64, |limit| {
                        (gap * 2.54).round() < limit.nm() as f64
                    })
                {
                    findings.push(located(
                        measured_finding(
                            "DRC_HOLE_CLEARANCE",
                            document_id,
                            vec![a_id, b_id],
                            gap,
                            clearance,
                            "drilled holes are too close together",
                        ),
                        gap_position(a, b),
                    ));
                    if let Some(v) = exact {
                        findings.last_mut().unwrap().dimensions_pm =
                            Some([(gap * 2540.).round() as i64, v.nm() as i64 * 1000]);
                    }
                }
            }
        }
    }
    for hole in holes {
        let bore = hole.shape;
        let edge = crate::board_shape::edge(state, &outline, bore);
        if !edge.clears(rules.board_edge_clearance) {
            use crate::board_shape::Edge;
            let mut issue = finding(
                "DRC_BOARD_EDGE",
                document_id,
                vec![hole.id],
                match edge {
                    Edge::Inside(..) => "non-plated hole crosses or approaches the board edge",
                    Edge::Outside => "Non-plated hole is outside the board or inside a cutout",
                    Edge::Crossing => "Non-plated hole crosses the board outline or a cutout",
                }
                .into(),
            );
            if let Edge::Inside(gap, _) = edge {
                issue.measured = Some(gap.round() as i64);
            }
            issue.required = Some(rules.board_edge_clearance);
            findings.push(located(issue, hole.position));
        }
        for other in &shapes {
            let gap = separation(bore, other.shape);
            if gap < hole.required as f64 {
                findings.push(located(
                    measured_finding(
                        "DRC_DRILL_COPPER",
                        document_id,
                        vec![hole.id, other.object_id],
                        gap,
                        hole.required,
                        "non-plated hole is too close to copper",
                    ),
                    gap_position(bore, other.shape),
                ));
            }
        }
    }
    let joints = line_joints(state);
    // Avoid executing component and class scope predicates on every distant copper pair.
    let routing = &state.pcb.board.routing;
    let fab_gap = routing.profile().map_or(0, |p| (p.clearance).native());
    for (i, a) in shapes.iter().enumerate() {
        for (j, b) in shapes.iter().enumerate().skip(i + 1) {
            if a.layers & b.layers == 0
                || a.object_id == b.object_id
                || (a.net_id.is_none()
                    && b.net_id.is_none()
                    && joints.contains(&(a.object_id, b.object_id)))
                || (a.net_id.is_some() && a.net_id == b.net_id)
            {
                continue;
            }
            let gap = separation(measured[i], measured[j]);
            let internal = owners
                .get(&a.object_id)
                .filter(|id| Some(*id) == owners.get(&b.object_id))
                .and_then(|id| {
                    state
                        .pcb
                        .board
                        .pours
                        .imported_rules
                        .as_ref()?
                        .internal
                        .get(id)
                });
            let clearance = internal
                .copied()
                .unwrap_or(rules.copper_clearance)
                .max(a.clearance)
                .max(b.clearance);
            let clearance = clearance.max(fab_gap);
            let (clearance, rule) = if internal.is_none()
                && largest_override >= clearance
                && gap < largest_override as f64 + 1.
            {
                physical::exact_gap(
                    &state.pcb,
                    a.net_id,
                    b.net_id,
                    a.layers & b.layers,
                    clearance,
                    || [physical::kind(&state.pcb, a), physical::kind(&state.pcb, b)],
                )
            } else {
                (
                    internal
                        .and_then(|_| board?.internal.get(owners.get(&a.object_id)?).copied())
                        .filter(|v| v.native() == clearance)
                        .unwrap_or_else(|| physical::base_gap(&state.pcb, clearance)),
                    None,
                )
            };
            if physical::violates_limit(&state.pcb, gap, (clearance, rule)) {
                findings.push(located(
                    measured_finding(
                        "DRC_CLEARANCE",
                        document_id,
                        vec![a.object_id, b.object_id],
                        gap,
                        clearance.native(),
                        if gap == 0. && a.net_id.is_some() && b.net_id.is_some() {
                            "Short between copper objects on different nets"
                        } else {
                            "different-net copper clearance is too small"
                        },
                    ),
                    gap_position(a.shape, b.shape),
                ));
                explain_clearance(
                    findings.last_mut().unwrap(),
                    &state.pcb,
                    gap,
                    clearance,
                    rule,
                );
            }
        }
        if let Some((center, radius)) = a.drill {
            for (j, other) in shapes.iter().enumerate() {
                if i == j
                    || a.object_id == other.object_id
                    || a.physical_layers(state) & other.layers == 0
                    || (a.net_id.is_some()
                        && a.net_id == other.net_id
                        && !a.forbids(state, other.layers))
                {
                    continue;
                }
                let bore = measured_bore(a, center, radius);
                let gap = separation(bore, measured[j]);
                if (gap == 0. && a.layers & other.layers == 0)
                    || drill_limit.map_or(gap < rules.drill_copper_clearance as f64, |v| {
                        (gap * 2.54).round() < v.nm() as f64
                    })
                {
                    findings.push(located(
                        measured_finding(
                            "DRC_DRILL_COPPER",
                            document_id,
                            vec![a.object_id, other.object_id],
                            gap,
                            rules.drill_copper_clearance,
                            "drill is too close to unrelated copper",
                        ),
                        gap_position(Shape::Circle(center, radius), other.shape),
                    ));
                    if let Some(v) = drill_limit {
                        findings.last_mut().unwrap().dimensions_pm =
                            Some([(gap * 2540.).round() as i64, v.nm() as i64 * 1000]);
                    }
                }
            }
        }
    }
    if state.pcb.board.routing.planning.check_incomplete {
        incomplete::check(state, &shapes, &via_ids, &mut findings);
    }
    let terminals: Vec<_> = crate::geometry::fixed_terminals(state).collect();
    for net in &state.pcb.nets {
        let mut members: Vec<_> = shapes
            .iter()
            .filter(|shape| shape.net_id == Some(net.id))
            .collect();
        antennas::check(
            state,
            net,
            &members,
            &via_ids,
            rules.antenna_tolerance,
            &mut findings,
        );
        let primitive_count = members.len();
        members.extend(terminals.iter().filter(|c| c.net_id == Some(net.id)));
        let groups = crate::connections::routing_groups(state, &members);
        let group_count = groups.iter().collect::<HashSet<_>>().len();
        if group_count <= 1 {
            continue;
        }
        // Measure the closest gap against real edges, not the arbitrary
        // representative vertex of each fill. Expand only disconnected nets.
        let mut edges = Vec::new();
        for (i, m) in members.iter().enumerate() {
            if i < primitive_count {
                edges.push((m.object_id, m.shape, groups[i]));
                continue;
            }
            let f = state
                .pcb
                .board
                .fixed_copper
                .iter()
                .find(|f| f.id == m.object_id)
                .expect("fixed terminal");
            for (&a, &b) in f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)) {
                edges.push((f.id, Shape::Capsule(a.into(), b.into(), 0.), groups[i]));
            }
        }
        let mut closest = None;
        for (i, &(id_a, shape_a, group_a)) in edges.iter().enumerate() {
            for &(id_b, shape_b, group_b) in &edges[i + 1..] {
                if group_a == group_b {
                    continue;
                }
                let gap = separation(shape_a, shape_b);
                let pair = [id_a.min(id_b), id_a.max(id_b)];
                if closest
                    .is_none_or(|(best_gap, best_pair, _, _)| (gap, pair) < (best_gap, best_pair))
                {
                    closest = Some((gap, pair, shape_a, shape_b));
                }
            }
        }
        if let Some((gap, ids, a, b)) = closest {
            let mut open = finding(
                "DRC_UNROUTED",
                document_id,
                ids.to_vec(),
                format!(
                    "net {} has {group_count} disconnected copper groups",
                    net.name
                ),
            );
            open.position = Some(gap_position(a, b));
            // Lead a designer to the loose pad when the other end of this gap
            // is already part of a routed island. Keep both IDs in the report.
            for id in ids {
                let Some(pad) = state.pcb.pads.iter().find(|pad| pad.id == id) else {
                    continue;
                };
                let Some(index) = members.iter().position(|item| item.object_id == id) else {
                    continue;
                };
                if groups
                    .iter()
                    .filter(|group| **group == groups[index])
                    .count()
                    != 1
                {
                    continue;
                }
                let Some(part) = state
                    .pcb
                    .components
                    .iter()
                    .find(|c| c.id == pad.component_id)
                else {
                    continue;
                };
                open.position = Some(members[index].shape.center());
                open.explanation.push_str(&format!(
                    "; {} pad {} is disconnected",
                    part.designator, pad.number
                ));
                break;
            }
            open.measured = Some(gap.round() as i64);
            findings.push(open);
        }
    }
    // Chords are a derived representation. Report the nearest conflict once
    // for each authored object pair, independent of tessellation density.
    let arcs: HashSet<_> = state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| {
            o.kind == eda_model::primitive::Kind::Arc || o.copper_text() || o.mark.is_some()
        })
        .map(|o| o.id)
        .collect();
    if !arcs.is_empty() {
        let mut closest: HashMap<_, Finding> = HashMap::new();
        let mut other = Vec::new();
        for mut f in findings {
            if f.object_ids.iter().any(|id| arcs.contains(id))
                && matches!(
                    f.rule_id.as_str(),
                    "DRC_CLEARANCE" | "DRC_DRILL_COPPER" | "DRC_BOARD_EDGE"
                )
            {
                f.object_ids.sort_unstable();
                let entry = closest
                    .entry((f.rule_id.clone(), f.object_ids.clone()))
                    .or_insert_with(|| f.clone());
                if f.measured < entry.measured {
                    *entry = f;
                }
            } else {
                other.push(f);
            }
        }
        other.extend(closest.into_values());
        findings = other;
    }
    findings.sort_by(|a, b| {
        a.rule_id
            .cmp(&b.rule_id)
            .then(a.document_id.cmp(&b.document_id))
            .then(a.object_ids.cmp(&b.object_ids))
    });
    #[cfg(feature = "rule-audit")]
    audit_results(state, "DRC", &findings, false);
    findings
}

#[cfg(feature = "rule-audit")]
fn audit_results(state: &ProjectState, domain: &str, findings: &[Finding], validation: bool) {
    use crate::reporting;
    let mut active = Vec::new();
    let mut matrix = Vec::new();
    let doc = if validation {
        // Normal ERC predicates are observed separately on the projected
        // circuit, and may not run at all on an invalid scope.
        active.push(reporting::DIRECTIVE_CHECK);
        active.extend_from_slice(reporting::VALIDATION_RULES);
        state.schematic.id
    } else if domain == "ERC" {
        active.push(reporting::PIN_CHECK);
        for &(key, _) in reporting::ERC_RULES {
            if reporting::mode(&state.manifest, key).severity().is_some() {
                active.push(key);
            }
        }
        // Keep the complete override map, including No Report cells. A different
        // enabled cell can otherwise mask suppression of the offending pair.
        if let Some(entries) = state.manifest.extensions.get("extension.erc") {
            for key in entries.keys().filter(|k| k.starts_with("pair_")) {
                let mode = reporting::mode(&state.manifest, key);
                matrix.push(format!("{key}:{mode:?}"));
                if mode.severity().is_some() && !active.contains(&reporting::MATRIX_FINDING) {
                    active.push(reporting::MATRIX_FINDING);
                }
            }
            matrix.sort_unstable();
        }
        state.schematic.id
    } else {
        let rules = constraints(state);
        active.extend_from_slice(reporting::BOARD_CHECKS);
        for &key in reporting::DRC_RULES {
            if reporting::unavailable(state, &rules, key).is_none() {
                active.push(key);
            }
        }
        state.pcb.id
    };
    let keys: std::collections::BTreeSet<_> = findings.iter().map(|f| f.rule_id.as_str()).collect();
    eprintln!(
        "COPPERFOLD_CHECK {domain} {} {doc} matrix={} {} | {}",
        state.manifest.id,
        matrix.join(","),
        active.join(" "),
        keys.into_iter().collect::<Vec<_>>().join(" ")
    );
}
