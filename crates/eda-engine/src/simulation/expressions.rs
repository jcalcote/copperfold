//! Small expression language shared by passive overrides and chart projections.
//! Operands remain complex until a projection is explicitly requested.
use super::*;
use measurements::{Measurement, Outcome, Wave};

// A bounded expression tree can still produce exponentially long units
// when global definitions reuse earlier results (a*a, b*b, ...).
const MAX_UNIT_BYTES: usize = 128;

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub enabled: bool,
    pub name: String,
    pub x: String,
    pub y: String,
    pub units: String,
    pub plot: u16,
    pub axis: u16,
    pub color: [u8; 3],
    pub measurements: Vec<Measurement>,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            enabled: true,
            name: String::new(),
            x: String::new(),
            y: String::new(),
            units: String::new(),
            plot: 1,
            axis: 1,
            color: [75, 185, 238],
            measurements: vec![],
        }
    }
}
impl Output {
    pub fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            self.y.trim()
        } else {
            self.name.trim()
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Z {
    r: f64,
    i: f64,
}
impl Z {
    fn real(r: f64) -> Self {
        Self { r, i: 0. }
    }
    fn abs(self) -> f64 {
        self.r.hypot(self.i)
    }
    fn checked(self) -> Result<Self> {
        ensure!(
            self.r.is_finite() && self.i.is_finite(),
            "Non-finite expression result"
        );
        Ok(self)
    }
    fn combine(self, op: char, b: Self) -> Result<Self> {
        let (a, j, c, d) = (self.r, self.i, b.r, b.i);
        let (r, i) = match op {
            '+' => (a + c, j + d),
            '-' => (a - c, j - d),
            '*' => (a * c - j * d, a * d + j * c),
            '/' => {
                let m = b.abs();
                ensure!(m > 0. && m.is_finite(), "Undefined division");
                let (u, v) = (c / m, d / m);
                ((a * u + j * v) / m, (j * u - a * v) / m)
            }
            _ => unreachable!(),
        };
        Self { r, i }.checked()
    }
}
#[derive(Debug, Clone)]
struct Value {
    data: Vec<Z>,
    unit: String,
    complex: bool,
}
impl Value {
    fn scalar(v: f64, unit: &str) -> Self {
        Self {
            data: vec![Z::real(v)],
            unit: unit.into(),
            complex: false,
        }
    }
    fn combine(mut self, op: char, b: Self) -> Result<Self> {
        let (u, v) = (self.unit.as_str(), b.unit.as_str());
        self.unit = match (op, u, v) {
            ('+' | '-', _, _) => {
                ensure!(u == v, "Cannot add or subtract {u:?} and {v:?}");
                u.into()
            }
            (_, _, "") => u.into(),
            ('*', "", _) => v.into(),
            ('/', _, _) if u == v => String::new(),
            ('*', "V", "A") | ('*', "A", "V") => "W".into(),
            ('/', "V", "A") => "Ω".into(),
            ('/', "V", "Ω") => "A".into(),
            ('*', "A", "Ω") | ('*', "Ω", "A") => "V".into(),
            _ => {
                let left = if u.is_empty() { "1" } else { u };
                ensure!(
                    left.len() + v.len() + 3 <= MAX_UNIT_BYTES,
                    "Compound unit exceeds {MAX_UNIT_BYTES} bytes"
                );
                format!("({left}{op}{v})")
            }
        };
        self.complex |= b.complex;
        if self.data.len() == 1 {
            self.data.resize(b.data.len(), self.data[0]);
        }
        ensure!(
            b.data.len() == 1 || self.data.len() == b.data.len(),
            "Mismatched sample counts"
        );
        for (i, x) in self.data.iter_mut().enumerate() {
            *x = x.combine(op, b.data[i % b.data.len()])?;
        }
        Ok(self)
    }
    fn project(mut self, f: &str) -> Result<Self> {
        for x in &mut self.data {
            *x = Z::real(match f {
                "mag" | "abs" => x.abs(),
                "phase" => {
                    ensure!(x.abs() > 0., "Undefined phase at zero");
                    x.i.atan2(x.r).to_degrees()
                }
                "db" => {
                    ensure!(x.abs() > 0., "Undefined dB at zero");
                    20. * x.abs().log10()
                }
                "real" => x.r,
                "imag" => x.i,
                _ => bail!("Unsupported function {f}"),
            })
            .checked()?;
        }
        if f == "phase" {
            self.unit = "°".into();
        }
        if f == "db" {
            self.unit = "dB".into();
        }
        self.complex = false;
        Ok(self)
    }
    fn series(self, n: usize) -> Result<(Vec<f64>, String)> {
        let value = if self.complex {
            self.project("mag")?
        } else {
            self
        };
        let mut data: Vec<_> = value.data.into_iter().map(|z| z.r).collect();
        if data.len() == 1 {
            data.resize(n, data[0]);
        }
        ensure!(data.len() == n, "Incorrect sample count");
        Ok((data, value.unit))
    }
}

struct Parser<'a, 'b> {
    rest: &'a str,
    names: &'b Globals,
    plot: Option<&'b Plot>,
    axis: &'b str,
    budget: &'b mut usize,
}
fn parse(
    text: &str,
    names: &Globals,
    plot: Option<&Plot>,
    axis: &str,
    budget: &mut usize,
) -> Result<Value> {
    ensure!(text.len() <= 1024, "Expression exceeds 1024 bytes");
    let text = text.trim();
    let mut p = Parser {
        rest: text
            .strip_prefix('{')
            .and_then(|t| t.strip_suffix('}'))
            .unwrap_or(text),
        names,
        plot,
        axis,
        budget,
    };
    let value = p.expr(0, 0)?;
    ensure!(p.rest.trim().is_empty(), "Unexpected text {}", p.rest);
    Ok(value)
}
impl Parser<'_, '_> {
    fn expr(&mut self, min: u8, depth: u8) -> Result<Value> {
        ensure!(depth < 32, "Expression nesting exceeds 32");
        self.rest = self.rest.trim_start();
        let mut value = self.atom(depth)?;
        loop {
            self.rest = self.rest.trim_start();
            let Some(op) = self.rest.chars().next() else {
                break;
            };
            let prec = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.rest = &self.rest[1..];
            let b = self.expr(prec + 1, depth + 1)?;
            value = value.combine(op, b)?;
        }
        Ok(value)
    }
    fn atom(&mut self, depth: u8) -> Result<Value> {
        *self.budget = self
            .budget
            .checked_sub(self.plot.map_or(1, |p| p.axis.len()))
            .context("Expression work limit exceeded")?;
        let first = self.rest.chars().next().context("Expected an operand")?;
        match first {
            '+' | '-' => {
                self.rest = &self.rest[1..];
                let v = self.expr(3, depth + 1)?;
                return if first == '-' {
                    v.combine('*', Value::scalar(-1., ""))
                } else {
                    Ok(v)
                };
            }
            '0'..='9' | '.' => {
                let mut end = 0;
                for (i, c) in self.rest.char_indices() {
                    if c.is_ascii_alphanumeric()
                        || matches!(c, '.' | 'µ' | 'μ' | 'Ω')
                        || (matches!(c, '+' | '-') && self.rest[..i].ends_with(['E', 'e']))
                    {
                        end = i + c.len_utf8()
                    } else {
                        break;
                    }
                }
                let (number, rest) = self.rest.split_at(end);
                self.rest = rest;
                for (suffix, unit) in [
                    ("Ohm", "Ω"),
                    ("ohm", "Ω"),
                    ("Ω", "Ω"),
                    ("F", "F"),
                    ("H", "H"),
                    ("V", "V"),
                    ("A", "A"),
                    ("Hz", "Hz"),
                    ("s", "s"),
                    ("", ""),
                ] {
                    if let Some(raw) = number.strip_suffix(suffix) {
                        return Ok(Value::scalar(spice::analysis_number(raw)?, unit));
                    }
                }
                unreachable!()
            }
            _ => {}
        }
        let n = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        let name = &self.rest[..n].to_ascii_lowercase();
        self.rest = self.rest[n..].trim_start();
        if let Some(tail) = self.rest.strip_prefix('(') {
            if matches!(name.as_str(), "v" | "i" | "p") {
                let (key, rest) = tail.split_once(')').context("Missing )")?;
                self.rest = rest;
                let p = self
                    .plot
                    .context("Waveforms unavailable in global parameters")?;
                let key = key.trim();
                let label = match name.as_str() {
                    "v" => format!("{key} [V]"),
                    "i" => format!("I({key}) [A]"),
                    _ => format!("P({key}) [W]"),
                };
                let tr = p
                    .traces
                    .iter()
                    .find(|t| t.label == label)
                    .with_context(|| {
                        format!("Missing waveform {label} · enable its probe and run again")
                    })?;
                let complex = p.analysis == Analysis::Ac;
                ensure!(
                    tr.values.len() == p.axis.len()
                        && (!complex || tr.phase_deg.len() == p.axis.len()),
                    "Incomplete trace {label}"
                );
                let data = tr
                    .values
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        if complex {
                            let (s, c) = tr.phase_deg[i].to_radians().sin_cos();
                            Z { r: v * c, i: v * s }
                        } else {
                            Z::real(v)
                        }
                    })
                    .collect();
                return Ok(Value {
                    data,
                    unit: trace_unit(&label).into(),
                    complex,
                });
            }
            self.rest = tail;
            let inner = self.expr(0, depth + 1)?;
            self.rest = self.rest.strip_prefix(')').context("Missing )")?;
            return if name.is_empty() {
                Ok(inner)
            } else {
                inner.project(name)
            };
        }
        ensure!(!name.is_empty(), "Unexpected operand {}", self.rest);
        if let Some((v, u)) = self.names.get(name) {
            ensure!(u.len() <= MAX_UNIT_BYTES, "Global unit too long");
            return Ok(Value::scalar(*v, u));
        }
        if name == "x"
            && let Some(p) = self.plot
        {
            ensure!(!self.axis.is_empty(), "Operating Point has no X axis");
            return Ok(Value {
                data: p.axis.iter().copied().map(Z::real).collect(),
                unit: self.axis.into(),
                complex: false,
            });
        }
        Ok(Value::scalar(
            match name.as_str() {
                "pi" => std::f64::consts::PI,
                "e" => std::f64::consts::E,
                _ => bail!("Unknown name or cycle at {name}"),
            },
            "",
        ))
    }
}
pub fn trace_unit(label: &str) -> &str {
    label
        .rsplit_once(" [")
        .and_then(|(_, s)| s.strip_suffix(']'))
        .unwrap_or("")
}
pub fn token(label: &str) -> String {
    let name = label.rsplit_once(" [").map_or(label, |(n, _)| n);
    if trace_unit(label) == "V" {
        format!("v({name})")
    } else {
        name.to_owned()
    }
}
pub type Globals = BTreeMap<String, (f64, String)>;
pub fn globals(settings: &[spice::Setting]) -> Result<Globals> {
    ensure!(settings.len() <= 64, "Use at most 64 global parameters");
    let mut pending = BTreeMap::new();
    for s in settings {
        let n = s.name.to_ascii_lowercase();
        ensure!(
            !n.is_empty()
                && n.len() <= 64
                && !n.starts_with(|c: char| c.is_ascii_digit())
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Invalid global name {}",
            s.name
        );
        ensure!(
            pending.insert(n, &s.value).is_none(),
            "Duplicate global {}",
            s.name
        );
    }
    let mut values = Globals::new();
    // Reserve named constants until the local definition resolves.
    let mut budget = 200_000;
    while !pending.is_empty() {
        let count = pending.len();
        let mut error = None;
        for (name, text) in pending.clone() {
            let local_constant = text
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .map(str::to_ascii_lowercase)
                .any(|id| matches!(id.as_str(), "pi" | "e") && pending.contains_key(&id));
            if local_constant {
                continue;
            }
            match parse(text, &values, None, "", &mut budget) {
                Ok(v) => {
                    values.insert(name.clone(), (v.data[0].r, v.unit));
                    pending.remove(&name);
                }
                Err(e) => error = Some(e.context(name)),
            }
        }
        if pending.len() == count {
            return Err(error.unwrap_or_else(|| anyhow::anyhow!("Cycle in global constants")));
        }
    }
    Ok(values)
}
pub fn override_value(raw: &str, model: &Model, names: &Globals) -> Result<f64> {
    let unit = match model {
        Model::Resistor => "Ω",
        Model::Capacitor => "F",
        Model::Inductor => "H",
        _ => bail!("Expected a passive model"),
    };
    let v = parse(raw, names, None, "", &mut 2048)?;
    ensure!(
        v.unit.is_empty() || v.unit == unit,
        "Expected {unit}, found {}",
        v.unit
    );
    ensure!(v.data[0].r > 0., "Expected a positive value");
    Ok(v.data[0].r)
}

#[derive(Debug, Serialize, Default)]
pub struct Chart {
    pub waves: Vec<Wave>,
    pub errors: Vec<String>,
    pub measurements: Vec<Outcome>,
}
impl Setup {
    pub fn chart(&self, p: &Plot) -> Chart {
        let mut chart = Chart::default();
        let Some(outputs) = self.outputs.get(&p.analysis) else {
            return chart;
        };
        let mut budget = 32_000_000;

        let configured = globals(&self.advanced.globals);
        let mut units = BTreeMap::new();
        let mut x_units = BTreeMap::new();
        let unit = self.axis_unit(p.analysis);
        if outputs.len() > 64
            || p.axis.len().saturating_mul(outputs.len()) > 4_000_000
            || outputs.iter().map(|o| o.measurements.len()).sum::<usize>() > 128
        {
            chart.errors.push(
                "Use at most 64 expressions, 4 million chart samples and 128 measurements".into(),
            );
            return chart;
        }
        for output in outputs.iter().filter(|o| o.enabled) {
            let name = output.title();
            let mut evaluate = || -> Result<Wave> {
                ensure!(configured.is_ok(), "Check global parameters");
                ensure!(
                    !name.is_empty()
                        && outputs
                            .iter()
                            .filter(|o| o.enabled && o.title() == name)
                            .count()
                            == 1,
                    "Missing or duplicate expression name"
                );
                ensure!(
                    (1..=64).contains(&output.plot) && (1..=64).contains(&output.axis),
                    "Plot and axis range 1–64"
                );
                let mut eval = |expr: &str| {
                    parse(
                        expr,
                        configured.as_ref().unwrap(),
                        Some(p),
                        unit,
                        &mut budget,
                    )?
                    .series(p.axis.len())
                };
                let (y, u) = eval(&output.y)?;
                let (x, x_unit) = if output.x.trim().is_empty() {
                    if p.analysis == Analysis::OperatingPoint {
                        (vec![], String::new())
                    } else {
                        (p.axis.clone(), unit.into())
                    }
                } else {
                    ensure!(
                        p.analysis != Analysis::OperatingPoint,
                        "Operating Point has no X axis"
                    );
                    eval(&output.x)?
                };
                ensure!(
                    x.is_empty() || measurements::ordered(&x),
                    "Repeated or non-monotone X · ambiguous interval"
                );
                ensure!(
                    x.first()
                        .zip(x.last())
                        .is_none_or(|(a, b)| (b - a).is_finite()),
                    "X axis overflow"
                );
                let display = if output.units.trim().is_empty() {
                    &u
                } else {
                    output.units.trim()
                };
                ensure!(
                    x_units.get(&output.plot).is_none_or(|v| v == &x_unit),
                    "Incompatible X units · choose New Plot"
                );
                ensure!(
                    display.len() <= MAX_UNIT_BYTES,
                    "Display unit exceeds {MAX_UNIT_BYTES} bytes"
                );
                let key = (output.plot, output.axis);
                let pair = (u.clone(), display.to_string());
                ensure!(
                    units.get(&key).is_none_or(|v| v == &pair),
                    "Incompatible Y units · choose New Axis"
                );
                units.insert(key, pair);
                x_units.insert(output.plot, x_unit.clone());
                Ok(Wave {
                    name: name.into(),
                    x,
                    y,
                    x_unit,
                    unit: display.into(),
                    physical: u,
                })
            };
            match evaluate() {
                Ok(w) => chart.waves.push(w),
                Err(e) => chart.errors.push(format!("{name} · {e:#}")),
            }
        }
        for output in outputs.iter().filter(|o| o.enabled) {
            for m in output.measurements.iter().filter(|m| m.enabled) {
                chart
                    .measurements
                    .push(m.evaluate(output.title(), &chart.waves));
            }
        }
        chart
    }
}
