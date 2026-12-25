use super::*;
use eda_model::{
    Component, Pin, Symbol,
    schematic::{PartOptions, PinAssignment, PinDisplay, PinFunction, PinGraphic},
};

#[derive(Default)]
pub(super) struct Panel {
    owner: Vec<Id>,
    pins: bool,
    unlocked: bool,
    reveal: bool,
    full: bool,
    query: String,
    draft: Option<(Id, String, Option<ProjectRevision>)>,
    pending: Option<(Id, Option<String>, Option<ProjectRevision>)>,
}
impl Panel {
    fn header(&mut self, ui: &mut egui::Ui, owner: Vec<Id>) {
        if self.owner != owner {
            *self = Self {
                owner,
                ..Default::default()
            };
        }
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id_salt(("property-search", &self.owner))
                    .desired_width((ui.available_width() - 26.).max(30.))
                    .hint_text("Search"),
            );
            if ui.small_button("×").on_hover_text("Clear search").clicked()
                || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.query.clear();
                r.surrender_focus();
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.pins, false, "General");
            ui.selectable_value(&mut self.pins, true, "Pins");
        });
    }

    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        s: &Symbol,
        o: &mut PartOptions,
        editable: bool,
        rev: Option<ProjectRevision>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Pins");
            ui.add_enabled_ui(editable && !o.locked, |ui| {
                let mut locked = !self.unlocked;
                component_lock(ui, &mut locked, "pin editing");
                self.unlocked = !locked;
            });
            ui.checkbox(&mut self.reveal, "Show hidden")
                .on_hover_text("Inspect hidden pins without exposing them on the sheet");
            if ui
                .small_button(if self.full { "Show Short" } else { "Show Full" })
                .clicked()
            {
                self.full = !self.full;
            }
        });
        if o.locked {
            ui.weak("Unlock component in General first.");
        } else if editable {
            ui.weak(if self.unlocked {
                "Enter applies a display name."
            } else {
                "Unlock pins to edit."
            });
        }
        let query = self.query.to_lowercase();
        let mut count = 0;
        ui.separator();
        ui.strong("  Pin                 Name");
        let enabled = editable && !o.locked && self.unlocked;
        egui::ScrollArea::vertical()
            .id_salt(("pin-grid", s.id))
            .max_height((ui.available_height() - 36.).clamp(145., 530.))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3., 2.);
                for pin in &s.pins {
                    if pin.hidden && !self.reveal {
                        continue;
                    }
                    let mut a = o
                        .pin_assignments
                        .get(&pin.number)
                        .cloned()
                        .unwrap_or_default();
                    let fs = s.functions(pin);
                    let shown = a.shown(pin, fs);
                    let all = std::iter::once(pin.name.as_str())
                        .chain(fs.iter().map(|f| f.name.as_str()))
                        .collect::<Vec<_>>()
                        .join("/");
                    if !format!("pin {} {shown} {all}", pin.number)
                        .to_lowercase()
                        .contains(&query)
                    {
                        continue;
                    }
                    count += 1;
                    ui.push_id(pin.id, |ui| {
                        ui.add_enabled_ui(enabled && !pin.hidden, |ui| {
                            ui.horizontal(|ui| {
                                let style = s.display.pin_text.get(&pin.id);
                                let mut number = a
                                    .show_number
                                    .unwrap_or_else(|| style.is_none_or(|t| !t.number.hidden));
                                let mut name = a.show_name.unwrap_or_else(|| {
                                    style.map_or(
                                        a.display.is_some()
                                            || !fs.is_empty()
                                            || s.pin_name_offset.is_some()
                                            || pin.lead.is_some(),
                                        |t| !t.name.hidden,
                                    )
                                });
                                let old = (number, name);
                                footprint_layers::visibility_eye(ui, &mut number, "pin number");
                                ui.add_sized(
                                    [42., 20.],
                                    egui::Label::new(format!("Pin {}", pin.number)).truncate(),
                                )
                                .on_hover_text(&pin.number);
                                footprint_layers::visibility_eye(ui, &mut name, "pin name");
                                if old.0 != number {
                                    a.show_number = Some(number);
                                }
                                if old.1 != name {
                                    a.show_name = Some(name);
                                }
                                self.name_cell(ui, pin, &mut a, &shown, fs.is_empty(), rev);
                                if !fs.is_empty() {
                                    self.selector(ui, s, pin, &a, rev);
                                }
                            });
                        });
                        if self.full {
                            ui.label(all);
                        }
                        if !fs.is_empty() || a.display.is_some() {
                            let ty = s
                                .active_function(pin, o)
                                .map_or(pin.electrical_type, |f| f.electrical_type);
                            let suffix = if a.display.is_some() {
                                " · Display override"
                            } else {
                                ""
                            };
                            ui.small(format!(
                                "Active · {} · {ty:?}{suffix}",
                                a.active.as_deref().unwrap_or("Default")
                            ));
                        }
                        if let Some(name) = &a.unresolved {
                            ui.colored_label(
                                Color32::ORANGE,
                                format!("Unknown {name} · using default"),
                            );
                        }
                        if self
                            .draft
                            .as_ref()
                            .is_some_and(|d| d.0 == pin.id && d.2 != rev)
                        {
                            ui.label("Project changed. Re-enter the name.");
                            if ui.small_button("Reload").clicked() {
                                self.draft = None;
                            }
                        }
                        self.confirm_assignment(ui, s, pin, &mut a, enabled && !pin.hidden, rev);
                        put(o, pin, a);
                    });
                }
            });
        if count == 0 {
            ui.weak("No matching pins");
        }
    }

    fn name_cell(
        &mut self,
        ui: &mut egui::Ui,
        pin: &Pin,
        a: &mut PinAssignment,
        shown: &str,
        simple: bool,
        rev: Option<ProjectRevision>,
    ) {
        let width = (ui.available_width() - if simple { 0. } else { 30. }).max(24.);
        let editing = self.draft.as_mut().filter(|d| d.0 == pin.id);
        let mut text = shown.to_owned();
        let field = if let Some(d) = editing {
            &mut d.1
        } else {
            &mut text
        };
        let mut edit = egui::TextEdit::singleline(field)
            .desired_width(width)
            .id_salt("name");
        if matches!(&a.display, Some(PinDisplay::Literal(_))) {
            edit = edit.text_color(Color32::YELLOW);
        }
        let r=ui.add(edit).on_hover_text(format!("{shown}\nType a display name and press Enter. Use the arrow to change the electrical assignment."));
        if (r.gained_focus() || r.changed()) && self.draft.as_ref().is_none_or(|d| d.0 != pin.id) {
            self.draft = Some((pin.id, text, rev));
            self.pending = None;
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.draft = None;
        }
        if r.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some((_, name, source)) = self.draft.take()
        {
            if source == rev {
                a.display = (!name.trim().is_empty()).then_some(PinDisplay::Literal(name));
            } else {
                self.draft = Some((pin.id, name, source));
            }
        }
    }

    fn selector(
        &mut self,
        ui: &mut egui::Ui,
        s: &Symbol,
        pin: &Pin,
        a: &PinAssignment,
        rev: Option<ProjectRevision>,
    ) {
        let button = ui
            .menu_button("   ", |ui| {
                ui.strong("Assign function");
                let defs = &s.display.pin_functions[&pin.id];
                let default = (None, pin.electrical_type, defs.graphic);
                let choices = defs
                    .alternatives
                    .iter()
                    .map(|f| (Some(f.name.clone()), f.electrical_type, f.graphic));
                for (name, ty, graphic) in std::iter::once(default).chain(choices) {
                    let label = name
                        .clone()
                        .unwrap_or_else(|| format!("Default · {}", pin.name));
                    if ui
                        .selectable_label(
                            a.active == name,
                            format!("{label} · {ty:?} · {graphic:?}"),
                        )
                        .clicked()
                    {
                        self.pending = Some((pin.id, name, rev));
                        self.draft = None;
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Assign pin function");
        let center = button.rect.center();
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                center + Vec2::new(-4., -2.),
                center + Vec2::new(4., -2.),
                center + Vec2::new(0., 3.),
            ],
            ui.style().interact(&button).fg_stroke.color,
            Stroke::NONE,
        ));
    }

    fn confirm_assignment(
        &mut self,
        ui: &mut egui::Ui,
        s: &Symbol,
        pin: &Pin,
        a: &mut PinAssignment,
        enabled: bool,
        rev: Option<ProjectRevision>,
    ) {
        let Some((_, name, source)) = self.pending.clone().filter(|d| d.0 == pin.id) else {
            return;
        };
        let f = s
            .functions(pin)
            .iter()
            .find(|f| Some(&f.name) == name.as_ref());
        let ty = f.map_or(pin.electrical_type, |f| f.electrical_type);
        let graphic = f.map_or_else(
            || {
                s.display
                    .pin_functions
                    .get(&pin.id)
                    .map_or(PinGraphic::Line, |d| d.graphic)
            },
            |f| f.graphic,
        );
        let label = name.as_deref().unwrap_or("Default");
        ui.colored_label(
            Color32::ORANGE,
            format!("Assign {label} · {ty:?} · {graphic:?} and clear display override?"),
        );
        if pin.shared {
            ui.label("Common pin · applies to all units of this package.");
        }
        if source != rev {
            ui.label("Project changed. Cancel and select again.");
        }
        ui.horizontal_wrapped(|ui| {
            let enter = !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui
                .add_enabled(enabled && source == rev, egui::Button::new("Apply"))
                .clicked()
                || enabled && source == rev && enter
            {
                a.active = name;
                a.display = None;
                a.unresolved = None;
                self.pending = None;
            }
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pending = None;
            }
        });
    }
}

fn put(o: &mut PartOptions, p: &Pin, a: PinAssignment) {
    if a == PinAssignment::default() {
        o.pin_assignments.remove(&p.number);
    } else {
        o.pin_assignments.insert(p.number.clone(), a);
    }
}

impl DesktopApp {
    pub(super) fn pin_properties(&mut self, ui: &mut egui::Ui, state: &ProjectState) -> bool {
        if !self.tab.is_schematic() {
            return false;
        }
        if self.tool == Tool::Component
            && self.placement_paused
            && let Some(s) = state
                .symbols
                .symbols
                .iter()
                .find(|s| Some(s.id) == self.symbol)
        {
            self.pin_panel.header(ui, vec![s.id]);
            if self.pin_panel.pins {
                if ui.button("Resume").clicked() {
                    self.resume_interaction();
                }
                self.pin_panel
                    .grid(ui, s, &mut self.placement_options, true, self.revision);
                return true;
            }
        }
        if self.tool != Tool::Select {
            return false;
        }
        let parts: Vec<_> = state
            .schematic
            .components
            .iter()
            .filter(|c| self.selection.ids.contains(&c.id))
            .collect();
        if parts.is_empty() {
            self.pin_panel = Default::default();
            return false;
        }
        let single = self.selection.ids.len() == 1;
        if single {
            ui.strong(format!("Component · {}", parts[0].designator));
        } else {
            ui.strong(self.selection.selected_count());
        }
        self.pin_panel.header(ui, self.selection.ids.clone());
        let query = self.pin_panel.query.to_lowercase();
        if !self.pin_panel.pins && query.is_empty() {
            return false;
        }
        if !single {
            ui.weak("Select one component to edit.");
        }
        let mut found = false;
        for c in parts {
            let Some(s) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) else {
                continue;
            };
            if !single {
                ui.strong(&c.designator);
            }
            let enabled = single
                && self.sch_filter.components
                && self.allows(c.id)
                && self.documents.hierarchy.compiled.is_none();
            let mut options = eda_engine::parameters::options(state, c);
            let before = options.clone();
            ui.push_id(c.id, |ui| {
                if self.pin_panel.pins {
                    self.pin_panel
                        .grid(ui, s, &mut options, enabled, self.revision);
                } else {
                    found |= self.filtered_general(ui, s, c, &query, enabled, &mut options);
                }
            });
            if enabled && options != before {
                self.execute(Command::SetPartOptions {
                    component_id: c.id,
                    options,
                });
                return true;
            }
        }
        if !self.pin_panel.pins && !found {
            ui.weak("No matching properties");
        }
        true
    }

    fn filtered_general(
        &mut self,
        ui: &mut egui::Ui,
        s: &Symbol,
        c: &Component,
        query: &str,
        enabled: bool,
        o: &mut PartOptions,
    ) -> bool {
        let mut found = false;
        let mut matches = |key: &str| {
            let hit = key.to_lowercase().contains(query);
            found |= hit;
            hit
        };
        ui.add_enabled_ui(enabled, |ui| {
            if matches("Locked") {
                ui.checkbox(&mut o.locked, "Locked");
            }
            ui.add_enabled_ui(!o.locked, |ui| {
                if matches("Type Standard Schematic Only Exclude BOM Simulation Fitted DNP") {
                    multipart::participation(ui, o, true, c.package_id.is_some());
                }
                if matches("Location X Y Rotation") {
                    self.position_editor(ui, c.id, c.position, c.rotation, false);
                }
                if matches("Part Mode")
                    && let Some(state) = self.state.clone()
                {
                    self.placed_modes(ui, &state, &[c]);
                }
                if matches("Color") {
                    self.component_colors(ui, c);
                }
                if matches("Design Item ID Description") {
                    ui.label(format!("Design Item ID · {}", s.name));
                }
                for f in eda_engine::parameters::fields(s, &c.part_options) {
                    if matches(&format!(
                        "Parameters {} {} {}",
                        f.name,
                        f.key,
                        match f.key.as_str() {
                            "Reference" => "Designator",
                            "Value" => "Comment",
                            _ => "",
                        }
                    )) {
                        ui.push_id(f.id, |ui| {
                            ui.strong(&f.name);
                            self.field_panel(ui, c, s, f);
                        });
                    }
                }
                if matches("Designator") {
                    ui.label(format!("Designator · {}", c.designator));
                }
                if matches("Comment Value") {
                    ui.label(format!("Comment · {}", c.value));
                }
                if matches("Footprint") {
                    ui.label(format!(
                        "Footprint · {}",
                        o.source_footprint.as_deref().unwrap_or("None")
                    ));
                }
            });
        });
        found
    }
}

impl DesktopApp {
    pub(super) fn pin_popup(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        state: &ProjectState,
        hits: &[(Id, Id, Rect)],
        view: &View,
    ) -> bool {
        if self.tool != Tool::Select
            || self.dragging
            || !self.sch_filter.components
            || self.selection.ids.len() > 1
        {
            return false;
        }
        let id = ui.make_persistent_id("pin-name-popup");
        let mut opened = false;
        if response.clicked()
            && let Some(at) = response.interact_pointer_pos()
            && ui.input(|i| i.modifiers.is_none())
        {
            let mut candidates = hits
                .iter()
                .filter(|(owner, _, rect)| rect.contains(at) && self.allows(*owner));
            if let Some(&(owner, pin, _)) = candidates.next()
                && candidates.next().is_none()
                && !state.schematic.components.iter().any(|c| {
                    state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == c.symbol_id)
                        .is_some_and(|s| {
                            s.pins.iter().any(|p| {
                                !p.hidden
                                    && view
                                        .screen(eda_engine::connectivity::pin_position(
                                            c, p.position,
                                        ))
                                        .distance(at)
                                        < 5.
                            })
                        })
                })
            {
                self.pin_panel.draft = None;
                self.pin_panel.pending = None;
                self.selection.replace(Some(owner));
                self.refresh_selection();
                ui.data_mut(|d| d.insert_temp(id, (owner, pin, at)));
                egui::Popup::open_id(ui.ctx(), id);
                opened = true;
            }
        }
        if !egui::Popup::is_id_open(ui.ctx(), id) {
            return false;
        }
        let Some((owner, pin, pos)) = ui.data(|d| d.get_temp::<(Id, Id, Pos2)>(id)) else {
            return false;
        };
        let Some(c) = state
            .schematic
            .components
            .iter()
            .find(|c| c.id == owner && self.selection.single() == Some(owner))
        else {
            return false;
        };
        let Some(s) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) else {
            return false;
        };
        let Some(p) = s.pins.iter().find(|p| p.id == pin) else {
            return false;
        };
        let mut o = c.part_options.clone();
        let mut a = o
            .pin_assignments
            .get(&p.number)
            .cloned()
            .unwrap_or_default();
        let (mut base, mut checked) = match &a.display {
            Some(PinDisplay::Checked { base, functions }) => (*base, functions.clone()),
            _ => (a.active.is_none(), a.active.iter().cloned().collect()),
        };
        let mut changed = false;
        egui::Popup::new(id, ui.ctx().clone(), pos, ui.layer_id())
            .open_memory(None)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(145.);
                ui.set_max_width(320.);
                if o.locked {
                    ui.label("Unlock component first.");
                }
                ui.add_enabled_ui(!o.locked && self.allows(owner), |ui| {
                    ui.small("NAME");
                    changed |= ui.checkbox(&mut base, &p.name).changed();
                    ui.separator();
                    ui.small("FUNCTIONS");
                    egui::ScrollArea::vertical()
                        .max_height(280.)
                        .show(ui, |ui| {
                            for f in s.functions(p) {
                                let mut selected = checked.contains(&f.name);
                                if ui.checkbox(&mut selected, &f.name).changed() {
                                    if selected {
                                        checked.push(f.name.clone());
                                    } else {
                                        checked.retain(|n| n != &f.name);
                                    }
                                    changed = true;
                                }
                            }
                        });
                    if ui.small_button("Reset display").clicked() {
                        base = false;
                        checked.clear();
                        changed = true;
                    }
                });
            });
        if changed {
            a.display = (base || !checked.is_empty()).then_some(PinDisplay::Checked {
                base,
                functions: checked,
            });
            put(&mut o, p, a);
            self.execute(Command::SetPartOptions {
                component_id: owner,
                options: o,
            });
        }
        opened || changed
    }
}

pub(super) fn library(ui: &mut egui::Ui, s: &mut Symbol, selected: Option<usize>) {
    ui.collapsing("Pin Functions", |ui| {
        for (i, p) in s.pins.iter().enumerate() {
            if selected.is_some_and(|n| n != i) {
                continue;
            }
            ui.push_id(p.id, |ui| {
                ui.strong(format!("Pin {} · {}", p.number, p.name));
                let mut defs = s
                    .display
                    .pin_functions
                    .get(&p.id)
                    .cloned()
                    .unwrap_or_default();
                let mut remove = None;
                for (index, f) in defs.alternatives.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(115.));
                            if ui
                                .small_button("×")
                                .on_hover_text("Remove function")
                                .clicked()
                            {
                                remove = Some(index);
                            }
                            use eda_model::ElectricalType::*;
                            egui::ComboBox::from_id_salt("type")
                                .selected_text(format!("{:?}", f.electrical_type))
                                .show_ui(ui, |ui| {
                                    for ty in [
                                        Input,
                                        Output,
                                        Bidirectional,
                                        Passive,
                                        PowerInput,
                                        PowerOutput,
                                        NoConnect,
                                        OpenCollector,
                                        OpenEmitter,
                                        TriState,
                                        Free,
                                        Unspecified,
                                    ] {
                                        ui.selectable_value(
                                            &mut f.electrical_type,
                                            ty,
                                            format!("{ty:?}"),
                                        );
                                    }
                                });
                            egui::ComboBox::from_id_salt("graphic")
                                .selected_text(format!("{:?}", f.graphic))
                                .show_ui(ui, |ui| {
                                    for g in PinGraphic::ALL {
                                        ui.selectable_value(&mut f.graphic, g, format!("{g:?}"));
                                    }
                                });
                        });
                    });
                }
                if let Some(i) = remove {
                    defs.alternatives.remove(i);
                }
                let key = ui.make_persistent_id("function");
                let mut name = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
                let valid = |n: &str| {
                    !n.trim().is_empty()
                        && n != p.name
                        && !defs.alternatives.iter().any(|f| f.name == n)
                };
                let add = ui
                    .horizontal(|ui| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut name)
                                .hint_text("Function")
                                .desired_width(140.),
                        );
                        ui.add_enabled(valid(&name), egui::Button::new("Add"))
                            .clicked()
                            || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    })
                    .inner;
                if valid(&name) && add {
                    defs.alternatives.push(PinFunction {
                        name: std::mem::take(&mut name),
                        electrical_type: p.electrical_type,
                        graphic: defs.graphic,
                    });
                } else if !name.is_empty() && !valid(&name) {
                    ui.colored_label(Color32::ORANGE, "Enter a unique nonempty name.");
                }
                ui.data_mut(|d| d.insert_temp(key, name));
                if defs == Default::default() {
                    s.display.pin_functions.remove(&p.id);
                } else {
                    s.display.pin_functions.insert(p.id, defs);
                }
            });
        }
        if let Err(e) = s.validate_functions() {
            ui.colored_label(Color32::ORANGE, e);
        }
    });
}

pub(super) fn preview(ui: &mut egui::Ui, state: &ProjectState, s: &Symbol) {
    if !state
        .symbols
        .symbols
        .iter()
        .any(|old| old.id == s.id && old.display.pin_functions != s.display.pin_functions)
    {
        return;
    }
    let uses = state
        .schematic
        .components
        .iter()
        .filter(|c| c.symbol_id == s.id)
        .map(|c| c.designator.as_str())
        .collect::<Vec<_>>();
    if !uses.is_empty() {
        ui.colored_label(
            Color32::ORANGE,
            format!(
                "Updates pin functions on {}. Review ERC after saving.",
                uses.join(", ")
            ),
        );
    }
    if let Err(e) = eda_engine::pin_functions::check_update(state, s) {
        ui.colored_label(Color32::ORANGE, e);
    }
}
