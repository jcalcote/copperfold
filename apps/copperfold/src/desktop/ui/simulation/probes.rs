use super::*;
use sim::{PinMode, ProbeStyle, difference_label};

#[derive(Default)]
pub(super) struct ProbeEditor {
    pub selected: Option<String>,
    pub retarget: Option<String>,
    pub first: Option<(Id, Point, String)>,
    pub paused: bool,
    pub style: ProbeStyle,
    pub drag: Option<(String, Vec2)>,
    filter: Option<ProbeTool>,
    preview_hidden: bool,
    pub omitted: usize,
}

impl ProbeTool {
    pub(super) const ALL: [(Self, &'static str); 4] = [
        (Self::Voltage, "Voltage"),
        (Self::Current, "Current"),
        (Self::Power, "Power"),
        (Self::Difference, "Voltage Difference"),
    ];
    pub(super) fn terminal(self) -> bool {
        matches!(self, Self::Power | Self::Current)
    }
}

pub(super) fn color(setup: &Setup, label: &str) -> Color32 {
    let [r, g, b] = setup
        .display
        .styles
        .get(label)
        .and_then(|s| s.color)
        .unwrap_or_else(|| default_color(label));
    Color32::from_rgb(r, g, b)
}

// Preserve the assigned sRGB color on both paper and plot. Choose the
// higher contrast of white and black using linear-light relative luminance.
pub(super) fn contrast(color: Color32) -> Color32 {
    let c = egui::Rgba::from(color);
    if 0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}
pub(super) fn graph_background(color: Color32) -> Color32 {
    if contrast(color) == Color32::WHITE {
        Color32::from_gray(247)
    } else {
        Color32::from_rgb(11, 24, 38)
    }
}

pub(super) fn graph_cursor(background: Color32) -> Color32 {
    if background.intensity() > 0.5 {
        Color32::from_rgb(157, 75, 0)
    } else {
        Color32::YELLOW
    }
}

#[test]
fn probe_colors_keep_contrast_on_sheet_and_graph() {
    for c in [
        Color32::WHITE,
        Color32::from_gray(253),
        Color32::BLACK,
        Color32::from_gray(5),
    ] {
        assert_ne!(contrast(c), contrast(contrast(c)));
        let bg = graph_background(c);
        assert!((bg.intensity() - c.intensity()).abs() > 0.8);
        assert!((bg.intensity() - graph_cursor(bg).intensity()).abs() > 0.5);
    }
}

fn default_color(label: &str) -> [u8; 3] {
    if label.ends_with("[A]") {
        [15, 157, 161]
    } else if label.ends_with("[W]") {
        [177, 87, 209]
    } else if label.contains(" − ") {
        [46, 124, 235]
    } else {
        [221, 63, 49]
    }
}

pub(super) fn number_unit(v: f64, label: &str) -> String {
    let (scale, prefix) = match v.abs() {
        0. => (1., ""),
        x if x < 1e-9 || x >= 1e6 => return format!("{v:.3e} {}", unit(label)),
        x if x < 1e-6 => (1e9, "n"),
        x if x < 1e-3 => (1e6, "µ"),
        x if x < 1. => (1e3, "m"),
        x if x >= 1e3 => (1e-3, "k"),
        _ => (1., ""),
    };
    format!("{:.3} {prefix}{}", v * scale, unit(label))
}
fn unit(label: &str) -> &str {
    label
        .rsplit_once(' ')
        .map_or(label, |(_, u)| u)
        .trim_matches(['[', ']'])
}

fn style_ui(ui: &mut egui::Ui, style: &mut ProbeStyle, label: &str, value: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Name");
        ui.add(
            egui::TextEdit::singleline(&mut style.alias)
                .hint_text(label)
                .desired_width(125.)
                .char_limit(48),
        );
        let mut rgb = style.color.unwrap_or_else(|| default_color(label));
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            style.color = Some(rgb)
        }
        ui.checkbox(&mut style.hide_name, "Hide name");
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Value");
        ui.strong(value);
        ui.checkbox(&mut style.hide_value, "Hide value");
    });
}

impl Dashboard {
    fn shows_operating(&self) -> bool {
        self.setup.analyses().contains(&Analysis::OperatingPoint)
            || self
                .plot
                .as_ref()
                .is_some_and(|p| p.analysis == Analysis::OperatingPoint)
    }
    pub(super) fn probe_rows(&self) -> Vec<(ProbeTool, String)> {
        let mut rows = vec![];
        for n in &self.setup.probes {
            rows.push((ProbeTool::Voltage, format!("{n} [V]")));
        }
        for pin in &self.setup.currents {
            let mode = self.setup.pin_modes.get(&pin.label());
            if mode != Some(&PinMode::Power) {
                rows.push((ProbeTool::Current, pin.label()))
            }
            if matches!(mode, Some(PinMode::Both | PinMode::Power))
                || (mode.is_none() && self.shows_operating())
            {
                rows.push((ProbeTool::Power, pin.power_label()))
            }
        }
        for pair in &self.setup.differential {
            rows.push((ProbeTool::Difference, difference_label(pair)))
        }
        rows
    }
    pub(super) fn disabled(&self, label: &str) -> bool {
        self.setup.disabled_probes.contains(label)
            || self.setup.currents.iter().any(|p| {
                p.power_label() == label
                    && if self.setup.pin_modes.contains_key(&p.label()) {
                        !self.setup.measures_power(p)
                    } else {
                        !self.shows_operating() || !self.setup.measures_current(p)
                    }
            })
    }
    pub(super) fn set_enabled(&mut self, label: &str, on: bool) {
        if let Some(p) = self
            .setup
            .currents
            .iter()
            .find(|p| p.label() == label || p.power_label() == label)
            && !self.setup.pin_modes.contains_key(&p.label())
            && self.shows_operating()
        {
            if self.disabled(&p.power_label()) {
                self.setup.disabled_probes.insert(p.power_label());
            }
            self.setup.pin_modes.insert(p.label(), PinMode::Both);
        }
        if on {
            self.setup.disabled_probes.remove(label);
        } else {
            self.setup.disabled_probes.insert(label.into());
        }
    }
    pub(super) fn remove_probe(&mut self, label: &str) {
        if let Some(p) = self
            .setup
            .currents
            .iter()
            .find(|p| p.label() == label || p.power_label() == label)
            .cloned()
        {
            let current = label == p.label();
            let other = if current { p.power_label() } else { p.label() };
            if self.probe_rows().iter().any(|(_, l)| l == &other) {
                if self.disabled(&other) {
                    self.setup.disabled_probes.insert(other);
                }
                self.setup.pin_modes.insert(
                    p.label(),
                    if current {
                        PinMode::Power
                    } else {
                        PinMode::Current
                    },
                );
            } else {
                self.setup.probe_links.remove(&p.label());
                self.setup.current_anchors.remove(&p.label());
                self.setup.pin_modes.remove(&p.label());
                self.setup.currents.retain(|other| other != &p);
                self.forget_trace(&other);
            }
        } else if self
            .setup
            .differential
            .iter()
            .any(|p| difference_label(p) == label)
        {
            self.setup
                .differential
                .retain(|p| difference_label(p) != label);
            self.setup.difference_anchors.remove(label);
        } else if let Some(net) = label.strip_suffix(" [V]") {
            self.remove_voltage(net);
        }
        self.forget_trace(label);
        if self.probe.selected.as_deref() == Some(label) {
            self.probe.selected = None;
        }
    }

    // Physical voltage anchors can follow a renamed island after scope splitting.
    pub(super) fn resolved(&self, label: &str) -> Option<String> {
        if let Some(pair) = self
            .setup
            .differential
            .iter()
            .find(|p| difference_label(p) == label)
            && let Some(anchors) = self.setup.difference_anchors.get(label)
        {
            let mut names = pair.clone();
            for (n, &(id, pt)) in names.iter_mut().zip(anchors) {
                *n = self.targets.anchored_net(n, id, pt)?.into();
            }
            return Some(difference_label(&names));
        }
        if let Some(n) = label.strip_suffix(" [V]")
            && let Some(&(id, pt)) = self.setup.voltage_anchors.get(n)
        {
            return Some(format!("{} [V]", self.targets.anchored_net(n, id, pt)?));
        }
        Some(label.into())
    }
    pub(super) fn probe_for(&self, trace: &str) -> Option<String> {
        let mut labels = self
            .probe_rows()
            .into_iter()
            .map(|(_, l)| l)
            .filter(|l| !self.disabled(l) && self.resolved(l).as_deref() == Some(trace));
        let label = labels.next()?;
        labels.next().is_none().then_some(label)
    }
    pub(super) fn trace_color(&self, trace: &str) -> Color32 {
        self.probe_for(trace)
            .map_or(Color32::LIGHT_GREEN, |l| color(&self.setup, &l))
    }
    fn captured(&self, label: &str) -> Option<(&Plot, &sim::Trace)> {
        if self.disabled(label) {
            return None;
        }
        let trace = self.resolved(label)?;
        let p = self.plot.as_ref()?.passes().nth(self.pass)?;
        Some((p, p.traces.iter().find(|t| t.label == trace)?))
    }
    pub(super) fn last_value(&self, label: &str) -> Option<String> {
        let (_, t) = self.captured(label)?;
        let mut v = number_unit(*t.values.last()?, label);
        if let Some(phi) = t.phase_deg.last() {
            v += &format!(" ∠{phi:.2}°");
        }
        Some(v)
    }
    pub(super) fn probe_list(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Probes");
                ui.checkbox(&mut self.hidden, "Hide on schematic");
                let name = ProbeTool::ALL
                    .iter()
                    .find_map(|(k, n)| (Some(*k) == self.probe.filter).then_some(*n))
                    .unwrap_or("All types");
                egui::ComboBox::from_id_salt("types")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.probe.filter, None, "All types");
                        for (tool, name) in ProbeTool::ALL {
                            ui.selectable_value(&mut self.probe.filter, Some(tool), name);
                        }
                    });
            });
            for (kind, label) in self.probe_rows() {
                if self.probe.filter.is_some_and(|t| t != kind) {
                    continue;
                }
                ui.push_id(&label, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut on = !self.disabled(&label);
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text("Enable probe")
                            .changed()
                        {
                            self.set_enabled(&label, on);
                        }
                        let style = self.setup.display.styles.get(&label);
                        let name = style
                            .map(|s| &s.alias)
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&label);
                        if ui
                            .link(name)
                            .on_hover_text(format!("{label} · locate and inspect"))
                            .clicked()
                        {
                            self.probe.selected = Some(label.clone());
                            self.locate = Some(label.clone());
                        }
                        let rgb = color(&self.setup, &label).to_array();
                        let mut rgb = [rgb[0], rgb[1], rgb[2]];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            self.setup
                                .display
                                .styles
                                .entry(label.clone())
                                .or_default()
                                .color = Some(rgb);
                        }
                        if ui.small_button("×").on_hover_text("Remove probe").clicked() {
                            self.remove_probe(&label);
                        }
                    });
                    if let Some(now) = self.resolved(&label)
                        && now != label
                    {
                        ui.label(format!("Probe follows anchor to {now}"));
                    }
                    if kind == ProbeTool::Power
                        && self.setup.analyses().contains(&Analysis::Ac)
                        && !self.disabled(&label)
                    {
                        ui.colored_label(
                            Color32::ORANGE,
                            "Disable Power for AC or choose DC or Transient",
                        );
                    }
                });
            }
            self.probe_menu(ui, "+ Add");
        });
    }
    pub(super) fn op_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Display on schematic");
            for (on, name) in self
                .setup
                .display
                .operating
                .iter_mut()
                .zip(["Voltage", "Power", "Current"])
            {
                ui.toggle_value(on, name);
            }
        });
        if self.setup.display.operating.contains(&true) {
            ui.weak(format!("Device total · current out · {} omitted (current generators, off sheet or no space)",self.probe.omitted));
        }
    }
    pub(super) fn probe_window(&mut self, ctx: &egui::Context) {
        let paused = self.probe.paused;
        let label = if paused {
            match self.placing {
                Some(ProbeTool::Current) => "Current [A]",
                Some(ProbeTool::Power) => "Power [W]",
                Some(ProbeTool::Difference) => "VD+ − VD− [V]",
                _ => "Voltage [V]",
            }
            .into()
        } else if let Some(l) = self.probe.selected.clone() {
            l
        } else {
            return;
        };
        let kind = self
            .probe_rows()
            .into_iter()
            .find_map(|(k, l)| (l == label).then_some(k));
        if !paused && kind.is_none() {
            self.probe.selected = None;
            return;
        }
        let mut open = true;
        let mut close = false;
        crate::desktop::surface::tool("Properties · Simulation Probe")
            .id(egui::Id::unique("probe properties"))
            .open(&mut open)
            .default_width(320.)
            .min_width(225.)
            .default_height(315.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.strong("Probe");
                if paused {
                    ui.label("Paused · apply to next placement");
                    style_ui(ui, &mut self.probe.style, &label, "—");
                    if ui.button("Resume").clicked() {
                        close = true;
                    }
                    return;
                }
                let old = self.setup.clone();
                let value = self.last_value(&label).unwrap_or_else(|| {
                    if self.disabled(&label) {
                        "Disabled"
                    } else {
                        "Run · F9"
                    }
                    .into()
                });
                let mut style = self
                    .setup
                    .display
                    .styles
                    .get(&label)
                    .cloned()
                    .unwrap_or_default();
                let prior = style.clone();
                style_ui(ui, &mut style, &label, &value);
                if prior != style {
                    self.setup.display.styles.insert(label.clone(), style);
                }
                let location = self
                    .resolved(&label)
                    .unwrap_or_else(|| "Missing anchor".into());
                ui.label(format!("Location · {location}"));
                if let Some(pin) = self
                    .setup
                    .currents
                    .iter()
                    .find(|p| p.label() == label || p.power_label() == label)
                {
                    if let Some(net) = self
                        .parts
                        .get(&pin.reference)
                        .and_then(|part| part.pins.get(&pin.pin))
                    {
                        ui.label(format!(
                            "{} pin {} · {net} · positive inward",
                            pin.reference, pin.pin
                        ));
                    }
                    if self
                        .setup
                        .parts
                        .iter()
                        .any(|b| b.reference == pin.reference && matches!(b.model, Model::Spice(_)))
                    {
                        ui.label("Copperfold extension · external model terminal only");
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let mut on = !self.disabled(&label);
                    if ui.checkbox(&mut on, "Enabled").changed() {
                        self.set_enabled(&label, on);
                    }
                    if ui.button("Retarget").clicked() {
                        self.requested = kind;
                        self.probe.retarget = Some(label.clone());
                        close = true;
                    }
                    if ui.button("Delete").clicked() {
                        self.remove_probe(&label);
                        close = true;
                    }
                });
                self.remember(old);
                if !close && ui.link("Back to Results").clicked() {
                    self.show_trace(&label);
                    close = true;
                }
                ui.collapsing("Plot", |ui| {
                    if ui
                        .link(if self.probe.preview_hidden {
                            "Show preview"
                        } else {
                            "Hide preview"
                        })
                        .clicked()
                    {
                        self.probe.preview_hidden = !self.probe.preview_hidden;
                    }
                    if self.probe.preview_hidden {
                        return;
                    }
                    let Some((p, t)) = self.captured(&label) else {
                        ui.label(value);
                        return;
                    };
                    if p.analysis == Analysis::OperatingPoint {
                        ui.label(format!("DC · {value}"));
                        return;
                    }
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 110.),
                        Sense::hover(),
                    );
                    let paint = ui.painter_at(rect);
                    paint.rect_filled(rect, 2., graph_background(color(&self.setup, &label)));
                    let (min, max) = t
                        .values
                        .iter()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                            (lo.min(v), hi.max(v))
                        });
                    let x = |i: usize| {
                        if p.analysis == Analysis::Ac
                            && self.setup.spacing != sim::studies::Spacing::Linear
                        {
                            p.axis[i].log10()
                        } else {
                            p.axis[i]
                        }
                    };
                    let points = t
                        .values
                        .iter()
                        .enumerate()
                        .map(|(i, y)| {
                            Pos2::new(
                                rect.left()
                                    + rect.width()
                                        * ((x(i) - x(0)) / (x(p.axis.len() - 1) - x(0))) as f32,
                                rect.bottom()
                                    - 5.
                                    - (rect.height() - 10.)
                                        * if min == max {
                                            0.5
                                        } else {
                                            ((y - min) / (max - min)) as f32
                                        },
                            )
                        })
                        .collect();
                    paint.add(egui::Shape::line(
                        points,
                        Stroke::new(1.6, color(&self.setup, &label)),
                    ));
                    ui.label(format!("Last · {value}    {min:.3e} … {max:.3e}"));
                });
            });
        if !open || close {
            self.probe.paused = false;
            self.probe.selected = None;
        }
    }
}
