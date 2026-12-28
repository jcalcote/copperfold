//! Native structure and shared per-cell resolution for transferred requirements.
use crate::{Constraint, Id, Layer, Pcb, ProjectState, Unit, units::parse_length};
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
    pub width: Width,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<(Layer, Width)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<Stack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<Id>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Original compiled membership retained alongside mapped PCB net IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compiled: Vec<Id>,
    /// ECO correspondence as reviewed, independent of mutable names and
    /// of the current source design. Verify both membership lists against it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mapping: Vec<(Id, Id)>,
}
pub type Width = [Option<i64>; 3];
pub const SET: &str = "width_set";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    pub board: Id,
    pub layers: Vec<(Layer, bool)>,
}
impl Stack {
    pub fn linked(s: &ProjectState) -> Option<Self> {
        (!s.pcb.id.is_nil()
            && !s.pcb.board.id.is_nil()
            && s.manifest
                .documents
                .iter()
                .any(|d| d.kind == crate::DocumentKind::Pcb && d.id == s.pcb.id))
        .then(|| Self::new(&s.pcb))
    }
    pub fn new(p: &Pcb) -> Self {
        let b = &p.board;
        Self {
            board: b.id,
            layers: if p.id.is_nil() || b.id.is_nil() {
                Vec::new()
            } else {
                b.layers().into_iter().map(|l| (l, b.signal(l))).collect()
            },
        }
    }
}
pub fn definition(rows: &[Constraint], id: Id) -> Option<Group> {
    rows.iter()
        .find(|r| r.scope_kind == SET && r.scope_id == id)
        .and_then(group)
}
impl Group {
    pub fn record_mapping(&mut self) {
        self.mapping = self
            .compiled
            .iter()
            .copied()
            .zip(self.nets.iter().copied())
            .collect();
    }
    fn mapping_matches(&self, c: &Constraint) -> bool {
        self.mapping.len() == self.nets.len()
            && self.compiled.len() == self.nets.len()
            && (c.scope_kind != "source_net" || self.compiled == [c.scope_id])
            && self.mapping.iter().copied().eq(self
                .compiled
                .iter()
                .copied()
                .zip(self.nets.iter().copied()))
    }
    pub fn empty(&self) -> bool {
        self.width == [None; 3] && self.layers.is_empty() && self.set.is_none()
    }
    pub fn local(&self, layer: Option<Layer>) -> Width {
        match layer {
            None => self.width,
            Some(l) => self
                .layers
                .iter()
                .find(|(k, _)| *k == l)
                .map_or([None; 3], |x| x.1),
        }
    }
    pub fn set_cell(&mut self, layer: Option<Layer>, index: usize, v: Option<i64>) {
        if let Some(l) = layer {
            let mut cells = self.local(layer);
            cells[index] = v;
            self.layers.retain(|(k, _)| *k != l);
            if cells != [None; 3] {
                self.layers.push((l, cells));
                self.layers.sort_by_key(|x| x.0.bit());
            }
        } else {
            self.width[index] = v
        }
    }
    /// Resolve only this scope's contributions. A local aggregate masks even
    /// a more specific layer value from the attached set.
    pub fn contributions(&self, rows: &[Constraint], layer: Option<Layer>) -> Cells {
        let shared = self.set.and_then(|id| definition(rows, id));
        let from = |g: &Group, i: usize| {
            let local = g.local(layer)[i];
            local.or(g.width[i]).map(|v| {
                (
                    v,
                    format!(
                        "{}{}",
                        g.name,
                        if layer.is_some() && local.is_some() {
                            " · layer"
                        } else {
                            ""
                        }
                    ),
                )
            })
        };
        std::array::from_fn(|i| {
            from(self, i).or_else(|| {
                shared
                    .as_ref()
                    .and_then(|g| from(g, i))
                    .map(|(v, n)| (v, format!("{} · Set {n}", self.name)))
            })
        })
    }
    pub fn materialize(&mut self, rows: &[Constraint]) {
        if let Some(g) = self.set.take().and_then(|id| definition(rows, id)) {
            for (l, cells) in g.layers {
                for (i, v) in cells.into_iter().enumerate() {
                    if self.width[i].is_none() && self.local(Some(l))[i].is_none() && v.is_some() {
                        self.set_cell(Some(l), i, v);
                        self.stack = g.stack.clone();
                    }
                }
            }
            for (cell, v) in self.width.iter_mut().zip(g.width) {
                *cell = cell.or(v);
            }
        }
    }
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
pub type Cells = [Option<(i64, String)>; 3];
pub fn scoped(rows: &[Constraint], id: Id) -> Result<Cells, String> {
    scoped_on(rows, id, None)
}
pub fn scoped_on(rows: &[Constraint], id: Id, layer: Option<Layer>) -> Result<Cells, String> {
    let mut result: Cells = Default::default();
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
                if (!g.mapping.is_empty() || !g.compiled.is_empty()) && !g.mapping_matches(c) {
                    return Err(format!(
                        "{}: inconsistent applied width membership. Refresh the ECO.",
                        g.name
                    ));
                }
                for (i, v) in g.contributions(rows, layer).into_iter().enumerate() {
                    if let Some((v, owner)) = v {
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
                        result[i] = Some((v, owner));
                    }
                }
            }
        }
    }
    Ok(result)
}

pub fn project_cells(rows: &[Constraint], layer: Option<Layer>) -> Cells {
    let mut cells = rows
        .iter()
        .find(|c| c.scope_kind == "project" && c.rule_id == GROUP)
        .and_then(group)
        .map(|g| g.contributions(rows, layer))
        .unwrap_or_default();
    for (i, key) in WIDTH.iter().enumerate() {
        if let Some(v) = rows
            .iter()
            .find(|c| c.scope_kind == "project" && c.rule_id == *key)
            .and_then(number)
        {
            cells[i] = Some((v, "All Nets".into()));
        }
    }
    cells
}
fn representable(n: i64) -> bool {
    n > 0 && crate::dimension::scalar(n, None).native() == n
}
pub fn valid_width(w: Width) -> bool {
    w.into_iter().flatten().is_sorted() && w.into_iter().flatten().all(representable)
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
    let mut mapped = BTreeMap::new();
    let mut reverse = BTreeMap::new();
    let mut sets = HashSet::new();
    let mut layers = vec![None];
    for g in rows.iter().filter_map(group) {
        for (l, _) in g.layers {
            if !layers.contains(&Some(l)) {
                layers.push(Some(l))
            }
        }
    }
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
            if matches!(c.scope_kind.as_str(), "class" | "source_net" | SET) {
                return Err(format!("Unsupported synchronized rule {}", c.rule_id));
            }
            if (WIDTH.contains(&c.rule_id.as_str()) || VIA.contains(&c.rule_id.as_str()))
                && number(c).is_none_or(|v| {
                    v <= 0 || (WIDTH.contains(&c.rule_id.as_str()) && !representable(v))
                })
            {
                return Err(format!("Invalid {} value", c.rule_id));
            }

            continue;
        }
        let g = group(c).ok_or("Invalid synchronized group")?;
        if !board && !g.mapping.is_empty() {
            return Err("Applied width mappings cannot be supplied as source rules".into());
        }
        // Pre-layer files stored only the aggregate triple and PCB member IDs.
        let legacy = g.compiled.is_empty()
            && g.mapping.is_empty()
            && g.layers.is_empty()
            && g.set.is_none()
            && g.comment.is_empty();
        if board
            && !legacy
            && (!g.mapping_matches(c)
                || g.mapping.iter().any(|&(source, target)| {
                    mapped.insert(source, target).is_some_and(|id| id != target)
                        || reverse
                            .insert(target, source)
                            .is_some_and(|id| id != source)
                }))
        {
            return Err(format!(
                "{}: inconsistent compiled and PCB width membership. Restore the board or repeat transfer.",
                g.name
            ));
        }
        if c.unit != "native"
            || managed.is_none()
            || c.scope_id.is_nil()
            || g.nets.iter().any(Id::is_nil)
            || g.name.is_empty()
            || g.name.trim() != g.name
            || g.name.chars().any(char::is_control)
            || (g.nets.is_empty() != matches!(c.scope_kind.as_str(), "project" | SET))
            || (!g.compiled.is_empty()
                && (!board
                    || g.compiled.len() != g.nets.len()
                    || g.compiled.iter().any(Id::is_nil)
                    || g.compiled.iter().collect::<HashSet<_>>().len() != g.compiled.len()))
            || g.nets.iter().collect::<HashSet<_>>().len() != g.nets.len()
            || !valid_width(g.width)
        {
            return Err(format!(
                "{}: check name, members and ordered positive widths",
                g.name
            ));
        }
        if (managed != Some(true)
            && (g.stack.is_some() || g.set.is_some() || !g.comment.is_empty()))
            || g.set.is_some_and(|id| definition(rows, id).is_none())
            || (g.stack.is_some() != (c.scope_kind == SET || !g.layers.is_empty()))
            || g.stack.as_ref().is_some_and(|stack| {
                stack.board.is_nil()
                    || stack.layers.is_empty()
                    || pcb.is_some_and(|p| Stack::new(p) != *stack)
            })
        {
            return Err(format!(
                "{}: missing Constraint Set or incompatible stack. Restore the signal layers or clear assignments before changing stack.",
                g.name
            ));
        }
        let mut seen = HashSet::new();
        for (l, w) in &g.layers {
            if !seen.insert(l.bit())
                || *w == [None; 3]
                || !valid_width(*w)
                || !g
                    .stack
                    .as_ref()
                    .is_some_and(|stack| stack.layers.contains(&(*l, true)))
            {
                return Err(format!(
                    "{}: invalid, duplicate or non-signal layer {}",
                    g.name,
                    l.key()
                ));
            }
        }
        for &layer in &layers {
            if !valid_width(g.contributions(rows, layer).map(|x| x.map(|x| x.0))) {
                return Err(format!(
                    "{}: minimum, preferred and maximum widths conflict on {layer:?}",
                    g.name
                ));
            }
        }
        match c.scope_kind.as_str() {
            SET if managed == Some(true)
                && !map.contains_key(&c.scope_id)
                && sets.insert(g.name.to_lowercase())
                && g.set.is_none()
                && !g.empty()
                && g.comment.is_empty()
                && (!board
                    || rows
                        .iter()
                        .filter_map(group)
                        .any(|other| other.set == Some(c.scope_id))) => {}
            "project"
                if managed == Some(true)
                    && g.name == "All Nets"
                    && !rows.iter().any(|r| {
                        r.scope_kind == "project" && WIDTH.contains(&r.rule_id.as_str())
                    }) => {}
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
    for layer in layers {
        let defaults = project_cells(rows, layer).map(|v| v.map(|v| v.0));
        if !valid_width(defaults) {
            return Err("All Nets width limits conflict".into());
        }
        for (&id, name) in &map {
            let cells = scoped_on(rows, id, layer)?;
            let width = [0, 1, 2].map(|i| cells[i].as_ref().map(|v| v.0).or(defaults[i]));
            if !valid_width(width) {
                return Err(format!(
                    "{name}: minimum, preferred and maximum widths conflict {cells:?} on {layer:?}"
                ));
            }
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
    for c in &s.manifest.constraints {
        if c.scope_kind == "project" && c.rule_id == GROUP && c.scope_id != s.manifest.id {
            return Err("Foreign All Nets scope".into());
        }
        if let Some(g) = group(c)
            && g.stack.is_some_and(|stack| Some(stack) != Stack::linked(s))
        {
            return Err(format!(
                "{}: stack changed. Restore the original stack or remove layer widths and sets and synchronize first.",
                g.name
            ));
        }
    }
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
                .filter(|c| !matches!(c.scope_kind.as_str(), "class" | SET))
                .map(|c| c.scope_id),
        )
        .chain(s.manifest.documents.iter().map(|d| d.id))
        .chain([s.manifest.id, s.pcb.board.id])
        .chain(s.pcb.nets.iter().map(|n| n.id))
        .collect::<HashSet<_>>();
    if all()
        .any(|c| matches!(c.scope_kind.as_str(), "class" | SET) && reserved.contains(&c.scope_id))
    {
        return Err("Class identity collides with another project object".into());
    }

    if all().any(|r| {
        r.scope_kind == SET && all().any(|c| c.scope_id == r.scope_id && c.scope_kind != SET)
    }) {
        return Err("Constraint Set identity collision".into());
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
