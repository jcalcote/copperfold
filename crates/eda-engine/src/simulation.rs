//! Small simulation test benches. Build numeric SPICE statements exclusively
//! from the compiled schematic and typed options. Never interpolate project text.
pub mod analysis;
pub mod data;
pub mod expressions;
pub mod measurements;
pub mod studies;
pub mod variation;
use studies::{Advanced, DcRow, Spacing};
pub mod digital;
pub mod drives;
use drives::*;
pub mod discovery;
pub mod extraction;
pub mod generic;
mod instances;
mod probes;
pub use probes::*;
mod scope;
pub use scope::*;
pub mod spice;
pub mod virtual_parts;
use anyhow::{Context, Result, bail, ensure};
use eda_model::{Id, Point, ProjectState};
pub use instances::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    pub value: String,
    pub pins: BTreeMap<String, String>,
}
pub type Catalog = BTreeMap<String, Part>;
pub fn catalog(s: &ProjectState) -> Catalog {
    schematic_targets(s).0
}

#[derive(Default)]
pub struct Targets {
    pub circuit: Circuit,
    pub packages: BTreeMap<String, Package>,
    references: BTreeMap<Id, String>,
    passives: BTreeMap<String, Model>,
    ambiguous: BTreeSet<String>,
    vertices: BTreeMap<Id, Vec<Point>>,
    pub devices: BTreeMap<String, discovery::Device>,
    pub models: BTreeMap<String, std::sync::Arc<[spice::SpiceAsset]>>,
    pub wires: BTreeMap<Id, String>,
    pub pins: BTreeMap<Id, Vec<(Point, String, String)>>,
}

impl Targets {
    pub fn voltage_at(&self, net: &str, id: Id, at: Point) -> bool {
        self.pins
            .get(&id)
            .is_some_and(|pins| pins.iter().any(|(p, _, n)| *p == at && n == net))
            || (self.wires.get(&id).is_some_and(|n| n == net)
                && self.vertices.get(&id).is_some_and(|v| {
                    v.windows(2)
                        .any(|e| crate::connectivity::on_segment(at, e[0], e[1]))
                }))
    }

    pub fn current_at(&self, setup: &Setup, pin: &PinProbe, id: Id) -> bool {
        !self.stale_probe(setup, pin)
            && setup
                .current_anchors
                .get(&pin.label())
                .is_none_or(|anchor| *anchor == id)
            && self.references.get(&id) == Some(&pin.reference)
            && self
                .pins
                .get(&id)
                .is_some_and(|pins| pins.iter().any(|(_, number, _)| number == &pin.pin))
            && setup.parts.iter().any(|b| {
                !b.instance.excluded
                    && b.reference == pin.reference
                    && b.pins().contains(&pin.pin.as_str())
            })
    }

    /// A source declaration supersedes guesses from a designator. Manual
    /// repair through the model review editor remains available.
    pub fn has_source_model(&self, reference: &str) -> bool {
        self.packages.get(reference).is_some_and(|pkg| {
            pkg.sections.values().any(|s| {
                s.symbol.import.as_ref().is_some_and(|o| {
                    o.references.exclude_from_sim
                        || o.references
                            .links
                            .iter()
                            .any(|link| link.name != "Datasheet")
                })
            })
        })
    }

    /// The schematic family takes precedence over a retained designator.
    /// Leave independently chosen fitted and SPICE models to their own checks.
    pub fn passive_model(&self, reference: &str) -> Option<&Model> {
        self.passives.get(reference)
    }
    pub fn check_model(&self, binding: &Binding) -> Result<()> {
        if matches!(
            binding.model,
            Model::Resistor | Model::Capacitor | Model::Inductor
        ) && let Some(expected) = self.passive_model(&binding.reference)
        {
            ensure!(
                expected == &binding.model,
                "{} · schematic expects {expected:?}, setup uses {:?}. Review the assignment in Models before running.",
                binding.reference,
                binding.model
            );
        }
        Ok(())
    }

    /// Validate a single proposed binding without requiring a complete test bench.
    pub fn check_assignment(&self, part: &Part, binding: &Binding) -> Result<()> {
        self.check_link(binding)?;
        self.check_model(binding)?;
        self.check_section(binding)?;
        let pins = binding.pins();
        ensure!(
            pins.iter()
                .all(|pin| !pin.is_empty() && part.pins.contains_key(*pin)),
            "Partly assigned · map every terminal to a connected pin"
        );
        ensure!(
            pins.iter()
                .any(|pin| part.pins.get(*pin) != part.pins.get(pins[0])),
            "Shorted model pins"
        );
        match &binding.model {
            Model::Spice(m) => {
                m.validate(&binding.instance.parameters)?;
            }
            Model::Diode(f) => {
                f.parameters()?;
                ensure!(f.reviewed, "Review diode fit");
            }
            other => {
                passive_value(&part.value, Some(other))?;
            }
        }
        Ok(())
    }

    /// A replacement designator must never inherit a physical pin measurement.
    pub fn prepare(&self, parts: &Catalog, setup: &Setup) -> Result<Deck> {
        self.verify(parts, setup)?
            .context("No stimulus · enable a source before running ngspice")
    }
    /// Verification can inspect a passive circuit without inventing a drive.
    /// Only the solver dispatch path requires a prepared deck.
    pub fn verify(&self, parts: &Catalog, setup: &Setup) -> Result<Option<Deck>> {
        let deck = self.study(parts, setup, setup.analysis)?;
        Ok((setup.excited()).then_some(deck))
    }
    pub fn study(&self, parts: &Catalog, setup: &Setup, analysis: Analysis) -> Result<Deck> {
        let mut selected = setup.clone();
        selected.analysis = analysis;
        let active = self.active_setup(&selected)?;
        let setup = &active;
        let mut issues = Vec::new();
        for b in &setup.parts {
            if let Err(error) = self.check_link(b) {
                issues.push(error.to_string());
            }
        }
        for pin in &setup.currents {
            if setup.sensing(pin) && self.stale_probe(setup, pin) {
                issues.push(format!(
                    "Stale probe {} · re-place or review the changed physical pin",
                    pin.label()
                ));
            }
        }
        ensure!(issues.is_empty(), "{}", issues.join(" · "));
        for binding in &setup.parts {
            self.check_section(binding)?;
            if binding.instance.excluded {
                let part = parts
                    .get(&binding.reference)
                    .context("Missing excluded part")?;
                self.check_assignment(part, binding)?;
            }
            self.check_model(binding)?;
            ensure!(
                !self.ambiguous.contains(&binding.reference.to_lowercase()),
                "Ambiguous designator {} · give each physical package a unique reference",
                binding.reference
            );
        }
        for pin in &setup.currents {
            if let Some(&id) = setup.current_anchors.get(&pin.label())
                && setup.sensing(pin)
            {
                ensure!(
                    self.current_at(setup, pin, id),
                    "Missing or changed {} · re-place the probe",
                    pin.label()
                );
            }
        }
        for net in &setup.probes {
            if let Some(&(id, at)) = setup.voltage_anchors.get(net)
                && !setup.disabled_probes.contains(&format!("{net} [V]"))
            {
                ensure!(
                    self.voltage_at(net, id, at),
                    "Missing or changed {net} anchor · re-place the probe"
                );
            }
        }
        compile_deck(parts, setup)
    }
}

/// Map physical drawing IDs to the same compiled names used in the deck.
pub fn schematic_targets(s: &ProjectState) -> (Catalog, Targets) {
    scoped_targets(s, &Scope::default())
}

fn compiled_targets(s: &ProjectState, mut circuit: Circuit) -> (Catalog, Targets) {
    let mut targets = Targets::default();
    for (_, _, _, _, message) in crate::bus::analyze(s).errors {
        circuit
            .errors
            .push(format!("Check bus connections · {message}"));
    }
    let passives: BTreeMap<_, _> = s
        .symbols
        .symbols
        .iter()
        .filter_map(|sym| {
            let key = if sym.simulation_only() {
                sym.import.as_ref()?.prefix.as_str()
            } else {
                crate::generic::family_of(sym)?.key
            };
            let model = match key {
                "R" => Model::Resistor,
                "L" => Model::Inductor,
                "C" => Model::Capacitor,
                "r" | "ntc" | "ptc" | "ldr" => Model::Resistor,
                "c" | "electro" | "film" | "tantalum" | "supercap" => Model::Capacitor,
                "l" | "core" => Model::Inductor,
                _ => return None,
            };
            Some((sym.id, model))
        })
        .collect();
    let physical = s;
    // Unwired electrical parts can have models. Exclude pinless hardware,
    // but retain every unit of a package if any placed unit has pins.
    let pinned: BTreeSet<_> = physical
        .symbols
        .symbols
        .iter()
        .filter(|sym| !sym.pins.is_empty())
        .map(|sym| sym.id)
        .collect();
    let electrical: BTreeSet<_> = physical
        .schematic
        .components
        .iter()
        .filter(|c| pinned.contains(&c.symbol_id))
        .map(|c| c.physical_id())
        .collect();
    let refs: BTreeMap<_, _> = physical
        .schematic
        .components
        .iter()
        .filter(|c| electrical.contains(&c.physical_id()))
        .map(|c| (c.id, c))
        .collect();
    let mut parts = Catalog::new();
    let devices = discovery::Devices::new(s);
    let mut assets: BTreeMap<_, _> = s
        .symbols
        .symbols
        .iter()
        .filter_map(|sym| {
            let origin = sym.import.as_ref()?;
            (!origin.spice_models.is_empty()).then(|| {
                (
                    sym.id,
                    std::sync::Arc::<[spice::SpiceAsset]>::from(origin.spice_models.as_slice()),
                )
            })
        })
        .collect();
    // Library assets are owned once, on the family root.
    for sym in &s.symbols.symbols {
        if let Some(unit) = sym.unit
            && let Some(shared) = assets.get(&unit.family).cloned()
        {
            assets.entry(sym.id).or_insert(shared);
        }
    }
    for wire in &physical.schematic.wires {
        targets.vertices.insert(wire.id, wire.vertices.clone());
    }
    // Multipart units share one package. Distinct packages cannot share a
    // simulation binding, even when their pin numbers happen to be disjoint.
    let mut packages = BTreeMap::new();
    for c in refs.values() {
        let key = c.designator.trim().to_lowercase();
        if packages
            .insert(key.clone(), c.physical_id())
            .is_some_and(|id| id != c.physical_id())
        {
            targets.ambiguous.insert(key);
        }
    }
    for c in refs.values() {
        if targets
            .ambiguous
            .contains(&c.designator.trim().to_lowercase())
        {
            continue;
        }
        targets.references.insert(c.id, c.designator.clone());
        targets
            .devices
            .insert(c.designator.clone(), devices.component(c));
        if let Some(model) = passives.get(&c.symbol_id) {
            targets.passives.insert(c.designator.clone(), model.clone());
        }
        // A newly placed part can already expose a model. Only compiled nets
        // below make pins available for simulation.
        parts.entry(c.designator.clone()).or_insert_with(|| Part {
            value: c.value.clone(),
            pins: BTreeMap::new(),
        });
        if let Some(models) = assets.get(&c.symbol_id) {
            targets
                .models
                .insert(c.designator.clone(), (*models).clone());
        }
    }
    // Different islands can have identical local names, or a user label can
    // collide with an automatically generated name. Never merge them in SPICE.
    let mut islands = BTreeMap::new();
    let nets = crate::connectivity::compile_islands(physical, true);
    circuit.index(&nets);
    for net in nets {
        let name = if let Some(name) = circuit.canonical(&net) {
            name
        } else {
            match net.names.as_slice() {
                [name] => name.clone(),
                [] if net.pins.len() > 1 || circuit.fragment(&net) => net
                    .pins
                    .iter()
                    .filter_map(|p| {
                        Some(format!(
                            "Net{}_{}",
                            refs.get(&p.component_id)?.designator,
                            p.number
                        ))
                    })
                    .min()
                    .unwrap_or_default(),
                _ => continue,
            }
        };
        if !name.trim().is_empty() {
            islands
                .entry(name)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(net));
        }
    }
    for (name, island) in islands {
        let Some(net) = island else {
            circuit.ambiguous.insert(name);
            continue;
        };
        circuit.nodes.insert(name.clone(), terminals(&net));
        for id in net.drawing_ids {
            targets.wires.insert(id, name.clone());
        }
        for p in net.pins {
            if !p.hidden {
                targets.pins.entry(p.component_id).or_default().push((
                    p.position,
                    p.number.clone(),
                    name.clone(),
                ));
            }
            if let Some(c) = refs.get(&p.component_id)
                && targets.references.contains_key(&p.component_id)
            {
                parts
                    .get_mut(&c.designator)
                    .unwrap()
                    .pins
                    .insert(p.number, name.clone());
            }
        }
    }
    targets.collect_packages(physical, &refs);
    targets.circuit = circuit;
    (parts, targets)
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    pub source: String,
    pub volts: [f64; 2],
    pub amps: [f64; 2],
    pub reviewed: bool,
}
impl Fit {
    /// Two forward points, ideal exponential region at 27 degrees Celsius.
    pub fn parameters(&self) -> Result<(f64, f64)> {
        let [v, w] = self.volts;
        let [i, j] = self.amps;
        ensure!(
            !self.source.trim().is_empty()
                && [v, w, i, j].iter().all(|x| x.is_finite())
                && v > 0.
                && w > v
                && j > i
                && i > 0.,
            "Enter a source and two increasing positive V/I pairs"
        );
        let slope = (w - v) / (j / i).ln();
        let n = slope / 0.0258649;
        let saturation = i * (-v / slope).exp();
        ensure!(
            (0.5..=10.).contains(&n) && saturation > 0. && saturation < i * 0.001,
            "Points outside supported exponential region"
        );
        Ok((saturation, n))
    }
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    #[serde(default, skip_serializing_if = "Instance::legacy")]
    pub instance: Instance,
    pub reference: String,
    pub positive: String,
    pub negative: String,
    pub model: Model,
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Model {
    Resistor,
    Capacitor,
    Inductor,
    Diode(Fit),
    Spice(Box<spice::Assignment>),
}
impl Binding {
    pub fn pins(&self) -> Vec<&str> {
        match &self.model {
            Model::Spice(m) => m.pins.iter().map(String::as_str).collect(),
            _ => vec![&self.positive, &self.negative],
        }
    }

    pub fn suggest(reference: &str, part: &Part) -> Option<Self> {
        let model = match reference.chars().next()?.to_ascii_uppercase() {
            'R' => Model::Resistor,
            'L' => Model::Inductor,
            'C' => Model::Capacitor,
            'D' => Model::Diode(Fit {
                source: String::new(),
                volts: [0.; 2],
                amps: [0.; 2],
                reviewed: false,
            }),
            _ => return None,
        };
        if part.pins.len() != 2 {
            return None;
        }
        let mut keys = part.pins.keys().cloned();
        let (mut positive, mut negative) = (keys.next()?, keys.next()?);
        if matches!(model, Model::Diode(_)) && (positive == "1" || positive == "K") {
            std::mem::swap(&mut positive, &mut negative);
        }
        Some(Self {
            instance: Default::default(),
            reference: reference.into(),
            positive,
            negative,
            model,
        })
    }
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Source {
    pub drive: Drive,
    pub params: Parameters,
    pub enabled: bool,
    pub current: bool,
    pub positive: String,
    pub negative: String,
    pub dc: f64,
    pub ac: f64,
    pub pulse: bool,
    pub sine: bool,
    pub pattern: String,
    pub high: f64,
    pub period: f64,
}
impl Default for Source {
    fn default() -> Self {
        Self {
            drive: Default::default(),
            params: Default::default(),
            enabled: true,
            current: false,
            positive: String::new(),
            negative: "GND".into(),
            dc: 0.,
            ac: 1.,
            pulse: false,
            sine: false,
            pattern: String::new(),
            high: 3.3,
            period: 0.01,
        }
    }
}
#[derive(
    schemars::JsonSchema,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
)]
pub enum Analysis {
    #[default]
    OperatingPoint,
    DcSweep,
    Transient,
    Ac,
}
#[derive(
    schemars::JsonSchema, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct PinProbe {
    pub reference: String,
    pub pin: String,
}
impl PinProbe {
    pub fn power_label(&self) -> String {
        format!("P({}-{}) [W]", self.reference, self.pin)
    }
    pub fn label(&self) -> String {
        format!("I({}-{}) [A]", self.reference, self.pin)
    }
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DcCheck {
    pub trace: String,
    pub expected: f64,
    pub tolerance: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub check: DcCheck,
    pub simulated: f64,
    pub passed: bool,
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Setup {
    /// None retains the single-analysis behavior of earlier setups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<BTreeSet<Analysis>>,
    pub dc: Vec<DcRow>,
    pub from: f64,
    pub period_mode: bool,
    pub frequency: String,
    pub periods: u16,
    pub points: u16,
    pub use_ic: bool,
    pub initial: BTreeMap<String, String>,
    pub spacing: Spacing,
    pub advanced: Advanced,
    pub outputs: BTreeMap<Analysis, Vec<expressions::Output>>,
    #[serde(skip_serializing_if = "Scope::base")]
    pub scope: Scope,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub endpoints: BTreeMap<String, Terminals>,
    /// Primary trace followed by additional strips. Presentation only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waveforms: Vec<String>,
    pub buses: Vec<digital::Bus>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stimuli: BTreeMap<String, Source>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bus_files: BTreeMap<usize, String>,
    pub sweep: Option<analysis::Sweep>,
    #[serde(skip_serializing_if = "variation::Variation::base")]
    pub variation: variation::Variation,
    pub limits: Vec<analysis::Limit>,
    pub dc_checks: Vec<DcCheck>,
    pub parts: Vec<Binding>,
    pub ground: String,
    pub sources: Vec<Source>,
    pub probes: Vec<String>,
    pub differential: Vec<[String; 2]>,
    pub voltage_anchors: BTreeMap<String, (Id, Point)>,
    pub currents: Vec<PinProbe>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pin_modes: BTreeMap<String, PinMode>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub difference_anchors: BTreeMap<String, [(Id, Point); 2]>,
    pub display: ProbeDisplay,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub probe_links: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub current_anchors: BTreeMap<String, Id>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled_probes: BTreeSet<String>,
    pub analysis: Analysis,
    pub stop: f64,
    pub step: f64,
    pub start_hz: f64,
    pub end_hz: f64,
    pub per_decade: u16,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            enabled: None,
            dc: vec![],
            from: 0.,
            period_mode: false,
            frequency: String::new(),
            periods: 1,
            points: 100,
            use_ic: false,
            initial: Default::default(),
            spacing: Spacing::Decade,
            advanced: Default::default(),
            outputs: Default::default(),
            scope: Default::default(),
            endpoints: Default::default(),
            dc_checks: vec![],
            buses: vec![],
            stimuli: Default::default(),
            bus_files: Default::default(),
            waveforms: vec![],
            sweep: None,
            variation: Default::default(),
            limits: vec![],
            parts: vec![],
            ground: "GND".into(),
            sources: vec![Source::default()],
            probes: vec![],
            differential: vec![],
            voltage_anchors: Default::default(),
            currents: vec![],
            pin_modes: Default::default(),
            difference_anchors: Default::default(),
            display: Default::default(),
            probe_links: Default::default(),
            current_anchors: Default::default(),
            disabled_probes: Default::default(),
            analysis: Analysis::OperatingPoint,
            stop: 0.005,
            step: 0.00001,
            start_hz: 1.,
            end_hz: 1e6,
            per_decade: 30,
        }
    }
}
pub fn passive(raw: &str) -> Result<f64> {
    passive_value(raw, None)
}
fn passive_value(raw: &str, model: Option<&Model>) -> Result<f64> {
    let raw = raw.trim();
    ensure!(!raw.contains(['\n', '\r']), "Expected one value");
    let raw = if let Some((v, rating)) = raw.rsplit_once(' ')
        && rating
            .strip_suffix('V')
            .is_some_and(|n| n.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.))
    {
        v
    } else {
        raw
    };
    let value = raw.trim().replace(['µ', 'μ'], "u");
    let raw = if let Some((digits, kind)) = [
        ("Ohm", Model::Resistor),
        ("ohm", Model::Resistor),
        ("Ω", Model::Resistor),
        ("F", Model::Capacitor),
        ("H", Model::Inductor),
    ]
    .into_iter()
    .find_map(|(suffix, kind)| value.strip_suffix(suffix).map(|digits| (digits, kind)))
    {
        ensure!(
            model.is_none_or(|selected| *selected == kind),
            "Unit does not match selected model"
        );
        digits.trim()
    } else {
        &value
    };
    if let Ok(v) = raw.parse::<f64>()
        && v > 0.
        && v.is_finite()
    {
        return Ok(v);
    }
    let idx = raw
        .find(|c: char| c.is_ascii_alphabetic())
        .context("Expected an engineering value")?;
    let (first, tail) = raw.split_at(idx);
    let (mult, rest) = if let Some(t) = tail
        .strip_prefix("Meg")
        .or_else(|| tail.strip_prefix("meg"))
    {
        (1e6, t)
    } else {
        let mult = match &tail[..1] {
            "R" | "r" => 1.,
            "k" | "K" => 1e3,
            "M" => 1e6,
            "G" => 1e9,
            "m" => 1e-3,
            "u" => 1e-6,
            "n" => 1e-9,
            "p" => 1e-12,
            _ => bail!("Unsupported value {value}"),
        };
        (mult, &tail[1..])
    };
    ensure!(
        rest.bytes().all(|d| d.is_ascii_digit()),
        "Unexpected unit in {value}"
    );
    let v = if rest.is_empty() {
        first.trim().parse::<f64>()?
    } else {
        format!("{first}.{rest}").parse::<f64>()?
    } * mult;
    ensure!(v.is_finite() && v > 0., "Expected a positive value");
    Ok(v)
}

#[derive(Debug)]
pub struct Deck {
    more: Vec<Deck>,
    dc_axis: Vec<f64>,
    linear: bool,
    from: f64,
    uic: bool,
    limits: Vec<analysis::Limit>,
    varied: BTreeMap<String, f64>,
    dc_checks: Vec<DcCheck>,
    pub text: String,
    labels: BTreeMap<String, String>,
    disabled: BTreeSet<String>,
    operating: Option<OperatingSensors>,
    pin_power: Vec<(String, Option<String>, String)>,
    analysis: Analysis,
    start: f64,
    intervals: f64,
    end: f64,
}
pub fn prepare(parts: &Catalog, s: &Setup) -> Result<Deck> {
    ensure!(
        s.sources.iter().any(|src| src.enabled) || !s.buses.is_empty(),
        "Enable a source before running ngspice"
    );
    compile_deck(parts, s)
}

// Verification lowers even passive circuits to catch shorts inside expanded
// models and sensor conflicts.
fn compile_deck(parts: &Catalog, s: &Setup) -> Result<Deck> {
    s.check_drives()?;
    check_channels(&s.parts)?;
    if s.parts.iter().any(|b| b.instance.excluded) {
        let mut active = s.clone();
        active.parts.retain(|b| !b.instance.excluded);
        return compile_deck(parts, &active)
            .context("Check excluded parts · remove or disable disconnected probes");
    }
    let resolved = s.advanced.catalog(parts, s)?;
    let parts = &resolved;
    if !s.buses.is_empty() {
        let mut expanded = s.clone();
        ensure!(s.buses.len() <= 8, "Use at most eight buses");
        for (i, bus) in std::mem::take(&mut expanded.buses).into_iter().enumerate() {
            expanded.sources.extend(
                bus.compile()
                    .with_context(|| format!("Digital bus {}", i + 1))?,
            );
        }
        return finish_deck(parts, &expanded);
    }
    finish_deck(parts, s)
}
fn finish_deck(parts: &Catalog, s: &Setup) -> Result<Deck> {
    if s.variation.active() {
        return s.variation.prepare(parts, s).context("Study compatibility");
    }
    if s.analysis == Analysis::DcSweep {
        return studies::dc(parts, s);
    }
    if let Some(w) = &s.sweep {
        return analysis::prepare_sweep(parts, s, w);
    }
    prepare_one(parts, s, s.advanced.temp()?)
}
fn prepare_one(parts: &Catalog, s: &Setup, temp: f64) -> Result<Deck> {
    prepare_at(parts, s, temp, &BTreeMap::new())
}
fn prepare_at(parts: &Catalog, s: &Setup, temp: f64, local: &BTreeMap<usize, f64>) -> Result<Deck> {
    ensure!(
        !s.parts.is_empty() && s.parts.len() <= 1000,
        "Select 1–1000 models"
    );
    let passive = !s.sources.iter().any(|s| s.enabled);
    ensure!(
        s.sources.len() <= 16,
        "Use at most 16 slots including bus bits and disabled sources"
    );
    let mut nodes = BTreeSet::new();
    let mut edges = vec![];
    let mut dc_paths = vec![];
    for b in &s.parts {
        let part = parts
            .get(&b.reference)
            .with_context(|| format!("Unknown part {}", b.reference))?;
        let pin = |key: &str| {
            ensure!(
                !key.is_empty(),
                "{} · Map every model terminal to a connected pin",
                b.reference
            );
            part.pins
                .get(key)
                .with_context(|| format!("{} pin {key} has no compiled net", b.reference))
        };
        let nets = b.pins().into_iter().map(pin).collect::<Result<Vec<_>>>()?;
        let def = if let Model::Spice(m) = &b.model {
            let mut d = m.validate(&b.instance.parameters).with_context(|| {
                format!(
                    "{} · {} · {}",
                    b.reference, m.asset.definition, m.asset.source
                )
            })?;
            if d.name == virtual_parts::AMPLIFIER
                && m.asset
                    .contents
                    .starts_with(&format!("* {}", virtual_parts::LIMITS))
                && d.terminals == ["PLUS", "MINUS", "OUT", "VCC", "VEE"]
            {
                if !b
                    .instance
                    .parameters
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case("GAIN") && !p.value.trim().is_empty())
                {
                    // Only the stock template links schematic Value to GAIN.
                    // Never regenerate or replace a reviewed custom circuit.
                    if let Some(gain) = d
                        .parameters
                        .iter()
                        .find(|p| p.name == "GAIN" && p.value > 0.)
                        && virtual_parts::amplifier(&gain.value.to_string())?.contents
                            == m.asset.contents
                    {
                        d = spice::configured(
                            &m.asset,
                            &[spice::Setting {
                                name: "GAIN".into(),
                                value: part.value.clone(),
                                show: false,
                            }],
                        )?;
                        ensure!(!part.value.trim().is_empty(), "Enter a positive OpAmp gain");
                    }
                }
                virtual_parts::rails(s, &nets, &b.reference)?;
                nodes.insert(&s.ground);
                ensure!(
                    d.parameters
                        .iter()
                        .any(|p| p.name == "GAIN" && p.value > 0.),
                    "OpAmp gain must be positive"
                );
            }
            for (i, j) in d.dc_paths() {
                dc_paths.push((nets[i], j.map_or(&s.ground, |idx| nets[idx])));
            }
            Some(d)
        } else {
            if b.model != Model::Capacitor {
                dc_paths.push((nets[0], nets[1]));
            }
            None
        };
        ensure!(
            nets.iter().any(|n| *n != nets[0]),
            "{} has shorted model pins",
            b.reference
        );
        nodes.extend(nets.iter().copied());
        edges.push((nets, def));
    }
    ensure!(
        nodes.contains(&s.ground),
        "Choose a reference net in the selected circuit"
    );
    let names: BTreeMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            (
                n,
                if n == &s.ground {
                    "0".into()
                } else {
                    format!("n{i}")
                },
            )
        })
        .collect();
    let mut text = format!("Copperfold simulation\n.options filetype=ascii\n.temp {temp}\n");
    text += &s.advanced.options()?;
    let uic = s.analysis == Analysis::Transient && s.use_ic;
    if uic {
        for key in s.initial.keys() {
            ensure!(
                s.parts.iter().any(|b| &b.reference == key
                    && matches!(b.model, Model::Capacitor | Model::Inductor)),
                "Missing initial-condition device {key}"
            );
        }
    }
    let mut labels = BTreeMap::new();
    let mut pin_power = Vec::new();
    let mut pending: BTreeSet<_> = s.currents.iter().cloned().collect();
    ensure!(
        pending.len() == s.currents.len() && pending.len() <= 32,
        "Duplicate or excessive pin probes"
    );
    ensure!(
        s.currents
            .iter()
            .map(PinProbe::label)
            .collect::<BTreeSet<_>>()
            .len()
            == pending.len(),
        "Ambiguous current probe labels"
    );
    pending.retain(|pin| s.sensing(pin));
    ensure!(
        s.analysis != Analysis::Ac || !pending.iter().any(|p| s.measures_power(p)),
        "Instantaneous power is unavailable for AC phasors · disable Power probes or choose DC or Transient"
    );
    let mut operating = (s.analysis == Analysis::OperatingPoint).then(|| OperatingSensors {
        ground: s.ground.clone(),
        ..Default::default()
    });
    let mut disabled = BTreeSet::new();
    let mut auxiliary = BTreeSet::new();
    let mut sensors = BTreeMap::new();
    for (i, (b, (nets, def))) in s.parts.iter().zip(&edges).enumerate() {
        // A zero-volt series source measures current into the chosen terminal.
        // Use generated node names only; source text never includes user labels.
        let mut terminal = |pin: &str, net: &String, side: &str| {
            let probe = PinProbe {
                reference: b.reference.clone(),
                pin: pin.into(),
            };
            let node = &names[net];
            if let Some(sensor) = sensors.get(&probe) {
                return String::clone(sensor);
            }
            let requested = pending.remove(&probe);
            if !requested && operating.is_none() {
                return node.clone();
            }
            let key = format!("{i}{side}");
            let prefix = if requested { "s" } else { "a" };
            text += &format!("V{prefix}{key} {node} x{key} 0\n");
            let label = if requested {
                probe.label()
            } else {
                format!("op pin {key}")
            };
            labels.insert(format!("i(v{prefix}{key})"), label.clone());
            if !requested {
                auxiliary.insert(label.clone());
            }
            if !requested || !s.measures_current(&probe) {
                disabled.insert(label.clone());
            }
            if let Some(op) = &mut operating {
                op.terminals.push((probe.clone(), net.clone(), label));
            }
            if requested && s.measures_power(&probe) {
                let voltage = (net != &s.ground).then(|| {
                    let label = format!("{net} [V]");
                    if !s.probes.contains(net) || s.disabled_probes.contains(&label) {
                        disabled.insert(label.clone());
                    }
                    labels.insert(format!("v({node})"), label.clone());
                    label
                });
                pin_power.push((probe.label(), voltage, probe.power_label()));
            }
            sensors.insert(probe, format!("x{key}"));
            format!("x{key}")
        };
        if let Some(d) = def {
            let terminals = b
                .pins()
                .into_iter()
                .zip(nets)
                .enumerate()
                .map(|(k, (pin, net))| terminal(pin, net, &format!("t{k}")))
                .collect::<Vec<_>>();
            text += &d.emit(i, &terminals);
            if let Some(t) = local.get(&i) {
                ensure!(
                    d.kind() == "D",
                    "Only primitive diode temperature supported"
                );
                text.pop();
                text += &format!(" TEMP={t:e}\n");
            }
            ensure!(text.len() <= 4 * 1024 * 1024, "Simulation deck too large");
            continue;
        }
        let a = terminal(&b.positive, nets[0], "p");
        let z = terminal(&b.negative, nets[1], "n");
        let raw = &parts[&b.reference].value;
        let v = || {
            passive_value(raw, Some(&b.model))
                .with_context(|| format!("{} value {raw}", b.reference))
        };
        let ic = if uic && matches!(b.model, Model::Capacitor | Model::Inductor) {
            let x = s
                .initial
                .get(&b.reference)
                .map_or(Ok(0.), |v| spice::analysis_number(v))
                .with_context(|| format!("{} initial condition", b.reference))?;
            ensure!(x.abs() <= 1e30, "Initial condition exceeds ±1e30");
            format!(" IC={x:e}")
        } else {
            String::new()
        };
        text += &match &b.model {
            Model::Spice(_) => unreachable!("handled above"),
            Model::Resistor => format!("R{i} {a} {z} {:e}\n", v()?),
            Model::Capacitor => format!("C{i} {a} {z} {:e}{ic}\n", v()?),
            Model::Inductor => format!("L{i} {a} {z} {:e}{ic}\n", v()?),
            Model::Diode(f) => {
                let (sat, n) = f.parameters()?;
                ensure!(
                    f.reviewed,
                    "Review {} datasheet fit and polarity",
                    b.reference
                );
                let setting = local
                    .get(&i)
                    .map_or(String::new(), |t| format!(" TEMP={t:e}"));
                format!(".model dm{i} D(IS={sat:e} N={n:e})\nD{i} {a} {z} dm{i}{setting}\n")
            }
        };
    }
    if s.advanced.method == studies::Method::Default
        && s.analysis == Analysis::Transient
        && (text.contains(" SW(") || text.contains(" CSW("))
    {
        text += ".options method=gear maxord=2\n";
    }
    if let Some(pin) = pending.first() {
        bail!(
            "{} pin {} is outside the selected models",
            pin.reference,
            pin.pin
        );
    }
    // Only ideal voltage sources constrain node differences. A cycle of
    // constraints has either inconsistent voltages or indeterminate currents.
    let mut islands = BTreeMap::new();
    for (i, src) in s.sources.iter().enumerate() {
        if !src.enabled {
            continue;
        }
        let p = names
            .get(&src.positive)
            .context("Source + must connect to the selected circuit")?;
        let n = names
            .get(&src.negative)
            .context("Source − must connect to the selected circuit")?;
        ensure!(
            p != n && src.dc.is_finite() && src.ac.is_finite() && src.ac >= 0.,
            "Shorted source, invalid DC or negative AC magnitude"
        );

        let prefix = src.prefix();
        if !src.current {
            let a = *islands.entry(p).or_insert(p);
            let b = *islands.entry(n).or_insert(n);
            ensure!(
                a != b,
                "V{} closes an ideal voltage source loop between {} and {}. Disable a drive or check its terminals.",
                i + 1,
                src.positive,
                src.negative
            );
            // At most sixteen sources, so relabeling one island is bounded.
            for island in islands.values_mut() {
                if *island == b {
                    *island = a;
                }
            }
            dc_paths.push((&src.positive, &src.negative));
            labels.insert(
                format!("i({}{i})", prefix.to_ascii_lowercase()),
                format!("I(V{}) [A]", i + 1),
            );
        }
        let args = match &src.drive.control {
            None => src.declaration()?,
            Some(Control::Voltage([a, b])) => format!(
                "{} {} {:e}",
                names.get(a).context("Missing control + net")?,
                names.get(b).context("Missing control − net")?,
                src.drive.gain
            ),
            Some(Control::Current(v)) => format!(
                "V{} {:e}",
                s.controller(v).context("Missing controller")?,
                src.drive.gain
            ),
        };
        // ngspice initializes SFFM to zero even with an offset. Superpose
        // the constant separately so the first sample is also correct.
        if src.drive.control.is_none()
            && src.params.family == Family::Fm
            && s.analysis == Analysis::Transient
        {
            let mut carrier = src.clone();
            let offset = carrier.params.offset.replace(0.).unwrap_or(src.dc);
            let args = carrier.declaration()?;
            if src.current {
                text += &format!("Ioffset{i} {p} {n} {offset:e}\nI{i} {p} {n} {args}");
            } else {
                text += &format!("Voffset{i} fm{i} {n} {offset:e}\nV{i} {p} fm{i} {args}");
            }
        } else {
            text += &format!("{prefix}{i} {p} {n} {args}");
        }
        ensure!(text.len() <= 4 * 1024 * 1024, "Simulation deck too large");
        text.push('\n');
    }
    let mut seen = BTreeSet::from([&s.ground]);
    loop {
        let count = seen.len();
        for &(a, b) in &dc_paths {
            if seen.contains(a) || seen.contains(b) {
                seen.extend([a, b]);
            }
        }
        if seen.len() == count {
            break;
        }
    }
    ensure!(
        seen.len() == nodes.len(),
        "Missing DC path to the reference node at {}. Add a return resistance. Capacitors and current sources cannot set DC potential.",
        nodes.difference(&seen).next().unwrap()
    );
    ensure!(s.differential.len() <= 16, "Too many differential probes");
    let mut pairs = BTreeSet::new();
    for (i, [a, b]) in s.differential.iter().enumerate() {
        ensure!(
            a != b && pairs.insert((a, b)),
            "Choose different nodes and unique differential pairs"
        );
        let label = difference_label(&[a.clone(), b.clone()]);
        ensure!(
            !s.probes.iter().any(|n| format!("{n} [V]") == label),
            "Ambiguous differential and voltage labels"
        );
        if s.disabled_probes.contains(&label) {
            continue;
        }
        let p = names.get(a).context("Missing differential + node")?;
        let n = names.get(b).context("Missing differential − node")?;
        text += &format!("Ediff{i} diff{i} 0 {p} {n} 1\n");
        labels.insert(format!("v(diff{i})"), format!("{a} − {b} [V]"));
    }
    ensure!(
        s.probes.len() <= 32 && s.probes.iter().collect::<BTreeSet<_>>().len() == s.probes.len(),
        "Duplicate or excessive voltage probes"
    );
    for probe in &s.probes {
        if s.disabled_probes.contains(&format!("{probe} [V]")) {
            continue;
        }
        let name = names
            .get(probe)
            .with_context(|| format!("Missing probe net {probe}"))?;
        ensure!(probe != &s.ground, "Choose a non-reference probe");
        labels.insert(format!("v({name})"), format!("{probe} [V]"));
    }
    ensure!(
        (passive || operating.is_some() || labels.len() > auxiliary.len())
            && labels.len() - auxiliary.len() <= 32
            && labels.values().collect::<BTreeSet<_>>().len() == labels.len(),
        "Choose 1–32 unambiguous outputs"
    );
    if let Some(op) = &mut operating {
        for (net, node) in &names {
            if *net == &s.ground {
                continue;
            }
            let key = labels.entry(format!("v({node})")).or_insert_with(|| {
                let label = format!("op node {node}");
                disabled.insert(label.clone());
                label
            });
            op.nodes.insert((*net).clone(), key.clone());
        }
    }
    text += &format!(
        ".save {}\n",
        labels.keys().cloned().collect::<Vec<_>>().join(" ")
    );
    let mut intervals = 0.;
    let end = match s.analysis {
        Analysis::OperatingPoint => {
            text += ".op\n";
            0.
        }
        Analysis::DcSweep => unreachable!("lowered to operating points"),
        Analysis::Transient => {
            let (step, stop) = s.transient()?;
            text += &format!(".tran {step:e} {stop:e}");
            if let Some(max) = s.advanced.max_step()? {
                ensure!(
                    stop / max <= 1e6,
                    "Maximum step needs over a million solver steps"
                );
                text += &format!(" 0 {max:e}");
            }
            if uic {
                text += " uic";
            }
            text.push('\n');
            stop
        }
        Analysis::Ac => {
            ensure!(
                s.sources
                    .iter()
                    .any(|v| v.enabled && v.drive.control.is_none() && v.ac != 0.),
                "AC requires non-zero excitation"
            );
            let (directive, count, end) = s.ac_grid()?;
            intervals = count;
            text += &directive;
            end
        }
    };
    text += ".end\n";
    let dc_checks = if s.analysis == Analysis::OperatingPoint {
        s.dc_checks.clone()
    } else {
        vec![]
    };
    ensure!(dc_checks.len() <= 32, "Too many DC checks");
    for check in &dc_checks {
        ensure!(
            check.expected.is_finite()
                && check.tolerance.is_finite()
                && check.tolerance >= 0.
                && !check.source.trim().is_empty(),
            "DC checks need a source, finite target and nonnegative absolute tolerance"
        );
        ensure!(
            labels
                .values()
                .any(|l| l == &check.trace && !disabled.contains(l))
                || pin_power.iter().any(|(_, _, l)| l == &check.trace),
            "DC check needs an active trace: {}",
            check.trace
        );
    }
    ensure!(s.limits.len() <= 32, "Too many limits");
    for l in &s.limits {
        ensure!(
            l.min.is_finite()
                && l.max.is_finite()
                && l.min <= l.max
                && (labels
                    .values()
                    .any(|v| v == &l.trace && !disabled.contains(v))
                    || pin_power.iter().any(|(_, _, v)| v == &l.trace)),
            "Check trace and range for {}",
            l.trace
        );
    }
    scope::check_ideal_branches(&text)?;
    Ok(Deck {
        dc_axis: vec![],
        linear: s.spacing == Spacing::Linear,
        from: s.from,
        uic: s.use_ic,
        more: vec![],
        varied: Default::default(),
        limits: s.limits.clone(),
        dc_checks,
        text,
        labels,
        disabled,
        operating,
        pin_power,
        analysis: s.analysis,
        start: s.start_hz,
        intervals,
        end,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating: Option<OperatingReadings>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Plot>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub varied: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<analysis::Reading>,
    pub comparisons: Vec<Comparison>,
    pub axis: Vec<f64>,
    pub traces: Vec<Trace>,
    pub analysis: Analysis,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub label: String,
    pub values: Vec<f64>,
    pub phase_deg: Vec<f64>,
}
pub fn solver() -> std::path::PathBuf {
    std::env::var_os("COPPERFOLD_NGSPICE")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|p| {
                    p.with_file_name("simulation")
                        .join(format!("ngspice{}", std::env::consts::EXE_SUFFIX))
                })
                .filter(|p| p.is_file())
        })
        .unwrap_or_else(|| "ngspice".into())
}
impl Deck {
    fn solve(&self, cancel: &analysis::Progress) -> Result<Plot> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        let raw = path.join("plot.raw");
        let log = path.join("log");
        fs::write(path.join("test.cir"), &self.text)?;
        ensure!(!cancel.cancelled(), "Aborted");
        let exe = solver();
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd
            .current_dir(path)
            .args(["-n", "-b", "-r", "plot.raw", "test.cir"])
            .stdin(Stdio::null())
            .stdout(fs::File::create(&log)?)
            .stderr(fs::File::create(path.join("errors"))?)
            .spawn()
            .context(
                "Install ngspice on PATH or set COPPERFOLD_NGSPICE to its absolute executable path",
            )?;
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if cancel.cancelled()
                || start.elapsed() > Duration::from_secs(20)
                || raw.metadata().is_ok_and(|m| m.len() > 64 * 1024 * 1024)
            {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
                    let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                ensure!(!cancel.cancelled(), "Aborted");
                bail!("Simulation exceeded time or data limit")
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        let errors = fs::read_to_string(path.join("errors"))?;
        ensure!(
            status.success()
                && !errors.to_lowercase().contains("singular matrix")
                && !errors.contains("aborted"),
            "ngspice could not solve this circuit. Check the DC path to ground. For convergence failures review initial conditions, reduce maximum step or increase iteration limits. {}",
            errors.chars().take(512).collect::<String>()
        );
        ensure!(
            raw.metadata()?.len() <= 64 * 1024 * 1024,
            "Result too large"
        );
        self.parse(&fs::read_to_string(raw)?)
    }
    fn parse(&self, raw: &str) -> Result<Plot> {
        let (head, data) = raw
            .split_once("Values:")
            .context("Expected ASCII ngspice output")?;
        let (header, variables) = head
            .split_once(
                "
Variables:",
            )
            .context("No simulation variables")?;
        let field = |key: &str| -> Result<&str> {
            let mut fields = header.lines().filter_map(|l| l.strip_prefix(key));
            let value = fields.next().with_context(|| format!("Missing {key}"))?;
            ensure!(fields.next().is_none(), "Duplicate {key}");
            Ok(value.trim())
        };
        let (plot, flags, scale) = match self.analysis {
            Analysis::Ac => ("AC Analysis", "complex", "frequency"),
            Analysis::Transient => ("Transient Analysis", "real", "time"),
            Analysis::OperatingPoint | Analysis::DcSweep => ("Operating Point", "real", ""),
        };
        ensure!(
            field("Plotname:")? == plot && field("Flags:")? == flags,
            "Expected {plot} with {flags} data"
        );
        let count = field("No. Points:")?.parse::<usize>()?;
        match self.analysis {
            Analysis::OperatingPoint | Analysis::DcSweep => {
                ensure!(count == 1, "Expected one operating point")
            }
            Analysis::Transient => ensure!(count >= 2, "Missing transient samples"),
            Analysis::Ac => {
                // ngspice truncates the number of intervals and spans the requested endpoints.
                let steps = count as f64 - 1.;
                ensure!(
                    steps >= 1.
                        && (steps == self.intervals.floor()
                            || (steps - self.intervals).abs() <= 1e-8),
                    "Wrong AC sample count"
                );
            }
        }
        let skip = usize::from(!scale.is_empty());
        let expected = self.labels.len() + skip;
        ensure!(
            field("No. Variables:")?.parse::<usize>()? == expected,
            "Unexpected output count"
        );
        let mut vars = vec![];
        let mut seen = BTreeSet::new();
        for row in variables.lines().filter(|l| !l.trim().is_empty()) {
            let mut fields = row.split_whitespace();
            let index = fields.next().context("Missing index")?.parse::<usize>()?;
            let name = fields.next().context("Missing name")?;
            let unit = fields.next().context("Missing unit")?;
            ensure!(
                index == vars.len() && index < expected && seen.insert(name),
                "Duplicate or unexpected simulation variable"
            );
            if index < skip {
                ensure!(name == scale && unit == scale, "Expected {scale} axis");
            } else {
                ensure!(
                    self.labels.contains_key(name)
                        && unit
                            == if name.starts_with("i(") {
                                "current"
                            } else {
                                "voltage"
                            },
                    "Unexpected output or unit for {name}"
                );
            }
            vars.push(name);
        }
        ensure!(vars.len() == expected, "Missing simulation variable");
        let mut traces = vars[skip..]
            .iter()
            .map(|&v| {
                Ok(Trace {
                    label: self.labels.get(v).context("Unexpected output")?.clone(),
                    values: vec![],
                    phase_deg: vec![],
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut values = data.split_whitespace();
        let mut axis = vec![];
        while let Some(index) = values.next() {
            ensure!(
                axis.len() < count && index.parse::<usize>()? == axis.len(),
                "Unexpected sample index"
            );
            if skip == 0 {
                axis.push(0.)
            }
            for i in 0..vars.len() {
                let sample = values.next().context("Truncated simulation")?;
                let (re, im) = if self.analysis == Analysis::Ac {
                    sample
                        .split_once(',')
                        .context("Expected a complex sample")?
                } else {
                    (sample, "0")
                };
                let (x, y) = (re.parse::<f64>()?, im.parse::<f64>()?);
                ensure!(x.is_finite(), "Invalid sample");
                if i < skip {
                    if self.analysis == Analysis::Ac {
                        // ngspice 47's frequency imaginary slot is unused.
                        if self.linear {
                            let target = self.start
                                + (self.end - self.start) * axis.len() as f64 / (count - 1) as f64;
                            ensure!(
                                (x - target).abs() <= 1e-7 * target,
                                "Incorrect linear AC frequency"
                            );
                        } else {
                            let expected = self.start.ln()
                                + (self.end / self.start).ln() * axis.len() as f64
                                    / (count - 1) as f64;
                            ensure!(
                                x > 0. && (x.ln() - expected).abs() < 1e-7,
                                "Incorrect AC frequency"
                            );
                        }
                    } else {
                        ensure!(
                            if axis.is_empty() {
                                if self.uic {
                                    x >= 0. && x < self.end
                                } else {
                                    x == 0.
                                }
                            } else {
                                x <= self.end * 1.000001
                            },
                            "Invalid time axis"
                        );
                    }
                    // Multiplicative frequency stepping accumulates roundoff.
                    // Restore only the known grid endpoints within an error
                    // budget proportional to the number of operations.
                    let expected = if axis.is_empty() {
                        self.start
                    } else {
                        self.end
                    };
                    let error = (axis.len() as f64 + 8.) * f64::EPSILON * expected;
                    if self.analysis == Analysis::Ac
                        && (axis.is_empty() || axis.len() + 1 == count)
                        && (x - expected).abs() <= error
                    {
                        axis.push(expected);
                    } else {
                        axis.push(x);
                    }
                    continue;
                }
                let t = &mut traces[i - skip];
                if self.analysis == Analysis::Ac {
                    let magnitude = x.hypot(y);
                    ensure!(magnitude.is_finite(), "Invalid complex sample");
                    t.values.push(magnitude);
                    t.phase_deg.push(y.atan2(x).to_degrees());
                } else {
                    t.values.push(x);
                }
            }
        }
        ensure!(
            axis.last().is_some_and(|&v| v >= self.end * 0.999999),
            "Incomplete simulation"
        );
        ensure!(
            count == axis.len() && axis.windows(2).all(|w| w[1] > w[0]),
            "Missing or unordered samples"
        );
        if self.analysis == Analysis::Transient && self.from > 0. {
            let first = axis.partition_point(|x| *x < self.from);
            ensure!(
                first + 1 < axis.len(),
                "Not enough samples after From · reduce the maximum step"
            );
            if first > 0 {
                let k = first - 1;
                let frac = (self.from - axis[k]) / (axis[first] - axis[k]);
                let cut = if axis[first] == self.from { first } else { k };
                for t in &mut traces {
                    t.values[k] = t.values[k] * (1. - frac) + t.values[first] * frac;
                    ensure!(t.values[k].is_finite(), "Transient interpolation overflow");
                    t.values.drain(..cut);
                }
                axis[k] = self.from;
                axis.drain(..cut);
            }
        }
        let operating = self
            .operating
            .as_ref()
            .map(|op| op.read(&traces))
            .transpose()?;
        for (current, voltage, label) in &self.pin_power {
            let read = |key: &String| {
                traces
                    .iter()
                    .find(|t| &t.label == key)
                    .map(|t| &t.values)
                    .context("Missing pin measurement")
            };
            let volts = voltage.as_ref().map(read).transpose()?;
            let watts: Vec<_> = read(current)?
                .iter()
                .enumerate()
                .map(|(i, a)| a * volts.map_or(0., |v| v[i]))
                .collect();
            ensure!(watts.iter().all(|w| w.is_finite()), "Invalid pin power");
            traces.push(Trace {
                label: label.clone(),
                values: watts,
                phase_deg: vec![],
            });
        }
        // A disabled voltage can still be needed internally for another pin's power.
        traces.retain(|t| !self.disabled.contains(&t.label));
        let comparisons = self
            .dc_checks
            .iter()
            .map(|check| {
                let simulated = traces
                    .iter()
                    .find(|t| t.label == check.trace)
                    .context("Missing DC measurement")?
                    .values[0];
                Ok(Comparison {
                    check: check.clone(),
                    simulated,
                    passed: (simulated - check.expected).abs() <= check.tolerance,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Plot {
            operating,
            more: vec![],
            varied: Default::default(),
            readings: vec![],
            comparisons,
            axis,
            traces,
            analysis: self.analysis,
        })
    }
}
pub fn load(path: &Path) -> Result<Setup> {
    let setup: Setup = serde_json::from_slice(&fs::read(path)?)?;
    setup.check_drives()?;
    for b in &setup.parts {
        if let Model::Spice(m) = &b.model {
            eda_format::spice::original_bytes(&m.asset)
                .with_context(|| format!("{} · invalid embedded model", b.reference))?;
        }
    }
    Ok(setup)
}
pub fn save(path: &Path, setup: &Setup) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|ext| eda_format::native::SIMULATION.matches(ext)),
        "Choose a .cfsim setup file"
    );
    let mut f =
        tempfile::NamedTempFile::new_in(path.parent().context("Missing project directory")?)?;
    serde_json::to_writer_pretty(f.as_file_mut(), setup)?;
    f.as_file().sync_all()?;
    // JSON would silently encode non-finite floating point values as null.
    load(f.path()).context("Setup contains invalid values")?;
    f.persist(path)?;
    Ok(())
}

#[test]
fn raw_plot_requires_exact_channels_scale_and_finite_data() {
    let deck = Deck {
        dc_axis: vec![],
        linear: false,
        from: 0.,
        uic: false,
        more: vec![],
        limits: vec![],
        varied: Default::default(),
        dc_checks: vec![],
        text: String::new(),
        labels: [
            ("v(n1)".into(), "A [V]".into()),
            ("i(v0)".into(), "I(V1) [A]".into()),
        ]
        .into(),
        disabled: Default::default(),
        operating: None,
        pin_power: vec![],
        analysis: Analysis::Ac,
        start: 10.,
        end: 100.,
        intervals: 1.,
    };
    let raw = "Plotname: AC Analysis
Flags: complex
No. Variables: 3
No. Points: 2
Variables:
0 frequency frequency grid=3
1 v(n1) voltage
2 i(v0) current
Values:
0 10,0.0005 3,4 -1,0
1 100,0 0,1 2,0";
    let plot = deck.parse(raw).unwrap();
    assert_eq!(plot.traces[0].values, [5., 1.]);
    for (from, to) in [
        ("AC Analysis", "Transient Analysis"),
        ("complex", "real"),
        ("Variables: 3", "Variables: 4"),
        ("frequency frequency", "time time"),
        ("2 i(v0)", "1 i(v0)"),
        ("2 i(v0) current", "2 v(n1) voltage"),
        ("current", "voltage"),
        ("10,0.0005", "-10,0"),
        ("100,0", "99,0"),
        ("3,4", "3"),
        ("3,4", "1.7e308,1.7e308"),
        ("3,4", "3,NaN"),
        ("1 100", "0 100"),
        ("2,0", ""),
    ] {
        assert!(
            deck.parse(&raw.replace(from, to)).is_err(),
            "accepted {to} for {from}"
        );
    }
}
