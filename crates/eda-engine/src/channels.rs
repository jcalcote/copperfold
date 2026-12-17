//! Compile explicit sheet instances without duplicating editable documents.
use eda_model::{Component, Id, ProjectState, Schematic};
use sha2::{Digest, Sha256};
use std::borrow::Cow;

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
pub(crate) fn occurrences(s: &Schematic) -> impl Iterator<Item = (&Component, Id, String)> {
    s.components.iter().flat_map(move |c| {
        std::iter::once((c, c.physical_id(), c.designator.clone())).chain(
            s.instances(c.sheet_id).filter_map(move |sym| {
                sym.channel
                    .as_ref()
                    .map(|name| (c, scoped(sym.id, c.physical_id()), reference(sym, c, name)))
            }),
        )
    })
}

pub(crate) fn expanded(state: &ProjectState) -> Cow<'_, ProjectState> {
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
    let mut copies = vec![];
    for sym in sch.sheets.iter_mut().flat_map(|p| &mut p.symbols) {
        let Some(name) = sym.channel.take() else {
            continue;
        };
        let Some(child) = source.sheets.iter().find(|p| p.id == sym.child) else {
            continue;
        };
        let mut copy = source
            .document(source.file_id(child))
            .expect("existing child document");
        let id = |i| scoped(sym.id, i);
        sym.child = id(child.id);
        for entry in &mut sym.entries {
            if !crate::bus::indexed(&entry.name) {
                entry.name = physical_name(&entry.name, &name);
            }
        }
        for sheet in &mut copy.sheets {
            for pair in &mut sheet.pairs {
                pair.name = physical_name(&pair.name, &name);
                pair.positive = id(pair.positive);
                pair.negative = id(pair.negative);
            }
            for bus in &mut sheet.buses {
                bus.sheet_id = sym.child;
                bus.id = id(bus.id);
            }
            sheet.id = sym.child;
            sheet.name = name.clone();
            for t in &mut sheet.ports {
                t.id = id(t.id);
                if !crate::bus::indexed(&t.name) {
                    t.name = physical_name(&t.name, &name);
                }
            }
        }
        for c in &mut copy.components {
            c.designator = reference(sym, c, &name);
            c.sheet_id = sym.child;
            c.id = id(c.id);
            c.package_id = c.package_id.map(id);
        }
        for b in &mut copy.bindings {
            b.id = id(b.id);
            b.component_id = id(b.component_id);
        }
        for w in &mut copy.wires {
            w.id = id(w.id);
            w.sheet_id = sym.child;
        }
        for j in &mut copy.junctions {
            j.id = id(j.id);
            j.sheet_id = sym.child;
        }
        for l in &mut copy.labels {
            l.id = id(l.id);
            l.sheet_id = sym.child;
        }
        copies.push(copy);
    }
    for copy in copies {
        sch.sheets.extend(copy.sheets);
        sch.components.extend(copy.components);
        sch.bindings.extend(copy.bindings);
        sch.labels.extend(copy.labels);
        sch.wires.extend(copy.wires);
        sch.junctions.extend(copy.junctions);
    }
    Cow::Owned(result)
}

/// Map compiled pin owners back to an editable occurrence and channel tab.
pub fn locate(s: &Schematic, component: Id) -> Option<(&Component, Option<Id>, String)> {
    if let Some(part) = s.components.iter().find(|c| c.id == component) {
        return Some((part, None, part.designator.clone()));
    }
    for symbol in s.sheets.iter().flat_map(|p| &p.symbols) {
        if let Some(name) = &symbol.channel
            && let Some(part) = s
                .components
                .iter()
                .find(|c| c.sheet_id == symbol.child && scoped(symbol.id, c.id) == component)
        {
            return Some((part, Some(symbol.id), reference(symbol, part, name)));
        }
    }
    None
}

/// Physical views use the project net names, including any parent overrides.
pub fn display_channel(state: &ProjectState, instance: Id) -> Option<Schematic> {
    let symbol = state
        .schematic
        .sheets
        .iter()
        .flat_map(|p| &p.symbols)
        .find(|sym| sym.id == instance)?;
    let child = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == symbol.child)?;
    let mut view = state.schematic.document(state.schematic.file_id(child))?;
    let id = |source| {
        if symbol.channel.is_some() {
            scoped(instance, source)
        } else {
            source
        }
    };
    if let Some(name) = &symbol.channel {
        for page in &mut view.sheets {
            if page.page.title == child.name {
                page.page.title.clone_from(name);
            }
        }
        for c in &mut view.components {
            c.designator = reference(symbol, c, name);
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
