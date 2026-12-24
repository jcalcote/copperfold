use super::*;

enum Action {
    Select(usize),
    Add(usize),
    Remove(usize),
    ClearAdditional,
}

fn add_menu(ui: &mut egui::Ui, plot: &Plot, action: &mut Option<Action>) {
    for (i, t) in plot.traces.iter().enumerate() {
        if ui.button(&t.label).clicked() {
            *action = Some(Action::Add(i));
            ui.close();
        }
    }
}

impl Dashboard {
    pub(super) fn select_wave(&mut self, i: usize) {
        let p = self.plot.as_ref().unwrap();
        if self.stacked.remove(&p.traces[i].label) && !self.empty && i != self.trace {
            self.stacked.insert(p.traces[self.trace].label.clone());
        }
        self.trace = i;
        self.empty = false;
        self.measured.clear();
        self.record_waveforms();
    }

    fn apply_wave(&mut self, action: Action) {
        let p = self.plot.as_ref().unwrap();
        match action {
            Action::Select(i) => return self.select_wave(i),
            Action::Add(i) if self.empty => return self.select_wave(i),
            Action::Add(i) => {
                if self.trace != i {
                    self.stacked.insert(p.traces[i].label.clone());
                }
            }
            Action::Remove(i) if i == self.trace => {
                if let Some(next) = p
                    .traces
                    .iter()
                    .position(|t| self.stacked.contains(&t.label))
                {
                    self.stacked.remove(&p.traces[next].label);
                    self.trace = next;
                } else {
                    self.empty = true;
                }
                self.measured.clear();
            }
            Action::Remove(i) => {
                self.stacked.remove(&p.traces[i].label);
            }
            Action::ClearAdditional => self.stacked.clear(),
        }
        self.record_waveforms();
    }

    pub(super) fn wave_menu(&mut self, ui: &mut egui::Ui) {
        self.cache_charts();
        let mut cursor = None;
        let p = self.plot.as_ref().unwrap();
        let mut action = None;
        let targets: Vec<_> = p.traces.iter().map(|t| self.probe_for(&t.label)).collect();
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Wave", |ui| {
                self.charts.wave_menu(ui, self.sample);
                ui.menu_button("Add Wave", |ui| add_menu(ui, p, &mut action));
                if ui
                    .add_enabled(!self.empty, egui::Button::new("Remove Wave"))
                    .clicked()
                {
                    action = Some(Action::Remove(self.trace));
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(!self.empty, egui::Button::new("Delete"))
                    .clicked()
                {
                    action = Some(Action::Remove(self.trace));
                    ui.close();
                }
            });
            ui.menu_button("Add waveform…", |ui| {
                for (i, t) in p.traces.iter().enumerate() {
                    let mut on =
                        !self.empty && (self.trace == i || self.stacked.contains(&t.label));
                    if ui.checkbox(&mut on, &t.label).changed() {
                        action = Some(if on {
                            Action::Add(i)
                        } else {
                            Action::Remove(i)
                        });
                    }
                }
                if ui.button("Clear additional plots").clicked() {
                    action = Some(Action::ClearAdditional);
                    ui.close();
                }
            });
            if self.empty {
                ui.weak("No waves displayed · Add waveform…");
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, t) in p.traces.iter().enumerate() {
                let selected = !self.empty && self.trace == i;
                let shown = selected || self.stacked.contains(&t.label);
                let r = ui.selectable_label(selected, &t.label);
                if r.clicked() {
                    r.request_focus();
                    action = Some(Action::Select(i));
                    cursor = Some((t.label.clone(), charts::Action::Select));
                }
                if selected
                    && r.has_focus()
                    && ui.is_enabled()
                    && !ui.ctx().text_edit_focused()
                    && !egui::Popup::is_any_open(ui.ctx())
                    && ui.memory(|m| m.top_modal_layer().is_none())
                    && ui.input_mut(|k| {
                        k.modifiers.is_none()
                            && k.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    })
                {
                    action = Some(Action::Remove(i));
                }
                r.context_menu(|ui| {
                    if p.analysis != Analysis::OperatingPoint
                        && let Some(a) = charts::commands(ui, [false; 2])
                    {
                        if !shown {
                            action = Some(Action::Add(i));
                        }
                        cursor = Some((t.label.clone(), a));
                    }
                    if ui
                        .button(if shown { "Remove Wave" } else { "Add Wave" })
                        .clicked()
                    {
                        action = Some(if shown {
                            Action::Remove(i)
                        } else {
                            Action::Add(i)
                        });
                        ui.close();
                    }
                    if let Some(label) = targets[i].clone()
                        && ui.button("Cross Probe to Schematic").clicked()
                    {
                        action = Some(Action::Select(i));
                        self.locate = Some(label);
                        ui.close();
                    }
                });
            }
            if p.analysis == Analysis::Ac && ui.checkbox(&mut self.phase, "Phase (°)").changed() {
                self.measured.clear();
            }
        });
        if let Some(a) = action {
            self.apply_wave(a);
        }
        if let Some((label, cmd)) = cursor {
            self.cache_charts();
            self.charts.raw_action(&label, cmd, self.sample);
        }
    }
}
pub(super) fn plot_menu(
    response: &egui::Response,
    p: &Plot,
    add: &mut Option<usize>,
    probe: Option<String>,
    locate: &mut Option<String>,
) {
    response.context_menu(|ui| {
        if let Some(label) = probe
            && ui.button("Cross Probe to Schematic").clicked()
        {
            *locate = Some(label);
            ui.close();
        }
        ui.menu_button("Add Wave To Plot", |ui| {
            let mut action = None;
            add_menu(ui, p, &mut action);
            if let Some(Action::Add(i)) = action {
                *add = Some(i);
            }
        });
    });
}

#[test]
fn remove_and_restore_waves_keeps_captures_pass_and_sample() {
    let pass = || Plot {
        operating: None,
        more: vec![],
        varied: Default::default(),
        readings: vec![],
        comparisons: vec![],
        axis: vec![0., 1.],
        analysis: Analysis::Transient,
        traces: ["A [V]", "B [V]"]
            .map(|name| sim::Trace {
                label: name.into(),
                values: vec![1., 2.],
                phase_deg: vec![],
            })
            .into(),
    };
    let mut d = Dashboard {
        plot: Some(Plot {
            operating: None,
            more: vec![pass()],
            ..pass()
        }),
        pass: 1,
        sample: 1,
        setup: Setup {
            probes: vec!["A".into(), "B".into()],
            limits: vec![sim::analysis::Limit {
                trace: "B [V]".into(),
                min: 1.,
                max: 2.,
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    d.apply_wave(Action::Add(1));
    d.measured = "1".into();
    d.apply_wave(Action::Select(1));
    assert_eq!(d.setup.waveforms, ["B [V]", "A [V]"]);
    assert!(d.measured.is_empty());
    d.apply_wave(Action::Remove(1));
    assert_eq!(d.setup.waveforms, ["A [V]"]);
    d.apply_wave(Action::Remove(0));
    assert!(d.empty && d.waveforms().unwrap().is_empty());
    d.apply_wave(Action::Add(1));
    assert_eq!(d.setup.waveforms, ["B [V]"]);
    assert_eq!((d.pass, d.sample, d.trace), (1, 1, 1));
    assert_eq!(d.setup.probes, ["A", "B"]);
    assert_eq!(d.setup.limits.len(), 1);
    assert_eq!(d.plot.unwrap().more[0].traces.len(), 2);
}
