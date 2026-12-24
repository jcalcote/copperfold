//! Edits are transactional. A failed import or incomplete property never
//! changes the committed waveform or reuses the previous solver result.
use super::*;
use anyhow::{Result, ensure};
use sim::drives::{self, Control, Family};
use std::collections::BTreeMap;

pub(in super::super) const GENERICS: [&str; 9] = [
    "Voltage Source",
    "Current Source",
    "Clock",
    "Digital 0",
    "Digital 1",
    "VCVS",
    "VCCS",
    "CCVS",
    "CCCS",
];
const TYPES: [&str; 8] = [
    "DC Source",
    "Pulse / Clock",
    "Sinusoidal",
    "Digital pattern",
    "Exponential",
    "Single Frequency FM",
    "PWL",
    "File",
];
fn kind(s: &Source) -> usize {
    match s.params.family {
        Family::Basic => sources::mode(s),
        Family::Exponential => 4,
        Family::Fm => 5,
        Family::Pwl => 6,
        Family::File => 7,
    }
}
// Display six significant digits without writing a rounded reciprocal
// back to the period. The Properties field still edits the full value.
fn frequency(period: f64) -> String {
    let hz = period.recip();
    let rounded = format!("{hz:.5e}").parse::<f64>().unwrap_or(hz);
    for (scale, prefix) in [
        (1e12, "T"),
        (1e9, "G"),
        (1e6, "M"),
        (1e3, "k"),
        (1., ""),
        (1e-3, "m"),
        (1e-6, "µ"),
        (1e-9, "n"),
    ] {
        let value = rounded / scale;
        if (1.0..1000.).contains(&value) {
            let label = format!("{value:.5}");
            return format!(
                "{} {prefix}Hz",
                label.trim_end_matches('0').trim_end_matches('.')
            );
        }
    }
    format!("{hz:.5e} Hz")
}
fn title(s: &Source) -> &'static str {
    match s.prefix() {
        "E" => "VCVS",
        "G" => "VCCS",
        "F" => "CCCS",
        "H" => "CCVS",
        _ => TYPES[kind(s)],
    }
}
fn fresh(setup: &Setup, s: &Source) -> String {
    (1..)
        .map(|n| format!("{}{n}", s.prefix()))
        .find(|n| {
            !setup
                .sources
                .iter()
                .enumerate()
                .any(|(i, v)| v.name(i).eq_ignore_ascii_case(n))
        })
        .unwrap()
}
fn users(setup: &Setup, name: &str) -> String {
    setup
        .sources
        .iter()
        .enumerate()
        .filter(|(_, s)| s.drive.stimulus == name)
        .map(|(i, s)| s.name(i))
        .collect::<Vec<_>>()
        .join(", ")
}
#[derive(Default)]
pub(super) struct Editor {
    pub request: Option<&'static str>,
    pub placing: Option<Source>,
    pub signals: Option<BTreeMap<String, Source>>,
    pub moving: Option<(usize, Source)>,
    pub selected: BTreeSet<usize>,
    pub focus: Option<usize>,
    pub context: Option<(usize, Pos2)>,
    draft: Option<Draft>,
    pub files: HashMap<usize, Import>,
    undo: Vec<Setup>,
    redo: Vec<Setup>,
    pub history_focus: bool,
    pub hits: Vec<(usize, Pos2)>,
    pub captions: Vec<(Pos2, String, Color32)>,
    pub reattach: bool,
    pub repeat_at: Option<Pos2>,
}

#[derive(Default)]
pub(super) struct Import {
    path: String,
    error: String,
    pending: bool,
}
impl Import {
    pub(super) fn new(path: &str) -> Self {
        Self {
            path: path.into(),
            ..Default::default()
        }
    }
    pub(super) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        saved: &str,
        read: impl FnOnce(&str) -> Result<()>,
    ) -> bool {
        let mut imported = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("File");
            self.pending |= ui
                .add(egui::TextEdit::singleline(&mut self.path).desired_width(155.))
                .changed();
            if ui.button("Browse…").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_file()
            {
                self.path = p.display().to_string();
                self.pending = true;
            }
            if ui.button("Import / Refresh").clicked() {
                match read(&self.path) {
                    Ok(()) => {
                        self.error.clear();
                        self.pending = false;
                        imported = true;
                    }
                    Err(e) => {
                        self.error = format!("{e:#}");
                        self.pending = true;
                    }
                }
            }
            if self.pending && ui.button("Discard path edit").clicked() {
                *self = Self::new(saved);
            }
        });
        if !saved.is_empty() && !imported {
            ui.weak(format!(
                "Stored snapshot · {saved} · refresh explicitly to replace"
            ));
        }
        if self.pending {
            ui.colored_label(
                Color32::ORANGE,
                format!(
                    "Not imported · {} · previous data retained. Refresh or discard.",
                    self.error
                ),
            );
        }
        imported
    }
}
struct Draft {
    index: Option<usize>,
    placement: bool,
    source: Source,
    signals: BTreeMap<String, Source>,
    new_name: String,
    numbers: fields::Numbers,
    table: String,
    file: Import,
    error: String,
}
impl Draft {
    fn new(setup: &Setup, mut source: Source, index: Option<usize>, placement: bool) -> Self {
        source.drive.designator = index.map_or_else(|| fresh(setup, &source), |i| source.name(i));
        let mut d = Self {
            source,
            index,
            placement,
            signals: setup.stimuli.clone(),
            new_name: String::new(),
            numbers: Default::default(),
            table: String::new(),
            file: Default::default(),
            error: String::new(),
        };
        d.reset();
        d
    }
    fn reset(&mut self) {
        self.table = self
            .source
            .params
            .points
            .iter()
            .map(|[x, y]| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join("\n");
        self.numbers = Default::default();
        self.file = Import::new(&self.source.params.path);
        self.error.clear();
    }
    fn validate(&self, setup: &Setup) -> Result<Setup> {
        ensure!(self.numbers.valid(), "Correct the invalid number");
        ensure!(
            !self.file.pending,
            "Refresh or discard the pending file edit"
        );
        let s = &self.source;
        ensure!(!s.drive.designator.trim().is_empty(), "Enter a designator");
        if !self.placement {
            ensure!(
                !s.positive.is_empty() && !s.negative.is_empty() && s.positive != s.negative,
                "Choose distinct + and − nets"
            )
        }
        if s.drive.control.is_none() {
            s.declaration()?;
        }
        let mut next = setup.clone();
        next.pin_names();
        next.stimuli.clone_from(&self.signals);
        if let Some(i) = self.index {
            let old = next
                .sources
                .get(i)
                .ok_or_else(|| anyhow::anyhow!("Source changed · reopen Properties"))?;
            if (old.current != s.current || old.enabled && !s.enabled)
                && let Some(reason) = sources::dependency(setup, i)
            {
                anyhow::bail!(reason)
            }
            let old_name = old.name(i);
            next.sources[i] = s.clone();
            for v in &mut next.sources {
                if let Some(Control::Current(n)) = &mut v.drive.control
                    && *n == old_name
                {
                    n.clone_from(&s.drive.designator)
                }
            }
        } else {
            next.sources.push(s.clone());
        }
        let n = &s.drive.stimulus;
        if !n.is_empty() {
            ensure!(next.stimuli.contains_key(n), "Missing stimulus");
            let signal = s.signal();
            for v in &mut next.sources {
                if &v.drive.stimulus == n {
                    v.assign(&signal, n)?;
                }
            }
            next.stimuli.insert(n.clone(), signal);
        }
        for (i, src) in next.sources.iter().enumerate() {
            ensure!(
                !sources::variation_target(&next, i) || src.enabled && src.dc_only(),
                "Change the Parameter Sweep or Monte Carlo target first"
            );
        }
        if let Some(sweep) = &next.sweep {
            for (i, src) in next.sources.iter().enumerate() {
                ensure!(
                    sweep.target != format!("Source {} DC", i + 1) || src.enabled && src.dc_only(),
                    "Change or disable the DC sweep first"
                );
            }
        }
        next.check_drives()?;
        Ok(next)
    }
    fn general(&mut self, ui: &mut egui::Ui, setup: &Setup, nets: &BTreeSet<String>) {
        ui.strong("General");
        ui.horizontal_wrapped(|ui| {
            ui.label("Designator");
            ui.add(
                egui::TextEdit::singleline(&mut self.source.drive.designator).desired_width(140.),
            );
            ui.weak(title(&self.source));
        });
        if self.source.drive.control.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(self.source.drive.stimulus.is_empty(), |ui| {
                    ui.selectable_value(&mut self.source.current, false, "Voltage");
                    ui.selectable_value(&mut self.source.current, true, "Current");
                });
                ui.label("Stimulus Name");
                let name = self.source.drive.stimulus.clone();
                let mut new = name.clone();
                egui::ComboBox::from_id_salt("stimulus")
                    .selected_text(if name.is_empty() { "NONE" } else { &name })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut new, String::new(), "NONE · detach");
                        for (key, s) in &self.signals {
                            ui.add_enabled_ui(self.source.current == s.current, |ui| {
                                ui.selectable_value(&mut new, key.clone(), key)
                            });
                        }
                    });
                if new != name {
                    if new.is_empty() {
                        self.source.drive.stimulus.clear()
                    } else if let Err(e) = self.source.assign(&self.signals[&new], &new) {
                        self.error = e.to_string();
                        return;
                    }
                    self.reset();
                }
            });
            if !self.source.drive.stimulus.is_empty() {
                let affected = users(setup, &self.source.drive.stimulus);
                ui.label(if affected.is_empty() {
                    "New shared stimulus".to_owned()
                } else {
                    format!("Shared edits affect {affected}")
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_name)
                        .hint_text("New stimulus")
                        .desired_width(114.),
                );
                if ui.button("+ Create").clicked() {
                    let n = self.new_name.trim().to_string();
                    if n.is_empty()
                        || n.eq_ignore_ascii_case("none")
                        || self
                            .signals
                            .keys()
                            .any(|v| v.to_lowercase() == n.to_lowercase())
                    {
                        self.error = "Choose a unique name other than NONE".into()
                    } else {
                        self.signals.insert(n.clone(), self.source.signal());
                        self.source.drive.stimulus = n;
                        self.new_name.clear();
                        self.error.clear();
                    }
                }
                ui.menu_button("Delete…", |ui| {
                    if self.signals.is_empty() {
                        ui.weak("No named stimuli");
                    }
                    for key in self.signals.keys().cloned().collect::<Vec<_>>() {
                        let in_use = self.source.drive.stimulus == key
                            || setup
                                .sources
                                .iter()
                                .enumerate()
                                .any(|(i, s)| Some(i) != self.index && s.drive.stimulus == key);
                        if ui
                            .add_enabled(!in_use, egui::Button::new(&key))
                            .on_disabled_hover_text("Detach all users first")
                            .clicked()
                        {
                            self.signals.remove(&key);
                            ui.close();
                        }
                    }
                });
            });
            let old = kind(&self.source);
            let mut k = old;
            ui.horizontal_wrapped(|ui| {
                ui.label("Stimulus Type");
                egui::ComboBox::from_id_salt("kind")
                    .selected_text(TYPES[k])
                    .show_ui(ui, |ui| {
                        for (i, t) in TYPES.iter().enumerate() {
                            ui.selectable_value(&mut k, i, *t);
                        }
                    });
            });
            if k != old {
                sources::set_mode(&mut self.source, k);
                let p = &mut self.source.params;
                let ac = p.ac_phase;
                *p = Default::default();
                p.ac_phase = ac;
                if matches!(k, 2 | 5) {
                    p.offset = Some(self.source.dc);
                }
                p.family = match k {
                    4 => Family::Exponential,
                    5 => Family::Fm,
                    6 => Family::Pwl,
                    7 => Family::File,
                    _ => Family::Basic,
                };
                self.reset();
            }
        }
        if !self.placement {
            ui.horizontal_wrapped(|ui| {
                for (i, net) in [&mut self.source.positive, &mut self.source.negative]
                    .into_iter()
                    .enumerate()
                {
                    let sign = ["+", "−"][i];
                    ui.label(sign);
                    let old = net.clone();
                    choose(ui, sign, net, nets);
                    if *net != old
                        || self.source.drive.anchors[i].is_some()
                            && ui
                                .small_button("Unpin")
                                .on_hover_text("Use net name only")
                                .clicked()
                    {
                        self.source.drive.anchors[i] = None;
                    }
                }
            });
        }
        ui.weak(if self.source.current {
            "Current flows + to −"
        } else {
            "Voltage at + relative to −"
        });
    }
    fn parameters(&mut self, ui: &mut egui::Ui, setup: &Setup, nets: &BTreeSet<String>) {
        let s = &mut self.source;
        let f = &mut self.numbers;
        let k = kind(s);
        if let Some(control) = &mut s.drive.control {
            let label = match control {
                Control::Voltage([a, b]) => {
                    ui.label("Control + minus control −");
                    ui.horizontal_wrapped(|ui| {
                        choose(ui, "ctrl+", a, nets);
                        choose(ui, "ctrl-", b, nets);
                    });
                    if s.current {
                        "Gain (A/V)"
                    } else {
                        "Gain (V/V)"
                    }
                }
                Control::Current(n) => {
                    ui.label("Current entering + of voltage source");
                    let choices = setup
                        .sources
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| v.enabled && !v.current && v.drive.control.is_none())
                        .map(|(i, v)| v.name(i))
                        .collect();
                    choose(ui, "controller", n, &choices);
                    if s.current {
                        "Gain (A/A)"
                    } else {
                        "Gain (V/A)"
                    }
                }
            };
            ui.horizontal_wrapped(|ui| f.number(ui, 0, label, &mut s.drive.gain));
            return;
        }
        egui::CollapsingHeader::new("Preview")
            .default_open(true)
            .show(ui, |ui| preview(ui, s));
        ui.strong(if s.current {
            "Parameters · A"
        } else {
            "Parameters · V"
        });
        let p = &mut s.params;
        egui::Grid::new("parameters")
            .striped(true)
            .min_col_width(108.)
            .show(ui, |ui| {
                let mut num = |name, v: &mut f64| {
                    f.number(ui, 0, name, v);
                    ui.end_row();
                };
                num(
                    if matches!(k, 1 | 3 | 4) {
                        "DC / initial"
                    } else {
                        "DC Magnitude"
                    },
                    &mut s.dc,
                );
                num("AC Magnitude", &mut s.ac);
                num("AC Phase (°)", &mut p.ac_phase);
                if matches!(k, 2 | 5) {
                    let mut offset = p.offset.unwrap_or(s.dc);
                    let old = offset;
                    num("Offset", &mut offset);
                    if offset != old {
                        p.offset = Some(offset)
                    }
                }
                if (1..=5).contains(&k) {
                    num(
                        if matches!(k, 2 | 5) {
                            "Amplitude"
                        } else {
                            "High / final"
                        },
                        &mut s.high,
                    );
                }
                if matches!(k, 1 | 3) {
                    num("Period (s)", &mut s.period);
                }
                if matches!(k, 2 | 5) {
                    let mut hz = s.period.recip();
                    let old = hz;
                    num("Frequency (Hz)", &mut hz);
                    if hz != old {
                        s.period = hz.recip()
                    }
                }
                if matches!(k, 1 | 2 | 4) {
                    num("Delay (s)", &mut p.delay);
                }
                if k == 2 {
                    num("Damping (1/s)", &mut p.damping)
                }
                if matches!(k, 1 | 2) {
                    num("Phase (°)", &mut p.phase)
                }
                if k == 5 {
                    num("Modulation (Hz)", &mut p.modulation_hz);
                    num("Index", &mut p.index)
                }
                if matches!(k, 1 | 4) {
                    let mut edge = |label, val: &mut Option<f64>, default: f64| {
                        let mut v = val.unwrap_or(default);
                        num(label, &mut v);
                        if v != default || val.is_some() {
                            *val = Some(v);
                        }
                    };
                    edge(
                        if k == 1 { "Rise (s)" } else { "Rise τ (s)" },
                        &mut p.rise,
                        s.period / 1000.,
                    );
                    edge(
                        if k == 1 { "Fall (s)" } else { "Fall τ (s)" },
                        &mut p.fall,
                        s.period / 1000.,
                    );
                    if k == 1 {
                        edge("Width (s)", &mut p.width, s.period / 2.);
                    } else {
                        num("Fall delay (s)", &mut p.fall_delay);
                    }
                }
            });
        match k {
            1 => {
                ui.weak("Positive phase delays first edge by phase / 360 × period. Default edges and width track the period.");
            }
            3 => {
                ui.label("Bits · hold last");
                if s.pattern == " " {
                    s.pattern.clear();
                }
                ui.text_edit_singleline(&mut s.pattern);
                if s.pattern.is_empty() {
                    s.pattern = " ".into()
                }
            }
            6 => {
                ui.label("Seconds,value · one pair per line");
                ui.add(
                    egui::TextEdit::multiline(&mut self.table)
                        .desired_rows(4)
                        .desired_width(ui.available_width()),
                );
                match drives::table(&self.table) {
                    Ok(rows) => p.points = rows,
                    Err(e) => {
                        p.points.clear();
                        ui.colored_label(Color32::ORANGE, format!("{e:#}"));
                    }
                }
            }
            7 => {
                ui.label("UTF-8 CSV · seconds,value · no header");
                let saved = p.path.clone();
                self.file.ui(ui, &saved, |path| {
                    let points = drives::table(&drives::snapshot(std::path::Path::new(path))?)?;
                    p.points = points;
                    p.path = path.into();
                    Ok(())
                });
                ui.weak(format!("{} samples · held endpoints", p.points.len()));
            }
            _ => {}
        }
    }
}
fn preview(ui: &mut egui::Ui, s: &Source) {
    if s.declaration().is_err() {
        ui.weak("Enter valid values to preview");
        return;
    }
    let p = &s.params;
    let end = match kind(s) {
        1 => s.pulse_start() + 2. * s.period,
        2 => p.delay + 2. * s.period,
        3 => s.period * s.pattern.len() as f64,
        4 => p.fall_delay + 5. * s.edges().1,
        5 => 2. * s.period,
        6 | 7 => p.points.last().unwrap()[0],
        _ => 1.,
    };
    let mut times = (0..=400)
        .map(|i| end * (i as f64 / 400.))
        .collect::<Vec<_>>();
    if matches!(kind(s), 6 | 7) {
        times.extend(p.points.iter().map(|p| p[0]));
    }
    if s.pulse {
        let (r, f, w) = s.edges();
        for start in [s.pulse_start(), s.pulse_start() + s.period] {
            times.extend([start, start + r, start + r + w, start + r + w + f]);
        }
    }
    if !s.pattern.is_empty() {
        for i in 0..s.pattern.len() {
            times.extend([s.period * i as f64, s.period * (i as f64 + 0.999)])
        }
    }
    times.sort_by(f64::total_cmp);
    let points = times.iter().map(|t| (*t, s.sample(*t))).collect::<Vec<_>>();
    let (lo, hi) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (_, v)| {
            (a.min(*v), b.max(*v))
        });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 174.), Sense::hover());
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, 1., Color32::from_gray(50));
    let grid = Rect::from_min_max(rect.min + Vec2::new(6., 22.), rect.max - Vec2::new(6., 22.));
    for i in 0..=4 {
        let ink = Stroke::new(1., Color32::from_gray(85));
        paint.vline(
            grid.left() + grid.width() * i as f32 / 4.,
            grid.y_range(),
            ink,
        );
        paint.hline(
            grid.x_range(),
            grid.top() + grid.height() * i as f32 / 4.,
            ink,
        );
    }
    let unit = if s.current { "A" } else { "V" };
    for (at, align, text) in [
        (
            rect.left_top(),
            egui::Align2::LEFT_TOP,
            format!("{hi:.3e} {unit}"),
        ),
        (
            rect.left_bottom(),
            egui::Align2::LEFT_BOTTOM,
            format!("{lo:.3e} {unit}"),
        ),
        (
            rect.right_bottom(),
            egui::Align2::RIGHT_BOTTOM,
            format!("0 – {end:.3e} s"),
        ),
    ] {
        paint.text(
            at,
            align,
            text,
            egui::FontId::proportional(12.),
            Color32::WHITE,
        );
    }
    paint.add(egui::Shape::line(
        points
            .iter()
            .map(|(x, y)| {
                Pos2::new(
                    grid.left() + grid.width() * (x / end) as f32,
                    grid.bottom()
                        - grid.height()
                            * if hi == lo {
                                0.5
                            } else {
                                ((y - lo) / (hi - lo)) as f32
                            },
                )
            })
            .collect(),
        Stroke::new(1.8, Color32::from_rgb(84, 162, 230)),
    ));
}
impl Dashboard {
    pub(super) fn drafting(&self) -> bool {
        self.editor.draft.is_some()
    }
    pub(super) fn source_pending(&self) -> bool {
        self.editor.draft.is_some()
            || self.editor.files.values().any(|f| f.pending)
            || self.editor.signals.is_some()
    }
    pub(super) fn same_measurements(&self, old: &Setup) -> bool {
        let mut before = old.clone();
        before.display.clone_from(&self.setup.display);
        before.waveforms.clone_from(&self.setup.waveforms);
        before.outputs.clone_from(&self.setup.outputs);
        before.enabled.clone_from(&self.setup.enabled);
        // Moving on the same compiled net only changes a drawing anchor.
        // A split island or missing attachment must still invalidate the solve.
        let valid = |s: &Setup| {
            s.voltage_anchors
                .iter()
                .all(|(n, &(id, pt))| self.targets.voltage_at(n, id, pt))
                && s.differential.iter().all(|pair| {
                    s.difference_anchors
                        .get(&sim::difference_label(pair))
                        .is_none_or(|a| {
                            pair.iter()
                                .zip(a)
                                .all(|(n, &(id, pt))| self.targets.voltage_at(n, id, pt))
                        })
                })
        };
        if valid(old) && valid(&self.setup) {
            before
                .voltage_anchors
                .clone_from(&self.setup.voltage_anchors);
            before
                .difference_anchors
                .clone_from(&self.setup.difference_anchors);
        }
        before == self.setup
    }
    pub(super) fn remember(&mut self, old: Setup) {
        if self.setup == old {
            return;
        }
        if self.editor.undo.len() >= 32 {
            self.editor.undo.remove(0);
        }
        let electrical = !self.same_measurements(&old);
        self.editor.undo.push(old);
        if electrical {
            self.message = "Setup changed · verify before running".into();
            self.invalidate();
        }
        self.editor.redo.clear();
        self.editor.history_focus = true;
    }
    fn history(&mut self, redo: bool) {
        if self.is_placing()
            || self.source_pending()
            || self.review.pending()
            || self.fields.error().is_some()
        {
            self.message = "Finish edits before setup history".into();
            return;
        }
        let e = &mut self.editor;
        let (from, to) = if redo {
            (&mut e.redo, &mut e.undo)
        } else {
            (&mut e.undo, &mut e.redo)
        };
        if let Some(mut s) = from.pop() {
            s.scope = self.setup.scope;
            to.push(std::mem::replace(&mut self.setup, s));
            e.selected.clear();
            e.files.clear();
            e.moving = None;
            e.placing = None;
            e.history_focus = true;
            let previous = to.last().unwrap().clone();
            if self.same_measurements(&previous) {
                return;
            }
            self.fields = Default::default();
            self.stacked = self.setup.waveforms.iter().skip(1).cloned().collect();
            self.invalidate();
            self.circuit.stale = self.circuit.checked.is_some();
            self.message = "Setup history · Update verification".into();
        }
    }
    pub(in super::super) fn source_interaction(&self) -> Option<bool> {
        (self.drafting() || self.editor.placing.is_some() || self.editor.moving.is_some())
            .then(|| self.drafting())
    }
    pub(in super::super) fn source_bar(&mut self, ui: &mut egui::Ui) {
        if self.editor.placing.is_some() && !self.drafting() {
            if ui.button("Pause · Tab").clicked() {
                self.pause_source();
            }
        } else {
            ui.menu_button("Sim", |ui| {
                self.source_menu(ui);
                self.probe_menu(ui, "Place Probe");
            });
        }
    }
    pub(in super::super) fn source_menu(&mut self, ui: &mut egui::Ui) {
        for name in &GENERICS[..2] {
            if ui.button(*name).clicked() {
                self.request_source(name);
                ui.close();
            }
        }
    }
    pub(in super::super) fn request_source(&mut self, name: &'static str) {
        self.reveal = true;
        self.editor.request = Some(name);
    }
    pub(super) fn start_source(&mut self, name: &'static str) {
        if self.source_pending() {
            self.message = "Finish pending source edits first".into();
            return;
        }
        self.page = 1;
        self.editor.selected.clear();
        let mut s = Source {
            current: matches!(name, "Current Source" | "CCCS" | "VCCS"),
            negative: String::new(),
            ..Default::default()
        };
        match name {
            "VCVS" | "VCCS" => s.drive.control = Some(Control::Voltage(Default::default())),
            "CCVS" | "CCCS" => s.drive.control = Some(Control::Current(String::new())),
            "Clock" => {
                s.pulse = true;
                s.ac = 0.;
            }
            "Digital 1" => {
                s.dc = 3.3;
                s.ac = 0.;
            }
            "Digital 0" => s.ac = 0.,
            _ => {}
        }
        s.drive.designator = fresh(&self.setup, &s);
        self.editor.placing = Some(s);
        if self
            .editor
            .placing
            .as_ref()
            .unwrap()
            .drive
            .control
            .is_some()
        {
            self.pause_source()
        }
    }
    pub(super) fn pause_source(&mut self) {
        if let Some(s) = &self.editor.placing {
            let mut draft = Draft::new(&self.setup, s.clone(), None, true);
            if let Some(signals) = &self.editor.signals {
                draft.signals = signals.clone();
            }
            draft
                .source
                .drive
                .designator
                .clone_from(&s.drive.designator);
            self.editor.draft = Some(draft);
        }
    }
    pub(super) fn edit_source(&mut self, i: usize) {
        if self.editor.draft.is_some() || self.editor.placing.is_some() {
            return;
        }
        let mut source = self.setup.sources[i].clone();
        for (n, anchor) in [&mut source.positive, &mut source.negative]
            .into_iter()
            .zip(&source.drive.anchors)
        {
            if let Some(a) = anchor
                && let Some((_, net)) = self.targets.resolve_drive(a)
            {
                *n = net.into();
            }
        }
        self.editor.draft = Some(Draft::new(&self.setup, source, Some(i), false));
    }
    pub(super) fn duplicate(&mut self, i: usize) {
        self.cancel_source();
        let mut s = self.setup.sources[i].clone();
        s.drive.designator = fresh(&self.setup, &s);
        s.drive.anchors = Default::default();
        s.positive.clear();
        s.negative.clear();
        self.editor.placing = Some(s);
    }
    pub(super) fn delete_drive(&mut self, i: usize) {
        let old = self.setup.clone();
        self.remove_source(i);
        if self.setup != old {
            self.editor.selected.clear();
        }
    }
    pub(super) fn append_drive(&mut self, s: Source) -> Result<()> {
        ensure!(
            self.bus_start(self.setup.buses.len()) < 16,
            "Maximum 16 drives including bus bits"
        );
        let mut next = self.setup.clone();
        next.pin_names();
        if let Some(signals) = &self.editor.signals {
            next.stimuli.clone_from(signals);
            let name = &s.drive.stimulus;
            if !name.is_empty() {
                let signal = s.signal();
                for src in &mut next.sources {
                    if src.drive.stimulus == *name {
                        src.assign(&signal, name)?
                    }
                }
            }
        }
        next.sources.push(s);
        next.check_drives()?;
        ensure!(
            self.resize_drives(self.setup.sources.len(), 0, 1),
            "{}",
            self.message
        );
        self.setup.sources = next.sources;
        self.setup.stimuli = next.stimuli;
        self.editor.signals = None;
        self.invalidate();
        Ok(())
    }
    fn toggle_drives(&mut self, indices: &BTreeSet<usize>, enabled: bool) {
        let mut next = self.setup.clone();
        for &i in indices {
            if !enabled && let Some(reason) = sources::dependency(&next, i) {
                self.message = reason.into();
                return;
            }
            next.sources[i].enabled = enabled;
        }
        match next.check_drives() {
            Ok(()) => self.setup = next,
            Err(e) => self.message = format!("{e:#}"),
        }
    }
    pub(super) fn source_list(&mut self, ui: &mut egui::Ui) {
        if self.is_placing() {
            ui.horizontal_wrapped(|ui| {
                ui.label(if self.placing.is_some() {
                    "Probe placement"
                } else {
                    "Source placement"
                });
                if self.editor.placing.is_some() && ui.button("Pause · Tab").clicked() {
                    self.pause_source();
                }
                if ui.button("Finish · Esc").clicked() {
                    self.cancel_probe();
                    self.editor.history_focus = true;
                }
            });
            return;
        }
        ui.group(|ui| {
            ui.strong("Simulation Sources");
            if self.setup.sources.is_empty() {
                ui.colored_label(Color32::ORANGE, "! Need to add source");
            }
            let mut remove = None;
            for i in 0..self.setup.sources.len() {
                ui.push_id(("drive", i), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let s = &self.setup.sources[i];
                        let mut enabled = s.enabled;
                        let toggle = ui.checkbox(&mut enabled, "").changed();
                        let name = s.name(i);
                        let r = ui.selectable_label(self.editor.selected.contains(&i), &name);
                        let locate = r.clicked();
                        let mut edit = r.double_clicked();
                        let mut duplicate = false;
                        r.context_menu(|ui| {
                            if ui.button("Properties").clicked() {
                                edit = true;
                                ui.close()
                            }
                            if ui.button("Duplicate").clicked() {
                                duplicate = true;
                                ui.close()
                            }
                            if ui.button("Delete").clicked() {
                                remove = Some(i);
                                ui.close()
                            }
                        });
                        let unit = if s.current { "A" } else { "V" };
                        let summary = if s.drive.control.is_some() {
                            format!("× {}", s.drive.gain)
                        } else {
                            match kind(s) {
                                0 => format!("DC {} {unit}", s.dc),
                                2 | 5 => format!("{} {unit} {}", s.high, frequency(s.period)),
                                6 | 7 => format!("{} points", s.params.points.len()),
                                _ => format!("{} to {} {unit}", s.dc, s.high),
                            }
                        };
                        ui.weak(format!("({})", title(s))).on_hover_text(format!(
                            "+ {}   − {} · alias {}{}",
                            s.positive,
                            s.negative,
                            if s.current { "I" } else { "V" },
                            i + 1
                        ));
                        ui.label(summary);
                        if !s.drive.stimulus.is_empty() {
                            ui.weak(&s.drive.stimulus);
                        }
                        edit |= ui.small_button("Properties").clicked();
                        if ui.small_button("×").clicked() {
                            remove = Some(i);
                        }
                        for (net, anchor) in
                            [&s.positive, &s.negative].into_iter().zip(&s.drive.anchors)
                        {
                            if let Some(a) = anchor {
                                match self.targets.resolve_drive(a) {
                                    None => {
                                        ui.colored_label(
                                            Color32::ORANGE,
                                            format!("{net} disconnected · reattach or unpin"),
                                        );
                                    }
                                    Some((_, next)) if next != net => {
                                        ui.label(format!("{net} follows anchor to {next}"));
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if locate {
                            if !ui.input(|i| i.modifiers.shift || i.modifiers.ctrl) {
                                self.editor.selected.clear();
                            }
                            if !self.editor.selected.insert(i) {
                                self.editor.selected.remove(&i);
                            }
                            self.editor.focus = Some(i);
                        }
                        if toggle {
                            self.toggle_drives(&BTreeSet::from([i]), enabled)
                        }
                        if edit {
                            self.edit_source(i)
                        }
                        if duplicate {
                            self.duplicate(i)
                        }
                    });
                    if let Some(reason) = sources::dependency(&self.setup, i) {
                        ui.weak(reason);
                        if reason == sources::WAVEFORM
                            && ui.small_button("Forget waveform").clicked()
                        {
                            self.forget_source_waveform(i);
                        }
                    }
                });
            }
            if let Some(i) = remove {
                self.delete_drive(i)
            }
            ui.horizontal_wrapped(|ui| {
                ui.menu_button("+ Add", |ui| {
                    for (k, label) in ["Voltage", "Current"].into_iter().enumerate() {
                        if ui.button(label).clicked() {
                            self.request_source(GENERICS[k]);
                            ui.close();
                        }
                    }
                });
                ui.menu_button("By net…", |ui| {
                    if let Some(current) = Self::add_buttons(ui) {
                        self.editor.draft = Some(Draft::new(
                            &self.setup,
                            Source {
                                current,
                                negative: self.setup.ground.clone(),
                                ..Default::default()
                            },
                            None,
                            false,
                        ));
                        ui.close();
                    }
                });
                if self.editor.placing.is_some() && ui.button("Pause · Tab").clicked() {
                    self.pause_source()
                }
                let selection = self.editor.selected.clone();
                if !selection.is_empty() {
                    for (label, enable) in [("Enable", true), ("Disable", false)] {
                        if ui.small_button(label).clicked() {
                            self.toggle_drives(&selection, enable)
                        }
                    }
                    if selection.len() == 1 && ui.small_button("Duplicate").clicked() {
                        self.duplicate(*selection.first().unwrap())
                    }
                }
            });
        });
    }
    pub(super) fn source_window(&mut self, ctx: &egui::Context) {
        if let Some((i, at)) = self.editor.context.take()
            && i < self.setup.sources.len()
        {
            let old = self.setup.clone();
            let mut keep = true;
            let r = egui::Area::new(egui::Id::unique("drive menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(at)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.strong(self.setup.sources[i].name(i));
                        if ui.button("Properties").clicked() {
                            self.edit_source(i);
                            keep = false;
                        }
                        if ui.button("Move").clicked() {
                            self.editor.moving = Some((i, self.setup.sources[i].clone()));
                            keep = false;
                        }
                        if ui.button("Reattach terminals").clicked() {
                            let mut s = self.setup.sources[i].clone();
                            s.drive.anchors = Default::default();
                            self.editor.moving = Some((i, s));
                            self.editor.reattach = true;
                            keep = false;
                        }
                        if ui.button("Duplicate").clicked() {
                            self.duplicate(i);
                            keep = false;
                        }
                        if ui.button("Delete").clicked() {
                            self.delete_drive(i);
                            keep = false;
                        }
                    });
                });
            if keep && !r.response.clicked_elsewhere() {
                self.editor.context = Some((i, at))
            }
            self.remember(old);
        }
        let Some(mut d) = self.editor.draft.take() else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        crate::desktop::surface::tool("Properties · Simulation Source")
            .id(egui::Id::unique("source properties"))
            .open(&mut open)
            .default_width(375.)
            .min_width(245.)
            .default_height(590.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let nets = self.targets.circuit.nodes.keys().cloned().collect();
                if d.placement {
                    ui.strong("Paused · edit then resume placement");
                }
                d.general(ui, &self.setup, &nets);
                d.parameters(ui, &self.setup, &nets);
                if !d.error.is_empty() {
                    ui.colored_label(Color32::ORANGE, &d.error);
                }
                if let Err(e) = d.validate(&self.setup) {
                    ui.colored_label(Color32::ORANGE, format!("{e:#}"));
                }
                ui.horizontal_wrapped(|ui| {
                    apply = ui
                        .button(if d.placement {
                            "Resume placement"
                        } else {
                            "Apply"
                        })
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel || !open {
            if d.placement {
                self.cancel_source();
            }
            return;
        }
        if apply {
            let old = self.setup.clone();
            match d.validate(&self.setup).and_then(|mut next| {
                if d.placement {
                    self.editor.placing = next.sources.pop();
                    // Defer shared edits to completion of the pair.
                    self.editor.signals = Some(next.stimuli);
                } else if d.index.is_some() {
                    self.setup = next;
                } else {
                    ensure!(
                        self.bus_start(self.setup.buses.len()) < 16,
                        "Maximum 16 drives including bus bits"
                    );
                    ensure!(
                        self.resize_drives(self.setup.sources.len(), 0, 1),
                        "{}",
                        self.message
                    );
                    self.setup.sources = next.sources;
                    self.setup.stimuli = next.stimuli;
                }
                Ok(())
            }) {
                Ok(()) => {
                    self.remember(old);
                    return;
                }
                Err(e) => d.error = format!("{e:#}"),
            }
        }
        self.editor.draft = Some(d);
    }
    pub(super) fn history_ui(&mut self, ui: &mut egui::Ui) {
        for redo in [false, true] {
            let (label, stack) = if redo {
                ("Redo setup", &self.editor.redo)
            } else {
                ("Undo setup", &self.editor.undo)
            };
            if ui
                .add_enabled(!stack.is_empty(), egui::Button::new(label).small())
                .clicked()
            {
                self.history(redo)
            }
        }
    }
}
impl Dashboard {
    pub(super) fn cancel_source(&mut self) {
        if self.editor.draft.as_ref().is_some_and(|d| d.placement) {
            self.editor.draft = None;
        }
        self.editor.placing = None;
        self.editor.signals = None;
        self.editor.moving = None;
        self.editor.reattach = false;
        self.editor.repeat_at = None;
        self.editor.context = None;
        self.editor.selected.clear();
        self.editor.history_focus = false;
    }
    pub(in super::super) fn source_hit(&self, response: &egui::Response) -> bool {
        self.editor.context.is_some()
            || response
                .hover_pos()
                .is_some_and(|p| self.editor.hits.iter().any(|(_, c)| c.distance(p) < 20.))
    }
    pub(in super::super) fn drive_keys(&mut self, ui: &mut egui::Ui) -> bool {
        use egui::Key;
        if egui::Popup::is_any_open(ui.ctx()) {
            return false;
        }
        if self.drafting() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.editor.draft = None;
                self.cancel_source();
            }
            return true;
        }
        if ui.ctx().text_edit_focused() {
            return false;
        }
        if self.placing.is_some() || self.probe.drag.is_some() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_probe();
                self.editor.history_focus = true;
            } else if self.placing.is_some()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab))
            {
                self.probe.paused = true;
            }
            return true;
        }
        if let Some(label) = self.probe.selected.clone() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.probe.selected = None;
                return true;
            }
            if ui.input(|i| i.key_pressed(Key::Delete)) {
                let old = self.setup.clone();
                self.remove_probe(&label);
                self.remember(old);
                return true;
            }
        }
        if self.editor.placing.is_some()
            || self.editor.moving.is_some()
            || self.editor.context.is_some()
        {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_source();
                self.editor.history_focus = true;
                return true;
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab)) {
                self.pause_source();
                return true;
            }
            if let Some(s) = self
                .editor
                .placing
                .as_mut()
                .or_else(|| self.editor.moving.as_mut().map(|(_, s)| s))
            {
                ui.input(|i| {
                    let d = &mut s.drive;
                    if i.key_pressed(Key::Space) {
                        d.turns = (d.turns % 4 + if i.modifiers.shift { 1 } else { 3 }) % 4;
                    }
                    for (key, n) in [(Key::X, 4), (Key::Y, 6)] {
                        if i.key_pressed(key) {
                            d.turns = (n - d.turns % 4) % 4;
                            d.mirror = !d.mirror;
                        }
                    }
                });
            }
            return true;
        }
        if self.editor.history_focus || !self.editor.selected.is_empty() {
            for (k, redo) in [(Key::Z, false), (Key::Y, true)] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k)) {
                    self.history(redo);
                    return true;
                }
            }
        }
        if let Some(&i) = self.editor.selected.first() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_source();
                return true;
            }
            if ui.input(|i| i.key_pressed(Key::Delete)) {
                let old = self.setup.clone();
                let selected = self.editor.selected.clone();
                if let Some(reason) = selected
                    .iter()
                    .find_map(|&i| sources::dependency(&self.setup, i))
                {
                    self.message = reason.into();
                } else {
                    for i in selected.into_iter().rev() {
                        self.delete_drive(i)
                    }
                }
                self.remember(old);
                return true;
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::D)) {
                self.duplicate(i);
                return true;
            }
        }
        false
    }
    pub(super) fn complete_pair(&mut self, mut source: Source) -> Result<()> {
        let old = self.setup.clone();
        if let Some((i, _)) = &self.editor.moving {
            let mut next = self.setup.clone();
            next.sources[*i] = source;
            next.check_drives()?;
            self.setup = next;
            self.editor.moving = None;
            self.editor.reattach = false;
        } else {
            self.append_drive(source.clone())?;
            source.drive.designator = fresh(&self.setup, &source);
            source.drive.anchors = Default::default();
            source.positive.clear();
            source.negative.clear();
            self.editor.placing = Some(source);
        }
        self.remember(old);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> Setup {
        Setup {
            sources: ["A", "B"]
                .map(|n| Source {
                    positive: n.into(),
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        }
    }
    #[test]
    fn summary_rounds_the_display_only() {
        let mut s = pair();
        s.sources[0].sine = true;
        s.sources[0].period = 1. / 50_000.;
        assert_eq!(frequency(s.sources[0].period), "50 kHz");
        assert_eq!(frequency(1. / 123_456.789), "123.457 kHz");
        let draft = Draft::new(&s, s.sources[0].clone(), Some(0), false);
        assert_eq!(
            draft.validate(&s).unwrap().sources[0].period,
            s.sources[0].period
        );
    }
    #[test]
    fn properties_prompt_is_not_persisted_on_cancel() {
        let ctx = egui::Context::default();
        let mut d = Dashboard {
            setup: pair(),
            page: 1,
            ..Default::default()
        };
        d.circuit.available = true;
        d.edit_source(0);
        for editing in [true, false] {
            if !editing {
                d.editor.draft = None;
            }
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(780., 685.))),
                    ..Default::default()
                },
                |ui| d.contents(ui),
            )
            .textures_delta
            .clear();
            assert!(!d.message.contains("Finish source edits"));
        }
    }
    #[test]
    fn dashboard_history_keeps_original_trace_owners_across_source_and_bus_edits() {
        let mut d = Dashboard {
            setup: pair(),
            ..Default::default()
        };
        let bus = |n: &str| sim::digital::Bus {
            nets: vec![n.into()],
            reference: "GND".into(),
            low: 0.,
            high: 1.,
            period: 0.001,
            words: "0 1".into(),
        };
        d.setup.buses = vec![bus("C"), bus("D")];
        d.setup.bus_files.insert(1, "demo.txt".into());
        d.setup.waveforms = vec!["I(V2) [A]".into(), "I(V4) [A]".into()];
        d.setup.limits.push(sim::analysis::Limit {
            trace: "I(V4) [A]".into(),
            min: -1.,
            max: 1.,
        });
        let original = d.setup.clone();
        d.delete_drive(0);
        assert!(d.remember_edit(original.clone()));
        let removed = d.setup.clone();
        assert_eq!(removed.waveforms, ["I(V1) [A]", "I(V3) [A]"]);
        d.edit_bus(0, None);
        assert!(d.remember_edit(removed.clone()));
        let trimmed = d.setup.clone();
        assert_eq!(trimmed.waveforms, ["I(V1) [A]", "I(V2) [A]"]);
        for (redo, expected) in [
            (false, &removed),
            (false, &original),
            (true, &removed),
            (true, &trimmed),
        ] {
            d.history(redo);
            assert_eq!(&d.setup, expected);
            assert!(d.stacked.contains(&expected.waveforms[1]));
        }
        d.setup.waveforms.clear();
        assert!(!d.remember_edit(trimmed));
    }
    #[test]
    fn hidden_invalid_period_and_self_sensing_reattach_are_atomic() {
        let mut s = pair();
        let mut draft = Draft::new(&s, s.sources[0].clone(), Some(0), false);
        sources::set_mode(&mut draft.source, 2);
        draft.source.period = 0f64.recip();
        sources::set_mode(&mut draft.source, 0);
        assert!(draft.validate(&s).is_err());
        s.sources[1].drive.control = Some(Control::Voltage(["A".into(), "GND".into()]));
        let mut d = Dashboard {
            setup: s.clone(),
            ..Default::default()
        };
        let mut candidate = s.sources[1].clone();
        candidate.positive = "A".into();
        d.editor.moving = Some((1, candidate.clone()));
        assert!(d.complete_pair(candidate).is_err());
        assert_eq!(s, d.setup);
        assert!(d.editor.moving.is_some());
    }
    #[test]
    fn shared_waveform_edit_detach_and_undo() {
        let mut s = pair();
        let signal = s.sources[0].signal();
        s.stimuli.insert("shared".into(), signal.clone());
        for v in &mut s.sources {
            v.assign(&signal, "shared").unwrap();
        }
        let mut draft = Draft::new(&s, s.sources[1].clone(), Some(1), false);
        draft.source.drive.designator = "v1".into();
        assert!(draft.validate(&s).is_err());
        draft.source.drive.designator = "VIN".into();
        draft.source.pulse = true;
        draft.source.high = 5.;
        let mut d = Dashboard {
            setup: draft.validate(&s).unwrap(),
            worker: Some(std::thread::spawn(|| anyhow::bail!("stale"))),
            ..Default::default()
        };
        d.remember(s.clone());
        assert!(d.worker.is_none());
        assert!(d.setup.sources.iter().all(|s| s.pulse && s.high == 5.));
        d.history(false);
        assert_eq!(d.setup, s);
        d.history(true);
        let mut detached = Draft::new(&d.setup, d.setup.sources[0].clone(), Some(0), false);
        detached.source.drive.stimulus.clear();
        detached.source.high = 7.;
        let edited = detached.validate(&d.setup).unwrap();
        assert_eq!(edited.sources[0].high, 7.);
        assert_eq!(edited.sources[1].high, 5.);
        detached.signals.clear();
        assert!(detached.validate(&d.setup).is_err());
        detached.file.pending = true;
        assert!(detached.validate(&d.setup).is_err());
    }
    #[test]
    fn controlled_current_tracks_renamed_controller_and_blocks_deletion() {
        let mut s = pair();
        s.sources[1].drive.control = Some(Control::Current("V1".into()));
        let mut draft = Draft::new(&s, s.sources[0].clone(), Some(0), false);
        draft.source.drive.designator = "Vref".into();
        let mut d = Dashboard {
            setup: draft.validate(&s).unwrap(),
            ..Default::default()
        };
        assert_eq!(
            d.setup.sources[1].drive.control,
            Some(Control::Current("Vref".into()))
        );
        d.remove_source(0);
        assert_eq!(d.setup.sources.len(), 2);
        d.toggle_drives(&BTreeSet::from([0]), false);
        assert!(d.setup.sources[0].enabled);
    }
}
