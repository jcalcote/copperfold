//! Compile explicit sheet instances without duplicating editable documents.
use eda_model::{Component, Id, ProjectState, Schematic};
use sha2::{Digest, Sha256};
use std::borrow::Cow;

pub(crate) const FOOTPRINT_OVERRIDES: &str = "extension.channel_footprints";

/// A board link must survive edits, renumbering and document reordering.
pub fn scoped(instance: Id, source: Id) -> Id {
    let hash = Sha256::new()
        .chain_update(instance.as_bytes())
        .chain_update(source.as_bytes())
        .finalize();
    uuid::Builder::from_custom_bytes(hash[..16].try_into().unwrap()).into_uuid()
}

pub(crate) fn physical_name(logical: &str, channel: &str) -> String {
    format!("{logical}_{channel}")
}

fn reference(symbol: &eda_model::schematic::SheetSymbol, part: &Component, name: &str) -> String {
    symbol
        .annotations
        .get(&part.physical_id())
        .cloned()
        .unwrap_or_else(|| physical_name(&part.designator, name))
}
struct Path<'a> {
    instance: Id,
    symbol: &'a eda_model::schematic::SheetSymbol,
    name: String,
    parent: Option<String>,
}
impl Path<'_> {
    fn designator(&self, c: &Component) -> String {
        if let Some(reference) = self
            .symbol
            .annotations
            .get(&scoped(self.instance, c.physical_id()))
        {
            return reference.clone();
        }
        if let Some(parent) = &self.parent
            && let Some(name) = self.symbol.annotations.get(&c.physical_id())
        {
            return physical_name(name, parent);
        }
        reference(self.symbol, c, &self.name)
    }
}
fn paths(s: &Schematic) -> Vec<Path<'_>> {
    let mut paths: Vec<_> = s
        .sheets
        .iter()
        .flat_map(|p| &p.symbols)
        .filter_map(|symbol| {
            Some(Path {
                instance: symbol.id,
                name: symbol.channel.clone()?,
                symbol,
                parent: None,
            })
        })
        .collect();
    let mut index = 0;
    while index < paths.len() {
        let path = &paths[index];
        index += 1;
        let Some(page) = s.sheets.iter().find(|p| p.id == path.symbol.child) else {
            continue;
        };
        let parent = path.name.clone();
        let scope = path.instance;
        for symbol in &page.symbols {
            // Native projects and transactions validate the path count. This
            // bound also protects direct ERC calls on malformed in-memory data.
            if paths.len() >= 4096 {
                return paths;
            }
            let Some(child) = s.sheets.iter().find(|p| p.id == symbol.child) else {
                continue;
            };
            let leaf = symbol.channel.as_ref().unwrap_or(&child.name);
            paths.push(Path {
                instance: scoped(scope, symbol.id),
                symbol,
                name: format!("{parent}_{leaf}"),
                parent: Some(parent.clone()),
            });
        }
    }
    paths
}
pub fn views(s: &Schematic, child: Id) -> Vec<(Id, String)> {
    let mut result = vec![];
    if let Some(page) = s.sheets.iter().find(|p| p.id == child)
        && let Some(base) = s.instances(child).find(|p| p.channel.is_none())
    {
        result.push((base.id, page.name.clone()));
    }
    result.extend(
        paths(s)
            .into_iter()
            .filter(|p| p.symbol.child == child)
            .map(|p| (p.instance, p.name)),
    );
    result
}
/// Logical parts paired with each applied physical identity and designator.
pub fn occurrences(s: &Schematic) -> impl Iterator<Item = (&Component, Id, String)> {
    physical_occurrences(s).map(|(part, package, _, name)| (part, package, name))
}

/// Include the compiled tab identity, even for the original occurrence.
pub fn physical_occurrences(
    s: &Schematic,
) -> impl Iterator<Item = (&Component, Id, Option<Id>, String)> {
    let paths = paths(s);
    let originals: std::collections::HashMap<_, _> = paths
        .iter()
        .filter_map(|p| {
            let child = p.symbol.child;
            Some((
                child,
                s.instances(child).find(|sym| sym.channel.is_none())?.id,
            ))
        })
        .collect();
    s.components.iter().flat_map(move |c| {
        std::iter::once((
            c,
            c.physical_id(),
            originals.get(&c.sheet_id).copied(),
            c.designator.clone(),
        ))
        .chain(
            paths
                .iter()
                .filter(|p| p.symbol.child == c.sheet_id)
                .map(|p| {
                    (
                        c,
                        scoped(p.instance, c.physical_id()),
                        Some(p.instance),
                        p.designator(c),
                    )
                })
                .collect::<Vec<_>>(),
        )
    })
}

/// Original occurrences keep their source object IDs.
pub fn drawing_scope(s: &Schematic, tab: Option<Id>) -> Option<Id> {
    tab.filter(|id| {
        !s.sheets
            .iter()
            .flat_map(|p| &p.symbols)
            .any(|sym| sym.channel.is_none() && sym.id == *id)
    })
}

pub(crate) fn check_references(
    before: Option<&Schematic>,
    s: &Schematic,
) -> Result<(), crate::EngineError> {
    if !s
        .sheets
        .iter()
        .flat_map(|p| &p.symbols)
        .any(|sym| sym.channel.is_some())
    {
        return Ok(());
    }
    // Permit incremental repair of legacy collisions without introducing new ones.
    let mut previous = None;
    let mut names = std::collections::HashMap::new();
    for (part, package, _, name) in physical_occurrences(s) {
        if part.designator.ends_with('?') || part.part_options.mechanical.is_some() {
            continue;
        }
        let generated = part.physical_id() != package;
        let (other, channel) = *names
            .entry(name.trim().to_lowercase())
            .or_insert((package, generated));
        if other != package && (channel || generated) {
            let old = previous.get_or_insert_with(|| {
                before
                    .into_iter()
                    .flat_map(occurrences)
                    .map(|(_, id, name)| (id, name.trim().to_lowercase()))
                    .collect::<std::collections::HashMap<_, _>>()
            });
            if [other, package].iter().all(|id| {
                old.get(id)
                    .is_some_and(|v| *v == name.trim().to_lowercase())
            }) {
                continue;
            }
            return Err(crate::EngineError::Hierarchy(format!(
                "Duplicate physical designator {name}. Change the sheet designator or component annotation."
            )));
        }
    }
    if let Some(before) = before {
        check_channel_names(before, s)?;
    }
    Ok(())
}

// Empty and unannotated sheets still have physical tabs. Keep legacy projects
// editable, but never allow a new instance to acquire an ambiguous path name.
fn check_channel_names(before: &Schematic, s: &Schematic) -> Result<(), crate::EngineError> {
    use std::collections::HashMap;
    let labels = |s: &Schematic| {
        let mut names: HashMap<_, _> = s
            .sheets
            .iter()
            .map(|page| (page.id, page.name.to_lowercase()))
            .collect();
        names.extend(
            paths(s)
                .into_iter()
                .map(|p| (p.instance, p.name.to_lowercase())),
        );
        names
    };
    let mut previous = None;
    let mut names: HashMap<_, _> = s
        .sheets
        .iter()
        .map(|page| (page.name.to_lowercase(), page.id))
        .collect();
    for path in paths(s) {
        let key = path.name.to_lowercase();
        if let Some(&other) = names.get(&key) {
            let old = previous.get_or_insert_with(|| labels(before));
            if ![other, path.instance]
                .iter()
                .all(|id| old.get(id) == Some(&key))
            {
                return Err(crate::EngineError::Hierarchy(format!(
                    "Duplicate physical channel {}. Change the sheet designator.",
                    path.name
                )));
            }
        } else {
            names.insert(key, path.instance);
        }
    }
    Ok(())
}

pub(crate) fn expanded(state: &ProjectState) -> Cow<'_, ProjectState> {
    let mut view = physical(state);
    crate::directives::project(&mut view);
    view
}
fn physical(state: &ProjectState) -> Cow<'_, ProjectState> {
    let source = &state.schematic;
    if !source
        .sheets
        .iter()
        .flat_map(|p| &p.symbols)
        .any(|sym| sym.channel.is_some())
    {
        return Cow::Borrowed(state);
    }
    let mut result = state.clone();
    let sch = &mut result.schematic;
    let paths = paths(source);
    let mut targets = std::collections::HashMap::new();
    for path in &paths {
        targets.insert(
            path.instance,
            (scoped(path.instance, path.symbol.child), path.name.as_str()),
        );
    }
    for path in &paths {
        let name = &path.name;
        let Some(child) = source.sheets.iter().find(|p| p.id == path.symbol.child) else {
            continue;
        };
        let mut copy = source
            .document(source.file_id(child))
            .expect("existing child document");
        let id = |i| scoped(path.instance, i);
        let sheet_id = id(child.id);
        for sheet in &mut copy.sheets {
            for symbol in &mut sheet.symbols {
                symbol.id = id(symbol.id);
                for entry in &mut symbol.entries {
                    entry.id = id(entry.id);
                }
            }
            for pair in &mut sheet.pairs {
                pair.name = physical_name(&pair.name, name);
                pair.positive = id(pair.positive);
                pair.negative = id(pair.negative);
            }
            for d in &mut sheet.directives {
                d.sheet_id = sheet_id;
                d.id = id(d.id);
                if let eda_model::directives::Kind::Set(p) = &mut d.kind {
                    p.target = p.target.map(id);
                }
            }
            for mask in &mut sheet.masks {
                mask.sheet_id = sheet_id;
                mask.id = id(mask.id);
            }
            for bus in &mut sheet.buses {
                bus.sheet_id = sheet_id;
                bus.id = id(bus.id);
            }
            sheet.id = sheet_id;
            sheet.name = name.clone();
            for t in &mut sheet.ports {
                t.id = id(t.id);
                if !crate::bus::terminal(state.manifest.exact_names(), &sheet.buses, t) {
                    t.name = physical_name(&t.name, name);
                }
            }
        }
        let mut overridden = std::collections::HashMap::new();
        for c in &mut copy.components {
            c.designator = path.designator(c);
            c.sheet_id = sheet_id;
            c.id = id(c.id);
            c.package_id = c.package_id.map(id);
            if let Some(value) = state
                .manifest
                .extensions
                .get(FOOTPRINT_OVERRIDES)
                .and_then(|map| map.get(&c.physical_id().to_string()))
            {
                // Keep a broken override visible to ECO as a missing footprint.
                let original = c.footprint_id;
                c.footprint_id = serde_json::from_str(value).ok();
                let find = |id| {
                    state
                        .footprints
                        .footprints
                        .iter()
                        .find(|f| Some(f.id) == id)
                };
                if let (Some(old), Some(new)) = (find(original), find(c.footprint_id)) {
                    overridden.insert(c.id, (old, new));
                }
            }
        }
        for b in &mut copy.bindings {
            b.id = id(b.id);
            b.component_id = id(b.component_id);
        }
        if !overridden.is_empty() {
            // Explicit bindings refer to logical library pad IDs. Preserve
            // swaps by number and include every physical land of that number.
            let mut mapped = std::collections::HashSet::new();
            let mut bindings = Vec::new();
            for b in copy.bindings {
                let Some((old, new)) = overridden.get(&b.component_id) else {
                    bindings.push(b);
                    continue;
                };
                let Some(source) = old.pads.iter().find(|p| p.id == b.footprint_pad_id) else {
                    bindings.push(b);
                    continue;
                };
                for pad in new.pads.iter().filter(|p| p.number == source.number) {
                    if mapped.insert((b.component_id, b.symbol_pin_id, pad.id)) {
                        bindings.push(eda_model::PinBinding {
                            id: scoped(b.id, pad.id),
                            footprint_pad_id: pad.id,
                            ..b.clone()
                        });
                    }
                }
            }
            copy.bindings = bindings;
        }
        for w in &mut copy.wires {
            w.id = id(w.id);
            w.sheet_id = sheet_id;
        }
        for j in &mut copy.junctions {
            j.id = id(j.id);
            j.sheet_id = sheet_id;
        }
        for l in &mut copy.labels {
            l.id = id(l.id);
            l.sheet_id = sheet_id;
        }

        sch.sheets.extend(copy.sheets);
        sch.components.extend(copy.components);
        sch.bindings.extend(copy.bindings);
        sch.labels.extend(copy.labels);
        sch.wires.extend(copy.wires);
        sch.junctions.extend(copy.junctions);
    }
    for (buses, symbol) in sch
        .sheets
        .iter_mut()
        .flat_map(|p| p.symbols.iter_mut().map(|sym| (&p.buses, sym)))
    {
        if let Some(&(target, name)) = targets.get(&symbol.id) {
            symbol.child = target;
            symbol.channel = None;
            for entry in &mut symbol.entries {
                if !crate::bus::terminal(state.manifest.exact_names(), buses, entry) {
                    entry.name = physical_name(&entry.name, name);
                }
            }
        }
    }
    Cow::Owned(result)
}

/// Map compiled pin owners back to an editable occurrence and channel tab.
pub fn locate(s: &Schematic, component: Id) -> Option<(&Component, Option<Id>, String)> {
    if let Some(part) = s.components.iter().find(|c| c.id == component) {
        return Some((part, None, part.designator.clone()));
    }
    for path in paths(s) {
        if let Some(part) = s
            .components
            .iter()
            .find(|c| c.sheet_id == path.symbol.child && scoped(path.instance, c.id) == component)
        {
            return Some((part, Some(path.instance), path.designator(part)));
        }
    }
    None
}

/// Resolve compiled ERC ports and entries by identity. Repeated sheets
/// deliberately share both their source terminal names and coordinates.
pub fn locate_terminal(s: &Schematic, sheet: Id, terminal: Id) -> Option<(Id, Id)> {
    let path = paths(s)
        .into_iter()
        .find(|p| scoped(p.instance, p.symbol.child) == sheet)?;
    let page = s.sheets.iter().find(|page| page.id == path.symbol.child)?;
    page.ports
        .iter()
        .chain(page.symbols.iter().flat_map(|sym| &sym.entries))
        .find(|t| scoped(path.instance, t.id) == terminal)
        .map(|t| (t.id, path.instance))
}

/// Resolve a validation target on its exact source sheet or repeated instance.
/// Several physical results can share a document and drawing coordinates.
pub fn locate_target(
    s: &Schematic,
    t: &eda_model::rules::FindingTarget,
) -> Option<(Id, Option<Id>)> {
    let (source, channel) = if s.sheets.iter().any(|p| p.id == t.sheet_id) {
        (t.sheet_id, None)
    } else {
        let path = paths(s)
            .into_iter()
            .find(|p| scoped(p.instance, p.symbol.child) == t.sheet_id)?;
        (path.symbol.child, Some(path.instance))
    };
    let p = s
        .sheets
        .iter()
        .find(|p| p.id == source && s.file_id(p) == t.document_id)?;
    let matches = |&id: &Id| channel.map_or(id, |c| scoped(c, id)) == t.object_id;
    let mut parts = s
        .components
        .iter()
        .filter(|c| c.sheet_id == source)
        .map(|c| c.id);
    let object = if t.pin_id.is_some() {
        parts.find(matches)
    } else {
        parts
            .chain(std::iter::once(source))
            .chain(p.ports.iter().map(|v| v.id))
            .chain(
                p.symbols
                    .iter()
                    .flat_map(|v| std::iter::once(v.id).chain(v.entries.iter().map(|t| t.id))),
            )
            .chain(p.buses.iter().map(|b| b.id))
            .chain(
                s.labels
                    .iter()
                    .filter(|v| v.sheet_id == source)
                    .map(|v| v.id),
            )
            .chain(
                s.wires
                    .iter()
                    .filter(|v| v.sheet_id == source)
                    .map(|v| v.id),
            )
            .chain(
                s.junctions
                    .iter()
                    .filter(|v| v.sheet_id == source)
                    .map(|v| v.id),
            )
            .find(matches)
    }?;
    Some((object, channel))
}

/// Physical views use the project net names, including any parent overrides.
pub fn display_channel(state: &ProjectState, instance: Id) -> Option<Schematic> {
    let path = paths(&state.schematic)
        .into_iter()
        .find(|p| p.instance == instance);
    let symbol = path.as_ref().map(|p| p.symbol).or_else(|| {
        state
            .schematic
            .sheets
            .iter()
            .flat_map(|p| &p.symbols)
            .find(|sym| sym.id == instance)
    })?;
    let child = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == symbol.child)?;
    let mut view = state.schematic.document(state.schematic.file_id(child))?;
    let id = |source| {
        if path.is_some() {
            scoped(instance, source)
        } else {
            source
        }
    };
    if let Some(path) = &path {
        let name = &path.name;
        for page in &mut view.sheets {
            if let Some(values) = page.text_variables.get(&id(page.id)).cloned() {
                page.text_variables.insert(page.id, values);
            }
            if page.page.title == child.name {
                page.page.title.clone_from(name);
            }
        }
        for c in &mut view.components {
            c.designator = path.designator(c);
            // Drawing IDs still identify the editable source. Population and
            // comment overrides are keyed by the compiled physical package.
            c.package_id = Some(scoped(instance, c.physical_id()));
        }
    }
    let mut names = std::collections::HashMap::new();
    for net in crate::connectivity::compile(state) {
        if let [name] = net.names.as_slice() {
            for object in net.drawing_ids {
                names.insert(object, name.clone());
            }
        }
    }
    for label in &mut view.labels {
        if label.power.is_none()
            && let Some(name) = names.get(&id(label.id))
        {
            label.name.clone_from(name);
        }
    }
    Some(view)
}

/// Parent-to-child sheet symbols in each physical path, including the
/// original path through unscoped symbols. Descendants use compiled IDs.
pub(crate) fn lineages(s: &Schematic) -> std::collections::HashMap<Id, (Vec<Id>, String)> {
    use std::collections::HashMap;
    let mut result = HashMap::new();
    let mut stack = s
        .sheets
        .iter()
        .filter(|page| s.instances(page.id).next().is_none())
        .map(|page| (page, None, Vec::new(), String::new()))
        .collect::<Vec<_>>();
    while let Some((page, scope, chain, parent)) = stack.pop() {
        for sym in &page.symbols {
            let Some(child) = s.sheets.iter().find(|p| p.id == sym.child) else {
                continue;
            };
            let id = scope.map_or(sym.id, |p| scoped(p, sym.id));
            if result.contains_key(&id) || result.len() >= s.sheets.len() + 4096 {
                continue;
            }
            let mut path = chain.clone();
            path.push(id);
            let label = format!("{parent}/{}", sym.channel.as_ref().unwrap_or(&child.name));
            result.insert(id, (path.clone(), label.clone()));
            stack.push((
                child,
                scope.or(sym.channel.as_ref().map(|_| sym.id)).map(|_| id),
                path,
                label,
            ));
        }
    }
    result
}
