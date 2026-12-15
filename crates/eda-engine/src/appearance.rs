//! Drawing colors do not participate in the electrical compiler. A net color is
//! anchored to physical wire IDs, so renamed nets follow their circuit and two
//! occurrences of a child wire can be highlighted independently.
use crate::{
    EngineError,
    commands::ApplyEffects,
    connectivity::{self, CompiledNet},
};
use eda_model::{
    Id, ProjectState,
    schematic::{LocalColors, Rgb, SymbolInk},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Edit {
    Component {
        id: Id,
        colors: Option<LocalColors>,
    },
    Primitive {
        id: Id,
        color: Option<Rgb>,
    },
    Graphic {
        id: Id,
        ink: SymbolInk,
        filled: bool,
    },
    Net {
        wire_id: Id,
        color: Option<Rgb>,
    },
    ClearNets,
}

pub(crate) fn net_color(s: &ProjectState, n: &CompiledNet) -> Option<Rgb> {
    let colors = &s
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())?
        .net_colors;
    // Merging different colors must not depend on compiler traversal order.
    n.drawing_ids
        .iter()
        .filter_map(|id| colors.get(id).map(|c| (id, *c)))
        .min()
        .map(|(_, c)| c)
}
pub fn resolved(s: &ProjectState) -> HashMap<Id, Rgb> {
    let mut out = HashMap::new();
    if s.schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .is_some_and(|sheet| !sheet.net_colors.is_empty())
    {
        for net in connectivity::compile(s) {
            if let Some(color) = net_color(s, &net) {
                out.extend(net.drawing_ids.into_iter().map(|id| (id, color)));
            }
        }
    }
    out
}

pub(crate) fn apply(s: &mut ProjectState, edits: Vec<Edit>) -> Result<ApplyEffects, EngineError> {
    let mut objects = Vec::new();
    let mut docs = vec![];
    let sch = &mut s.schematic;
    let root = sch.id;
    let lib = s.symbols.id;
    for edit in edits {
        let (object, doc) = match edit {
            Edit::Component { id, colors } => {
                s.schematic
                    .components
                    .iter_mut()
                    .find(|v| v.id == id)
                    .ok_or(EngineError::UnknownId)?
                    .part_options
                    .local_colors = colors;
                (id, root)
            }
            Edit::Primitive { id, color } => {
                if let Some(w) = s.schematic.wires.iter_mut().find(|w| w.id == id) {
                    w.color = color;
                } else {
                    s.schematic
                        .labels
                        .iter_mut()
                        .find(|l| l.id == id)
                        .ok_or(EngineError::UnknownId)?
                        .color = color;
                }
                (id, root)
            }
            Edit::Graphic { id, ink, filled } => {
                let g = s
                    .symbols
                    .symbols
                    .iter_mut()
                    .flat_map(|s| &mut s.artwork)
                    .find(|g| g.id == id)
                    .ok_or(EngineError::UnknownId)?;
                if filled {
                    crate::library::check_fill(&g.vertices)?;
                } else if ink.background || ink.fill.is_some() || g.width == 0 && g.filled {
                    return Err(EngineError::InvalidGeometry);
                }
                if !filled && g.filled && g.vertices.first() != g.vertices.last() {
                    g.vertices.push(g.vertices[0]);
                }
                g.ink = ink;
                g.filled = filled;
                (id, lib)
            }
            Edit::Net { wire_id, color } => {
                let expanded = crate::channels::expanded(s);
                let wires: HashSet<_> = expanded.schematic.wires.iter().map(|w| w.id).collect();
                if !wires.contains(&wire_id) {
                    return Err(EngineError::UnknownId);
                }
                let net = connectivity::compile(&expanded)
                    .into_iter()
                    .find(|n| n.drawing_ids.contains(&wire_id))
                    .ok_or(EngineError::UnknownId)?;
                let colors = &mut s
                    .schematic
                    .sheets
                    .iter_mut()
                    .find(|p| p.file.is_none())
                    .ok_or(EngineError::UnknownId)?
                    .net_colors;
                colors.retain(|id, _| wires.contains(id));
                for id in net.drawing_ids.into_iter().filter(|id| wires.contains(id)) {
                    if let Some(c) = color {
                        colors.insert(id, c);
                    } else {
                        colors.remove(&id);
                    }
                    objects.push(id);
                }
                (wire_id, root)
            }
            Edit::ClearNets => {
                let first = s
                    .schematic
                    .sheets
                    .iter_mut()
                    .find(|p| p.file.is_none())
                    .ok_or(EngineError::UnknownId)?;
                objects.extend(first.net_colors.keys().copied());
                first.net_colors.clear();
                (first.id, root)
            }
        };
        objects.push(object);
        if !docs.contains(&doc) {
            docs.push(doc);
        }
    }
    objects.sort_unstable();
    objects.dedup();
    Ok((objects, docs, vec![]))
}

/// Re-read an explicitly chosen local KiCad package or project. Never replace
/// geometry or guess a fill from closed outlines in the native library.
pub fn recover(s: &ProjectState, source: &str) -> anyhow::Result<Vec<Edit>> {
    let provider = crate::library::open_source("kicad", source)?;
    let mut edits = Vec::new();
    for symbol in &s.symbols.symbols {
        let Some(origin) = symbol.import.as_ref().filter(|o| o.provider == "kicad") else {
            continue;
        };
        let Ok(part) = provider.resolve(&origin.device_key) else {
            continue;
        };
        let Some(fresh) = std::iter::once(&part.symbol)
            .chain(&part.other_units)
            .find(|x| {
                x.id == symbol.id
                    && x.import
                        .as_ref()
                        .is_some_and(|v| v.revision == origin.revision)
            })
        else {
            continue;
        };
        for old in &symbol.artwork {
            if old.filled || !old.ink.is_default() {
                continue;
            }
            let path = |g: &eda_model::schematic::SymbolStroke| {
                let v = &g.vertices;
                v.len() - usize::from(!v.is_empty() && v.first() == v.last())
            };
            if let Some(g) = fresh.artwork.iter().find(|g| {
                g.id == old.id
                    && g.width == old.width
                    && g.ink.background
                    && g.vertices[..path(g)] == old.vertices[..path(old)]
            }) {
                edits.push(Edit::Graphic {
                    id: old.id,
                    ink: g.ink,
                    filled: true,
                });
            }
        }
    }
    Ok(edits)
}

pub fn wire_for_hit(
    s: &ProjectState,
    drawing: Option<Id>,
    pin: impl Fn(&connectivity::CompiledPin) -> bool,
) -> Option<Id> {
    let full = crate::channels::expanded(s);
    let wires: HashSet<_> = full.schematic.wires.iter().map(|w| w.id).collect();
    connectivity::compile(&full)
        .into_iter()
        .find(|n| match drawing {
            Some(id) => n.drawing_ids.contains(&id),
            None => n.pins.iter().filter(|p| !p.hidden).any(&pin),
        })?
        .drawing_ids
        .into_iter()
        .find(|id| wires.contains(id))
}
