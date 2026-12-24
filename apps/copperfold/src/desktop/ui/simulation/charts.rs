//! One view per analysis and pass. Raw probes and projected outputs share
//! plotting, cursor assignment and statistics, even on different X grids.
use super::*;
use sim::{
    expressions::{Output, trace_unit},
    measurements::{Outcome, Wave},
};
use std::collections::BTreeMap;
const COLORS: [Color32; 2] = [
    Color32::from_rgb(80, 170, 255),
    Color32::from_rgb(244, 128, 84),
];
#[derive(Default)]
pub(super) struct Views {
    state: BTreeMap<(Analysis, usize), View>,
    cached: Option<Cache>,
}
struct Cache {
    key: (Analysis, usize),
    phase: bool,
    shown: Vec<String>,
    rows: Vec<Output>,
    curves: Vec<Curve>,
    readings: BTreeMap<usize, Vec<Outcome>>,
    errors: Vec<String>,
}
struct Curve {
    wave: Wave,
    plot: usize,
    axis: u16,
    color: Color32,
    expression: Option<usize>,
    pass: usize,
    legend: String,
    log: bool,
    probe: Option<String>,
}
#[derive(Clone, Copy)]
struct Cursor {
    curve: usize,
    x: f64,
}
#[derive(Default)]
struct View {
    signature: Vec<(String, String, Option<usize>)>,
    rows: Vec<Output>,
    selected: Option<usize>,
    cursors: [Option<Cursor>; 2],
    active: usize,
    measurements: bool,
    message: String,
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Assign(usize),
    Off(usize),
    Clear,
    Jump(usize),
    Select,
}
pub(super) fn commands(ui: &mut egui::Ui, cursors: [bool; 2]) -> Option<Action> {
    let mut action = None;
    for (i, name) in ["Cursor A", "Cursor B"].into_iter().enumerate() {
        if ui.selectable_label(cursors[i], name).clicked() {
            action = Some(Action::Assign(i));
            ui.close();
        }
        if cursors[i] && ui.button(format!("{name} Off")).clicked() {
            action = Some(Action::Off(i));
            ui.close();
        }
    }
    action
}
impl View {
    fn apply(&mut self, action: Action, index: usize, curves: &[Curve], sample: usize) {
        self.message.clear();
        if let Action::Clear = action {
            self.selected = None;
            return;
        }
        if let Action::Off(i) = action {
            self.cursors[i] = None;
            return;
        }
        let Some(c) = curves.get(index) else {
            return;
        };
        self.selected = Some(index);
        let x = &c.wave.x;
        match action {
            Action::Assign(i) if !x.is_empty() => {
                self.active = i;
                let previous = self.cursors[i];
                self.cursors[i] = if previous.is_some_and(|v| v.curve == index) {
                    None
                } else {
                    let k = if self.cursors[1 - i].is_some() && sample == 0 {
                        x.len() - 1
                    } else {
                        sample.min(x.len() - 1)
                    };
                    Some(Cursor {
                        curve: index,
                        x: x[k],
                    })
                };
            }
            Action::Jump(kind) => {
                let Some(marker) = &mut self.cursors[self.active] else {
                    self.message = "Select a cursor first".into();
                    return;
                };
                let w = &curves[marker.curve].wave;
                let y = &w.y;
                let k = match kind {
                    0 => y
                        .iter()
                        .enumerate()
                        .min_by(|a, b| a.1.total_cmp(b.1))
                        .map(|v| v.0),
                    1 => y
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                        .map(|v| v.0),
                    _ => (1..y.len() - 1).find(|&i| {
                        let next = if w.x[1] > w.x[0] {
                            w.x[i] > marker.x
                        } else {
                            w.x[i] < marker.x
                        };
                        next && if kind == 2 {
                            y[i] > y[i - 1] && y[i] >= y[i + 1]
                        } else {
                            y[i] < y[i - 1] && y[i] <= y[i + 1]
                        }
                    }),
                };
                if let Some(k) = k {
                    marker.x = w.x[k];
                    self.selected = Some(marker.curve);
                } else {
                    self.message = "No further extremum".into();
                }
            }
            _ => {}
        }
    }
    fn assigned(&self, index: usize) -> [bool; 2] {
        self.cursors.map(|c| c.is_some_and(|m| m.curve == index))
    }
    fn menu(&mut self, ui: &mut egui::Ui, curves: &[Curve], sample: usize) {
        if let Some(i) = self.selected
            && !curves[i].wave.x.is_empty()
            && let Some(a) = commands(ui, self.assigned(i))
        {
            self.apply(a, i, curves, sample);
        }
        for (i, label) in ["A", "B"].into_iter().enumerate() {
            if let Some(c) = self.cursors[i] {
                ui.menu_button(format!("Cursor {label} to…"), |ui| {
                    for (k, title) in ["Minimum", "Maximum", "Next Peak", "Next Trough"]
                        .into_iter()
                        .enumerate()
                    {
                        if ui.button(title).clicked() {
                            self.active = i;
                            self.apply(Action::Jump(k), c.curve, curves, sample);
                            ui.close();
                        }
                    }
                });
            }
        }
        if self.selected.is_some() && ui.button("Clear Selection").clicked() {
            self.apply(Action::Clear, 0, curves, sample);
            ui.close();
        }
    }
}
impl Dashboard {
    fn build_cache(&self, key: (Analysis, usize), shown: Vec<String>, rows: Vec<Output>) -> Cache {
        let root = self.plot.as_ref().unwrap();
        let mut cache = Cache {
            key,
            phase: self.phase,
            shown,
            rows,
            curves: vec![],
            errors: vec![],
            readings: BTreeMap::new(),
        };
        let log =
            root.analysis == Analysis::Ac && self.setup.spacing != sim::studies::Spacing::Linear;
        let family = root.analysis == Analysis::DcSweep;
        for (idx, p) in root.passes().enumerate() {
            if !family && idx != self.pass {
                continue;
            }
            let suffix = if family {
                p.varied
                    .iter()
                    .map(|(k, v)| format!(" · {k} = {v}"))
                    .collect::<String>()
            } else {
                String::new()
            };
            let chart = self.setup.chart(p);
            cache
                .errors
                .extend(chart.errors.into_iter().map(|e| format!("{e}{suffix}")));
            if !chart.measurements.is_empty() {
                cache.readings.insert(idx, chart.measurements);
            }
            for wave in chart.waves {
                let Some((i, row)) = cache
                    .rows
                    .iter()
                    .enumerate()
                    .find(|(_, o)| o.enabled && o.title() == wave.name)
                else {
                    continue;
                };
                let [r, g, b] = row.color;
                cache.curves.push(Curve {
                    plot: usize::from(row.plot),
                    axis: row.axis,
                    expression: Some(i),
                    legend: format!("{}{suffix}", wave.name),
                    pass: idx,
                    log: log && row.x.trim().is_empty(),
                    color: family_color(idx, Color32::from_rgb(r, g, b), family),
                    probe: None,
                    wave,
                });
            }
            for (j, label) in cache.shown.iter().enumerate() {
                let Some(t) = p.traces.iter().find(|t| t.label == *label) else {
                    continue;
                };
                let unit = if self.phase { "°" } else { trace_unit(label) };
                let y = if self.phase { &t.phase_deg } else { &t.values };
                cache.curves.push(Curve {
                    wave: Wave {
                        name: label.clone(),
                        x: if p.analysis == Analysis::OperatingPoint {
                            vec![]
                        } else {
                            p.axis.clone()
                        },
                        y: y.clone(),
                        x_unit: self.setup.axis_unit(p.analysis).into(),
                        unit: unit.into(),
                        physical: unit.into(),
                    },
                    plot: 65 + j,
                    axis: 1,
                    expression: None,
                    legend: format!("{label}{suffix}"),
                    pass: idx,
                    log,
                    color: family_color(idx, self.trace_color(label), family),
                    probe: self.probe_for(label),
                });
            }
        }
        cache
    }
    pub(super) fn cache_charts(&mut self) {
        let p = self.plot.as_ref().unwrap();
        let key = (p.analysis, self.pass);
        let shown = self.waveforms().unwrap_or_default();
        let rows = self
            .setup
            .outputs
            .get(&p.analysis)
            .cloned()
            .unwrap_or_default();
        if self.charts.cached.as_ref().is_some_and(|c| {
            c.key == key && c.phase == self.phase && c.shown == shown && c.rows == rows
        }) {
            return;
        }
        let cache = self.build_cache(key, shown, rows);
        let view = self.charts.state.entry(key).or_default();
        // A changed projection or hidden trace must not inherit a reading.
        let signature = cache
            .curves
            .iter()
            .map(|c| (c.legend.clone(), c.wave.unit.clone(), c.expression))
            .collect::<Vec<_>>();
        if view.signature != signature || view.rows != cache.rows {
            for marker in &mut view.cursors {
                *marker = marker.and_then(|m| {
                    let old = view.signature.get(m.curve)?;
                    if let Some(i) = old.2 {
                        let (a, b) = (view.rows.get(i)?, cache.rows.get(i)?);
                        if a.x != b.x || a.y != b.y {
                            return None;
                        }
                    }
                    let curve = signature.iter().position(|key| key == old)?;
                    Some(Cursor { curve, x: m.x })
                });
            }
            let pass = view
                .selected
                .and_then(|i| view.signature.get(i))
                .and_then(|old| signature.iter().position(|key| key == old))
                .map_or(self.pass, |i| cache.curves[i].pass);
            view.signature = signature;
            view.rows = cache.rows.clone();

            view.selected = cache.curves.iter().position(|c| c.pass == pass);
            view.message.clear();
        }
        self.charts.cached = Some(cache);
    }
    pub(super) fn sim_data(&mut self, ui: &mut egui::Ui) {
        self.cache_charts();
        let cache = self.charts.cached.as_ref().unwrap();
        let view = self.charts.state.get_mut(&cache.key).unwrap();
        let p = self.plot.as_ref().unwrap().passes().nth(self.pass).unwrap();
        let curves = &cache.curves;
        for e in &cache.errors {
            ui.colored_label(Color32::ORANGE, e);
        }
        if curves.is_empty() && cache.readings.is_empty() {
            return;
        }
        if curves.is_empty() {
            view.measurements = true;
        }
        let mut edit = None;
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Sim Data");
            ui.selectable_value(&mut view.measurements, false, "General");
            ui.selectable_value(&mut view.measurements, true, "Measurements");
            if ui.small_button("Clear Selection").clicked() {
                view.selected = None;
            }
        });
        if !view.message.is_empty() {
            ui.colored_label(Color32::ORANGE, &view.message);
        }
        if view.measurements {
            if let Some(i) = view.selected {
                let curve = &curves[i];
                ui.horizontal_wrapped(|ui| {
                    ui.label(&curve.legend);
                    if ui.button("Add Measurement").clicked() {
                        edit = Some((curve.expression, curve.wave.name.clone(), true));
                    }
                    if curve.expression.is_some() && ui.button("Edit Waveform").clicked() {
                        edit = Some((curve.expression, curve.wave.name.clone(), false));
                    }
                });
            }
            let pass = view.selected.map_or(self.pass, |i| curves[i].pass);
            if let Some(member) = self.plot.as_ref().and_then(|p| p.passes().nth(pass))
                && !member.varied.is_empty()
            {
                ui.strong(format!(
                    "Measurement pass {} · {}",
                    pass + 1,
                    member
                        .varied
                        .iter()
                        .map(|(k, v)| format!("{k} = {v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            for m in cache.readings.get(&pass).into_iter().flatten() {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&m.name);
                    ui.label(format!("{} · {}", m.source, m.kind.title()));
                    let idx = curves.iter().position(|c| {
                        c.expression.is_some() && c.wave.name == m.source && c.pass == pass
                    });
                    match &m.reading {
                        Ok(r) => {
                            ui.label(format!("{:.6e} {}", r.value, r.unit));
                            if let Some(x) = r.at {
                                ui.label(format!("at {x:.6e} {}", r.x_unit));
                            }
                            ui.weak(format!("{:.4e} … {:.4e} {}", r.from, r.to, r.x_unit));
                            if let Some(k) = idx
                                && ui.small_button("Show on chart").clicked()
                            {
                                view.selected = Some(k);
                                view.cursors = [r.from, r.to].map(|x| Some(Cursor { curve: k, x }));
                                view.measurements = false;
                            }
                        }
                        Err(e) => {
                            ui.colored_label(Color32::ORANGE, e);
                        }
                    }
                    if let Some(k) = idx
                        && ui.small_button("Edit").clicked()
                    {
                        edit = Some((curves[k].expression, String::new(), false));
                    }
                });
            }
        } else {
            general(ui, view, curves);
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, c) in curves.iter().enumerate() {
            groups.entry(c.plot).or_default().push(i);
        }
        let before = self.sample;
        for (group, indices) in groups {
            ui.push_id(group, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if group < 65 {
                        ui.strong(format!("Plot {group}"));
                    }
                    for &i in &indices {
                        let c = &curves[i];
                        let selected = view.selected == Some(i);
                        let text = egui::RichText::new(format!(
                            "{}{} · Y{}",
                            if selected { "● " } else { "" },
                            c.legend,
                            c.axis
                        ))
                        .color(c.color);
                        let r = ui.selectable_label(
                            selected,
                            if selected { text.strong() } else { text },
                        );
                        if r.clicked() {
                            view.selected = Some(i);
                        }
                        r.context_menu(|ui| {
                            if !c.wave.x.is_empty()
                                && let Some(a) = commands(ui, view.assigned(i))
                            {
                                view.apply(a, i, curves, self.sample);
                            }
                            if c.expression.is_some() && ui.button("Edit Waveform").clicked() {
                                edit = Some((c.expression, String::new(), false));
                                ui.close();
                            }
                            if let Some(label) = &c.probe
                                && ui.button("Cross Probe to Schematic").clicked()
                            {
                                self.locate = Some(label.clone());
                                ui.close();
                            }
                        });
                    }
                });
                if !curves[indices[0]].wave.x.is_empty() {
                    let response = draw(ui, curves, &indices, view, &mut self.sample);
                    waves::plot_menu(
                        &response,
                        p,
                        &mut add,
                        curves[indices[0]].probe.clone(),
                        &mut self.locate,
                    );
                } else {
                    for &i in &indices {
                        let w = &curves[i].wave;
                        ui.label(format!("{} = {:.6e} {}", w.name, w.y[0], w.unit));
                    }
                }
            });
        }
        if before != self.sample {
            self.measured.clear();
        }
        if p.analysis == Analysis::DcSweep
            && let Some(i) = view.selected
            && curves[i].pass != self.pass
        {
            let next = curves[i].pass;
            // Each family is one chart. Picking a member also changes the
            // active pass used for probes, limits and bench measurements.
            let state = self.charts.state.remove(&cache.key).unwrap();
            self.charts.state.insert((p.analysis, next), state);
            self.pass = next;
            self.measured.clear();
            ui.ctx().request_repaint();
        }
        let a = p.analysis;
        if let Some(i) = add
            && i != self.trace
        {
            self.stacked.insert(p.traces[i].label.clone());
            self.record_waveforms();
        }
        if let Some((row, label, append)) = edit {
            if let Some(i) = row {
                self.edit_output(a, i, true);
                if append && let Some(editor) = &mut self.studies.editor {
                    editor.append();
                }
            } else {
                self.add_measurement(a, &label);
            }
        }
    }
}
fn family_color(i: usize, color: Color32, family: bool) -> Color32 {
    if !family || i == 0 {
        return color;
    }
    egui::ecolor::Hsva::new((i as f32 * 0.618034).fract(), 0.64, 0.98, 1.).into()
}
fn general(ui: &mut egui::Ui, view: &View, curves: &[Curve]) {
    if let Some(i) = view.selected {
        let c = &curves[i];
        let w = &c.wave;
        if !w.x.is_empty() {
            let (mut min, mut max) = (0, 0);
            for j in 1..w.y.len() {
                if w.y[j] < w.y[min] {
                    min = j;
                }
                if w.y[j] > w.y[max] {
                    max = j;
                }
            }
            ui.label(format!(
                "{} · Minimum {:.5e} {} at {:.5e} {} · Maximum {:.5e} {} at {:.5e} {}",
                c.legend,
                w.y[min],
                w.unit,
                w.x[min],
                w.x_unit,
                w.y[max],
                w.unit,
                w.x[max],
                w.x_unit
            ));
        }
    }
    if view.cursors.iter().all(Option::is_none) {
        return;
    }
    ui.strong("Measurement Cursors");
    egui::Grid::new("cursor readings")
        .num_columns(3)
        .min_col_width(28.)
        .max_col_width((ui.available_width() / 3.).max(65.))
        .show(ui, |ui| {
            ui.label("Wave Name");
            ui.label("X");
            ui.label("Y");
            ui.end_row();
            for (i, m) in view.cursors.iter().enumerate() {
                if let Some(m) = m {
                    let c = &curves[m.curve];
                    let w = &c.wave;
                    ui.colored_label(COLORS[i], format!("{} · {}", ["A", "B"][i], c.legend));
                    ui.label(format!("{:.6e} {}", m.x, w.x_unit));
                    if let Ok(y) = w.sample(m.x) {
                        ui.label(format!("{y:.6e} {}", w.unit));
                    } else {
                        ui.label("Outside");
                    }
                    ui.end_row();
                }
            }
            if let [Some(a), Some(b)] = view.cursors {
                let (u, v) = (&curves[a.curve].wave, &curves[b.curve].wave);
                ui.label("B − A");
                if u.x_unit == v.x_unit {
                    ui.label(format!("{:.6e} {}", b.x - a.x, u.x_unit));
                } else {
                    ui.label("Different units");
                }
                if u.compatible_y(v)
                    && let (Ok(y), Ok(z)) = (u.sample(a.x), v.sample(b.x))
                {
                    ui.label(format!("{:.6e} {}", z - y, u.unit));
                } else {
                    ui.label("Different units");
                }
                ui.end_row();
            }
        });
    if let [Some(a), Some(b)] = view.cursors {
        let w = &curves[a.curve].wave;
        if a.curve == b.curve
            && let Ok(s) = w.statistics(a.x, b.x)
        {
            ui.horizontal_wrapped(|ui| {
                for (key, value) in [
                    ("Minimum", s.min.1),
                    ("Maximum", s.max.1),
                    ("Average", s.average),
                    ("AC RMS", s.ac_rms),
                    ("RMS", s.rms),
                ] {
                    ui.label(format!("{key} {value:.5e} {}", w.unit));
                }
            });
        }
        let frequency = 1. / (b.x - a.x).abs();
        if w.x_unit == "s" && curves[b.curve].wave.x_unit == "s" && frequency.is_finite() {
            ui.label(format!("Frequency {frequency:.6e} Hz"));
        }
    }
    ui.weak("Interpolated between sampled points · drag A/B tabs");
}
pub(super) fn tick(value: f64) -> String {
    if value == 0. {
        "0".into()
    } else if (0.01..10000.).contains(&value.abs()) {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
    } else {
        format!("{value:.2e}")
    }
}
fn draw(
    ui: &mut egui::Ui,
    curves: &[Curve],
    indices: &[usize],
    view: &mut View,
    sample: &mut usize,
) -> egui::Response {
    let first = &curves[indices[0]];
    let mut axes: BTreeMap<u16, (f64, f64, &str)> = BTreeMap::new();
    let log = indices.iter().all(|&i| curves[i].log);
    let project = |x: f64| if log { x.log10() } else { x };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &i in indices {
        let c = &curves[i];
        let w = &c.wave;
        let axis = axes
            .entry(c.axis)
            .or_insert((f64::INFINITY, f64::NEG_INFINITY, &w.unit));
        for &v in &w.y {
            axis.0 = axis.0.min(v);
            axis.1 = axis.1.max(v);
        }
        for &x in [w.x.first().unwrap(), w.x.last().unwrap()] {
            lo = lo.min(project(x));
            hi = hi.max(project(x));
        }
    }
    let reversed = first.wave.x[1] < first.wave.x[0];
    if reversed {
        std::mem::swap(&mut lo, &mut hi);
    }
    let height = if first.plot > 65 { 116. } else { 196. };
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        Sense::click_and_drag(),
    );
    let paint = ui.painter_at(rect);
    let background = probes::graph_background(first.color);
    paint.rect_filled(rect, 2., background);
    let area = egui::Rect::from_min_max(
        rect.min + egui::vec2(61., 21.),
        rect.max - egui::vec2(13., 21.),
    );
    let ink = if background.intensity() > 0.5 {
        Color32::from_gray(50)
    } else {
        Color32::from_gray(221)
    };
    let axis = view
        .selected
        .filter(|i| indices.contains(i))
        .map_or(first.axis, |i| curves[i].axis);
    let (y_min, y_max, y_unit) = axes[&axis];
    paint.text(
        rect.min + egui::vec2(3., 2.),
        egui::Align2::LEFT_TOP,
        format!("Y{axis} {y_unit}"),
        egui::FontId::proportional(11.),
        ink,
    );
    for i in 0..=2 {
        let f = f64::from(i) * 0.5;
        let x = lo * (1. - f) + hi * f;
        let x = if log { 10f64.powf(x) } else { x };
        let y = y_min * (1. - f) + y_max * f;
        if y_min != y_max || i == 1 {
            paint.text(
                Pos2::new(area.left() - 4., area.bottom() - area.height() * f as f32),
                egui::Align2::RIGHT_CENTER,
                tick(y),
                egui::FontId::proportional(11.),
                ink,
            );
        }
        if i != 1 || area.width() > 135. {
            let align = [
                egui::Align2::LEFT_TOP,
                egui::Align2::CENTER_TOP,
                egui::Align2::RIGHT_TOP,
            ][i as usize];
            paint.text(
                Pos2::new(area.left() + area.width() * f as f32, area.bottom() + 3.),
                align,
                tick(x),
                egui::FontId::proportional(11.),
                ink,
            );
        }
    }
    let grid = Stroke::new(
        1.,
        if background.intensity() > 0.5 {
            Color32::from_gray(209)
        } else {
            Color32::from_gray(61)
        },
    );
    for i in 0..=10 {
        paint.vline(
            area.left() + area.width() * i as f32 / 10.,
            area.y_range(),
            grid,
        );
        if i % 2 == 0 {
            paint.hline(
                area.x_range(),
                area.top() + area.height() * i as f32 / 10.,
                grid,
            );
        }
    }
    let pos = |c: &Curve, x: f64, y: f64| {
        let (min, max, _) = axes[&c.axis];
        Pos2::new(
            area.left() + area.width() * ((project(x) - lo) / (hi - lo)) as f32,
            area.bottom()
                - area.height()
                    * if min == max {
                        0.5
                    } else {
                        ((y - min) / (max - min)) as f32
                    },
        )
    };
    let nearest = |c: &Curve, x: f32| {
        let w = &c.wave;
        let distance = |k: usize| (pos(c, w.x[k], w.y[k]).x - x).abs();
        (0..w.x.len())
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
            .unwrap()
    };
    for &i in indices {
        let c = &curves[i];
        let w = &c.wave;
        let active = view.selected == Some(i);
        let color = if view.selected.is_none() || active || indices.len() == 1 {
            c.color
        } else {
            c.color.gamma_multiply(0.72)
        };
        paint.add(egui::Shape::line(
            w.x.iter().zip(&w.y).map(|(&x, &y)| pos(c, x, y)).collect(),
            Stroke::new(if active { 2. } else { 1.45 }, color),
        ));
    }
    let focus = view
        .selected
        .filter(|i| indices.contains(i))
        .unwrap_or(indices[0]);
    let c = &curves[focus];
    if (r.clicked() || r.dragged())
        && let Some(mouse) = r.interact_pointer_pos()
    {
        *sample = nearest(c, mouse.x);
        view.selected = Some(focus);
    }
    let w = &c.wave;
    let k = (*sample).min(w.x.len() - 1);
    paint.vline(
        pos(c, w.x[k], w.y[k]).x,
        area.y_range(),
        Stroke::new(1., probes::graph_cursor(background)),
    );
    for i in 0..2 {
        let Some(mut marker) = view.cursors[i] else {
            continue;
        };
        if !indices.contains(&marker.curve) {
            continue;
        }
        let c = &curves[marker.curve];
        let w = &c.wave;
        let Ok(y) = w.sample(marker.x) else {
            continue;
        };
        let p = pos(c, marker.x, y);
        let color = COLORS[i];
        for line in [
            [Pos2::new(p.x, area.top()), Pos2::new(p.x, area.bottom())],
            [Pos2::new(area.left(), p.y), Pos2::new(area.right(), p.y)],
        ] {
            paint.extend(egui::Shape::dashed_line(
                &line,
                Stroke::new(1., color),
                4.,
                3.,
            ));
        }
        let tab = egui::Rect::from_center_size(
            Pos2::new(p.x, rect.top() + 9. + 18. * i as f32),
            egui::vec2(18., 17.),
        );
        let hit = ui.interact(tab, r.id.with(i), Sense::click_and_drag());
        paint.rect_filled(tab, 3., color);
        paint.text(
            tab.center(),
            egui::Align2::CENTER_CENTER,
            ["A", "B"][i],
            egui::FontId::proportional(13.),
            Color32::BLACK,
        );
        if hit.clicked() || hit.dragged() {
            view.active = i;
            view.selected = Some(marker.curve);
        }
        if hit.dragged()
            && let Some(mouse) = hit.interact_pointer_pos()
        {
            let t = ((mouse.x - area.left()) / area.width()).clamp(0., 1.) as f64;
            let x = lo * (1. - t) + hi * t;
            let x = if log { 10f64.powf(x) } else { x };
            let end = *w.x.last().unwrap();
            marker.x = x.clamp(w.x[0].min(end), w.x[0].max(end));
            view.cursors[i] = Some(marker);
        }
        hit.context_menu(|ui| {
            if ui.button("Cursor Off").clicked() {
                view.cursors[i] = None;
                ui.close();
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "X {:.5e} {}{} · {:.5e} {}",
            w.x[k],
            w.x_unit,
            if log { " (log)" } else { "" },
            w.y[k],
            w.unit
        ));
        for (axis, (min, max, unit)) in axes {
            ui.weak(format!("Y{axis} [{min:.3e}, {max:.3e}] {unit}"));
        }
    });
    r
}
impl Views {
    pub(super) fn wave_menu(&mut self, ui: &mut egui::Ui, sample: usize) {
        if let Some(c) = &self.cached
            && let Some(view) = self.state.get_mut(&c.key)
        {
            view.menu(ui, &c.curves, sample);
        }
    }
    pub(super) fn raw_action(&mut self, label: &str, action: Action, sample: usize) {
        if let Some(c) = &self.cached
            && let Some(view) = self.state.get_mut(&c.key)
            && let Some(i) = c
                .curves
                .iter()
                .position(|v| v.expression.is_none() && v.wave.name == label && v.pass == c.key.1)
        {
            view.apply(action, i, &c.curves, sample);
        }
    }
}

#[test]
fn cursor_assignment_reversal_and_extrema() {
    let make = |name: &str| Curve {
        wave: Wave {
            name: name.into(),
            x: vec![3., 2., 1., 0.],
            y: vec![0., 2., -1., 1.],
            unit: "V".into(),
            physical: "V".into(),
            x_unit: "V".into(),
        },
        plot: 1,
        axis: 1,
        expression: None,
        pass: 0,
        legend: name.into(),
        log: false,
        probe: None,
        color: Color32::BLUE,
    };
    let curves = [make("A"), make("B")];
    let mut v = View::default();
    v.apply(Action::Assign(0), 0, &curves, 0);
    v.apply(Action::Jump(2), 0, &curves, 0);
    assert_eq!(v.cursors[0].unwrap().x, 2.);
    v.apply(Action::Jump(3), 0, &curves, 0);
    assert_eq!(v.cursors[0].unwrap().x, 1.);
    v.apply(Action::Assign(1), 0, &curves, 2);
    assert_eq!(v.cursors[1].unwrap().x, 1.);
    v.apply(Action::Assign(0), 1, &curves, 1);
    assert_eq!(v.assigned(1), [true, false]);
    v.apply(Action::Assign(0), 1, &curves, 2);
    assert!(v.cursors[0].is_none() && v.cursors[1].is_some());
    v.apply(Action::Off(1), 0, &curves, 0);
    assert!(v.cursors[1].is_none());
}
#[test]
fn family_measurements_follow_the_selected_curve() {
    let a = Analysis::DcSweep;
    let pass = |r, y| Plot {
        operating: None,
        more: vec![],
        varied: [("Part C2 [Ω]".into(), r)].into(),
        readings: vec![],
        comparisons: vec![],
        axis: vec![4., 6.],
        analysis: a,
        traces: vec![sim::Trace {
            label: "+5V [V]".into(),
            values: vec![1., y],
            phase_deg: vec![],
        }],
    };
    let mut root = pass(1000., 1.5);
    root.more.push(pass(3000., 3.));
    let mut d = Dashboard {
        plot: Some(root),
        ..Default::default()
    };
    d.setup.dc.push(Default::default());
    d.cache_charts();
    let key = (a, 0);
    d.charts.state.get_mut(&key).unwrap().selected = Some(1);
    d.setup.outputs.insert(
        a,
        vec![Output {
            y: "v(+5V)".into(),
            measurements: vec![Default::default()],
            ..Default::default()
        }],
    );
    d.cache_charts();
    let cache = d.charts.cached.as_ref().unwrap();
    let selected = d.charts.state[&key].selected.unwrap();
    let member = cache.curves[selected].pass;
    assert_eq!(member, 1);
    assert_eq!(
        cache.readings[&member][0].reading.as_ref().unwrap().value,
        3.
    );
    assert_eq!(cache.readings[&0][0].reading.as_ref().unwrap().value, 1.5);
}
