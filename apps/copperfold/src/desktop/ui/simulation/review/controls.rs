use super::*;
use sim::spice::{self, Assignment, Setting};

pub(super) fn unreview(b: &mut Binding) {
    match &mut b.model {
        Model::Spice(m) => m.reviewed = false,
        Model::Diode(f) => f.reviewed = false,
        _ => {}
    }
}

/// Preserve known terminals by *name*. Unknown terminals remain empty.
/// Orphan settings block validation until explicitly discarded.
pub(super) fn migrate(old: &Binding, new: &mut Binding) {
    let (Model::Spice(previous), Model::Spice(candidate)) = (&old.model, &mut new.model) else {
        return;
    };
    new.instance.parameters.clone_from(&old.instance.parameters);
    candidate.reviewed = false;
    if let (Ok(a), Ok(b)) = (
        spice::definition(&previous.asset),
        spice::definition(&candidate.asset),
    ) {
        candidate.pins = b
            .terminals
            .iter()
            .map(|name| {
                a.terminals
                    .iter()
                    .position(|n| n == name)
                    .and_then(|i| previous.pins.get(i))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
    }
}

impl Proposal {
    pub(super) fn reuse(&mut self, pkg: &sim::Package, from: u16, other: &Binding) {
        let mut next = other.clone();
        let Model::Spice(m) = &mut next.model else {
            return;
        };
        m.reviewed = false;
        match pkg.reuse(from, self.unit, &m.pins) {
            Ok(pins) => {
                m.pins = pins;
                self.error.clear();
            }
            Err(e) => {
                m.pins.fill(String::new());
                self.error = e.to_string();
            }
        }
        next.instance = Default::default();
        self.binding = Some(next);
        self.attributes(true);
    }
}

pub(super) fn comparison(ui: &mut egui::Ui, old: &Binding, new: &Binding) {
    ui.strong("Compare revisions · recheck terminals by name");
    for (label, b) in [("Current", old), ("Proposed", new)] {
        if let Model::Spice(m) = &b.model {
            ui.label(format!(
                "{label} · {} · {}",
                m.asset.definition, m.asset.source
            ));
            ui.weak(format!("SHA-256 {}", m.asset.sha256));
            if let Ok(def) = spice::definition(&m.asset) {
                ui.label(
                    def.terminals
                        .iter()
                        .zip(&m.pins)
                        .map(|(k, v)| format!("{k} = {v}"))
                        .collect::<Vec<_>>()
                        .join(" · "),
                );
            }
            match spice::configured(&m.asset, &b.instance.parameters) {
                Ok(def) => {
                    ui.label(
                        def.parameters
                            .iter()
                            .map(|p| format!("{} = {} {}", p.name, p.value, p.unit))
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                }
                Err(e) => {
                    ui.colored_label(Color32::ORANGE, format!("{e:#}"));
                }
            }
        }
    }
}

pub(super) fn symbol_map(ui: &mut egui::Ui, s: &sim::Section, part: &Part, b: &Binding) {
    let terms = match &b.model {
        Model::Spice(m) => spice::definition(&m.asset)
            .map(|d| d.terminals)
            .unwrap_or_default(),
        _ if empty(b) => vec![],
        _ => vec!["+".into(), "−".into()],
    };
    ui.strong("Pin Mapping");
    egui::ScrollArea::both()
        .max_height(132.)
        .id_salt("section pins")
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            egui::Grid::new("section pins grid")
                .min_col_width(96.)
                .striped(true)
                .show(ui, |ui| {
                    for label in ["Schematic Pin", "Net", "Model Pin"] {
                        ui.strong(label);
                    }
                    ui.end_row();
                    for p in &s.symbol.pins {
                        let mut label = p.number.clone();
                        if !matches!(p.name.trim(), "" | "~") {
                            label.push_str(&format!(" ({})", p.name));
                        }
                        if p.shared {
                            label.push_str(" · shared");
                        }
                        ui.label(label);
                        ui.label(if s.unavailable(p) {
                            "NC"
                        } else {
                            part.pins
                                .get(&p.number)
                                .map_or("Unavailable", String::as_str)
                        });
                        let mapped = b
                            .pins()
                            .into_iter()
                            .zip(&terms)
                            .filter(|(pin, _)| *pin == p.number)
                            .map(|(_, term)| term.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.label(if mapped.is_empty() { "Unused" } else { &mapped });
                        ui.end_row();
                    }
                });
        });
    super::super::super::symbol_styles::preview(ui, &s.symbol.name, &s.symbol, None);
}

fn number(value: f64) -> String {
    let decimal = value.to_string();
    let scientific = format!("{value:e}");
    if decimal.len() > scientific.len() {
        scientific
    } else {
        decimal
    }
}

pub(super) fn parameters(
    ui: &mut egui::Ui,
    m: &mut Assignment,
    settings: &mut Vec<Setting>,
    show: &mut bool,
    filter: &mut usize,
) {
    if ui.selectable_label(*show, "View Parameters").clicked() {
        *show = !*show;
    }
    if settings.iter().any(|s| !s.show && !s.value.is_empty()) {
        ui.label("Hidden overrides active");
        hidden(ui, m, settings);
    }
    let Ok(def) = spice::definition(&m.asset) else {
        return;
    };
    settings.retain(|s| {
        if def
            .parameters
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&s.name))
        {
            return true;
        }
        ui.colored_label(
            Color32::ORANGE,
            format!(
                "Lost parameter {} = {} · absent from this revision",
                s.name, s.value
            ),
        );
        let reset = ui.button(format!("Reset lost {}", s.name)).clicked();
        if reset {
            m.reviewed = false;
        }
        !reset
    });
    if !*show {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, name) in ["All", "Component", "Model"].iter().enumerate() {
            ui.selectable_value(filter, i, *name);
        }
    });
    ui.weak("Default in grey · blank resets · m = milli, meg = mega");
    if def.parameters.is_empty() {
        ui.label("No declared parameters");
        return;
    }
    ui.strong("Name      Value                  Show in Component");
    if edit_values(ui, m, settings, Some(*filter)) {
        m.reviewed = false;
    }
}

fn hidden(ui: &mut egui::Ui, m: &Assignment, settings: &[Setting]) {
    if let Ok(def) = spice::configured(&m.asset, settings) {
        for p in &def.parameters {
            if settings
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&p.name) && !s.show && !s.value.is_empty())
            {
                ui.strong(format!(
                    "{} = {} {} · hidden override",
                    p.name,
                    number(p.value),
                    p.unit
                ));
            }
        }
    }
}

fn edit_values(
    ui: &mut egui::Ui,
    m: &Assignment,
    settings: &mut Vec<Setting>,
    filter: Option<usize>,
) -> bool {
    let Ok(defaults) = spice::definition(&m.asset) else {
        return false;
    };
    let result = spice::configured(&m.asset, settings);
    let mut changed = false;
    for (i, p) in defaults.parameters.iter().enumerate() {
        let mut setting = settings
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&p.name))
            .cloned()
            .unwrap_or_else(|| Setting {
                name: p.name.clone(),
                ..Default::default()
            });
        if !setting.show && (filter.is_none() || filter == Some(1) && setting.value.is_empty()) {
            continue;
        }
        let old = setting.clone();
        ui.push_id(&p.name, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_sized([60., 20.], egui::Label::new(&p.name));
                ui.add(
                    egui::TextEdit::singleline(&mut setting.value)
                        .id_salt("value")
                        .desired_width(78.)
                        .text_color(ui.visuals().strong_text_color())
                        .hint_text(&p.expression),
                );
                if filter.is_some() {
                    ui.checkbox(&mut setting.show, "Show in Component");
                }
                if !setting.value.is_empty() && ui.small_button("Reset").clicked() {
                    setting.value.clear();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!("Default {} ({})", p.expression, number(p.value)));
                if let Ok(d) = &result {
                    let value = format!(
                        "{} {} {}",
                        if setting.value.is_empty() {
                            "Effective"
                        } else {
                            "Override"
                        },
                        number(d.parameters[i].value),
                        p.unit
                    );
                    if setting.value.is_empty() {
                        ui.label(value);
                    } else {
                        ui.strong(value);
                    }
                } else if !setting.value.is_empty() {
                    ui.colored_label(Color32::ORANGE, "! Check value");
                }
            });
        });
        if old != setting {
            let value_changed = old.value != setting.value;
            settings.retain(|s| s.name != old.name);
            if setting.show || !setting.value.trim().is_empty() {
                settings.push(setting);
            }
            changed |= value_changed;
        }
    }
    if let Err(e) = result {
        ui.colored_label(Color32::LIGHT_RED, format!("{e:#}"));
    }
    changed
}

impl Dashboard {
    /// Properties participates in the same transaction. Limit inline Apply
    /// to one visible consumer. Source changes still require Dashboard review.
    pub(in super::super) fn component_values(
        &mut self,
        ui: &mut egui::Ui,
        row: usize,
        multipart: bool,
    ) {
        let current = &self.setup.parts[row];
        let name = current.reference.clone();
        let focused = self
            .review
            .drafts
            .get(&name)
            .filter(|d| d.slot() == Slot::Row(row));
        let can_edit = (!self.review.pending()
            || (self.review.drafts.len() == 1
                && self.review.parked.is_empty()
                && focused.is_some_and(|d| d.property)))
            && current.instance.link.is_some()
            && self.targets.check_link(current).is_ok();
        let mut b = focused
            .filter(|d| d.property)
            .and_then(|d| d.binding.clone())
            .unwrap_or_else(|| current.clone());
        let mut changed = false;
        ui.add_enabled_ui(can_edit, |ui| {
            if multipart {
                if b.instance.package {
                    ui.label("Package model · no partial exclusion");
                } else {
                    changed |= ui
                        .checkbox(&mut b.instance.excluded, "Exclude part from simulation")
                        .changed();
                }
            }
            if let Model::Spice(m) = &b.model {
                if b.instance.parameters.iter().any(|p| p.show) {
                    ui.weak("Instance parameters · blank resets");
                    changed |= edit_values(ui, m, &mut b.instance.parameters, None);
                }
                hidden(ui, m, &b.instance.parameters);
            }
        });
        if changed {
            if !self.review.pending() {
                self.edit_row(&name, None, Some(row));
                self.review.messages = false;
            }
            let d = self.review.drafts.get_mut(&name).unwrap();
            d.property = true;
            b.instance.link = None;
            d.excluded = b.instance.excluded;
            d.binding = Some(b);
        }
        if can_edit && self.review.pending() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Apply").clicked() {
                    self.apply_review();
                }
                if ui.button("Cancel").clicked()
                    || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                {
                    self.review = Default::default();
                    self.message = "Draft discarded".into();
                }
            });
        }
    }
}

#[test]
fn narrow_pin_cells_and_unplaced_property_actions() {
    let state = eda_engine::fixture::power_io();
    let (parts, mut targets) = sim::schematic_targets(&state);
    let pkg = targets.packages.get_mut("U1").unwrap();
    pkg.count = 3;
    let id = pkg.sections[&1].component;
    let mut d = Dashboard {
        parts,
        targets,
        initialized: true,
        property_part: Some((id, 2)),
        ..Default::default()
    };
    let placeholder = models::suggested("U1", &d.parts["U1"], &d.targets);
    let ctx = egui::Context::default();
    let mut frame = |events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 720.))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let c = state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.id == id)
                    .unwrap();
                d.component_models(ui, id, c, 0, |_| false);
                symbol_map(
                    ui,
                    &d.targets.packages["U1"].sections[&1],
                    &d.parts["U1"],
                    &placeholder,
                );
            },
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = s.shape {
                    if matches!(t.galley.text(), "Schematic Pin" | "Model Pin" | "Unused") {
                        assert_eq!(t.galley.rows.len(), 1);
                    }
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                } else {
                    None
                }
            })
            .collect::<BTreeMap<_, _>>()
    };
    frame(vec![]);
    let labels = frame(vec![]);
    assert!(labels.contains_key("Schematic Pin") && labels.contains_key("Unused"));
    assert!(labels.keys().any(|s| s.contains("Part 2 is unplaced")));
    for name in ["Add Model…", "Simulation model"] {
        let pos = labels[name];
        for pressed in [true, false, true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ]);
        }
    }
    assert!(!d.open && !d.review.pending() && d.focus_part.is_none());
    assert_eq!(d.property_part, Some((id, 2)));
}

#[test]
fn excluded_properties_explain_recovery_without_model_actions() {
    let mut state = eda_engine::fixture::power_io();
    let c = &mut state.schematic.components[0];
    c.part_options.exclude_from_sim = true;
    let ctx = egui::Context::default();
    let mut d = Dashboard {
        initialized: true,
        ..Default::default()
    };
    let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
        d.component_models(ui, c.id, c, 1, |_| false);
    });
    frame.textures_delta.clear();
    let text = frame
        .shapes
        .into_iter()
        .filter_map(|s| {
            if let egui::Shape::Text(t) = s.shape {
                Some(t.galley.text().to_owned())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Excluded from simulation") && text.contains("Clear Exclude"));
    assert!(!text.contains("Model…") && !text.contains("Missing or ambiguous"));
}
