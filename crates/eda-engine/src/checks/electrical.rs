use super::*;
use crate::{connectivity::CompiledNet, reporting};
use eda_model::Point;

pub(super) fn connections(
    s: &ProjectState,
    net: &CompiledNet,
    physical: &HashMap<Id, Id>,
    out: &mut Vec<Finding>,
) {
    let mut seen = HashSet::new();
    let mut groups: Vec<(ElectricalType, Vec<_>)> = vec![];
    for pin in &net.pins {
        if pin.electrical_type == ElectricalType::NoConnect
            || !seen.insert((physical[&pin.component_id], &pin.number))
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
        .filter(|l| l.power.is_some() && !l.is_power_flag())
        .map(|l| (l.id, l))
        .collect();
    for net in nets {
        if let Some((id, pos)) = net
            .pins
            .first()
            .map(|p| (p.component_id, Some(p.position)))
            .or_else(|| net.drawing_ids.first().map(|id| (*id, None)))
        {
            for name in &net.names {
                if let Some(other) = names.insert(name, id) {
                    let mut f = finding(
                        "ERC_DUPLICATE_NET",
                        sch.id,
                        vec![other, id],
                        format!("Separate compiled nets share the name {name}"),
                    );
                    f.position = pos;
                    out.push(f)
                }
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
        if let Some(old) = sheets.insert(page.name.to_lowercase(), page.id) {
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
    let mut shared = HashMap::new();
    for c in &sch.components {
        let Some(package) = c.package_id else {
            continue;
        };
        let Some(sym) = s.symbols.symbols.iter().find(|d| d.id == c.symbol_id) else {
            continue;
        };
        for pin in &sym.pins {
            let (other, old) = *shared.entry((package, &pin.number)).or_insert((c.id, pin));
            if other == c.id {
                continue;
            }
            let key = if old.hidden != pin.hidden {
                "ERC_PIN_VISIBILITY"
            } else if pin.hidden && old.hidden_net != pin.hidden_net {
                "ERC_HIDDEN_NET"
            } else {
                continue;
            };
            out.push(located(
                finding(
                    key,
                    sch.id,
                    vec![c.id, other],
                    format!(
                        "{} shared pin {} differs across units",
                        c.designator, pin.number
                    ),
                ),
                c.position,
            ));
        }
    }
    out
}

// Validate logical intent before an ECO creates any board nets.
pub(super) fn directives(s: &ProjectState, nets: &[CompiledNet], out: &mut Vec<Finding>) {
    let mut used = HashMap::new();
    let anchors: HashMap<_, _> = nets
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.drawing_ids.iter().map(move |&id| (id, i)))
        .collect();
    for sheet in &s.schematic.sheets {
        for d in &sheet.pairs {
            for (role, id) in [("positive", d.positive), ("negative", d.negative)] {
                let reason = match anchors.get(&id) {
                    None => "has no compiled net",
                    Some(i) if used.insert(*i, id).is_some() => "reuses a differential member",
                    _ => continue,
                };
                out.push(finding(
                    "ERC_PAIR_MEMBER",
                    s.schematic.id,
                    vec![id],
                    format!("{} {role} member {reason}", d.name),
                ));
            }
        }
    }
}

// Check definitions before channel expansion. Repeated instances are legal.
fn structure(s: &ProjectState, out: &mut Vec<Finding>) {
    let sch = &s.schematic;
    let sheets: HashMap<_, _> = sch.sheets.iter().map(|p| (p.id, p)).collect();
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
            if !crate::bus::indexed(&t.name)
                && let Some(bus) = page
                    .buses
                    .iter()
                    .find(|b| !b.entry && crate::bus::hit(b, t.position))
                && !sch.wires.iter().any(|w| {
                    w.sheet_id == page.id
                        && w.vertices
                            .windows(2)
                            .any(|v| crate::connectivity::on_segment(t.position, v[0], v[1]))
                })
            {
                out.push(located(
                    finding(
                        "ERC_BUS_SCALAR",
                        doc,
                        vec![t.id, bus.id],
                        format!("{} needs a scalar wire or a matching bus range", t.name),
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
