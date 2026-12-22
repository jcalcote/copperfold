//! Interactive routing size choices. A via choice belongs to the next transition.
use super::*;
use crate::desktop::surface;
use eda_engine::checks::via;
use eda_model::units::parse_length;
use route_pick::WidthMode;

#[derive(Clone)]
pub(super) enum Picker {
    Width(String),
    Via(String, String),
}

fn mm(v: &str) -> Result<i64, String> {
    parse_length(v, Unit::Millimeter)
        .ok()
        .filter(|&v| v > 0)
        .ok_or_else(|| "Enter a positive size in mm".into())
}

// Sizes derived from twice a quantized track width can be a native tick
// off the nominal metric value. Keep commands and editable fields exact.
fn display_mm(value: i64) -> String {
    let nearest = (value as f64 * 0.00254).round() as u32;
    if nearest > 0 && value.abs_diff(eda_model::stack::native_um(nearest)) <= 1 {
        return (f64::from(nearest) / 1000.).to_string();
    }
    selection::width_mm(value)
}

fn dimensions(
    state: &ProjectState,
    mask: u64,
    diameter: &str,
    drill: &str,
    rules: &eda_model::RuleSettings,
) -> Result<(i64, i64), String> {
    let (d, h) = (mm(diameter)?, mm(drill)?);
    via::validate_span(state, mask, rules, d, h).map_err(|e| e.to_string())?;
    Ok((d, h))
}

// Keep incomplete numeric edits out of the route command and saved choices.
fn size_field(
    ui: &mut egui::Ui,
    name: &str,
    current: &str,
    valid: impl Fn(&str) -> bool,
) -> Option<String> {
    let id = ui.make_persistent_id(name);
    let mut text = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());
    let response = ui.add(
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(90.),
    );
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    if !valid(&text) {
        ui.colored_label(Color32::LIGHT_RED, "Outside routing limits");
        return None;
    }
    (response.lost_focus() && text != current && !ui.input(|i| i.key_pressed(egui::Key::Escape)))
        .then_some(text)
}

impl DesktopApp {
    pub(super) fn width_field(&mut self, ui: &mut egui::Ui, state: &ProjectState) {
        let rules = eda_engine::checks::physical::settings(
            state,
            self.net.unwrap_or_default(),
            self.layer.bit(),
        );
        if let Some(width) = size_field(ui, "routing width", &self.width, |text| {
            mm(text).is_ok_and(|w| {
                w >= rules.default_track_width
                    && rules.maximum_track_width.is_none_or(|max| w <= max)
            })
        }) {
            self.user_width = width;
            self.set_width_mode(WidthMode::User);
        }
    }

    pub(super) fn routing_via(&self, state: &ProjectState) -> Result<(i64, i64), String> {
        self.via_on(
            state,
            if self.gesture.transition.is_some() {
                state.pcb.board.expand(self.gesture.mask)
            } else {
                self.layer.bit()
            },
        )
    }
    pub(super) fn via_on(&self, state: &ProjectState, mask: u64) -> Result<(i64, i64), String> {
        let rules =
            eda_engine::checks::physical::via_settings(state, self.net.unwrap_or_default(), mask);
        let source = match self.via_mode {
            WidthMode::Minimum => via::SizeMode::Minimum,
            WidthMode::Preferred => via::SizeMode::Preferred,
            WidthMode::Maximum => via::SizeMode::Maximum,
            WidthMode::User => {
                return dimensions(state, mask, &self.via_diameter, &self.via_drill, &rules);
            }
        };
        let (d, h) = via::size(&rules, mm(&self.width)?, source).map_err(|e| e.to_string())?;
        via::validate_span(state, mask, &rules, d, h).map_err(|e| e.to_string())?;
        Ok((d, h))
    }

    pub(super) fn via_summary(&self, state: &ProjectState) -> String {
        match self.routing_via(state) {
            Ok((d, h)) => format!(
                "Via {} / {} mm · {}",
                display_mm(d),
                display_mm(h),
                self.via_mode.label()
            ),
            Err(reason) => reason,
        }
    }

    pub(super) fn cycle_via_mode(&mut self) {
        self.via_mode = self.via_mode.next();
        if let Some(s) = &self.state {
            self.status = self.via_summary(s);
        }
    }

    pub(super) fn choose_width(&mut self) {
        self.size_picker = Some(Picker::Width(self.width.clone()));
    }
    pub(super) fn choose_via(&mut self) {
        let (d, h) = self
            .state
            .as_ref()
            .and_then(|s| self.routing_via(s).ok())
            .map(|(d, h)| (selection::width_mm(d), selection::width_mm(h)))
            .unwrap_or_else(|| (self.via_diameter.clone(), self.via_drill.clone()));
        self.size_picker = Some(Picker::Via(d, h));
    }

    pub(super) fn routing_properties(&mut self, ui: &mut egui::Ui, state: &ProjectState) {
        ui.checkbox(&mut self.auto_neck, "Auto Shrinking")
            .on_hover_text(
                "Use the widest legal narrower width where the selected width cannot clear nearby copper.",
            );
        ui.collapsing("Routing favorites", |ui| {
            let mut favorites = self.preferences.route_favorites.clone();
            if let (Ok(w), Ok((d, h))) = (mm(&self.width), self.routing_via(state)) {
                let fav = [w, d, h].map(selection::width_mm);
                if ui
                    .add_enabled(
                        !self.preferences.route_favorites.contains(&fav),
                        egui::Button::new("Save current width and via"),
                    )
                    .clicked()
                {
                    favorites.push(fav);
                }
            }
            let rules = eda_engine::checks::physical::settings(
                state,
                self.net.unwrap_or_default(),
                self.layer.bit(),
            );
            let via_rules = eda_engine::checks::physical::via_settings(
                state,
                self.net.unwrap_or_default(),
                if self.gesture.transition.is_some() {
                    state.pcb.board.expand(self.gesture.mask)
                } else {
                    self.layer.bit()
                },
            );
            for [w, d, h] in favorites.clone() {
                ui.horizontal(|ui| {
                    let valid = mm(&w).is_ok_and(|v| {
                        v >= rules.default_track_width
                            && rules.maximum_track_width.is_none_or(|max| v <= max)
                    }) && dimensions(
                        state,
                        self.gesture
                            .transition
                            .map_or(self.layer.bit(), |_| self.gesture.mask),
                        &d,
                        &h,
                        &via_rules,
                    )
                    .is_ok();
                    if ui
                        .add_enabled(valid, egui::Button::new(format!("{w} · Ø{d} / {h} mm")))
                        .on_disabled_hover_text("Outside the applicable routing limits")
                        .clicked()
                    {
                        self.user_width = w.clone();
                        self.set_width_mode(WidthMode::User);
                        self.via_diameter = d.clone();
                        self.via_drill = h.clone();
                        self.via_mode = WidthMode::User;
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text("Remove favorite")
                        .clicked()
                    {
                        favorites.retain(|f| f != &[w.clone(), d.clone(), h.clone()]);
                    }
                });
            }
            if favorites != self.preferences.route_favorites {
                let mut draft = self.preferences.clone();
                draft.route_favorites = favorites;
                match draft.save_checked(&self.preferences) {
                    Ok(()) => self.preferences = draft,
                    Err(e) => self.status = format!("Could not save routing favorites · {e}"),
                }
            }
        });
        if ui.button("Choose Width…  Shift+W").clicked() {
            self.choose_width();
        }
        if self.gesture.transition.is_some() {
            ui.label(state.pcb.board.via_name(self.gesture.mask));
            ui.label(self.via_summary(state));
        }
        egui::ComboBox::from_label("Via size (4)")
            .selected_text(self.via_mode.label())
            .show_ui(ui, |ui| {
                for mode in WidthMode::ALL {
                    ui.selectable_value(&mut self.via_mode, mode, mode.label());
                }
            });
        if self.via_mode == WidthMode::User {
            let mask = if self.gesture.transition.is_some() {
                state.pcb.board.expand(self.gesture.mask)
            } else {
                self.layer.bit()
            };
            let rules = eda_engine::checks::physical::via_settings(
                state,
                self.net.unwrap_or_default(),
                mask,
            );
            ui.horizontal(|ui| {
                ui.label("Diameter mm");
                if let Some(d) = size_field(ui, "routing diameter", &self.via_diameter, |d| {
                    dimensions(state, mask, d, &self.via_drill, &rules).is_ok()
                }) {
                    self.via_diameter = d;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Drill mm");
                if let Some(h) = size_field(ui, "routing drill", &self.via_drill, |h| {
                    dimensions(state, mask, &self.via_diameter, h, &rules).is_ok()
                }) {
                    self.via_drill = h;
                }
            });
        }
        match self.routing_via(state) {
            Ok((d, h)) => {
                ui.label(format!(
                    "Next via Ø {} · drill {} mm",
                    display_mm(d),
                    display_mm(h)
                ));
            }
            Err(reason) => {
                ui.colored_label(Color32::LIGHT_RED, reason);
            }
        }
        if ui.button("Choose Via Size…  Shift+V").clicked() {
            self.choose_via();
        }
        egui::ComboBox::from_label("Corner style")
            .selected_text(self.corner_style.label())
            .show_ui(ui, |ui| {
                for mode in CornerStyle::ROUTING {
                    ui.selectable_value(&mut self.corner_style, mode, mode.label());
                }
            });
        if self.corner_style.curved() {
            ui.horizontal(|ui| {
                ui.label("Bend radius");
                ui.add(
                    egui::DragValue::new(&mut self.radius_mm)
                        .fixed_decimals(4)
                        .range(0.001..=1000.)
                        .speed(0.01)
                        .suffix(" mm"),
                );
            });
        }
        ui.weak("Shift+Space changes style");
        if self.corner_style != CornerStyle::AnyAngle {
            ui.weak("Space reverses the bend");
        }
    }

    pub(super) fn size_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.size_picker.take() else {
            return;
        };
        let Some(s) = &self.state else { return };
        if self.tab != Tab::Pcb || self.tool != Tool::Route {
            return;
        }
        let mask = if matches!(picker, Picker::Via(..)) && self.gesture.transition.is_some() {
            self.gesture.mask
        } else {
            self.layer.bit()
        };
        let rules =
            eda_engine::checks::physical::via_settings(s, self.net.unwrap_or_default(), mask);
        let mut apply = false;
        let mut cancel = false;
        let dialog = surface::dialog(ctx, "routing size").show(ctx, |ui| {
            ui.set_width(320.);
            let result = match &mut picker {
                Picker::Width(value) => {
                    ui.heading("Choose Width");
                    let min = rules.default_track_width;
                    let max = rules.maximum_track_width;
                    ui.label(format!(
                        "Minimum {} mm{}",
                        selection::width_mm(min),
                        max.map(|x| format!(" · maximum {} mm", selection::width_mm(x)))
                            .unwrap_or_default()
                    ));
                    ui.label(format!(
                        "Source · {}",
                        if self.picked_width {
                            "Picked up"
                        } else {
                            self.width_mode.label()
                        }
                    ));
                    let mut widths = vec![min];
                    widths.extend(
                        self.preferences
                            .route_favorites
                            .iter()
                            .filter_map(|[w, _, _]| mm(w).ok()),
                    );
                    widths.extend(rules.preferred_track_width);
                    widths.extend(max);
                    widths.extend(
                        [
                            "0.1", "0.15", "0.2", "0.25", "0.3", "0.5", "0.75", "1", "1.5", "2",
                        ]
                        .map(|w| mm(w).unwrap()),
                    );
                    widths.extend(s.pcb.tracks.iter().map(|t| t.width));
                    widths.sort();
                    widths.dedup();
                    egui::ScrollArea::vertical()
                        .max_height(135.)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for w in widths {
                                    let text = selection::width_mm(w);
                                    if ui
                                        .add_enabled(
                                            w >= min && max.is_none_or(|m| w <= m),
                                            egui::Button::new(&text).selected(*value == text),
                                        )
                                        .clicked()
                                    {
                                        *value = text;
                                    }
                                }
                            });
                        });
                    ui.horizontal(|ui| {
                        ui.label("Width (mm)");
                        ui.text_edit_singleline(value);
                    });
                    mm(value).and_then(|w| {
                        if w < min || max.is_some_and(|m| w > m) {
                            Err("Outside the routing width limits".to_string())
                        } else {
                            Ok(())
                        }
                    })
                }
                Picker::Via(d, h) => {
                    ui.heading("Choose Via Size");
                    if self.gesture.transition.is_some() {
                        ui.label(s.pcb.board.via_name(mask));
                    }
                    ui.label("Via diameter / drill (mm)");
                    ui.label(format!("Source · {}", self.via_mode.label()));
                    let mut sizes = vec![];
                    sizes.extend(
                        self.preferences
                            .route_favorites
                            .iter()
                            .filter_map(|[_, d, h]| Some((mm(d).ok()?, mm(h).ok()?))),
                    );
                    for (a, b) in [
                        ("0.45", "0.2"),
                        ("0.6", "0.3"),
                        ("0.7", "0.3"),
                        ("0.8", "0.4"),
                        ("1", "0.5"),
                    ] {
                        sizes.push((mm(a).unwrap(), mm(b).unwrap()));
                    }
                    sizes.extend(s.pcb.vias.iter().map(|v| (v.diameter, v.drill)));
                    if let Ok(width) = mm(&self.width) {
                        sizes.extend(
                            [
                                via::SizeMode::Minimum,
                                via::SizeMode::Preferred,
                                via::SizeMode::Maximum,
                            ]
                            .into_iter()
                            .filter_map(|mode| via::size(&rules, width, mode).ok()),
                        );
                    }
                    sizes.sort();
                    sizes.dedup();
                    egui::ScrollArea::vertical()
                        .max_height(135.)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (outer, inner) in sizes {
                                    let (a, b) =
                                        (selection::width_mm(outer), selection::width_mm(inner));
                                    let valid = via::validate_span(s, mask, &rules, outer, inner);
                                    let button = egui::Button::new(format!(
                                        "{} / {}",
                                        display_mm(outer),
                                        display_mm(inner)
                                    ))
                                    .selected(*d == a && *h == b);
                                    let response = ui.add_enabled(valid.is_ok(), button);
                                    if let Err(reason) = valid {
                                        response.on_disabled_hover_text(reason.to_string());
                                    } else if response.clicked() {
                                        *d = a;
                                        *h = b;
                                    }
                                }
                            });
                        });
                    egui::Grid::new("via choice").show(ui, |ui| {
                        ui.label("Diameter");
                        ui.text_edit_singleline(d);
                        ui.end_row();
                        ui.label("Drill");
                        ui.text_edit_singleline(h);
                        ui.end_row();
                    });
                    dimensions(s, mask, d, h, &rules).map(|_| ())
                }
            };
            if let Err(err) = &result {
                ui.colored_label(Color32::LIGHT_RED, err);
            }
            ui.separator();
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(result.is_ok(), egui::Button::new("OK"))
                    .clicked()
                    || (result.is_ok() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || dialog.should_close() {
            return;
        }
        if !apply {
            self.size_picker = Some(picker);
            return;
        }
        match picker {
            Picker::Width(w) => {
                self.user_width = w;
                self.set_width_mode(WidthMode::User);
            }
            Picker::Via(d, h) => {
                self.via_diameter = d;
                self.via_drill = h;
                self.via_mode = WidthMode::User;
                self.status = self.via_summary(s);
            }
        }
        self.save_sources();
    }
}

#[test]
fn via_preset_shows_nominal_metric_size_without_requantizing_commands() {
    let diameter = 2 * mm("0.5").unwrap();
    assert_eq!(display_mm(diameter), "1");
    assert_eq!(mm(&selection::width_mm(diameter)).unwrap(), diameter);
    assert_ne!(diameter, mm("1").unwrap());
}
