//! One occurrence graph for canvas, navigation and publication. Always resolve
//! through source IDs and compiled drawing IDs before formatting any captions.
use crate::{
    channels, connectivity,
    numbering::{self, Numbering, Row},
};
use eda_model::{
    Id, Manifest, Point, ProjectState, Sheet,
    schematic::{SheetTerminal, ZoneOrigin},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SheetStyle {
    None,
    #[default]
    Name,
    Number,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Location {
    None,
    #[default]
    Zone,
    Coordinates,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Ports {
    None,
    Entries,
    Ports,
    #[default]
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Format {
    pub sheet: SheetStyle,
    pub location: Location,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub automatic: bool,
    pub ports: Ports,
    pub entries: bool,
    pub connectors: bool,
    pub inherit: bool,
    /// Snapshot the inherited format when applying options. A saved project
    /// has the same meaning on a build server as on the originating desktop.
    pub format: Format,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            automatic: false,
            ports: Ports::Both,
            entries: true,
            connectors: true,
            inherit: true,
            format: Format::default(),
        }
    }
}
const SECTION: &str = "extension.cross_references";
impl Settings {
    pub fn read(m: &Manifest) -> Self {
        m.extensions
            .get(SECTION)
            .and_then(|v| v.get("data"))
            .and_then(|s| serde_json::from_str::<String>(s).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn store(self, m: &mut Manifest) {
        m.extensions.entry(SECTION.into()).or_default().insert(
            "data".into(),
            serde_json::to_string(&serde_json::to_string(&self).unwrap()).unwrap(),
        );
    }
    pub fn allows(self, source: Kind, target: Kind) -> bool {
        self.automatic
            && match (source, target) {
                (Kind::Port, Kind::Entry) => matches!(self.ports, Ports::Entries | Ports::Both),
                (Kind::Port, Kind::Port) => matches!(self.ports, Ports::Ports | Ports::Both),
                (Kind::Entry, Kind::Port) => self.entries,
                (Kind::Connector, Kind::Connector) => self.connectors,
                _ => false,
            }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Port,
    Entry,
    Connector,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Port => "Port",
            Self::Entry => "Sheet Entry",
            Self::Connector => "Off Sheet Connector",
        }
    }
}
pub fn child(parent: Id, symbol: &eda_model::schematic::SheetSymbol) -> Id {
    channels::scoped(channels::scoped(parent, symbol.id), symbol.child)
}
#[derive(Clone, Debug)]
pub struct Terminal {
    pub page: Id,
    pub id: Id,
    pub name: String,
    pub kind: Kind,
    pub at: Point,
    pub hidden: bool,
    pub drawing: Id,
}
#[derive(Default)]
pub struct Index {
    pub pages: Vec<Row>,
    pub names: HashMap<Id, String>,
    pub terminals: Vec<Terminal>,
    pub peers: HashMap<Id, Vec<Id>>,
    pub wires: HashMap<Id, Vec<Id>>,
    pub scopes: HashMap<Id, Id>,
    by_drawing: HashMap<Id, usize>,
}
impl Index {
    pub fn build(s: &ProjectState, n: &Numbering) -> Result<Self, crate::EngineError> {
        let sch = &s.schematic;
        let pages = numbering::rows(n, &s.manifest, sch, true)?;
        let mut index = Self {
            pages,
            ..Default::default()
        };
        let mut nets = HashMap::new();
        for (i, net) in connectivity::compile(s).into_iter().enumerate() {
            for id in net.drawing_ids {
                nets.insert(id, i);
                // An ambiguous electrical name cannot replace source lettering.
                if let [name] = net.names.as_slice() {
                    index.names.insert(id, name.clone());
                }
            }
        }
        let mut ports = HashMap::<_, Vec<_>>::new();
        let mut vertical = Vec::new();
        let mut wire_groups = HashMap::<_, Vec<_>>::new();
        let hierarchical =
            s.manifest.automatic_root().is_none() || connectivity::automatic_hierarchy(s);
        for row in &index.pages {
            let page = sch.sheets.iter().find(|p| p.id == row.sheet).unwrap();
            let scope = channels::drawing_scope(sch, row.tab);
            if let Some(id) = scope {
                index.scopes.insert(row.id, id);
            }
            let drawing = |id| scope.map_or(id, |v| channels::scoped(v, id));
            let mut add = |t: &SheetTerminal, kind| {
                let d = drawing(t.id);
                index.by_drawing.insert(d, index.terminals.len());
                index.terminals.push(Terminal {
                    page: row.id,
                    id: t.id,
                    at: t.position,
                    name: t.name.clone(),
                    kind,
                    hidden: t.hidden_reference,
                    drawing: d,
                });
                d
            };
            for t in &page.ports {
                let kind = if t.off_sheet {
                    Kind::Connector
                } else {
                    Kind::Port
                };
                let d = add(t, kind);
                if let Some(&net) = nets.get(&d) {
                    ports
                        .entry((net, kind, s.manifest.signal_key(&t.name)))
                        .or_default()
                        .push(d);
                }
            }
            for sym in &page.symbols {
                for t in &sym.entries {
                    let d = add(t, Kind::Entry);
                    if hierarchical {
                        vertical.push((d, child(row.id, sym), t));
                    }
                }
            }
            for w in sch.wires.iter().filter(|w| w.sheet_id == page.id) {
                if let Some(&net) = nets.get(&drawing(w.id)) {
                    wire_groups.entry((row.id, net)).or_default().push(w.id);
                }
            }
        }
        for group in ports.values() {
            for &id in group {
                let page = index.get(id).page;
                let others = group
                    .iter()
                    .copied()
                    .filter(|d| index.get(*d).page != page)
                    .collect::<Vec<_>>();
                index.peers.insert(id, others);
            }
        }
        for (d, page, t) in vertical {
            let child = index.row(page).sheet;
            let target = sch.sheets.iter().find(|p| p.id == child).unwrap();
            for port in target
                .ports
                .iter()
                .filter(|p| !p.off_sheet && p.matches_name(&t.name, s.manifest.exact_names()))
            {
                let other = index.drawing(page, port.id);
                // Bus declarations have a hierarchy edge but no scalar net.
                let linked = match (nets.get(&d), nets.get(&other)) {
                    (Some(a), Some(b)) => a == b,
                    (None, None) => {
                        crate::bus::declaration(
                            s,
                            index.row(index.get(d).page).sheet,
                            t.position,
                            &t.name,
                        ) && crate::bus::declaration(s, child, port.position, &port.name)
                    }
                    _ => false,
                };
                if linked {
                    index.peers.entry(d).or_default().push(other);
                    index.peers.entry(other).or_default().push(d);
                }
            }
        }
        for t in &index.terminals {
            if let Some(w) = nets
                .get(&t.drawing)
                .and_then(|net| wire_groups.get(&(t.page, *net)))
            {
                index.wires.insert(t.drawing, w.clone());
            }
        }
        Ok(index)
    }
    pub fn get(&self, d: Id) -> &Terminal {
        &self.terminals[self.by_drawing[&d]]
    }
    pub fn row(&self, id: Id) -> &Row {
        self.pages.iter().find(|r| r.id == id).unwrap()
    }
    pub fn targets(&self, t: &Terminal) -> impl Iterator<Item = &Terminal> {
        self.peers
            .get(&t.drawing)
            .into_iter()
            .flatten()
            .map(|d| self.get(*d))
    }
    pub fn drawing(&self, page: Id, id: Id) -> Id {
        self.scopes
            .get(&page)
            .map_or(id, |v| channels::scoped(*v, id))
    }
    /// Unselected pages retain readable references but have no destination.
    pub fn captions(
        &self,
        s: &ProjectState,
        physical: bool,
        numbers: &HashMap<Id, String>,
    ) -> HashMap<(Id, Id), Vec<(Id, String)>> {
        let mut out = HashMap::<_, Vec<_>>::new();
        let settings = Settings::read(&s.manifest);
        if !settings.automatic {
            return HashMap::new();
        }
        let page = |id| if physical { id } else { self.row(id).sheet };
        let mut duplicates = HashSet::new();
        let mut seen = HashMap::new();
        for row in &self.pages {
            let key = page(row.id);
            let base = match settings.format.sheet {
                SheetStyle::Name if physical => row.path.clone(),
                SheetStyle::Name => s
                    .schematic
                    .sheets
                    .iter()
                    .find(|p| p.id == row.sheet)
                    .unwrap()
                    .name
                    .clone(),
                SheetStyle::Number => numbers.get(&key).cloned().unwrap_or_default(),
                SheetStyle::None => String::new(),
            };
            if !base.is_empty() && seen.insert(base.clone(), key).is_some_and(|v| v != key) {
                duplicates.insert(base.clone());
            }
        }
        let mut emitted = HashSet::new();
        for t in self.terminals.iter().filter(|t| !t.hidden) {
            for dest in self.targets(t).filter(|d| settings.allows(t.kind, d.kind)) {
                let source = (page(t.page), t.id);
                // A shared Editor or logical print has one destination per actual source
                // object. Never print a link to this same port on its own page.
                if source == (page(dest.page), dest.id)
                    || !emitted.insert((source, page(dest.page), dest.id))
                {
                    continue;
                }
                let row = self.row(dest.page);
                let sheet = s
                    .schematic
                    .sheets
                    .iter()
                    .find(|p| p.id == row.sheet)
                    .unwrap();
                let key = page(row.id);
                let mut text = match settings.format.sheet {
                    SheetStyle::Name if physical => row.path.clone(),
                    SheetStyle::Name => sheet.name.clone(),
                    SheetStyle::Number => numbers.get(&key).cloned().unwrap_or_default(),
                    SheetStyle::None => String::new(),
                };
                let loc = location(sheet, dest.at, settings.format.location);
                if duplicates.contains(&text)
                    || text.trim().is_empty()
                        && (settings.format.sheet != SheetStyle::None || loc.is_empty())
                {
                    if !text.is_empty() {
                        text.push(' ')
                    }
                    text.push_str(&row.path)
                }
                if !loc.is_empty() {
                    text.push_str(&format!("[{loc}]"))
                }
                let list = out.entry(source).or_default();
                list.push((key, text, dest));
            }
        }
        out.into_iter()
            .map(|(source, list)| {
                let mut seen = HashSet::new();
                let mut duplicate = HashSet::new();
                for (_, text, _) in &list {
                    if !seen.insert(text.clone()) {
                        duplicate.insert(text.clone());
                    }
                }
                let labels = list
                    .into_iter()
                    .map(|(key, mut text, t)| {
                        if duplicate.contains(&text) {
                            let path = &self.row(t.page).path;
                            if settings.format.sheet == SheetStyle::None {
                                text.push_str(&format!(" {path}"));
                            }
                            text = format!("{text} ({})", coordinates(t.at));
                        }
                        (channels::scoped(key, t.id), text)
                    })
                    .collect();
                (source, labels)
            })
            .collect()
    }
}
fn coordinates(at: Point) -> String {
    format!(
        "{:.3}, {:.3} mm",
        at.x as f64 * 0.00000254,
        at.y as f64 * 0.00000254
    )
}
fn location(p: &Sheet, at: Point, style: Location) -> String {
    match style {
        Location::None => String::new(),
        Location::Coordinates => coordinates(at),
        Location::Zone => {
            use ZoneOrigin::*;
            let f = &p.page;
            let [l, t, r, b] = f.margins;
            let cell = |a: i64, lo: i64, hi: i64, n: i64, rev| {
                let v = (((a as f64 - lo as f64) / (hi - lo).max(1) as f64 * n as f64).floor()
                    as i64)
                    .clamp(0, n - 1);
                if rev { n - 1 - v } else { v }
            };
            let x = cell(
                at.x,
                l,
                p.width - r,
                i64::from(f.columns.max(1)),
                matches!(f.origin, TopRight | BottomRight),
            );
            let y = cell(
                at.y,
                t,
                p.height - b,
                i64::from(f.rows.max(1)),
                matches!(f.origin, BottomLeft | BottomRight),
            );
            format!("{}{}", x + 1, (b'A' + y as u8) as char)
        }
    }
}

/// Try both sides of the connector before moving a label up or down. Rectangles
/// are [left, top, right, bottom] in the caller's display or paper coordinates.
pub fn place(
    bounds: [f64; 4],
    anchor: [f64; 4],
    occupied: &mut Vec<[f64; 4]>,
    size: [f64; 2],
    gap: f64,
) -> [f64; 2] {
    let [w, h] = size;
    let [l, t, r, b] = anchor;
    let [x, y, u, v] = bounds;
    let clamp = |p: f64| p.clamp(x, (u - w).max(x));
    let left = clamp(l - w - gap);
    let right = clamp(r + gap);
    let mid = (t + b - h) * 0.5;
    let mut best = ([left, mid], f64::INFINITY);
    for i in 0..=48 {
        let offset = f64::from(i) * (gap + h.min(4. * gap));
        if offset > best.1 {
            break;
        }
        for top in [mid - offset, mid + offset] {
            if top < y || top + h > v {
                continue;
            }
            for at in [left, right, clamp((l + r - w) * 0.5)] {
                let mut cost = (at - r).max(l - at - w).max(0.) + offset;
                if cost >= best.1 {
                    continue;
                }
                for &[a, b, c, d] in occupied.iter() {
                    if a < at + w && b < top + h && c > at && d > top {
                        cost += 1000. * gap
                            + (c.min(at + w) - a.max(at)) * (d.min(top + h) - b.max(top));
                        if cost >= best.1 {
                            break;
                        }
                    }
                }
                if cost < best.1 {
                    best = ([at, top], cost)
                }
            }
        }
    }
    let [x, y] = best.0;
    occupied.push([x, y, x + w, y + h]);
    best.0
}
