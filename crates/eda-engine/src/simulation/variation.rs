//! Bounded study expansion. Vary only explicitly supported top-level
//! targets, before emitting numeric decks. No solver control language.
use super::*;
use spice::analysis_number as number;

#[derive(schemars::JsonSchema, Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Grid {
    #[default]
    Linear,
    Decade,
    Octave,
    List,
}
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Row {
    pub enabled: bool,
    pub target: String,
    pub spacing: Grid,
    pub from: String,
    pub to: String,
    pub step: String,
    pub list: String,
}
impl Default for Row {
    fn default() -> Self {
        Self {
            enabled: true,
            target: "Temperature".into(),
            spacing: Grid::Linear,
            from: "0".into(),
            to: "75".into(),
            step: "25".into(),
            list: String::new(),
        }
    }
}
#[derive(schemars::JsonSchema, Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Distribution {
    #[default]
    Uniform,
    Gaussian,
    WorstCase,
}
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Variation {
    pub temperature: bool,
    pub temp: Row,
    pub sweep: bool,
    pub rows: Vec<Row>,
    pub monte_carlo: bool,
    pub seed: u32,
    pub runs: u16,
    pub distribution: Distribution,
    pub groups: BTreeMap<String, f64>,
    pub overrides: BTreeMap<String, Option<f64>>,
}
impl Default for Variation {
    fn default() -> Self {
        Self {
            temperature: false,
            temp: Row::default(),
            sweep: false,
            rows: vec![],
            monte_carlo: false,
            seed: 42,
            runs: 10,
            distribution: Default::default(),
            groups: Default::default(),
            overrides: Default::default(),
        }
    }
}
impl Row {
    fn values(&self) -> Result<Vec<f64>> {
        if self.spacing == Grid::List {
            let list: Vec<_> = self
                .list
                .split_whitespace()
                .take(65)
                .map(number)
                .collect::<Result<_>>()?;
            ensure!(
                (1..=64).contains(&list.len()),
                "List · enter 1–64 space-separated numbers"
            );
            return Ok(list);
        }
        let (a, b, h) = (number(&self.from)?, number(&self.to)?, number(&self.step)?);
        let base: f64 = match self.spacing {
            Grid::Linear => 0.,
            Grid::Octave => 2.,
            _ => 10.,
        };
        let n = if base == 0. {
            (b - a) / h
        } else {
            ensure!(
                a > 0. && b > 0. && h > 0. && h.fract() == 0.,
                "Log sweep needs positive endpoints and integer points per interval"
            );
            (b / a).log(base).abs() * h
        };
        ensure!(
            (1. - 1e-10..64.).contains(&n),
            "Check sweep direction, step and range (2–64 passes)"
        );
        let last = (n + 1e-10).floor() as usize;
        ensure!(last < 64, "Use at most 64 passes");
        let values = (0..=last)
            .map(|i| {
                if i == last && (n - last as f64).abs() <= 1e-10 {
                    b
                } else if base == 0. {
                    (i as f64).mul_add(h, a)
                } else {
                    a * base.powf((b - a).signum() * i as f64 / h)
                }
            })
            .collect::<Vec<_>>();
        ensure!(
            values.windows(2).all(|w| w[0] != w[1]),
            "Indistinguishable sweep values"
        );
        Ok(values)
    }
}

#[derive(Clone, Copy)]
enum Target {
    Ambient,
    Source(usize),
    Passive(usize),
    Local(usize),
    Parameter(usize, &'static str),
}
type Choices = BTreeMap<String, (Target, &'static str, &'static str)>;
fn choices(s: &Setup) -> Choices {
    let mut map = BTreeMap::new();
    map.insert("Temperature".into(), (Target::Ambient, "°C", ""));
    for (i, b) in s
        .parts
        .iter()
        .enumerate()
        .filter(|(_, b)| !b.instance.excluded)
    {
        let r = &b.reference;
        let (unit, group) = match &b.model {
            Model::Resistor => ("Ω", "R"),
            Model::Inductor => ("H", "L"),
            Model::Capacitor => ("F", "C"),
            Model::Spice(m) => {
                if let Ok(d) = spice::definition(&m.asset)
                    && d.kind() == "D"
                {
                    map.insert(format!("Device {r} TEMP"), (Target::Local(i), "°C", ""));
                    for p in d.parameters {
                        if let Some(key) = ["IS", "N"].into_iter().find(|k| *k == p.name) {
                            map.insert(
                                format!("Model {r} {key}"),
                                (Target::Parameter(i, key), p.unit, ""),
                            );
                        }
                    }
                }
                continue;
            }
            Model::Diode(_) => {
                map.insert(format!("Device {r} TEMP"), (Target::Local(i), "°C", ""));
                continue;
            }
        };
        map.insert(format!("Part {r}"), (Target::Passive(i), unit, group));
    }
    for (i, src) in s.sources.iter().enumerate() {
        if src.enabled && src.dc_only() {
            map.insert(
                format!("Source {} DC", i + 1),
                (Target::Source(i), if src.current { "A" } else { "V" }, "DC"),
            );
        }
    }
    map
}
pub fn targets(s: &Setup, mc: bool) -> BTreeMap<String, &'static str> {
    choices(s)
        .into_iter()
        .filter_map(|(k, (_, u, g))| (!mc || !g.is_empty()).then_some((k, u)))
        .collect()
}
type Pass = BTreeMap<String, f64>;
impl Variation {
    pub fn active(&self) -> bool {
        self.temperature || self.sweep || self.monte_carlo
    }
    pub(super) fn base(&self) -> bool {
        self == &Self::default()
    }
    fn product(&self, available: &Choices) -> Result<Vec<Pass>> {
        let mut passes = vec![Pass::new()];
        let rows = if self.temperature {
            ensure!(
                self.temp.target == "Temperature"
                    && self.temp.spacing == Grid::Linear
                    && self.temp.enabled,
                "Temp. Sweep requires Temperature and Linear"
            );
            std::slice::from_ref(&self.temp)
        } else {
            &self.rows[..]
        };
        ensure!(rows.len() <= 64, "Use at most 64 parameters");
        for row in rows.iter().filter(|r| r.enabled) {
            let target = &row.target;
            ensure!(
                available.contains_key(target),
                "Unsupported or missing sweep target {target}"
            );
            ensure!(
                !passes[0].contains_key(target),
                "Duplicate sweep target {target}"
            );
            let values = row.values().with_context(|| target.clone())?;
            ensure!(
                passes.len() * values.len() <= 64,
                "Sweep product exceeds 64 passes"
            );
            passes = passes
                .into_iter()
                .flat_map(|p| {
                    values.iter().map(move |v| {
                        let mut pass = p.clone();
                        pass.insert(target.clone(), *v);
                        pass
                    })
                })
                .collect();
        }
        ensure!(passes.len() >= 2, "Select parameters for 2–64 passes");
        Ok(passes)
    }
    fn random(&self, s: &Setup, parts: &Catalog, available: &Choices) -> Result<Vec<Pass>> {
        ensure!((2..=64).contains(&self.runs), "Monte Carlo · use 2–64 runs");
        for (key, pct) in &self.groups {
            ensure!(
                ["R", "L", "C", "DC"].contains(&key.as_str()) && (0. ..=100.).contains(pct),
                "Invalid group or tolerance · {key}"
            );
        }
        for key in self.overrides.keys() {
            ensure!(
                available.get(key).is_some_and(|v| !v.2.is_empty()),
                "Missing or unsupported Monte Carlo target {key}"
            );
        }
        let mut passes = vec![Pass::new(); self.runs.into()];
        let mut rng = u64::from(self.seed);
        let mut draw = || {
            rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((rng >> 12) as f64 + 0.5) / 4503599627370496.
        };
        let mut varied = false;
        for (name, &(target, _, group)) in available {
            let Some(pct) = self
                .overrides
                .get(name)
                .copied()
                .unwrap_or_else(|| self.groups.get(group).copied())
            else {
                continue;
            };
            ensure!((0. ..=100.).contains(&pct), "Tolerance 0–100% · {name}");
            let nominal = match target {
                Target::Passive(i) => {
                    let b = &s.parts[i];
                    passive_value(
                        &parts.get(&b.reference).context("Missing passive")?.value,
                        Some(&b.model),
                    )?
                }
                Target::Source(i) => s.sources[i].dc,
                _ => bail!("Unsupported Monte Carlo target {name}"),
            };
            let bound = nominal.abs() * 0.01 * pct;
            varied |= bound > 0.;
            for pass in &mut passes {
                let sample = match self.distribution {
                    Distribution::Uniform => 2. * draw() - 1.,
                    Distribution::WorstCase => {
                        if draw() < 0.5 {
                            -1.
                        } else {
                            1.
                        }
                    }
                    Distribution::Gaussian => {
                        (-2. * draw().ln()).sqrt() * (std::f64::consts::TAU * draw()).cos() / 3.
                    }
                };
                pass.insert(name.clone(), sample.mul_add(bound, nominal));
            }
        }
        ensure!(
            varied,
            "Select at least one nonzero target with a positive tolerance"
        );
        Ok(passes)
    }
    pub(super) fn prepare(&self, parts: &Catalog, s: &Setup) -> Result<Deck> {
        ensure!(
            s.analysis != Analysis::DcSweep,
            "Disable variation before DC Sweep"
        );
        ensure!(
            [
                self.temperature,
                self.sweep,
                self.monte_carlo,
                s.sweep.is_some()
            ]
            .into_iter()
            .filter(|v| *v)
            .count()
                == 1,
            "Choose only one study mode · check legacy Sweep / Monte Carlo"
        );
        let available = choices(s);
        let passes = if self.monte_carlo {
            self.random(s, parts, &available)?
        } else {
            self.product(&available)?
        };
        let mut root: Option<Deck> = None;
        let mut bytes = 0;
        for (index, pass) in passes.into_iter().enumerate() {
            let mut one = s.clone();
            let mut catalog = parts.clone();
            let mut temp = s.advanced.temp()?;
            let mut local = BTreeMap::new();
            let mut varied = Pass::new();
            for (key, v) in pass {
                let (target, unit, _) = available[&key];
                ensure!(v.is_finite(), "Invalid {key} · pass {}", index + 1);
                match target {
                    Target::Ambient | Target::Local(_) => {
                        studies::temperature(v)?;
                        if let Target::Local(i) = target {
                            local.insert(i, v);
                        } else {
                            temp = v;
                        }
                    }
                    Target::Passive(i) => {
                        let r = &s.parts[i].reference;
                        ensure!(
                            !s.advanced.values.contains_key(r),
                            "Remove conflicting value expression on {r}"
                        );
                        ensure!(v > 0., "Non-positive passive {r} · pass {}", index + 1);
                        catalog.get_mut(r).context("Missing passive")?.value = v.to_string();
                    }
                    Target::Source(i) => one.sources[i].dc = v,
                    Target::Parameter(i, name) => {
                        let settings = &mut one.parts[i].instance.parameters;
                        settings.retain(|p| !p.name.eq_ignore_ascii_case(name));
                        settings.push(spice::Setting {
                            name: name.into(),
                            value: format!("{v:e}"),
                            show: false,
                        });
                    }
                }
                varied.insert(format!("{key} [{unit}]"), v);
            }
            let mut deck = prepare_at(&catalog, &one, temp, &local)
                .with_context(|| format!("Pass {}", index + 1))?;
            bytes += deck.text.len();
            ensure!(bytes <= 16 * 1024 * 1024, "Reduce sweep size");
            deck.varied = varied;
            if let Some(first) = &mut root {
                first.more.push(deck)
            } else {
                root = Some(deck)
            }
        }
        root.context("No passes")
    }
}
