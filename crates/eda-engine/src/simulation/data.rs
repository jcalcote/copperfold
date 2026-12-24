//! Project-owned Simulation Data. Immutable acquisition records are distinct
//! from presentation, so editing expressions and deleting waves never alters
//! the samples. Re-evaluation uses the captured settings only, never a solver.
use super::*;
use expressions::{Output, token, trace_unit};
use measurements::Wave;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    sync::Arc,
};
pub mod exchange;
mod integrity;

pub const MAX_BYTES: u64 = 256 * 1024 * 1024;
const MAX_SAMPLES: usize = 8_000_000;
pub fn digest(value: &impl Serialize) -> Result<String> {
    let mut h = Sha256::new();
    serde_json::to_writer(&mut h, value)?;
    Ok(format!("{:x}", h.finalize()))
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub project: String,
    pub design: String,
    pub date: String,
    pub solver: String,
    pub setup: Setup,
    pub catalog: Catalog,
    pub decks: Vec<String>,
    pub expected: usize,
    pub failure: Option<String>,
    pub passes: Vec<Plot>,
}
impl Capture {
    pub fn analysis(&self) -> Analysis {
        self.setup.analysis
    }
    pub fn prefix(&self) -> &'static str {
        let s = &self.setup;
        if s.variation.temperature || s.sweep.as_ref().is_some_and(|w| w.target == "Temperature") {
            "t"
        } else if s.variation.monte_carlo || s.sweep.as_ref().is_some_and(|w| w.monte_carlo) {
            "m"
        } else {
            "p"
        }
    }
    pub fn status(&self) -> String {
        if let Some(e) = &self.failure {
            format!(
                "Partial · {}/{} · missing {}–{} · {e}",
                self.passes.len(),
                self.expected,
                self.passes.len() + 1,
                self.expected
            )
        } else {
            format!("Complete · {} pass(es)", self.expected)
        }
    }
    fn check(&self) -> Result<usize> {
        let a = self.analysis();
        ensure!(
            !self.project.is_empty() && !self.solver.is_empty() && !self.date.is_empty(),
            "Missing capture metadata"
        );
        ensure!(
            (1..=if a == Analysis::DcSweep { 128 } else { 64 }).contains(&self.expected)
                && (1..=self.expected).contains(&self.passes.len())
                && self.failure.is_some() == (self.passes.len() < self.expected),
            "Invalid pass count or completion"
        );
        ensure!(
            self.decks.len() <= 256
                && self.decks.iter().map(String::len).sum::<usize>() <= 16 * 1024 * 1024,
            "Excessive deck size"
        );
        ensure!(
            self.design.is_empty()
                || (self.design.len() == 64 && self.design.bytes().all(|b| b.is_ascii_hexdigit())),
            "Invalid design identity"
        );
        let mut samples = 0;
        for p in &self.passes {
            ensure!(
                p.more.is_empty() && p.analysis == a && !p.axis.is_empty(),
                "Unexpected analysis or missing samples"
            );
            ensure!(
                if a == Analysis::OperatingPoint {
                    p.axis == [0.]
                } else {
                    measurements::ordered(&p.axis)
                },
                "Invalid acquisition axis"
            );
            ensure!(
                a != Analysis::Ac || p.axis[0] > 0.,
                "Expected positive frequency"
            );
            ensure!(
                p.axis
                    .iter()
                    .chain(p.varied.values())
                    .all(|v| v.is_finite()),
                "Invalid samples or parameters"
            );
            let mut labels = BTreeSet::new();
            for t in &p.traces {
                ensure!(
                    !t.label.is_empty()
                        && labels.insert(&t.label)
                        && t.values.iter().chain(&t.phase_deg).all(|v| v.is_finite())
                        && t.values.len() == p.axis.len()
                        && t.phase_deg.len() == if a == Analysis::Ac { p.axis.len() } else { 0 },
                    "Duplicate or incomplete trace"
                );
            }
            ensure!(
                p.readings.iter().all(|r| labels.contains(&r.trace))
                    && p.comparisons
                        .iter()
                        .all(|r| labels.contains(&r.check.trace)),
                "Unknown check trace"
            );
            ensure!(
                self.decks.len()
                    == self.expected
                        * if a == Analysis::DcSweep {
                            p.axis.len()
                        } else {
                            1
                        },
                "Missing acquisition inputs"
            );
            samples += p.axis.len() * p.traces.len().max(1);
        }
        self.check_inputs()?;
        Ok(samples)
    }
    pub fn raw(&self, pass: usize, index: usize) -> Result<Series> {
        let p = self.passes.get(pass).context("Missing pass")?;
        let t = p.traces.get(index).context("Missing waveform")?;
        let unit = trace_unit(&t.label);
        Ok(Series {
            analysis: Some(p.analysis),
            pass: format!("{}{}", self.prefix(), pass + 1),
            varied: p.varied.clone(),
            phase: t.phase_deg.clone(),
            wave: Wave {
                name: t.label.clone(),
                x: p.axis.clone(),
                y: t.values.clone(),
                x_unit: self.setup.axis_unit(p.analysis).into(),
                unit: unit.into(),
                physical: unit.into(),
            },
        })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    /// Third-party XY tables have no implied analysis.
    pub analysis: Option<Analysis>,
    pub pass: String,
    pub varied: BTreeMap<String, f64>,
    pub phase: Vec<f64>,
    pub wave: Wave,
}
impl Series {
    pub fn check(&self) -> Result<()> {
        let w = &self.wave;
        ensure!(
            !w.name.trim().is_empty()
                && !self.pass.trim().is_empty()
                && !w.y.is_empty()
                && w.x.len() == w.y.len()
                && (w.x.len() == 1 || measurements::ordered(&w.x))
                && (self.phase.is_empty() || self.phase.len() == w.y.len()),
            "Missing name, ragged samples, phase or non-monotone X"
        );
        ensure!(
            w.x.iter()
                .chain(&w.y)
                .chain(&self.phase)
                .chain(self.varied.values())
                .all(|v| v.is_finite())
                && (w.x[w.x.len() - 1] - w.x[0]).is_finite(),
            "Nonfinite waveform"
        );
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Raw(usize, usize),
    Expression(usize),
    Imported(usize),
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub source: Source,
    pub output: Output,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub line: usize,
    pub x: f64,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub selected: BTreeSet<usize>,
    pub active: u16,
    pub cursors: [Option<Cursor>; 2],
    pub zoom: BTreeMap<u16, [f64; 4]>,
    pub plots: Vec<u16>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    pub title: String,
    pub description: String,
    pub locked: bool,
    pub edited: bool,
    pub run: Arc<Capture>,
    pub imports: Vec<Arc<Series>>,
    pub lines: Vec<Line>,
    pub view: View,
    pub errors: Vec<String>,
}
impl Chart {
    pub fn new(run: Capture) -> Self {
        let a = run.analysis();
        let mut chart = Self {
            title: a.title().into(),
            description: String::new(),
            locked: false,
            edited: false,
            run: Arc::new(run),
            imports: vec![],
            lines: vec![],
            view: View::default(),
            errors: vec![],
        };
        let s = &chart.run.setup;
        let mut count = 0;
        for (i, p) in chart.run.passes.iter().enumerate() {
            let start = chart.lines.len();
            let outputs = s.outputs.get(&a).map_or(&[][..], |v| v.as_slice());
            count += outputs.len() * p.axis.len();
            if count <= 4_000_000 {
                let evaluated = s.chart(p);
                chart.errors.extend(evaluated.errors);
                for w in evaluated.waves {
                    if let Some(row) = outputs.iter().find(|o| o.enabled && o.title() == w.name) {
                        chart.lines.push(Line {
                            source: p
                                .traces
                                .iter()
                                .position(|t| row.x.is_empty() && row.y == token(&t.label))
                                .map_or(Source::Expression(i), |k| Source::Raw(i, k)),
                            output: row.clone(),
                        });
                    }
                }
            } else {
                chart
                    .errors
                    .push("Expression sample limit · inspect raw sources".into())
            }
            let show_all = chart.lines.len() == start;
            let mut plot = outputs
                .iter()
                .filter(|o| o.enabled)
                .map(|o| o.plot)
                .max()
                .unwrap_or(0);
            for (k, t) in p.traces.iter().enumerate() {
                if chart.lines[start..]
                    .iter()
                    .any(|l| l.output.title() == t.label)
                {
                    continue;
                }
                if (s.waveforms.contains(&t.label) || (s.waveforms.is_empty() && show_all))
                    && plot < 64
                {
                    plot += 1;
                    chart.lines.push(Line::raw(i, k, &t.label, plot));
                }
            }
        }
        chart.sync();
        chart
    }
    pub fn sync(&mut self) {
        let plots = self
            .lines
            .iter()
            .map(|l| l.output.plot)
            .collect::<BTreeSet<_>>();
        self.view.plots.retain(|p| plots.contains(p));
        for p in &plots {
            if !self.view.plots.contains(p) {
                self.view.plots.push(*p)
            }
        }
        if !plots.contains(&self.view.active) {
            self.view.active = self.view.plots.first().copied().unwrap_or(0)
        }
        self.view.zoom.retain(|p, _| plots.contains(p));
    }
    pub fn remove(&mut self, indices: &BTreeSet<usize>) {
        let mut i = 0;
        self.lines.retain(|_| {
            i += 1;
            !indices.contains(&(i - 1))
        });
        for slot in &mut self.view.cursors {
            if let Some(c) = slot {
                if indices.contains(&c.line) {
                    *slot = None
                } else {
                    c.line -= indices.range(..c.line).count()
                }
            }
        }
        self.view.selected.clear();
        self.sync();
    }
    pub fn project(&self, line: &Line) -> Result<Series> {
        let o = &line.output;
        let mut series = match line.source {
            Source::Raw(i, k) => {
                let data = self.run.raw(i, k)?;
                ensure!(
                    o.y == token(&data.wave.name) && o.x.is_empty(),
                    "Invalid raw source"
                );
                data
            }
            Source::Imported(i) => self
                .imports
                .get(i)
                .context("Missing imported source")?
                .as_ref()
                .clone(),
            Source::Expression(i) => {
                let p = self.run.passes.get(i).context("Missing pass")?;
                let mut setup = Setup {
                    dc: self.run.setup.dc.clone(),
                    parts: if p.analysis == Analysis::DcSweep {
                        self.run.setup.parts.clone()
                    } else {
                        vec![]
                    },
                    sources: if p.analysis == Analysis::DcSweep {
                        self.run.setup.sources.clone()
                    } else {
                        vec![]
                    },
                    ..Default::default()
                };
                setup
                    .advanced
                    .globals
                    .clone_from(&self.run.setup.advanced.globals);
                setup.outputs.insert(p.analysis, vec![o.clone()]);
                let mut chart = setup.chart(p);
                ensure!(chart.errors.is_empty(), "{}", chart.errors.join(" · "));
                let mut wave = chart.waves.pop().context("Missing expression")?;
                if wave.x.is_empty() {
                    wave.x.push(0.)
                }
                Series {
                    analysis: Some(p.analysis),
                    pass: format!("{}{}", self.run.prefix(), i + 1),
                    varied: p.varied.clone(),
                    wave,
                    phase: vec![],
                }
            }
        };
        series.wave.name = o.title().to_string();
        if !o.units.trim().is_empty() {
            series.wave.unit = o.units.trim().into()
        }
        series.check()?;
        Ok(series)
    }
    pub fn render(&self) -> Result<Vec<Series>> {
        ensure!(self.lines.len() <= 4096, "Too many plotted waves");
        let mut samples = 0;
        let mut axes = BTreeMap::new();
        let mut x = BTreeMap::new();
        let mut result = Vec::new();
        let mut names = BTreeSet::new();
        for line in &self.lines {
            let o = &line.output;
            ensure!(
                o.enabled
                    && (1..=64).contains(&o.plot)
                    && (1..=64).contains(&o.axis)
                    && o.measurements.len() <= 128,
                "Invalid plot, axis or measurement count"
            );
            if let Source::Raw(i, _) | Source::Expression(i) = line.source {
                ensure!(
                    names.insert((i, o.title().trim())),
                    "Duplicate waveform name {} in pass {} · enter a unique name",
                    o.title(),
                    i + 1
                );
            }
            let data = self.project(line)?;
            samples += data.wave.x.len();
            ensure!(samples <= MAX_SAMPLES * 2, "Too many displayed samples");
            let w = &data.wave;
            ensure!(
                x.insert(o.plot, w.x_unit.clone())
                    .is_none_or(|u| u == w.x_unit),
                "Incompatible X units · choose New Plot"
            );
            let pair = (w.physical.clone(), w.unit.clone());
            ensure!(
                axes.insert((o.plot, o.axis), pair.clone())
                    .is_none_or(|u| u == pair),
                "Incompatible Y units · choose New Axis"
            );
            result.push(data);
        }
        Ok(result)
    }
    pub fn vacant(&self) -> Result<u16> {
        (1..=64)
            .find(|p| !self.view.plots.contains(p))
            .context("Maximum 64 plots")
    }
}
impl Line {
    pub fn raw(i: usize, k: usize, label: &str, plot: u16) -> Self {
        Self {
            source: Source::Raw(i, k),
            output: Output {
                plot,
                name: label.into(),
                y: token(label),
                color: palette(i + k),
                ..Default::default()
            },
        }
    }
}
pub fn palette(i: usize) -> [u8; 3] {
    const C: [[u8; 3]; 8] = [
        [83, 218, 126],
        [244, 122, 114],
        [99, 187, 255],
        [233, 199, 87],
        [213, 126, 231],
        [100, 226, 224],
        [245, 164, 86],
        [185, 169, 254],
    ];
    C[i % C.len()]
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub charts: Vec<Chart>,
    pub active: usize,
    pub similar: bool,
    pub points: bool,
    pub visible: u8,
    pub mask: u8,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            charts: vec![],
            active: 0,
            similar: true,
            points: false,
            visible: 2,
            mask: 70,
        }
    }
}
impl Document {
    pub fn accept(&mut self, mut chart: Chart) {
        let a = chart.run.analysis();
        if chart.run.failure.is_none()
            && let Some(i) = self
                .charts
                .iter()
                .rposition(|c| c.run.analysis() == a && !c.locked)
        {
            let old = &self.charts[i];
            chart.title.clone_from(&old.title);
            chart.description.clone_from(&old.description);
            chart.imports.clone_from(&old.imports);
            self.charts[i] = chart;
            self.active = i;
            return;
        }
        let mut n = self.charts.iter().filter(|c| c.run.analysis() == a).count() + 1;
        loop {
            chart.title = if n == 1 {
                a.title().into()
            } else {
                format!("{} {n}", a.title())
            };
            if self.charts.iter().all(|c| c.title != chart.title) {
                break;
            }
            n += 1;
        }
        self.active = self.charts.len();
        self.charts.push(chart);
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.charts.len() <= 256
                && self.active < self.charts.len().max(1)
                && self.visible <= 4
                && self.mask <= 100,
            "Invalid document or chart selection"
        );
        let mut titles = BTreeSet::new();
        let mut samples = 0;
        for c in &self.charts {
            ensure!(
                !c.title.trim().is_empty() && titles.insert(c.title.trim()),
                "Empty or duplicate chart name"
            );
            samples += c.run.check()?;
            ensure!(c.imports.len() <= 4096, "Too many imported waves");
            let mut names = BTreeSet::new();
            for data in &c.imports {
                data.check()?;
                samples += data.wave.x.len();
                ensure!(
                    names.insert(data.wave.name.trim()),
                    "Duplicate imported name"
                )
            }
            ensure!(samples <= MAX_SAMPLES * 4, "Dataset too large");
            let mut check = c.clone();
            check.sync();
            ensure!(
                c.view == check.view
                    && c.view.plots.len() == c.view.plots.iter().collect::<BTreeSet<_>>().len()
                    && c.view.selected.iter().all(|i| *i < c.lines.len()),
                "Invalid plot or selection"
            );
            for &[x, y, r, b] in c.view.zoom.values() {
                ensure!(
                    r - x >= 1e-9
                        && b - y >= 1e-9
                        && [x, y, r, b].iter().all(|v| (0. ..=1.0000001).contains(v)),
                    "Invalid view bounds"
                );
            }
            let data = c.render()?;
            for cursor in c.view.cursors.iter().flatten() {
                let w = &data.get(cursor.line).context("Missing cursor wave")?.wave;
                ensure!(
                    cursor.x >= w.x[0].min(*w.x.last().unwrap())
                        && cursor.x <= w.x[0].max(*w.x.last().unwrap()),
                    "Cursor outside data"
                );
            }
        }
        Ok(())
    }
}
const MAGIC: &str = "Copperfold Simulation Data 1";
pub fn load(path: &Path) -> Result<Document> {
    let file = fs::File::open(path)?;
    ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= MAX_BYTES,
        "Simulation Data size limit"
    );
    let mut bytes = vec![];
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "Simulation Data too large");
    let mut parts = bytes.splitn(3, |b| *b == b'\n');
    ensure!(
        parts.next() == Some(MAGIC.as_bytes()),
        "Unsupported Simulation Data format"
    );
    let expected = parts.next().context("Missing checksum")?;
    let body = parts.next().context("Missing document")?;
    ensure!(
        expected == format!("{:x}", Sha256::digest(body)).as_bytes(),
        "Damaged Simulation Data"
    );
    let document: Document = serde_json::from_slice(body)?;
    document.validate()?;
    Ok(document)
}
pub fn save(path: &Path, doc: &Document, replace: bool) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("cfsdf")),
        "Choose a .cfsdf file"
    );
    doc.validate()?;
    let body = serde_json::to_vec(doc)?;
    ensure!(
        (body.len() + 100) as u64 <= MAX_BYTES,
        "Simulation Data too large"
    );
    let mut f = tempfile::NamedTempFile::new_in(path.parent().context("Missing folder")?)?;
    writeln!(f, "{MAGIC}\n{:x}", Sha256::digest(&body))?;
    f.write_all(&body)?;
    f.as_file().sync_all()?;
    drop(body);
    load(f.path())?;
    if replace {
        f.persist(path)?;
    } else {
        f.persist_noclobber(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
