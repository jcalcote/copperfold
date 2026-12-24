//! Project Simulation Data workspace. A chart owns its frozen acquisition.
//! Undo stores only presentation and references to the original samples.
use super::*;
use anyhow::{Context, Result, bail, ensure};
use sim::data::{self as sdf, Capture, Chart, Document, Line, Series, Source as Origin, exchange};
use sim::expressions::Output;
use std::{collections::BTreeMap, path::Path, sync::Arc};
mod commands;
mod dialogs;
mod graph;
use commands::Action;
use dialogs::Dialog;

#[derive(Default)]
pub(in crate::desktop::ui) struct Editor {
    pub(in crate::desktop::ui) active: bool,
    pub(super) identity: String,
    pub(super) project: PathBuf,
    doc: Document,
    path: Option<PathBuf>,
    stamp: Option<String>,
    dirty: bool,
    running: bool,
    changed_during_run: bool,
    paste_delivered: bool,
    undo: Vec<Document>,
    redo: Vec<Document>,
    message: String,
    dialog: Option<Dialog>,
    data: Option<Vec<Series>>,
    text: bool,
    probe: Option<String>,
    navigation: Option<graph::Navigation>,
    drag: Option<graph::Drag>,
    linked: bool,
}
fn choice(title: &str, text: &str) -> rfd::MessageDialogResult {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(text)
        .set_buttons(rfd::MessageButtons::YesNoCancel)
        .show()
}
fn problem(text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Simulation Data")
        .set_description(text)
        .show();
}
impl Editor {
    fn folder(&self) -> PathBuf {
        self.project
            .parent()
            .unwrap_or(Path::new("."))
            .join("Simulation")
    }
    fn name(&self) -> String {
        let file = self
            .path
            .clone()
            .unwrap_or_else(|| self.project.with_extension("cfsdf"));
        format!(
            "{}{}",
            file.file_name().unwrap_or_default().to_string_lossy(),
            if self.dirty { " *" } else { "" }
        )
    }
    fn save(&mut self, as_new: bool) -> bool {
        let mut path = self.path.clone();
        if as_new || path.is_none() {
            if let Err(e) = std::fs::create_dir_all(self.folder()) {
                problem(&e.to_string());
                return false;
            }
            path = rfd::FileDialog::new()
                .set_directory(self.folder())
                .add_filter("Simulation Data", &["cfsdf"])
                .set_file_name(self.name().trim_end_matches(" *"))
                .save_file();
        }
        let Some(mut path) = path else { return false };
        if path.extension().is_none() {
            path.set_extension("cfsdf");
        }
        let replace = Some(&path) == self.path.as_ref() && path.exists();
        if replace
            && self.stamp.as_ref().is_none_or(|s| {
                sdf::load(&path).and_then(|d| sdf::digest(&d)).ok().as_ref() != Some(s)
            })
        {
            problem("File changed or was replaced · use Save As with a new name.");
            return false;
        }
        match sdf::save(&path, &self.doc, replace) {
            Ok(()) => {
                self.message = format!("Saved {}", path.display());
                self.path = Some(path);
                self.stamp = sdf::digest(&self.doc).ok();
                self.dirty = false;
                true
            }
            Err(e) => {
                problem(&format!(
                    "Cannot save {} · {e:#}\nUse Save As with a new name.",
                    path.display()
                ));
                false
            }
        }
    }
    pub(super) fn confirm(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        match choice(
            "Modified Simulation Data",
            &format!(
                "Save {} before closing?\nNo discards unsaved results. Cancel keeps the document open.",
                self.name()
            ),
        ) {
            rfd::MessageDialogResult::Yes => self.save(false),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }
    fn open(&mut self, path: PathBuf) {
        if Some(&path) == self.path.as_ref() {
            self.active = true;
            return;
        }
        if self.running {
            problem(
                "Simulation in progress · finish or Abort before switching Simulation Data documents.",
            );
            return;
        }
        match sdf::load(&path) {
            Ok(doc) if self.confirm() => {
                let stamp = sdf::digest(&doc).ok();
                *self = Self {
                    doc,
                    path: Some(path),
                    stamp,
                    active: true,
                    project: self.project.clone(),
                    identity: self.identity.clone(),
                    ..Default::default()
                }
            }
            Ok(_) => (),
            Err(e) => problem(&format!("Cannot open {} · {e:#}", path.display())),
        }
    }
    pub(in crate::desktop::ui) fn choose(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(self.folder())
            .add_filter("Simulation Data", &["cfsdf"])
            .pick_file()
        {
            self.open(path)
        }
    }
    fn checkpoint(&mut self) {
        if self.undo.len() >= 24 {
            self.undo.remove(0);
        }
        self.undo.push(self.doc.clone());
        self.redo.clear();
        self.invalidate();
    }
    fn changed(&mut self) {
        self.changed_during_run |= self.running;
        self.dirty = true;
    }
    pub(super) fn begin_run(&mut self) {
        self.running = true;
        self.changed_during_run = false;
    }
    pub(super) fn end_run(&mut self) {
        self.running = false;
    }
    pub(super) fn has_results(&self) -> bool {
        !self.doc.charts.is_empty()
    }
    fn invalidate(&mut self) {
        self.data = None;
        self.drag = None;
        self.navigation = None;
        self.changed();
        self.message.clear();
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(doc) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, doc));
            self.invalidate();
            self.dialog = None;
        }
    }
    fn switch(&mut self, index: usize) {
        if index != self.doc.active {
            self.doc.active = index;
            self.invalidate();
        }
        self.active = true;
    }
    pub(super) fn allow_run(&mut self, analyses: &BTreeSet<Analysis>) -> bool {
        let affected = |c: &Chart| analyses.contains(&c.run.analysis()) && !c.locked && c.edited;
        if !self.doc.charts.iter().any(affected) {
            return true;
        }
        match choice(
            "Preserve edited results?",
            "Yes — Lock edited charts and append new results\nNo — Replace edited charts after successful runs\nCancel — Do not run",
        ) {
            rfd::MessageDialogResult::Yes => {
                self.checkpoint();
                for c in self.doc.charts.iter_mut().filter(|c| affected(c)) {
                    c.locked = true
                }
                true
            }
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }
    pub(super) fn accept(&mut self, capture: Capture, show: bool) {
        let mut chart = Chart::new(capture);
        // Replacement consent only covers the revision visible at launch.
        // Keep new acquisitions outside presentation undo/redo, even when
        // the user was still editing a waveform at completion.
        if self.running && (self.changed_during_run || self.dialog.is_some()) {
            for doc in self
                .undo
                .iter_mut()
                .chain(&mut self.redo)
                .chain(std::iter::once(&mut self.doc))
            {
                let active = doc.active;
                for old in &mut doc.charts {
                    if old.run.analysis() == chart.run.analysis() {
                        old.locked = true;
                    }
                }
                doc.accept(chart.clone());
                if self.dialog.is_some() || !show {
                    doc.active = active;
                }
            }
            self.data = None;
            self.dirty = true;
            self.active |= show;
            self.message = "Changes during simulation preserved · new result appended".into();
            return;
        }
        self.undo.clear();
        self.redo.clear();
        self.invalidate();
        self.changed_during_run = false;
        self.dialog = None;
        if show {
            self.doc.accept(chart);
            self.active = true;
        } else {
            chart.locked = true;
            chart.title = format!(
                "{} · interrupted {}",
                chart.title,
                self.doc.charts.len() + 1
            );
            while self.doc.charts.iter().any(|c| c.title == chart.title) {
                chart.title.push('+')
            }
            self.doc.charts.push(chart);
        }
    }
    fn commit(&mut self, mut chart: Chart) -> Result<()> {
        chart.sync();
        chart.edited = true;
        let data = chart.render()?;
        self.checkpoint();
        self.data = Some(data);
        self.doc.charts[self.doc.active] = chart;
        Ok(())
    }
}
impl Dashboard {
    pub(super) fn result_rows(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.data;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("4. Results ({})", d.doc.charts.len()));
            if ui.button("Open Data…").clicked() {
                d.choose()
            }
            if ui
                .add_enabled(!d.undo.is_empty(), egui::Button::new("Undo result edit"))
                .clicked()
            {
                d.history(false)
            }
        });
        let mut profile = None;
        for i in 0..d.doc.charts.len() {
            let c = &d.doc.charts[i];
            let mut action = None;
            let mut description = c.description.clone();
            ui.push_id(("result", i), |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(5)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .selectable_label(
                                    c.locked,
                                    if c.locked { "Locked" } else { "Lock" },
                                )
                                .on_hover_text("Lock result against reruns")
                                .clicked()
                            {
                                action = Some(5)
                            }
                            if ui
                                .selectable_label(i == d.doc.active, &c.title)
                                .double_clicked()
                            {
                                action = Some(0)
                            }
                            ui.weak(&c.run.date);
                            ui.menu_button("…", |ui| {
                                for (k, name) in [
                                    "Show Results",
                                    "Load Profile",
                                    "Edit Title",
                                    "Edit Description",
                                    "Delete",
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    if ui.button(name).clicked() {
                                        action = Some(k);
                                        ui.close()
                                    }
                                }
                            });
                        });
                        let summary = c
                            .run
                            .decks
                            .first()
                            .and_then(|s| {
                                s.lines().find(|l| {
                                    l.starts_with(".ac ") || l.starts_with(".tran ") || *l == ".op"
                                })
                            })
                            .unwrap_or("");
                        ui.weak(format!(
                            "{} · {} · {}",
                            c.run.analysis().title(),
                            summary,
                            c.run.status()
                        ));
                        ui.add(
                            egui::TextEdit::singleline(&mut description)
                                .hint_text("Description")
                                .desired_width(ui.available_width()),
                        );
                    });
            });
            if description != c.description {
                d.checkpoint();
                d.doc.charts[i].description = description;
                d.doc.charts[i].edited = true
            }
            match action {
                Some(0) => d.switch(i),
                Some(1) => profile = Some(d.doc.charts[i].run.clone()),
                Some(k @ (2 | 3)) => {
                    d.switch(i);
                    let c = &d.doc.charts[i];
                    d.dialog = Some(Dialog::Rename(
                        k == 2,
                        if k == 2 {
                            c.title.clone()
                        } else {
                            c.description.clone()
                        },
                    ));
                }
                Some(4) => {
                    let c = &d.doc.charts[i];
                    if rfd::MessageDialog::new().set_title("Delete Result").set_description(format!("Remove {} with its captured and imported data from this document? Other charts are unchanged.",c.title)).set_buttons(rfd::MessageButtons::OkCancel).show()==rfd::MessageDialogResult::Ok{
      d.checkpoint();d.doc.charts.remove(i);d.doc.active=d.doc.active.saturating_sub(usize::from(i<=d.doc.active));d.dialog=None;break
     }
                }
                Some(5) => {
                    d.checkpoint();
                    let c = &mut d.doc.charts[i];
                    c.locked = !c.locked;
                }
                _ => (),
            }
        }
        if let Some(run) = profile {
            if let Err(e) = self.load_profile(&run) {
                self.message = format!("Cannot load profile · {e:#}")
            } else {
                self.message = format!(
                    "Loaded {} settings · verify before running",
                    run.analysis().title()
                );
                self.page = 3
            }
        }
    }
    fn load_profile(&mut self, run: &Capture) -> Result<()> {
        let s = &run.setup;
        ensure!(
            self.fields.error().is_none() && !self.review.pending() && !self.source_pending(),
            "Finish pending edits first"
        );
        ensure!(
            self.setup.scope == s.scope && !self.circuit.mismatch,
            "Restore the profile scope first"
        );
        ensure!(!self.data.running, "Finish or Abort the current run");
        ensure!(
            self.setup.sources.len() == s.sources.len()
                && self.setup.buses == s.buses
                && self
                    .setup
                    .sources
                    .iter()
                    .zip(&s.sources)
                    .enumerate()
                    .all(|(i, (now, old))| {
                        now.name(i) == old.name(i)
                            && now.prefix() == old.prefix()
                            && now.positive == old.positive
                            && now.negative == old.negative
                            && now.drive.anchors == old.drive.anchors
                            && now.enabled == old.enabled
                    }),
            "Source identity or order changed · restore the original sources before loading this profile"
        );
        let mut draft = self.setup.clone();
        let a = s.analysis;
        match a {
            Analysis::Ac => {
                draft.start_hz = s.start_hz;
                draft.end_hz = s.end_hz;
                draft.per_decade = s.per_decade;
                draft.spacing = s.spacing
            }
            Analysis::DcSweep => draft.dc.clone_from(&s.dc),
            Analysis::OperatingPoint => draft.dc_checks.clone_from(&s.dc_checks),
            Analysis::Transient => {
                draft.from = s.from;
                draft.step = s.step;
                draft.stop = s.stop;
                draft.period_mode = s.period_mode;
                draft.frequency.clone_from(&s.frequency);
                draft.periods = s.periods;
                draft.points = s.points;
                draft.use_ic = s.use_ic;
                draft.initial.clone_from(&s.initial)
            }
        }
        draft.outputs.remove(&a);
        if let Some(rows) = s.outputs.get(&a) {
            draft.outputs.insert(a, rows.clone());
        }
        if draft.variation != s.variation
            || draft.sweep != s.sweep
            || draft.advanced != s.advanced
            || draft.limits != s.limits
        {
            ensure!(
                draft.analyses().iter().all(|k| *k == a),
                "Shared variation, limits or advanced settings conflict with another enabled analysis"
            );
            ensure!(
                draft.advanced.globals == s.advanced.globals
                    && draft.advanced.values == s.advanced.values,
                "Model value expressions differ"
            );
            draft.variation = s.variation.clone();
            draft.sweep = s.sweep.clone();
            draft.advanced = s.advanced.clone();
            draft.limits = s.limits.clone();
        }
        self.targets.study(&self.parts, &draft, a)?;
        self.setup = draft;
        self.fields = Default::default();
        Ok(())
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn simulation_documents(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.simulation.data;
        d.project.clone_from(&self.client.record.manifest_path);
        let mut files = std::fs::read_dir(d.folder())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("cfsdf"))
                    && Some(p) != d.path.as_ref()
            })
            .collect::<Vec<_>>();
        if files.is_empty() && d.doc.charts.is_empty() && d.path.is_none() {
            return;
        }
        files.sort();
        let mut show = false;
        egui::CollapsingHeader::new("Generated")
            .default_open(true)
            .show(ui, |ui| {
                egui::CollapsingHeader::new("Simulation Documents")
                    .default_open(true)
                    .show(ui, |ui| {
                        if !d.doc.charts.is_empty() || d.path.is_some() {
                            let row = ui.selectable_label(d.active, d.name());
                            if row.double_clicked() {
                                d.active = true;
                                show = true
                            }
                            row.context_menu(|ui| {
                                if ui.button("Save As…").clicked() {
                                    d.save(true);
                                    ui.close()
                                }
                            });
                        }
                        for path in files {
                            if ui
                                .selectable_label(
                                    false,
                                    path.file_name().unwrap_or_default().to_string_lossy(),
                                )
                                .double_clicked()
                            {
                                d.open(path);
                                show = true
                            }
                        }
                    });
            });
        if show {
            self.show_owner()
        }
    }
    pub(in crate::desktop::ui) fn data_workspace(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.simulation.data.active {
            return false;
        }
        let name = self.document_name(self.tab);
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(false, name).clicked() {
                self.simulation.data.active = false
            }
            ui.selectable_label(true, self.simulation.data.name())
                .on_hover_text("Simulation Data");
            if ui.small_button("×").clicked() {
                self.simulation.data.active = false
            }
        });
        let d = &mut self.simulation;
        let e = &mut d.data;
        e.linked = false;
        if let Some(c) = e.doc.charts.get(e.doc.active) {
            let mut s = c.run.setup.clone();
            s.analysis = d.setup.analysis;
            s.enabled.clone_from(&d.setup.enabled);
            s.outputs.clone_from(&d.setup.outputs);
            s.display.clone_from(&d.setup.display);
            s.waveforms.clone_from(&d.setup.waveforms);
            s.endpoints.clone_from(&d.setup.endpoints);
            e.linked = d.circuit.available
                && !d.circuit.mismatch
                && !e.identity.is_empty()
                && c.run.design == e.identity
                && (s == d.setup
                    || d.targets
                        .active_setup(&d.setup)
                        .is_ok_and(|current| s == current));
        }
        e.workspace(ui, &self.preferences.wheel);
        if let Some(trace) = e.probe.take() {
            if e.linked
                && let Some(label) = d.probe_for(&trace)
            {
                d.locate = Some(label)
            } else {
                d.data.message = "No unique live schematic probe for this trace".into();
            }
        }
        true
    }
}
