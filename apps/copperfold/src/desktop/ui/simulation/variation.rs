use super::*;
use sim::variation::{Distribution, Grid, Row, targets};
use studies::entry;
impl Dashboard {
    pub(super) fn variation_settings(&mut self, ui: &mut egui::Ui) {
        for (i, name) in ["Temp. Sweep", "Sweep", "Monte Carlo"]
            .into_iter()
            .enumerate()
        {
            ui.push_id(name, |ui| {
                let v = &mut self.setup.variation;
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(
                        match i {
                            0 => &mut v.temperature,
                            1 => &mut v.sweep,
                            _ => &mut v.monte_carlo,
                        },
                        name,
                    );
                    if ui.link("Settings").clicked() {
                        self.study_settings = if self.study_settings == Some(i) {
                            None
                        } else {
                            Some(i)
                        }
                    }
                });
                if self.study_settings != Some(i) {
                    return;
                }
                let available = targets(&self.setup, i == 2);
                let choices = available.keys().cloned().collect();
                let v = &mut self.setup.variation;
                ui.group(|ui| {
                    ui.strong(format!("{name} · General"));
                    match i {
                        0 => {
                            ui.label("Temperature (°C)");
                            range(ui, &mut v.temp);
                        }
                        1 => {
                            ui.weak(
                                "Cartesian product · last parameter changes fastest · 2–64 passes",
                            );
                            let mut index = 0;
                            v.rows.retain_mut(|r| {
                                index += 1;
                                ui.push_id(index, |ui| {
                                    let mut remove = false;
                                    ui.horizontal_wrapped(|ui| {
                                        ui.checkbox(&mut r.enabled, "");
                                        choose(ui, "target", &mut r.target, &choices);
                                        ui.label(
                                            available.get(&r.target).copied().unwrap_or("Missing"),
                                        );
                                        remove = ui.small_button("Remove").clicked();
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        for kind in
                                            [Grid::Linear, Grid::Decade, Grid::Octave, Grid::List]
                                        {
                                            ui.selectable_value(
                                                &mut r.spacing,
                                                kind,
                                                format!("{kind:?}"),
                                            );
                                        }
                                    });
                                    range(ui, r);
                                    !remove
                                })
                                .inner
                            });
                            if ui.button("+ Add Parameter").clicked() {
                                let target = available
                                    .keys()
                                    .find(|k| !v.rows.iter().any(|r| r.target == **k))
                                    .cloned()
                                    .unwrap_or_default();
                                v.rows.push(Row {
                                    target,
                                    from: "1".into(),
                                    to: "2".into(),
                                    step: "1".into(),
                                    ..Default::default()
                                })
                            }
                        }
                        _ => {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Runs");
                                ui.add(egui::DragValue::new(&mut v.runs).range(2..=64));
                                ui.label("Seed");
                                ui.add(egui::DragValue::new(&mut v.seed));
                            });
                            ui.horizontal_wrapped(|ui| {
                                for (kind, name) in [
                                    (Distribution::Uniform, "Uniform"),
                                    (Distribution::Gaussian, "Gaussian"),
                                    (Distribution::WorstCase, "Worst Case"),
                                ] {
                                    ui.selectable_value(&mut v.distribution, kind, name);
                                }
                            });
                            ui.weak(match v.distribution {
                                Distribution::Gaussian => {
                                    "Unbounded · 3σ = tolerance · samples may exceed bounds"
                                }
                                Distribution::Uniform => "Independent samples within ± tolerance",
                                Distribution::WorstCase => {
                                    "Independent endpoints · no yield estimate"
                                }
                            });
                            for (k, label) in [
                                ("R", "Resistors"),
                                ("L", "Inductors"),
                                ("C", "Capacitors"),
                                ("DC", "DC sources"),
                            ] {
                                ui.horizontal_wrapped(|ui| {
                                    let mut on = v.groups.contains_key(k);
                                    if ui.checkbox(&mut on, label).changed() {
                                        if on {
                                            v.groups.insert(k.into(), 10.);
                                        } else {
                                            v.groups.remove(k);
                                        }
                                    }
                                    if let Some(value) = v.groups.get_mut(k) {
                                        percent(ui, value);
                                    }
                                });
                            }
                            ui.strong("Individual overrides");
                            ui.weak("Zero fixes nominal · zero DC stays fixed");
                            for key in available
                                .keys()
                                .chain(v.overrides.keys().filter(|k| !available.contains_key(*k)))
                                .cloned()
                                .collect::<Vec<_>>()
                            {
                                ui.push_id(&key, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(&key);
                                        let mut setting = v.overrides.get(&key).copied();
                                        if ui.selectable_label(setting.is_none(), "Group").clicked()
                                        {
                                            setting = None
                                        }
                                        if ui
                                            .selectable_label(setting == Some(None), "Exclude")
                                            .clicked()
                                        {
                                            setting = Some(None)
                                        }
                                        if ui
                                            .selectable_label(
                                                setting.flatten().is_some(),
                                                "Override",
                                            )
                                            .clicked()
                                        {
                                            setting = Some(Some(10.))
                                        }
                                        if let Some(value) = setting.as_mut() {
                                            if let Some(p) = value {
                                                percent(ui, p)
                                            }
                                            v.overrides.insert(key.clone(), *value);
                                        } else {
                                            v.overrides.remove(&key);
                                        }
                                    });
                                });
                            }
                        }
                    }
                    if ui.button("Done").clicked() {
                        self.study_settings = None
                    }
                });
            });
        }
    }
}
fn percent(ui: &mut egui::Ui, value: &mut f64) {
    ui.add(
        egui::DragValue::new(value)
            .speed(0.1)
            .range(0. ..=100.)
            .suffix(" %"),
    );
}
fn range(ui: &mut egui::Ui, row: &mut Row) {
    ui.horizontal_wrapped(|ui| {
        if row.spacing == Grid::List {
            entry(ui, "List", &mut row.list, 180.);
            ui.weak("Space-separated");
        } else {
            entry(ui, "From", &mut row.from, 62.);
            entry(ui, "To", &mut row.to, 62.);
            entry(
                ui,
                if row.spacing == Grid::Linear {
                    "Step"
                } else {
                    "Points"
                },
                &mut row.step,
                55.,
            );
        }
    });
}
