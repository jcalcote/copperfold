use super::*;
use eda_engine::annotation::Review;
use eda_model::Component;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    Ignore,
    Only,
}
impl Scope {
    fn name(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Ignore => "Ignore Selected Parts",
            Self::Only => "Only Selected Parts",
        }
    }
}
#[derive(Clone, PartialEq)]
struct Sheet {
    enabled: bool,
    scope: Scope,
    order: u32,
    start: String,
}
#[derive(Clone, PartialEq)]
pub(super) struct Settings {
    session: Id,
    sheets: BTreeMap<Id, Sheet>,
    direction: (bool, bool),
    designator: bool,
}
impl Settings {
    fn open(s: &ProjectState, session: Id, last: Option<&Self>) -> Self {
        let last = last.filter(|v| v.session == session);
        let sheets = s
            .schematic
            .sheets
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let sheet = last
                    .and_then(|v| v.sheets.get(&p.id))
                    .cloned()
                    .unwrap_or(Sheet {
                        enabled: last.is_none(),
                        scope: Scope::All,
                        order: i as u32,
                        start: "1".into(),
                    });
                (p.id, sheet)
            })
            .collect();
        Self {
            session,
            sheets,
            direction: last.map(|v| v.direction).unwrap_or_default(),
            designator: last.is_some_and(|v| v.designator),
        }
    }
    fn configure(&self, s: &ProjectState, selection: &[Id], r: &mut Review) {
        r.designator = self.designator;
        (r.numbering.columns_first, r.upward) = self.direction;
        r.order = self.sheets.iter().map(|(&id, p)| (id, p.order)).collect();
        r.starts = self
            .sheets
            .iter()
            .filter(|(_, p)| p.enabled)
            .map(|(&id, p)| (id, p.start.parse().unwrap_or_default()))
            .collect();
        r.selected = Some(
            s.schematic
                .components
                .iter()
                .filter(|c| {
                    self.sheets.get(&c.sheet_id).is_some_and(|p| match p.scope {
                        Scope::All => true,
                        Scope::Ignore => !selection.contains(&c.id),
                        Scope::Only => selection.contains(&c.id),
                    })
                })
                .map(|c| c.id)
                .collect(),
        );
    }
}

fn plural_suffix(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

pub(super) struct Draft {
    settings: Settings,
    opening: Vec<Id>,
    request: Review,
    revision: ProjectRevision,
    direct: Option<&'static str>,
    rows: BTreeSet<Id>,
    proposed: Option<Vec<Component>>,
    prior: Vec<Component>,
    changes: usize,
    eco: bool,
    valid: bool,
    message: String,
}
impl Draft {
    fn calculate(&mut self, s: &ProjectState) {
        self.valid = false;
        self.proposed = None;
        self.changes = 0;
        if self.request.starts.values().any(|&i| i == 0) {
            self.message = "Enter a positive Start Index from 1 to 4294967295.".into();
            return;
        }
        match self.request.preview(s) {
            Err(e) => self.message = e.to_string(),
            Ok(next) => {
                let rows = next.schematic.components;
                let diff =
                    |base: &[Component]| rows.iter().zip(base).filter(|(a, b)| a != b).count();
                self.changes = diff(&s.schematic.components);
                let delta = diff(&self.prior);
                self.message = format!(
                    "{} changed from original · {delta} changed from previous list",
                    self.changes
                );
                if self.changes == 0 {
                    // An empty list cannot enter the ECO for validation. Still report
                    // protected duplicates, even if there are no unset parts to fill.
                    match self.request.validate(s) {
                        Ok(()) => self.message.push_str(" · No changes"),
                        Err(error) => self.message.push_str(&format!(" · {error}")),
                    }
                }
                self.prior.clone_from(&rows);
                self.proposed = Some(rows);
            }
        }
    }
    fn command(&self) -> Command {
        Command::ReviewAnnotation {
            review: Box::new(self.request.clone()),
        }
    }
}
impl DesktopApp {
    pub(super) fn annotation_menu(&mut self, ui: &mut egui::Ui) {
        for (title, reset_only, all, duplicates, quiet) in [
            ("Annotate Schematics…", false, false, false, false),
            ("Annotate Schematics Quietly", false, false, false, true),
            ("Reset Schematic Designators", true, true, false, false),
            (
                "Reset Duplicate Schematic Designators",
                true,
                false,
                true,
                false,
            ),
            ("Force Annotate All Schematics", false, true, false, false),
        ] {
            if !ui.button(title).clicked() {
                continue;
            }
            ui.close();
            let (Some(mut s), Some(revision)) = (self.state.clone(), self.revision) else {
                return;
            };
            if let Some(sch) = &self.documents.full_schematic {
                s.schematic.clone_from(sch);
            }
            let settings =
                Settings::open(&s, revision.session_id, self.annotation_settings.as_ref());
            let mut request = Review {
                reset_only,
                duplicates,
                numeric_suffix: self.preferences.numeric_unit_suffix,
                ..Default::default()
            };
            request.numbering.renumber = all;
            settings.configure(&s, &self.selection.ids, &mut request);
            let mut d = Draft {
                settings,
                opening: self.selection.ids.clone(),
                request,
                revision,
                direct: (all || duplicates).then_some(title),
                rows: BTreeSet::new(),
                proposed: None,
                prior: s.schematic.components.clone(),
                changes: 0,
                eco: false,
                valid: false,
                message: String::new(),
            };
            if quiet || d.direct.is_some() {
                d.calculate(&s);
                if let Err(e) = d.request.validate(&s) {
                    d.message = e.to_string();
                } else {
                    d.valid = d.changes > 0;
                }
                if quiet {
                    if d.valid {
                        self.run_annotation(&d);
                    } else {
                        self.status = d.message;
                    }
                    return;
                }
            }
            self.annotate = Some(d);
        }
    }
    fn run_annotation(&mut self, d: &Draft) -> bool {
        if self.execute_result(d.command()) {
            self.status = format!(
                "Annotation executed · {} changed occurrence{}",
                d.changes,
                plural_suffix(d.changes)
            );
            return true;
        }
        false
    }
    pub(super) fn annotation_dialog(&mut self, ctx: &egui::Context) {
        let (Some(mut d), Some(mut s)) = (self.annotate.take(), self.state.clone()) else {
            return;
        };
        if let Some(sch) = &self.documents.full_schematic {
            s.schematic.clone_from(sch);
        }
        let mut execute = false;
        let dialog = surface::dialog(ctx, "annotate_schematic").show(ctx, |ui| {
            let size = surface::title(
                ui,
                d.direct.unwrap_or(if d.eco {
                    "Engineering Change Order"
                } else {
                    "Annotate Schematics"
                }),
                if d.direct.is_some() {
                    surface::Size::Review
                } else {
                    surface::Size::Annotation
                },
            );
            if Some(d.revision) != self.revision {
                ui.label("Project changed. Close and regenerate the changes list.");
                if ui.button("Close").clicked() {
                    ui.close();
                }
                return;
            }
            if d.direct.is_some() {
                ui.label(&d.message);
                if d.valid {
                    ui.label(format!(
                        "Apply {} change{} to the enabled sheets?",
                        d.changes,
                        plural_suffix(d.changes)
                    ));
                }
                ui.horizontal(|ui| {
                    execute = ui.add_enabled(d.valid, egui::Button::new("Yes")).clicked();
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                });
                return;
            }
            let old = d.request.clone();
            let settings = d.settings.clone();
            let height = (size.y - 105.).clamp(75., 460.);
            let wide = size.x >= 930.;
            if d.eco {
                d.list(ui, &s, height);
            } else if wide {
                ui.horizontal_top(|ui| {
                    ui.set_height(height);
                    ui.allocate_ui(Vec2::new(443., height), |ui| {
                        ui.vertical(|ui| d.config(ui, &s, height))
                    });
                    ui.add_space(6.);
                    ui.vertical(|ui| d.list(ui, &s, height));
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("annotation panes")
                    .max_height(height)
                    .show(ui, |ui| {
                        d.config(ui, &s, 318.);
                        ui.separator();
                        d.list(ui, &s, 280.);
                    });
            }
            if old != d.request || settings != d.settings {
                d.valid = false;
                d.proposed = None;
                d.changes = 0;
                d.message = "Settings changed · Update Changes List".into();
                if d.request.reset_only {
                    d.calculate(&s);
                }
            }
            ui.separator();
            ui.strong("Annotation Summary");
            if d.valid {
                validated(ui, &d.message);
            } else {
                ui.label(&d.message);
            }
            ui.horizontal_wrapped(|ui| {
                if d.eco {
                    if ui.button("Validate Changes").clicked() {
                        match d.request.validate(&s) {
                            Ok(()) => {
                                d.valid = true;
                                d.message = format!(
                                    "Validated {} change{} · ready to execute",
                                    d.changes,
                                    plural_suffix(d.changes)
                                );
                            }
                            Err(e) => {
                                d.valid = false;
                                d.message = e.to_string();
                            }
                        }
                    }
                    execute = ui
                        .add_enabled(d.valid, egui::Button::new("Execute Changes"))
                        .clicked();
                    if ui.button("Back").clicked() {
                        d.eco = false;
                        d.valid = false;
                        d.message = "Review and validate before execution.".into();
                    }
                } else {
                    if ui.button("Update Changes List").clicked() {
                        d.request.reset_only = false;
                        d.calculate(&s);
                        if d.proposed.is_some() {
                            self.annotation_settings = Some(d.settings.clone());
                        }
                    }
                    for (title, all) in [("Reset All", true), ("Reset Duplicates", false)] {
                        if ui
                            .add_enabled(!d.request.pack, egui::Button::new(title))
                            .clicked()
                        {
                            d.request.numbering.renumber = all;
                            d.request.duplicates = !all;
                            d.request.reset_only = true;
                            d.calculate(&s);
                        }
                    }
                    if ui
                        .add_enabled(
                            d.proposed.is_some() && d.changes > 0 && !d.request.reset_only,
                            egui::Button::new("Accept Changes (Create ECO)"),
                        )
                        .clicked()
                    {
                        d.eco = true;
                    }
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if execute {
            if !self.run_annotation(&d) {
                d.message.clone_from(&self.status);
                d.valid = false;
                self.annotate = Some(d);
            }
        } else if !dialog.should_close() {
            self.annotate = Some(d);
        }
    }
}

impl Draft {
    fn config(&mut self, ui: &mut egui::Ui, s: &ProjectState, height: f32) {
        ui.strong("Schematic Annotation Configuration");
        egui::ScrollArea::both()
            .id_salt("config")
            .max_height(height - 24.)
            .auto_shrink([false, false])
            .show(ui, |ui| self.configuration_controls(ui, s));
    }
    fn configuration_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        ui.set_width(420.);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong("Order of Processing");
                let order = &mut self.settings.direction;
                egui::ComboBox::from_id_salt("direction")
                    .width(152.)
                    .selected_text(order_name(*order))
                    .show_ui(ui, |ui| {
                        for key in [(true, true), (true, false), (false, true), (false, false)] {
                            ui.selectable_value(order, key, order_name(key));
                        }
                    });
                diagram(ui, *order);
                ui.strong("Process Location of");
                ui.radio_value(&mut self.settings.designator, true, "Designator");
                ui.radio_value(&mut self.settings.designator, false, "Part center");
            });
            ui.add_space(6.);
            ui.vertical(|ui| {
                ui.set_width(246.);
                let r = &mut self.request;
                ui.strong("Matching Options");
                ui.label("Complete Existing Packages");
                let mut mode = if !r.pack {
                    0
                } else if r.per_sheet {
                    1
                } else {
                    2
                };
                ui.horizontal(|ui| {
                    for (i, name) in ["None", "Per Sheet", "Whole Project"]
                        .into_iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut mode, i, name);
                    }
                });
                r.pack = mode != 0;
                r.per_sheet = mode == 1;
                if r.pack {
                    r.reset_only = false;
                    r.numbering.renumber = false;
                    r.duplicates = false;
                }
                ui.add_enabled_ui(r.pack, |ui| {
                    ui.checkbox(&mut r.replace, "Replace Sub-Parts");
                    ui.checkbox(&mut r.strict, "Require matching PartId");
                });
                ui.label(concat!(
                    "Package completion replaces numbering. ",
                    "A locked or excluded sibling protects the whole reference. ",
                    "Sub locks protect unit assignment."
                ));
            });
        });
        ui.separator();
        ui.strong("Sheets To Annotate");
        egui::Grid::new("sheets").striped(true).show(ui, |ui| {
            for name in ["Sheet", "Annotation Scope", "Order", "Start Index"] {
                ui.strong(name);
            }
            ui.end_row();
            for sheet in &s.schematic.sheets {
                let p = self.settings.sheets.get_mut(&sheet.id).unwrap();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut p.enabled, "");
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(15.), Sense::hover());
                    surface::document_icon(
                        ui.painter(),
                        rect.center(),
                        "Schematic",
                        ui.visuals().text_color(),
                    );
                    ui.label(&sheet.name);
                });
                egui::ComboBox::from_id_salt(sheet.id)
                    .width(155.)
                    .selected_text(p.scope.name())
                    .show_ui(ui, |ui| {
                        for key in [Scope::All, Scope::Ignore, Scope::Only] {
                            ui.selectable_value(&mut p.scope, key, key.name());
                        }
                    });
                ui.add(egui::DragValue::new(&mut p.order));
                ui.add(egui::TextEdit::singleline(&mut p.start).desired_width(80.));
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            for (enabled, name) in [(true, "All On"), (false, "All Off")] {
                if ui.button(name).clicked() {
                    for p in self.settings.sheets.values_mut() {
                        p.enabled = enabled;
                    }
                }
            }
        });
        self.settings.configure(s, &self.opening, &mut self.request);
        let eligible = self.request.eligible(s);
        self.request.locks.retain(|id, _| {
            s.schematic
                .components
                .iter()
                .any(|c| c.id == *id && eligible.contains(&c.physical_id()))
        });
        let n = s
            .schematic
            .components
            .iter()
            .filter(|c| self.request.includes(c))
            .count();
        ui.label(format!(
            "{n} of {} in scope · {} eligible package{}",
            s.schematic.components.len(),
            eligible.len(),
            plural_suffix(eligible.len())
        ));
        ui.label(if self.request.pack {
            "Complete packages only"
        } else if self.request.numbering.renumber {
            "Reset all unlocked · update to renumber"
        } else if self.request.duplicates {
            "Reset duplicates · update to renumber"
        } else {
            "Update fills unassigned designators only"
        });
    }
    fn select(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        for label in ["All", "None", "Unset", "Invert"] {
            if ui.button(label).clicked() {
                self.rows = s
                    .schematic
                    .components
                    .iter()
                    .filter(|c| match label {
                        "All" => true,
                        "Unset" => c.designator.trim().is_empty() || c.designator.contains('?'),
                        "Invert" => !self.rows.contains(&c.id),
                        _ => false,
                    })
                    .map(|c| c.id)
                    .collect();
            }
        }
    }
    fn lock(&mut self, s: &ProjectState, selected: bool, part: bool, value: bool) {
        let eligible = self.request.eligible(s);
        let packages: BTreeSet<_> = s
            .schematic
            .components
            .iter()
            .filter(|c| !selected || self.rows.contains(&c.id))
            .map(Component::physical_id)
            .collect();
        for c in &s.schematic.components {
            if !eligible.contains(&c.physical_id()) || !packages.contains(&c.physical_id()) {
                continue;
            }
            if part && (c.package_id.is_none() || selected && !self.rows.contains(&c.id)) {
                continue;
            }
            let entry = self
                .request
                .locks
                .entry(c.id)
                .or_insert((c.part_options.lock_designator, c.part_options.lock_part));
            if part {
                entry.1 = value;
            } else {
                entry.0 = value;
            }
        }
    }
    fn lock_menu(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        for (part, name) in [(false, "Designator"), (true, "Sub-Part")] {
            ui.strong(name);
            for (selected, lock, title) in [
                (true, true, "Lock Selected"),
                (true, false, "Unlock Selected"),
                (false, true, "Lock All"),
                (false, false, "Unlock All"),
            ] {
                if ui
                    .add_enabled(!selected || !self.rows.is_empty(), egui::Button::new(title))
                    .clicked()
                {
                    self.lock(s, selected, part, lock);
                    ui.close();
                }
            }
            ui.separator();
        }
        ui.menu_button("Selection", |ui| self.select(ui, s));
    }
    fn list(&mut self, ui: &mut egui::Ui, s: &ProjectState, height: f32) {
        ui.strong(if self.eco {
            "Annotate Component"
        } else {
            "Proposed Change List"
        });
        if !self.eco {
            ui.horizontal_wrapped(|ui| {
                ui.label("Select");
                self.select(ui, s);
                ui.menu_button("Locks", |ui| self.lock_menu(ui, s));
                ui.label(format!("{} selected", self.rows.len()));
            });
        }
        let nets = if self.request.pack && self.proposed.is_some() {
            eda_engine::connectivity::compile(s)
        } else {
            vec![]
        };
        let eligible = self.request.eligible(s);
        let locked: BTreeSet<_> = s
            .schematic
            .components
            .iter()
            .filter(|c| {
                self.request
                    .locks
                    .get(&c.id)
                    .map_or(c.part_options.lock_designator, |t| t.0)
            })
            .map(Component::physical_id)
            .collect();
        let numeric_suffix = self.request.numeric_suffix;
        let proposals = self.proposed.take();
        let by_id: BTreeMap<_, _> = proposals.iter().flatten().map(|c| (c.id, c)).collect();
        let rows = self.request.ordered(s);
        egui::ScrollArea::both()
            .id_salt("rows")
            .max_height(height - 50.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("changes").striped(true).show(ui, |ui| {
                    for name in [
                        "Current", "Sub", "Ref lock", "Sub lock", "Proposed", "Sub", "Sheet",
                        "XY mm", "Effects",
                    ] {
                        ui.strong(name);
                    }
                    ui.end_row();
                    for c in rows {
                        let editable = eligible.contains(&c.physical_id());
                        let proposed = by_id.get(&c.id).copied();
                        let symbol =
                            |p: &Component| s.symbols.symbols.iter().find(|v| v.id == p.symbol_id);
                        let name = |p: &Component| {
                            symbol(p).map_or_else(
                                || p.designator.clone(),
                                |v| v.shown_designator(&p.designator, numeric_suffix),
                            )
                        };
                        let sub = |p: &Component| {
                            symbol(p)
                                .and_then(|v| v.unit)
                                .map_or(1, |u| u.number)
                                .to_string()
                        };
                        let response = ui.selectable_label(self.rows.contains(&c.id), name(c));
                        if response.clicked() && !self.rows.remove(&c.id) {
                            self.rows.insert(c.id);
                        }
                        let unit = ui.selectable_label(self.rows.contains(&c.id), sub(c));
                        if unit.clicked() && !self.rows.remove(&c.id) {
                            self.rows.insert(c.id);
                        }
                        let mut reference = locked.contains(&c.physical_id());
                        let mut part = self
                            .request
                            .locks
                            .get(&c.id)
                            .map_or(c.part_options.lock_part, |p| p.1);
                        for (is_part, value) in [(false, &mut reference), (true, &mut part)] {
                            if ui
                                .add_enabled(
                                    editable && !self.eco && (!is_part || c.package_id.is_some()),
                                    egui::Checkbox::without_text(value),
                                )
                                .changed()
                            {
                                let previous = std::mem::replace(&mut self.rows, [c.id].into());
                                self.lock(s, true, is_part, *value);
                                self.rows = previous;
                            }
                        }
                        let changed = proposed.is_some_and(|p| p != c);
                        let label = proposed.map_or_else(|| "—".into(), name);
                        if changed {
                            ui.strong(label);
                        } else {
                            ui.label(label);
                        }
                        ui.label(proposed.map_or_else(|| "—".into(), sub));
                        if !self.eco {
                            response.context_menu(|ui| self.lock_menu(ui, s));
                            unit.context_menu(|ui| self.lock_menu(ui, s));
                        }
                        ui.label(
                            s.schematic
                                .sheets
                                .iter()
                                .find(|v| v.id == c.sheet_id)
                                .map_or("?", |v| &v.name),
                        );
                        let (x, y) = self.request.reference(s, c);
                        ui.label(format!(
                            "{:.2}, {:.2}",
                            x as f32 / NATIVE_PER_MM,
                            y as f32 / NATIVE_PER_MM
                        ));
                        if !editable {
                            ui.label("Excluded or locked sibling");
                        } else if let Some(p) = proposed.filter(|p| p.package_id != c.package_id) {
                            ui.vertical(|ui| {
                                if self.valid {
                                    validated(ui, "Validated");
                                }
                                ui.label(format!(
                                    "Package {} → {}",
                                    c.physical_id(),
                                    p.physical_id()
                                ));
                                if let Some(sym) =
                                    s.symbols.symbols.iter().find(|v| v.id == c.symbol_id)
                                    && let Some(dest) =
                                        s.symbols.symbols.iter().find(|v| v.id == p.symbol_id)
                                {
                                    for pin in &sym.pins {
                                        let net = nets
                                            .iter()
                                            .find(|n| {
                                                n.pins.iter().any(|v| {
                                                    v.component_id == c.id
                                                        && v.symbol_pin_id == pin.id
                                                })
                                            })
                                            .and_then(|n| n.names.first())
                                            .map_or("unnamed", String::as_str);
                                        let to = dest
                                            .pins
                                            .iter()
                                            .find(|q| q.position == pin.position)
                                            .map_or("disconnect", |q| &q.number);
                                        ui.label(format!("{net} · {} → {to}", pin.number));
                                    }
                                }
                            });
                        } else if changed && self.valid {
                            validated(ui, "Validated");
                        } else if changed {
                            ui.label(if proposed.is_some_and(|p| p.designator == c.designator) {
                                "Lock change"
                            } else {
                                "Change"
                            });
                        } else {
                            ui.label(if reference { "Protected" } else { "" });
                        }
                        ui.end_row();
                    }
                });
            });
        self.proposed = proposals;
    }
}
fn validated(ui: &mut egui::Ui, text: &str) {
    let color = if ui.visuals().dark_mode {
        Color32::LIGHT_GREEN
    } else {
        Color32::DARK_GREEN
    };
    ui.colored_label(color, text);
}
fn diagram(ui: &mut egui::Ui, order: (bool, bool)) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(148., 80.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 2., ui.visuals().extreme_bg_color);
    let points = match order {
        (true, false) => [0, 2, 1, 3],
        (true, true) => [2, 0, 3, 1],
        (false, false) => [0, 1, 2, 3],
        (false, true) => [2, 3, 0, 1],
    }
    .map(|i| r.min + Vec2::new(28. + (i % 2) as f32 * 92., 18. + (i / 2) as f32 * 44.));
    for pair in points.windows(2) {
        let delta = pair[1] - pair[0];
        let step = delta.normalized() * 14.;
        p.arrow(
            pair[0] + step,
            delta - 2. * step,
            Stroke::new(1.5, Color32::from_rgb(35, 165, 98)),
        );
    }
    for (i, at) in points.into_iter().enumerate() {
        p.text(
            at,
            egui::Align2::CENTER_CENTER,
            format!("R{}", i + 1),
            egui::FontId::proportional(13.),
            ui.visuals().text_color(),
        );
    }
}
fn order_name(order: (bool, bool)) -> &'static str {
    match order {
        (true, false) => "Down Then Across",
        (true, true) => "Up Then Across",
        (false, false) => "Across Then Down",
        (false, true) => "Across Then Up",
    }
}

#[test]
fn reviewed_settings_follow_session_and_recheck_selection_and_sheet_identity() {
    let mut s = eda_engine::fixture::power_io();
    let [a, b] = [s.schematic.components[0].id, s.schematic.components[1].id];
    let session = Id::new_v4();
    let sheet = s.schematic.sheets[0].id;
    let mut settings = Settings::open(&s, session, None);
    settings.direction = (true, true);
    settings.designator = true;
    let row = settings.sheets.get_mut(&sheet).unwrap();
    row.scope = Scope::Only;
    row.order = 7;
    row.start = "50".into();
    let mut reviewed = Review::default();
    settings.configure(&s, &[a], &mut reviewed);
    reviewed.locks.insert(a, (true, true));
    reviewed.pack = true;
    assert_eq!(reviewed.selected, Some([a].into()));
    let mut next = Review::default();
    let mut fresh = Settings::open(&s, session, Some(&settings));
    fresh.configure(&s, &[b], &mut next);
    assert_eq!(next.selected, Some([b].into()));
    assert!(next.locks.is_empty() && !next.pack);
    assert!(next.designator && next.upward && next.numbering.columns_first);
    assert_eq!(next.starts[&sheet], 50);
    assert_eq!(next.order[&sheet], 7);
    fresh.sheets.get_mut(&sheet).unwrap().scope = Scope::Ignore;
    fresh.configure(&s, &[a], &mut next);
    assert!(!next.includes(&s.schematic.components[0]));
    assert!(next.includes(&s.schematic.components[1]));
    s.schematic.sheets[0].id = Id::new_v4();
    let stale = Settings::open(&s, session, Some(&settings));
    stale.configure(&s, &[], &mut next);
    assert!(next.starts.is_empty());
    let restarted = Settings::open(&s, Id::new_v4(), Some(&settings));
    restarted.configure(&s, &[], &mut next);
    assert_eq!(next.starts[&s.schematic.sheets[0].id], 1);
}

#[test]
fn annotation_dialog_stays_inside_window_across_frames_and_resize() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let s = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let revision = app.revision.unwrap();
    app.annotate = Some(test_draft(&s, revision));
    let ctx = egui::Context::default();
    surface::install(&ctx);
    for (w, h) in [(1280., 800.), (900., 620.), (525., 425.), (1280., 800.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
        for _ in 0..8 {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| app.annotation_dialog(ui.ctx()),
            )
            .textures_delta
            .clear();
        }
        let rect = ctx
            .memory(|m| m.area_rect(egui::Id::unique("annotate_schematic")))
            .unwrap();
        assert!(screen.contains_rect(rect), "{rect:?} outside {screen:?}");
    }
}

#[cfg(test)]
fn test_draft(s: &ProjectState, revision: ProjectRevision) -> Draft {
    let settings = Settings::open(s, revision.session_id, None);
    let mut request = Review::default();
    settings.configure(s, &[], &mut request);
    Draft {
        settings,
        opening: vec![],
        request,
        revision,
        direct: None,
        rows: BTreeSet::new(),
        proposed: None,
        prior: s.schematic.components.clone(),
        changes: 0,
        eco: false,
        valid: false,
        message: String::new(),
    }
}

#[test]
fn protected_duplicates_surface_even_when_the_list_is_empty() {
    let mut s = eda_engine::fixture::power_io();
    let mut d = test_draft(&s, ProjectRevision::new_session());
    d.calculate(&s);
    assert!(d.message.contains("No changes"));
    for c in &mut s.schematic.components {
        if c.designator == "C2" {
            c.designator = "c1".into();
        }
        if c.designator.eq_ignore_ascii_case("C1") {
            c.part_options.lock_designator = true;
        }
    }
    let mut d = test_draft(&s, ProjectRevision::new_session());
    d.request.duplicates = true;
    for reset_only in [true, false] {
        d.request.reset_only = reset_only;
        d.calculate(&s);
        assert_eq!(d.changes, 0);
        assert!(!d.valid);
        assert!(d.message.contains("Duplicate"), "{}", d.message);
        assert!(!d.message.contains("No changes"));
    }
}
