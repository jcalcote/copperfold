//! Setup-owned generators. Only numeric declarations reach the solver.
//! Legacy pulse, sine and pattern fields retain their original file meaning.
use super::*;
use std::{f64::consts::TAU, io::Read};

#[derive(schemars::JsonSchema, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Family {
    #[default]
    Basic,
    Exponential,
    Fm,
    Pwl,
    File,
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Parameters {
    pub family: Family,
    pub ac_phase: f64,
    pub offset: Option<f64>,
    pub delay: f64,
    pub phase: f64,
    pub damping: f64,
    pub rise: Option<f64>,
    pub fall: Option<f64>,
    pub width: Option<f64>,
    pub fall_delay: f64,
    pub modulation_hz: f64,
    pub index: f64,
    pub points: Vec<[f64; 2]>,
    pub path: String,
}
impl Default for Parameters {
    fn default() -> Self {
        Self {
            family: Family::Basic,
            ac_phase: 0.,
            offset: None,
            delay: 0.,
            phase: 0.,
            damping: 0.,
            rise: None,
            fall: None,
            width: None,
            fall_delay: 0.005,
            modulation_hz: 50.,
            index: 1.,
            points: vec![],
            path: String::new(),
        }
    }
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Control {
    Voltage([String; 2]),
    Current(String),
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub id: Id,
    pub at: Point,
    pub pin: Option<String>,
    // Original wire vertices allow unambiguous whole-wire translations.
    pub vertices: Vec<Point>,
}
#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Drive {
    pub designator: String,
    pub stimulus: String,
    pub anchors: [Option<Anchor>; 2],
    pub offset: Point,
    pub turns: u8,
    pub mirror: bool,
    pub control: Option<Control>,
    pub gain: f64,
}
impl Default for Drive {
    fn default() -> Self {
        Self {
            designator: String::new(),
            stimulus: String::new(),
            anchors: [None, None],
            offset: Point::default(),
            turns: 0,
            mirror: false,
            control: None,
            gain: 1.,
        }
    }
}
impl Targets {
    pub fn drive_anchor(&self, id: Id, at: Point, pin: Option<String>) -> Anchor {
        Anchor {
            id,
            at,
            pin,
            vertices: self.vertices.get(&id).cloned().unwrap_or_default(),
        }
    }
    pub fn resolve_drive(&self, a: &Anchor) -> Option<(Point, &str)> {
        if let Some(pin) = &a.pin {
            let mut pins = self.pins.get(&a.id)?.iter().filter(|(_, p, _)| p == pin);
            let (at, _, net) = pins.next()?;
            return pins.next().is_none().then_some((*at, net));
        }
        let net = self.wires.get(&a.id)?;
        let vertices = self.vertices.get(&a.id)?;
        let at =
            if a.vertices.len() == vertices.len() && !vertices.is_empty() {
                let dx = vertices[0].x.checked_sub(a.vertices[0].x)?;
                let dy = vertices[0].y.checked_sub(a.vertices[0].y)?;
                if vertices.iter().zip(&a.vertices).all(|(p, q)| {
                    p.x.checked_sub(q.x) == Some(dx) && p.y.checked_sub(q.y) == Some(dy)
                }) {
                    Point::new(a.at.x.checked_add(dx)?, a.at.y.checked_add(dy)?)
                } else {
                    a.at
                }
            } else {
                a.at
            };
        self.voltage_at(net, a.id, at).then_some((at, net))
    }
}

pub fn snapshot(path: &Path) -> Result<String> {
    let file = fs::File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
    ensure!(file.metadata()?.is_file(), "Choose a regular file");
    let mut text = String::new();
    file.take(131073)
        .read_to_string(&mut text)
        .context("Expected UTF-8")?;
    ensure!(text.len() <= 131072, "Maximum file size 128 KiB");
    Ok(text)
}
pub fn table(text: &str) -> Result<Vec<[f64; 2]>> {
    let mut rows = vec![];
    for (k, line) in text.lines().enumerate() {
        let row = line
            .split_once(',')
            .context("Expected seconds,value on each line")?;
        let number = |s: &str| {
            s.trim()
                .parse::<f64>()
                .with_context(|| format!("Row {} · expected seconds,value", k + 1))
        };
        rows.push([number(row.0)?, number(row.1)?]);
        ensure!(rows.len() <= 1024, "Use at most 1024 rows");
    }
    check_table(&rows)?;
    Ok(rows)
}
fn check_table(rows: &[[f64; 2]]) -> Result<()> {
    ensure!(
        (2..=1024).contains(&rows.len()),
        "Use 2–1024 time,value rows"
    );
    let mut prev = -1.;
    for (i, &[t, y]) in rows.iter().enumerate() {
        ensure!(
            t >= 0. && t > prev && t <= 1e15 && y.abs() <= 1e30,
            "Row {} · use increasing nonnegative seconds (≤1e15) and finite levels (±1e30)",
            i + 1
        );
        prev = t;
    }
    Ok(())
}

impl Source {
    pub fn name(&self, i: usize) -> String {
        if self.drive.designator.is_empty() {
            format!("{}{}", self.prefix(), i + 1)
        } else {
            self.drive.designator.clone()
        }
    }
    pub fn prefix(&self) -> &'static str {
        match (&self.drive.control, self.current) {
            (None, false) => "V",
            (None, true) => "I",
            (Some(Control::Voltage(_)), false) => "E",
            (Some(Control::Voltage(_)), true) => "G",
            (Some(Control::Current(_)), false) => "H",
            (Some(Control::Current(_)), true) => "F",
        }
    }
    pub fn signal(&self) -> Self {
        Self {
            drive: Drive::default(),
            positive: String::new(),
            negative: String::new(),
            enabled: true,
            ..self.clone()
        }
    }
    pub fn assign(&mut self, signal: &Self, name: &str) -> Result<()> {
        ensure!(
            self.current == signal.current
                && self.drive.control.is_none()
                && signal.drive.control.is_none(),
            "Stimulus units must agree · only independent sources can share"
        );
        *self = Self {
            drive: self.drive.clone(),
            positive: self.positive.clone(),
            negative: self.negative.clone(),
            enabled: self.enabled,
            ..signal.clone()
        };
        self.drive.stimulus = name.into();
        Ok(())
    }
    pub fn dc_only(&self) -> bool {
        self.drive.control.is_none()
            && !self.pulse
            && !self.sine
            && self.pattern.is_empty()
            && self.params.family == Family::Basic
    }
    pub fn edges(&self) -> (f64, f64, f64) {
        let p = &self.params;
        (
            p.rise.unwrap_or(self.period / 1000.),
            p.fall.unwrap_or(self.period / 1000.),
            p.width.unwrap_or(self.period / 2.),
        )
    }
    pub fn pulse_start(&self) -> f64 {
        self.params.delay + self.params.phase / 360. * self.period
    }
    pub fn declaration(&self) -> Result<String> {
        let p = &self.params;
        let (dc, ac, h, t) = (self.dc, self.ac, self.high, self.period);
        ensure!(t.is_finite(), "Invalid period · check frequency");
        ensure!(
            dc.abs() <= 1e30
                && h.abs() <= 1e30
                && (0.0..=1e30).contains(&ac)
                && p.ac_phase.abs() <= 1e9,
            "Check DC and peak (±1e30), AC magnitude (0–1e30) and phase (±1e9°)"
        );
        ensure!(
            u8::from(self.pulse)
                + u8::from(self.sine)
                + u8::from(!self.pattern.is_empty())
                + u8::from(p.family != Family::Basic)
                <= 1,
            "Choose one waveform"
        );
        let offset = p.offset.unwrap_or(dc);
        ensure!(offset.abs() <= 1e30, "Offset must be within ±1e30");
        let mut line = format!("DC {dc:e} AC {ac:e} {:e}", p.ac_phase);
        let (rise, fall, width) = self.edges();
        let (delay, phase) = (p.delay, p.phase);
        if self.pulse || self.sine || !self.pattern.is_empty() || p.family == Family::Fm {
            ensure!(
                (1e-18..=1e15).contains(&t),
                "Period must be 1e-18 to 1e15 seconds"
            );
        }
        ensure!(
            (0.0..=1e15).contains(&delay),
            "Delay must be 0 to 1e15 seconds"
        );
        if self.pulse || p.family == Family::Exponential {
            ensure!(
                [rise, fall].iter().all(|v| (1e-21..=1e15).contains(v)),
                "Rise and fall must be positive (1e-21 to 1e15 s)"
            );
        }
        if self.pulse {
            ensure!(
                (0.0..360.).contains(&phase) && width > 0. && rise + width + fall <= t,
                "Use phase 0 to <360°, positive width and fit both edges within a period"
            );
            let start = self.pulse_start();
            ensure!(
                start + rise.min(fall).min(width) > start,
                "Delay too large to resolve pulse edges"
            );
            line += &format!(" PULSE({dc:e} {h:e} {start:e} {rise:e} {fall:e} {width:e} {t:e})");
        } else if self.sine {
            ensure!(
                phase.abs() <= 1e9 && (0.0..=1e30).contains(&p.damping),
                "Check sine phase (±1e9°) and damping (0–1e30)"
            );
            line += &format!(
                " SIN({offset:e} {h:e} {:e} {delay:e} {:e} {phase:e})",
                t.recip(),
                p.damping
            );
        } else if !self.pattern.is_empty() {
            ensure!(
                self.pattern.len() <= 256 && self.pattern.bytes().all(|b| matches!(b, b'0' | b'1')),
                "Use 1–256 binary digits · X/Z unsupported"
            );
            line += " PWL(";
            for (k, bit) in self.pattern.bytes().enumerate() {
                let value = if bit == b'1' { h } else { dc };
                let start = t * k as f64;
                line += &format!(" {start:e} {value:e} {:e} {value:e}", start + t * 0.999);
            }
            line += ")";
        } else {
            match p.family {
                Family::Basic => {}
                Family::Exponential => {
                    ensure!(
                        p.fall_delay > delay && p.fall_delay <= 1e15,
                        "Fall delay must follow rise delay (≤1e15 s)"
                    );
                    line += &format!(
                        " EXP({dc:e} {h:e} {delay:e} {rise:e} {:e} {fall:e})",
                        p.fall_delay
                    );
                }
                Family::Fm => {
                    ensure!(
                        (1e-15..=1e18).contains(&p.modulation_hz)
                            && p.index > 0.
                            && p.index <= t.recip() / p.modulation_hz,
                        "Check modulation frequency (1e-15 to 1e18 Hz) and positive index ≤ carrier / modulation frequency"
                    );
                    line += &format!(
                        " SFFM({offset:e} {h:e} {:e} {:e} {:e})",
                        t.recip(),
                        p.index,
                        p.modulation_hz
                    );
                }
                Family::Pwl | Family::File => {
                    ensure!(
                        p.family != Family::File || !p.path.trim().is_empty(),
                        "Import a CSV snapshot first"
                    );
                    check_table(&p.points)?;
                    line += " PWL(";
                    for [x, y] in &p.points {
                        line += &format!(" {x:e} {y:e}")
                    }
                    line += ")";
                }
            }
        }
        Ok(line)
    }

    /// Transient value after validating the declaration.
    pub fn sample(&self, t: f64) -> f64 {
        let (d, h, q, p) = (self.dc, self.high, self.period, &self.params);
        let (r, f, w) = self.edges();
        if self.pulse {
            let x = (t - self.pulse_start()).max(0.) % q;
            return d + (h - d) * (x / r).min(1.).min(((r + w + f - x) / f).max(0.));
        }
        if self.sine {
            let x = (t - p.delay).max(0.);
            return p.offset.unwrap_or(d)
                + h * (-x * p.damping).exp() * (TAU * x / q + p.phase.to_radians()).sin();
        }
        if !self.pattern.is_empty() {
            let k = (t / q).floor() as usize;
            let level = |i: usize| {
                if self.pattern.as_bytes()[i.min(self.pattern.len() - 1)] == b'1' {
                    h
                } else {
                    d
                }
            };
            return level(k)
                + (level(k.saturating_add(1)) - level(k))
                    * ((t / q - k as f64 - 0.999) * 1000.).clamp(0., 1.);
        }
        match p.family {
            Family::Basic => d,
            Family::Exponential => {
                d + (h - d)
                    * ((-(t - p.fall_delay).max(0.) / f).exp() - (-(t - p.delay).max(0.) / r).exp())
            }
            Family::Fm => {
                p.offset.unwrap_or(d)
                    + h * (TAU * t / q + p.index * (TAU * t * p.modulation_hz).sin()).sin()
            }
            Family::Pwl | Family::File => {
                let k = p.points.partition_point(|[x, _]| *x < t);
                if k == 0 {
                    return p.points.first().map_or(d, |v| v[1]);
                }
                let [a, b] = p.points[k - 1];
                if let Some(&[x, y]) = p.points.get(k) {
                    b + (y - b) * ((t - a) / (x - a))
                } else {
                    b
                }
            }
        }
    }
}

impl Setup {
    pub fn pin_names(&mut self) {
        for (i, s) in self.sources.iter_mut().enumerate() {
            s.drive.designator = s.name(i)
        }
    }
    pub fn check_drives(&self) -> Result<()> {
        let mut names = BTreeSet::new();
        let valid = |n: &str| {
            !n.is_empty() && n.len() <= 64 && n.trim() == n && !n.contains(char::is_control)
        };
        for (name, s) in &self.stimuli {
            ensure!(
                valid(name)
                    && !name.eq_ignore_ascii_case("none")
                    && names.insert(name.to_lowercase()),
                "Choose a unique stimulus name (1–64 bytes, excluding NONE)"
            );
            ensure!(s == &s.signal(), "Expected a waveform only for {name}");
            s.declaration()?;
        }
        names.clear();
        for (i, s) in self.sources.iter().enumerate() {
            let n = s.name(i);
            ensure!(
                valid(&n) && names.insert(n.to_lowercase()),
                "Choose unique source designators (1–64 bytes) · {n}"
            );
            let drive = &s.drive;
            if !drive.stimulus.is_empty() {
                ensure!(
                    drive.control.is_none()
                        && self.stimuli.get(&drive.stimulus) == Some(&s.signal()),
                    "{n} · missing or incompatible stimulus · detach or assign again"
                );
            }
            if let Some(c) = &drive.control {
                ensure!(drive.gain.abs() <= 1e30, "{n} · check gain (±1e30)");
                match c {
                    Control::Voltage([a, b]) => {
                        ensure!(
                            !a.is_empty() && !b.is_empty() && a != b,
                            "{n} · choose distinct control nets"
                        );
                        ensure!(
                            !((a == &s.positive && b == &s.negative)
                                || (a == &s.negative && b == &s.positive)),
                            "{n} · a source cannot sense its own output pair · choose other control nets"
                        );
                    }
                    Control::Current(v) => ensure!(
                        self.controller(v).is_some(),
                        "{n} · select an enabled independent voltage source"
                    ),
                }
            } else if s.enabled {
                s.declaration().with_context(|| format!("{n} stimulus"))?;
            }
        }
        Ok(())
    }
    pub fn controller(&self, name: &str) -> Option<usize> {
        self.sources
            .iter()
            .enumerate()
            .find(|(i, s)| {
                s.name(*i) == name && s.enabled && !s.current && s.drive.control.is_none()
            })
            .map(|(i, _)| i)
    }
}
