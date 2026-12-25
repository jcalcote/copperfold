//! Transfer only schematic-owned class membership. ECO rows carry the
//! destination net names so a reviewed split/merge or manual net match
//! can choose retained identities before class application.
use super::*;
use eda_model::routing::NetClass;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedClass {
    pub name: String,
    pub origin: String,
    pub members: Vec<String>,
}

fn path(s: &ProjectState, mut sheet: Id) -> String {
    let mut parts = Vec::new();
    for _ in 0..s.schematic.sheets.len() {
        let Some(page) = s.schematic.sheets.iter().find(|p| p.id == sheet) else {
            break;
        };
        parts.push(page.name.clone());
        let Some(parent) = s
            .schematic
            .sheets
            .iter()
            .find(|p| p.symbols.iter().any(|sym| sym.child == sheet))
        else {
            break;
        };
        sheet = parent.id;
    }
    parts.reverse();
    parts.join("/")
}

fn desired(
    s: &ProjectState,
    compiled: &HashMap<Id, String>,
) -> Result<Vec<GeneratedClass>, String> {
    let options = s.manifest.bus_options();
    if !options.buses && !options.harnesses {
        return Ok(Vec::new());
    }
    let analysis = crate::bus::analyze(s);
    if let Some((sheet, _, _, _, error)) = analysis
        .errors
        .iter()
        .find(|(_, _, _, warning, _)| !*warning)
    {
        return Err(format!(
            "{} · {error}. Repair bus errors before class generation.",
            path(s, *sheet)
        ));
    }
    let mut groups = BTreeMap::new();
    for source in analysis.sources {
        if !(if source.harness {
            options.harnesses
        } else {
            options.buses && (!source.section || options.sections)
        }) {
            continue;
        }
        let kind = if source.harness {
            "Harness"
        } else if source.section {
            "Bus section"
        } else {
            "Bus"
        };
        let entry = groups
            .entry((source.name, source.root, kind))
            .or_insert_with(|| (path(s, source.sheet), BTreeSet::new()));
        entry.1.extend(
            source
                .members
                .iter()
                .filter_map(|id| compiled.get(id))
                .cloned(),
        );
    }
    groups.retain(|_, (_, members)| !members.is_empty());
    let mut counts = HashMap::new();
    for (name, _, _) in groups.keys() {
        *counts.entry(name.to_lowercase()).or_insert(0) += 1;
    }
    let mut occupied = HashSet::new();
    let routing = &s.pcb.board.routing;
    for c in routing
        .classes
        .iter()
        .filter(|c| !routing.generated_classes.contains_key(&c.name))
    {
        occupied.insert(c.name.to_lowercase());
    }
    for c in s
        .manifest
        .constraints
        .iter()
        .chain(&s.pcb.applied_constraints)
        .filter(|c| c.scope_kind == "class")
        .filter_map(crate::requirements::group)
    {
        occupied.insert(c.name.to_lowercase());
    }
    let mut result = vec![];
    for ((mut name, _, kind), (scope, members)) in groups {
        if counts[&name.to_lowercase()] > 1 {
            name = format!("{scope}/{name}")
        }
        if name.trim() != name
            || name.len() > 128
            || name.chars().any(char::is_control)
            || !occupied.insert(name.to_lowercase())
        {
            return Err(format!(
                "Invalid or conflicting class {name}. Give each generated, manual and imported class a distinct name."
            ));
        }
        result.push(GeneratedClass {
            name,
            origin: format!("{kind} · {scope}"),
            members: members.into_iter().collect(),
        });
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(result)
}

pub(super) fn referenced(s: &ProjectState, name: &str) -> bool {
    s.pcb
        .board
        .routing
        .rules
        .iter()
        .any(|r| r.class.as_deref() == Some(name))
        || s.pcb
            .board
            .signals
            .rules
            .iter()
            .any(|r| r.net_class == name)
}

pub(super) fn propose(
    s: &ProjectState,
    proposal: &mut EcoProposal,
    id: Id,
    compiled: &HashMap<Id, String>,
) {
    let routing = &s.pcb.board.routing;
    let mut remove = vec![];
    let mut updates = vec![];
    let mut reason = None;
    match desired(s, compiled) {
        Ok(classes) => {
            for name in routing.generated_classes.keys() {
                if !classes.iter().any(|c| c.name == *name) {
                    if referenced(s, name) {
                        reason = Some(format!(
                            "Remove or retarget the rules referencing generated class {name} before removing it."
                        ));
                    }
                    remove.push(name.clone());
                }
            }
            for class in classes {
                let current = routing.classes.iter().find(|c| c.name == class.name);
                if routing.generated_classes.get(&class.name) == Some(&class.origin)
                    && current.is_some_and(|c| {
                        let mut names: Vec<_> = s
                            .pcb
                            .nets
                            .iter()
                            .filter(|n| c.nets.contains(&n.id))
                            .map(|n| n.name.clone())
                            .collect();
                        names.sort();
                        names == class.members
                    })
                    && !proposal.rows.iter().any(|r| {
                        matches!(
                            r.operation,
                            EcoOperation::ReviewNets { .. } | EcoOperation::RemoveNet { .. }
                        )
                    })
                {
                    continue;
                }
                updates.push(class);
            }
        }
        Err(e) => reason = Some(e),
    }
    if updates.is_empty() && remove.is_empty() && reason.is_none() {
        return;
    }
    proposal.rows.push(EcoRow {
        id,
        enabled: true,
        valid: reason.is_none(),
        reason,
        dependencies: proposal
            .rows
            .iter()
            .filter(|r| {
                matches!(
                    r.operation,
                    EcoOperation::ReviewNets { .. }
                        | EcoOperation::UpsertNet { .. }
                        | EcoOperation::RemoveNet { .. }
                )
            })
            .map(|r| r.id)
            .collect(),
        operation: EcoOperation::GeneratedClasses { updates, remove },
    });
}
pub(super) fn apply(pcb: &mut eda_model::Pcb, updates: &[GeneratedClass], remove: &[String]) {
    let routing = &mut pcb.board.routing;
    routing.classes.retain(|c| !remove.contains(&c.name));
    for name in remove {
        routing.generated_classes.remove(name);
    }
    for update in updates {
        let mut nets = Vec::new();
        for member in &update.members {
            let net = pcb
                .nets
                .iter()
                .find(|n| &n.name == member)
                .expect("validated net dependency");
            nets.push(net.id);
        }
        let next = NetClass {
            name: update.name.clone(),
            nets,
        };
        routing
            .generated_classes
            .insert(update.name.clone(), update.origin.clone());
        if let Some(class) = routing.classes.iter_mut().find(|c| c.name == next.name) {
            *class = next;
        } else {
            routing.classes.push(next)
        }
    }
}
