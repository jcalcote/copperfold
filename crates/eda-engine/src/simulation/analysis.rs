//! Independent passes retain their own time axes (adaptive transient steps differ).
use super::*;

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sweep {
    pub target: String,
    pub from: f64,
    pub to: f64,
    pub step: f64,
    pub monte_carlo: bool,
    pub tolerance_pct: f64,
    pub seed: u32,
    pub runs: u16,
}
impl Default for Sweep {
    fn default() -> Self {
        Self {
            target: "Temperature".into(),
            from: 0.,
            to: 75.,
            step: 25.,
            monte_carlo: false,
            tolerance_pct: 5.,
            seed: 42,
            runs: 10,
        }
    }
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub trace: String,
    pub min: f64,
    pub max: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub trace: String,
    pub minimum: f64,
    pub maximum: f64,
    pub passed: bool,
}
pub fn targets(s: &Setup, mc: bool) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    if !mc {
        set.insert("Temperature".into());
    }
    for b in &s.parts {
        if matches!(
            b.model,
            Model::Resistor | Model::Capacitor | Model::Inductor
        ) {
            set.insert(format!("Part {}", b.reference));
        }
    }
    if mc && !set.is_empty() {
        set.insert("All passives".into());
    }
    for (i, src) in s.sources.iter().enumerate() {
        if src.enabled && src.dc_only() {
            set.insert(format!("Source {} DC", i + 1));
        }
    }
    set
}
pub(super) fn prepare_sweep(parts: &Catalog, s: &Setup, w: &Sweep) -> Result<Deck> {
    ensure!(
        targets(s, w.monte_carlo).contains(&w.target),
        "Select an active sweep target"
    );
    let (runs, exact_end) = if w.monte_carlo {
        ensure!(
            w.tolerance_pct > 0. && w.tolerance_pct < 100.,
            "Use a tolerance between 0 and 100 percent"
        );
        (usize::from(w.runs), false)
    } else {
        let intervals = (w.to - w.from) / w.step;
        ensure!(
            w.from.is_finite()
                && w.step.is_finite()
                && intervals.is_finite()
                && (1. - 1e-10..64.).contains(&intervals),
            "Check sweep direction and range (2–64 passes)"
        );
        // Snap an integral last pass to the requested bound. Recomputing
        // 0.3 - 3 * 0.1 can change the sign at a zero boundary.
        let count = (intervals + 1e-10).floor();
        (count as usize + 1, (intervals - count).abs() <= 1e-10)
    };
    ensure!((2..=64).contains(&runs), "Use 2–64 passes");
    let mut individual = s.clone();
    individual.sweep = None;
    let mut catalog = parts.clone();
    let mut rng = u64::from(w.seed);
    let mut result: Option<Deck> = None;
    let mut bytes = 0;
    for i in 0..runs {
        let mut sample = |nominal: f64| {
            if !w.monte_carlo {
                return if exact_end && i + 1 == runs {
                    w.to
                } else {
                    (i as f64).mul_add(w.step, w.from)
                };
            }
            rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            nominal * (1. + w.tolerance_pct * 0.01 * ((rng >> 11) as f64 / 4503599627370496. - 1.))
        };
        let mut varied = BTreeMap::new();
        let mut temp = s.advanced.temp()?;
        if w.target == "Temperature" {
            temp = sample(27.);
            varied.insert("°C".to_owned(), temp);
        } else if let Some(src) = w.target.strip_prefix("Source ") {
            let idx = src
                .split_whitespace()
                .next()
                .context("Missing source")?
                .parse::<usize>()?
                - 1;
            let value = sample(s.sources[idx].dc);
            individual.sources[idx].dc = value;
            varied.insert(w.target.clone(), value);
        } else {
            for b in &s.parts {
                if !matches!(
                    b.model,
                    Model::Resistor | Model::Capacitor | Model::Inductor
                ) || (w.target != "All passives" && w.target != format!("Part {}", b.reference))
                {
                    continue;
                }
                let value = sample(passive_value(
                    &parts.get(&b.reference).context("Missing passive")?.value,
                    Some(&b.model),
                )?);
                ensure!(
                    value.is_finite() && value > 0.,
                    "Passive sweep values must be positive"
                );
                catalog.get_mut(&b.reference).unwrap().value = value.to_string();
                varied.insert(b.reference.clone(), value);
            }
        }
        ensure!(
            (-273.15..=1000.).contains(&temp) && temp > -273.15,
            "Invalid simulation temperature"
        );
        let mut pass =
            prepare_one(&catalog, &individual, temp).with_context(|| format!("Pass {}", i + 1))?;
        pass.varied = varied;
        bytes += pass.text.len();
        ensure!(bytes <= 16 * 1024 * 1024, "Reduce sweep size");
        if let Some(root) = &mut result {
            root.more.push(pass)
        } else {
            result = Some(pass)
        }
    }
    result.context("No passes")
}
impl Plot {
    pub fn passes(&self) -> impl Iterator<Item = &Self> {
        std::iter::once(self).chain(&self.more)
    }
    pub fn passed(&self) -> bool {
        self.comparisons.iter().all(|v| v.passed) && self.readings.iter().all(|v| v.passed)
    }
}
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[derive(Default)]
pub struct Progress {
    stop: AtomicBool,
    complete: AtomicUsize,
}
impl Progress {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release)
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn completed(&self) -> usize {
        self.complete.load(Ordering::Acquire)
    }
}
impl Deck {
    pub fn expected(&self) -> usize {
        (self.more.len() + 1) / self.dc_axis.len().max(1)
    }
    pub fn inputs(&self) -> Vec<String> {
        std::iter::once(self)
            .chain(&self.more)
            .map(|d| d.text.clone())
            .collect()
    }
    pub fn run(&self) -> Result<Plot> {
        let mut plots = vec![];
        self.run_into(&Progress::default(), &mut plots)?;
        let mut first = plots.remove(0);
        first.more = plots;
        Ok(first)
    }
    /// A failed solve leaves only fully sampled passes for inspection.
    pub fn run_into(&self, progress: &Progress, plots: &mut Vec<Plot>) -> Result<()> {
        let start = Instant::now();
        let mut samples = 0;
        let mut curve: Option<Plot> = None;
        let width = self.dc_axis.len().max(1);
        for (i, d) in std::iter::once(self).chain(&self.more).enumerate() {
            ensure!(
                start.elapsed() < Duration::from_secs(60),
                "Sweep time limit reached"
            );
            let mut plot = d
                .solve(progress)
                .with_context(|| format!("Pass {} · sample {}", i / width + 1, i % width + 1))?;
            samples += plot.axis.len() * plot.traces.len();
            ensure!(samples <= 8_000_000, "Too many sweep samples");
            plot.varied.clone_from(&d.varied);
            if width > 1 {
                plot.operating = None;
                plot.analysis = Analysis::DcSweep;
                if let Some(prior) = &mut curve {
                    for t in plot.traces {
                        prior
                            .traces
                            .iter_mut()
                            .find(|v| v.label == t.label)
                            .context("DC output changed")?
                            .values
                            .extend(t.values);
                    }
                } else {
                    plot.axis.clone_from(&self.dc_axis);
                    curve = Some(plot);
                }
                if (i + 1) % width != 0 {
                    continue;
                }
                plot = curve.take().unwrap();
            }
            self.read_limits(&mut plot)?;
            plots.push(plot);
            progress.complete.store(plots.len(), Ordering::Release);
        }
        Ok(())
    }
    pub(super) fn read_limits(&self, p: &mut Plot) -> Result<()> {
        for l in &self.limits {
            let v = &p
                .traces
                .iter()
                .find(|t| t.label == l.trace)
                .context("Missing limit trace")?
                .values;
            let minimum = v.iter().copied().fold(f64::INFINITY, f64::min);
            let maximum = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            p.readings.push(Reading {
                trace: l.trace.clone(),
                minimum,
                maximum,
                passed: minimum >= l.min && maximum <= l.max,
            });
        }
        Ok(())
    }
}
