use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::{
    library::authoring,
    simulation::{extraction::*, spice, virtual_parts},
};
use egui::{Align2, FontId, vec2};
use std::io::{Read, Write};

#[derive(Default, Clone, PartialEq)]
enum Target {
    #[default]
    New,
    Current,
    Saved(Id),
}
#[derive(Default)]
pub(super) struct Wizard {
    owner: Option<ProjectRevision>,
    target: Target,
    page: usize,
    name: String,
    description: String,
    diode: bool,
    switches: [String; 4],
    curve: Curve,
    fitted: Option<(Curve, [String; 3])>,
    params: [String; 3],
    generated: String,
    text: String,
    error: String,
}
impl DesktopApp {
    pub(super) fn open_wizard(&mut self, asset: Option<&spice::SpiceAsset>) {
        let mut w = Wizard {
            owner: self.revision,
            ..Default::default()
        };
        if self.component_editor.is_some() {
            w.target = Target::Current;
        }
        if let Some(a) = asset {
            match Recipe::reopen(a) {
                Ok(r) => w.load(r),
                Err(e) => {
                    self.open_feedback(format!("{e:#}"));
                    return;
                }
            }
        }
        self.model_wizard = Some(w);
    }
    pub(super) fn model_wizard_dialog(&mut self, ctx: &egui::Context) {
        if self
            .component_editor
            .as_mut()
            .is_some_and(component_editor::Editor::take_wizard)
        {
            let a = self
                .component_editor
                .as_ref()
                .and_then(|e| e.wizard_model());
            self.open_wizard(a.as_ref());
        }
        let Some(mut w) = self.model_wizard.take() else {
            return;
        };
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let mut close = false;
        let mut finish = None;
        surface::dialog(ctx, "xspice-model").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 65.).clamp(270., 840.));
            ui.horizontal(|ui| {
                ui.strong("XSpice Model Wizard");
                ui.separator();
                ui.label(w.page_number());
            });
            ui.separator();
            let valid = egui::ScrollArea::vertical()
                .id_salt(("wizard", w.page))
                .max_height((ctx.content_rect().height() - 206.).clamp(100., 485.))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    w.contents(ui, state, self.component_editor.as_ref())
                })
                .inner;
            ui.separator();
            let stale = w.owner != self.revision;
            let message = if stale {
                "Project changed · cancel and reopen".into()
            } else if !w.error.is_empty() {
                w.error.clone()
            } else {
                valid
                    .as_ref()
                    .err()
                    .map(|e| format!("{e:#}"))
                    .unwrap_or_default()
            };
            egui::ScrollArea::vertical()
                .id_salt("wizard-error")
                .max_height(48.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.colored_label(Color32::LIGHT_RED, message);
                });
            let last = w.page == 4;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        last && valid.is_ok() && !stale,
                        egui::Button::new("Finish…"),
                    )
                    .clicked()
                {
                    finish = valid.ok().flatten();
                } else if ui
                    .add_enabled(
                        !last && valid.is_ok() && !stale,
                        egui::Button::new("Next >"),
                    )
                    .clicked()
                {
                    w.page += 1;
                    if w.page == 3 && !w.diode {
                        w.page = 4
                    }
                    if w.page == 4
                        && let Ok(src) = w.recipe().source()
                    {
                        let shown = body(&src);
                        if w.generated != shown {
                            w.generated = shown.clone();
                            w.text = shown
                        }
                    }
                    w.error.clear();
                }
                if ui
                    .add_enabled(w.page > 0, egui::Button::new("< Back"))
                    .clicked()
                {
                    w.page -= 1;
                    if w.page == 3 && !w.diode {
                        w.page = 2
                    }
                    w.error.clear();
                }
                if ui.button("Cancel").clicked()
                    || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                {
                    close = true;
                    finish = None;
                }
            });
        });
        if let Some(a) = finish {
            match w.finish(self, a) {
                Ok(done) => close = done,
                Err(e) => w.error = format!("{e:#}"),
            }
        }
        if !close {
            self.model_wizard = Some(w)
        }
    }
}
fn body(source: &str) -> String {
    source
        .split("\n* Copperfold extraction v1 ")
        .next()
        .unwrap_or_default()
        .to_owned()
}
impl Wizard {
    fn page_number(&self) -> String {
        let total = if self.diode { 5 } else { 4 };
        format!("{} / {total}", (self.page + 1).min(total))
    }
    fn load(&mut self, r: Recipe) {
        self.name = r.name;
        self.description = r.description;
        self.diode = matches!(r.family, Family::Forward { .. });
        match r.family {
            Family::Switch(values) => self.switches = values,
            Family::Forward { curve, adjusted } => {
                self.fitted = curve.fit().ok().map(|d| (curve.clone(), d.fields()));
                self.curve = curve;
                self.params = adjusted;
            }
        }
    }
    fn recipe(&self) -> Recipe {
        Recipe {
            name: self.name.clone(),
            description: self.description.clone(),
            family: if self.diode {
                Family::Forward {
                    curve: self.curve.clone(),
                    adjusted: self.params.clone(),
                }
            } else {
                Family::Switch(self.switches.clone())
            },
        }
    }
    fn finish(&self, app: &mut DesktopApp, mut asset: spice::SpiceAsset) -> Result<bool> {
        let Some(mut path) = rfd::FileDialog::new()
            .set_file_name(&asset.source)
            .add_filter("SPICE model", &["mdl"])
            .save_file()
        else {
            return Ok(false);
        };
        if path.extension().is_none() {
            path.set_extension("mdl");
        }
        ensure!(
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("mdl")),
            "Choose a new .mdl file"
        );
        ensure!(
            self.owner == app.document_status(),
            "Project changed · reopen wizard"
        );
        asset.source = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Use a UTF-8 filename")?
            .into();
        let new = virtual_parts::generate(asset.clone(), None)?;
        let mut editor = if let Target::Saved(id) = self.target {
            let state = app.state.as_ref().context("No project")?;
            Some(component_editor::Editor::edit(authoring::owned(state, id)?))
        } else {
            None
        };
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("Missing folder")?)?;
        temp.write_all(asset.contents.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(&path)
            .context("Cannot save · choose a new file")?;
        if self.target == Target::New {
            let name = new.name.clone();
            if !app.execute_result(Command::PutSimulationSymbol {
                symbol: Box::new(new),
                placement: None,
            }) {
                anyhow::bail!(
                    "Export saved at {} · project unchanged · {}",
                    path.display(),
                    app.status
                );
            }
            app.component_source = 1;
            app.component_search = name;
            app.reveal(PanelTab::Components);
            app.status = format!(
                "Saved {} · new virtual symbol in Components · Save All and review Sim Model",
                path.display()
            );
        } else {
            if editor.is_some() {
                app.component_editor = editor.take();
            }
            app.component_editor
                .as_mut()
                .context("Editor closed")?
                .stage_model(asset);
        }
        Ok(true)
    }
    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        editor: Option<&component_editor::Editor>,
    ) -> Result<Option<spice::SpiceAsset>> {
        match self.page {
            0 => {
                ui.add_space(36.);
                ui.heading("SPICE Model Wizard");
                ui.label("Create a reusable project symbol or stage a definition on an authored component. Review terminal mapping in Sim Model before use.");
                ui.label("Finish exports a separate .mdl file. Cancel leaves the project and disk unchanged.");
                ui.add_space(14.);
                if editor.is_none() {
                    ui.radio_value(&mut self.target, Target::New, "New virtual component");
                    for s in state
                        .symbols
                        .symbols
                        .iter()
                        .filter(|s| authoring::custom(s))
                    {
                        ui.radio_value(
                            &mut self.target,
                            Target::Saved(s.id),
                            format!("Attach to {} · stage in Component Editor", s.name),
                        );
                    }
                    ui.collapsing("Revise saved wizard model…", |ui| {
                        let mut found = false;
                        for s in &state.symbols.symbols {
                            if let Some(o) = &s.import {
                                for a in &o.spice_models {
                                    if let Ok(recipe) = Recipe::reopen(a) {
                                        found = true;
                                        if ui
                                            .button(format!(
                                                "{} · {} · {:.10}",
                                                s.name, a.source, a.sha256
                                            ))
                                            .clicked()
                                        {
                                            self.load(recipe);
                                            self.page = 1;
                                        }
                                    }
                                }
                            }
                        }
                        if !found {
                            ui.label("No wizard evidence in the project library.");
                        }
                    });
                } else {
                    ui.radio_value(
                        &mut self.target,
                        Target::Current,
                        "Attach to the open component draft · review and Apply separately",
                    );
                    ui.radio_value(
                        &mut self.target,
                        Target::New,
                        "New virtual component · separate from this draft",
                    );
                }
            }
            1 => {
                ui.heading("Select the device and name the model");
                ui.radio_value(&mut self.diode, false, "Voltage-controlled switch");
                ui.radio_value(&mut self.diode, true, "Diode · forward-bias extraction");
                field(ui, "Model Name", &mut self.name);
                field(ui, "Description", &mut self.description);
                self.recipe().check_name()?;
            }
            2 if !self.diode => {
                ui.heading("Voltage-controlled switch");
                ui.label("Leave optional fields blank to inherit defaults. Use SPICE suffixes, e.g. 1Meg. M means milli.");
                for (s, label) in self.switches.iter_mut().zip([
                    "VT · threshold (V) · 0",
                    "VH · half hysteresis (V) · 0",
                    "RON (Ω) · 1",
                    "ROFF (Ω) · 1/GMIN = 1T",
                ]) {
                    field(ui, label, s)
                }
                ui.label("P, N · switched path     CP, CN · control voltage");
                self.recipe().source()?;
            }
            2 => self.input(ui)?,
            3 => self.review(ui)?,
            _ => {
                ui.heading(if self.diode {
                    "The Diode Spice Model"
                } else {
                    "The Voltage-Controlled Switch Spice Model"
                });
                ui.label(if self.diode {
                    "A K · IS (A), N, RS (Ω) · 27 °C"
                } else {
                    "P N CP CN · VT and VH (V), RON and ROFF (Ω)"
                });
                ui.label(if self.target == Target::New {
                    "Export .mdl and create a new virtual library symbol"
                } else {
                    "Export .mdl and stage in Component Editor · verify mapping before Apply"
                });
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut self.text)
                            .code_editor()
                            .desired_rows(10)
                            .desired_width(f32::INFINITY)
                            .char_limit(spice::LIMIT),
                    )
                    .changed()
                {
                    self.error.clear();
                }
                let recipe = self.recipe();
                let source = if self.generated == self.text {
                    ui.weak("Wizard input and conditions will be saved in inert comments. Review is still required.");
                    recipe.source()?
                } else {
                    ui.colored_label(
                        Color32::ORANGE,
                        "Edited source · fit evidence removed. Restore to retain wizard data.",
                    );
                    if ui.button("Restore generated source").clicked() {
                        self.text.clone_from(&self.generated)
                    }
                    self.text.clone()
                };
                return Ok(Some(recipe.preview(&source)?));
            }
        }
        Ok(None)
    }
    fn input(&mut self, ui: &mut egui::Ui) -> Result<()> {
        ui.heading("Forward-bias Diode Current");
        ui.label("Use linear voltage and current values. Mark independent checks to withhold them from the fit.");
        field(ui, "Document / source", &mut self.curve.reference);
        field(ui, "Revision", &mut self.curve.revision);
        field(ui, "Page / figure", &mut self.curve.page_figure);
        field(ui, "Test conditions", &mut self.curve.conditions);
        field(
            ui,
            "Temperature (°C) · 27 only",
            &mut self.curve.temperature,
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Vd");
            for v in ["V", "mV"] {
                ui.selectable_value(&mut self.curve.volts, v.into(), v);
            }
            ui.separator();
            ui.label("Id");
            for v in ["A", "mA", "µA"] {
                ui.selectable_value(&mut self.curve.amps, v.into(), v);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Clear Fields").clicked() {
                self.curve.points.clear();
                self.error.clear();
            }
            if ui
                .button("Import Data…")
                .on_hover_text("CSV · V,mA[,check] with 0 for fit, 1 for check. Units must match.")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .pick_file()
            {
                let load = || -> Result<Vec<Sample>> {
                    let mut bytes = vec![];
                    std::fs::File::open(path)?
                        .take((spice::LIMIT + 1) as u64)
                        .read_to_end(&mut bytes)?;
                    self.curve.csv(&bytes)
                };
                match load() {
                    Ok(p) => {
                        self.curve.points = p;
                        self.error.clear()
                    }
                    Err(e) => {
                        self.error = format!("Import failed · previous data retained · {e:#}")
                    }
                }
            }
            if ui
                .add_enabled(
                    self.curve.points.len() < MAX_POINTS,
                    egui::Button::new("Add point"),
                )
                .clicked()
            {
                self.curve.points.push(Default::default());
                self.error.clear()
            }
            if !self.error.is_empty() && ui.button("Use previous data").clicked() {
                self.error.clear()
            }
        });
        let mut remove = None;
        let width = ((ui.available_width() - 110.) / 2.).clamp(110., 205.);
        egui::ScrollArea::horizontal()
            .id_salt("sample-width")
            .show(ui, |ui| {
                egui::Grid::new("samples")
                    .striped(true)
                    .spacing(vec2(12., 3.))
                    .show(ui, |ui| {
                        ui.label(format!("Vd ({})", self.curve.volts));
                        ui.label(format!("Id ({})", self.curve.amps));
                        ui.label("Check");
                        ui.end_row();
                        for (i, p) in self.curve.points.iter_mut().enumerate() {
                            for s in [&mut p.voltage, &mut p.current] {
                                ui.add_sized(
                                    [width, 20.],
                                    egui::TextEdit::singleline(s).char_limit(48),
                                );
                            }
                            ui.checkbox(&mut p.withheld, "");
                            if ui.small_button("×").clicked() {
                                remove = Some(i)
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(i) = remove {
            self.curve.points.remove(i);
        }
        ensure!(self.error.is_empty(), "Resolve CSV import error");
        if self.fitted.as_ref().is_none_or(|(c, _)| c != &self.curve) {
            self.params = self.curve.fit()?.fields();
            self.fitted = Some((self.curve.clone(), self.params.clone()));
        }
        Ok(())
    }
    fn review(&mut self, ui: &mut egui::Ui) -> Result<()> {
        ui.heading("Forward-bias Diode Current");
        ui.label(format!(
            "{} · {} · {} · {} · 27 °C",
            self.curve.reference,
            self.curve.revision,
            self.curve.page_figure,
            self.curve.conditions
        ));
        let fit = &self.fitted.as_ref().unwrap().1;
        let current = Diode::parse(&self.params);
        let controls = |ui: &mut egui::Ui| {
            ui.strong("Extracted Parameters");
            if ui.button("Restore").clicked() {
                self.params.clone_from(fit)
            }
            for (p, k) in self.params.iter_mut().zip(["IS (A)", "N", "RS (Ω)"]) {
                ui.label(k);
                ui.add(egui::TextEdit::singleline(p).desired_width(144.));
            }
        };
        let mut controls = controls;
        if ui.available_width() > 595. {
            ui.horizontal_top(|ui| {
                let w = ui.available_width() - 182.;
                ui.allocate_ui_with_layout(
                    vec2(w, 222.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(w);
                        ui.set_min_height(222.);
                        if let Ok(d) = current
                            && let Ok(r) = self.curve.evaluate(d)
                        {
                            plot(ui, &r, d)
                        } else {
                            ui.weak("Enter valid parameters to update the plot.");
                        }
                    },
                );
                ui.vertical(controls);
            });
        } else {
            controls(ui);
            let d = Diode::parse(&self.params)?;
            plot(ui, &self.curve.evaluate(d)?, d);
        }
        let r = self.curve.evaluate(Diode::parse(&self.params)?)?;
        if fit != &self.params {
            ui.colored_label(
                Color32::ORANGE,
                "Adjusted parameters · Restore returns to latest fit",
            );
        }
        residuals(ui, r);
        Ok(())
    }
}

/// Read only the saved model. Wizard validation checks source integrity
/// before the caller caches the recipe. Never overwrite adjusted parameters.
pub(super) fn show_evidence(ui: &mut egui::Ui, recipe: &Recipe) -> Result<()> {
    let Family::Forward { curve, adjusted } = &recipe.family else {
        anyhow::bail!("Expected forward diode evidence")
    };
    let diode = Diode::parse(adjusted)?;
    let report = curve.evaluate(diode)?;
    ui.strong("Forward-bias Diode Current");
    ui.label(format!(
        "{} · revision {} · {}",
        curve.reference, curve.revision, curve.page_figure
    ));
    ui.label(format!("{} · {} °C", curve.conditions, curve.temperature));
    ui.add(
        egui::Label::new(format!(
            "Source axes · Vd ({}) · Id ({}) · {}",
            curve.volts, curve.amps, recipe.description
        ))
        .wrap(),
    );
    ui.label(format!(
        "Embedded model · IS {} A · N {} · RS {} Ω",
        adjusted[0], adjusted[1], adjusted[2]
    ));
    ui.weak("Linear overlay of the embedded model before instance overrides. Check points were excluded from fitting.");
    plot(ui, &report, diode);
    residuals(ui, report);
    Ok(())
}

fn residuals(ui: &mut egui::Ui, r: Report) {
    ui.label(format!(
        "Fit samples · RMS {:.6} mV · relative RMS {:.6}% · {:.4}…{:.4} mA",
        r.rms_mv,
        r.rms_percent,
        r.range[0] * 1000.,
        r.range[1] * 1000.
    ));
    ui.weak("Forward only. Switching, reverse bias, capacitance and thermal behavior unknown.");
    if !r.points.iter().any(|p| p.withheld) {
        ui.colored_label(Color32::ORANGE, "No independent check data");
    }
    egui::ScrollArea::horizontal().show(ui, |ui| {
        // The Dashboard wraps ordinary labels. A sign or decimal must
        // stay with its digits, even when scrolling to the last columns.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        egui::Grid::new("residuals")
            .spacing(vec2(12., 2.))
            .striped(true)
            .show(ui, |ui| {
                for label in [
                    "Sample",
                    "I (mA)",
                    "Measured (V)",
                    "Predicted (V)",
                    "Error (mV)",
                    "Error (%)",
                ] {
                    ui.strong(label);
                }
                ui.end_row();
                for p in r.points {
                    ui.label(if p.extrapolated {
                        "Check · extrapolated"
                    } else if p.withheld {
                        "Check"
                    } else {
                        "Fit"
                    });
                    let delta = p.predicted - p.voltage;
                    for n in [
                        p.current * 1000.,
                        p.voltage,
                        p.predicted,
                        delta * 1000.,
                        delta * 100. / p.voltage,
                    ] {
                        ui.monospace(format!("{n:.6}"));
                    }
                    ui.end_row();
                }
            });
    });
}
fn field(ui: &mut egui::Ui, label: &str, text: &mut String) {
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([180., 20.], egui::Label::new(label));
        ui.add(
            egui::TextEdit::singleline(text).desired_width(ui.available_width().clamp(100., 400.)),
        );
    });
}
fn plot(ui: &mut egui::Ui, r: &Report, d: Diode) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 196.), egui::Sense::hover());
    let area = Rect::from_min_max(rect.min + vec2(49., 10.), rect.max - vec2(22., 28.));
    let p = ui.painter_at(rect);
    let min = r
        .points
        .iter()
        .map(|p| p.voltage.min(p.predicted))
        .fold(f64::INFINITY, f64::min)
        * 0.95;
    let max = r
        .points
        .iter()
        .map(|p| p.voltage.max(p.predicted))
        .fold(0., f64::max)
        * 1.02;
    let peak = r.points.iter().map(|p| p.current).fold(0., f64::max) * 1.05;
    let at = |v: f64, i: f64| {
        area.left_bottom()
            + vec2(
                ((v - min) / (max - min)) as f32 * area.width(),
                -(i / peak) as f32 * area.height(),
            )
    };
    let text = |point, s: String| {
        p.text(
            point,
            Align2::CENTER_CENTER,
            s,
            FontId::monospace(10.),
            ui.visuals().text_color(),
        )
    };
    for k in 0..=4 {
        let v = min + (max - min) * k as f64 / 4.;
        let i = peak * k as f64 / 4.;
        let grid = Stroke::new(1., Color32::from_gray(85));
        p.line_segment([at(v, 0.), at(v, peak)], grid);
        p.line_segment([at(min, i), at(max, i)], grid);
        text(at(v, 0.) + vec2(0., 13.), format!("{v:.3}"));
        text(at(min, i) - vec2(25., 0.), format!("{:.2}", i * 1000.));
    }
    let mut points = r.points.iter().collect::<Vec<_>>();
    points.sort_by(|a, b| a.current.total_cmp(&b.current));
    let mut last = None;
    let mut prev = None;
    for pt in points {
        let here = at(pt.voltage, pt.current);
        p.circle_filled(
            here,
            3.5,
            if pt.withheld {
                Color32::GOLD
            } else {
                Color32::LIGHT_RED
            },
        );
        if !pt.withheld {
            if let Some(a) = last {
                p.line_segment([a, here], Stroke::new(1., Color32::LIGHT_RED));
            }
            last = Some(here);
        }
        if let Some(i) = prev {
            let mut a = at(d.voltage(i), i);
            for j in 1..=40 {
                let t = i + (pt.current - i) * (j as f64 / 40.);
                let b = at(d.voltage(t), t);
                p.line_segment([a, b], Stroke::new(1.5, Color32::LIGHT_GREEN));
                a = b;
            }
        }
        prev = Some(pt.current);
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("X · Vd (V)    Y · Id (mA)");
        ui.colored_label(Color32::LIGHT_RED, "Measured");
        ui.colored_label(Color32::LIGHT_GREEN, "Calculated");
        ui.colored_label(Color32::GOLD, "Check");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    #[test]
    fn s5_stable_extraction_controls() -> Result<()> {
        let mut curve = Curve {
            reference: "Synthetic".into(),
            conditions: "Forward".into(),
            temperature: "27".into(),
            volts: "V".into(),
            amps: "mA".into(),
            ..Default::default()
        };
        curve.points=curve.csv(b"V,mA,check\n0.718170275,0.01,0\n0.769384214,0.03,0\n0.825668413,0.1,0\n0.935839559,1,0\n1.072740705,10,0\n1.189888651,30,0\n1.279671091,50,1")?;
        let mut w = Wizard {
            curve,
            page: 4,
            ..Default::default()
        };
        assert_eq!(w.page_number(), "4 / 4");
        w.diode = true;
        assert_eq!(w.page_number(), "5 / 5");
        for width in [840., 395.] {
            let ctx = egui::Context::default();
            let render = |w: &mut Wizard, input: bool| {
                let mut labels = HashMap::new();
                for _ in 0..4 {
                    let mut frame = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1100.))),
                            ..Default::default()
                        },
                        |ui| {
                            ui.set_width(width - 12.);
                            if input {
                                w.input(ui).unwrap();
                            } else {
                                let _ = w.review(ui);
                            }
                        },
                    );
                    labels.clear();
                    frame.textures_delta.clear();
                    for s in frame.shapes {
                        if let egui::Shape::Text(t) = s.shape {
                            let rect = Rect::from_min_size(t.pos, t.galley.size());
                            labels.insert(t.galley.text().to_owned(), rect.intersect(s.clip_rect));
                        }
                    }
                }
                labels
            };
            let rows = render(&mut w, true);
            assert!(rows["0.718170275"].width() > 65., "{rows:?}");
            let plot = render(&mut w, false);
            assert!(
                plot["Measured"].width() > 48. && plot["Measured"].height() < 23.,
                "{plot:?}"
            );
            assert!(plot["Calculated"].bottom() < plot["Sample"].top());
            w.params[0].clear();
            let invalid = render(&mut w, false);
            assert_eq!(plot["Restore"], invalid["Restore"]);
            w.params = w.curve.fit()?.fields();
        }
        Ok(())
    }
}

#[test]
fn s11_residual_headings_and_signed_values_stay_whole() {
    for width in [390., 730.] {
        let ctx = egui::Context::default();
        let mut labels = std::collections::BTreeSet::new();
        for _ in 0..4 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 400.))),
                    ..Default::default()
                },
                |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    residuals(
                        ui,
                        Report {
                            range: [0.001, 0.02],
                            rms_mv: 0.,
                            rms_percent: 0.,
                            points: vec![Prediction {
                                voltage: 1.25,
                                predicted: 1.21,
                                current: 0.05,
                                withheld: true,
                                extrapolated: true,
                            }],
                        },
                    );
                },
            );
            out.textures_delta.clear();
            labels.clear();
            for s in out.shapes {
                if let egui::Shape::Text(t) = s.shape {
                    let text = t.galley.text();
                    if !text.starts_with("Fit samples") && !text.starts_with("Forward only") {
                        assert_eq!(t.galley.rows.len(), 1, "{width} · {text}");
                        labels.insert(text.to_owned());
                    }
                }
            }
        }
        assert!(
            labels.contains("Sample") && labels.contains("50.000000"),
            "{labels:?}"
        );
        if width > 700. {
            for expected in [
                "Measured (V)",
                "Predicted (V)",
                "Error (mV)",
                "Error (%)",
                "-40.000000",
                "-3.200000",
            ] {
                assert!(labels.contains(expected), "{labels:?}");
            }
        }
    }
}
