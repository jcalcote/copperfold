//! Per-experiment choices. A provider attachment is a candidate until reviewed.
use super::*;
use sim::{
    Part,
    spice::{self, Assignment, SpiceAsset},
};

impl Dashboard {
    pub(in super::super) fn component_models(
        &mut self,
        ui: &mut egui::Ui,
        reference: &str,
        available: usize,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Simulation model");
            let assigned = self.setup.parts.iter().find(|b| b.reference == reference);
            let name = match assigned.map(|b| &b.model) {
                Some(Model::Spice(m)) => format!(
                    "{} · {}",
                    m.asset.definition,
                    if m.reviewed {
                        "reviewed"
                    } else {
                        "review required"
                    }
                ),
                Some(Model::Resistor) => "Resistor".into(),
                Some(Model::Capacitor) => "Capacitor".into(),
                Some(Model::Inductor) => "Inductor".into(),
                Some(Model::Diode(_)) => "Diode fit".into(),
                None if available > 0 => format!("{available} available"),
                None => "Not selected".into(),
            };
            ui.label(name);
            if ui
                .button(if assigned.is_some() {
                    "Edit Model…"
                } else {
                    "Add Model…"
                })
                .clicked()
            {
                self.open = true;
                self.reveal = true;
                self.focus_part = Some(reference.to_owned());
            }
        });
    }
    pub(super) fn focus_model(&mut self) {
        if let Some(name) = self.focus_part.take() {
            self.page = 0;
            self.search = name.clone();
            self.message = if self.parts.get(&name).is_some_and(|p| p.pins.len() >= 2) {
                "Check the part to include it, then review its model below.".into()
            } else {
                "Connect two or more pins before verification. For repeated sheets choose a physical reference.".into()
            };
        }
    }
}

pub(super) fn suggested(name: &str, part: &Part, assets: &[SpiceAsset]) -> Binding {
    let mut b = Binding::suggest(name, part).unwrap_or_else(|| Binding {
        reference: name.into(),
        positive: part.pins.keys().next().cloned().unwrap_or_default(),
        negative: part.pins.keys().nth(1).cloned().unwrap_or_default(),
        model: empty_diode(),
    });
    if let [asset] = assets
        && let Ok(m) = Assignment::suggest(asset.clone(), part)
    {
        b.model = Model::Spice(Box::new(m));
    }
    b
}

pub(super) fn editor(
    ui: &mut egui::Ui,
    b: &mut Binding,
    part: &Part,
    assets: &[SpiceAsset],
    files: &mut Vec<SpiceAsset>,
    message: &mut String,
) {
    // On reopen the experiment retains the full source, even if the
    // original file or supplier link no longer exists.
    if files.is_empty()
        && let Model::Spice(m) = &b.model
        && spice::definition(&m.asset).is_ok()
        && let Ok(mut definitions) = spice::discover(&m.asset.source, &m.asset.contents)
    {
        for asset in &mut definitions {
            if asset.definition == m.asset.definition {
                asset.pin_hints.clone_from(&m.asset.pin_hints);
            }
        }
        *files = definitions;
    }
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Generic model…", |ui| {
            for t in sim::generic::LIBRARY {
                if ui.button(t.name).on_hover_text(t.note).clicked() {
                    if matches!(&b.model, Model::Spice(m) if m.asset.source==format!("Generic {}.lib",t.name)) {
                        ui.close();
                        continue;
                    }
                    let vals = t.defaults.iter().map(|x| x.1).collect::<Vec<_>>();
                    match t
                        .asset(&vals)
                        .and_then(|asset| Assignment::suggest(asset, part))
                    {
                        Ok(mut m) => {
                            if let Model::Spice(old)=&b.model
                                && let Ok(a)=spice::definition(&old.asset)
                                && let Ok(b)=spice::definition(&m.asset)
                                && a.terminals==b.terminals
                                && b.valid_mapping(&old.pins)
                            {
                                m.pins.clone_from(&old.pins);
                            }
                            b.model=Model::Spice(Box::new(m));
                        }
                        Err(e) => *message = e.to_string(),
                    }
                    ui.close();
                }
            }
        });
        if ui.button("Load SPICE file…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("SPICE", spice::EXTENSIONS)
                .pick_file()
        {
            match spice::read(&path) {
                Ok(models) => {
                    *files = models;
                    if let [asset] = files.as_slice() {
                        match Assignment::suggest(asset.clone(), part) {
                            Ok(m) => b.model = Model::Spice(Box::new(m)),
                            Err(e) => *message = format!("{e:#}"),
                        }
                    } else {
                        *message = "Choose a definition from the file".into()
                    }
                }
                Err(e) => *message = format!("Cannot import {} · {e:#}",path.display()),
            }
        }
        for (label, choices) in [("From part", assets), ("From file", files.as_slice())] {
            if choices.is_empty() {
                continue;
            }
            ui.menu_button(format!("{label} ({})", choices.len()), |ui| {
                for m in choices {
                    if ui
                        .button(format!("{} · {}", m.definition, m.source))
                        .clicked()
                    {
                        match Assignment::suggest(m.clone(), part) {
                            Ok(a) => b.model = Model::Spice(Box::new(a)),
                            Err(e) => *message = format!("{e:#}"),
                        }
                        ui.close();
                    }
                }
            });
        }
    });
    let Model::Spice(m) = &mut b.model else {
        return;
    };
    if let Some(t) = sim::generic::LIBRARY
        .iter()
        .find(|t| m.asset.source == format!("Generic {}.lib", t.name))
    {
        let mut values = m
            .asset
            .contents
            .lines()
            .filter_map(|line| {
                line.strip_prefix(".param ")?
                    .split_once('=')?
                    .1
                    .parse::<f64>()
                    .ok()
            })
            .collect::<Vec<_>>();
        if t.asset(&values).is_ok_and(|a| a == m.asset) {
            ui.weak(t.note);
            ui.horizontal_wrapped(|ui| {
                let before = values.clone();
                for ((name, _), v) in t.defaults.iter().zip(&mut values) {
                    number(ui, name, v);
                }
                if values != before {
                    m.reviewed = false;
                    match t.asset(&values) {
                        Ok(asset) => m.asset = asset,
                        Err(e) => *message = e.to_string(),
                    }
                }
            });
        }
    }
    let def = match spice::definition(&m.asset) {
        Ok(d) if d.terminals.len() == m.pins.len() => d,
        invalid => {
            let error = invalid
                .err()
                .map_or_else(|| "Wrong terminal count".into(), |e| format!("{e:#}"));
            ui.colored_label(
                Color32::YELLOW,
                format!(
                    "{} · {} · {error} · reload the source",
                    m.asset.definition, m.asset.source
                ),
            );
            return;
        }
    };
    ui.strong(format!("{} · {}", m.asset.definition, m.asset.source))
        .on_hover_text(format!("SHA-256 {}", m.asset.sha256));
    ui.collapsing("View SPICE source", |ui| {
        if ui.button("Save model as…").clicked() {
            crate::desktop::library::save_model(&m.asset, message);
        }
        egui::ScrollArea::both().max_height(160.).show(ui, |ui| {
            ui.monospace(&m.asset.contents);
        });
    });
    let pins = part.pins.keys().cloned().collect();
    egui::Grid::new("terminal_map").show(ui, |ui| {
        ui.strong("Model terminal");
        ui.strong("Symbol pin");
        ui.strong("Net");
        ui.end_row();
        for (i, (term, pin)) in def.terminals.iter().zip(&mut m.pins).enumerate() {
            ui.label(term);
            let old = pin.clone();
            choose(ui, &format!("pin_{i}"), pin, &pins);
            if old != *pin {
                m.reviewed = false
            }
            ui.label(
                part.pins
                    .get(pin)
                    .map_or("Unassigned or disconnected", String::as_str),
            );
            ui.end_row();
        }
    });
    for text in m.mapping_warnings(&def) {
        ui.colored_label(Color32::YELLOW, text);
    }
    if def.is_mosfet() && ui.small_button("Tie body to source").clicked() {
        m.pins[3] = m.pins[2].clone();
        m.reviewed = false;
    }
    if m.pins.iter().all(|p| part.pins.contains_key(p)) && def.valid_mapping(&m.pins) {
        ui.checkbox(
            &mut m.reviewed,
            "I reviewed the model, pin mapping and operating range",
        );
    } else {
        ui.colored_label(
            Color32::YELLOW,
            "Map every terminal to a different connected pin.",
        );
    }
    ui.weak("Save setup as… retains this model and mapping with the experiment.");
}
