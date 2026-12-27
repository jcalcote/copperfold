//! The panel, graph and hover tree resolve the same stable physical keys.
//! Never store an index into a compiler result across project revisions.
use super::*;
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::desktop::ui) enum Key {
    Document(Id, Option<Id>),
    Part(Id),
    Pin(Id, Id),
    Drawing(Id),
    Net(Id, Option<Id>),
    Bus(Id),
}
#[derive(Clone)]
pub(super) struct Site {
    pub page: Id,
    pub tab: Tab,
    pub instance: Option<Id>,
    pub source: Id,
    pub at: Point,
    pub name: String,
    pub detail: String,
    pub kind: usize,
    pub power: bool,
}
impl Site {
    pub fn on(&self, other: &Site) -> bool {
        self.page == other.page && self.instance == other.instance
    }
}
#[derive(Default)]
pub(super) struct Model {
    pub sites: HashMap<Key, Site>,
    pub group: HashMap<Key, usize>,
    pub members: Vec<Vec<Key>>,
    pub islands: HashMap<Key, usize>,
    pub buses: Vec<(String, Vec<Key>, Vec<usize>)>,
    pub packages: HashMap<Id, Id>,
    pub pins: HashMap<Id, Vec<Key>>,
    pub paths: HashMap<Key, Vec<Point>>,
}
fn keys(n: &CompiledNet) -> impl Iterator<Item = Key> + '_ {
    n.drawing_ids.iter().map(|&id| Key::Drawing(id)).chain(
        n.pins
            .iter()
            .map(|p| Key::Pin(p.component_id, p.symbol_pin_id)),
    )
}
impl Key {
    pub fn base(self) -> Self {
        match self {
            Self::Net(id, None) | Self::Bus(id) => Self::Drawing(id),
            Self::Net(id, Some(pin)) => Self::Pin(id, pin),
            _ => self,
        }
    }
    pub fn net(self) -> Self {
        match self {
            Self::Drawing(id) => Self::Net(id, None),
            Self::Pin(id, pin) => Self::Net(id, Some(pin)),
            _ => self,
        }
    }
}
impl Model {
    pub fn build(state: &ProjectState, nets: &[CompiledNet]) -> Self {
        let sch = &state.schematic;
        let mut m = Self::default();
        for page in &sch.sheets {
            let views = channels::views(sch, page.id);
            let occurrences = if views.len() > 1 {
                views.into_iter().map(|(v, s)| (Some(v), s)).collect()
            } else {
                vec![(None, page.name.clone())]
            };
            for (instance, name) in occurrences {
                let tab = page.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
                let doc = Site {
                    page: page.id,
                    tab,
                    instance,
                    source: page.id,
                    at: Point::new(page.width / 2, page.height / 2),
                    name,
                    detail: String::new(),
                    kind: 7,
                    power: false,
                };
                m.sites
                    .insert(Key::Document(page.id, instance), doc.clone());
                let scope = channels::drawing_scope(sch, instance);
                let mut add =
                    |id, at, kind, name: String, detail: String, power, path: &[Point]| {
                        let key = Key::Drawing(scope.map_or(id, |s| channels::scoped(s, id)));
                        m.sites.insert(
                            key,
                            Site {
                                source: id,
                                at,
                                name,
                                detail,
                                kind,
                                power,
                                ..doc.clone()
                            },
                        );
                        if !path.is_empty() {
                            m.paths.insert(key, path.to_vec());
                        }
                    };
                for w in sch.wires.iter().filter(|w| w.sheet_id == page.id) {
                    if let Some(&at) = w.vertices.first() {
                        add(
                            w.id,
                            at,
                            6,
                            "Wire".into(),
                            format!("{} vertices", w.vertices.len()),
                            false,
                            &w.vertices,
                        )
                    }
                }
                for j in sch.junctions.iter().filter(|j| j.sheet_id == page.id) {
                    add(
                        j.id,
                        j.position,
                        6,
                        "Junction".into(),
                        String::new(),
                        false,
                        &[],
                    )
                }
                for l in sch.labels.iter().filter(|l| l.sheet_id == page.id) {
                    add(
                        l.id,
                        l.position,
                        1,
                        l.name.clone(),
                        if l.power.is_some() {
                            "Power Port"
                        } else {
                            "Net Label"
                        }
                        .into(),
                        l.power.is_some(),
                        &[],
                    )
                }
                for b in &page.buses {
                    if let Some(&at) = b.vertices.first() {
                        add(
                            b.id,
                            at,
                            6,
                            if b.entry { "Bus Entry" } else { "Bus" }.into(),
                            String::new(),
                            false,
                            &b.vertices,
                        )
                    }
                }
                for t in &page.ports {
                    add(
                        t.id,
                        t.position,
                        if eda_engine::bus::Harness::fields(&t.name).is_some() {
                            4
                        } else {
                            2
                        },
                        t.name.clone(),
                        format!("Port · {:?}", t.io),
                        false,
                        &[],
                    )
                }
                for sym in &page.symbols {
                    let name = sym
                        .channel
                        .clone()
                        .or_else(|| {
                            sch.sheets
                                .iter()
                                .find(|p| p.id == sym.child)
                                .map(|p| p.name.clone())
                        })
                        .unwrap_or_default();
                    add(
                        sym.id,
                        sym.position,
                        5,
                        name,
                        "Sheet Symbol".into(),
                        false,
                        &[],
                    );
                    for t in &sym.entries {
                        add(
                            t.id,
                            t.position,
                            3,
                            t.name.clone(),
                            format!("Entry · {:?}", t.io),
                            false,
                            &[],
                        )
                    }
                }
            }
        }
        for (part, package, instance, name) in channels::physical_occurrences(sch) {
            let instance = instance.filter(|_| sch.repeated(part.sheet_id));
            let Some(doc) = m
                .sites
                .get(&Key::Document(part.sheet_id, instance))
                .cloned()
            else {
                continue;
            };
            let id = channels::drawing_scope(sch, instance)
                .map_or(part.id, |s| channels::scoped(s, part.id));
            let symbol = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == part.symbol_id);
            let shown = symbol.map_or(name.clone(), |s| s.part_designator(&name));
            let owner = Site {
                source: part.id,
                at: part.position,
                name: shown.clone(),
                detail: part.value.clone(),
                kind: 7,
                ..doc
            };
            m.packages.insert(id, package);
            m.sites.insert(Key::Part(id), owner.clone());
            if let Some(symbol) = symbol {
                for p in &symbol.pins {
                    let key = Key::Pin(id, p.id);
                    m.sites.insert(
                        key,
                        Site {
                            at: eda_engine::connectivity::pin_position(part, p.position),
                            kind: 0,
                            name: format!("{}-{}", shown, p.number),
                            detail: format!("{} · {:?}", p.name, p.electrical_type),
                            ..owner.clone()
                        },
                    );
                    m.pins.entry(id).or_default().push(key);
                }
            }
        }
        for (i, n) in nets.iter().enumerate() {
            let entries = keys(n)
                .filter(|k| m.sites.contains_key(k))
                .collect::<Vec<_>>();
            for &k in &entries {
                m.group.insert(k, i);
            }
            m.members.push(entries);
        }
        for (i, n) in eda_engine::connectivity::drawn_islands(state)
            .iter()
            .enumerate()
        {
            for k in keys(n) {
                m.islands.insert(k, i);
            }
        }
        for bus in eda_engine::bus::groups(state) {
            let mut entries = bus
                .drawings
                .iter()
                .copied()
                .map(Key::Drawing)
                .filter(|k| m.sites.contains_key(k))
                .collect::<Vec<_>>();
            entries.sort_by_key(|k| m.sites[k].source);
            if entries.is_empty() {
                continue;
            }
            let name = entries
                .iter()
                .map(|k| &m.sites[k])
                .find(|p| matches!(p.kind, 1..=4))
                .map_or("Bus", |p| p.name.as_str())
                .to_owned();
            let children = nets
                .iter()
                .enumerate()
                .filter_map(|(i, n)| {
                    n.drawing_ids
                        .iter()
                        .any(|id| bus.members.contains(id))
                        .then_some(i)
                })
                .collect();
            m.buses.push((name, entries, children));
        }
        m.buses.sort_by(|a, b| a.0.cmp(&b.0));
        m
    }
    pub fn label(&self, key: Key) -> String {
        self.sites
            .get(&key.base())
            .map_or_else(String::new, |s| format!("{}  ·  {}", s.name, s.detail))
    }
    pub fn related(&self, k: Key) -> Vec<Key> {
        if let Key::Bus(_) = k
            && let Some((_, ids, nets)) = self.buses.iter().find(|v| v.1.contains(&k.base()))
        {
            return ids
                .iter()
                .copied()
                .chain(nets.iter().flat_map(|&i| self.members[i].iter().copied()))
                .collect();
        }
        if let Key::Part(id) = k {
            return std::iter::once(k)
                .chain(self.pins.get(&id).into_iter().flatten().copied())
                .collect();
        }
        self.group
            .get(&k.base())
            .map_or_else(|| vec![k.base()], |&i| self.members[i].clone())
    }
    pub fn owner(&self, k: Key) -> String {
        self.sites
            .get(&k.base())
            .and_then(|s| self.sites.get(&Key::Document(s.page, s.instance)))
            .map_or_else(String::new, |s| s.name.clone())
    }
    pub fn net_key(&self, key: Key) -> Key {
        if let Key::Drawing(id) = key
            && self.buses.iter().any(|b| b.1.contains(&key))
        {
            Key::Bus(id)
        } else if matches!(key, Key::Pin(..)) {
            key
        } else {
            key.net()
        }
    }
}
impl NetNavigator {
    pub(super) fn net_name(&self, i: usize) -> String {
        let n = &self.nets[i];
        if n.names.is_empty() {
            format!("Unnamed · {} pins", n.pins.len())
        } else {
            n.names.join(" / ")
        }
    }
    pub(super) fn names(&self, key: Key) -> String {
        let Some(&i) = self.model.group.get(&key.base()) else {
            return "Disconnected".into();
        };
        let origin = &self.model.sites[&key.base()];
        let mut names = self.model.members[i]
            .iter()
            .map(|k| &self.model.sites[k])
            .filter(|v| origin.on(v) && matches!(v.kind, 1..=4))
            .map(|v| v.name.as_str())
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();
        format!(
            "Logical net · {}\nPhysical net · {}",
            if names.is_empty() {
                "Unnamed".into()
            } else {
                names.join(" / ")
            },
            self.net_name(i)
        )
    }
}
