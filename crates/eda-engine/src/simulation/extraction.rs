//! Bounded forward-curve extraction. Input strings survive a round trip without
//! unit conversions, including check samples never used by the optimizer.
use super::*;
use spice::{LIMIT, SpiceAsset, analysis_number as number};

pub const MAX_POINTS: usize = 256;
const VT: f64 = 1.380649e-23 * 300.15 / 1.602176634e-19;

#[derive(schemars::JsonSchema, Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub voltage: String,
    pub current: String,
    pub withheld: bool,
}
#[derive(schemars::JsonSchema, Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    pub reference: String,
    pub revision: String,
    pub page_figure: String,
    pub conditions: String,
    pub temperature: String,
    pub volts: String,
    pub amps: String,
    pub points: Vec<Sample>,
}
#[derive(Clone, Debug)]
pub struct Prediction {
    pub voltage: f64,
    pub current: f64,
    pub predicted: f64,
    pub withheld: bool,
    pub extrapolated: bool,
}
#[derive(Clone, Debug)]
pub struct Report {
    pub points: Vec<Prediction>,
    pub range: [f64; 2],
    pub rms_mv: f64,
    pub rms_percent: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Diode {
    pub saturation: f64,
    pub ideality: f64,
    pub resistance: f64,
}
impl Diode {
    pub fn parse([sat, n, r]: &[String; 3]) -> Result<Self> {
        let d = Self {
            saturation: number(sat)?,
            ideality: number(n)?,
            resistance: number(r)?,
        };
        ensure!(
            (1e-30..=1.).contains(&d.saturation)
                && (0.1..=10.).contains(&d.ideality)
                && (0.0..=1e9).contains(&d.resistance),
            "Require IS 1e-30…1 A, N 0.1…10 and RS 0…1G Ω"
        );
        Ok(d)
    }
    pub fn fields(self) -> [String; 3] {
        [self.saturation, self.ideality, self.resistance].map(|v| format!("{v:.10e}"))
    }
    pub fn voltage(self, current: f64) -> f64 {
        self.ideality * VT * (current / self.saturation).ln_1p() + self.resistance * current
    }
}
impl Curve {
    fn scale(&self) -> Result<(f64, f64)> {
        let v = match self.volts.as_str() {
            "V" => 1.,
            "mV" => 1e-3,
            _ => bail!("Choose voltage units V or mV"),
        };
        let i = match self.amps.as_str() {
            "A" => 1.,
            "mA" => 1e-3,
            "µA" | "μA" | "uA" => 1e-6,
            _ => bail!("Choose current units A, mA or µA"),
        };
        Ok((v, i))
    }
    /// Two linear axes. Optional check flag, never infer scales from magnitudes.
    pub fn csv(&self, bytes: &[u8]) -> Result<Vec<Sample>> {
        ensure!(bytes.len() <= LIMIT, "CSV exceeds 256 KiB");
        let (v, i) = self.scale()?;
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(false)
            .trim(csv::Trim::All)
            .from_reader(bytes);
        let mut points = vec![];
        for (j, line) in rdr.records().enumerate() {
            let row = line?;
            ensure!(
                (2..=3).contains(&row.len()),
                "Expected voltage,current[,check]"
            );
            if j == 0 && row[0].parse::<f64>().is_err() {
                let header = Self {
                    volts: match &row[0] {
                        "volts" => "V",
                        s => s,
                    }
                    .into(),
                    amps: row[1].into(),
                    ..Self::default()
                };
                ensure!(
                    header.scale()? == (v, i) && row.get(2).is_none_or(|s| s == "check"),
                    "CSV units differ from selected axes"
                );
                continue;
            }
            ensure!(
                points.len() < MAX_POINTS,
                "Use at most {MAX_POINTS} samples"
            );
            let sample = Sample {
                voltage: row[0].into(),
                current: row[1].into(),
                withheld: match row.get(2) {
                    Some("1" | "true") => true,
                    None | Some("0" | "false" | "") => false,
                    _ => bail!("Use 0 or 1 for check"),
                },
            };
            sample.si(v, i)?;
            points.push(sample);
        }
        ensure!(!points.is_empty(), "No input rows");
        Ok(points)
    }
    fn data(&self) -> Result<Vec<Prediction>> {
        ensure!(
            !self.reference.trim().is_empty() && !self.conditions.trim().is_empty(),
            "Enter a source and test conditions"
        );
        ensure!(
            [
                &self.reference,
                &self.conditions,
                &self.page_figure,
                &self.revision
            ]
            .iter()
            .all(|s| s.len() <= 1024),
            "Source fields limited to 1024 bytes"
        );
        ensure!(
            self.temperature.trim().parse::<f64>().ok() == Some(27.),
            "Enter temperature · only 27 °C supported"
        );
        let (v, i) = self.scale()?;
        ensure!(
            self.points.len() <= MAX_POINTS,
            "Use at most {MAX_POINTS} samples"
        );
        let mut data: Vec<Prediction> = vec![];
        for (j, p) in self.points.iter().enumerate() {
            let (voltage, current) = p
                .si(v, i)
                .with_context(|| format!("Invalid sample {}", j + 1))?;
            for prior in &data {
                ensure!(
                    prior.current != current && prior.voltage != voltage,
                    "Duplicate current or voltage at row {}",
                    j + 1
                );
                if !prior.withheld && !p.withheld {
                    ensure!(
                        (prior.current < current) == (prior.voltage < voltage),
                        "Forward samples must increase together"
                    )
                }
            }
            data.push(Prediction {
                voltage,
                current,
                predicted: 0.,
                withheld: p.withheld,
                extrapolated: false,
            });
        }
        ensure!(
            data.iter().filter(|p| !p.withheld).count() >= 4,
            "Use at least four fit samples"
        );
        Ok(data)
    }
    pub fn evaluate(&self, model: Diode) -> Result<Report> {
        Diode::parse(&model.fields())?;
        let mut points = self.data()?;
        let mut lo = f64::INFINITY;
        let mut hi: f64 = 0.;
        let (mut mv, mut pct, mut n) = (0., 0., 0.);
        for p in &mut points {
            p.predicted = model.voltage(p.current);
            if !p.withheld {
                hi = hi.max(p.current);
                lo = lo.min(p.current);
                let delta = p.predicted - p.voltage;
                mv += delta * delta;
                pct += (delta / p.voltage).powi(2);
                n += 1.;
            }
        }
        for p in &mut points {
            p.extrapolated = !(lo..=hi).contains(&p.current)
        }
        Ok(Report {
            points,
            range: [lo, hi],
            rms_mv: 1000. * (mv / n).sqrt(),
            rms_percent: 100. * (pct / n).sqrt(),
        })
    }
    pub fn fit(&self) -> Result<Diode> {
        let mut data = self.data()?;
        data.retain(|p| !p.withheld);
        data.sort_by(|a, b| a.current.total_cmp(&b.current));
        ensure!(
            data.last().unwrap().current / data[0].current >= 10.,
            "Poor conditioning · span at least a decade of current"
        );
        // Profile out N and RS by constrained least squares for each log(IS).
        // Bracket before refinement because conditioning worsens at large IS.
        let trial = |log: f64| {
            let saturation = 10f64.powf(log);
            let (mut xx, mut xy, mut yy, mut xv, mut yv) = (0., 0., 0., 0., 0.);
            for p in &data {
                let y = p.current;
                let x = VT * (y / saturation).ln_1p();
                xx += x * x;
                xy += x * y;
                yy += y * y;
                xv += x * p.voltage;
                yv += y * p.voltage;
            }
            let det = xx * yy - xy * xy;
            let resistance = ((xx * yv - xy * xv) / det).max(0.);
            let ideality = (xv - resistance * xy) / xx;
            let d = Diode {
                saturation,
                ideality,
                resistance,
            };
            let error = if det > 1e-9 * xx * yy && ideality > 0. {
                data.iter()
                    .map(|p| (d.voltage(p.current) - p.voltage).powi(2))
                    .sum()
            } else {
                f64::INFINITY
            };
            (error, d)
        };
        let x = (-300..=0)
            .map(|j| j as f64 / 10.)
            .min_by(|a, b| trial(*a).0.total_cmp(&trial(*b).0))
            .unwrap();
        let (mut a, mut b) = (x - 0.1, x + 0.1);
        for _ in 0..80 {
            let delta = (b - a) / 3.;
            if trial(a + delta).0 < trial(b - delta).0 {
                b -= delta
            } else {
                a += delta
            }
        }
        let (error, d) = trial((a + b) / 2.);
        ensure!(
            error.is_finite() && d.saturation < data[0].current,
            "Poorly constrained IS · use forward conduction data"
        );
        // Test independence of the three normalized sensitivity columns.
        let mut cols: Vec<Vec<f64>> = vec![];
        for k in 0..3 {
            let mut col: Vec<_> = data
                .iter()
                .map(|p| match k {
                    0 => p.current / (d.saturation + p.current),
                    1 => (p.current / d.saturation).ln_1p(),
                    _ => p.current,
                })
                .collect();
            let norm = |c: &[f64]| c.iter().map(|v| v * v).sum::<f64>().sqrt();
            let size = norm(&col);
            for prior in &cols {
                let dot = prior.iter().zip(&col).map(|(x, y)| x * y).sum::<f64>();
                for (x, y) in col.iter_mut().zip(prior) {
                    *x -= dot * y
                }
            }
            let len = norm(&col);
            ensure!(
                len > 1e-4 * size,
                "Ill-conditioned samples · add intermediate points"
            );
            for x in &mut col {
                *x /= len
            }
            cols.push(col);
        }
        Diode::parse(&d.fields())
    }
}
impl Sample {
    fn si(&self, v: f64, i: f64) -> Result<(f64, f64)> {
        let parse = |s: &str| -> Result<f64> {
            ensure!(s.len() <= 48, "Sample too long");
            s.trim()
                .parse()
                .context("Use decimal values with the selected units")
        };
        let (v, i) = (parse(&self.voltage)? * v, parse(&self.current)? * i);
        ensure!(
            (1e-9..=100.).contains(&v) && (1e-18..=100.).contains(&i),
            "Use positive forward samples in range 1 nV…100 V and 1e-18…100 A"
        );
        Ok((v, i))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Family {
    Switch([String; 4]),
    Forward { curve: Curve, adjusted: [String; 3] },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub name: String,
    pub description: String,
    pub family: Family,
}
const TAG: &str = "* Copperfold extraction v1 ";
impl Recipe {
    pub fn check_name(&self) -> Result<()> {
        ensure!(
            self.name.len() <= 96
                && self.name.starts_with(|c: char| c.is_ascii_alphabetic())
                && self
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
            "Start model name with a letter, then letters, numbers, _ or -"
        );
        ensure!(
            self.description.len() <= 1024 && !self.description.contains(['\n', '\r']),
            "Use a short single-line description"
        );
        Ok(())
    }
    pub fn source(&self) -> Result<String> {
        self.check_name()?;
        let line = match &self.family {
            Family::Switch(fields) => {
                let mut v = [0., 0., 1., 1e12];
                for (n, s) in fields.iter().enumerate() {
                    if !s.trim().is_empty() {
                        v[n] = number(s)?
                    }
                }
                let [vt, vh, on, off] = v;
                ensure!(
                    vh >= 0. && on > 0. && off > on,
                    "Require VH ≥ 0 and 0 < RON < ROFF"
                );
                format!("SW(VT={vt:e} VH={vh:e} RON={on:e} ROFF={off:e})")
            }
            Family::Forward { curve, adjusted } => {
                curve.fit()?;
                let d = Diode::parse(adjusted)?;
                format!(
                    "D(IS={:e} N={:e} RS={:e})",
                    d.saturation, d.ideality, d.resistance
                )
            }
        };
        let src = format!(
            "* {}\n.model {} {}\n{TAG}{}\n",
            self.description,
            self.name,
            line,
            serde_json::to_string(self)?
        );
        ensure!(src.len() <= LIMIT, "Model exceeds 256 KiB");
        Ok(src)
    }
    pub fn reopen(asset: &SpiceAsset) -> Result<Self> {
        spice::definition(asset)?;
        let row = asset
            .contents
            .lines()
            .find_map(|l| l.strip_prefix(TAG))
            .context("No wizard evidence")?;
        let recipe: Self = serde_json::from_str(row)?;
        ensure!(
            recipe.source()? == asset.contents
                && recipe.name.eq_ignore_ascii_case(&asset.definition),
            "Source edited · fit invalidated"
        );
        Ok(recipe)
    }
    pub fn preview(&self, text: &str) -> Result<SpiceAsset> {
        self.check_name()?;
        let source = if self.source()?.trim() == text.trim() {
            self.source()?
        } else {
            text.lines()
                .filter(|s| !s.trim_start().starts_with(TAG))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut defs = spice::discover(&format!("{}.mdl", self.name), &source)?;
        ensure!(defs.len() == 1, "Preview one definition only");
        let asset = defs.remove(0);
        let d = spice::definition(&asset)?;
        ensure!(
            asset.definition.eq_ignore_ascii_case(&self.name)
                && d.kind()
                    == match self.family {
                        Family::Switch(_) => "SW",
                        _ => "D",
                    },
            "Name or type changed · return to model selection"
        );
        if d.kind() == "SW" {
            let get = |name: &str, default: f64| {
                d.parameters
                    .iter()
                    .find(|p| p.name == name)
                    .map_or(default, |p| p.value)
            };
            ensure!(
                get("VH", 0.) >= 0. && get("RON", 1.) > 0. && get("ROFF", 1e12) > get("RON", 1.),
                "Require VH ≥ 0 and 0 < RON < ROFF"
            );
        }
        Ok(asset)
    }
}
