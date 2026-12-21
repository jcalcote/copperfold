//! Native structure and shared per-cell resolution for transferred requirements.
use crate::{Constraint, Id, Pcb, ProjectState, Unit, units::parse_length};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
pub const WIDTH: [&str; 3] = [
    "DRC_TRACK_WIDTH",
    "TRACK_WIDTH_PREFERRED",
    "DRC_TRACK_WIDTH_MAX",
];
pub const GROUP: &str = "SOURCE_WIDTHS";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    pub nets: Vec<Id>,
    pub width: [Option<i64>; 3],
}
impl Group {
    pub fn row(&self, id: Id, net: bool) -> Constraint {
        Constraint {
            id: Id::new_v4(),
            rule_id: GROUP.into(),
            scope_kind: if net { "source_net" } else { "class" }.into(),
            scope_id: id,
            value: serde_json::to_string(self).unwrap(),
            unit: "native".into(),
        }
    }
}
pub fn group(c: &Constraint) -> Option<Group> {
    (c.rule_id == GROUP)
        .then(|| serde_json::from_str(&c.value).ok())
        .flatten()
}
pub fn number(c: &Constraint) -> Option<i64> {
    parse_length(
        &c.value,
        match c.unit.as_str() {
            "mm" => Unit::Millimeter,
            "mil" => Unit::Mil,
            _ => return None,
        },
    )
    .ok()
}
pub fn scoped(rows: &[Constraint], id: Id) -> Result<[Option<(i64, String)>; 3], String> {
    let mut result: [Option<(i64, String)>; 3] = Default::default();
    let mut per_net = [false; 3];
    for kind in ["class", "source_net", "net"] {
        for c in rows.iter().filter(|c| c.scope_kind == kind) {
            if kind == "net"
                && c.scope_id == id
                && let Some(i) = WIDTH.iter().position(|&k| c.rule_id == k)
                && let Some(v) = number(c)
            {
                if per_net[i] {
                    return Err(format!(
                        "Duplicate legacy and compiled net values for {}",
                        WIDTH[i]
                    ));
                }
                result[i] = Some((v, "Net".into()));
            }
            if let Some(g) = group(c)
                && g.nets.contains(&id)
            {
                for (i, v) in g.width.into_iter().enumerate() {
                    if let Some(v) = v {
                        if kind == "source_net" {
                            per_net[i] = true;
                        }
                        if kind == "class"
                            && let Some((prev, name)) = &result[i]
                            && *prev != v
                        {
                            return Err(format!(
                                "Conflicting {} in classes {name} and {}",
                                WIDTH[i], g.name
                            ));
                        }
                        result[i] = Some((v, g.name.clone()));
                    }
                }
            }
        }
    }
    Ok(result)
}

/// Membership is evaluated by the engine against the compiled source. On disk,
/// stale source pins must remain loadable so the author can reassign them.
pub fn validate(
    rows: &[Constraint],
    managed: Option<bool>,
    pcb: Option<&Pcb>,
    source: Option<BTreeMap<Id, String>>,
) -> Result<(), String> {
    let board = pcb.is_some();
    let check_names = source.is_some();
    let map = if let Some(p) = pcb {
        p.nets.iter().map(|n| (n.id, n.name.clone())).collect()
    } else {
        source.unwrap_or_else(|| {
            rows.iter()
                .filter_map(group)
                .flat_map(|g| g.nets)
                .map(|n| (n, n.to_string()))
                .collect()
        })
    };
    let mut classes = HashSet::new();
    let mut singles = HashSet::new();
    let mut keys = HashSet::new();
    let mut ids = HashSet::new();
    for c in rows {
        if c.id.is_nil() || !ids.insert(c.id) {
            return Err("Duplicate or missing constraint identity".into());
        }
        if !keys.insert((&c.scope_kind, c.scope_id, &c.rule_id)) {
            return Err(format!("Duplicate {}", c.rule_id));
        }
        if c.rule_id != GROUP {
            if matches!(c.scope_kind.as_str(), "class" | "source_net") {
                return Err(format!("Unsupported synchronized rule {}", c.rule_id));
            }
            if (WIDTH.contains(&c.rule_id.as_str()) || VIA.contains(&c.rule_id.as_str()))
                && number(c).is_none_or(|v| v <= 0)
            {
                return Err(format!("Invalid {} value", c.rule_id));
            }

            continue;
        }
        let g = group(c).ok_or("Invalid synchronized group")?;
        if c.unit != "native"
            || managed.is_none()
            || c.scope_id.is_nil()
            || g.nets.iter().any(Id::is_nil)
            || g.name.is_empty()
            || g.name.trim() != g.name
            || g.name.chars().any(char::is_control)
            || g.nets.is_empty()
            || g.nets.iter().collect::<HashSet<_>>().len() != g.nets.len()
            || !g.width.into_iter().flatten().is_sorted()
            || g.width.into_iter().flatten().any(|v| v <= 0)
        {
            return Err(format!(
                "{}: check name, members and ordered positive widths",
                g.name
            ));
        }
        match c.scope_kind.as_str() {
            "class"
                if managed == Some(true)
                    && !map.contains_key(&c.scope_id)
                    && classes.insert(g.name.to_lowercase()) =>
            {
                if let Some(pcb) = pcb
                    && pcb
                        .board
                        .routing
                        .classes
                        .iter()
                        .any(|k| k.name.eq_ignore_ascii_case(&g.name))
                {
                    return Err(format!(
                        "Rename the local {} class before synchronizing",
                        g.name
                    ));
                }
            }
            "source_net"
                if g.nets.len() == 1
                    && (board || c.scope_id == g.nets[0])
                    && singles.insert(g.nets[0]) => {}
            _ => return Err(format!("Duplicate or unsupported scope {}", g.name)),
        }
        for n in &g.nets {
            let name = map.get(n).ok_or_else(|| {
                format!(
                    "{}: membership changed or missing. Review and reassign members",
                    g.name
                )
            })?;
            if check_names && map.values().filter(|v| *v == name).count() != 1 {
                return Err(format!("Ambiguous net {name}"));
            }
        }
    }
    let defaults = WIDTH.map(|key| {
        rows.iter()
            .find(|c| c.rule_id == key && c.scope_kind == "project")
            .and_then(number)
    });
    if !defaults.into_iter().flatten().is_sorted() {
        return Err("All Nets width limits conflict".into());
    }
    for (id, name) in map {
        let cells = scoped(rows, id)?;
        let width = [0, 1, 2].map(|i| cells[i].as_ref().map(|v| v.0).or(defaults[i]));
        if !width.into_iter().flatten().is_sorted() {
            return Err(format!(
                "{name}: minimum, preferred and maximum widths conflict {cells:?}"
            ));
        }
    }
    for keys in VIA.chunks(3) {
        if !keys
            .iter()
            .filter_map(|key| rows.iter().find(|c| c.rule_id == *key).and_then(number))
            .is_sorted()
        {
            return Err(format!("Conflicting limits for {}", keys[1]));
        }
    }
    let pref = [1, 4].map(|i| rows.iter().find(|c| c.rule_id == VIA[i]).and_then(number));
    if let [Some(a), Some(b)] = pref
        && a <= b
    {
        return Err("Via diameter must exceed hole".into());
    }
    Ok(())
}
pub const VIA: [&str; 6] = [
    "VIA_DIAMETER_MIN",
    "VIA_DIAMETER_PREFERRED",
    "VIA_DIAMETER_MAX",
    "VIA_DRILL_MIN",
    "VIA_DRILL_PREFERRED",
    "VIA_DRILL_MAX",
];

pub fn native(s: &ProjectState) -> Result<(), String> {
    if !s.manifest.valid_workflow() {
        return Err("Unknown constraint workflow".into());
    }
    let flow = s.manifest.managed();
    let all = || {
        s.manifest
            .constraints
            .iter()
            .chain(&s.pcb.applied_constraints)
    };
    let reserved = all()
        .map(|c| c.id)
        .chain(
            all()
                .filter(|c| c.scope_kind != "class")
                .map(|c| c.scope_id),
        )
        .chain(s.manifest.documents.iter().map(|d| d.id))
        .chain([s.manifest.id, s.pcb.board.id])
        .chain(s.pcb.nets.iter().map(|n| n.id))
        .collect::<HashSet<_>>();
    if all().any(|c| c.scope_kind == "class" && reserved.contains(&c.scope_id)) {
        return Err("Class identity collides with another project object".into());
    }

    for (rows, pcb) in [
        (&s.manifest.constraints, None),
        (&s.pcb.applied_constraints, Some(&s.pcb)),
    ] {
        if flow.is_some()
            || rows.iter().any(|c| {
                c.rule_id == GROUP || matches!(c.scope_kind.as_str(), "class" | "source_net")
            })
        {
            validate(rows, flow, pcb, None)?;
        }
    }
    Ok(())
}
