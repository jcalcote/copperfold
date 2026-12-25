//! Resolve physical endpoints independently of net names. Use the engine's
//! contact graph a second time without the logical links for readability.
use super::*;
use eda_engine::{
    bus, channels,
    connectivity::{self, CompiledNet},
};
use eda_model::Point;

const NEAR: u64 = 12_000_000;
type Key = (Id, Id);
struct Pin {
    sheet: Id,
    occurrence: Option<Id>,
    reference: String,
    source: String,
    number: String,
    at: Point,
    net: Option<usize>,
    hidden: bool,
    row: Value,
}

struct Drawing {
    pins: BTreeMap<Key, Pin>,
    nets: Vec<CompiledNet>,
    sheet: Option<Id>,
    occurrence: Option<Id>,
}

impl Drawing {
    fn selected(&self, p: &Pin) -> bool {
        self.sheet.is_none_or(|s| p.sheet == s)
            && self.occurrence.is_none_or(|o| p.occurrence == Some(o))
    }
    fn resolve(&self, v: &Value) -> Result<Option<Key>> {
        if v.get("component_id").is_some() {
            let key = (decode(&v["component_id"])?, decode(&v["symbol_pin_id"])?);
            return Ok(self
                .pins
                .get(&key)
                .filter(|p| self.selected(p))
                .map(|_| key));
        }
        let reference = v["reference"].as_str().context("Supply a reference")?;
        let number = v["pin"].as_str().context("Supply a pin")?;
        ensure!(
            !reference.trim().is_empty() && !number.trim().is_empty(),
            "Use nonempty reference and pin"
        );
        let mut matches = self.pins.iter().filter(|(_, p)| {
            self.selected(p)
                && (p.reference.eq_ignore_ascii_case(reference)
                    || p.source.eq_ignore_ascii_case(reference))
                && p.number == number
        });
        let first = matches.next().map(|(k, _)| *k);
        ensure!(
            matches.next().is_none(),
            "Ambiguous {reference} pin {number} · choose an occurrence or use component_id and symbol_pin_id"
        );
        Ok(first)
    }
    fn members(&self, n: usize) -> impl Iterator<Item = Key> + '_ {
        self.nets[n]
            .pins
            .iter()
            .map(|p| (p.component_id, p.symbol_pin_id))
    }
    fn rows(&self, keys: impl IntoIterator<Item = Key>) -> Vec<&Value> {
        keys.into_iter().map(|k| &self.pins[&k].row).collect()
    }
    fn check(&self, s: &ProjectState, groups: &[Value]) -> Result<Value> {
        let mut findings = vec![];
        let mut used = BTreeSet::new();
        let mut owners = BTreeMap::new();
        for (group, items) in groups.iter().enumerate() {
            let mut expected = BTreeSet::new();
            let mut nets = BTreeSet::new();
            for endpoint in items.as_array().context("Supply pin groups")? {
                let Some(k) = self.resolve(endpoint)? else {
                    findings.push(json!({"kind":"unknown","group":group,"endpoint":endpoint,"action":"Inspect the sheet and physical pin IDs"}));
                    continue;
                };
                ensure!(
                    used.insert(k),
                    "Duplicate endpoint {endpoint} · use disjoint groups"
                );
                expected.insert(k);
                if let Some(n) = self.pins[&k].net {
                    nets.insert(n);
                } else {
                    findings.push(json!({"kind":"missing","group":group,"endpoint":self.pins[&k].row,"action":"Check hidden or unavailable pins"}));
                }
            }
            if nets.len() > 1 {
                findings.push(json!({"kind":"split","group":group,"pins":self.rows(expected.iter().copied()),"action":"Connect the listed islands at their electrical anchors"}));
            }
            for n in nets {
                if let Some(other) = owners.insert(n, group) {
                    findings.push(json!({"kind":"joined","groups":[other,group],"net":n,"pins":self.rows(self.members(n)),"action":"Inspect shared labels, branch contacts and crossings"}));
                }
                let extra = self.rows(self.members(n).filter(|k| !expected.contains(k)));
                if !extra.is_empty() {
                    findings.push(json!({"kind":"unintended","group":group,"net":n,"pins":extra,"action":"Check unexpected contacts or include intended remote members"}));
                }
            }
        }
        let readability = self.readability(s, &used)?;
        Ok(
            json!({"matches":findings.is_empty(),"findings":findings,"readability":readability,"pins":self.rows(used),"near_manhattan_native":NEAR}),
        )
    }
    fn readability(&self, s: &ProjectState, used: &BTreeSet<Key>) -> Result<Vec<Value>> {
        let sc = &s.schematic;
        let mut exempt = BTreeSet::new();
        let mut signals = BTreeSet::new();
        for sheet in &sc.sheets {
            for scope in std::iter::once(None).chain(
                channels::views(sc, sheet.id)
                    .into_iter()
                    .map(|(id, _)| Some(id)),
            ) {
                let physical = |id| {
                    channels::drawing_scope(sc, scope).map_or(id, |tab| channels::scoped(tab, id))
                };
                exempt.extend(
                    sheet
                        .ports
                        .iter()
                        .chain(sheet.symbols.iter().flat_map(|p| &p.entries))
                        .map(|t| physical(t.id)),
                );
                for l in sc
                    .labels
                    .iter()
                    .filter(|l| l.sheet_id == sheet.id && !l.is_power_flag())
                {
                    if l.power.is_some() || rail(&l.name) {
                        exempt.insert(physical(l.id));
                    } else {
                        signals.insert(physical(l.id));
                    }
                }
            }
        }
        for group in bus::groups(s) {
            exempt.extend(group.members);
        }
        let mut islands = BTreeMap::new();
        for (i, n) in connectivity::drawn_islands(s).iter().enumerate() {
            if n.drawing_ids.iter().any(|id| signals.contains(id)) {
                for p in &n.pins {
                    islands.insert((p.component_id, p.symbol_pin_id), i);
                }
            }
        }
        let mut warnings = vec![];
        let nets = used
            .iter()
            .filter_map(|k| self.pins[k].net)
            .collect::<BTreeSet<_>>();
        for n in nets {
            let net = &self.nets[n];
            if net.drawing_ids.iter().any(|id| exempt.contains(id))
                || net.pins.iter().any(|p| p.hidden)
            {
                continue;
            }
            let keys = self
                .members(n)
                .filter(|k| self.selected(&self.pins[k]) && islands.contains_key(k))
                .collect::<Vec<_>>();
            for (i, k) in keys.iter().enumerate() {
                let a = &self.pins[k];
                for other in &keys[..i] {
                    let b = &self.pins[other];
                    if a.hidden
                        || b.hidden
                        || a.occurrence != b.occurrence
                        || islands[k] == islands[other]
                    {
                        continue;
                    }
                    let distance =
                        a.at.x
                            .abs_diff(b.at.x)
                            .saturating_add(a.at.y.abs_diff(b.at.y));
                    if distance <= NEAR {
                        ensure!(
                            warnings.len() < 1024,
                            "Too many short label links · check fewer groups"
                        );
                        warnings.push(json!({"kind":"label_only","net":n,"names":net.names,"pins":[a.row,b.row],"distance_native":distance,
                            "reason":"Nearby pins share a compiled net through labels without a continuous drawn connection",
                            "action":"Draw an orthogonal wire between the anchors. Keep the name on the wire and join branches at a shared tap."}));
                    }
                }
            }
        }
        Ok(warnings)
    }
}

fn rail(name: &str) -> bool {
    let n = name.trim().to_ascii_uppercase();
    matches!(
        n.as_str(),
        "GND" | "AGND" | "DGND" | "PGND" | "VCC" | "VDD" | "VSS" | "VEE" | "VBAT" | "AVDD" | "DVDD"
    ) || n
        .trim_start_matches(['+', '-'])
        .strip_suffix('V')
        .is_some_and(|v| v.parse::<f64>().is_ok())
}

pub(super) fn inspect(s: &ProjectState, args: &Value) -> Result<Value> {
    let sc = &s.schematic;
    let sheet: Option<Id> = args.get("sheet_id").map(decode).transpose()?;
    let occurrence: Option<Id> = args.get("occurrence").map(decode).transpose()?;
    let selected = |id| sheet.is_none_or(|s| s == id);
    let mut sheets = vec![];
    let mut views = BTreeMap::new();
    for page in &sc.sheets {
        let tabs = channels::views(sc, page.id);
        if selected(page.id) {
            ensure!(
                occurrence.is_none()
                    || sheet.is_some() && tabs.iter().any(|(id, _)| Some(*id) == occurrence),
                "Choose a sheet_id and a listed occurrence"
            );
            sheets.push(json!({"sheet_id":page.id,"document_id":sc.file_id(page),"name":page.name,
                "snap_grid_native":page.snap_grid_native,"width":page.width,"height":page.height,
                "ports":page.ports,"symbols":page.symbols,"buses":page.buses,"masks":page.masks,"directives":page.directives,
                "occurrences":tabs.iter().map(|(id,name)|json!({"id":id,"name":name})).collect::<Vec<_>>()}));
        }
        let mut list = tabs.into_iter().map(|(id, _)| Some(id)).collect::<Vec<_>>();
        if !list
            .iter()
            .any(|tab| channels::drawing_scope(sc, *tab).is_none())
        {
            list.push(None);
        }
        views.insert(page.id, list);
    }
    ensure!(
        !sheets.is_empty(),
        "Unknown sheet_id · inspect without a filter"
    );
    let nets = connectivity::compile(s);
    let membership = nets
        .iter()
        .enumerate()
        .flat_map(|(n, net)| {
            net.pins
                .iter()
                .map(move |p| ((p.component_id, p.symbol_pin_id), n))
        })
        .collect::<BTreeMap<_, _>>();
    let mut d = Drawing {
        pins: BTreeMap::new(),
        nets,
        sheet,
        occurrence,
    };
    let symbols = s
        .symbols
        .symbols
        .iter()
        .map(|sym| (sym.id, sym))
        .collect::<BTreeMap<_, _>>();
    let mut components = vec![];
    for (c, physical, tab, reference) in channels::physical_occurrences(sc) {
        let tab = tab.or_else(|| {
            views[&c.sheet_id]
                .iter()
                .find(|v| channels::drawing_scope(sc, **v).is_none())
                .copied()
                .flatten()
        });
        let component_id =
            channels::drawing_scope(sc, tab).map_or(c.id, |id| channels::scoped(id, c.id));
        if selected(c.sheet_id) && occurrence.is_none_or(|id| tab == Some(id)) {
            components.push(json!({"component_id":component_id,"physical_id":physical,"occurrence":tab,"reference":reference,"source":c}));
        }
        let Some(sym) = symbols.get(&c.symbol_id) else {
            continue;
        };
        for p in &sym.pins {
            let key = (component_id, p.id);
            let net = membership.get(&key).copied();
            let at = connectivity::pin_position(c, p.position);
            let a = c
                .part_options
                .pin_assignments
                .get(&p.number)
                .cloned()
                .unwrap_or_default();
            let active = sym.active_function(p, &c.part_options);
            let row = json!({"component_id":component_id,"symbol_pin_id":p.id,"reference":reference,"pin":p.number,"name":a.shown(p,sym.functions(p)),
                "base_name":p.name,"base_type":p.electrical_type,"functions":sym.functions(p),"assignment":a,
                "graphic":active.map_or_else(||sym.display.pin_functions.get(&p.id).map_or(Default::default(),|d|d.graphic),|f|f.graphic),
                "sheet_id":c.sheet_id,"occurrence":tab,"source_component_id":c.id,"source_reference":c.designator,
                "physical_id":physical,"position":at,"hidden":p.hidden,"electrical_type":active.map_or(p.electrical_type,|f|f.electrical_type),"net":net});
            d.pins.insert(
                key,
                Pin {
                    sheet: c.sheet_id,
                    occurrence: tab,
                    source: c.designator.clone(),
                    reference: reference.clone(),
                    number: p.number.clone(),
                    at,
                    net,
                    hidden: p.hidden,
                    row,
                },
            );
        }
    }
    if let Some(groups) = args.get("groups").and_then(Value::as_array) {
        return d.check(s, groups);
    }
    let mut keys = BTreeSet::new();
    if let Some(endpoints) = args.get("endpoints").and_then(Value::as_array) {
        for e in endpoints {
            keys.insert(
                d.resolve(e)?
                    .with_context(|| format!("Unknown endpoint {e}"))?,
            );
        }
        components.retain(|c| keys.iter().any(|k| c["component_id"] == json!(k.0)));
    } else {
        keys.extend(
            d.pins
                .iter()
                .filter(|(_, p)| d.selected(p))
                .map(|(k, _)| *k),
        );
    }
    let mut drawings = BTreeMap::new();
    for (sheet_id, tabs) in &views {
        if !selected(*sheet_id) {
            continue;
        }
        for &tab in tabs {
            if occurrence.is_some() && tab != occurrence {
                continue;
            }
            let page = sc.sheets.iter().find(|p| p.id == *sheet_id).unwrap();
            for source in sc
                .wires
                .iter()
                .filter(|w| w.sheet_id == *sheet_id)
                .map(|w| w.id)
                .chain(
                    sc.labels
                        .iter()
                        .filter(|l| l.sheet_id == *sheet_id)
                        .map(|l| l.id),
                )
                .chain(
                    sc.junctions
                        .iter()
                        .filter(|j| j.sheet_id == *sheet_id)
                        .map(|j| j.id),
                )
                .chain(
                    page.ports
                        .iter()
                        .chain(page.symbols.iter().flat_map(|p| &p.entries))
                        .map(|t| t.id),
                )
            {
                let id = channels::drawing_scope(sc, tab)
                    .map_or(source, |o| channels::scoped(o, source));
                drawings.insert(id, json!({"source_id":source,"occurrence":tab}));
            }
        }
    }
    let nets=d.nets.iter().enumerate().filter(|(n,net)|d.members(*n).any(|k|keys.contains(&k))||
        args.get("endpoints").is_none()&&net.drawing_ids.iter().any(|id|drawings.contains_key(id)))
        .map(|(n,net)|json!({"net":n,"names":net.names,"pins":d.rows(d.members(n)),"drawing_ids":net.drawing_ids,"wired":net.wired})).collect::<Vec<_>>();
    Ok(
        json!({"units":"native","native_per_mil":10000,"class_generation":s.manifest.bus_options(),"membership":eda_engine::directives::analyze(s),"sheets":sheets,"components":components,"pins":d.rows(keys),"nets":nets,
        "drawings":drawings,"wires":sc.wires.iter().filter(|w|selected(w.sheet_id)).collect::<Vec<_>>(),
        "junctions":sc.junctions.iter().filter(|j|selected(j.sheet_id)).collect::<Vec<_>>(),
        "branch_points":connectivity::schematic_junctions(s).into_iter().filter(|(id,_)|selected(*id)).collect::<Vec<_>>(),
        "labels":sc.labels.iter().filter(|l|selected(l.sheet_id)).collect::<Vec<_>>() }),
    )
}
