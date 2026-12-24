//! Typed analysis setup. Lower DC families into bounded OP solves to support
//! resistor and temperature steps without executing simulator control scripts.
use super::*;
use spice::analysis_number as number;

impl Analysis {
    pub const ALL: [Self; 4] = [
        Self::OperatingPoint,
        Self::DcSweep,
        Self::Transient,
        Self::Ac,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::OperatingPoint => "Operating Point",
            Self::DcSweep => "DC Sweep",
            Self::Transient => "Transient",
            Self::Ac => "AC Sweep",
        }
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Spacing {
    Linear,
    #[default]
    Decade,
    Octave,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Method {
    #[default]
    Default,
    Gear,
    Trapezoidal,
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Advanced {
    pub globals: Vec<spice::Setting>,
    pub values: BTreeMap<String, String>,
    pub method: Method,
    pub temperature: String,
    pub max_step: String,
    pub reltol: String,
    pub abstol: String,
    pub vntol: String,
    pub itl1: String,
    pub itl4: String,
}
impl Advanced {
    pub fn catalog(&self, parts: &Catalog, s: &Setup) -> Result<Catalog> {
        let globals = expressions::globals(&self.globals)?;
        let mut result = parts.clone();
        for (reference, formula) in &self.values {
            let model = &s
                .parts
                .iter()
                .find(|b| b.reference == *reference)
                .with_context(|| format!("Missing passive {reference} · remove its override"))?
                .model;
            let val = expressions::override_value(formula, model, &globals)
                .with_context(|| format!("{reference} value {formula}"))?;
            result.get_mut(reference).context("Missing passive")?.value = val.to_string();
        }
        Ok(result)
    }
    pub(super) fn temp(&self) -> Result<f64> {
        let t = if self.temperature.trim().is_empty() {
            27.
        } else {
            number(&self.temperature).context("Temperature")?
        };
        temperature(t)?;
        Ok(t)
    }
    pub(super) fn max_step(&self) -> Result<Option<f64>> {
        if self.max_step.trim().is_empty() {
            return Ok(None);
        }
        let value = number(&self.max_step).context("Maximum transient step")?;
        ensure!(
            (1e-18..=1e15).contains(&value),
            "Maximum transient step 1e−18 to 1e15 s"
        );
        Ok(Some(value))
    }
    pub fn options(&self) -> Result<String> {
        self.temp()?;
        self.max_step()?;
        let mut options = match self.method {
            Method::Default => String::new(),
            Method::Gear => ".options method=gear maxord=2\n".into(),
            Method::Trapezoidal => ".options method=trap maxord=2\n".into(),
        };
        for (name, raw, min, max) in [
            ("reltol", &self.reltol, 1e-12, 0.1),
            ("abstol", &self.abstol, 1e-30, 1.),
            ("vntol", &self.vntol, 1e-30, 1.),
            ("itl1", &self.itl1, 1., 10000.),
            ("itl4", &self.itl4, 1., 10000.),
        ] {
            if raw.trim().is_empty() {
                continue;
            }
            let v = number(raw).with_context(|| name)?;
            ensure!((min..=max).contains(&v), "{name} range {min:e} to {max:e}");
            if name.starts_with("itl") {
                ensure!(v.fract() == 0., "{name} must be an integer");
                options += &format!(".options {name}={v}\n");
            } else {
                options += &format!(".options {name}={v:e}\n");
            }
        }
        Ok(options)
    }
}
fn temperature(t: f64) -> Result<()> {
    ensure!(
        t > -273.15 && t <= 1000.,
        "Invalid simulation temperature · above −273.15 to 1000 °C"
    );
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DcRow {
    pub enabled: bool,
    pub target: String,
    pub from: f64,
    pub to: f64,
    pub step: f64,
}
impl Default for DcRow {
    fn default() -> Self {
        Self {
            enabled: true,
            target: "Source 1 DC".into(),
            from: 0.,
            to: 5.,
            step: 1.,
        }
    }
}
impl DcRow {
    fn grid(&self) -> Result<Vec<f64>> {
        let intervals = (self.to - self.from) / self.step;
        ensure!(
            self.step.is_finite() && (1. - 1e-10..256.).contains(&intervals),
            "{} · check DC step and direction (2–256 points)",
            self.target
        );
        let last = (intervals + 1e-10).floor();
        ensure!(last < 256., "Too many DC points");
        let values: Vec<_> = (0..=last as usize)
            .map(|i| {
                if i as f64 == last && (last - intervals).abs() <= 1e-10 {
                    self.to
                } else {
                    (i as f64).mul_add(self.step, self.from)
                }
            })
            .collect();
        ensure!(
            values.windows(2).all(|w| w[0] != w[1]),
            "Indistinguishable DC values"
        );
        Ok(values)
    }
}
impl Setup {
    pub fn excited(&self) -> bool {
        self.sources.iter().any(|s| s.enabled) || !self.buses.is_empty()
    }
    pub fn analyses(&self) -> BTreeSet<Analysis> {
        self.enabled
            .clone()
            .unwrap_or_else(|| [self.analysis].into())
    }
    pub fn dc_rows(&self) -> impl Iterator<Item = &DcRow> {
        self.dc.iter().filter(|r| r.enabled)
    }
    pub fn dc_targets(&self) -> BTreeMap<String, &'static str> {
        let mut labels = BTreeMap::from([("Temperature".into(), "°C")]);
        for b in &self.parts {
            if b.model == Model::Resistor && !b.instance.excluded {
                labels.insert(format!("Part {}", b.reference), "Ω");
            }
        }
        for (i, src) in self.sources.iter().enumerate() {
            if src.enabled && src.dc_only() {
                labels.insert(
                    format!("Source {} DC", i + 1),
                    if src.current { "A" } else { "V" },
                );
            }
        }
        labels
    }
    pub fn axis_unit(&self, a: Analysis) -> &'static str {
        match a {
            Analysis::OperatingPoint => "",
            Analysis::Ac => "Hz",
            Analysis::Transient => "s",
            Analysis::DcSweep => self
                .dc_rows()
                .next()
                .and_then(|r| self.dc_targets().get(&r.target).copied())
                .unwrap_or(""),
        }
    }
    pub fn transient(&self) -> Result<(f64, f64)> {
        let (step, stop) = if self.period_mode {
            let f = number(&self.frequency).context("Enter a periodic frequency reference (Hz)")?;
            ensure!(
                (1e-15..=1e18).contains(&f) && self.periods > 0 && self.points >= 2,
                "Check frequency, periods and points per period (≥2)"
            );
            (
                1. / (f * f64::from(self.points)),
                self.from + f64::from(self.periods) / f,
            )
        } else {
            (self.step, self.stop)
        };
        ensure!(
            self.from >= 0.
                && (1e-18..=1e15).contains(&step)
                && stop <= 1e15
                && stop > self.from
                && stop - self.from >= step * (1. - 1e-12)
                && stop / step <= 50000.000001,
            "Choose a positive step and stop time after From (maximum 50,000 steps including warm-up)"
        );
        Ok((step, stop))
    }
    pub(super) fn ac_grid(&self) -> Result<(String, f64, f64)> {
        let (lo, hi, n) = (self.start_hz, self.end_hz, f64::from(self.per_decade));
        ensure!(
            lo >= 1e-15 && hi <= 1e18 && hi > lo && n > 0.,
            "Invalid frequency range or point count"
        );
        let (mode, count) = match self.spacing {
            Spacing::Linear => ("lin", n - 1.),
            Spacing::Decade => ("dec", (hi / lo).log10() * n),
            Spacing::Octave => ("oct", (hi / lo).log2() * n),
        };
        ensure!(
            (1. - 1e-10..=50000.).contains(&count),
            "Increase frequency span or adjust points (1–50,000 intervals)"
        );
        // ngspice spans both ends for full decades. For octaves and
        // fractional decades below one it stops at the last whole step.
        let end = if self.spacing == Spacing::Octave
            || (self.spacing == Spacing::Decade && hi / lo < 10.)
        {
            let base: f64 = if self.spacing == Spacing::Octave {
                2.
            } else {
                10.
            };
            lo * base.powf((count + 1e-10).floor() / n)
        } else {
            hi
        };
        Ok((format!(".ac {mode} {n} {lo:e} {hi:e}\n"), count, end))
    }
}
pub(super) fn dc(parts: &Catalog, s: &Setup) -> Result<Deck> {
    ensure!(
        s.sweep.is_none(),
        "Disable parameter sweep / Monte Carlo before DC Sweep"
    );
    let mut rows = s.dc_rows();
    let a = rows.next().context("Enable a DC parameter")?;
    let b = rows.next();
    ensure!(
        b.is_none_or(|b| b.target != a.target),
        "Duplicate DC target"
    );
    let targets = s.dc_targets();
    for r in [Some(a), b].into_iter().flatten() {
        ensure!(
            targets.contains_key(&r.target),
            "Missing DC source, resistance or temperature · {}",
            r.target
        );
    }
    let x = a.grid()?;
    let family = b.map_or(Ok(vec![0.]), DcRow::grid)?;
    ensure!(
        x.len() * family.len() <= 256,
        "Use at most 256 DC points across all curves"
    );
    let mut one = s.clone();
    one.analysis = Analysis::OperatingPoint;
    one.dc_checks.clear();
    one.limits.clear();
    let mut catalog = parts.clone();
    let mut root: Option<Deck> = None;
    let mut bytes = 0;
    for y in family {
        for &v in &x {
            let mut temp = s.advanced.temp()?;
            let mut varied = BTreeMap::new();
            for (row, value) in [(Some(a), v), (b, y)] {
                let Some(row) = row else {
                    continue;
                };
                if Some(row) == b {
                    varied.insert(format!("{} [{}]", row.target, targets[&row.target]), value);
                }
                if row.target == "Temperature" {
                    temperature(value)?;
                    temp = value;
                } else if let Some(key) = row.target.strip_prefix("Part ") {
                    ensure!(value > 0., "Positive resistance required");
                    catalog.get_mut(key).context("Missing resistor")?.value = value.to_string();
                } else {
                    let i = row
                        .target
                        .split_whitespace()
                        .nth(1)
                        .context("Source")?
                        .parse::<usize>()?
                        - 1;
                    one.sources[i].dc = value;
                }
            }
            let mut deck = prepare_one(&catalog, &one, temp)?;
            deck.varied = varied;
            bytes += deck.text.len();
            ensure!(bytes <= 16 * 1024 * 1024, "Reduce DC sweep size");
            if let Some(first) = &mut root {
                first.more.push(deck);
            } else {
                deck.dc_axis = x.clone();
                deck.limits = s.limits.clone();
                ensure!(
                    s.limits.len() <= 32
                        && s.limits
                            .iter()
                            .all(|l| l.min.is_finite() && l.max.is_finite() && l.min <= l.max),
                    "Check DC limits"
                );
                root = Some(deck);
            }
        }
    }
    root.context("No DC samples")
}
impl Deck {
    pub(super) fn run_dc(&self) -> Result<Plot> {
        let start = Instant::now();
        let mut curves = Vec::new();
        for (i, deck) in std::iter::once(self).chain(&self.more).enumerate() {
            ensure!(
                start.elapsed() < Duration::from_secs(60),
                "DC sweep time limit reached"
            );
            let mut p = deck
                .solve()
                .with_context(|| format!("DC point {}", i + 1))?;
            p.operating = None;
            p.analysis = Analysis::DcSweep;
            if i % self.dc_axis.len() == 0 {
                p.axis.clone_from(&self.dc_axis);
                p.varied.clone_from(&deck.varied);
                curves.push(p);
            } else {
                let curve = curves.last_mut().unwrap();
                for t in p.traces {
                    let prior = curve
                        .traces
                        .iter_mut()
                        .find(|v| v.label == t.label)
                        .context("DC output changed")?;
                    prior.values.extend(t.values);
                }
            }
        }
        for curve in &mut curves {
            self.read_limits(curve)?;
        }
        let mut root = curves.remove(0);
        root.more = curves;
        Ok(root)
    }
}

impl Setup {
    pub fn warnings(&self, a: Analysis) -> Vec<String> {
        let mut warnings = vec![];
        if !self.excited() {
            warnings.push("No stimulus · zero bias".into());
        }
        if a == Analysis::DcSweep && self.dc_rows().count() > 2 {
            warnings.push("DC Sweep uses only the first two enabled parameters".into());
        }
        warnings
    }
}
/// Retain the original top-level plot shape for legacy callers. An explicit
/// study set reports successes and errors separately, like Dashboard tabs.
impl Targets {
    pub fn simulate(&self, parts: &Catalog, setup: &Setup) -> Result<serde_json::Value> {
        use serde_json::json;
        let selected = setup.analyses();
        ensure!(!selected.is_empty(), "Enable at least one analysis");
        let mut studies = json!({});
        for a in selected {
            let result = self.study(parts, setup, a).and_then(|d| d.run());
            let key = format!("{a:?}");
            let plot = match result {
                Ok(p) => p,
                Err(e) if setup.enabled.is_some() => {
                    studies[key] = json!({"error":format!("{e:#}")});
                    continue;
                }
                Err(e) => return Err(e),
            };
            let warnings = setup.warnings(a);
            let charts = if setup.outputs.get(&a).is_some_and(|rows| !rows.is_empty()) {
                let mut count = 0;
                let mut charts = vec![];
                for pass in plot.passes() {
                    count += pass.axis.len() * setup.outputs[&a].len();
                    ensure!(count <= 4_000_000, "Reduce chart sizes");
                    charts.push(setup.chart(pass));
                }
                charts
            } else {
                vec![]
            };
            if setup.enabled.is_none() {
                let mut value = json!(plot);
                if !charts.is_empty() {
                    value["charts"] = json!(charts);
                }
                if !warnings.is_empty() {
                    value["warnings"] = json!(warnings);
                }
                return Ok(value);
            }
            studies[key] = json!({"plot":plot,"charts":charts,"warnings":warnings});
        }
        Ok(json!({"studies":studies}))
    }
}
