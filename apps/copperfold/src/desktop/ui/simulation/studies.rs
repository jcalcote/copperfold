use super::*;
use sim::studies::{Advanced, DcRow, Method, Spacing};
use std::collections::{BTreeMap, VecDeque};

#[derive(Default)]
pub(super) struct Studies {
    pub one: Option<Analysis>,
    pub running: Option<Analysis>,
    progress: std::sync::Arc<sim::analysis::Progress>,
    expected: usize,
    queue: VecDeque<(Analysis, sim::Deck)>,
    pub results: BTreeMap<Analysis, Plot>,
    status: BTreeMap<Analysis, String>,
    expanded: BTreeSet<Analysis>,
    settings: Option<(Advanced, bool)>,
    pub editor: Option<outputs::Editor>,
    pub selection: BTreeMap<Analysis, usize>,
}
impl Studies {
    pub fn reset(&mut self) {
        self.running = None;
        self.queue.clear();
        self.results.clear();
        self.status.clear();
    }
}
impl Dashboard {
    pub(super) fn start_studies(&mut self, one: Option<Analysis>) {
        let studies = one.map_or_else(|| self.setup.analyses(), |a| [a].into());
        if !self.data.allow_run(&studies) {
            return;
        }
        self.invalidate();
        let prepared = self.verify_now(studies);
        if prepared.is_empty() {
            return;
        }
        self.data.begin_run();
        for (a, result) in prepared {
            match result {
                Ok(deck) => {
                    self.circuit
                        .details
                        .push(format!("{} · {}", a.title(), deck.text));
                    self.studies.queue.push_back((a, deck));
                    self.studies.status.insert(a, "Queued".into());
                }
                Err(e) => {
                    self.studies.status.insert(a, format!("Failed · {e:#}"));
                }
            }
        }
        self.message.clear();
        self.next_study();
    }
    fn next_study(&mut self) {
        if let Some((a, deck)) = self.studies.queue.pop_front() {
            self.studies.running = Some(a);
            self.studies.status.insert(a, "Running…".into());
            self.studies.progress = Default::default();
            self.studies.expected = deck.expected();
            let progress = self.studies.progress.clone();
            let mut setup = self.setup.clone();
            setup.analysis = a;
            let active = self.targets.active_setup(&setup).map(|setup| {
                let catalog = setup
                    .parts
                    .iter()
                    .filter(|b| !b.instance.excluded)
                    .filter_map(|b| self.parts.get_key_value(&b.reference))
                    .map(|(k, p)| (k.clone(), p.clone()))
                    .collect();
                (setup, catalog)
            });
            let design = self.data.identity.clone();
            let project = self.circuit.project.clone();
            self.worker = Some(std::thread::spawn(move || {
                let (setup, catalog) = active?;
                let mut passes = vec![];
                let result = deck.run_into(&progress, &mut passes);
                if passes.is_empty() {
                    result?;
                    anyhow::bail!("No samples")
                }
                Ok(sim::data::Capture {
                    project,
                    design,
                    setup,
                    catalog,
                    passes,
                    expected: deck.expected(),
                    failure: result.err().map(|e| format!("{e:#}")),
                    decks: deck.inputs(),
                    date: jiff::Timestamp::try_from(std::time::SystemTime::now())?
                        .to_zoned_datetime(jiff::tz::TimeZone::system())
                        .strftime("%Y-%m-%d %H:%M:%S")
                        .to_string(),
                    solver: sim::solver().display().to_string(),
                })
            }));
        } else {
            self.data.end_run();
            let mut messages = vec![];
            for (a, status) in &self.studies.status {
                let line = format!("{} · {status}", a.title());
                if !status.starts_with("Complete") || !self.setup.warnings(*a).is_empty() {
                    messages.push(line.clone());
                }
                self.circuit.details.insert(0, line);
            }
            self.message = messages.join(" · ");
            if let Some((_, p)) = self.studies.results.pop_first() {
                self.install_plot(p);
                if self.placing.is_some() {
                    self.cancel_probe();
                }
                self.page = 2;
            }
        }
    }
    pub(super) fn poll_study(&mut self) {
        if !self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            return;
        }
        let result = self
            .worker
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Simulation stopped")));
        let Some(a) = self.studies.running.take() else {
            return;
        };
        let status = match result {
            Ok(capture) => {
                let mut status = capture.status();
                if capture.failure.is_none() {
                    let mut passes = capture.passes.clone();
                    let mut plot = passes.remove(0);
                    plot.more = passes;
                    self.studies.results.insert(a, plot);
                    for w in self.setup.warnings(a) {
                        status += &format!(" · {w}")
                    }
                }
                self.data.accept(capture, true);
                self.page = 2;
                status
            }
            Err(e) => format!("Failed · no data · {e:#}"),
        };
        self.studies.status.insert(a, status);
        self.next_study();
    }
    pub(super) fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.studies.progress.cancel();
            self.studies.queue.clear();
            if let Ok(Ok(capture)) = worker.join() {
                self.data.accept(capture, false);
            }
            self.studies.running = None;
            self.data.end_run();
        }
    }
    pub(super) fn progress_ui(&mut self, ui: &mut egui::Ui) {
        ui.spinner();
        ui.label(format!(
            "{} · {} / {}",
            self.studies.running.unwrap_or_default().title(),
            self.studies.progress.completed(),
            self.studies.expected
        ));
        if ui.button("Abort").clicked() {
            self.studies.progress.cancel();
            for (a, _) in self.studies.queue.drain(..) {
                self.studies.status.insert(a, "Aborted · no data".into());
            }
            self.message = "Stopping simulation…".into();
        }
    }
    fn install_plot(&mut self, plot: Plot) {
        self.phase = false;
        self.pass = 0;
        self.sample = 0;
        self.measured.clear();
        self.trace = plot
            .traces
            .iter()
            .position(|t| {
                self.setup
                    .probes
                    .iter()
                    .any(|net| t.label == format!("{net} [V]"))
            })
            .or_else(|| {
                plot.traces.iter().position(|t| {
                    self.setup
                        .differential
                        .iter()
                        .any(|[a, b]| t.label == format!("{a} − {b} [V]"))
                })
            })
            .or_else(|| {
                plot.traces
                    .iter()
                    .position(|t| self.setup.currents.iter().any(|p| t.label == p.label()))
            })
            .unwrap_or(0);
        self.empty = plot.traces.is_empty();
        self.default_trace = self.trace;
        if let Some(name) = self.setup.waveforms.first()
            && let Some(i) = plot.traces.iter().position(|t| &t.label == name)
        {
            self.trace = i;
        }
        self.stacked = self
            .setup
            .waveforms
            .iter()
            .filter(|name| {
                plot.traces.iter().any(|t| t.label == name.as_str())
                    && plot.traces[self.trace].label != name.as_str()
            })
            .cloned()
            .collect();
        self.plot = Some(plot);
    }
    pub(super) fn result_tabs(&mut self, ui: &mut egui::Ui) {
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            for a in Analysis::ALL {
                let selected = self.plot.as_ref().is_some_and(|p| p.analysis == a);
                if (selected || self.studies.results.contains_key(&a))
                    && self.worker.is_none()
                    && ui.selectable_label(selected, a.title()).clicked()
                    && !selected
                {
                    next = Some(a);
                }
            }
        });
        if let Some(a) = next
            && let Some(p) = self.studies.results.remove(&a)
        {
            if let Some(old) = self.plot.take() {
                self.studies.results.insert(old.analysis, old);
            }
            self.install_plot(p);
        }
        for (&a, status) in &self.studies.status {
            if status.starts_with("Failed") {
                ui.colored_label(Color32::ORANGE, format!("{} · {status}", a.title()));
            }
        }
        if self
            .plot
            .as_ref()
            .is_some_and(|p| p.analysis == Analysis::OperatingPoint)
        {
            self.op_controls(ui);
        }
    }

    pub(super) fn studies_ui(&mut self, ui: &mut egui::Ui) {
        ui.strong("3. Analysis Setup & Run");
        ui.weak("Check to include in F9 · Run solves one study");
        if !self.setup.excited() {
            ui.colored_label(
                Color32::ORANGE,
                "No stimulus · zero bias (AC needs excitation)",
            );
        }
        for a in Analysis::ALL {
            ui.push_id(a.title(), |ui| {
                let expanded = self.studies.expanded.contains(&a);
                let mut enabled = self.setup.analyses();
                let mut on = enabled.contains(&a);
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(5)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui
                                .checkbox(&mut on, "")
                                .on_hover_text("Include in F9")
                                .changed()
                            {
                                if on {
                                    enabled.insert(a);
                                } else {
                                    enabled.remove(&a);
                                }
                                self.setup.enabled = Some(enabled);
                            }
                            let title =
                                format!("{}  {}", if expanded { "−" } else { "+" }, a.title());
                            if ui
                                .selectable_label(expanded, egui::RichText::new(title).strong())
                                .clicked()
                            {
                                if expanded {
                                    self.studies.expanded.remove(&a);
                                } else {
                                    self.studies.expanded.insert(a);
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            self.worker.is_none() && !self.circuit.mismatch,
                                            egui::Link::new("Run"),
                                        )
                                        .clicked()
                                    {
                                        self.studies.one = Some(a);
                                    }
                                },
                            );
                        });
                    });
                if let Some(status) = self.studies.status.get(&a) {
                    if status.starts_with("Failed") {
                        ui.colored_label(Color32::ORANGE, status);
                    } else {
                        ui.weak(status);
                    }
                }
                if expanded {
                    match a {
                        Analysis::OperatingPoint => self.op_controls(ui),
                        Analysis::DcSweep => self.dc_setup(ui),
                        Analysis::Transient => self.transient_setup(ui),
                        Analysis::Ac => self.ac_setup(ui),
                    }
                    self.outputs_ui(ui, a);
                }
                ui.add_space(4.);
            });
        }
        self.variation_settings(ui);
        ui.horizontal_wrapped(|ui| {
            if ui.link("Sweep / Monte Carlo").clicked() {
                self.page = 1;
            }
            if ui
                .link("Settings")
                .on_hover_text("Advanced Analysis Settings")
                .clicked()
            {
                self.studies.settings = Some((self.setup.advanced.clone(), false));
            }
        });
        ui.weak("SPICE numbers · m/M = milli, meg = mega · 60u or 6e-5");
    }
    fn dc_setup(&mut self, ui: &mut egui::Ui) {
        let targets = self.setup.dc_targets();
        let options = targets.keys().cloned().collect();
        let mut count = 0;
        let mut remove = None;
        let mut swap = None;
        let len = self.setup.dc.len();
        self.fields.dc.resize_with(len, Default::default);
        for (i, row) in self.setup.dc.iter_mut().enumerate() {
            let f = &mut self.fields.dc[i];
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut row.enabled, "");
                    if row.enabled {
                        count += 1;
                    }
                    choose(ui, "target", &mut row.target, &options);
                    ui.label(targets.get(&row.target).copied().unwrap_or("Missing"));
                    if i > 0 && ui.small_button("Up").clicked() {
                        swap = Some((i, i - 1));
                    }
                    if i + 1 < len && ui.small_button("Down").clicked() {
                        swap = Some((i, i + 1));
                    }
                    if ui.small_button("×").clicked() {
                        remove = Some(i);
                    }
                });
                if row.enabled && count > 2 {
                    ui.colored_label(
                        Color32::ORANGE,
                        "Ignored · only the first two enabled parameters run",
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    f.number(ui, 0, "From", &mut row.from);
                    f.number(ui, 0, "To", &mut row.to);
                    f.number(ui, 0, "Step", &mut row.step);
                });
            });
        }
        let mut active = 0;
        for (r, f) in self.setup.dc.iter().zip(&mut self.fields.dc) {
            if r.enabled {
                active += 1;
            }
            if !r.enabled || active > 2 {
                *f = Default::default();
            }
        }
        if let Some(i) = remove {
            self.setup.dc.remove(i);
            self.fields.dc.remove(i);
        }
        if let Some((a, b)) = swap {
            self.setup.dc.swap(a, b);
            self.fields.dc.swap(a, b);
        }
        if ui.small_button("+ Add Parameter").clicked() {
            let target = targets
                .keys()
                .filter(|k| !self.setup.dc.iter().any(|r| r.target == **k))
                .min_by_key(|k| {
                    if k.starts_with("Source ") {
                        0
                    } else if k.starts_with("Part ") {
                        1
                    } else {
                        2
                    }
                })
                .cloned()
                .unwrap_or_default();
            self.setup.dc.push(DcRow {
                target,
                ..Default::default()
            });
        }
        ui.weak("First X · second family · 256 total points. For DC sources choose DC mode in Preparation.");
    }
    fn transient_setup(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.setup;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut s.period_mode, false, "Interval");
            ui.selectable_value(&mut s.period_mode, true, "Period");
        });
        ui.horizontal_wrapped(|ui| {
            self.fields.tran.number(ui, 0, "From (s)", &mut s.from);
            if s.period_mode {
                entry(ui, "Reference (Hz)", &mut s.frequency, 80.);
                let mut periods = f64::from(s.periods);
                let mut points = f64::from(s.points);
                self.fields.tran.number(ui, 0, "Periods", &mut periods);
                self.fields
                    .tran
                    .number(ui, 0, "Points / period", &mut points);
                s.periods = periods as u16;
                s.points = points as u16;
            } else {
                self.fields.tran.number(ui, 0, "To (s)", &mut s.stop);
                self.fields.tran.number(ui, 0, "Step (s)", &mut s.step);
            }
        });
        match s.transient() {
            Ok((step, stop)) => {
                ui.weak(format!("Nominal {step:.5e} s to {stop:.5e} s · adaptive samples · limit internal step in Settings"));
            }
            Err(e) => {
                ui.colored_label(Color32::ORANGE, format!("{e:#}"));
            }
        }
        ui.checkbox(&mut s.use_ic, "Use Initial Conditions · bypass bias");
        if s.use_ic {
            for b in &s.parts {
                let unit = match b.model {
                    Model::Capacitor => "V",
                    Model::Inductor => "A",
                    _ => continue,
                };
                ui.push_id(&b.reference, |ui| {
                    let mut raw = s
                        .initial
                        .get(&b.reference)
                        .cloned()
                        .unwrap_or_else(|| "0".into());
                    ui.horizontal_wrapped(|ui| {
                        if entry(ui, &format!("{} ({unit})", b.reference), &mut raw, 100.).changed()
                        {
                            s.initial.insert(b.reference.clone(), raw);
                        }
                    });
                });
            }
            let missing: Vec<_> = s
                .initial
                .keys()
                .filter(|name| {
                    !s.parts.iter().any(|b| {
                        &b.reference == *name
                            && matches!(b.model, Model::Capacitor | Model::Inductor)
                    })
                })
                .cloned()
                .collect();
            for key in missing {
                if ui
                    .small_button(format!("Remove missing IC · {key}"))
                    .clicked()
                {
                    s.initial.remove(&key);
                }
            }
            ui.weak("First sample follows t=0 · unspecified values start at zero");
        }
    }
    fn ac_setup(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.setup;
        ui.horizontal_wrapped(|ui| {
            for kind in [Spacing::Linear, Spacing::Decade, Spacing::Octave] {
                ui.selectable_value(&mut s.spacing, kind, format!("{kind:?}"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            self.fields.ac.number(ui, 0, "Start (Hz)", &mut s.start_hz);
            self.fields.ac.number(ui, 0, "End (Hz)", &mut s.end_hz);
            let mut n = f64::from(s.per_decade);
            self.fields.ac.number(
                ui,
                0,
                match s.spacing {
                    Spacing::Linear => "Total points",
                    Spacing::Decade => "Points / decade",
                    Spacing::Octave => "Points / octave",
                },
                &mut n,
            );
            s.per_decade = n as u16;
        });
        for (i, src) in s
            .sources
            .iter_mut()
            .enumerate()
            .filter(|(_, s)| s.enabled && s.drive.control.is_none())
        {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(src.name(i));
                    if src.drive.stimulus.is_empty() {
                        self.fields
                            .ac
                            .number(ui, i + 1, "AC magnitude", &mut src.ac);
                        self.fields
                            .ac
                            .number(ui, i + 1, "AC phase (°)", &mut src.params.ac_phase);
                    } else {
                        ui.weak(format!(
                            "Edit stimulus {} in Preparation",
                            src.drive.stimulus
                        ));
                    }
                })
            });
        }
    }
    pub(super) fn study_dialogs(&mut self, owner: &egui::Ui) {
        let ctx = owner.ctx();
        self.expression_dialog(owner);
        let Some((mut settings, mut general)) = self.studies.settings.take() else {
            return;
        };
        let mut close = false;
        let response = crate::desktop::surface::dialog(ctx, "advanced analysis").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 50.).clamp(240., 570.));
            ui.heading("Advanced Analysis Settings");
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut general, false, "Global Parameters");
                ui.selectable_value(&mut general, true, "Advanced");
            });
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 210.).max(90.))
                .show(ui, |ui| {
                    if general {
                        advanced(ui, &mut settings, &self.setup);
                    } else {
                        parameters(ui, &mut settings, &self.setup, &self.parts);
                    }
                });
            let valid = settings
                .options()
                .and_then(|_| settings.catalog(&self.parts, &self.setup));
            if let Err(e) = &valid {
                ui.colored_label(Color32::ORANGE, format!("{e:#}"));
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(valid.is_ok(), egui::Button::new("OK"))
                    .clicked()
                {
                    self.setup.advanced = settings.clone();
                    close = true;
                }
                close |= ui.button("Cancel").clicked();
            });
        });
        panel_groups::own_dialog(owner, &response.response);
        if !close && !response.should_close() {
            self.studies.settings = Some((settings, general));
        }
    }
}

pub(super) fn entry(
    ui: &mut egui::Ui,
    label: &str,
    raw: &mut String,
    width: f32,
) -> egui::Response {
    if !label.is_empty() {
        ui.label(label);
    }
    ui.add(egui::TextEdit::singleline(raw).desired_width(width))
}
fn advanced(ui: &mut egui::Ui, a: &mut Advanced, s: &Setup) {
    ui.label(format!("Reference {} · change in Preparation", s.ground));
    ui.horizontal_wrapped(|ui| {
        ui.label("Integration");
        for kind in [Method::Default, Method::Gear, Method::Trapezoidal] {
            ui.selectable_value(&mut a.method, kind, format!("{kind:?}"));
        }
    });
    ui.weak("Blank uses ngspice defaults · switched models default to Gear 2");
    for (key, raw, description) in [
        (
            "Temperature",
            &mut a.temperature,
            "°C · > −273.15 to 1000 · default 27",
        ),
        (
            "Max step",
            &mut a.max_step,
            "Maximum transient solver step · 1e−18 to 1e15 s",
        ),
        ("RELTOL", &mut a.reltol, "Relative error · 1e−12 to 0.1"),
        ("ABSTOL", &mut a.abstol, "Current error · 1e−30 to 1 A"),
        ("VNTOL", &mut a.vntol, "Voltage error · 1e−30 to 1 V"),
        ("ITL1", &mut a.itl1, "DC iteration limit · 1 to 10000"),
        (
            "ITL4",
            &mut a.itl4,
            "Transient iteration limit · 1 to 10000",
        ),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([95., 20.], egui::Label::new(key));
            entry(ui, "", raw, 90.);
            ui.weak(description);
            if !raw.is_empty() && ui.small_button("Clear").clicked() {
                raw.clear();
            }
        });
    }
    if ui.button("Clear solver overrides").clicked() {
        *a = Advanced {
            globals: std::mem::take(&mut a.globals),
            values: std::mem::take(&mut a.values),
            ..Default::default()
        };
    }
}
fn parameters(ui: &mut egui::Ui, a: &mut Advanced, s: &Setup, parts: &Catalog) {
    ui.label("Name                         Expression                  Evaluated value");
    let mut remove = None;
    let resolved = sim::expressions::globals(&a.globals);
    for (i, g) in a.globals.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                entry(ui, "", &mut g.name, 105.);
                entry(ui, "", &mut g.value, 130.);
                if let Ok(map) = &resolved
                    && let Some((v, u)) = map.get(&g.name.to_ascii_lowercase())
                {
                    ui.label(format!("{v} {u}"));
                } else {
                    ui.colored_label(Color32::ORANGE, "Check expression");
                }
                if ui.small_button("Delete").clicked() {
                    remove = Some(i);
                }
            })
        });
    }
    if let Some(i) = remove {
        a.globals.remove(i);
    }
    if ui.small_button("+ Add Parameter").clicked() {
        a.globals.push(Default::default());
    }
    ui.separator();
    ui.strong("Passive value overrides");
    ui.weak("Setup only · blank inherits schematic · {3*base} · m/M milli, meg mega");
    for b in &s.parts {
        let unit = match b.model {
            Model::Resistor => "Ω",
            Model::Capacitor => "F",
            Model::Inductor => "H",
            _ => continue,
        };
        ui.push_id(&b.reference, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut text = a.values.get(&b.reference).cloned().unwrap_or_default();
                if entry(ui, &b.reference, &mut text, 125.).changed() {
                    if text.trim().is_empty() {
                        a.values.remove(&b.reference);
                    } else {
                        a.values.insert(b.reference.clone(), text.clone());
                    }
                }
                if text.is_empty() {
                    if let Some(p) = parts.get(&b.reference) {
                        ui.weak(format!("Schematic · {}", p.value));
                    }
                } else if let Ok(globals) = &resolved {
                    match sim::expressions::override_value(&text, &b.model, globals) {
                        Ok(v) => {
                            ui.label(format!("= {v} {unit}"));
                        }
                        Err(e) => {
                            ui.colored_label(Color32::ORANGE, format!("{e:#}"));
                        }
                    }
                }
            })
        });
    }
    let missing: Vec<_> = a
        .values
        .keys()
        .filter(|key| {
            !s.parts.iter().any(|b| {
                &b.reference == *key
                    && matches!(
                        b.model,
                        Model::Resistor | Model::Capacitor | Model::Inductor
                    )
            })
        })
        .cloned()
        .collect();
    for key in missing {
        if ui
            .small_button(format!("Remove missing override · {key}"))
            .clicked()
        {
            a.values.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dashboard() -> Dashboard {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let state =
            eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
                .unwrap();
        let (parts, targets) = sim::schematic_targets(&state);
        let setup = sim::load(&root.join("simulation/power-io-bypass.edasim")).unwrap();
        Dashboard {
            parts,
            targets,
            setup,
            ..Default::default()
        }
    }
    fn finish(d: &mut Dashboard) {
        let start = std::time::Instant::now();
        while d.worker.is_some() {
            assert!(start.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(10));
            d.poll_study();
        }
    }
    #[test]
    #[ignore = "requires ngspice"]
    fn independent_validation_combined_results_and_stale_worker() {
        let mut d = dashboard();
        d.setup.enabled = Some(Analysis::ALL.into());
        d.setup.dc = vec![DcRow {
            to: 1.,
            step: 0.5,
            ..Default::default()
        }];
        d.setup.end_hz = 0.;
        d.start_studies(None);
        finish(&mut d);
        assert!(d.studies.status[&Analysis::Ac].contains("Failed"));
        assert_eq!(d.studies.results.len(), 2, "{:?}", d.studies.status);
        assert!(d.plot.as_ref().unwrap().operating.is_some());
        d.setup.end_hz = 100000.;
        d.start_studies(None);
        finish(&mut d);
        assert_eq!(d.studies.results.len(), 3, "{:?}", d.studies.status);
        let old = d.setup.clone();
        d.setup
            .outputs
            .entry(Analysis::Ac)
            .or_default()
            .push(sim::expressions::Output {
                y: "v(+5V)".into(),
                ..Default::default()
            });
        assert!(!d.remember_edit(old));
        assert!(d.plot.is_some());
        d.setup.enabled = Some(BTreeSet::new());
        d.start_studies(None);
        assert!(d.plot.is_none() && d.worker.is_none() && d.message.contains("Enable"));
        d.start_studies(Some(Analysis::Ac));
        finish(&mut d);
        assert_eq!(d.plot.as_ref().unwrap().analysis, Analysis::Ac);
        assert!(d.setup.analyses().is_empty());
        d.start_studies(Some(Analysis::Ac));
        let old = d.setup.clone();
        d.setup.sources[0].dc = 2.;
        assert!(d.remember_edit(old));
        d.poll_study();
        assert!(d.worker.is_none() && d.plot.is_none() && d.studies.results.is_empty());
    }
    #[test]
    #[ignore = "requires ngspice"]
    fn zero_bias_without_stimulus_has_a_warning() {
        let mut d = dashboard();
        d.setup.sources.clear();
        assert!(
            d.targets
                .study(&d.parts, &d.setup, Analysis::OperatingPoint)
                .is_err()
        );
        d.setup.parts.truncate(1);
        d.setup.ground = "LED_A".into();
        d.start_studies(Some(Analysis::OperatingPoint));
        finish(&mut d);
        assert!(d.message.contains("zero bias"), "{}", d.message);
        let p = d.plot.unwrap();
        assert!(p.operating.unwrap().volts.values().all(|v| *v == 0.));
        assert!(d.targets.study(&d.parts, &d.setup, Analysis::Ac).is_err());
    }

    #[test]
    fn verify_and_save_use_effective_analyses_even_without_a_source() {
        let mut d = dashboard();
        d.setup.enabled = Some([Analysis::OperatingPoint].into());
        d.setup.analysis = Analysis::Ac;
        d.setup.end_hz = 0.;
        d.setup.limits.push(sim::analysis::Limit {
            trace: "+5V [V]".into(),
            min: -1.,
            max: 1.,
        });
        for passive in [false, true] {
            if passive {
                d.setup.parts.truncate(1);
                d.setup.ground = "LED_A".into();
                d.setup.sources.clear();
            }
            d.check_saved_studies().unwrap();
            assert!(d.verify_now(d.setup.analyses())[0].1.is_ok());
            assert!(
                d.circuit
                    .details
                    .iter()
                    .any(|l| l.contains("Operating Point · verified"))
            );
            if passive {
                assert!(d.message.contains("zero bias"));
            }
        }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("active.cfsim");
        sim::save(&path, &d.setup).unwrap();
        assert!(d.read(path));
        d.check_saved_studies().unwrap();
        d.setup.enabled = Some([Analysis::Ac, Analysis::OperatingPoint].into());
        assert!(d.check_saved_studies().is_err());
        assert_eq!(d.verify_now(d.setup.analyses()).len(), 2);
        assert!(d.message.contains("AC Sweep"));
    }
}
