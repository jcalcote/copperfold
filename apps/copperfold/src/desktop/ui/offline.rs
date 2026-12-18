mod physical;
use super::*;
use eda_engine::{
    generic::{self, Spec, Target},
    library::authoring,
};
pub(super) fn mode(ui: &mut egui::Ui, spec: &mut Spec, default_iec: bool) -> bool {
    use generic::SymbolMode::*;
    if !generic::family(&spec.family).is_some_and(generic::has_modes) {
        return false;
    }
    let before = spec.mode;
    let inherited = if default_iec {
        "Default (IEC)"
    } else {
        "Default (ANSI)"
    };
    ui.horizontal(|ui| {
        ui.label("Mode");
        egui::ComboBox::from_id_salt("generic mode")
            .selected_text(match spec.mode {
                Inherit => inherited,
                Ansi => "ANSI",
                Iec => "IEC",
            })
            .show_ui(ui, |ui| {
                for (mode, label) in [(Inherit, inherited), (Ansi, "ANSI"), (Iec, "IEC")] {
                    ui.selectable_value(&mut spec.mode, mode, label);
                }
            });
    });
    before != spec.mode
}
#[derive(Default)]
pub(super) struct Browser {
    pub(super) pending: Option<(Spec, eda_model::Symbol)>,
    pub(super) reselected_order: bool,
    draft: Option<Spec>,
    array_index: usize,
    show_ratings: bool,
    mil: bool,
    model: mechanical::PackagePreview,
    review: Option<generic::physical::Review>,
    editing: Option<Id>,
    pin: Option<String>,
    group: &'static str,
    error: String,
}
impl Browser {
    pub(super) fn edit(&mut self, spec: Spec, id: Option<Id>) {
        self.reselected_order = false;
        self.review = None;
        self.model = Default::default();
        self.draft = Some(spec);
        self.array_index = 0;
        self.show_ratings = false;
        self.editing = id;
        self.pin = None;
        self.error.clear();
    }
    pub(super) fn tiles(&mut self, ui: &mut egui::Ui, query: &str) {
        ui.strong("Generic Components");
        egui::ComboBox::from_id_salt("generic families")
            .selected_text(if self.group.is_empty() {
                "All families"
            } else {
                self.group
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.group, "", "All families");
                let mut last = "";
                for f in generic::ALL {
                    if last != f.group {
                        ui.selectable_value(&mut self.group, f.group, f.group);
                        last = f.group;
                    }
                }
            });
        let mut matches = generic::search(query);
        matches.retain(|s| {
            self.group.is_empty() || generic::family(&s.family).unwrap().group == self.group
        });
        if matches.is_empty() {
            ui.weak("No matching generic parts");
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("generic tiles")
            .max_height(178.)
            .show(ui, |ui| {
                let w = ((ui.available_width() - 10.) / 2.).max(70.);
                ui.horizontal_wrapped(|ui| {
                    for spec in matches {
                        let f = generic::family(&spec.family).unwrap();
                        let text = format!("{}\n{} · {}", f.name, spec.value, spec.package);
                        if ui
                            .add_sized([w, 44.], egui::Button::new(text).wrap())
                            .on_hover_text(format!("{}\n{}\n{}", f.group, f.pins, f.packages))
                            .clicked()
                        {
                            self.edit(spec, None);
                        }
                    }
                });
            });
    }
}
fn rating(ui: &mut egui::Ui, name: &str, n: &mut u32) {
    ui.label(name);
    ui.add(
        egui::DragValue::new(n)
            .range(0..=u32::MAX)
            .custom_formatter(|v, _| if v == 0. { "—".into() } else { v.to_string() }),
    )
    .on_hover_text("Zero leaves this requirement unspecified");
}
impl DesktopApp {
    pub(super) fn generic_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut spec) = self.offline.draft.take() else {
            return;
        };
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let family = generic::family(&spec.family).unwrap();
        let editing = self.offline.editing;
        let mut open = true;
        let (mut place, mut custom, mut resolve, mut cancel) = (false, false, false, false);
        egui::Window::new(format!("Generic Component · {}", family.name))
            .id(egui::Id::unique("configure generic"))
            .open(&mut open)
            .default_width(520.)
            .default_height(613.)
            .default_pos(egui::pos2(300., 80.))
            .vscroll(true)
            .show(ctx, |ui| {
                mode(ui, &mut spec, self.preferences.iec_symbols);
                let before = spec.clone();
                ui.horizontal(|ui| {
                    ui.label("Value");
                    ui.add(egui::TextEdit::singleline(&mut spec.value).desired_width(128.));
                    if spec.physical.is_some() {
                        if ui.button("Use standard package").clicked() {
                            spec.physical = None;
                        }
                    } else if spec.arrays.is_empty() {
                        ui.label("Package");
                        egui::ComboBox::from_id_salt("package")
                            .selected_text(&spec.package)
                            .show_ui(ui, |ui| {
                                for p in family.packages.split_whitespace() {
                                    ui.selectable_value(&mut spec.package, p.into(), p);
                                }
                            });
                        if ui.button("Footprint Wizard…").clicked() {
                            match generic::array_preset(&spec.package) {
                                Ok(arrays) => spec.arrays = arrays,
                                Err(e) => self.offline.error = e.to_string(),
                            }
                            self.offline.array_index = 0;
                        }
                    } else if ui.button("Use standard package").clicked() {
                        spec.arrays.clear();
                    }
                });
                if spec.arrays.is_empty() {
                    let presets = family.physical_presets();
                    if let Some(recipe) = spec.physical.as_mut() {
                        physical::editor(ui, recipe, &mut self.offline.mil, state, family, presets);
                    } else if !presets.is_empty()
                        && ui
                            .button(if family.key == "electro" {
                                "Radial package from dimensions…"
                            } else {
                                "Package from dimensions…"
                            })
                            .clicked()
                    {
                        let recipe = family.physical_example(&spec.package).unwrap();
                        spec.physical = Some(Box::new(recipe));
                    }
                }
                if !spec.arrays.is_empty() {
                    super::pad_arrays::editor(
                        ui,
                        &mut spec.arrays,
                        &mut self.offline.array_index,
                        family,
                        &spec.package,
                    );
                }
                if matches!(family.key, "r" | "c" | "l") {
                    ui.horizontal_wrapped(|ui| {
                        ui.weak("Common");
                        let values = match family.key {
                            "r" => [
                                "100", "220", "330", "1k", "4k7", "10k", "20k", "47k", "100k", "1M",
                            ],
                            "c" => [
                                "10pF", "22pF", "100pF", "1nF", "10nF", "100nF", "220nF", "1uF",
                                "10uF", "22uF",
                            ],
                            _ => [
                                "10nH", "47nH", "100nH", "1uH", "2u2", "4u7", "10uH", "22uH",
                                "47uH", "1mH",
                            ],
                        };
                        for v in values {
                            if ui.small_button(v).clicked() {
                                spec.value = v.into();
                            }
                        }
                    });
                }
                if spec.physical != before.physical
                    || spec.package != before.package
                    || spec.arrays != before.arrays
                    || spec.value != before.value
                {
                    self.offline.pin = None;
                    self.offline.reselected_order = false;
                    self.offline.error.clear();
                    spec.ratings.invalidate();
                }
                let part = match spec.part() {
                    Ok(part) => part,
                    Err(e) => {
                        ui.colored_label(Color32::LIGHT_RED, e.to_string());
                        cancel = ui.button("Cancel").clicked();
                        return;
                    }
                };
                let fp = spec.footprint().unwrap();
                if editing
                    .and_then(|id| state.schematic.components.iter().find(|c| c.id == id))
                    .is_some_and(|c| c.footprint_id != Some(fp.id))
                {
                    ui.colored_label(
                        Color32::YELLOW,
                        "Footprint will change. Verify pin order and review the PCB update in ECO.",
                    );
                }
                let topology_changed = editing
                    .and_then(|id| state.schematic.components.iter().find(|c| c.id == id))
                    .is_some_and(|c| c.symbol_id != part.symbol.id);
                if topology_changed {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        "Changing pin count or designators requires replacing the component.",
                    );
                }
                let display = generic::display_symbol(
                    &part.symbol,
                    spec.mode.iec(self.preferences.iec_symbols),
                );
                if spec.physical.is_some()
                    && let Some(m) = eda_engine::mechanical::linked(state, fp.id)
                {
                    ui.label(format!(
                        "Board uses attached STEP {}. This preview shows the generated variant.",
                        m.name
                    ));
                }
                if !self.offline.model.show(ui, &fp, true) {
                    super::super::library::preview_models(ui, &display, &fp, &mut self.offline.pin);
                }
                let pad = &fp.pads[0];
                let mm = authoring::length;
                ui.small(format!(
                    "{} pads · first pad {:.3} × {:.3} mm · {} · nominal geometry",
                    fp.pads.len(),
                    mm(pad.width),
                    mm(pad.height),
                    if pad.drill > 0 {
                        format!("Ø {:.2} mm", mm(pad.drill))
                    } else {
                        "SMD".into()
                    }
                ));
                if fp.pads.len() > 1 {
                    let span = |get: fn(&eda_model::FootprintPad) -> i64| {
                        let min = fp.pads.iter().map(get).min().unwrap();
                        let max = fp.pads.iter().map(get).max().unwrap();
                        mm(max - min)
                    };
                    ui.small(format!(
                        "Outer pad centers · {:.3} × {:.3} mm",
                        span(|p| p.position.x),
                        span(|p| p.position.y)
                    ));
                }
                if spec.arrays.is_empty() {
                    ui.small(
                        part.symbol
                            .pins
                            .iter()
                            .map(|p| format!("{} {}", p.number, p.name))
                            .collect::<Vec<_>>()
                            .join("    "),
                    );
                    ui.small(if !part.symbol.import.unwrap().spice_models.is_empty() {
                        "Illustrative SPICE model · review assumptions and mapping"
                    } else if matches!(family.glyph, "r" | "cap" | "polar" | "core" | "coil") {
                        "Simulation · passive value"
                    } else {
                        "No bundled simulation model"
                    });
                    ui.separator();
                } else {
                    ui.checkbox(
                        &mut self.offline.show_ratings,
                        "Show ratings and ordering details",
                    );
                }
                if spec.arrays.is_empty() || self.offline.show_ratings {
                    let r = &mut spec.ratings;
                    egui::Grid::new("requirements")
                        .min_col_width(101.)
                        .show(ui, |ui| {
                            ui.label("Tolerance ±%");
                            let mut tolerance = f64::from(r.tolerance_ppm) / 10000.;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut tolerance)
                                        .range(0.0..=100.0)
                                        .speed(0.1)
                                        .max_decimals(4),
                                )
                                .on_hover_text("0 leaves tolerance unspecified")
                                .changed()
                            {
                                r.tolerance_ppm = (tolerance * 10000.).round() as u32;
                            }
                            rating(ui, "Power mW", &mut r.power_mw);
                            ui.end_row();
                            rating(ui, "Voltage mV", &mut r.voltage_mv);
                            rating(ui, "Current mA", &mut r.current_ma);
                            ui.end_row();
                            rating(ui, "Tempco ppm/K", &mut r.tempco_ppm);
                            ui.label("Construction");
                            ui.add(
                                egui::TextEdit::singleline(&mut r.construction).desired_width(100.),
                            );
                            ui.end_row();
                        });
                }
                if before != spec
                    && (!before.ratings.mpn.is_empty() || !before.ratings.order_code.is_empty())
                {
                    self.status = "Requirements changed · choose an order code again".into();
                }
                if before != spec {
                    self.offline.reselected_order = false;
                    spec.ratings.invalidate();
                    self.offline.error.clear();
                }
                if spec.arrays.is_empty() || self.offline.show_ratings {
                    let r = &mut spec.ratings;
                    ui.horizontal(|ui| {
                        ui.strong("Ordering · optional");
                        if family.key == "r" && spec.arrays.is_empty() && spec.physical.is_none() {
                            resolve = ui.button("Match resistor…").clicked();
                        }
                    });
                    egui::Grid::new("order identity")
                        .min_col_width(81.)
                        .show(ui, |ui| {
                            for (i, (label, field)) in [
                                ("Manufacturer", &mut r.manufacturer),
                                ("MPN", &mut r.mpn),
                                ("Supplier", &mut r.supplier),
                                ("Order code", &mut r.order_code),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                ui.label(label);
                                if ui
                                    .add_sized([145., 20.], egui::TextEdit::singleline(field))
                                    .changed()
                                {
                                    self.offline.reselected_order = true;
                                    r.reviewed = false;
                                }
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                }
                if spec.physical.is_some() {
                    if before != spec {
                        self.offline.review = None;
                    }
                    if ui
                        .button("Compare electrical ratings and board fit")
                        .clicked()
                    {
                        match generic::physical::review(state, editing, &spec) {
                            Ok(result) => {
                                self.offline.review = Some(result);
                                self.offline.error.clear();
                            }
                            Err(e) => self.offline.error = e.to_string(),
                        }
                    }
                    if let Some(check) = &self.offline.review {
                        physical::review(ui, check);
                    }
                }
                let r = &mut spec.ratings;
                ui.separator();
                ui.checkbox(
                    &mut r.reviewed,
                    "I reviewed the value, ratings, dimensions and pin mapping",
                );
                if r.reviewed {
                    ui.weak("Reviewed · verify against the exact part before manufacture.");
                } else {
                    ui.weak("Red placeholder · validation will flag this component.");
                }
                let validation = spec.validate();
                if let Err(err) = &validation {
                    ui.colored_label(Color32::LIGHT_RED, err.to_string());
                }
                if !self.offline.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.offline.error);
                }
                ui.horizontal(|ui| {
                    place = ui
                        .add_enabled(
                            validation.is_ok() && !topology_changed,
                            egui::Button::new(if editing.is_some() { "Apply" } else { "Place" }),
                        )
                        .clicked();
                    custom = ui.button("Make custom copy…").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if !open || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if resolve {
            self.sourcing.resolve(spec, editing);
            return;
        }
        if custom {
            match spec.custom_copy(spec.mode.iec(self.preferences.iec_symbols)) {
                Ok(part) => {
                    self.component_editor = Some(component_editor::Editor::from_part(part, None))
                }
                Err(err) => {
                    self.offline.error = err.to_string();
                    self.offline.draft = Some(spec);
                }
            }
            return;
        }
        if place {
            if let Some(component_id) = editing {
                if self.execute_result(Command::PutGeneric {
                    spec: Box::new(spec.clone()),
                    target: Target::Edit {
                        component_id,
                        reselected_order: self.offline.reselected_order,
                    },
                }) {
                    return;
                }
                self.offline.error = self.status.clone();
            } else {
                let symbol = spec.part().unwrap().symbol;
                let mut temp = state.clone();
                temp.symbols.symbols.push(symbol.clone());
                self.designator = next_designator(
                    &temp,
                    self.documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&temp.schematic),
                    symbol.id,
                );
                self.value = spec.value.clone();
                self.placement_catalog = None;
                self.placement_package = None;
                self.placement_footprint = Some(spec.footprint().unwrap().id);
                self.preview_rotation = 0;
                self.preview_mirrored = false;
                self.symbol = Some(symbol.id);
                self.offline.pending = Some((spec, symbol));
                self.selection.replace(None);
                self.placement_paused = false;
                self.tool = Tool::Component;
                self.status = "Click to place · Space rotates · Tab edits · Esc cancels".into();
                return;
            }
        }
        self.offline.draft = Some(spec);
    }
}
