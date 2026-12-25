use super::*;
use crate::{connectivity::CompiledNet, reporting};
use eda_model::Point;

pub(super) fn connections(
    s: &ProjectState,
    net: &CompiledNet,
    owners: &PinOwners,
    out: &mut Vec<Finding>,
) {
    let mut seen = HashSet::new();
    let mut groups: Vec<(ElectricalType, Vec<_>)> = vec![];
    for pin in &net.pins {
        if pin.electrical_type == ElectricalType::NoConnect
            || !seen.insert((owners.parts[&pin.component_id].physical_id(), &pin.number))
        {
            continue;
        }
        if let Some((_, pins)) = groups.iter_mut().find(|(t, _)| *t == pin.electrical_type) {
            pins.push(pin)
        } else {
            groups.push((pin.electrical_type, vec![pin]))
        }
    }
    // One finding per active type pair per net. Never enumerate every pair on a supply rail.
    for (i, (a, left)) in groups.iter().enumerate() {
        for (b, right) in &groups[i..] {
            if a == b && left.len() < 2 {
                continue;
            }
            let Some(severity) = reporting::pair_mode(&s.manifest, *a, *b).0.severity() else {
                continue;
            };
            let driver = |t: &ElectricalType| {
                matches!(t, ElectricalType::Output | ElectricalType::PowerOutput)
            };
            let rule = if driver(a) && driver(b) {
                "ERC_OUTPUT_CONFLICT"
            } else {
                "ERC_PIN_CONFLICT"
            };
            let mut ids: Vec<_> = left.iter().map(|p| p.component_id).collect();
            if a != b {
                ids.extend(right.iter().map(|p| p.component_id));
            }
            let mut f = located(
                finding(
                    rule,
                    s.schematic.id,
                    ids,
                    format!(
                        "Connection Matrix · {a:?} and {b:?} on {}",
                        net.names.first().map_or("unnamed net", String::as_str)
                    ),
                ),
                left[0].position,
            );
            for pin in left.iter().chain(right.iter().filter(|_| a != b)) {
                f.targets.push(owners.target(pin));
            }
            f.severity = severity;
            out.push(f)
        }
    }
}

pub(super) fn names(s: &ProjectState, nets: &[CompiledNet], out: &mut Vec<Finding>) {
    let sch = &s.schematic;
    let mut names = HashMap::new();
    let ports: HashSet<_> = sch
        .sheets
        .iter()
        .flat_map(|p| {
            p.ports
                .iter()
                .chain(p.symbols.iter().flat_map(|q| q.entries.iter()))
        })
        .map(|t| t.id)
        .collect();
    let power: HashMap<_, _> = sch
        .labels
        .iter()
        .filter(|l| l.global && l.power.is_some() && !l.is_power_flag())
        .map(|l| (l.id, l))
        .collect();
    let identifiers: HashMap<_, _> = sch
        .labels
        .iter()
        .map(|l| (l.id, &l.name))
        .chain(
            sch.sheets
                .iter()
                .flat_map(|p| {
                    p.ports
                        .iter()
                        .chain(p.symbols.iter().flat_map(|q| &q.entries))
                })
                .map(|t| (t.id, &t.name)),
        )
        .collect();
    for net in nets {
        for name in &net.names {
            let anchor = net
                .drawing_ids
                .iter()
                .find(|id| identifiers.get(*id) == Some(&name))
                .copied()
                .or_else(|| net.drawing_ids.first().copied())
                .or_else(|| net.pins.first().map(|p| p.component_id));
            if let Some(id) = anchor
                && let Some(other) = names.insert(name, id)
            {
                out.push(finding(
                    "ERC_DUPLICATE_NET",
                    sch.id,
                    vec![other, id],
                    format!("Separate compiled nets share the name {name}"),
                ));
            }
        }
        if let Some(port) = net.drawing_ids.iter().find(|id| ports.contains(id)) {
            for l in net.drawing_ids.iter().filter_map(|id| power.get(id)) {
                out.push(located(
                    finding(
                        "ERC_POWER_PORT_SCOPE",
                        sch.id,
                        vec![l.id, *port],
                        format!(
                            "Global {} reaches a sheet interface. Review intended scope.",
                            l.name
                        ),
                    ),
                    l.position,
                ));
            }
        }
    }
}

pub(super) fn source(s: &ProjectState) -> Vec<Finding> {
    let mut out = vec![];
    let sch = &s.schematic;
    structure(s, &mut out);
    let children: HashSet<_> = sch
        .sheets
        .iter()
        .flat_map(|p| p.symbols.iter().map(|sym| sym.child))
        .collect();
    let roots: Vec<_> = sch
        .sheets
        .iter()
        .filter(|p| !children.contains(&p.id))
        .map(|p| p.id)
        .collect();
    if !children.is_empty()
        && roots.len() > 1
        && (s.manifest.automatic_root().is_none() || crate::connectivity::automatic_hierarchy(s))
    {
        out.push(finding(
            "ERC_MULTIPLE_ROOTS",
            sch.id,
            roots,
            "Hierarchical project has multiple top-level sheets".into(),
        ));
    }
    let mut sheets = HashMap::new();
    let grid_enabled = reporting::mode(&s.manifest, "ERC_OFF_GRID")
        .severity()
        .is_some();
    for page in &sch.sheets {
        if page.name.trim().is_empty() {
            out.push(finding(
                "ERC_SHEET_NAME",
                sch.id,
                vec![page.id],
                "Blank source sheet name".into(),
            ));
        } else if let Some(old) = sheets.insert(page.name.trim().to_lowercase(), page.id) {
            out.push(finding(
                "ERC_SHEET_NAME",
                sch.id,
                vec![old, page.id],
                format!("Duplicate sheet name {}", page.name),
            ));
        }
        let g = page.snap_grid_native;
        let mut recorded = HashSet::new();
        let mut anchor = |id, p: Point| {
            let outside = p.x < 0 || p.y < 0 || p.x > page.width || p.y > page.height;
            let off =
                |v: i64| g > 1 && !matches!(v.rem_euclid(g), 0 | 1) && v.rem_euclid(g) != g - 1;
            for (bad, key, why) in [
                (outside, "ERC_OUTSIDE_SHEET", "outside page"),
                (
                    grid_enabled && (off(p.x) || off(p.y)),
                    "ERC_OFF_GRID",
                    "off snap grid",
                ),
            ] {
                if bad && recorded.insert((id, key)) {
                    out.push(located(
                        finding(
                            key,
                            sch.id,
                            vec![id],
                            format!("{} · drawing anchor {why}", page.name),
                        ),
                        p,
                    ));
                }
            }
        };
        for c in &sch.components {
            if c.sheet_id == page.id {
                anchor(c.id, c.position)
            }
        }
        for w in &sch.wires {
            if w.sheet_id == page.id {
                for p in &w.vertices {
                    anchor(w.id, *p)
                }
            }
        }
        for b in &page.buses {
            for p in &b.vertices {
                anchor(b.id, *p)
            }
        }
        for j in &sch.junctions {
            if j.sheet_id == page.id {
                anchor(j.id, j.position)
            }
        }
        for l in &sch.labels {
            if l.sheet_id == page.id {
                anchor(l.id, l.position)
            }
        }
        for p in &page.ports {
            anchor(p.id, p.position)
        }
        for q in &page.symbols {
            anchor(q.id, q.position);
            for e in &q.entries {
                anchor(e.id, e.position)
            }
        }
    }
    // Compare visibility and hidden supplies separately. The first drawing
    // of a common pin can be visible even when two others disagree on supply.
    let owners = PinOwners::new(s);
    let mut shared = HashMap::new();
    for c in &sch.components {
        let Some(package) = c.package_id else {
            continue;
        };
        let Some(sym) = owners.symbols.get(&c.symbol_id) else {
            continue;
        };
        for pin in &sym.pins {
            shared
                .entry((package, &pin.number))
                .or_insert_with(Vec::new)
                .push((c, pin));
        }
    }
    for pins in shared.values().filter(|v| v.len() > 1) {
        let (part, first) = pins[0];
        let hidden = pins.iter().find(|(_, p)| p.hidden);
        for (key, bad) in [
            (
                "ERC_PIN_VISIBILITY",
                pins.iter()
                    .any(|(c, p)| c.id != part.id && p.hidden != first.hidden),
            ),
            (
                "ERC_HIDDEN_NET",
                hidden.is_some_and(|(c, p)| {
                    pins.iter().any(|(other, q)| {
                        other.id != c.id && q.hidden && q.hidden_net != p.hidden_net
                    })
                }),
            ),
        ] {
            if !bad {
                continue;
            }
            let mut f = finding(
                key,
                sch.id,
                vec![],
                format!(
                    "{} shared pin {} has inconsistent {}",
                    part.designator,
                    first.number,
                    if key == "ERC_HIDDEN_NET" {
                        "hidden supplies"
                    } else {
                        "visibility"
                    }
                ),
            );
            for &(c, p) in pins {
                if key == "ERC_HIDDEN_NET" && !p.hidden {
                    continue;
                }
                f.object_ids.push(c.id);
                let mut target = owners.anchor(
                    c,
                    p.id,
                    &p.number,
                    crate::connectivity::pin_position(c, p.position),
                );
                let state = if p.hidden {
                    p.hidden_net.as_deref().unwrap_or("hidden")
                } else {
                    "visible"
                };
                target.name.push_str(&format!(" · {state}"));
                f.targets.push(target);
            }
            out.push(f);
        }
    }
    out
}

// Validate logical intent before an ECO creates any board nets.
pub(super) fn directives(s: &ProjectState, nets: &[CompiledNet], out: &mut Vec<Finding>) {
    let mut used = HashMap::new();
    let drawings: HashMap<_, _> = s
        .schematic
        .wires
        .iter()
        .map(|w| (w.id, w.sheet_id))
        .chain(s.schematic.labels.iter().map(|l| (l.id, l.sheet_id)))
        .collect();
    let anchors: HashMap<_, _> = nets
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.drawing_ids.iter().map(move |&id| (id, i)))
        .collect();
    for sheet in &s.schematic.sheets {
        for d in &sheet.pairs {
            for (role, id) in [("positive", d.positive), ("negative", d.negative)] {
                let mut ids = vec![id];
                let reason = match anchors.get(&id) {
                    _ if drawings.get(&id) != Some(&sheet.id) => {
                        ids.clear();
                        "has no wire or label anchor on this sheet"
                    }
                    None => "has no compiled net",
                    Some(i) => {
                        let Some(previous) = used.insert(*i, id) else {
                            continue;
                        };
                        if previous != id {
                            ids.push(previous);
                        }
                        "reuses a differential member"
                    }
                };
                out.push(finding(
                    "ERC_PAIR_MEMBER",
                    s.schematic.file_id(sheet),
                    ids,
                    format!("{} · {} {role} member {reason}", sheet.name, d.name),
                ));
            }
        }
    }
}

// Check definitions before channel expansion. Repeated instances are legal.
fn structure(s: &ProjectState, out: &mut Vec<Finding>) {
    let sch = &s.schematic;
    let sheets: HashMap<_, _> = sch.sheets.iter().map(|p| (p.id, p)).collect();
    let members = crate::bus::analyze(s).member_ends;
    for page in &sch.sheets {
        let doc = sch.file_id(page);
        for sym in &page.symbols {
            let mut pending = vec![sym.child];
            let mut seen = HashSet::new();
            let mut issue = (!sheets.contains_key(&sym.child)).then_some("Missing child sheet");
            while let Some(id) = pending.pop() {
                if id == page.id {
                    issue = Some("Recursive sheet reference");
                    break;
                }
                if seen.insert(id)
                    && let Some(p) = sheets.get(&id)
                {
                    pending.extend(p.symbols.iter().map(|q| q.child));
                }
            }
            if let Some(message) = issue {
                out.push(located(
                    finding(
                        "ERC_SHEET_REFERENCE",
                        doc,
                        vec![sym.id],
                        format!("{} · {message}", page.name),
                    ),
                    sym.position,
                ));
            }
        }
        for t in page
            .ports
            .iter()
            .chain(page.symbols.iter().flat_map(|sym| &sym.entries))
        {
            if !crate::bus::terminal(s.manifest.exact_names(), &page.buses, t)
                && let Some(bus) = page
                    .buses
                    .iter()
                    .find(|b| !b.entry && crate::bus::hit(b, t.position))
                && !members.contains(&(page.id, t.position))
            {
                out.push(located(
                    finding(
                        "ERC_BUS_SCALAR",
                        doc,
                        vec![t.id, bus.id],
                        format!(
                            "{} needs a labeled member wire end or a matching bus range",
                            t.name
                        ),
                    ),
                    t.position,
                ));
            }
        }
    }
    let symbols: HashMap<_, _> = s.symbols.symbols.iter().map(|sym| (sym.id, sym)).collect();
    let mut packages = HashMap::<Id, Vec<&eda_model::Component>>::new();
    for c in &sch.components {
        let Some(id) = c.package_id else { continue };
        let group = packages.entry(id).or_default();
        for other in group.iter() {
            let reason = if c.designator != other.designator
                || c.footprint_id != other.footprint_id
                || c.value != other.value
            {
                "inconsistent package designator, value or footprint"
            } else if let (Some(a), Some(b)) =
                (symbols.get(&c.symbol_id), symbols.get(&other.symbol_id))
            {
                if a.unit.map(|u| u.family) != b.unit.map(|u| u.family) {
                    "incompatible symbol families"
                } else if a.overlaps_unit(b) {
                    "duplicate unit or overlapping non-shared pins"
                } else {
                    continue;
                }
            } else {
                continue;
            };
            out.push(located(
                finding(
                    "ERC_PACKAGE_CONFLICT",
                    sheets.get(&c.sheet_id).map_or(sch.id, |p| sch.file_id(p)),
                    vec![c.id, other.id],
                    format!("{} · {reason}", c.designator),
                ),
                c.position,
            ));
            break;
        }
        group.push(c);
    }
}

use eda_model::rules::FindingTarget;
pub(super) struct PinOwners<'a> {
    parts: HashMap<Id, &'a eda_model::Component>,
    symbols: HashMap<Id, &'a eda_model::Symbol>,
    documents: HashMap<Id, Id>,
}
impl<'a> PinOwners<'a> {
    pub(super) fn new(s: &'a ProjectState) -> Self {
        Self {
            parts: s.schematic.components.iter().map(|c| (c.id, c)).collect(),
            symbols: s.symbols.symbols.iter().map(|d| (d.id, d)).collect(),
            documents: s
                .schematic
                .sheets
                .iter()
                .map(|p| (p.id, s.schematic.file_id(p)))
                .collect(),
        }
    }
    pub(super) fn target(&self, p: &crate::connectivity::CompiledPin) -> FindingTarget {
        self.anchor(
            self.parts[&p.component_id],
            p.symbol_pin_id,
            &p.number,
            p.position,
        )
    }
    fn anchor(
        &self,
        c: &eda_model::Component,
        pin: Id,
        number: &str,
        position: Point,
    ) -> FindingTarget {
        let label = self.symbols[&c.symbol_id].part_designator(&c.designator);
        FindingTarget {
            object_id: c.id,
            sheet_id: c.sheet_id,
            document_id: self.documents.get(&c.sheet_id).copied().unwrap_or_default(),
            pin_id: Some(pin),
            position,
            name: format!("{label} pin {number}"),
        }
    }
}

// Resolve targets in the complete compiled project. The desktop normally has
// only one sheet projected into the active editor.
pub(super) fn targets(s: &ProjectState, findings: &mut [Finding]) {
    if findings.is_empty() {
        return;
    }
    let sch = &s.schematic;
    let pages: HashMap<_, _> = sch.sheets.iter().map(|p| (p.id, p)).collect();
    let mut objects = HashMap::new();
    let mut add = |sheet_id, object_id, position, name| {
        objects.insert(
            object_id,
            FindingTarget {
                sheet_id,
                document_id: pages.get(&sheet_id).map_or(sch.id, |p| sch.file_id(p)),
                object_id,
                position,
                name,
                pin_id: None,
            },
        );
    };
    for page in &sch.sheets {
        add(page.id, page.id, Point::new(0, 0), page.name.clone());
        for d in &page.directives {
            add(page.id, d.id, d.origin(), d.name().into());
        }
        for mask in &page.masks {
            add(page.id, mask.id, mask.start, "Compile Mask".into());
        }
        for t in &page.ports {
            add(page.id, t.id, t.position, format!("Port {}", t.name))
        }
        for sym in &page.symbols {
            add(page.id, sym.id, sym.position, "Sheet symbol".into());
            for t in &sym.entries {
                add(page.id, t.id, t.position, format!("Sheet entry {}", t.name))
            }
        }
        for b in &page.buses {
            if let Some(&at) = b.vertices.first() {
                add(page.id, b.id, at, "Bus".into())
            }
        }
    }
    for w in &sch.wires {
        if let Some(&at) = w.vertices.first() {
            add(w.sheet_id, w.id, at, "Wire".into())
        }
    }
    for l in &sch.labels {
        add(
            l.sheet_id,
            l.id,
            l.position,
            format!("{} {}", l.kind(), l.name),
        )
    }
    for j in &sch.junctions {
        add(j.sheet_id, j.id, j.position, "Junction".into())
    }
    let parts: HashMap<_, _> = sch.components.iter().map(|c| (c.id, c)).collect();
    let symbols: HashMap<_, _> = s.symbols.symbols.iter().map(|d| (d.id, d)).collect();
    for c in &sch.components {
        add(
            c.sheet_id,
            c.id,
            c.position,
            symbols.get(&c.symbol_id).map_or_else(
                || c.designator.clone(),
                |d| d.part_designator(&c.designator),
            ),
        );
    }
    for f in findings {
        if f.targets.is_empty() {
            for id in &f.object_ids {
                let Some(mut t) = objects.get(id).cloned() else {
                    continue;
                };
                if let Some(c) = parts.get(id)
                    && let Some(d) = symbols.get(&c.symbol_id)
                {
                    let mut found = false;
                    for pin in d.pins.iter().filter(|p| f.object_ids.contains(&p.id)) {
                        let mut target = t.clone();
                        target.pin_id = Some(pin.id);
                        target.position = crate::connectivity::pin_position(c, pin.position);
                        target.name.push_str(&format!(" pin {}", pin.number));
                        f.targets.push(target);
                        found = true;
                    }
                    if found {
                        continue;
                    }
                }
                if f.object_ids.len() == 1
                    && let Some(at) = f.position
                {
                    t.position = at;
                }
                f.targets.push(t);
            }
        }
        for t in &mut f.targets {
            if let Some(page) = pages.get(&t.sheet_id) {
                t.name = format!("{} · {}", page.name, t.name)
            }
        }
        if let Some(first) = f.targets.first() {
            f.document_id = first.document_id;
            f.position = Some(first.position);
        }
    }
}
