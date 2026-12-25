//! Compile the physical graph first, then project its geometry and compile
//! again. An existing bench names terminals on the first graph. Names alone
//! never establish connectivity or authorize a transfer between graphs.
use super::*;
use crate::{channels, connectivity::CompiledNet};

#[derive(
    schemars::JsonSchema, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize,
)]
#[serde(default, deny_unknown_fields)]
pub struct Scope {
    pub document: Option<Id>,
    pub occurrence: Option<Id>,
    pub variant: Option<Id>,
}
impl Scope {
    pub(super) fn base(&self) -> bool {
        *self == Self::default()
    }
    fn sheet(&self, s: &ProjectState) -> Result<Option<Id>> {
        let Some(sheet) = self.document else {
            ensure!(
                self.occurrence.is_none(),
                "Choose a document for this occurrence"
            );
            return Ok(None);
        };
        ensure!(
            s.schematic.sheets.iter().any(|p| p.id == sheet),
            "Missing document · select its schematic and choose Document again"
        );
        let views = channels::views(&s.schematic, sheet);
        ensure!(
            if views.is_empty() {
                self.occurrence.is_none()
            } else {
                views.iter().any(|(id, _)| Some(*id) == self.occurrence)
            },
            "Missing or ambiguous occurrence · choose a compiled sheet tab"
        );
        Ok(Some(
            channels::drawing_scope(&s.schematic, self.occurrence)
                .map_or(sheet, |id| channels::scoped(id, sheet)),
        ))
    }
}

/// Ideal inductors act as voltage constraints at the DC operating point.
/// Check generated numeric statements only, including expanded subcircuits
/// and any inserted current sensors. User text is never accepted here.
pub(super) fn check_ideal_branches(text: &str) -> Result<()> {
    let mut nodes = BTreeMap::new();
    let mut index = |name| {
        let i = nodes.len();
        *nodes.entry(name).or_insert(i)
    };
    let mut edges = vec![];
    for line in text.lines().filter(|l| l.starts_with(['L', 'V', 'E', 'H'])) {
        let mut fields = line.split_ascii_whitespace();
        if let (Some(name), Some(a), Some(b)) = (fields.next(), fields.next(), fields.next()) {
            edges.push((name, index(a), index(b)));
        }
    }
    let mut groups = crate::connectivity::DisjointSet::new(nodes.len());
    for (name, a, b) in edges {
        ensure!(
            groups.root(a) != groups.root(b),
            "{name} · shorted inductor or ideal voltage source loop · check model pin mapping and drive terminals"
        );
        groups.join(a, b);
    }
    Ok(())
}

pub type Terminals = BTreeSet<(Id, Id)>;
pub(super) fn terminals(n: &CompiledNet) -> Terminals {
    n.pins
        .iter()
        .map(|p| (p.component_id, p.symbol_pin_id))
        .collect()
}
#[derive(Default)]
pub struct Circuit {
    pub scope: Scope,
    pub title: String,
    pub skipped: BTreeSet<String>,
    pub notes: Vec<String>,
    pub electrical: Vec<String>,
    duplicate: BTreeSet<String>,
    pub errors: Vec<String>,
    pub nodes: BTreeMap<String, Terminals>,
    pub ambiguous: BTreeSet<String>,
    originals: BTreeMap<(Id, Id), String>,
    split: BTreeSet<String>,
    original_wires: BTreeMap<Id, String>,
    original_pins: BTreeMap<Id, Vec<(Point, String, String)>>,
    changed: BTreeSet<String>,
    alternates: BTreeSet<String>,
}
impl Circuit {
    fn inspect(&mut self, state: &ProjectState) {
        for f in crate::checks::erc(state) {
            // The simulation bench intentionally has no PCB and Documents
            // expose open interfaces instead of requiring parent connections.
            if matches!(
                f.rule_id.as_str(),
                "ERC_VIRTUAL_COMPONENT" | "ERC_MISSING_FOOTPRINT" | "ERC_UNMAPPED_PIN"
            ) || self.scope.document.is_some()
                && matches!(
                    f.rule_id.as_str(),
                    "ERC_SHEET_REFERENCE" | "ERC_SHEET_INTERFACE"
                )
            {
                continue;
            }
            let where_at = f
                .targets
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.electrical
                .push(format!("{} · {} · {where_at}", f.rule_id, f.explanation));
        }
    }
    fn original(&self, n: &CompiledNet) -> BTreeSet<&str> {
        n.pins
            .iter()
            .filter_map(|p| {
                self.originals
                    .get(&(p.component_id, p.symbol_pin_id))
                    .map(String::as_str)
            })
            .collect()
    }
    pub(super) fn index(&mut self, nets: &[CompiledNet]) {
        let mut seen = BTreeSet::new();
        for n in nets {
            let names: Vec<_> = self.original(n).into_iter().map(str::to_owned).collect();
            if names.len() > 1 {
                self.errors.push(format!("Unexpected merge of {names:?} · restore the missing conductors or resolve conflicting names"));
            }
            for name in names {
                if !seen.insert(name.clone()) {
                    self.split.insert(name);
                }
            }
        }
    }
    pub(super) fn canonical(&self, n: &CompiledNet) -> Option<String> {
        if n.names.len() > 1 {
            return None;
        }
        let name = self.original(n).into_iter().next()?;
        (!self.split.contains(name)).then(|| name.to_owned())
    }
    pub(super) fn fragment(&self, n: &CompiledNet) -> bool {
        !n.pins.is_empty() && !self.original(n).is_empty()
    }
}

pub fn scoped_targets(s: &ProjectState, scope: &Scope) -> (Catalog, Targets) {
    let mut c = Circuit {
        scope: *scope,
        ..Default::default()
    };
    let variant = scope.variant.and_then(|id| s.manifest.variants.get(&id));
    if variant.is_none() && scope.variant.is_some() {
        c.errors
            .push("Missing assembly variant · choose a current variant".into());
    }
    let doc = match scope.sheet(s) {
        Ok(id) => id,
        Err(error) => {
            c.title = "Document unavailable".into();
            c.errors.push(error.to_string());
            return (
                Catalog::new(),
                Targets {
                    circuit: c,
                    ..Default::default()
                },
            );
        }
    };
    let physical = channels::expanded(s);
    let title = doc
        .and_then(|id| physical.schematic.sheets.iter().find(|p| p.id == id))
        .map_or_else(|| "Project".into(), |p| format!("Document · {}", p.name));
    c.title = format!(
        "{title} · {}",
        variant.map_or("Base design", |v| v.name.as_str())
    );
    for p in &physical.schematic.sheets {
        for m in &p.masks {
            c.notes.push(format!(
                "{} · Compile Mask {} at {}, {}",
                p.name,
                if m.collapsed { "disabled" } else { "active" },
                m.start.x,
                m.start.y
            ));
        }
    }
    if doc.is_none()
        && variant.is_none()
        && c.notes.is_empty()
        && physical
            .schematic
            .components
            .iter()
            .all(|p| p.part_options.simulated())
    {
        c.inspect(&physical);
        return compiled_targets(&physical, c);
    }
    let (_, original) = compiled_targets(&physical, Default::default());
    c.duplicate = original.ambiguous;
    c.original_wires = original.wires;
    c.original_pins = original.pins;
    c.ambiguous = original.circuit.ambiguous;
    for (name, pins) in original.circuit.nodes {
        for key in pins {
            c.originals.insert(key, name.clone());
        }
    }
    let mut view = physical.into_owned();
    crate::compile_mask::project(&mut view, doc);
    if doc.is_none() && crate::compile_mask::changes_mode(s, &view) {
        c.errors
            .push("Mask changes automatic scope · preserve hierarchy or disable mask".into());
    }
    if doc.is_some() {
        if view.schematic.sheets.is_empty() {
            c.errors.push(
                "Document suppressed by a parent Compile Mask · collapse it or change scope".into(),
            );
        }
        for p in &view.schematic.sheets {
            for t in p
                .ports
                .iter()
                .chain(p.symbols.iter().flat_map(|sym| &sym.entries))
            {
                c.notes
                    .push(format!("Open boundary · {} / {}", p.name, t.name));
            }
        }
    }
    view.schematic.components.retain_mut(|part| {
        let id = part.physical_id();
        let (fitted, value) = crate::variants::effective(variant, id, &part.value);
        if !fitted || !part.part_options.simulated() {
            return false;
        }
        if variant
            .and_then(|v| v.parts.get(&id))
            .is_some_and(|v| v.alternate.is_some())
        {
            c.alternates.insert(part.designator.clone());
        }
        if value != part.value {
            c.changed.insert(part.designator.clone());
            part.value = value.to_owned();
        }
        true
    });
    let present: BTreeSet<_> = view.schematic.components.iter().map(|p| p.id).collect();
    view.schematic
        .bindings
        .retain(|b| present.contains(&b.component_id));
    for (name, pkg) in original.packages {
        if pkg
            .sections
            .values()
            .all(|p| !present.contains(&p.component))
        {
            c.skipped.insert(name);
        }
    }
    c.inspect(&view);
    compiled_targets(&view, c)
}

impl Setup {
    pub fn active_nets(&self) -> BTreeSet<String> {
        let mut nets = BTreeSet::from([self.ground.clone()]);
        for s in self.sources.iter().filter(|s| s.enabled) {
            for (n, anchor) in [&s.positive, &s.negative].into_iter().zip(&s.drive.anchors) {
                if anchor.is_none() {
                    nets.insert(n.clone());
                }
            }
            if let Some(Control::Voltage(pair)) = &s.drive.control {
                nets.extend(pair.clone())
            }
        }
        for bus in &self.buses {
            nets.extend(bus.nets.clone());
            nets.insert(bus.reference.clone());
        }
        for n in &self.probes {
            if !self.disabled_probes.contains(&format!("{n} [V]"))
                && !self.voltage_anchors.contains_key(n)
            {
                nets.insert(n.clone());
            }
        }
        for pair in &self.differential {
            let label = difference_label(pair);
            if !self.disabled_probes.contains(&label)
                && !self.difference_anchors.contains_key(&label)
            {
                nets.extend(pair.clone());
            }
        }
        nets
    }
}
impl Targets {
    /// An explicit confirmation attaches the reference, sources and
    /// non-graphical sensors using this name to the current physical island.
    pub fn rebind(&self, s: &mut Setup, name: &str) {
        if let Some(pins) = self.circuit.nodes.get(name) {
            s.endpoints.insert(name.into(), pins.clone());
        }
    }
    /// A graphical probe can identify one side of a split even when a
    /// name-only binding cannot. Keep the stored experiment untouched.
    pub fn anchored_net<'a>(&'a self, name: &'a str, id: Id, at: Point) -> Option<&'a str> {
        if self.voltage_at(name, id, at) {
            return Some(name);
        }
        let c = &self.circuit;
        if !c.split.contains(name) {
            return None;
        }
        if c.original_wires.get(&id).is_some_and(|n| n == name) {
            let new = self.wires.get(&id)?;
            return self.voltage_at(new, id, at).then_some(new);
        }
        let pins = c.original_pins.get(&id)?;
        let mut targets = self.pins.get(&id)?.iter().filter(|(p, k, _)| {
            *p == at && pins.iter().any(|(q, j, n)| *q == at && j == k && name == n)
        });
        let (_, _, n) = targets.next()?;
        targets.all(|(_, _, m)| m == n).then_some(n)
    }
    pub fn endpoint_issue(&self, s: &Setup, name: &str) -> bool {
        let c = &self.circuit;
        let Some(now) = c.nodes.get(name) else {
            return true;
        };
        if let Some(saved) = s.endpoints.get(name) {
            if saved.is_disjoint(now) {
                return true;
            }
            let current: BTreeSet<_> = self
                .packages
                .values()
                .flat_map(|pkg| pkg.sections.values().map(|p| p.component))
                .collect();
            saved
                .iter()
                .any(|p| current.contains(&p.0) && !now.contains(p))
        } else {
            c.split.contains(name) || c.ambiguous.contains(name)
        }
    }
    pub fn active_setup(&self, s: &Setup) -> Result<Setup> {
        let c = &self.circuit;
        ensure!(s.scope == c.scope, "Circuit changed · Update verification");
        ensure!(c.errors.is_empty(), "{}", c.errors.join(" · "));
        ensure!(
            self.ambiguous.is_empty(),
            "Ambiguous designator {:?} · duplicate reference · annotate unique physical components",
            self.ambiguous
        );
        let mut a = s.clone();
        a.parts.retain(|b| !c.skipped.contains(&b.reference));
        ensure!(
            a.parts.iter().any(|b| !b.instance.excluded),
            "Empty circuit · add models or check masks, variant and scope"
        );
        for b in &a.parts {
            ensure!(
                b.instance.link.is_some()
                    || !c.duplicate.contains(&b.reference.trim().to_lowercase()),
                "Ambiguous designator {} · Edit Model and review the physical component",
                b.reference
            );
            ensure!(
                !c.alternates.contains(&b.reference),
                "{} · unsupported alternate model · review or restore base variant",
                b.reference
            );
            ensure!(
                !c.changed.contains(&b.reference)
                    || b.instance.link.is_some()
                    || matches!(
                        b.model,
                        Model::Resistor | Model::Capacitor | Model::Inductor
                    ),
                "{} · variant value changed · Edit Model and review",
                b.reference
            );
        }
        for n in s.active_nets() {
            ensure!(
                !self.endpoint_issue(s, &n),
                "Missing, split or changed endpoint {n:?} · review and rebind in Sources & probes, place a GND power port or restore scope"
            );
        }
        for src in a.sources.iter_mut().filter(|s| s.enabled) {
            for (n, anchor) in [&mut src.positive, &mut src.negative]
                .into_iter()
                .zip(&src.drive.anchors)
            {
                if let Some(anchor) = anchor {
                    let (_, net) = self.resolve_drive(anchor).with_context(|| {
                        format!("Missing source anchor on {n} · reattach or restore scope")
                    })?;
                    *n = net.into();
                }
            }
        }
        for pair in &mut a.differential {
            let label = difference_label(pair);
            if !s.disabled_probes.contains(&label)
                && let Some(anchors) = s.difference_anchors.get(&label)
            {
                for (name, &(id, at)) in pair.iter_mut().zip(anchors) {
                    *name = self
                        .anchored_net(name, id, at)
                        .with_context(|| format!("Missing {label} anchor · re-place the probe"))?
                        .to_owned();
                }
                ensure!(
                    difference_label(pair) == label
                        || !s.disabled_probes.contains(&difference_label(pair)),
                    "Ambiguous followed differential probe"
                );
            }
        }
        for name in &mut a.probes {
            if !s.disabled_probes.contains(&format!("{name} [V]"))
                && let Some(&(id, at)) = s.voltage_anchors.get(name)
                && let Some(next) = self.anchored_net(name, id, at)
                && next != name
            {
                let next = next.to_owned();
                ensure!(
                    !s.probes.contains(&next)
                        && !s.disabled_probes.contains(&format!("{next} [V]")),
                    "Duplicate sensor after split · review voltage probes"
                );
                a.voltage_anchors.remove(name);
                a.voltage_anchors.insert(next.clone(), (id, at));
                *name = next;
            }
        }
        Ok(a)
    }
    pub fn summary(&self, parts: &Catalog, s: &Setup) -> Vec<String> {
        let mut lines = vec![self.circuit.title.clone()];
        lines.extend(self.circuit.notes.clone());
        for name in &s.probes {
            if !s.disabled_probes.contains(&format!("{name} [V]"))
                && let Some(&(id, at)) = s.voltage_anchors.get(name)
                && let Some(next) = self.anchored_net(name, id, at)
                && next != name
            {
                lines.push(format!("Voltage probe {name} follows anchor to {next}"));
            }
        }
        lines.extend(self.circuit.electrical.clone());
        let mut nodes = BTreeSet::new();
        for (name, p) in parts {
            let mut active = false;
            for b in s
                .parts
                .iter()
                .filter(|b| !b.instance.excluded && &b.reference == name)
            {
                active = true;
                nodes.extend(b.pins().into_iter().filter_map(|k| p.pins.get(k)));
            }
            let location = self
                .packages
                .get(name)
                .into_iter()
                .flat_map(|p| p.sections.values())
                .map(|v| v.sheet.clone())
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!(
                "{} · {location} / {name}",
                if active {
                    "Included"
                } else if s.parts.iter().any(|b| &b.reference == name) {
                    "Skipped · excluded"
                } else {
                    "Skipped · no model"
                }
            ));
        }
        for name in &self.circuit.skipped {
            lines.push(format!("Skipped · outside circuit · {name}"));
        }
        for (i, source) in s.sources.iter().enumerate() {
            if !source.enabled {
                lines.push(format!(
                    "Disabled source {}{}",
                    if source.current { "I" } else { "V" },
                    i + 1
                ));
            }
        }
        if !s.sources.iter().any(|src| src.enabled) && s.buses.is_empty() {
            lines.push("No stimulus · zero bias (AC needs excitation)".into());
        }
        for (i, n) in nodes.into_iter().enumerate() {
            lines.push(format!(
                "{n} → {}",
                if n == &s.ground {
                    "0".into()
                } else {
                    format!("n{i}")
                }
            ));
        }
        lines
    }
}
