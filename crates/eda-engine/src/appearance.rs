//! Drawing colors do not participate in the electrical compiler. A net color is
//! anchored to physical wire IDs, so renamed nets follow their circuit and two
//! occurrences of a child wire can be highlighted independently.
use crate::{
    EngineError,
    commands::ApplyEffects,
    connectivity::{self, CompiledNet},
};
use eda_model::schematic::{Symbol, SymbolStroke};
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
    Frame {
        symbol_id: Id,
        ink: SymbolInk,
        filled: bool,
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
            Edit::Frame {
                symbol_id,
                ink,
                filled,
            } => {
                let symbol = s
                    .symbols
                    .symbols
                    .iter_mut()
                    .find(|sym| sym.id == symbol_id)
                    .ok_or(EngineError::UnknownId)?;
                let frame = body_frame(symbol).ok_or(EngineError::InvalidGeometry)?;
                if !filled && (ink.background || ink.fill.is_some()) {
                    return Err(EngineError::InvalidGeometry);
                }
                for i in frame.sides {
                    let g = &mut symbol.artwork[i];
                    g.ink = SymbolInk {
                        local: true,
                        frame_fill: filled,
                        source_hollow: g.ink.source_hollow,
                        ..ink
                    };
                    objects.push(g.id);
                }
                (symbol_id, lib)
            }
            Edit::Graphic { id, ink, filled } => {
                let g = s
                    .symbols
                    .symbols
                    .iter_mut()
                    .flat_map(|s| &mut s.artwork)
                    .find(|g| g.id == id)
                    .ok_or(EngineError::UnknownId)?;
                if ink.frame_fill || g.ink.frame_fill {
                    return Err(EngineError::InvalidGeometry);
                }
                if filled {
                    crate::library::check_fill(&g.vertices)?;
                } else if ink.background || ink.fill.is_some() {
                    return Err(EngineError::InvalidGeometry);
                }
                if !filled && g.filled && g.vertices.first() != g.vertices.last() {
                    g.vertices.push(g.vertices[0]);
                }
                g.ink = SymbolInk {
                    local: true,
                    source_hollow: g.ink.source_hollow,
                    ..ink
                };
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
        if resistor(symbol) {
            continue;
        }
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
            if let Some(g) = fresh
                .artwork
                .iter()
                .find(|g| g.id == old.id && same_contour(old, g) && g.ink.background)
            {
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

/// Trace a perimeter from exact stroke endpoints. Bounds only eliminate
/// interior details. Never synthesize a missing side or bridge a gap.
#[derive(Debug, Clone)]
pub struct Frame {
    pub sides: Vec<usize>,
    pub corners: Vec<eda_model::Point>,
}

pub fn body_frame(symbol: &Symbol) -> Option<Frame> {
    use crate::geometry::{P, inside_polygon, segments_intersect};
    use eda_model::Point;
    let anchors: HashSet<_> = symbol
        .pins
        .iter()
        .filter(|p| !p.hidden)
        .map(|p| p.position)
        .collect();
    if anchors.len() < 2 {
        return None;
    }
    let mut contacts = HashMap::new();
    let mut joins = HashMap::<Point, Vec<usize>>::new();
    let mut detail = Vec::new();
    for (i, g) in symbol.artwork.iter().enumerate() {
        let a = *g.vertices.first()?;
        let b = *g.vertices.last()?;
        if g.vertices.len() == 2 && !g.filled && (anchors.contains(&a) || anchors.contains(&b)) {
            let (pin, end) = if anchors.contains(&a) { (a, b) } else { (b, a) };
            if pin == end
                || (pin.x != end.x && pin.y != end.y)
                || contacts.insert(pin, end).is_some()
            {
                return None;
            }
            continue;
        }
        detail.extend_from_slice(&g.vertices);
        if !g.filled && a != b {
            joins.entry(a).or_default().push(i);
            joins.entry(b).or_default().push(i);
        }
    }
    if contacts.len() != anchors.len() || joins.is_empty() {
        return None;
    }
    let extreme = *detail.iter().min_by_key(|p| (p.x, p.y))?;
    // A unique outer loop includes the leftmost, then uppermost point.
    let mut i = *joins.get(&extreme)?.first()?;
    let mut at = extreme;
    let mut sides = Vec::new();
    let mut corners = Vec::new();
    let first = &symbol.artwork[i];
    loop {
        let g = &symbol.artwork[i];
        if g.width != first.width || g.ink != first.ink {
            return None;
        }
        let n = g.vertices.len() - 1;
        if corners.len() + n > 2048 {
            return None;
        }
        sides.push(i);
        if g.vertices[0] == at {
            corners.extend_from_slice(&g.vertices[..n]);
            at = g.vertices[n];
        } else {
            corners.extend(g.vertices[1..].iter().rev().copied());
            at = g.vertices[0];
        }
        let [left, right] = joins.get(&at)?.as_slice() else {
            return None;
        };
        if at == extreme {
            break;
        }
        i = if *left == i { *right } else { *left };
    }
    crate::library::check_fill(&corners).ok()?;
    let polygon: Vec<P> = corners.iter().copied().map(Into::into).collect();
    let boundary = |p: Point| {
        polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .any(|(&a, &b)| segments_intersect(a, b, p.into(), p.into()))
    };
    if contacts
        .iter()
        .any(|(pin, end)| inside_polygon((*pin).into(), &polygon) || !boundary(*end))
        || detail
            .iter()
            .any(|p| !inside_polygon((*p).into(), &polygon))
    {
        return None;
    }
    sides.sort_unstable();
    Some(Frame { sides, corners })
}

impl Frame {
    pub fn rectangle(&self) -> bool {
        self.corners.len() == 4
            && self
                .corners
                .iter()
                .zip(self.corners.iter().cycle().skip(1))
                .all(|(a, b)| a.x == b.x || a.y == b.y)
    }
    pub fn graphic(&self, symbol: &Symbol) -> SymbolStroke {
        let mut g = symbol.artwork[self.sides[0]].clone();
        g.vertices = self.corners.clone();
        g.vertices.push(self.corners[0]);
        g.filled = g.ink.frame_fill;
        g.ink.frame_fill = false;
        g
    }
    /// Present a single contour for styling without replacing source objects.
    pub fn joined(&self, symbol: &Symbol) -> Symbol {
        let mut copy = symbol.clone();
        for &index in self.sides[1..].iter().rev() {
            copy.artwork.remove(index);
        }
        copy.artwork[self.sides[0]] = self.graphic(symbol);
        copy
    }
}

/// Classify without changing the symbol. Only a single enclosing rectangle
/// with visible pin anchors beyond its edges is safe to propose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyCandidate {
    pub index: usize,
    pub frame: bool,
    pub review_only: bool,
}

/// Source prefixes may be library defaults (R, R?) or annotated references.
/// Do not infer a resistor from a two-pin rectangular shape alone.
pub fn resistor_reference(reference: &str) -> bool {
    reference
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '?')
        .eq_ignore_ascii_case("R")
}

pub fn resistor(symbol: &Symbol) -> bool {
    symbol.id == crate::sourcing::FIXED_SYMBOL_ID
        || symbol
            .import
            .as_ref()
            .is_some_and(|o| resistor_reference(&o.prefix))
}

pub fn body_candidate(symbol: &Symbol) -> Result<BodyCandidate, &'static str> {
    if resistor(symbol) {
        return Err("Resistor · excluded from fill suggestions");
    }
    if symbol.artwork.is_empty() {
        return Err("No library outline");
    }
    if symbol.artwork.iter().any(|g| g.filled && g.ink.background) {
        return Err("Body already filled");
    }
    let mut found = None;
    for (index, g) in symbol.artwork.iter().enumerate() {
        let [a, b, c, d, end] = g.vertices.as_slice() else {
            continue;
        };
        if a != end
            || a.x == c.x
            || a.y == c.y
            || !((a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y)
                || (a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x))
        {
            continue;
        }
        if found.replace(index).is_some() {
            return Err("Multiple rectangular outlines");
        }
    }
    if let Some(frame) = body_frame(symbol) {
        if found.is_some() {
            return Err("Multiple rectangular outlines");
        }
        let index = frame.sides[0];
        let g = &symbol.artwork[index];
        if g.ink.frame_fill {
            return Err("Body already filled");
        }
        if !g.ink.is_default() {
            return Err("Project styling preserved");
        }
        return Ok(BodyCandidate {
            index,
            frame: true,
            review_only: !frame.rectangle(),
        });
    }
    let index = found.ok_or("No single closed rectangle")?;
    let g = &symbol.artwork[index];
    if g.ink.local {
        return Err("Project styling preserved");
    }
    if g.filled || g.ink.line.is_some() || g.ink.fill.is_some() {
        return Err("Already styled");
    }
    let (a, c) = (g.vertices[0], g.vertices[2]);
    let xs = a.x.min(c.x)..=a.x.max(c.x);
    let ys = a.y.min(c.y)..=a.y.max(c.y);
    let inside = |p: &eda_model::Point| xs.contains(&p.x) && ys.contains(&p.y);
    let mut anchors = HashSet::new();
    for pin in symbol.pins.iter().filter(|p| !p.hidden) {
        let p = pin.position;
        if xs.contains(&p.x) == ys.contains(&p.y) {
            return Err("Pin arrangement unclear");
        }
        anchors.insert((p.x, p.y));
    }
    if anchors.len() < 2 {
        return Err("Too few visible pins");
    }
    for other in &symbol.artwork {
        if other.vertices.iter().all(inside) {
            continue;
        }
        let [u, v] = other.vertices.as_slice() else {
            return Err("Artwork outside outline");
        };
        if !((anchors.contains(&(u.x, u.y)) && inside(v))
            || (anchors.contains(&(v.x, v.y)) && inside(u)))
            || (u.x != v.x && u.y != v.y)
        {
            return Err("Artwork outside outline");
        }
    }
    Ok(BodyCandidate {
        index,
        frame: false,
        review_only: g.ink.source_hollow,
    })
}

fn same_contour(a: &SymbolStroke, b: &SymbolStroke) -> bool {
    let path = |g: &SymbolStroke| {
        g.vertices.len()
            - usize::from(!g.vertices.is_empty() && g.vertices.first() == g.vertices.last())
    };
    a.width == b.width && a.vertices[..path(a)] == b.vertices[..path(b)]
}

/// Carry project choices across a matching reimport, without accepting a
/// changed pin map, footprint, geometry or unrelated provider metadata.
pub(crate) fn retain_styles(current: &Symbol, incoming: &mut Symbol) -> Result<(), EngineError> {
    let mut by_id: HashMap<_, _> = incoming.artwork.iter_mut().map(|g| (g.id, g)).collect();
    for old in &current.artwork {
        let new = by_id.remove(&old.id);
        if old.ink.local {
            let closed = |g: &SymbolStroke| g.filled || g.vertices.first() == g.vertices.last();
            let new = new
                .filter(|g| closed(old) == closed(g) && same_contour(old, g))
                .ok_or_else(|| {
                    EngineError::LibraryImport(format!(
                        "{}: styled outline changed. Review the source geometry before updating.",
                        current.name
                    ))
                })?;
            new.clone_from(old);
        } else if let Some(new) = new {
            // Legacy native files predate source-hollow metadata.
            new.ink.source_hollow = old.ink.source_hollow;
        }
    }
    Ok(())
}
