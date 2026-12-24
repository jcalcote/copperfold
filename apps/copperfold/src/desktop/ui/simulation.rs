use super::*;

mod analysis;
mod circuit;
mod fields;
mod generators;
pub(super) use generators::GENERICS;
mod files;
mod libraries;
mod markers;
mod models;
mod probes;
mod review;
mod sources;
mod waves;
#[derive(Clone, Copy, PartialEq)]
enum ProbeTool {
    Voltage,
    Current,
    Power,
    Difference,
}

use eda_engine::simulation::{
    self as sim, Analysis, Binding, Catalog, Fit, Model, Plot, Setup, Source,
};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Default)]
pub(super) struct Dashboard {
    pub open: bool,
    circuit: circuit::CircuitView,
    pub(super) library: libraries::Library,
    review: review::Review,
    reveal_review: bool,
    reveal: bool,
    initialized: bool,
    focus_part: Option<(Id, String)>,
    inspecting: bool,
    property_part: Option<(Id, u16)>,

    targets: sim::Targets,
    requested: Option<ProbeTool>,
    placing: Option<ProbeTool>,
    hidden: bool,
    probe: probes::ProbeEditor,
    locate: Option<String>,
    pub run: bool,
    file: PathBuf,
    setup: Setup,
    saved_setup: Setup,
    fields: fields::Fields,
    editor: generators::Editor,
    parts: Catalog,
    revision: Option<ProjectRevision>,
    search: String,
    page: usize,
    message: String,
    load_error: Option<String>,
    worker: Option<std::thread::JoinHandle<anyhow::Result<Plot>>>,
    plot: Option<Plot>,
    pass: usize,
    stacked: BTreeSet<String>,
    empty: bool,
    trace: usize,
    default_trace: usize,
    sample: usize,
    phase: bool,
    measured: String,
}
impl DesktopApp {
    pub(super) fn simulation_key(&self, ui: &egui::Ui) -> bool {
        self.tab.is_schematic()
            && self.free.active.is_none()
            && ui.is_enabled()
            && !self.closing()
            && self.group.review.is_none()
            && !self.new_project_open
            && !self.import_wizard.open
            && !self.show_project_options
            && self.preferences_dialog.draft.is_none()
            && self.component_editor.is_none()
            && !self.library_busy()
            && !ui.ctx().text_edit_focused()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && !egui::Popup::is_any_open(ui.ctx())
            && free::exact_key(ui, egui::Key::F9, |m| m.is_none())
    }
    pub(super) fn simulation_window(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.simulation.review.messages) {
            self.reveal(PanelTab::Messages);
        }
        if let Some(s) = &self.state {
            self.simulation
                .sync_models(ctx, s, self.revision, &self.preferences.libraries);
        }
        if self.simulation.reveal {
            self.reveal(PanelTab::Simulation);
            self.simulation.reveal = false
        }
        self.simulation.open = self.free.docks.opened(PanelTab::Simulation);
        let d = &mut self.simulation;
        if !d.open
            && d.editor.request.is_none()
            && !d.initialized
            && d.requested.is_none()
            && !d.inspecting
        {
            return;
        }
        d.circuit.available = false;
        let Some(s) = &self.state else {
            d.run = false;
            d.invalidate();
            return;
        };
        d.circuit.available = self.tab.is_schematic()
            && self.free.active.is_none()
            && !s.schematic.id.is_nil()
            && !s.schematic.sheets.is_empty();
        if !d.circuit.available {
            if d.placing.is_some() {
                d.cancel_probe();
            }
            if d.requested.is_some() {
                self.status = "Open a project schematic before simulation.".into();
            }
            d.invalidate();
            d.circuit.stale = d.circuit.checked.is_some();
            d.circuit.details.clear();
            d.parts.clear();
            d.revision = None;
            d.run = false;
            return;
        }
        if !d.initialized {
            let project = &self.client.record.manifest_path;
            d.file = match eda_format::native::default_setup(project) {
                Ok(path) => path,
                Err(error) => {
                    d.file = project.with_extension("cfsim");
                    d.load_error = Some(error.to_string());
                    d.run = false;
                    d.initialized = true;
                    return;
                }
            };
            d.setup.sources.clear();
            d.saved_setup = d.setup.clone();
            if d.file.try_exists().unwrap_or(true) {
                let run = d.run;
                let request = d.editor.request.take();
                let loaded = d.read(d.file.clone());
                d.editor.request = request;
                d.run = run && loaded;
            }
            d.initialized = true;
        }
        d.update_scope(
            s,
            self.documents
                .full_schematic
                .as_ref()
                .unwrap_or(&s.schematic),
            self.documents.hierarchy.compiled,
            self.variants.active,
            self.revision,
        );
        if let Some(name) = d.editor.request.take() {
            if !d.source_pending() {
                self.bar_tool(Tool::Select);
                self.selection.replace(None);
            }
            self.simulation.start_source(name);
            self.status = "Source · click + then − · Tab properties · Esc stops".into();
        }
        let Some(s) = &self.state else { return };
        let d = &mut self.simulation;
        let was_drafting = d.drafting();
        d.source_window(ctx);
        d.probe_window(ctx);
        if d.source_interaction().is_some() {
            d.run = false;
        }
        if d.drafting() {
            d.invalidate();
            self.status = "Simulation source Properties · Apply or Cancel".into();
        } else if was_drafting {
            self.status = if d.editor.placing.is_some() {
                "Source placement resumed · attach to wire or pin"
            } else {
                "Source Properties closed"
            }
            .into();
        }
        if let Some(i) = d.editor.focus.take()
            && let Some(src) = d.setup.sources.get(i)
        {
            let full = self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&s.schematic);
            let at = src.drive.anchors[0]
                .as_ref()
                .and_then(|a| d.targets.resolve_drive(a).map(|(pt, _)| (a.id, pt)))
                .or_else(|| {
                    d.targets.pins.iter().find_map(|(id, pins)| {
                        pins.iter()
                            .find(|(_, _, n)| n == &src.positive)
                            .map(|(p, _, _)| (*id, *p))
                    })
                });
            if let Some((id, pt)) = at {
                let (id, channel) = eda_engine::channels::locate(full, id)
                    .map(|(c, ch, _)| (c.id, ch))
                    .or_else(|| {
                        full.wires.iter().find_map(|w| {
                            eda_engine::channels::views(full, w.sheet_id)
                                .into_iter()
                                .find(|(instance, _)| {
                                    eda_engine::channels::scoped(*instance, w.id) == id
                                })
                                .map(|(instance, _)| (w.id, Some(instance)))
                        })
                    })
                    .unwrap_or((id, None));
                let selected = d.editor.selected.clone();
                let tab = self.tab_for_object(id);
                self.select_tab(tab);
                self.documents.hierarchy.compiled = channel;
                self.focused = Some((tab, pt));
                self.simulation.editor.selected = selected;
                return;
            }
        }
        if !d.open && d.requested.is_none() {
            return;
        }
        d.focus_model();
        if let Some(label) = d.locate.take() {
            let full = self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&s.schematic);
            if let Some((id, channel, at)) = d.marker_location(full, &label) {
                d.open = false;
                self.free.docks.layout.set_open(PanelTab::Simulation, false);
                d.hidden = false;
                let tab = self.tab_for_object(id);
                self.select_tab(tab);
                self.bar_tool(Tool::Select);
                self.documents.hierarchy.compiled = channel;
                self.selection.replace(None);
                self.simulation.probe.selected = Some(label.clone());
                self.focused = Some((tab, at));
                self.jump_marker = self.focused;
                self.status = format!("{label} · click the marker to return to Results");
            } else {
                d.message = "Cannot locate this probe · check its net and place it again".into();
            }
            return;
        }
        if let Some(tool) = d.requested.take() {
            let retarget = d.probe.retarget.take();
            self.bar_tool(Tool::Select);
            self.selection.replace(None);
            self.simulation.probe.style = retarget
                .as_ref()
                .and_then(|l| self.simulation.setup.display.styles.get(l))
                .cloned()
                .unwrap_or_default();
            self.simulation.probe.retarget = retarget;
            self.simulation.placing = Some(tool);
            self.simulation.hidden = false;
            self.simulation.open = false;
            self.free.docks.layout.set_open(PanelTab::Simulation, false);
            self.status = match tool {
                ProbeTool::Power => {
                    "Power probe · click a modeled pin · Tab Properties · Esc cancels"
                }
                ProbeTool::Difference => {
                    "Voltage Difference · click VD+ then VD− · Tab Properties · Esc cancels"
                }
                ProbeTool::Voltage => "Voltage probe · click a wire or pin · Esc cancels",
                ProbeTool::Current => "Current probe · click a modeled pin · Esc cancels",
            }
            .into();
        }
    }
}
fn choose(ui: &mut egui::Ui, key: &str, selected: &mut String, choices: &BTreeSet<String>) {
    egui::ComboBox::from_id_salt(key)
        .selected_text(if selected.is_empty() {
            "Choose…"
        } else {
            selected.as_str()
        })
        .show_ui(ui, |ui| {
            for name in choices {
                ui.selectable_value(selected, name.clone(), name);
            }
        });
}
fn number(ui: &mut egui::Ui, name: &str, v: &mut f64) {
    let speed = if *v == 0. {
        1e-6
    } else {
        (v.abs() * 0.01).max(1e-20)
    };
    ui.label(name);
    let small = *v != 0. && v.abs() < 0.0001;
    let editor = egui::DragValue::new(v).speed(speed).max_decimals(20);
    if small {
        ui.add(editor.custom_formatter(|x, _| format!("{x:.5e}")));
    } else {
        ui.add(editor);
    }
}
fn fit_ui(ui: &mut egui::Ui, f: &mut Fit) {
    ui.label("Forward diode estimate at 27 °C · two points on one curve · zero series resistance");
    let old = f.clone();
    ui.horizontal(|ui| {
        ui.label("Source / figure");
        ui.text_edit_singleline(&mut f.source);
    });
    ui.horizontal_wrapped(|ui| {
        for i in 0..2 {
            number(ui, "V", &mut f.volts[i]);
            number(ui, "A", &mut f.amps[i]);
        }
    });
    if *f != old {
        f.reviewed = false;
    }
    match f.parameters() {
        Ok((sat, n)) => {
            ui.label(format!(
                "IS {sat:.3e} A    N {n:.3}    Forward range only · approximate"
            ));
            ui.checkbox(
                &mut f.reviewed,
                "Reviewed source points and anode (+) / cathode (−) mapping",
            );
        }
        Err(e) => {
            ui.label(e.to_string());
        }
    }
}
impl Dashboard {
    pub(super) fn cancel_probe(&mut self) {
        self.placing = None;
        self.probe.selected = None;
        self.probe.first = None;
        self.probe.drag = None;
        self.probe.retarget = None;
        self.probe.paused = false;
        self.cancel_source();
    }
    fn probe_menu(&mut self, ui: &mut egui::Ui, label: &str) {
        ui.menu_button(label, |ui| {
            for (tool, name) in ProbeTool::ALL {
                if ui.button(name).clicked() {
                    self.requested = Some(tool);
                    ui.close();
                }
            }
        });
    }
    pub(super) fn menu(&mut self, ui: &mut egui::Ui) -> Option<&'static str> {
        let mut result = None;
        ui.menu_button("Simulate", |ui| {
            if ui.button("Place Simulation Generic Component").clicked() {
                result = Some("");
                ui.close();
            }
            ui.menu_button("Place Models", |ui| {
                for name in model_place::entries() {
                    if ui
                        .button(model_place::title(name))
                        .on_hover_text(sim::virtual_parts::WARNING)
                        .clicked()
                    {
                        result = Some(name);
                        ui.close();
                    }
                }
            });
            if ui.button("Simulation Dashboard").clicked() {
                self.open = true;
                self.reveal = true;
                ui.close();
            }
            for (i, label) in ["Place Voltage", "Place Current"].into_iter().enumerate() {
                if ui.button(label).clicked() {
                    self.request_source(GENERICS[i]);
                    ui.close();
                }
            }
            ui.menu_button("Place Sources", |ui| self.source_menu(ui));
            self.probe_menu(ui, "Place Probe");
            if ui
                .button(if self.hidden {
                    "Show Probes"
                } else {
                    "Hide Probes"
                })
                .clicked()
            {
                self.hidden = !self.hidden;
                self.cancel_probe();
                ui.close();
            }
            if ui.button("Run Simulation    F9").clicked() {
                self.open = true;
                self.reveal = true;
                self.run = true;
                ui.close();
            }
        });
        result
    }
    fn invalidate(&mut self) {
        self.plot = None;
        self.pass = 0;
        self.worker = None;
        self.measured.clear();
        self.sample = 0;
        self.trace = 0;
        self.empty = false;
        self.phase = false;
    }
    fn add_buttons(ui: &mut egui::Ui) -> Option<bool> {
        if ui.button("Add Voltage").clicked() {
            Some(false)
        } else if ui.button("Add Current").clicked() {
            Some(true)
        } else {
            None
        }
    }
    pub(super) fn contents(&mut self, ui: &mut egui::Ui) {
        if !self.circuit.available {
            ui.colored_label(
                Color32::ORANGE,
                "Open a project schematic to verify and run simulation.",
            );
            self.run = false;
            return;
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        if self.drafting() {
            ui.disable();
        }
        if self.source_pending() {
            self.invalidate();
        }
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            let result = self
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Simulation stopped")));
            match result {
                Ok(plot) => {
                    self.message.clear();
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
                            plot.traces.iter().position(|t| {
                                self.setup.currents.iter().any(|p| t.label == p.label())
                            })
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
                    if self.placing.is_some() {
                        self.cancel_probe();
                    }
                    self.page = 2;
                }
                Err(e) => self.message = format!("{e:#}"),
            }
        }

        self.affect(ui);
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Project setups", |ui| {
                let mut paths = std::fs::read_dir(
                    self.file
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new(".")),
                )
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .is_some_and(|x| eda_format::native::SIMULATION.matches(x))
                        && p.is_file()
                })
                .collect::<Vec<_>>();
                paths.sort();
                if paths.is_empty() {
                    ui.label("No saved setups here");
                }
                for path in paths {
                    if ui
                        .button(path.file_name().unwrap_or_default().to_string_lossy())
                        .clicked()
                    {
                        self.open_setup(path);
                        ui.close();
                    }
                }
            });
            if ui.button("Open setup…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("Simulation", &eda_format::native::SIMULATION.0)
                    .set_directory(
                        self.file
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new(".")),
                    )
                    .pick_file()
            {
                self.open_setup(p);
            }
            if ui.button("Save setup as…").clicked() {
                self.save_as();
            }
            if self.dirty() {
                ui.strong("*");
            }
            ui.weak(self.file.file_name().unwrap_or_default().to_string_lossy())
                .on_hover_text(self.file.display().to_string());
        });
        if let Some(error) = &self.load_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.horizontal_wrapped(|ui| {
            self.history_ui(ui);
            ui.weak("Separate setup · Project Save and Undo do not apply");
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (i, name) in [
                "1  Models",
                "2  Preparation · Sources & probes",
                "4  Results",
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.page, i, *name);
            }
        });
        let old = self.setup.clone();
        if self.targets.circuit.scope != self.setup.scope {
            ui.ctx().request_repaint();
            self.run = false;
            return;
        }
        if self.circuit.stale && self.page != 0 {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(Color32::ORANGE, "Out of date");
                if ui.button("Update").clicked() {
                    self.circuit.verify = true;
                }
            });
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("simulation_body")
            .max_height((ui.available_height() - 172.).max(120.))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                match self.page {
                    0 => self.models(ui),
                    1 => self.prepare_ui(ui),
                    _ => self.results(ui),
                }
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("3. Analysis Setup & Run");
            for (a, label) in [
                (Analysis::OperatingPoint, "Operating Point"),
                (Analysis::Transient, "Transient"),
                (Analysis::Ac, "AC Sweep"),
            ] {
                ui.selectable_value(&mut self.setup.analysis, a, label);
            }
        });
        ui.horizontal_wrapped(|ui| match self.setup.analysis {
            Analysis::Transient => {
                self.fields.number(ui, 0, "Step (s)", &mut self.setup.step);
                self.fields.number(ui, 0, "Stop (s)", &mut self.setup.stop);
            }
            Analysis::Ac => {
                self.fields
                    .number(ui, 0, "Start (Hz)", &mut self.setup.start_hz);
                self.fields
                    .number(ui, 0, "End (Hz)", &mut self.setup.end_hz);
                let mut points = f64::from(self.setup.per_decade);
                self.fields.number(ui, 0, "Points / decade", &mut points);
                self.setup.per_decade = points as u16;
            }
            _ => {}
        });
        if self.setup.analysis == Analysis::OperatingPoint {
            self.op_controls(ui);
        } else {
            ui.weak("SPICE numbers · m/M = milli, meg = mega · e.g. 60u or 6e-5");
        }
        if let Some(msg) = self.fields.invalid_fields() {
            self.invalidate();
            self.message = msg;
            if ui.button("Revert invalid fields").clicked() {
                self.fields = Default::default();
                self.message = "Verify before running".into();
            }
        }
        if self.remember_edit(old) {
            if let Some(previous) = &self.circuit.checked
                && (previous.parts.len() != self.setup.parts.len()
                    || previous.parts.iter().zip(&self.setup.parts).any(|(a, b)| {
                        a.reference != b.reference
                            || a.instance.excluded != b.instance.excluded
                            || a.pins() != b.pins()
                    }))
            {
                self.circuit.stale = true;
                self.circuit.details.clear();
            }
            self.invalidate();
            self.message = "Setup changed · verify before running".into();
        }
        ui.horizontal_wrapped(|ui| {
            let verify = std::mem::take(&mut self.circuit.verify);
            let automatic = self
                .circuit
                .checked
                .as_ref()
                .is_some_and(|s| s != &self.setup)
                && !self.circuit.stale
                && !self.review.pending()
                && !self.circuit.mismatch;
            if self.page != 0 && ui.small_button("Verification").clicked() {
                self.page = 0;
                self.reveal_review = true;
            }

            if self.worker.is_some() {
                ui.spinner();
                ui.label("Running ngspice…");
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            }
            let requested = std::mem::take(&mut self.run);
            let run = ui
                .add_enabled(
                    self.worker.is_none() && !self.circuit.mismatch,
                    egui::Button::new("Run Simulation   F9"),
                )
                .clicked()
                || (requested && self.worker.is_none());
            if self.source_pending() {
                // This is a live prompt, not the last verification result.
                ui.label("Finish source edits before verifying or running");
                return;
            } else if self.circuit.mismatch && (verify || run) {
                self.message = "Resolve the saved target mismatch first".into();
            } else if self.circuit.stale && run && !verify {
                self.message = "Out of date · Update verification before running".into();
            } else if self.review.pending() && (verify || run) {
                self.message = "Pending model review · Apply or Cancel before Verify or Run".into();
            } else if let Some(msg) = self.fields.error() {
                self.message = msg;
            } else if verify || run || automatic {
                match self.verify_now() {
                    Ok(None) if run => {
                        self.message =
                            "No stimulus · enable a source before running ngspice".into();
                    }
                    Ok(Some(deck)) if run => {
                        self.invalidate();
                        self.message.clear();
                        self.worker = Some(std::thread::spawn(move || deck.run()));
                        ui.ctx().request_repaint();
                    }
                    Ok(_) => {}
                    Err(e) => {
                        self.invalidate();
                        self.message = format!("{e:#}");
                    }
                }
            }
            if self.message.is_empty()
                && let Some(p) = self
                    .plot
                    .as_ref()
                    .and_then(|plot| plot.passes().nth(self.pass))
            {
                ui.label(format!(
                    "Samples · {}    Traces · {}",
                    p.axis.len(),
                    p.traces.len()
                ));
            } else {
                ui.label(&self.message);
            }
        });
    }
    fn models(&mut self, ui: &mut egui::Ui) {
        self.verification(ui);
        if self.review.pending() {
            return;
        }
        ui.separator();
        ui.strong("Manual assignments");
        ui.label("Compiled hierarchy · only selected models participate. Other components and unused pins are open.");
        ui.horizontal_wrapped(|ui| {
            ui.label("Find by reference or value");
            ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(142.));
            ui.label(format!("{} selected", self.setup.parts.len()));
        });
        let q = self.search.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("model_list")
            .max_height(160.)
            .show(ui, |ui| {
                for (name, part) in &self.parts {
                    if !q.is_empty()
                        && !name.to_lowercase().contains(&q)
                        && !part.value.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    if part.pins.len() < 2 {
                        ui.weak(format!(
                            "{name}    {} · needs two connected pins",
                            part.value
                        ));
                    }
                    let mut use_part = self.setup.parts.iter().any(|b| &b.reference == name);
                    if ui
                        .checkbox(
                            &mut use_part,
                            format!(
                                "{name}    {}    {}",
                                part.value,
                                part.pins
                                    .iter()
                                    .map(|(p, n)| format!("{p} · {n}"))
                                    .collect::<Vec<_>>()
                                    .join("     ")
                            ),
                        )
                        .changed()
                    {
                        if use_part {
                            let b = models::suggested(name, part, &self.targets);
                            self.setup.parts.push(b);
                        } else {
                            for i in (0..self.setup.parts.len()).rev() {
                                if &self.setup.parts[i].reference == name {
                                    self.fields.remove_model(i);
                                    self.setup.parts.remove(i);
                                }
                            }
                        }
                    }
                }
            });
        ui.separator();
        ui.strong("Pin assignments");
        let mut remove = None;
        let mut duplicate = None;
        let mut edit = None;
        let mut reviewed_part = None;
        for (i, b) in self.setup.parts.iter_mut().enumerate() {
            if self.targets.circuit.skipped.contains(&b.reference) {
                continue;
            }
            if !q.is_empty()
                && !b.reference.to_lowercase().contains(&q)
                && !self
                    .parts
                    .get(&b.reference)
                    .is_some_and(|p| p.value.to_lowercase().contains(&q))
            {
                continue;
            }
            let multipart = self
                .targets
                .packages
                .get(&b.reference)
                .is_some_and(|p| p.count > 1);
            let locked = b.instance.link.is_some()
                || multipart
                || !b.instance.parameters.is_empty()
                || matches!(&b.model,Model::Spice(m) if m.reviewed);
            ui.push_id((i,b.reference.clone()), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                    ui.strong(&b.reference);
                    if ui.add_enabled(self.fields.models.get(&i).is_none_or(|d|d.blocked().is_none()),egui::Link::new("Edit Model…")).clicked(){edit=Some((b.reference.clone(),i));}
                    if !multipart && matches!(b.model, Model::Spice(_)) && ui.add_enabled(self.fields.models.get(&i).is_none_or(|d|d.blocked().is_none()),egui::Button::new("+ Channel").small()).on_hover_text("Copy this model and remap its signal pins. Shared pins measure total current.").clicked(){
                        let mut next=b.clone();
                        next.instance.link=None;
                        if let Model::Spice(m)=&mut next.model{m.reviewed=false}
                        duplicate=Some(next);
                    }
                    let Some(part) = self.parts.get(&b.reference) else {
                        ui.label("Missing component");
                        return;
                    };
                    ui.label(&part.value);
                    if locked{return}
                    let pins = part.pins.keys().cloned().collect();
                    if !matches!(b.model, Model::Spice(_)) {
                        ui.label("+");
                        let before = (&b.positive.clone(), &b.negative.clone());
                        choose(ui, "p", &mut b.positive, &pins);
                        ui.label("−");
                        choose(ui, "n", &mut b.negative, &pins);
                        if before != (&b.positive, &b.negative)
                            && let Model::Diode(f) = &mut b.model
                        {
                            f.reviewed = false;
                        }
                    }
                    for (kind, name) in [
                        (Model::Resistor, "R"),
                        (Model::Capacitor, "C"),
                        (Model::Inductor, "L"),
                        (empty_diode(), "Diode"),
                    ] {
                        let same =
                            std::mem::discriminant(&kind) == std::mem::discriminant(&b.model);
                        if ui.selectable_label(same, name).clicked() && !same {
                            b.model = kind;
                        }
                    }
                });
                if let Err(error)=self.targets.check_link(b){
                    ui.colored_label(Color32::ORANGE,error.to_string());
                }else if b.instance.link.is_none(){
                    ui.weak("Untracked · Edit Model and review to bind this occurrence");
                }
                if let Err(error)=self.targets.check_model(b){
                    ui.colored_label(egui::Color32::ORANGE,error.to_string());
                }
                if locked{
                    if let Some(n)=b.instance.unit{ui.strong(format!("Part {n}"));}
                    if b.instance.package{ui.label("Entire package");}
                    if b.instance.excluded{ui.strong("Excluded");}
                    if let Model::Spice(m)=&b.model{
                        ui.label(format!("{} · {} · pins {}",m.asset.definition,m.asset.source,m.pins.join(", ")));
                    }else{ui.label(format!("{:?} · {} / {}",b.model,b.positive,b.negative));}
                    return;
                }
                if let Some(part) = self.parts.get(&b.reference) {
                    let before=b.clone();
                    let assets = self
                        .targets
                        .models
                        .get(&b.reference)
                        .map_or(&[][..], AsRef::as_ref);
                    models::editor(ui, b, part, assets, &mut self.message,self.fields.models.entry(i).or_default());
                    if b!=&before && matches!(&b.model,Model::Spice(m) if m.reviewed) && self.targets.check_assignment(part,b).is_ok(){
                        self.targets.track(b);
                        reviewed_part=Some(b.reference.clone());
                    }
                }
                if let Model::Diode(f) = &mut b.model {
                    let reviewed=f.reviewed;
                    fit_ui(ui, f);
                    if let Ok(asset) = sim::spice::fitted_diode(f)
                        && ui.button("Use estimated SPICE model").clicked()
                    {
                        b.model = Model::Spice(Box::new(sim::spice::Assignment {
                            asset,
                            pins: vec![b.positive.clone(), b.negative.clone()],
                            reviewed: false,
                        }));
                    }else if !reviewed && f.reviewed{
                        self.targets.track(b);
                        reviewed_part=Some(b.reference.clone());
                    }
                }
            });
        }
        if let Some(i) = remove {
            self.fields.remove_model(i);
            self.setup.parts.remove(i);
        }
        if let Some(name) = reviewed_part {
            for pin in self.setup.currents.clone() {
                if pin.reference == name && !self.setup.probe_links.contains_key(&pin.label()) {
                    self.targets.track_probe(&mut self.setup, &pin);
                }
            }
        }
        if let Some((name, row)) = edit {
            self.reveal_review = true;
            self.edit_row(&name, None, Some(row));
        }
        if let Some(b) = duplicate {
            self.setup.parts.push(b)
        }
    }
    // A display-only change does not invalidate samples. Compare without
    // waveform names, but keep their original row identities for history.
    fn remember_edit(&mut self, mut old: Setup) -> bool {
        if old.waveforms != self.setup.waveforms {
            let original = std::mem::replace(&mut old.waveforms, self.setup.waveforms.clone());
            if old == self.setup {
                return false;
            }
            old.waveforms = original;
        } else if old == self.setup {
            return false;
        }
        let electrical = !self.same_measurements(&old);
        self.remember(old);
        electrical
    }
    fn prepare_ui(&mut self, ui: &mut egui::Ui) {
        self.rebind_ui(ui);
        ui.strong("Preparation");
        if self.setup.sources.iter().any(|s| s.enabled) || !self.setup.buses.is_empty() {
            ui.weak("Stimulus configured · verify connections");
        } else {
            ui.colored_label(Color32::ORANGE, "No stimulus · add a source before Run");
        }
        self.source_list(ui);
        self.probe_list(ui);
        analysis::settings(ui, &mut self.setup, &mut self.fields);
        if !self.setup.dc_checks.is_empty() {
            ui.strong("DC reference checks");
            if self.setup.analysis != Analysis::OperatingPoint {
                ui.label("Inactive · select DC Operating Point to compare these traces.");
            }
            self.setup.dc_checks.retain_mut(|check| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(&check.trace);
                    number(ui, "Expected", &mut check.expected);
                    number(ui, "±", &mut check.tolerance);
                    ui.label("Source");
                    ui.text_edit_singleline(&mut check.source);
                    !ui.button("Remove check").clicked()
                })
                .inner
            });
        }
        let mut nets = BTreeSet::new();
        for b in &self.setup.parts {
            if let Some(p) = self.parts.get(&b.reference) {
                for k in b.pins() {
                    if let Some(n) = p.pins.get(k) {
                        nets.insert(n.clone());
                    }
                }
            }
        }
        ui.weak("Current flows from + to −. Voltage source current enters +.");
        if nets.is_empty() {
            ui.label("Select components in Models first.");
        }
        ui.horizontal(|ui| {
            ui.label("Reference node");
            choose(ui, "ground", &mut self.setup.ground, &nets);
        });
        analysis::buses(ui, self, &nets);
        ui.separator();
        for pin in self.setup.currents.clone() {
            if self.targets.stale_probe(&self.setup, &pin) {
                ui.colored_label(
                    Color32::ORANGE,
                    format!("{} · changed physical pin", pin.label()),
                );
                match self.targets.probe_target(&self.parts, &self.setup, &pin) {
                    Ok(target) => {
                        ui.label(target);
                        if ui
                            .add_enabled(
                                !self.review.pending(),
                                egui::Button::new(format!("Accept new {} target", pin.label())),
                            )
                            .clicked()
                        {
                            self.targets.track_probe(&mut self.setup, &pin);
                        }
                    }
                    Err(error) => {
                        ui.label(format!("{error:#}"));
                    }
                }
            }
        }
        if ui.button("+ Differential voltage").clicked() {
            self.setup.differential.push([
                nets.iter()
                    .find(|n| **n != self.setup.ground)
                    .cloned()
                    .unwrap_or_default(),
                self.setup.ground.clone(),
            ]);
        }
        let mut i = 0;
        let old_pairs = self.setup.differential.clone();
        self.setup.differential.retain_mut(|[p, n]| {
            if self
                .setup
                .difference_anchors
                .contains_key(&sim::difference_label(&[p.clone(), n.clone()]))
            {
                return true;
            }
            i += 1;
            ui.push_id(("diff", i), |ui| {
                ui.horizontal(|ui| {
                    ui.label("+");
                    choose(ui, "positive", p, &nets);
                    ui.label("−");
                    choose(ui, "negative", n, &nets);
                    !ui.small_button("Remove pair").clicked()
                })
                .inner
            })
            .inner
        });
        for pair in old_pairs {
            if !self.setup.differential.contains(&pair) {
                self.forget_trace(&sim::difference_label(&pair));
            }
        }
        ui.strong("Voltage probes");
        ui.label("Voltage source currents are recorded automatically.");
        nets.extend(self.setup.probes.clone());
        ui.horizontal_wrapped(|ui| {
            for net in nets {
                let mut on = self.setup.probes.contains(&net);
                if !on && net == self.setup.ground {
                    continue;
                }
                if ui.checkbox(&mut on, &net).changed() {
                    if on {
                        self.setup.probes.push(net);
                    } else {
                        self.remove_voltage(&net);
                    }
                }
            }
        });
    }
    fn forget_trace(&mut self, label: &str) {
        self.setup.display.styles.remove(label);
        self.setup.display.offsets.remove(label);
        self.setup.display.offsets.remove(&format!("minus {label}"));
        self.setup.disabled_probes.remove(label);
        self.stacked.remove(label);
        self.setup.waveforms.retain(|name| name != label);
        self.invalidate();
    }
    fn remove_voltage(&mut self, net: &str) {
        self.setup.probes.retain(|p| p != net);
        self.setup.voltage_anchors.remove(net);
        self.forget_trace(&format!("{net} [V]"));
    }
    fn waveforms(&self) -> Option<Vec<String>> {
        let plot = self.plot.as_ref()?;
        if self.empty {
            return Some(vec![]);
        }
        let name = &plot.traces.get(self.trace)?.label;
        // Keep saved strips in their original order and append new selections.
        let mut remaining = self.stacked.clone();
        remaining.remove(name);
        let mut ordered = vec![name.clone()];
        for label in &self.setup.waveforms {
            if remaining.remove(label) {
                ordered.push(label.clone());
            }
        }
        ordered.extend(remaining);
        Some(ordered)
    }
    fn record_waveforms(&mut self) {
        if let Some(names) = self.waveforms() {
            self.setup.waveforms = names;
        }
    }
    fn results(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &self.plot else {
            ui.label("Run a simulation to see results.");
            return;
        };
        analysis::passes(
            ui,
            p,
            &self.setup,
            &mut self.pass,
            &mut self.sample,
            &mut self.measured,
        );
        self.wave_menu(ui);
        let p = self.plot.as_ref().unwrap().passes().nth(self.pass).unwrap();
        let mut add = None;
        if p.analysis != Analysis::OperatingPoint && !self.setup.dc_checks.is_empty() {
            ui.weak("DC reference checks inactive during this analysis.");
        }
        for result in &p.comparisons {
            let c = &result.check;
            ui.label(format!(
                "DC check {} · {} · {:.5e} vs {:.5e} ± {:.3e} · {}",
                if result.passed { "PASS" } else { "FAILED" },
                c.trace,
                result.simulated,
                c.expected,
                c.tolerance,
                c.source
            ));
        }
        if self.empty {
            if p.traces.is_empty() {
                ui.label("Operating point ready · Display on schematic or add a probe and rerun.");
            }
            return;
        }
        let t = &p.traces[self.trace];
        if t.label.ends_with(" [W]") {
            ui.weak("Pin power = voltage relative to reference × current into pin. Sum all terminals for device dissipation.");
        }
        if let Some(label) = self.probe_for(&t.label)
            && ui.button("Show on schematic").clicked()
        {
            self.locate = Some(label);
        }
        let v = if self.phase { &t.phase_deg } else { &t.values };
        if p.axis.len() > 1 {
            let (rect, r) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 208.),
                Sense::click_and_drag(),
            );
            let paint = ui.painter_at(rect);
            let trace_color = self.trace_color(&t.label);
            let background = probes::graph_background(trace_color);
            paint.rect_filled(rect, 4., background);
            let x = |i: usize| {
                if p.analysis == Analysis::Ac {
                    p.axis[i].log10()
                } else {
                    p.axis[i]
                }
            };
            let last = v.len() - 1;
            let min = v.iter().copied().fold(f64::INFINITY, f64::min);
            let max = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let pos = |i| {
                Pos2::new(
                    rect.left() + rect.width() * ((x(i) - x(0)) / (x(last) - x(0))) as f32,
                    rect.bottom()
                        - 10.
                        - (rect.height() - 20.)
                            * if min == max {
                                0.5
                            } else {
                                ((v[i] - min) / (max - min)) as f32
                            },
                )
            };
            for i in 1..10 {
                paint.vline(
                    rect.left() + rect.width() * i as f32 / 10.,
                    rect.y_range(),
                    Stroke::new(
                        1.,
                        Color32::from_gray(if background.intensity() > 0.5 {
                            212
                        } else {
                            49
                        }),
                    ),
                );
            }
            paint.add(egui::Shape::line(
                (0..v.len()).map(pos).collect(),
                Stroke::new(1.8, trace_color),
            ));
            waves::plot_menu(&r, p, &mut add, self.probe_for(&t.label), &mut self.locate);
            if (r.clicked() || r.dragged())
                && let Some(mouse) = r.interact_pointer_pos()
            {
                self.sample = (0..v.len())
                    .min_by(|&i, &j| {
                        (pos(i).x - mouse.x)
                            .abs()
                            .total_cmp(&(pos(j).x - mouse.x).abs())
                    })
                    .unwrap();
                self.measured.clear();
            }
            paint.vline(
                pos(self.sample).x,
                rect.y_range(),
                Stroke::new(1., probes::graph_cursor(background)),
            );
            ui.label(format!(
                "{:.4e} – {:.4e} {}     min {min:.5e}    max {max:.5e}",
                p.axis[0],
                p.axis[last],
                if p.analysis == Analysis::Ac {
                    "Hz (log)"
                } else {
                    "s"
                }
            ));
            if ui
                .add(egui::Slider::new(&mut self.sample, 0..=last).text("Sample"))
                .changed()
            {
                self.measured.clear();
            }
        }
        let before = self.sample;
        let styles = p
            .traces
            .iter()
            .map(|t| (self.trace_color(&t.label), self.probe_for(&t.label)))
            .collect::<Vec<_>>();
        analysis::strips(
            ui,
            p,
            self.trace,
            &self.waveforms().unwrap_or_default(),
            self.phase,
            &mut self.sample,
            &mut add,
            (&styles, &mut self.locate),
        );
        if self.sample != before {
            ui.ctx().request_repaint();
            self.measured.clear();
        }
        analysis::add_limit(ui, t, &mut self.setup, &mut self.page);
        let y = v[self.sample];
        let axis = match p.analysis {
            Analysis::OperatingPoint => "DC".into(),
            Analysis::Ac => format!("{:.5e} Hz", p.axis[self.sample]),
            Analysis::Transient => format!("{:.5e} s", p.axis[self.sample]),
        };
        let unit = if self.phase {
            "°"
        } else if t.label.ends_with("[W]") {
            "W"
        } else if t.label.ends_with("[A]") {
            "A"
        } else {
            "V"
        };
        let reading = if y.abs() >= 0.001 || y == 0. {
            format!("{y:.6}")
        } else {
            format!("{y:.6e}")
        };
        ui.strong(format!(
            "{axis}     {}    {reading} {unit}",
            t.label.split(" [").next().unwrap_or_default()
        ));
        if p.analysis == Analysis::OperatingPoint
            && ui.button("Add datasheet check for this trace…").clicked()
        {
            self.setup.dc_checks.push(sim::DcCheck {
                trace: t.label.clone(),
                expected: self.measured.trim().parse().unwrap_or_default(),
                tolerance: 0.,
                source: String::new(),
            });
            self.page = 1;
        }
        ui.horizontal(|ui| {
            ui.label(format!("Bench or datasheet ({unit})"));
            ui.add(egui::TextEdit::singleline(&mut self.measured).desired_width(100.));
            if let Ok(m) = self.measured.trim().parse::<f64>()
                && m.is_finite()
            {
                ui.label(format!("Measured − simulated   {:.5e}", m - y));
            }
        });
        if let Some(i) = add
            && i != self.trace
        {
            self.stacked.insert(p.traces[i].label.clone());
            self.record_waveforms();
        }
    }
}
fn empty_diode() -> Model {
    Model::Diode(Fit {
        source: String::new(),
        volts: [0.; 2],
        amps: [0.; 2],
        reviewed: false,
    })
}

impl Dashboard {
    fn waveforms_saved(&self) -> bool {
        self.waveforms().is_none_or(|selection| {
            if self.saved_setup.waveforms.is_empty() {
                self.empty || (self.trace == self.default_trace && self.stacked.is_empty())
            } else {
                selection.first() == self.saved_setup.waveforms.first()
                    && selection.iter().skip(1).collect::<BTreeSet<_>>()
                        == self.saved_setup.waveforms.iter().skip(1).collect()
            }
        })
    }
    pub(super) fn copy_ready(&self) -> bool {
        !self.dirty() && !self.is_placing() && self.requested.is_none()
    }
}

#[test]
fn project_copy_checks_plotted_waveforms_before_saving() {
    let mut d = Dashboard {
        plot: Some(Plot {
            operating: None,
            more: vec![],
            varied: Default::default(),
            readings: vec![],
            comparisons: vec![],
            axis: vec![0.],
            traces: ["A", "B"]
                .map(|label| sim::Trace {
                    label: label.into(),
                    values: vec![0.],
                    phase_deg: vec![],
                })
                .into(),
            analysis: Analysis::OperatingPoint,
        }),
        trace: 1,
        default_trace: 1,
        ..Default::default()
    };
    assert!(d.copy_ready());
    d.trace = 0;
    assert!(d.dirty());
    assert!(!d.copy_ready());
    d.stacked.insert("B".into());
    d.record_waveforms();
    d.saved_setup = d.setup.clone();
    assert!(d.copy_ready());
    d.stacked.clear();
    assert!(!d.copy_ready());
    d.record_waveforms();
    d.invalidate();
    assert!(!d.copy_ready());
}

impl Dashboard {
    pub(super) fn renamed_project(&mut self, old: &std::path::Path, new: &std::path::Path) {
        if eda_format::native::SIMULATION.accepts(&self.file)
            && self.file.with_extension("") == old.with_extension("")
        {
            self.file = new.with_extension(self.file.extension().unwrap());
        }
    }
}
