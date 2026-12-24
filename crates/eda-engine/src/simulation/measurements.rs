//! Piecewise linear measurements over actual sampled coordinates. Never
//! extrapolate. Endpoints are inclusive; direction follows acquisition.
use super::*;
use spice::analysis_number as number;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wave {
    pub name: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub x_unit: String,
    pub unit: String,
    pub physical: String,
}
pub fn ordered(x: &[f64]) -> bool {
    x.len() > 1 && (x.windows(2).all(|p| p[0] < p[1]) || x.windows(2).all(|p| p[0] > p[1]))
}
#[derive(schemars::JsonSchema, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Minimum,
    #[default]
    Maximum,
    Average,
    Rms,
    Integral,
    Crossing,
    Rise,
    Fall,
    Delay,
}
impl Kind {
    pub const ALL: [Self; 9] = [
        Self::Minimum,
        Self::Maximum,
        Self::Average,
        Self::Rms,
        Self::Integral,
        Self::Crossing,
        Self::Rise,
        Self::Fall,
        Self::Delay,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Minimum => "Minimum",
            Self::Maximum => "Maximum",
            Self::Average => "Average",
            Self::Rms => "RMS",
            Self::Integral => "Integral",
            Self::Crossing => "Crossing",
            Self::Rise => "Rise",
            Self::Fall => "Fall",
            Self::Delay => "Delay",
        }
    }
}
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Measurement {
    pub enabled: bool,
    pub name: String,
    pub kind: Kind,
    pub from: String,
    pub to: String,
    pub level: String,
    pub end_level: String,
    pub falling: bool,
    pub other: String,
    pub other_falling: bool,
}
impl Default for Measurement {
    fn default() -> Self {
        Self {
            enabled: true,
            name: "Maximum".into(),
            kind: Kind::Maximum,
            from: String::new(),
            to: String::new(),
            level: "0.1".into(),
            end_level: "0.9".into(),
            falling: false,
            other: String::new(),
            other_falling: false,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub name: String,
    pub source: String,
    pub kind: Kind,
    pub reading: Result<Reading, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub value: f64,
    pub unit: String,
    pub at: Option<f64>,
    pub from: f64,
    pub to: f64,
    pub x_unit: String,
}
#[derive(Debug)]
pub struct Statistics {
    pub min: (f64, f64),
    pub max: (f64, f64),
    pub average: f64,
    pub rms: f64,
    pub ac_rms: f64,
    pub integral: f64,
}
fn weighted(p: &[(f64, f64)], offset: f64) -> f64 {
    p.windows(2)
        .map(|pair| {
            let [(x, a), (y, b)] = [pair[0], pair[1]];
            let (a, b) = (a - offset, b - offset);
            (y - x).abs() * (a * a + a * b + b * b) / 3.
        })
        .sum()
}
fn stats(p: &[(f64, f64)]) -> Result<Statistics> {
    let (mut min, mut max) = (p[0], p[0]);
    for &point in p {
        if point.1 < min.1 {
            min = point;
        }
        if point.1 > max.1 {
            max = point;
        }
    }
    let span = (p.last().unwrap().0 - p[0].0).abs();
    let integral: f64 = p
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).abs() * (w[0].1 + w[1].1) * 0.5)
        .sum();
    let average = integral / span;
    let rms = (weighted(p, 0.) / span).sqrt();
    let ac_rms = (weighted(p, average) / span).sqrt();
    ensure!(
        [span, integral, average, rms, ac_rms]
            .iter()
            .all(|v| v.is_finite()),
        "Interval overflow"
    );
    Ok(Statistics {
        min,
        max,
        average,
        rms,
        ac_rms,
        integral,
    })
}
fn crossing(p: &[(f64, f64)], level: f64, falling: bool, after: Option<f64>) -> Result<f64> {
    for pair in p.windows(2) {
        let [(x, a), (y, b)] = [pair[0], pair[1]];
        if (falling && a > b && (b..=a).contains(&level))
            || (!falling && b > a && (a..=b).contains(&level))
        {
            let hit = x + (y - x) * ((level - a) / (b - a));
            if after.is_none_or(|v| if y > x { hit > v } else { hit < v }) {
                return Ok(hit);
            }
        }
    }
    bail!(
        "No {} crossing at {level}",
        if falling { "falling" } else { "rising" }
    )
}

impl Wave {
    pub fn compatible_y(&self, b: &Self) -> bool {
        self.physical == b.physical && self.unit == b.unit
    }
    pub fn sample(&self, x: f64) -> Result<f64> {
        ensure!(
            self.x.len() > 1 && self.x.len() == self.y.len() && x.is_finite(),
            "Expected sampled wave"
        );
        let ascending = self.x[1] > self.x[0];
        let i = self
            .x
            .partition_point(|&t| if ascending { t < x } else { t > x });
        if self.x.get(i) == Some(&x) {
            return Ok(self.y[i]);
        }
        ensure!(i > 0 && i < self.x.len(), "X {x:e} outside sampled range");
        let f = (x - self.x[i - 1]) / (self.x[i] - self.x[i - 1]);
        let y = self.y[i - 1] * (1. - f) + self.y[i] * f;
        ensure!(y.is_finite(), "Non-finite interpolation");
        Ok(y)
    }
    fn range(&self, a: f64, b: f64) -> Result<Vec<(f64, f64)>> {
        ensure!(
            ordered(&self.x) && self.x.len() == self.y.len(),
            "Expected a monotone sampled axis"
        );
        ensure!(a != b, "Zero interval");
        let (lo, hi) = (a.min(b), a.max(b));
        let (start, end) = if self.x[0] < self.x[1] {
            (lo, hi)
        } else {
            (hi, lo)
        };
        let mut p = vec![(start, self.sample(start)?)];
        p.extend(
            self.x
                .iter()
                .copied()
                .zip(self.y.iter().copied())
                .filter(|(t, _)| *t > lo && *t < hi),
        );
        p.push((end, self.sample(end)?));
        Ok(p)
    }
    pub fn statistics(&self, a: f64, b: f64) -> Result<Statistics> {
        stats(&self.range(a, b)?)
    }
}
impl Measurement {
    pub fn evaluate(&self, source: &str, waves: &[Wave]) -> Outcome {
        let reading = self.read(source, waves).map_err(|e| format!("{e:#}"));
        Outcome {
            name: self.name.clone(),
            source: source.into(),
            kind: self.kind,
            reading,
        }
    }
    fn read(&self, source: &str, waves: &[Wave]) -> Result<Reading> {
        ensure!(!self.name.trim().is_empty(), "Enter a measurement name");
        let find = |name: &str| {
            waves
                .iter()
                .find(|w| w.name == name)
                .with_context(|| format!("Missing waveform {name}"))
        };
        let w = find(source)?;
        ensure!(ordered(&w.x), "Expected a sampled axis");
        let bound = |text: &str, default: f64| {
            if text.trim().is_empty() {
                Ok(default)
            } else {
                number(text)
            }
        };
        let from = bound(&self.from, w.x[0])?;
        let to = bound(&self.to, *w.x.last().unwrap())?;
        ensure!(
            if w.x[0] < w.x[1] {
                to > from
            } else {
                to < from
            },
            "Set From and To in acquisition order"
        );
        let p = w.range(from, to)?;
        let mut unit = w.unit.clone();
        let mut at = None;
        let value = match self.kind {
            Kind::Minimum | Kind::Maximum => {
                let s = stats(&p)?;
                let (x, y) = if self.kind == Kind::Minimum {
                    s.min
                } else {
                    s.max
                };
                at = Some(x);
                y
            }
            Kind::Average => stats(&p)?.average,
            Kind::Rms => stats(&p)?.rms,
            Kind::Integral => {
                ensure!(w.x_unit == "s", "Integrate on a time axis only");
                unit = match w.physical.as_str() {
                    "A" => "C".into(),
                    "W" => "J".into(),
                    "" => "s".into(),
                    _ => format!("{}·s", w.physical),
                };
                stats(&p)?.integral
            }
            Kind::Crossing => {
                unit.clone_from(&w.x_unit);
                crossing(&p, number(&self.level)?, self.falling, None)?
            }
            Kind::Rise | Kind::Fall => {
                unit.clone_from(&w.x_unit);
                let (low, high) = (number(&self.level)?, number(&self.end_level)?);
                ensure!(low < high, "Low level must be below high level");
                let fall = self.kind == Kind::Fall;
                let start = crossing(&p, if fall { high } else { low }, fall, None)?;
                (crossing(&p, if fall { low } else { high }, fall, Some(start))? - start).abs()
            }
            Kind::Delay => {
                let other = find(&self.other)?;
                ensure!(other.x_unit == w.x_unit, "Delay needs compatible X units");
                unit.clone_from(&w.x_unit);
                let first = crossing(&p, number(&self.level)?, self.falling, None)?;
                crossing(
                    &other.range(from, to)?,
                    number(&self.end_level)?,
                    self.other_falling,
                    None,
                )? - first
            }
        };
        ensure!(value.is_finite(), "Measurement overflow");
        Ok(Reading {
            value,
            unit,
            at,
            from,
            to,
            x_unit: w.x_unit.clone(),
        })
    }
}
