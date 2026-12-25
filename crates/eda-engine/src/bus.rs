//! Bus lines carry named channels. Never put a trunk or the common end
//! of an entry into the scalar wire union-find.
mod expression;
mod migrated;
mod sections;
use crate::connectivity::{DisjointSet, compile_islands, on_segment};
use eda_model::{Id, Point, ProjectState, schematic::Bus};
pub use expression::{alias_uses, expression, group_expression, validate_aliases};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    pub base: String,
    pub harness: Option<Harness>,
    pub first: u32,
    pub last: u32,
}
pub use eda_model::schematic::Harness;
pub(crate) fn check_declaration(name: &str, exact: bool) -> Result<(), crate::EngineError> {
    if !exact && name.starts_with('@') && indexed(name) && Harness::read(name).is_none() {
        return Err(crate::EngineError::Hierarchy(
            "Invalid harness link, type or entry list".into(),
        ));
    }
    Ok(())
}
/// A KiCad name can look exactly like a range while naming an ordinary
/// wire or pin. Grouped sheet interfaces and global groups can also carry
/// member names without a drawn bus. A scalar contact retains its spelling.
pub fn declaration(state: &ProjectState, sheet: Id, point: Point, name: &str) -> bool {
    declaration_on(
        &state.schematic.sheets,
        state.manifest.exact_names(),
        sheet,
        point,
        name,
    ) || (state.manifest.exact_names()
        && detached_group(&state.schematic, &state.symbols, sheet, point, name))
}
fn detached_group(
    sch: &eda_model::Schematic,
    symbols: &eda_model::schematic::SymbolLibrary,
    sheet: Id,
    point: Point,
    name: &str,
) -> bool {
    group_expression(name)
        && !name.starts_with('@')
        && name.ends_with('}')
        && !sch.wires.iter().any(|w| {
            w.sheet_id == sheet && w.vertices.windows(2).any(|e| on_segment(point, e[0], e[1]))
        })
        && !sch
            .components
            .iter()
            .filter(|c| c.sheet_id == sheet)
            .any(|c| {
                symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == c.symbol_id)
                    .is_some_and(|s| {
                        s.pins.iter().any(|p| {
                            !p.hidden && crate::connectivity::pin_position(c, p.position) == point
                        })
                    })
            })
}
pub(crate) fn declaration_on(
    sheets: &[eda_model::Sheet],
    exact: bool,
    sheet: Id,
    point: Point,
    name: &str,
) -> bool {
    (indexed(name) || exact && group_expression(name))
        && (!exact
            || sheets
                .iter()
                .find(|page| page.id == sheet)
                .is_some_and(|page| on_trunk(&page.buses, point)))
}
fn on_trunk(buses: &[Bus], point: Point) -> bool {
    buses.iter().any(|b| !b.entry && hit(b, point))
}
pub(crate) fn terminal(
    exact: bool,
    buses: &[Bus],
    t: &eda_model::schematic::SheetTerminal,
) -> bool {
    (indexed(&t.name) || exact && group_expression(&t.name))
        && (!exact || on_trunk(buses, t.position))
}
pub fn label(state: &ProjectState, l: &eda_model::NetLabel) -> bool {
    if l.global && l.power.is_none() {
        declaration(state, l.sheet_id, l.position, &l.name)
    } else {
        declaration_on(
            &state.schematic.sheets,
            state.manifest.exact_names(),
            l.sheet_id,
            l.position,
            &l.name,
        )
    }
}
pub fn indexed(name: &str) -> bool {
    if name.starts_with('@') && name.contains('{') && name.contains(':') {
        return true;
    }
    name.split_once('[')
        .is_some_and(|(_, tail)| tail.contains("..") || tail.contains(':'))
}
pub fn parse(name: &str) -> Option<Range> {
    if let Some(h) = Harness::read(name) {
        return Some(Range {
            base: h.link.clone(),
            first: 0,
            last: h.members.len() as u32 - 1,
            harness: Some(h),
        });
    }
    if name.starts_with('@') && name.contains('{') {
        return None;
    }
    let (base, range) = name.strip_suffix(']')?.rsplit_once('[')?;
    let (a, b) = range.split_once("..")?;
    let number = |s: &str| {
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let (first, last) = (number(a)?, number(b)?);
    if base.is_empty()
        || base.contains(['[', ']'])
        || base.trim() != base
        || first.abs_diff(last) >= 65536
    {
        return None;
    }
    Some(Range {
        base: base.to_owned(),
        harness: None,
        first,
        last,
    })
}
impl Range {
    pub fn contains(&self, name: &str) -> bool {
        if let Some(h) = &self.harness {
            return h.members.iter().any(|m| m.eq_ignore_ascii_case(name));
        }
        name.to_lowercase()
            .strip_prefix(&self.base.to_lowercase())
            .is_some_and(|n| {
                n.parse::<u32>().is_ok_and(|i| {
                    i.to_string() == n
                        && (self.first.min(self.last)..=self.first.max(self.last)).contains(&i)
                })
            })
    }
    fn same(&self, other: &Range) -> bool {
        if self.harness.is_some() || other.harness.is_some() {
            return self
                .harness
                .as_ref()
                .zip(other.harness.as_ref())
                .is_some_and(|(a, b)| a.matches(b));
        }
        self.base.eq_ignore_ascii_case(&other.base)
            && ((self.first, self.last) == (other.first, other.last)
                || (self.first, self.last) == (other.last, other.first))
    }
}
pub fn hit(b: &Bus, p: Point) -> bool {
    b.vertices.windows(2).any(|w| on_segment(p, w[0], w[1]))
}
pub fn touches(a: &Bus, b: &Bus) -> bool {
    a.sheet_id == b.sheet_id
        && (a.vertices.iter().any(|&p| hit(b, p)) || b.vertices.iter().any(|&p| hit(a, p)))
}
/// Resolve only the physical trunk on this sheet. Crossings without a
/// junction, conflicting declarations and ordinary buses cannot supply a type.
pub fn harness_at(s: &eda_model::Schematic, sheet: Id, p: Point) -> Option<(Id, Harness)> {
    let page = s.sheets.iter().find(|page| page.id == sheet)?;
    let lines = page.buses.iter().filter(|b| !b.entry);
    let first = lines.clone().find(|b| hit(b, p))?;
    let mut trunk = vec![first];
    let mut pending: Vec<_> = lines.clone().filter(|b| b.id != first.id).collect();
    let mut next = 0;
    while next < trunk.len() {
        pending.retain(|b| {
            if touches(trunk[next], b) {
                trunk.push(*b);
                false
            } else {
                true
            }
        });
        next += 1;
    }
    if pending.iter().any(|b| hit(b, p)) {
        return None;
    }
    let mut found: Option<(Id, Harness)> = None;
    for label in s.labels.iter().filter(|l| {
        l.sheet_id == sheet && indexed(&l.name) && trunk.iter().any(|b| hit(b, l.position))
    }) {
        let h = Harness::read(&label.name)?;
        if pending.iter().any(|b| hit(b, label.position))
            || found.as_ref().is_some_and(|(_, other)| !other.matches(&h))
        {
            return None;
        }
        found = Some((label.id, h));
    }
    found
}

pub(super) struct ClassSource {
    pub sheet: Id,
    pub root: usize,
    pub name: String,
    pub harness: bool,
    pub section: bool,
    pub members: HashSet<Id>,
}
#[derive(Default)]
pub(crate) struct Analysis {
    groups: HashMap<usize, Group>,
    pub preferred: HashMap<Id, String>,
    pub unresolved: Option<String>,
    pub sources: Vec<ClassSource>,
    pub joins: Vec<(Id, Id)>,
    pub errors: Vec<(Id, Id, Point, bool, String)>,
    pub taps: HashSet<(Id, Id)>,
    /// Resolved direct wire ends, for scalar interface diagnostics only.
    pub member_ends: HashSet<(Id, Point)>,
    // Direct contacts have no entry ID. Count them separately, using
    // the island label because an extension may replace the touching wire.
    direct: HashMap<(Id, Option<Id>), usize>,
}

impl Analysis {
    /// A connected edit may move an existing diagnostic with its object.
    /// Preserve the affected objects, kinds and multiplicities, including
    /// invalid direct taps which never enter the set of resolved members.
    pub(crate) fn same_connections(&self, other: &Self) -> bool {
        fn diagnostics(a: &Analysis) -> Vec<(Id, Id, bool, &str)> {
            let mut keys: Vec<_> = a
                .errors
                .iter()
                .map(|(sheet, id, _, warning, text)| (*sheet, *id, *warning, text.as_str()))
                .collect();
            keys.sort_unstable();
            keys
        }
        self.taps == other.taps
            && self.direct == other.direct
            && diagnostics(self) == diagnostics(other)
    }
}

pub(crate) fn analyze(state: &ProjectState) -> Analysis {
    let sch = &state.schematic;
    let mut out = Analysis::default();
    let possible =
        |name: &str| indexed(name) || state.manifest.exact_names() && group_expression(name);
    if !sch.sheets.iter().any(|s| {
        !s.buses.is_empty()
            || s.ports.iter().any(|p| possible(&p.name))
            || s.symbols
                .iter()
                .flat_map(|v| &v.entries)
                .any(|p| possible(&p.name))
    }) && !sch.labels.iter().any(|l| possible(&l.name))
    {
        return out;
    }
    let physical = compile_islands(state, false);
    let mut names = HashMap::new();
    // Physical channel expansion can decorate a compiled net name. Bus
    // membership always follows the spelling on the source drawing.
    let labels: HashMap<_, _> = sch
        .labels
        .iter()
        .filter(|l| !l.is_power_flag() && !label(state, l))
        .map(|l| (l.id, l.name.as_str()))
        .collect();
    let exact = crate::connectivity::power_names(state);
    let migrated = state.manifest.exact_names();
    let mut island = HashMap::new();
    for (index, net) in physical.iter().enumerate() {
        let mut attached = net
            .drawing_ids
            .iter()
            .filter_map(|id| labels.get(id).map(|name| (*id, *name)));
        let unique = attached.next().filter(|(_, name)| {
            attached.all(|(_, other)| {
                if migrated {
                    return *name == other;
                }
                crate::connectivity::name_key(name, &exact)
                    == crate::connectivity::name_key(other, &exact)
            })
        });
        for &obj in &net.drawing_ids {
            island.insert(obj, index);
            if let Some((id, name)) = unique {
                names.insert(obj, (name, id));
            }
        }
    }
    let lines: Vec<_> = sch
        .sheets
        .iter()
        .flat_map(|s| &s.buses)
        .filter(|b| !b.entry)
        .collect();
    let mut graph = DisjointSet::new(lines.len());
    for (i, b) in lines.iter().enumerate() {
        for (j, a) in lines[..i].iter().enumerate() {
            if touches(a, b) {
                graph.join(j, i)
            }
        }
    }
    let roots: Vec<_> = (0..lines.len()).map(|i| graph.root(i)).collect();
    let root_at = |sheet: Id, p: Point| {
        let mut hits = lines
            .iter()
            .enumerate()
            .filter(|(_, b)| b.sheet_id == sheet && hit(b, p))
            .map(|(i, _)| roots[i]);
        let first = hits.next()?;
        hits.all(|i| i == first).then_some(first)
    };
    if migrated {
        return migrated::analyze(state, &lines, &roots, &root_at, &names, &island);
    }
    let mut ranges = HashMap::<usize, Range>::new();
    let mut invalid = HashSet::new();
    let mut globals = HashMap::new();
    // Register definitions before checking contact. A third contradictory
    // definition must invalidate even previously matched pairs of that type.
    let mut definitions = HashMap::new();
    let mut conflicts = HashSet::new();
    for (sheet, id, point, name) in sch
        .labels
        .iter()
        .map(|l| (l.sheet_id, l.id, l.position, &l.name))
        .chain(sch.sheets.iter().flat_map(|page| {
            page.ports
                .iter()
                .chain(page.symbols.iter().flat_map(|sym| &sym.entries))
                .map(|t| (page.id, t.id, t.position, &t.name))
        }))
    {
        let Some(h) = Harness::fields(name) else {
            continue;
        };
        let key = h.kind.to_ascii_lowercase();
        let signature = h.signature();
        if !h.valid()
            || definitions
                .insert(key.clone(), signature.clone())
                .is_some_and(|other| other != signature)
        {
            conflicts.insert(key);
            out.errors.push((
                sheet,
                id,
                point,
                false,
                format!(
                    "Inconsistent harness entries or invalid declaration for {}",
                    h.kind
                ),
            ));
        }
    }
    let runs = sections::runs(&lines);
    let run_at = |sheet, point| {
        let mut hits = lines
            .iter()
            .enumerate()
            .filter(|(_, b)| b.sheet_id == sheet && hit(b, point))
            .map(|(j, _)| runs[j]);
        let first = hits.next()?;
        hits.all(|j| j == first).then_some(first)
    };
    let mut declarations = Vec::new();
    let mut sections = HashMap::<usize, Range>::new();
    let mut edges = Vec::new();
    // Process widest declarations first, even when branches were drawn earlier.
    let mut ordered: Vec<_> = sch.labels.iter().filter(|l| label(state, l)).collect();
    ordered.sort_by_cached_key(|l| {
        std::cmp::Reverse(parse(&l.name).map(|r| r.first.abs_diff(r.last)))
    });
    for l in ordered {
        let Some(i) = root_at(l.sheet_id, l.position) else {
            out.errors.push((
                l.sheet_id,
                l.id,
                l.position,
                false,
                "Bus label needs one unambiguous bus line".into(),
            ));
            continue;
        };
        let Some(range) = parse(&l.name) else {
            invalid.insert(i);
            out.errors.push((
                l.sheet_id,
                l.id,
                l.position,
                false,
                format!("Invalid bus range {}", l.name),
            ));
            continue;
        };
        if let Some(h) = &range.harness {
            if conflicts.contains(&h.kind.to_ascii_lowercase()) || l.global {
                invalid.insert(i);
            }
            if l.global {
                out.errors.push((
                    l.sheet_id,
                    l.id,
                    l.position,
                    false,
                    "Global harness labels are unsupported".into(),
                ));
            }
        }
        let parent = ranges.entry(i).or_insert_with(|| range.clone());
        let section = !range.same(parent);
        let run = run_at(l.sheet_id, l.position);
        let assigned = run.and_then(|r| sections.get(&r));
        if (section && (!parent.includes(&range) || run.is_none()))
            || assigned.is_some_and(|other| !other.same(&range))
        {
            invalid.insert(i);
            out.errors.push((
                l.sheet_id,
                l.id,
                l.position,
                false,
                "Conflicting bus ranges · put a contained section on a separate branch".into(),
            ));
        } else {
            if range.harness.is_none()
                && (range.first < range.last) != (parent.first < parent.last)
                && range.first != range.last
            {
                out.errors.push((
                    l.sheet_id,
                    l.id,
                    l.position,
                    true,
                    "Mismatched bus label ordering".into(),
                ));
            }
            if let Some(run) = run {
                sections.entry(run).or_insert_with(|| range.clone());
            }
            declarations.push((i, l, range.clone()));
        }
        if l.global
            && Harness::fields(&l.name).is_none()
            && let Some(j) = globals.insert(state.manifest.signal_key(&l.name), i)
        {
            edges.push((i, j, range));
            graph.join(i, j)
        }
        out.taps.insert((lines[i].id, l.id));
    }
    for i in 0..lines.len() {
        let b = lines[i];
        if roots[i] == i && !ranges.contains_key(&i) {
            out.errors.push((
                b.sheet_id,
                b.id,
                b.vertices[0],
                false,
                "Bus needs a range label such as D[0..7]".into(),
            ));
        }
    }
    let range_at = |i, sheet, point| {
        run_at(sheet, point)
            .and_then(|r| sections.get(&r))
            .or_else(|| ranges.get(&i))
    };
    let mut ports = HashMap::new();
    for page in &sch.sheets {
        for t in page
            .ports
            .iter()
            .chain(page.symbols.iter().flat_map(|v| &v.entries))
            .filter(|t| terminal(false, &page.buses, t))
        {
            if let Some(i) = root_at(page.id, t.position)
                && !invalid.contains(&i)
                && let Some(r) = range_at(i, page.id, t.position)
                && parse(&t.name).is_some_and(|v| v.same(r) && v.first == r.first)
            {
                ports.insert(t.id, i);
                out.taps.insert((lines[i].id, t.id));
            } else {
                out.errors.push((
                    page.id,
                    t.id,
                    t.position,
                    false,
                    if let Some(h) = Harness::fields(&t.name) {
                        format!(
                            "{} needs a harness with matching link, type and entries",
                            h.caption()
                        )
                    } else {
                        format!("{} requires a bus with matching label and order", t.name)
                    },
                ));
            }
        }
    }
    for sym in sch.sheets.iter().flat_map(|s| &s.symbols) {
        if let Some(child) = sch.sheets.iter().find(|s| s.id == sym.child) {
            for t in &sym.entries {
                if let Some(&i) = ports.get(&t.id)
                    && let Some(port) = child.ports.iter().find(|p| p.matches_name(&t.name, false))
                    && let Some(&j) = ports.get(&port.id)
                {
                    edges.push((i, j, parse(&t.name).unwrap()));
                    graph.join(i, j);
                }
            }
        }
    }
    for (i, b) in lines.iter().enumerate() {
        let group = out.groups.entry(graph.root(i)).or_default();
        group.drawings.insert(b.id);
    }
    for (&terminal, &i) in &ports {
        out.groups
            .entry(graph.root(i))
            .or_default()
            .drawings
            .insert(terminal);
    }
    for l in &sch.labels {
        if let Some(i) = root_at(l.sheet_id, l.position) {
            if label(state, l) {
                out.groups
                    .entry(graph.root(i))
                    .or_default()
                    .drawings
                    .insert(l.id);
            } else if !l.is_power_flag()
                && !sch.wires.iter().any(|w| {
                    w.sheet_id == l.sheet_id
                        && w.vertices
                            .windows(2)
                            .any(|e| on_segment(l.position, e[0], e[1]))
                })
            {
                out.errors.push((
                    l.sheet_id,
                    l.id,
                    l.position,
                    false,
                    if ranges.get(&i).is_some_and(|r| r.harness.is_some()) {
                        "Harness net name overrides are unsupported"
                    } else {
                        "A bus requires a range label, not a scalar name"
                    }
                    .into(),
                ));
            }
        }
    }
    let mut links = HashMap::new();
    let mut channels = HashMap::new();
    let mut used = Vec::new();

    for page in &sch.sheets {
        let wires: Vec<_> = sch.wires.iter().filter(|w| w.sheet_id == page.id).collect();
        let mut taps = vec![];
        for entry in page.buses.iter().filter(|b| b.entry) {
            let [a, b] = [entry.vertices[0], entry.vertices[1]];
            let mut ends = wires
                .iter()
                .filter(|w| w.vertices.windows(2).any(|e| on_segment(b, e[0], e[1])));
            if let (Some(i), Some(w)) = (root_at(page.id, a), ends.next())
                && ends.all(|other| island.get(&w.id) == island.get(&other.id))
            {
                out.groups
                    .entry(graph.root(i))
                    .or_default()
                    .drawings
                    .insert(entry.id);
                taps.push((i, w.id, entry.id, b, a));
                out.taps.insert((lines[i].id, entry.id));
            } else {
                out.errors.push((
                    page.id,
                    entry.id,
                    a,
                    false,
                    "Connect the entry from a bus to a labeled wire".into(),
                ));
            }
        }
        for w in wires {
            for &p in w.vertices.first().into_iter().chain(w.vertices.last()) {
                if let Some(i) = root_at(page.id, p) {
                    let label = names.get(&w.id).map(|&(_, id)| id);
                    *out.direct.entry((lines[i].id, label)).or_default() += 1;
                    taps.push((i, w.id, w.id, p, p))
                } else if lines.iter().any(|b| b.sheet_id == page.id && hit(b, p)) {
                    out.errors.push((
                        page.id,
                        w.id,
                        p,
                        false,
                        "Ambiguous bus crossing at wire end".into(),
                    ));
                }
            }
        }
        for (i, wire, obj, p, at) in taps {
            if invalid.contains(&i) {
                continue;
            }
            let Some(r) = range_at(i, page.id, at) else {
                continue;
            };
            let Some(&(name, label)) = names.get(&wire) else {
                out.errors.push((
                    page.id,
                    obj,
                    p,
                    false,
                    "Bus member requires one unambiguous net label".into(),
                ));
                continue;
            };
            if !r.contains(name) {
                out.errors.push((
                    page.id,
                    obj,
                    p,
                    false,
                    if let Some(h) = &r.harness {
                        format!("{name} is not an entry of {}", h.kind)
                    } else {
                        format!("{name} is outside {}[{}..{}]", r.base, r.first, r.last)
                    },
                ));
                continue;
            }
            // The member belongs to the labeled island, not the particular
            // segment touching the bus. A connected drag can insert a new
            // extension there. Preserve each entry's association as well.
            out.taps.insert((lines[i].id, label));
            if obj != wire {
                out.taps.insert((obj, label));
            } else {
                out.member_ends.insert((page.id, p));
            }
            out.groups
                .entry(graph.root(i))
                .or_default()
                .members
                .insert(label);
            let key = crate::connectivity::name_key(name, &exact);
            let channel = channels
                .entry(key.clone())
                .or_insert_with(|| {
                    let mut d = DisjointSet::new(lines.len());
                    for (a, b, r) in &edges {
                        if r.contains(name) {
                            d.join(*a, *b)
                        }
                    }
                    d
                })
                .root(i);
            used.push((channel, label, name, key.clone()));
            if let Some(prev) = links.insert((channel, key), label) {
                out.joins.push((prev, label))
            }
        }
    }
    for (i, l, r) in &declarations {
        let root = graph.root(*i);
        let section = declarations
            .iter()
            .any(|(j, _, parent)| graph.root(*j) == root && !r.same(parent) && parent.includes(r));
        let members = used
            .iter()
            .filter(|(channel, _, name, key)| {
                r.contains(name)
                    && channels
                        .get_mut(key)
                        .is_some_and(|d| d.root(*i) == *channel)
            })
            .map(|(_, id, _, _)| *id)
            .collect();
        out.sources.push(ClassSource {
            sheet: l.sheet_id,
            root,
            name: r
                .harness
                .as_ref()
                .map_or_else(|| l.name.clone(), |h| h.link.clone()),
            harness: r.harness.is_some(),
            section,
            members,
        });
    }
    out
}

/// A connected drag of a trunk includes its branches, entries and range labels.
pub(crate) fn drag_group(state: &ProjectState, ids: &[Id]) -> Vec<Id> {
    let mut group = ids.to_vec();
    for page in &state.schematic.sheets {
        let on_line = |ids: &[Id], p| {
            page.buses
                .iter()
                .any(|b| !b.entry && ids.contains(&b.id) && hit(b, p))
        };
        loop {
            let n = group.len();
            for b in &page.buses {
                if !group.contains(&b.id)
                    && if b.entry {
                        on_line(&group, b.vertices[0])
                    } else {
                        page.buses
                            .iter()
                            .any(|a| !a.entry && group.contains(&a.id) && touches(a, b))
                    }
                {
                    group.push(b.id)
                }
            }
            if n == group.len() {
                break;
            }
        }
        for l in &state.schematic.labels {
            if l.sheet_id == page.id
                && label(state, l)
                && !group.contains(&l.id)
                && on_line(&group, l.position)
            {
                group.push(l.id)
            }
        }
    }
    group
}

/// A terminal at an interior junction needs a separate branch. Subsequent
/// drags refit that branch in place, retaining its ID, width and color.
pub(crate) fn extend_interfaces(
    old: &eda_model::Schematic,
    exact: bool,
    new: &mut eda_model::Schematic,
    sheet: Id,
    optimize: bool,
) -> Result<Vec<Id>, crate::EngineError> {
    let mut changed = vec![];
    let Some(page) = old
        .sheets
        .iter()
        .find(|p| p.id == sheet && !p.buses.is_empty())
    else {
        return Ok(changed);
    };
    let target = new
        .sheets
        .iter_mut()
        .find(|p| p.id == sheet)
        .ok_or(crate::EngineError::UnknownId)?;
    for t in page
        .ports
        .iter()
        .chain(page.symbols.iter().flat_map(|s| &s.entries))
        .filter(|t| terminal(exact, &page.buses, t))
    {
        let Some(point) = target
            .ports
            .iter()
            .chain(target.symbols.iter().flat_map(|s| &s.entries))
            .find(|n| n.id == t.id)
            .map(|n| n.position)
        else {
            continue;
        };
        let Some(b) = page.buses.iter().find(|b| !b.entry && hit(b, t.position)) else {
            continue;
        };
        let Some(line) = target.buses.iter().find(|a| a.id == b.id) else {
            continue;
        };
        if point == t.position && hit(line, point) {
            continue;
        }
        let at = if hit(line, t.position)
            && (changed.contains(&line.id) || line.vertices == b.vertices)
        {
            t.position
        } else {
            let idx = b
                .vertices
                .iter()
                .position(|&p| p == t.position)
                .ok_or(crate::EngineError::ConnectivityChanged)?;
            *line
                .vertices
                .get(idx)
                .ok_or(crate::EngineError::ConnectivityChanged)?
        };
        if at == point {
            continue;
        }
        if optimize {
            let fixed: HashSet<_> = new
                .labels
                .iter()
                .filter(|l| {
                    l.sheet_id == sheet
                        && (indexed(&l.name) || exact && group_expression(&l.name))
                        && (!exact || on_trunk(&target.buses, l.position))
                })
                .map(|l| l.position)
                .chain(
                    new.wires
                        .iter()
                        .filter(|w| w.sheet_id == sheet)
                        .flat_map(|w| {
                            w.vertices
                                .first()
                                .into_iter()
                                .chain(w.vertices.last())
                                .copied()
                        }),
                )
                .chain(
                    target
                        .ports
                        .iter()
                        .chain(target.symbols.iter().flat_map(|s| &s.entries))
                        .filter(|other| other.id != t.id && terminal(exact, &page.buses, other))
                        .map(|other| other.position),
                )
                .collect();
            if let Some((mut vertices, mut retired)) =
                crate::schematic_selection::refit_bus(target, line, fixed, at, point)?
            {
                // Retain the oldest record in drawing order so the bus group
                // keeps its identity when consuming previous drag extensions.
                retired.insert(line.id);
                let id = target
                    .buses
                    .iter()
                    .find(|b| retired.contains(&b.id))
                    .ok_or(crate::EngineError::UnknownId)?
                    .id;
                retired.remove(&id);
                target.buses.retain(|b| !retired.contains(&b.id));
                changed.extend(retired);
                let updated = target
                    .buses
                    .iter_mut()
                    .find(|l| l.id == id)
                    .ok_or(crate::EngineError::UnknownId)?;
                if id != b.id
                    && (vertices.last() == updated.vertices.first()
                        || vertices.first() == updated.vertices.last())
                {
                    vertices.reverse();
                }
                updated.vertices = vertices;
                if !updated.valid() {
                    return Err(crate::EngineError::InvalidGeometry);
                }
                changed.push(id);
                continue;
            }
        }
        if hit(line, point) {
            continue;
        }
        let mut vertices = vec![at, Point::new(point.x, at.y), point];
        vertices.dedup();
        let link = Bus {
            id: Id::new_v4(),
            vertices,
            ..line.clone()
        };
        if !link.valid() {
            return Err(crate::EngineError::InvalidGeometry);
        }
        changed.push(link.id);
        target.buses.push(link);
    }
    Ok(changed)
}

/// Linked trunk drawings and the physical labels of their resolved members.
/// Never include a bus in the scalar compiler just to support navigation.
#[derive(Default, Clone)]
pub struct Group {
    pub drawings: HashSet<Id>,
    pub members: HashSet<Id>,
}
pub fn groups(state: &ProjectState) -> Vec<Group> {
    analyze(&crate::channels::expanded(state))
        .groups
        .into_values()
        .collect()
}
pub fn as_wire(b: &Bus) -> eda_model::Wire {
    eda_model::Wire {
        id: b.id,
        sheet_id: b.sheet_id,
        width_um: Some(b.width_um as u16),
        color: b.color,
        vertices: b.vertices.clone(),
    }
}
pub fn find(s: &ProjectState, id: Id) -> Option<&Bus> {
    s.schematic
        .sheets
        .iter()
        .flat_map(|p| &p.buses)
        .find(|b| b.id == id)
}
/// Isolate the trunk geometry so crossings with scalar wires and scalar
/// junctions cannot create nodes during a cut, branch split or cleanup.
pub(crate) fn geometry(s: &ProjectState) -> ProjectState {
    let mut view = s.clone();
    // Unlike scalar drawings, an inline bus vertex at a crossing is
    // an explicit connection. Use all vertices, matching touches() and paint.
    view.manifest
        .extensions
        .remove("extension.schematic_connectivity");
    let sch = &mut view.schematic;
    sch.components.clear();
    sch.labels.clear();
    sch.junctions.clear();
    sch.wires.clear();
    for page in &mut sch.sheets {
        sch.wires.extend(
            page.buses
                .drain(..)
                .filter(|b| !b.entry)
                .map(|b| as_wire(&b)),
        );
        page.ports.clear();
        page.symbols.clear();
    }
    view
}
pub(crate) fn store_geometry(s: &mut ProjectState, view: ProjectState) {
    let mut paths: HashMap<_, _> = view
        .schematic
        .wires
        .into_iter()
        .map(|w| (w.id, w))
        .collect();
    for page in &mut s.schematic.sheets {
        page.buses.retain_mut(|b| {
            if b.entry {
                return true;
            }
            let Some(w) = paths.remove(&b.id) else {
                return false;
            };
            b.vertices = w.vertices;
            true
        });
        for w in paths.values().filter(|w| w.sheet_id == page.id) {
            page.buses.push(Bus {
                id: w.id,
                sheet_id: w.sheet_id,
                width_um: u32::from(w.width_um.expect("trunk width")),
                color: w.color,
                vertices: w.vertices.clone(),
                entry: false,
            });
        }
    }
}
pub(crate) fn cleanup(
    old: &ProjectState,
    s: &mut ProjectState,
    ids: &mut Vec<Id>,
    optimize: bool,
    split: bool,
) {
    if !ids.iter().any(|&id| {
        [old, &*s]
            .iter()
            .any(|v| find(v, id).is_some_and(|b| !b.entry))
    }) {
        return;
    }
    let prior = geometry(old);
    let mut view = geometry(s);
    if optimize {
        // Protect explicit inline junctions at bus crossings, even when
        // the scalar representation treats both runs as uninterrupted.
        for w in &view.schematic.wires {
            for &position in w.vertices.iter().skip(1).take(w.vertices.len() - 2) {
                if s.schematic.sheets.iter().flat_map(|p| &p.buses).any(|b| {
                    b.id != w.id && b.sheet_id == w.sheet_id && !b.entry && hit(b, position)
                }) {
                    view.schematic.junctions.push(eda_model::Junction {
                        id: Id::new_v4(),
                        sheet_id: w.sheet_id,
                        position,
                    });
                }
            }
        }
        crate::wire_cleanup::normalize(&prior, &mut view, ids);
    }
    if split {
        let nodes = crate::connectivity::schematic_junctions(&prior)
            .into_iter()
            .collect();
        crate::wire_edit::split_new_branches(&mut view, &nodes, ids);
    }
    store_geometry(s, view);
}
