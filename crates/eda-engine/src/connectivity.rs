use eda_model::{ElectricalType, Id, Point, ProjectState};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledPin {
    pub component_id: Id,
    pub symbol_pin_id: Id,
    pub number: String,
    pub position: Point,
    pub electrical_type: ElectricalType,
    pub required: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledNet {
    pub names: Vec<String>,
    /// Imported global supply aliases, including those superseded by a label.
    pub implicit_supplies: Vec<String>,
    pub pins: Vec<CompiledPin>,
    pub wired: bool,
    pub drawing_ids: Vec<Id>,
}

pub(crate) struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    pub(crate) fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    pub(crate) fn root(&mut self, n: usize) -> usize {
        if self.parent[n] != n {
            self.parent[n] = self.root(self.parent[n]);
        }
        self.parent[n]
    }
    pub(crate) fn join(&mut self, a: usize, b: usize) {
        let root_a = self.root(a);
        let root_b = self.root(b);
        self.parent[root_b] = root_a;
    }
}

pub(crate) fn on_segment(p: Point, a: Point, b: Point) -> bool {
    let cross = (i128::from(p.x) - i128::from(a.x)) * (i128::from(b.y) - i128::from(a.y))
        - (i128::from(p.y) - i128::from(a.y)) * (i128::from(b.x) - i128::from(a.x));
    cross == 0
        && p.x >= a.x.min(b.x)
        && p.x <= a.x.max(b.x)
        && p.y >= a.y.min(b.y)
        && p.y <= a.y.max(b.y)
}

/// Branch dots at electrically joined vertices of wires. A crossing
/// without a vertex on either wire has no node in the connectivity graph.
pub fn wire_junctions(wires: &[eda_model::Wire]) -> Vec<(Id, Point)> {
    junctions_with_pins(wires, &HashMap::new(), false)
}

/// Derive junction markers using the same sheet-local pin hotspots as the compiler.
pub fn schematic_junctions(state: &ProjectState) -> Vec<(Id, Point)> {
    let symbols: HashMap<_, _> = state.symbols.symbols.iter().map(|s| (s.id, s)).collect();
    let mut pins = HashMap::new();
    for c in &state.schematic.components {
        if let Some(symbol) = symbols.get(&c.symbol_id) {
            for pin in symbol.pins.iter().filter(|p| !p.hidden) {
                let pos = pin_position(c, pin.position);
                let count = pins.entry((c.sheet_id, pos)).or_insert(0u8);
                *count = count.saturating_add(1);
            }
        }
    }
    if local_labels(state) {
        for l in state
            .schematic
            .labels
            .iter()
            .filter(|l| l.power.is_some() && !l.is_power_flag())
        {
            let count = pins.entry((l.sheet_id, l.position)).or_insert(0);
            *count = count.saturating_add(1)
        }
    }
    for sheet in &state.schematic.sheets {
        for terminal in sheet
            .ports
            .iter()
            .chain(sheet.symbols.iter().flat_map(|s| &s.entries))
            .filter(|t| !crate::bus::terminal(state.manifest.exact_names(), &sheet.buses, t))
        {
            let count = pins.entry((sheet.id, terminal.position)).or_insert(0);
            *count = count.saturating_add(1);
        }
    }
    junctions_with_pins(&state.schematic.wires, &pins, local_labels(state))
}

pub fn pin_position(c: &eda_model::schematic::Component, local: Point) -> Point {
    let delta = crate::geometry::rotate(local, c.rotation, c.mirrored);
    Point::new(c.position.x + delta.x, c.position.y + delta.y)
}

fn junctions_with_pins(
    wires: &[eda_model::Wire],
    pins: &HashMap<(Id, Point), u8>,
    local: bool,
) -> Vec<(Id, Point)> {
    let mut diagonals = Vec::new();
    let mut rows = HashMap::new();
    let mut columns = HashMap::new();
    let mut vertices = std::collections::HashSet::new();
    for wire in wires {
        for point in contacts(wire, local) {
            vertices.insert((wire.sheet_id, point));
        }
        for pair in wire.vertices.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.y == b.y {
                rows.entry((wire.sheet_id, a.y))
                    .or_insert_with(Vec::new)
                    .push((a.x.min(b.x), a.x.max(b.x)));
            } else if a.x == b.x {
                columns
                    .entry((wire.sheet_id, a.x))
                    .or_insert_with(Vec::new)
                    .push((a.y.min(b.y), a.y.max(b.y)));
            } else {
                diagonals.push((wire.sheet_id, a, b));
            }
        }
    }
    let rays = |segments: Option<&Vec<(i64, i64)>>, at: i64| {
        let mut left = false;
        let mut right = false;
        for &(lo, hi) in segments.into_iter().flatten() {
            left |= lo < at && at <= hi;
            right |= lo <= at && at < hi;
        }
        u8::from(left) + u8::from(right)
    };
    vertices.extend(pins.keys().copied());
    vertices
        .into_iter()
        .filter(|(sheet, p)| {
            let wire_arms =
                rays(rows.get(&(*sheet, p.y)), p.x) + rays(columns.get(&(*sheet, p.x)), p.y);
            let count = wire_arms.saturating_add(*pins.get(&(*sheet, *p)).unwrap_or(&0));
            if count >= 3 {
                return true;
            }
            let mut rays: Vec<Point> = vec![];
            for &(id, a, b) in &diagonals {
                if id != *sheet || !on_segment(*p, a, b) {
                    continue;
                }
                for q in [a, b] {
                    if q != *p
                        && !rays
                            .iter()
                            .any(|&r| on_segment(q, *p, r) || on_segment(r, *p, q))
                    {
                        rays.push(q)
                    }
                }
                if count as usize + rays.len() >= 3 {
                    return true;
                }
            }
            false
        })
        .collect()
}

pub(crate) fn use_local_labels(m: &mut eda_model::Manifest) {
    m.extensions
        .entry("extension.schematic_connectivity".into())
        .or_default()
        .insert("mode".into(), "1".into());
}

pub fn automatic_hierarchy(state: &ProjectState) -> bool {
    state.schematic.sheets.iter().any(|sheet| {
        sheet.symbols.iter().any(|sym| !sym.entries.is_empty())
            && state.schematic.instances(sheet.id).next().is_none()
    })
}
pub fn local_labels(state: &ProjectState) -> bool {
    state
        .manifest
        .extensions
        .get("extension.schematic_connectivity")
        .and_then(|e| e.get("mode"))
        .is_some_and(|s| s == "1")
}

// Only a turn or end contributes a node. An inline handle must not
// transform an unconnected crossing into two T junctions.
pub(crate) fn contacts(w: &eda_model::Wire, local: bool) -> impl Iterator<Item = Point> + '_ {
    w.vertices
        .iter()
        .copied()
        .enumerate()
        .filter_map(move |(i, p)| {
            (!local
                || i == 0
                || i + 1 == w.vertices.len()
                || !on_segment(p, w.vertices[i - 1], w.vertices[i + 1]))
            .then_some(p)
        })
}

pub(crate) fn scalar_label(state: &ProjectState, label: &eda_model::NetLabel) -> bool {
    !label.is_power_flag() && !crate::bus::label(state, label)
}

pub fn ambiguous_crossing(state: &ProjectState, sheet: Id, point: Point) -> bool {
    let s = &state.schematic;
    let scoped = local_labels(state);
    let mut through = 0;
    for w in s.wires.iter().filter(|w| w.sheet_id == sheet) {
        if contacts(w, scoped).any(|p| p == point) {
            return false;
        }
        if w.vertices.windows(2).any(|v| on_segment(point, v[0], v[1])) {
            through += 1
        }
    }
    through >= 2
        && !s
            .junctions
            .iter()
            .any(|j| j.sheet_id == sheet && j.position == point)
        && !s
            .components
            .iter()
            .filter(|c| c.sheet_id == sheet)
            .any(|c| {
                state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == c.symbol_id)
                    .is_some_and(|s| {
                        s.pins
                            .iter()
                            .any(|p| !p.hidden && pin_position(c, p.position) == point)
                    })
            })
        && !s.sheets.iter().filter(|s| s.id == sheet).any(|s| {
            s.ports
                .iter()
                .chain(s.symbols.iter().flat_map(|s| &s.entries))
                .any(|t| {
                    !crate::bus::terminal(state.manifest.exact_names(), &s.buses, t)
                        && t.position == point
                })
        })
}

/// Physical contact only, including repeated occurrences. Never follow
/// matching names, shared package pins, bus links or sheet interfaces.
pub fn drawn_islands(state: &ProjectState) -> Vec<CompiledNet> {
    compile_islands(&crate::channels::expanded(state), false)
}

pub fn compile(state: &ProjectState) -> Vec<CompiledNet> {
    compile_islands(&crate::channels::expanded(state), true)
}

/// Compile the whole circuit first. Board participation changes only the
/// terminal set, never the conductors, aliases or original net spelling.
pub(crate) fn board_nets(state: &ProjectState) -> Vec<CompiledNet> {
    let expanded = crate::channels::expanded(state);
    let eligible: std::collections::HashSet<_> = expanded
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board() && !c.part_options.jumper)
        .map(|c| c.id)
        .collect();
    let mut nets = compile_islands(&expanded, true);
    nets.retain_mut(|net| {
        net.pins.retain(|pin| eligible.contains(&pin.component_id));
        !net.pins.is_empty()
    });
    nets
}

// Include unpopulated islands and all hierarchical occurrences. A graphical
// conversion can change the legacy case comparison even on remote sheets.
pub(crate) fn membership(state: &ProjectState) -> Vec<crate::schematic_selection::IslandMembers> {
    let mut groups: Vec<_> = compile(state)
        .into_iter()
        .map(|mut net| {
            net.drawing_ids.sort_unstable();
            let mut pins: Vec<_> = net
                .pins
                .into_iter()
                .map(|p| (p.component_id, p.symbol_pin_id))
                .collect();
            pins.sort_unstable();
            (net.drawing_ids, pins)
        })
        .collect();
    groups.sort_unstable();
    groups
}

pub(crate) fn power_names(state: &ProjectState) -> std::collections::HashSet<String> {
    state
        .schematic
        .labels
        .iter()
        .filter(|l| l.power.is_some() && !l.is_power_flag())
        .map(|l| l.name.to_lowercase())
        .collect()
}

pub(crate) fn name_key(name: &str, exact: &std::collections::HashSet<String>) -> String {
    let folded = name.to_lowercase();
    if exact.contains(&folded) {
        name.to_owned()
    } else {
        folded
    }
}

/// Physical islands keep disconnected runs separate even if their labels match.
/// Select only the drawn connection. Equal names across gaps and remote
/// sheet terminals must not pull another fragment into a physical edit.
pub fn connected_drawing(state: &ProjectState, seed: Id) -> Vec<Id> {
    let s = &state.schematic;
    let mut ids = compile_islands(state, false)
        .into_iter()
        .find(|n| n.drawing_ids.contains(&seed))
        .map(|n| n.drawing_ids)
        .unwrap_or_default();
    let valid: std::collections::HashSet<_> = s
        .wires
        .iter()
        .map(|w| w.id)
        .chain(s.labels.iter().map(|l| l.id))
        .chain(s.junctions.iter().map(|j| j.id))
        .collect();
    ids.retain(|id| valid.contains(id));
    ids
}

pub(crate) fn compile_islands(state: &ProjectState, join_labels: bool) -> Vec<CompiledNet> {
    let mut positions = HashMap::<(Id, Point), usize>::new();
    let mut nodes = Vec::<(Id, Point)>::new();
    let mut add = |sheet_id: Id, point: Point| {
        *positions.entry((sheet_id, point)).or_insert_with(|| {
            let index = nodes.len();
            nodes.push((sheet_id, point));
            index
        })
    };
    let mut power_nodes = Vec::new();
    let mut common = HashMap::new();
    let mut shared = Vec::new();
    let mut pins = Vec::new();
    let mut physical_supplies = Vec::new();
    for component in &state.schematic.components {
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == component.symbol_id)
        {
            for pin in &symbol.pins {
                let function = symbol.active_function(pin, &component.part_options);
                let electrical_type = function.map_or(pin.electrical_type, |f| f.electrical_type);
                let required = function.map_or(pin.required, |f| {
                    !matches!(
                        f.electrical_type,
                        eda_model::ElectricalType::NoConnect | eda_model::ElectricalType::Free
                    )
                });
                // A hidden NC still maps to a package pad, but cannot pick up
                // a wire or another pin at its incidental drawing position.
                if pin.hidden && electrical_type == eda_model::schematic::ElectricalType::NoConnect
                {
                    continue;
                }
                let point = pin_position(component, pin.position);
                let supply = symbol.implicit_supply(pin, &component.part_options);
                if let Some(net) = supply {
                    power_nodes.push((component, pin, net, point, electrical_type, required));
                    continue;
                }
                let node = add(component.sheet_id, point);
                if let Some(global) = symbol.display.physical_supply_global
                    && symbol.pins.len() == 1
                {
                    physical_supplies.push((node, component, global));
                }
                if let Some(id) = component.package_id
                    && (pin.shared || symbol.display.pin_connections.duplicates.is_none())
                    && let Some(previous) = common.insert((id, &pin.number), node)
                {
                    shared.push((previous, node));
                }
                pins.push((
                    node,
                    CompiledPin {
                        component_id: component.id,
                        symbol_pin_id: pin.id,
                        number: pin.number.clone(),
                        position: point,
                        electrical_type,
                        required,
                        hidden: pin.hidden,
                    },
                ));
            }
        }
    }
    let scoped = local_labels(state);
    for wire in &state.schematic.wires {
        for point in contacts(wire, scoped) {
            add(wire.sheet_id, point);
        }
    }
    for junction in &state.schematic.junctions {
        add(junction.sheet_id, junction.position);
    }
    let mut labels = Vec::new();
    let mut globals = std::collections::HashSet::new();
    // ERC flags must never create a junction, even on a wire crossing.
    let exact = power_names(state);
    let migrated = state.manifest.exact_names();
    for label in &state.schematic.labels {
        if !scalar_label(state, label) {
            continue;
        }
        if label.global {
            globals.insert(label.id);
        }
        labels.push((
            add(label.sheet_id, label.position),
            label.sheet_id,
            label.name.clone(),
            label.id,
        ));
    }
    let mut physical_ids = std::collections::HashSet::new();
    for (node, c, global) in physical_supplies {
        if global {
            globals.insert(c.id);
        }
        physical_ids.insert(c.id);
        labels.push((node, c.sheet_id, c.value.clone(), c.id));
    }
    let automatic = state.manifest.automatic_root().is_some();
    let hierarchical = automatic && automatic_hierarchy(state);
    let flat =
        automatic && !hierarchical && state.schematic.sheets.iter().any(|p| !p.ports.is_empty());
    let mut horizontal = HashMap::new();
    let mut terminal_pairs = Vec::new();
    let mut terminals = Vec::new();
    for sheet in &state.schematic.sheets {
        for port in &sheet.ports {
            if crate::bus::declaration(state, sheet.id, port.position, &port.name) {
                continue;
            }
            let node = add(sheet.id, port.position);
            terminals.push((node, port, true));
            if flat
                && let Some(previous) = horizontal.insert(
                    (port.off_sheet, state.manifest.signal_key(&port.name)),
                    node,
                )
            {
                terminal_pairs.push((node, previous));
            }
            if sheet.port_label_links {
                for (label, owner, name, _) in &labels {
                    if *owner == sheet.id && *name == port.name {
                        terminal_pairs.push((node, *label));
                    }
                }
            }
        }
        for symbol in &sheet.symbols {
            let child = state.schematic.sheets.iter().find(|s| s.id == symbol.child);
            for entry in &symbol.entries {
                if crate::bus::declaration(state, sheet.id, entry.position, &entry.name) {
                    continue;
                }
                let node = add(sheet.id, entry.position);
                // In Flat and Global scope the physical contact remains, but the
                // inactive entry cannot supply or disambiguate a PCB net name.
                let active = !automatic || hierarchical;
                terminals.push((node, entry, active));
                if active
                    && let Some((child, port)) = child.and_then(|c| {
                        c.ports
                            .iter()
                            .find(|p| p.matches_name(&entry.name, migrated))
                            .map(|p| (c, p))
                    })
                {
                    terminal_pairs.push((node, add(child.id, port.position)));
                }
            }
        }
    }
    // A migrated hidden supply can have an explicit connection in addition
    // to its global name. Reuse endpoints, junctions and coincident pins,
    // but keep new hidden nodes out of the segment-intersection scan.
    let mut hidden_names = Vec::new();
    for (c, p, net, pos, electrical_type, required) in power_nodes {
        let next = nodes.len() + hidden_names.len();
        let node = if migrated {
            *positions.entry((c.sheet_id, pos)).or_insert(next)
        } else {
            next
        };
        hidden_names.push((node, net, c.sheet_id));
        if let Some(id) = c.package_id
            && let Some(previous) = common.insert((id, &p.number), node)
        {
            shared.push((previous, node));
        }
        pins.push((
            node,
            CompiledPin {
                component_id: c.id,
                symbol_pin_id: p.id,
                number: p.number.clone(),
                position: pos,
                electrical_type,
                required,
                hidden: true,
            },
        ));
    }
    let mut groups = DisjointSet::new(nodes.len() + hidden_names.len());
    for wire in &state.schematic.wires {
        for pair in wire.vertices.windows(2) {
            let hits = nodes
                .iter()
                .enumerate()
                .filter_map(|(index, (sheet, point))| {
                    (*sheet == wire.sheet_id && on_segment(*point, pair[0], pair[1]))
                        .then_some(index)
                });
            if let Some(first) = wire
                .vertices
                .first()
                .map(|p| positions[&(wire.sheet_id, *p)])
            {
                for next in hits {
                    groups.join(first, next);
                }
            }
        }
    }
    let mut preferred = HashMap::new();
    if join_labels {
        let edges = crate::connections::pin_groups(state).0;
        if !edges.is_empty() {
            let nodes: HashMap<_, _> = pins
                .iter()
                .map(|(n, p)| ((p.component_id, p.symbol_pin_id), *n))
                .collect();
            for edge in edges {
                let mut members = edge.iter().filter_map(|id| nodes.get(id));
                if let Some(&a) = members.next() {
                    for &b in members {
                        groups.join(a, b);
                    }
                }
            }
        }
        for (a, b) in shared {
            groups.join(a, b);
        }
        // Keep the existing folded comparison for ordinary labels, but never
        // let a local alias or implicit pin bridge differently cased rails.
        let key = |name: &str| {
            if scoped || migrated {
                name.to_owned()
            } else {
                name_key(name, &exact)
            }
        };
        let mut supplies = HashMap::new();
        let mut name_anchor = HashMap::<(Id, String), usize>::new();
        for &(node, name, sheet) in &hidden_names {
            if migrated {
                name_anchor.insert((sheet, key(name)), node);
            }
            if let Some(previous) = supplies.insert(key(name), node) {
                groups.join(node, previous);
            }
        }
        for (node, _, name, id) in &labels {
            if (scoped || migrated) && !globals.contains(id) {
                continue;
            }
            if let Some(&supply) = supplies.get(&key(name)) {
                groups.join(*node, supply);
            }
        }
        let bus = crate::bus::analyze(state);
        preferred = bus.preferred;
        if !bus.joins.is_empty() {
            let by_id: HashMap<_, _> = labels.iter().map(|(n, _, _, id)| (*id, *n)).collect();
            for (a, b) in bus.joins {
                groups.join(by_id[&a], by_id[&b]);
            }
        }
        for (entry, port) in terminal_pairs {
            groups.join(entry, port);
        }
        for (node, sheet, name, id) in &labels {
            if globals.contains(id)
                && let Some(previous) = supplies.insert(key(name), *node)
            {
                groups.join(previous, *node);
            }
            if scoped && globals.contains(id) {
                continue;
            }
            if let Some(first) = name_anchor.insert(
                (
                    if automatic && !flat && !hierarchical {
                        Id::nil()
                    } else {
                        *sheet
                    },
                    if scoped {
                        name.to_lowercase()
                    } else {
                        key(name)
                    },
                ),
                *node,
            ) {
                groups.join(first, *node);
            }
        }
    }
    let mut by_root = HashMap::<usize, CompiledNet>::new();
    let mut global_roots: std::collections::HashSet<_> = labels
        .iter()
        .filter(|(_, _, _, id)| globals.contains(id))
        .map(|(node, _, _, _)| groups.root(*node))
        .collect();
    for (node, name, _) in hidden_names {
        let net = by_root.entry(groups.root(node)).or_default();
        let names = if migrated {
            &mut net.implicit_supplies
        } else {
            &mut net.names
        };
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    // All implicit aliases participated in global joins. On import an
    // explicit global label takes precedence, then the first supply name
    // in lexical order, then local aliases.
    if migrated {
        for (&root, net) in &mut by_root {
            net.implicit_supplies.sort();
            if global_roots.insert(root) {
                net.names.push(net.implicit_supplies[0].clone());
            }
        }
    }
    for (node, pin) in pins {
        by_root.entry(groups.root(node)).or_default().pins.push(pin);
    }
    // Physical instances retain the native child file identity. Resolve names
    // only after grouping, so a shared parent supply overrides local aliases.
    let mut owners = HashMap::new();
    let mut repeated = HashMap::new();
    for page in &state.schematic.sheets {
        if let Some((file, _)) = page.file {
            let first = *owners.entry(file).or_insert(page.id);
            if first != page.id {
                repeated.insert(first, None);
                repeated.insert(page.id, Some(page.name.as_str()));
            }
        }
    }
    let mut local = HashMap::<usize, HashMap<Id, Vec<String>>>::new();
    // Each physical child instance has its own parent after channel expansion.
    let parents: HashMap<_, _> = state
        .schematic
        .sheets
        .iter()
        .flat_map(|page| page.symbols.iter().map(move |link| (link.child, page.id)))
        .collect();
    let depth = |mut sheet| {
        for d in 0..parents.len() {
            let Some(parent) = parents.get(&sheet) else {
                return d;
            };
            sheet = *parent;
        }
        parents.len()
    };
    for (node, sheet, name, id) in labels {
        let root = groups.root(node);
        let net = by_root.entry(root).or_default();
        if !physical_ids.contains(&id) {
            net.drawing_ids.push(id);
        }
        let name = if globals.contains(&id) {
            name
        } else {
            preferred.remove(&id).unwrap_or(name)
        };
        if (migrated || repeated.contains_key(&sheet) || global_roots.contains(&root))
            && !globals.contains(&id)
        {
            let aliases = local.entry(root).or_default().entry(sheet).or_default();
            if !aliases.iter().any(|n| {
                if migrated {
                    n == &name
                } else {
                    n.eq_ignore_ascii_case(&name)
                }
            }) {
                aliases.push(name);
            }
        } else if !net.names.contains(&name) {
            net.names.push(name);
        }
    }
    for (root, sheets) in local {
        let net = by_root.get_mut(&root).expect("local label has a net");
        // Keep conflicting names within any one sheet visible to ERC.
        let conflicts = sheets.values().any(|names| names.len() > 1);
        if !conflicts && !net.names.is_empty() {
            continue;
        }
        // A higher-level local label has priority over a child alias.
        // Equal-priority conflicting labels still require resolution.
        let nearest = sheets.keys().map(|s| depth(*s)).min();
        let mut aliases: Vec<_> = sheets
            .into_iter()
            .filter(|(sheet, _)| conflicts || !migrated || Some(depth(*sheet)) == nearest)
            .flat_map(|(sheet, names)| {
                let suffix = repeated.get(&sheet).copied().flatten();
                names.into_iter().map(move |name| match suffix {
                    Some(channel) => crate::channels::physical_name(&name, channel),
                    None => name,
                })
            })
            .collect();
        if !conflicts && !migrated {
            aliases.sort();
            aliases.truncate(1);
        }
        net.names.extend(aliases);
    }
    for wire in &state.schematic.wires {
        if let Some(first) = wire
            .vertices
            .first()
            .and_then(|point| positions.get(&(wire.sheet_id, *point)))
        {
            let net = by_root.entry(groups.root(*first)).or_default();
            net.drawing_ids.push(wire.id);
            net.wired = true;
        }
    }
    for j in &state.schematic.junctions {
        let root = groups.root(positions[&(j.sheet_id, j.position)]);
        if let Some(net) = by_root.get_mut(&root) {
            net.drawing_ids.push(j.id);
        }
    }
    for (node, term, active) in terminals {
        let net = by_root.entry(groups.root(node)).or_default();
        net.drawing_ids.push(term.id);
        if active && net.names.is_empty() {
            net.names.push(term.name.clone());
        }
    }
    // Unnamed native and imported nets receive a compiled name only. A real label or
    // terminal always wins, and the editable drawing stays unchanged.
    if join_labels && (scoped || state.schematic.sheets.iter().any(|s| s.auto_net_names)) {
        let pages: std::collections::HashSet<_> = state
            .schematic
            .sheets
            .iter()
            .filter(|s| scoped || s.auto_net_names)
            .map(|s| s.id)
            .collect();
        let parts: HashMap<_, _> = state
            .schematic
            .components
            .iter()
            .filter(|c| pages.contains(&c.sheet_id))
            .map(|c| (c.id, c))
            .collect();
        for net in by_root
            .values_mut()
            .filter(|n| n.names.is_empty() && n.pins.len() > 1)
        {
            // Match required-pin ERC. Hidden stacked lands and repeated
            // drawings of one package pin cannot connect a lone contact.
            if scoped && !net.wired {
                let mut visible = net
                    .pins
                    .iter()
                    .filter(|p| !p.hidden)
                    .map(|p| (parts[&p.component_id].physical_id(), &p.number));
                let Some(first) = visible.next() else {
                    continue;
                };
                if !visible.any(|contact| contact != first) {
                    continue;
                }
            }
            if let Some((reference, pin)) = net
                .pins
                .iter()
                .filter(|p| !scoped || !p.hidden)
                .filter_map(|p| Some((&parts.get(&p.component_id)?.designator, &p.number)))
                .min()
            {
                net.names.push(format!("Net{reference}_{pin}"));
            }
        }
    }
    let mut nets: Vec<_> = by_root.into_values().collect();
    for net in &mut nets {
        let local_only = scoped
            && !net.drawing_ids.iter().any(|id| globals.contains(id))
            && !net.pins.iter().any(|p| p.hidden);
        net.drawing_ids.sort_unstable();
        net.names
            .sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
        net.names.dedup_by(|a, b| {
            a == b
                || (!migrated
                    && (local_only || !exact.contains(&a.to_lowercase()))
                    && a.to_lowercase() == b.to_lowercase())
        });
        net.pins
            .sort_by_key(|pin| (pin.component_id, pin.symbol_pin_id));
    }
    if (flat && !scoped) || (migrated && join_labels) {
        let mut counts = HashMap::new();
        for n in &nets {
            for name in &n.names {
                *counts.entry(state.manifest.signal_key(name)).or_insert(0) += 1;
            }
        }
        // Use the label identity, never panel order, geometry or sheet title.
        // A wire edit must not rename an otherwise unchanged PCB net.
        let labels: std::collections::HashSet<_> = state
            .schematic
            .labels
            .iter()
            .filter(|l| !l.global)
            .map(|l| l.id)
            .chain(
                state
                    .schematic
                    .sheets
                    .iter()
                    .filter(|_| migrated)
                    .flat_map(|s| {
                        s.ports
                            .iter()
                            .chain(s.symbols.iter().flat_map(|v| &v.entries))
                            .map(|t| t.id)
                    }),
            )
            .collect();
        let mut used: std::collections::HashSet<_> = counts.keys().cloned().collect();
        nets.sort_by_key(|n| {
            n.drawing_ids
                .iter()
                .find(|id| labels.contains(*id))
                .copied()
        });
        for n in &mut nets {
            if migrated
                && (n.pins.iter().any(|p| p.hidden)
                    || n.drawing_ids.iter().any(|id| globals.contains(id)))
            {
                continue;
            }
            if let Some(id) = n.drawing_ids.iter().find(|id| labels.contains(*id)) {
                for name in &mut n.names {
                    if counts[&state.manifest.signal_key(name)] > 1 {
                        let mut candidate = format!("{name}_{:08x}", id.as_fields().0);
                        while !used.insert(state.manifest.signal_key(&candidate)) {
                            candidate.push('_');
                        }
                        *name = candidate;
                    }
                }
            }
        }
    }
    nets.sort_by_key(|net| {
        // Pinless islands also need a stable identity. Their order determines
        // the primary and peer locations for duplicate-name diagnostics.
        (
            net.pins
                .first()
                .map(|pin| (pin.component_id, pin.symbol_pin_id)),
            net.drawing_ids.first().copied(),
        )
    });
    nets
}

pub fn valid_wire(points: &[Point]) -> bool {
    points.len() >= 2 && points.windows(2).all(|p| p[0] != p[1])
}

/// Return the two interior cut ends in the direction of the wire segment.
pub fn cut_ends(a: Point, b: Point, center: Point, half_gap: i64) -> Option<(Point, Point)> {
    if half_gap <= 0 {
        return None;
    }
    let vertical = a.x == b.x;
    if !vertical && a.y != b.y {
        return None;
    }
    let (from, to, at) = if vertical {
        (a.y, b.y, center.y)
    } else {
        (a.x, b.x, center.x)
    };
    let low = at.checked_sub(half_gap)?;
    let high = at.checked_add(half_gap)?;
    if low <= from.min(to) || high >= from.max(to) {
        return None;
    }
    let point = |v| {
        if vertical {
            Point::new(a.x, v)
        } else {
            Point::new(v, a.y)
        }
    };
    Some(if from < to {
        (point(low), point(high))
    } else {
        (point(high), point(low))
    })
}

#[cfg(test)]
mod pin_junction_tests {
    use super::*;
    #[test]
    fn only_branching_hotspots_receive_dots() {
        let sheet = Id::new_v4();
        let wire = eda_model::Wire {
            width_um: None,
            color: Default::default(),
            id: Id::new_v4(),
            sheet_id: sheet,
            vertices: vec![Point::new(0, 0), Point::new(10, 0)],
        };
        let middle = Point::new(5, 0);
        let pins = HashMap::from([
            ((sheet, middle), 1),
            ((sheet, Point::new(0, 0)), 1),
            ((Id::new_v4(), middle), 1),
        ]);
        assert_eq!(
            junctions_with_pins(&[wire], &pins, false),
            vec![(sheet, middle)]
        );
    }
}
