//! Replacement may move contacts, but must preserve the objects meeting at
//! each one, including branches that also connect through another path.
use super::*;
use crate::connectivity;
use eda_model::Point;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Member {
    Terminal(Id, Id),
    Object(Id),
    Wire(Id, bool, bool),
}

#[derive(PartialEq, Eq)]
pub(crate) struct Connections {
    contacts: Vec<Vec<Member>>,
    nets: Vec<(Vec<String>, schematic_selection::IslandMembers)>,
}

pub(crate) fn capture(s: &ProjectState, c: &Component, remap: &HashMap<Id, Id>) -> Connections {
    let sch = &s.schematic;
    // A compiled pin belongs to the drawn unit occurrence. The physical
    // package ID is distinct even for a single unit with alternate modes.
    let owners: HashSet<_> = crate::channels::physical_occurrences(sch)
        .filter(|(source, _, _, _)| source.id == c.id)
        .map(|(_, _, tab, _)| {
            crate::channels::drawing_scope(sch, tab)
                .map_or(c.id, |instance| crate::channels::scoped(instance, c.id))
        })
        .collect();
    let mapped = |owner: Id, pin: Id| {
        if owners.contains(&owner) {
            remap.get(&pin).copied().unwrap_or(pin)
        } else {
            pin
        }
    };
    let mut nets: Vec<_> = connectivity::compile(s)
        .into_iter()
        .map(|mut net| {
            net.names.sort();
            net.drawing_ids.sort();
            let mut pins: Vec<_> = net
                .pins
                .into_iter()
                .map(|p| (p.component_id, mapped(p.component_id, p.symbol_pin_id)))
                .collect();
            pins.sort();
            (net.names, (net.drawing_ids, pins))
        })
        .collect();
    nets.sort();

    // All occurrences of this source share one drawing. Keep the two tips
    // distinct so losing one end of a loop cannot be masked by the other.
    let sheet = c.sheet_id;
    let mut sites = HashMap::<Point, Vec<Member>>::new();
    for item in sch.components.iter().filter(|v| v.sheet_id == sheet) {
        if let Ok(sym) = symbol(s, item.symbol_id) {
            for p in sym.pins.iter().filter(|p| !p.hidden) {
                sites
                    .entry(connectivity::pin_position(item, p.position))
                    .or_default()
                    .push(Member::Terminal(item.id, mapped(item.id, p.id)));
            }
        }
    }
    for (point, id) in sch
        .labels
        .iter()
        .filter(|l| l.sheet_id == sheet)
        .map(|l| (l.position, l.id))
        .chain(
            sch.junctions
                .iter()
                .filter(|j| j.sheet_id == sheet)
                .map(|j| (j.position, j.id)),
        )
    {
        sites.entry(point).or_default().push(Member::Object(id));
    }
    for page in sch.sheets.iter().filter(|p| p.id == sheet) {
        for port in &page.ports {
            sites
                .entry(port.position)
                .or_default()
                .push(Member::Object(port.id));
        }
        for entry in page.symbols.iter().flat_map(|sym| &sym.entries) {
            sites
                .entry(entry.position)
                .or_default()
                .push(Member::Object(entry.id));
        }
        for b in page.buses.iter().filter(|b| b.entry) {
            sites
                .entry(b.vertices[1])
                .or_default()
                .push(Member::Object(b.id));
        }
    }
    let wires: Vec<_> = sch.wires.iter().filter(|w| w.sheet_id == sheet).collect();
    for w in &wires {
        for point in connectivity::contacts(w, connectivity::local_labels(s)) {
            sites.entry(point).or_default();
        }
    }
    let mut contacts = vec![];
    for (point, mut members) in sites {
        for w in &wires {
            if w.vertices
                .windows(2)
                .any(|pair| connectivity::on_segment(point, pair[0], pair[1]))
            {
                members.push(Member::Wire(
                    w.id,
                    w.vertices.first() == Some(&point),
                    w.vertices.last() == Some(&point),
                ));
            }
        }
        if members.len() > 1 {
            members.sort();
            contacts.push(members);
        }
    }
    contacts.sort();
    Connections { contacts, nets }
}

/// Physical references and compiled net names, indexed by logical pin.
pub fn terminal_nets(s: &ProjectState) -> HashMap<(Id, Id), String> {
    let owners: HashMap<_, _> = crate::channels::occurrences(&s.schematic)
        .map(|(c, physical, name)| (physical, (c.id, name)))
        .collect();
    let mut result = HashMap::<(Id, Id), Vec<String>>::new();
    for n in connectivity::compile(s) {
        let label = if !n.names.is_empty() {
            n.names.join(" / ")
        } else if n.wired || n.pins.len() > 1 {
            "unnamed".into()
        } else {
            "open".into()
        };
        for p in n.pins {
            if let Some((source, name)) = owners.get(&p.component_id) {
                result
                    .entry((*source, p.symbol_pin_id))
                    .or_default()
                    .push(format!("{name} · {label}"));
            }
        }
    }
    result
        .into_iter()
        .map(|(id, mut labels)| {
            labels.sort();
            (id, labels.join(", "))
        })
        .collect()
}
