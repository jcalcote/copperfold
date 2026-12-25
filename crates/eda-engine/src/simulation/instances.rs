//! Physical identity belongs to the compiled occurrence, never just its reference.
//! A legacy binding has no identity. Only explicit review establishes one.
use super::*;
use eda_model::{
    Component, Symbol,
    schematic::{ElectricalType, Pin},
};
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(schemars::JsonSchema, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Instance {
    pub unit: Option<u16>,
    pub package: bool,
    pub excluded: bool,
    pub common: BTreeSet<String>,
    pub parameters: Vec<spice::Setting>,
    pub link: Option<Link>,
}
impl Instance {
    pub(super) fn legacy(&self) -> bool {
        self == &Self::default()
    }
}
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub physical: Id,
    pub components: Vec<Id>,
    pub revision: String,
    pub mapping: String,
}

pub struct Section {
    pub component: Id,
    pub symbol: Arc<Symbol>,
    pub sheet: String,
    pub nc: BTreeSet<String>,
    revision: String,
}
impl Section {
    pub fn datasheet_sha256(&self) -> Option<String> {
        let pdf = &self.symbol.import.as_ref()?.datasheet_pdf;
        (!pdf.is_empty()).then(|| format!("{:x}", Sha256::digest(pdf)))
    }

    pub fn label(&self) -> String {
        self.symbol.unit.map_or_else(String::new, |u| u.label())
    }
    pub fn unavailable(&self, p: &Pin) -> bool {
        p.electrical_type == ElectricalType::NoConnect || self.nc.contains(&p.number)
    }
}
#[derive(Default)]
pub struct Package {
    pub physical: Id,
    pub count: u16,
    pub sections: BTreeMap<u16, Section>,
}

fn digest(data: &impl Serialize) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(data).expect("serializable model fields"))
    )
}

impl Package {
    /// Include the full package. A common terminal may be supplied by a
    /// different section. A later addition or deletion also changes the stamp.
    pub fn datasheet_stamp(&self) -> String {
        let sheets = self
            .sections
            .iter()
            .filter_map(|(n, s)| Some((*n, s.datasheet_sha256()?)))
            .collect::<Vec<_>>();
        if sheets.is_empty() {
            "none".into()
        } else {
            digest(&sheets)
        }
    }

    fn check_evidence(&self, b: &Binding) -> Result<()> {
        if let Model::Spice(m) = &b.model
            && m.asset
                .contents
                .starts_with("* Copperfold forward estimate · package PDFs ")
        {
            let expected = format!(
                "* Copperfold forward estimate · package PDFs {} · ",
                self.datasheet_stamp()
            );
            ensure!(
                m.asset.contents.starts_with(&expected),
                "{} · embedded datasheet changed · refit from current evidence",
                b.reference
            );
        }
        Ok(())
    }

    pub fn units_for(&self, pin: &str) -> impl Iterator<Item = u16> + '_ {
        let key = pin.to_owned();
        self.sections
            .iter()
            .filter(move |(_, s)| s.symbol.pins.iter().any(|p| p.number == key))
            .map(|(&n, _)| n)
    }
    /// A suggestion for old setups only. If a package also uses a separate
    /// power unit, consider signal pins before supply terminals.
    pub fn suggested_unit(&self, b: &Binding) -> Option<u16> {
        if b.instance.package {
            return None;
        }
        if let Some(n) = b.instance.unit {
            return Some(n);
        }
        if self.count <= 1 {
            return Some(1);
        }
        let mut signals = BTreeSet::new();
        for key in b.pins() {
            let units = self.units_for(key).collect::<Vec<_>>();
            if let [n] = units.as_slice()
                && self.sections[n].symbol.pins.iter().any(|p| {
                    p.number == key
                        && !p.shared
                        && !matches!(
                            p.electrical_type,
                            ElectricalType::PowerInput | ElectricalType::PowerOutput
                        )
                })
            {
                signals.insert(*n);
            }
        }
        (signals.len() == 1).then(|| *signals.first().unwrap())
    }

    /// Only reuse a unique function or a complete compatible geometry.
    /// Common physical pins on another unit keep their physical number.
    pub fn reuse(&self, from: u16, to: u16, pins: &[String]) -> Result<Vec<String>> {
        let a = self.sections.get(&from).context("Missing source part")?;
        let b = self.sections.get(&to).context("Missing target part")?;
        let compatible = |p: &Pin, q: &Pin| {
            p.electrical_type == q.electrical_type
                && p.shared == q.shared
                && (!p.shared || p.number == q.number)
        };
        let lookup = |p: &Pin, geometry: bool| {
            let mut candidates = b.symbol.pins.iter().filter(|q| {
                compatible(p, q)
                    && if geometry {
                        p.position == q.position && p.lead == q.lead
                    } else {
                        !p.name.trim().is_empty() && p.name != "~" && p.name == q.name
                    }
            });
            let first = candidates.next()?;
            candidates.next().is_none().then_some(first)
        };
        let mut matched = BTreeMap::new();
        for geometry in [false, true] {
            matched.clear();
            for p in &a.symbol.pins {
                if let Some(q) = lookup(p, geometry) {
                    matched.insert(p.number.clone(), q.number.clone());
                }
            }
            if matched.len() == a.symbol.pins.len()
                && matched.values().collect::<BTreeSet<_>>().len() == b.symbol.pins.len()
                && matched.len() == b.symbol.pins.len()
            {
                break;
            }
            matched.clear();
        }
        ensure!(
            !matched.is_empty(),
            "Different or ambiguous sections · map manually"
        );
        Ok(pins
            .iter()
            .map(|p| matched.get(p).unwrap_or(p).clone())
            .collect())
    }
    pub fn external_signals(&self, n: u16, b: &Binding) -> BTreeSet<String> {
        b.pins()
            .into_iter()
            .filter(|pin| {
                !pin.is_empty()
                    && !self.units_for(pin).any(|unit| unit == n)
                    && self.units_for(pin).any(|unit| {
                        self.sections[&unit].symbol.pins.iter().any(|p| {
                            p.number == *pin
                                && !p.shared
                                && !matches!(
                                    p.electrical_type,
                                    ElectricalType::PowerInput | ElectricalType::PowerOutput
                                )
                        })
                    })
            })
            .map(String::from)
            .collect()
    }
    fn link(&self, b: &Binding) -> Link {
        let used = self
            .sections
            .iter()
            .filter(|(n, s)| {
                b.instance.package
                    || b.instance.unit == Some(**n)
                    || s.symbol
                        .pins
                        .iter()
                        .any(|p| b.pins().contains(&p.number.as_str()))
            })
            .map(|(_, s)| s)
            .collect::<Vec<_>>();
        Link {
            physical: self.physical,
            components: used.iter().map(|s| s.component).collect(),
            revision: digest(&used.iter().map(|s| &s.revision).collect::<Vec<_>>()),
            mapping: digest(&(
                &b.reference,
                &b.model,
                b.pins(),
                b.instance.unit,
                b.instance.package,
                &b.instance.common,
                &b.instance.parameters,
            )),
        }
    }
    fn pin_identity(&self, pin: &str) -> String {
        digest(&(
            self.physical,
            pin,
            self.units_for(pin)
                .map(|n| &self.sections[&n].revision)
                .collect::<Vec<_>>(),
        ))
    }
}

impl Targets {
    pub fn occurrence(&self, id: Id) -> Option<(&str, u16)> {
        let name = self.references.get(&id)?;
        self.packages
            .get(name)?
            .sections
            .iter()
            .find(|(_, s)| s.component == id)
            .map(|(&n, _)| (name.as_str(), n))
    }
    pub(super) fn collect_packages(&mut self, s: &ProjectState, refs: &BTreeMap<Id, &Component>) {
        let mut symbols = BTreeMap::new();
        let mut counts = BTreeMap::new();
        for sym in &s.symbols.symbols {
            symbols.insert(sym.id, sym);
            if let Some(u) = sym.unit {
                let count = counts.entry(u.family).or_insert(1);
                *count = (*count).max(u.number);
            }
        }
        let mut bindings = BTreeMap::<_, BTreeSet<_>>::new();
        for m in &s.schematic.bindings {
            bindings
                .entry(m.component_id)
                .or_default()
                .insert((m.symbol_pin_id, m.footprint_pad_id));
        }
        let mut shared = BTreeMap::new();
        let sheets = s
            .schematic
            .sheets
            .iter()
            .map(|p| (p.id, &p.name))
            .collect::<BTreeMap<_, _>>();
        for c in refs.values() {
            if !self.references.contains_key(&c.id) {
                continue;
            }
            let Some(&sym) = symbols.get(&c.symbol_id) else {
                continue;
            };
            let pkg = self.packages.entry(c.designator.clone()).or_default();
            pkg.physical = c.physical_id();
            let n = sym.unit.map_or(1, |u| u.number);
            pkg.count = sym.unit.map_or(1, |u| counts[&u.family]);
            let o = &c.part_options;
            let origin = sym
                .import
                .as_ref()
                .map(|i| (&i.provider, &i.device_key, &i.revision, &i.parameters));
            // Equivalent drawings share the canonical electrical section identity.
            // Keep legacy digests unchanged for Normal and unrelated units.
            let mut normal = sym;
            let mut canonical = None;
            if let Some(u) = sym.unit.filter(|u| u.style != 1)
                && let Some(candidate) = symbols
                    .values()
                    .find(|s| s.unit.is_some_and(|v| v.same_slot(u) && v.style == 1))
                && let Ok(mapping) = crate::multipart_modes::mode_pin_map(sym, candidate)
            {
                normal = candidate;
                canonical = bindings.get(&c.id).map(|pairs| {
                    pairs
                        .iter()
                        .map(|(p, pad)| (mapping.get(p).copied().unwrap_or(*p), *pad))
                        .collect::<BTreeSet<_>>()
                });
            }
            let revision = digest(&(
                (
                    c.id,
                    c.sheet_id,
                    normal.id,
                    c.footprint_id,
                    &c.value,
                    normal.unit,
                    &normal.name,
                ),
                (
                    o.catalog_part,
                    &o.library_revision,
                    &o.generic,
                    &o.matching_id,
                    &o.no_connect,
                ),
                origin,
                &normal.pins,
                canonical.as_ref().or_else(|| bindings.get(&c.id)),
            ));
            // Display aliases never participate in model matching or invalidate a link.
            let active = sym
                .pins
                .iter()
                .filter_map(|p| {
                    sym.active_function(p, o)
                        .map(|f| (&p.number, &f.name, f.electrical_type))
                })
                .collect::<Vec<_>>();
            let (symbol, revision) = if active.is_empty() {
                (
                    shared
                        .entry(sym.id)
                        .or_insert_with(|| Arc::new(sym.clone()))
                        .clone(),
                    revision,
                )
            } else {
                let mut electrical = sym.clone();
                for pin in &mut electrical.pins {
                    if let Some(f) = sym.active_function(pin, o) {
                        pin.name.clone_from(&f.name);
                        pin.electrical_type = f.electrical_type;
                    }
                }
                (Arc::new(electrical), digest(&(revision, active)))
            };
            pkg.sections.insert(
                n,
                Section {
                    component: c.id,
                    symbol,
                    sheet: sheets
                        .get(&c.sheet_id)
                        .map_or_else(String::new, |s| s.to_string()),
                    nc: o.no_connect.iter().cloned().collect(),
                    revision,
                },
            );
        }
    }
    pub fn track(&self, b: &mut Binding) {
        b.instance.link = self.packages.get(&b.reference).map(|pkg| pkg.link(b));
    }
    pub fn check_link(&self, b: &Binding) -> Result<()> {
        if let Some(old) = &b.instance.link {
            let name = match b.instance.unit {
                Some(unit) => format!("{} part {unit}", b.reference),
                None if b.instance.package => format!("{} package", b.reference),
                None => format!("{} channel ({})", b.reference, b.pins().join(", ")),
            };
            let pkg = self
                .packages
                .get(&b.reference)
                .with_context(|| format!("{name} missing or ambiguous · check designator"))?;
            pkg.check_evidence(b)?;
            let now = pkg.link(b);
            ensure!(
                old.physical == now.physical && old.components == now.components,
                "{name} component replaced or part membership changed · Edit Model and review pins again"
            );
            ensure!(
                old.revision == now.revision,
                "{name} symbol, part revision or pin assignment changed · Edit Model and review again"
            );
            ensure!(
                old.mapping == now.mapping,
                "{name} model, parameters or mapping changed · review again"
            );
        }
        Ok(())
    }
    pub fn check_section(&self, b: &Binding) -> Result<()> {
        let name = &b.reference;
        let Some(pkg) = self.packages.get(name) else {
            return Ok(());
        };
        pkg.check_evidence(b)?;
        let opts = &b.instance;
        ensure!(
            !opts.package || (opts.unit.is_none() && !opts.excluded),
            "Package model covers every part · partial exclusion is unavailable"
        );
        ensure!(
            !opts.excluded || opts.unit.is_some(),
            "Choose a part before exclusion"
        );
        if pkg.count > 1 && !opts.legacy() {
            ensure!(
                opts.package || opts.unit.is_some(),
                "Choose a part or one package model"
            );
        }
        if let Some(n) = opts.unit {
            for pin in pkg.external_signals(n, b) {
                ensure!(
                    opts.common.contains(&pin),
                    "{name} pin {pin} belongs to another part · confirm a common pin or use one package model"
                );
            }
            let s = pkg
                .sections
                .get(&n)
                .with_context(|| format!("{name} part {n} is unplaced"))?;
            ensure!(
                s.symbol
                    .pins
                    .iter()
                    .any(|p| b.pins().contains(&p.number.as_str())
                        && !s.unavailable(p)
                        && (!p.shared || pkg.count == 1)),
                "{name} part {n} needs a connected pin of its own"
            );
        }
        for pin in b.pins() {
            ensure!(
                pkg.units_for(pin).all(|n| !pkg.sections[&n]
                    .symbol
                    .pins
                    .iter()
                    .any(|p| p.number == pin && pkg.sections[&n].unavailable(p))),
                "{name} pin {pin} marked NC · repair the map"
            );
        }
        Ok(())
    }
    /// An anchored probe must be placed again on the drawing. For an
    /// unanchored measurement first resolve the new physical target and
    /// validate every active channel contributing to this sensor.
    pub fn probe_target(&self, parts: &Catalog, setup: &Setup, pin: &PinProbe) -> Result<String> {
        let label = pin.label();
        ensure!(
            !setup.current_anchors.contains_key(&label),
            "Remove and re-place this anchored probe on the schematic"
        );
        ensure!(
            setup.currents.iter().filter(|p| p.label() == label).count() == 1,
            "Missing or ambiguous probe · remove and re-place"
        );
        let pkg = self
            .packages
            .get(&pin.reference)
            .context("Missing or ambiguous component · check the designator")?;
        let part = parts.get(&pin.reference).context("Missing component")?;
        let net = part
            .pins
            .get(&pin.pin)
            .filter(|n| !n.is_empty())
            .context("Disconnected or ambiguous pin · check wiring")?;
        let mut terminals = Vec::new();
        for n in pkg.units_for(&pin.pin) {
            let section = &pkg.sections[&n];
            for p in section.symbol.pins.iter().filter(|p| p.number == pin.pin) {
                ensure!(
                    !section.unavailable(p),
                    "Pin marked NC · check the schematic"
                );
                let function = if matches!(p.name.trim(), "" | "~") {
                    format!("{:?}", p.electrical_type)
                } else {
                    p.name.clone()
                };
                terminals.push(format!(
                    "{}{} · Part {n} · {} · {} · pin {} ({function}) · net {net}",
                    pin.reference,
                    section.label(),
                    section.sheet,
                    section.symbol.name,
                    pin.pin
                ));
            }
        }
        ensure!(
            !terminals.is_empty(),
            "Missing physical pin · check the schematic"
        );
        let channels = setup
            .parts
            .iter()
            .filter(|b| b.reference == pin.reference)
            .collect::<Vec<_>>();
        check_scopes(channels.iter().copied())?;
        let mut mapped = false;
        for b in channels {
            if !b.instance.excluded && b.pins().contains(&pin.pin.as_str()) {
                self.check_assignment(part, b)?;
                mapped = true;
            }
        }
        ensure!(
            mapped,
            "Pin outside active models · check parts and exclusions"
        );
        Ok(terminals.join("\n"))
    }

    pub fn track_probe(&self, setup: &mut Setup, pin: &PinProbe) {
        if let Some(pkg) = self.packages.get(&pin.reference) {
            setup
                .probe_links
                .insert(pin.label(), pkg.pin_identity(&pin.pin));
        }
    }
    pub fn stale_probe(&self, setup: &Setup, pin: &PinProbe) -> bool {
        setup.probe_links.get(&pin.label()).is_some_and(|old| {
            self.packages
                .get(&pin.reference)
                .is_none_or(|pkg| pkg.pin_identity(&pin.pin) != *old)
        })
    }
}

/// Check duplicates before exclusions so re-enabling a channel is safe.
pub fn check_channels(parts: &[Binding]) -> Result<()> {
    check_scopes(parts.iter())
}
fn check_scopes<'a>(parts: impl Iterator<Item = &'a Binding>) -> Result<()> {
    let mut scopes = BTreeMap::new();
    let mut units = BTreeSet::new();
    let mut mapped = BTreeSet::new();
    for b in parts {
        let name = &b.reference;
        let instance = &b.instance;
        ensure!(
            !instance.package || (instance.unit.is_none() && !instance.excluded),
            "{name} package model cannot exclude individual parts"
        );
        ensure!(
            !instance.excluded || instance.unit.is_some(),
            "Select a part to exclude on {name}"
        );
        let scoped = instance.unit.is_some();
        if let Some((package, prior_scoped)) = scopes.insert(name, (instance.package, scoped)) {
            ensure!(
                !package && !instance.package,
                "{name} package model cannot coexist with section mappings · remove other channels first"
            );
            // A legacy channel can already cover the whole package, even
            // when its terminal set differs from every section's pin set.
            ensure!(
                prior_scoped == scoped,
                "{name} mixes unscoped and per-part models · review each channel in Edit Model or remove the package model"
            );
        }
        if let Some(unit) = instance.unit {
            ensure!(
                units.insert((name, unit)),
                "Duplicate channel on {name} part {unit}"
            );
        }
        if !matches!(b.model, Model::Spice(_)) {
            ensure!(
                instance.parameters.is_empty(),
                "Unexpected parameters on {name}"
            );
        }
        ensure!(
            mapped.insert((name, b.pins().into_iter().collect::<BTreeSet<_>>())),
            "Duplicate channel pin set on {name}"
        );
    }
    Ok(())
}
