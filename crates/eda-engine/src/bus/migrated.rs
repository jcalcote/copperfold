//! KiCad bus members are named nets in local sheet scope, even without
//! graphical entries. Terminals constrain which *fields* can cross. Keep
//! the drawing graph separate from the graph of individual conductors.
use super::*;
use expression::{Expression, Key};
use std::collections::{BTreeMap, BTreeSet};

struct Site<'a> {
    root: usize,
    sheet: Id,
    id: Id,
    name: &'a str,
    point: Point,
    expr: Expression,
    label: bool,
    global: bool,
    port: bool,
}

pub(super) fn analyze(
    state: &ProjectState,
    lines: &[&Bus],
    roots: &[usize],
    root_at: &impl Fn(Id, Point) -> Option<usize>,
    names: &HashMap<Id, (&str, Id)>,
    island: &HashMap<Id, usize>,
) -> Analysis {
    let sch = &state.schematic;
    let mut out = Analysis::default();
    let aliases = state.manifest.bus_options().aliases;
    let mut sites = Vec::new();
    let mut invalid = HashSet::new();
    let mut budget = 1_000_000usize;
    let mut nodes = lines.len();
    for page in &sch.sheets {
        let fields = sch
            .labels
            .iter()
            .filter(|l| l.sheet_id == page.id && !l.is_power_flag())
            .map(|l| (l.id, l.position, &l.name, true, l.global, false))
            .chain(
                page.ports
                    .iter()
                    .map(|t| (t.id, t.position, &t.name, false, false, true)),
            )
            .chain(
                page.symbols
                    .iter()
                    .flat_map(|s| &s.entries)
                    .map(|t| (t.id, t.position, &t.name, false, false, false)),
            );
        for (id, point, name, is_label, global, port) in fields {
            let root = if let Some(i) = root_at(page.id, point) {
                i
            } else if declaration(state, page.id, point, name) {
                if on_trunk(&page.buses, point) {
                    out.errors.push((
                        page.id,
                        id,
                        point,
                        false,
                        format!("{name} · ambiguous bus crossing"),
                    ));
                    continue;
                }
                if is_label && !global {
                    continue;
                }
                nodes += 1;
                nodes - 1
            } else {
                continue;
            };
            if !indexed(name) && !group_expression(name) {
                if !sch.wires.iter().any(|w| {
                    w.sheet_id == page.id
                        && w.vertices.windows(2).any(|v| on_segment(point, v[0], v[1]))
                }) {
                    out.errors.push((
                        page.id,
                        id,
                        point,
                        false,
                        format!("{name} · use a range or group on a bus"),
                    ));
                }
                continue;
            }
            let expr = match expression(name, &aliases) {
                Ok(e) if e.keys.len() <= budget => {
                    budget -= e.keys.len();
                    e
                }
                result => {
                    out.errors.push((
                        page.id,
                        id,
                        point,
                        false,
                        format!(
                            "{name} · {}",
                            result.err().unwrap_or_else(|| {
                                "Bus expansion exceeds one million members".into()
                            })
                        ),
                    ));
                    out.unresolved = Some(format!(
                        "{} · unresolved bus {name}. Repair the declaration or alias first.",
                        page.name
                    ));
                    invalid.insert(root);
                    continue;
                }
            };
            if let Some(line) = lines.get(root) {
                out.taps.insert((line.id, id));
            }
            sites.push(Site {
                root,
                sheet: page.id,
                id,
                name,
                point,
                expr,
                label: is_label,
                global,
                port,
            });
        }
    }
    let mut graph = DisjointSet::new(nodes);
    // Preserve inline native harness checks even in a migrated project.
    let mut signatures = HashMap::new();
    let mut conflicts = HashSet::new();
    for site in &sites {
        if let Some(h) = Harness::fields(site.name) {
            let kind = h.kind.to_lowercase();
            let signature = h.signature();
            if !h.valid()
                || signatures
                    .insert(kind.clone(), signature.clone())
                    .is_some_and(|old| old != signature)
            {
                conflicts.insert(kind);
            }
        }
    }
    let mut global = HashMap::new();
    let mut terms = HashMap::new();
    let mut keys = BTreeMap::<usize, BTreeSet<&Key>>::new();
    let mut primary = HashMap::<usize, &Site>::new();
    for site in &sites {
        let i = site.root;
        if let Some(h) = Harness::fields(site.name)
            && (site.global
                || conflicts.contains(&h.kind.to_lowercase())
                || sites
                    .iter()
                    .any(|s| s.root == i && !Harness::read(s.name).is_some_and(|v| v.matches(&h))))
        {
            invalid.insert(i);
            out.errors.push((
                site.sheet,
                site.id,
                site.point,
                false,
                format!("Inconsistent harness {}", h.caption()),
            ));
        }
        if site.label || site.port {
            if let Some(prev) = primary.get(&i) {
                if prev.name != site.name
                    && (prev.label == site.label || !prev.expr.grouped || !site.expr.grouped)
                {
                    let message = format!(
                        "Conflicting KiCad bus declarations {} and {} · pin membership unverified. Repair both declarations before PCB update.",
                        prev.name, site.name
                    );
                    for s in [*prev, site] {
                        out.errors
                            .push((s.sheet, s.id, s.point, false, message.clone()));
                    }
                    out.unresolved = Some(message);
                    invalid.insert(i);
                }
            } else {
                primary.insert(i, site);
            }
        }
        // A sheet entry describes the child side of the interface. Its
        // spelling does not redefine (or narrow) the parent conductors.
        let boundary = !site.label && !site.port && primary.contains_key(&i);
        let fields: BTreeSet<_> = site.expr.keys.iter().collect();
        if let Some(existing) = keys.get_mut(&i) {
            if boundary && primary[&i].expr.grouped != site.expr.grouped {
                out.errors.push((site.sheet,site.id,site.point,true,format!("{} to {} · mixed vector and group. Check the mapped pins. Multiple members can share one net.",primary[&i].name,site.name)));
            } else if existing != &fields && (!boundary || primary[&i].expr.grouped) {
                out.errors.push((site.sheet,site.id,site.point,false,format!("{} · different bus members or vector order. Only matching members can cross.",site.name)));
                if !boundary {
                    existing.retain(|k| fields.contains(k));
                }
            }
        } else {
            keys.insert(i, fields);
        }
        if site.global
            && let Some(other) = global.insert(site.name, i)
        {
            graph.join(i, other)
        }
        if !site.label {
            terms.insert(site.id, i);
        }
    }
    for (i, line) in lines.iter().enumerate() {
        if i == roots[i] && !keys.contains_key(&i) {
            out.errors.push((
                line.sheet_id,
                line.id,
                line.vertices[0],
                false,
                "Bus needs a group or range declaration".into(),
            ));
        }
    }
    let mut edges = vec![];
    for sym in sch.sheets.iter().flat_map(|s| &s.symbols) {
        if let Some(child) = sch.sheets.iter().find(|s| s.id == sym.child) {
            for t in &sym.entries {
                if let Some(&i) = terms.get(&t.id) {
                    for port in child.ports.iter().filter(|p| p.name == t.name) {
                        if let Some(&j) = terms.get(&port.id) {
                            edges.push((i, j));
                        }
                    }
                }
            }
        }
    }
    let mut channels = DisjointSet::new(keys.values().map(BTreeSet::len).sum());
    let mut slots = HashMap::new();
    for (&i, fields) in &keys {
        if invalid.contains(&i) {
            continue;
        }
        for key in fields {
            let n = slots.len();
            slots.insert((i, *key), n);
        }
    }
    // Global scope is explicit. A shared definition by itself has no scope.
    for &i in keys.keys() {
        let g = graph.root(i);
        if i != g {
            edges.push((i, g))
        }
    }
    // KiCad XML controls distinguish group-to-group field matching from
    // vector interfaces. Number bits from the lower end of each vector,
    // retaining order between fields in a parent group.
    let mut ordered = HashMap::new();
    for site in &sites {
        ordered.entry(site.root).or_insert_with(|| {
            let mut list: Vec<_> = site.expr.keys.iter().collect();
            for field in list.chunk_by_mut(|a, b| a.vector == b.vector) {
                if field[0].vector.is_some() || !site.expr.grouped {
                    field.sort_by_key(|k| k.offset);
                }
            }
            let by_name: HashMap<_, _> = list.iter().map(|&k| (k.name.as_str(), k)).collect();
            (site.expr.grouped, list, by_name)
        });
    }
    for (i, j) in edges {
        graph.join(i, j);
        let (parent_group, list, by_name) = &ordered[&i];
        for &key in &keys[&j] {
            let parent = if !parent_group {
                // Scalar fields each have offset zero in the child.
                list.get(key.offset as usize)
            } else if !ordered[&j].0 {
                by_name
                    .get(key.name.as_str())
                    .or_else(|| list.get(key.offset as usize))
            } else {
                Some(&key)
            };
            if let Some(parent) = parent
                && let (Some(&a), Some(&b)) = (slots.get(&(i, *parent)), slots.get(&(j, key)))
            {
                channels.join(a, b)
            }
        }
    }
    for (i, line) in lines.iter().enumerate() {
        out.groups
            .entry(graph.root(roots[i]))
            .or_default()
            .drawings
            .insert(line.id);
    }
    let mut locals = HashMap::<_, Vec<Id>>::new();
    let mut globals = HashMap::<_, Vec<Id>>::new();
    for l in sch
        .labels
        .iter()
        .filter(|l| !l.is_power_flag() && !label(state, l))
    {
        if l.global {
            globals.entry(l.name.as_str()).or_default().push(l.id);
        }
        locals
            .entry((l.sheet_id, l.name.as_str()))
            .or_default()
            .push(l.id);
    }
    let mut linked = BTreeMap::<usize, Vec<Id>>::new();
    let mut preferred = BTreeMap::<usize, (&str, bool)>::new();
    for site in &sites {
        let i = site.root;
        let group = out.groups.entry(graph.root(i)).or_default();
        group.drawings.insert(site.id);
        // Entry spelling can drive a bare bus but cannot override an
        // explicit local declaration or introduce a second parent prefix.
        if !site.label && !site.port && primary.contains_key(&i) {
            continue;
        }
        for (key, name) in site.expr.keys.iter().zip(&site.expr.members) {
            let Some(&slot) = slots.get(&(i, key)) else {
                continue;
            };
            let channel = channels.root(slot);
            let entry = preferred.entry(channel).or_insert((name, site.global));
            if site.global && !entry.1 {
                *entry = (name, true)
            }
            if site.global
                && let Some(ids) = globals.get(name.as_str())
            {
                linked.entry(channel).or_default().extend(ids);
                group.members.extend(ids);
            }
            if let Some(ids) = locals.get(&(site.sheet, name.as_str())) {
                linked.entry(channel).or_default().extend(ids);
                group.members.extend(ids);
            }
        }
    }
    for (&channel, ids) in &linked {
        for &id in ids {
            out.preferred.insert(id, preferred[&channel].0.into());
        }
        out.joins.extend(ids.windows(2).map(|w| (w[0], w[1])));
    }
    for site in sites
        .iter()
        .filter(|s| s.label && s.root < lines.len() && !invalid.contains(&s.root))
    {
        let name = if site.expr.grouped {
            &site.expr.prefix
        } else {
            site.name
        };
        if name.is_empty() {
            continue;
        }
        let members = site
            .expr
            .keys
            .iter()
            .filter_map(|k| slots.get(&(site.root, k)))
            .filter_map(|&slot| linked.get(&channels.root(slot)))
            .flatten()
            .copied()
            .collect();
        out.sources.push(ClassSource {
            sheet: site.sheet,
            root: graph.root(site.root),
            name: name.into(),
            harness: site.expr.grouped,
            section: false,
            members,
        });
    }
    for page in &sch.sheets {
        let wires: Vec<_> = sch.wires.iter().filter(|w| w.sheet_id == page.id).collect();
        let mut taps = vec![];
        for entry in page.buses.iter().filter(|b| b.entry) {
            let (a, b) = (entry.vertices[0], entry.vertices[1]);
            let mut hits = wires
                .iter()
                .filter(|w| w.vertices.windows(2).any(|e| on_segment(b, e[0], e[1])));
            if let (Some(i), Some(w)) = (root_at(page.id, a), hits.next())
                && hits.all(|other| island.get(&w.id) == island.get(&other.id))
            {
                out.groups
                    .entry(graph.root(i))
                    .or_default()
                    .drawings
                    .insert(entry.id);
                out.taps.insert((lines[i].id, entry.id));
                taps.push((i, w.id, entry.id, b));
            } else {
                out.errors.push((
                    page.id,
                    entry.id,
                    a,
                    false,
                    "Connect the entry from one bus to a labeled wire".into(),
                ));
            }
        }
        for w in wires {
            for &p in w.vertices.first().into_iter().chain(w.vertices.last()) {
                if let Some(i) = root_at(page.id, p) {
                    *out.direct
                        .entry((lines[i].id, names.get(&w.id).map(|n| n.1)))
                        .or_default() += 1;
                    taps.push((i, w.id, w.id, p));
                } else if on_trunk(&page.buses, p) {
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
        for (i, wire, obj, p) in taps {
            let Some(&(name, id)) = names.get(&wire) else {
                out.errors.push((
                    page.id,
                    obj,
                    p,
                    false,
                    "Bus member needs one unambiguous net label".into(),
                ));
                continue;
            };
            if let Some(site) = sites.iter().find(|s| s.root == i)
                && !sites.iter().any(|s| {
                    s.root == i
                        && (s.label || s.port || !primary.contains_key(&i))
                        && s.expr.members.iter().any(|m| m == name)
                })
            {
                out.errors.push((
                    page.id,
                    obj,
                    p,
                    false,
                    format!(
                        "{name} is outside {} · check the prefix and alias members",
                        site.name
                    ),
                ));
                continue;
            }
            out.taps.insert((lines[i].id, id));
            if obj != wire {
                out.taps.insert((obj, id));
            } else {
                out.member_ends.insert((page.id, p));
            }
        }
    }
    out
}
