use crate::desktop::surface;
mod batch;
mod evidence;
mod physical;
use super::*;
use eda_engine::component_library::Entry;
use eda_engine::{
    generic::{self, Spec, Target},
    library::authoring,
};
pub(super) fn mode(ui: &mut egui::Ui, spec: &mut Spec, default_iec: bool) -> bool {
    if !generic::family(&spec.family).is_some_and(generic::has_modes) {
        return false;
    }
    mode_choice(ui, &mut spec.mode, default_iec)
}
pub(super) fn mode_choice(
    ui: &mut egui::Ui,
    choice: &mut generic::SymbolMode,
    default_iec: bool,
) -> bool {
    use generic::SymbolMode::*;
    let before = *choice;
    let inherited = if default_iec {
        "Default (IEC)"
    } else {
        "Default (ANSI)"
    };
    ui.horizontal(|ui| {
        ui.label("Mode");
        egui::ComboBox::from_id_salt("generic mode")
            .selected_text(match *choice {
                Inherit => inherited,
                Ansi => "ANSI",
                Iec => "IEC",
            })
            .show_ui(ui, |ui| {
                for (mode, label) in [(Inherit, inherited), (Ansi, "ANSI"), (Iec, "IEC")] {
                    ui.selectable_value(choice, mode, label);
                }
            });
    });
    before != *choice
}
fn placement_title(spec: &Spec, footprint: eda_model::Footprint) -> String {
    if spec.physical.is_some() || !spec.arrays.is_empty() {
        footprint.name
    } else {
        spec.package.clone()
    }
}

pub(super) fn placement_value(spec: &mut Spec, value: &str) {
    if spec.value != value {
        spec.ratings.invalidate();
        value.clone_into(&mut spec.value);
    }
}

#[test]
fn physical_placement_keeps_title_and_rechecks_changed_value() {
    let mut s = generic::family("electro").unwrap().draft();
    s.ratings.reviewed = true;
    s.value = "470uF".into();
    assert_eq!(placement_title(&s, s.footprint().unwrap()), s.package);
    s.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 12500)));
    let title = placement_title(&s, s.footprint().unwrap());
    assert!(title.contains("D10.000 H12.500 P5.000"), "{title}");
    placement_value(&mut s, "470uF");
    assert!(s.ratings.reviewed);
    placement_value(&mut s, "220uF");
    assert!(!s.ratings.reviewed);
    assert_eq!(s.value, "220uF");
    assert_eq!(placement_title(&s, s.footprint().unwrap()), title);
}

pub(super) type Owner = (Option<ProjectRevision>, Tab);

pub(super) fn basis(ui: &mut egui::Ui, link: &eda_model::sourcing::RevisionRef) {
    ui.strong(format!(
        "Based on revision {} · local snapshot",
        link.number
    ));
    ui.small(format!("{} · {}", link.family_id, link.digest));
}

pub(super) struct RevisionDrop(Owner, std::path::PathBuf, String);

struct Selected {
    owner: Owner,
    path: std::path::PathBuf,
    entry: Entry,
    summary: Vec<String>,
}

#[derive(Default)]
pub(super) struct Browser {
    draft_owner: Option<Owner>,
    raise_draft: bool,
    pub(super) pending_owner: Option<Owner>,
    pub(super) pending: Option<(Spec, eda_model::Symbol)>,
    pub(super) reselected_order: bool,
    pub(super) directory: String,
    selected: Option<Selected>,
    selection: std::collections::BTreeMap<std::path::PathBuf, Entry>,
    anchor: Option<std::path::PathBuf>,
    pub(super) batch: Option<batch::Editor>,
    source: String,
    saved: String,
    failed_load: bool,
    files: Vec<std::path::PathBuf>,
    library_status: String,
    filter: String,
    entry: Option<Entry>,
    evidence: evidence::Import,
    pending_entry: Option<Entry>,
    pub(super) pending_title: String,
    summary: Vec<String>,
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
    pub(super) fn clear_draft(&mut self) {
        self.draft = None;
        self.entry = None;
    }
    pub(super) fn edit(&mut self, spec: Spec, id: Option<Id>, owner: Owner) {
        self.draft_owner = Some(owner);
        self.raise_draft = true;
        self.entry = None;
        self.evidence = Default::default();
        self.source.clear();
        self.saved.clear();
        self.failed_load = false;
        self.summary.clear();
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
    pub(super) fn tiles(&mut self, ui: &mut egui::Ui, query: &str, owner: Owner) -> Option<Spec> {
        let mut direct = None;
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
            return None;
        }
        egui::ScrollArea::vertical()
            .id_salt("generic tiles")
            .max_height(178.)
            .show(ui, |ui| {
                let columns = if ui.available_width() >= 320. { 2 } else { 1 };
                let gap = ui.spacing().item_spacing.x;
                let w = (ui.available_width() + gap) / columns as f32 - gap;
                for row in matches.chunks(columns) {
                    ui.horizontal(|ui| {
                        for spec in row {
                            let f = generic::family(&spec.family).unwrap();
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                let text = format!("{}\n{} · {}", f.name, spec.value, spec.package);
                                if ui
                                    .add_sized([w, 40.], egui::Button::new(text).wrap())
                                    .on_hover_text(format!(
                                        "Configure {}\n{}\n{}",
                                        f.name, f.pins, f.packages
                                    ))
                                    .clicked()
                                {
                                    self.edit(spec.clone(), None, owner);
                                }
                                if ui
                                    .add_sized([w, 19.], egui::Button::new("Place"))
                                    .on_hover_text("Place this variant directly")
                                    .clicked()
                                {
                                    direct = Some(spec.clone());
                                }
                            });
                        }
                    });
                }
            });
        direct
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
        if self.offline.pending_entry.is_some()
            && self.offline.pending.is_some()
            && self.offline.pending_owner != Some((self.revision, self.tab))
        {
            if self.tool == Tool::Component {
                self.tool = Tool::Select;
                self.symbol = None;
                self.placement_paused = false;
                self.status =
                    "Revision placement canceled · project or sheet changed. Reload the revision."
                        .into();
            }
            self.offline.pending = None;
            self.offline.pending_entry = None;
        }
        let Some(mut spec) = self.offline.draft.take() else {
            return;
        };
        let owner = (self.revision, self.tab);
        if self.offline.draft_owner != Some(owner)
            || !self.documents.tabs.contains(&self.tab)
            || self
                .offline
                .editing
                .is_some_and(|id| Some(id) != self.selection.single())
        {
            self.status = "Generic edit canceled · project, sheet or component changed".into();
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let family = generic::family(&spec.family).unwrap();
        let editing = self.offline.editing;
        let mut load = false;
        let mut open = true;
        let (mut place, mut custom, mut resolve, mut cancel) = (false, false, false, false);
        surface::tool(format!("Generic Component · {}", family.name))
            .id(egui::Id::unique("configure generic"))
            // Auto-hidden Components flies out in the foreground.
            .order(egui::Order::Foreground)
            .open(&mut open)
            .default_width(520.)
            .default_height(613.)
            .default_pos(egui::pos2(300., 80.))
            .vscroll(true)
            .show(ctx, |ui| {
                // A click also raises the originating flyout. egui preserves
                // the old stacking order for layers raised in the same pass.
                // Raise the draft alone after release, then let menus take focus.
                let reset_scroll=self.offline.raise_draft;
                if reset_scroll {
                    ui.scroll_to_cursor_animation(Some(egui::Align::Min),egui::style::ScrollAnimation::none());
                    ctx.move_to_top(ui.layer_id());
                    self.offline.raise_draft = ctx.input(|i| i.pointer.any_released());
                    ctx.request_repaint();
                }
                ui.horizontal(|ui|{
                    load=ui.button("Open revision…").clicked();
                    if ui.add_enabled(!self.offline.failed_load,egui::Button::new("Save new revision…")).on_hover_text("Export the design and reusable Part Choices to a new file. Approval, checks, ordering and supplier quotes stay local.").clicked(){
                        self.offline.error.clear();
                        self.offline.saved.clear();
                        if let Err(e)=self.offline.save_revision(state,&spec){self.offline.error=e.to_string();}
                    }
                });
                if let Some(link)=editing.and_then(|id|state.schematic.components.iter().find(|c|c.id==id)).and_then(|c|c.part_options.library_revision.as_ref()){
                    basis(ui,link);
                }
                if !self.offline.saved.is_empty(){ui.label(&self.offline.saved);}
                if !self.offline.error.is_empty(){ui.colored_label(Color32::LIGHT_RED,&self.offline.error);}
                if self.offline.failed_load{
                    ui.label("Choose Open revision to retry or cancel.");
                    cancel=ui.button("Cancel").clicked();
                    return;
                }
                if self.offline.entry.is_some(){
                    ui.label(format!("Pinned snapshot · {} · Open revision to reload",self.offline.source));
                    ui.strong("Current -> Proposed");
                    let mut comparison=egui::ScrollArea::vertical().id_salt("revision comparison").max_height(188.);
                    if reset_scroll{comparison=comparison.vertical_scroll_offset(0.);}
                    comparison.show(ui,|ui|{
                        for line in &self.offline.summary{
                            if line.contains("->") || line.starts_with("Local wins"){ui.colored_label(Color32::YELLOW,line);}else{ui.label(line);}
                        }
                    });
                }
                if self.offline.entry.is_some(){ui.small("Save exports reusable choices only. Approval, checks, ordering and supplier quotes stay local.");}
                if self.offline.entry.as_ref().is_some_and(|e|e.spec!=spec){ui.colored_label(Color32::ORANGE,"Changed draft · applying as a local edit without importing library choices.");}
                if family.mode_available_for(state, editing) {
                    mode(ui, &mut spec, self.preferences.iec_symbols);
                }
                let before = spec.clone();
                self.offline.evidence.show(ui,&mut spec,self.offline.mil);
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
                    self.offline.model.invalidate();
                    self.offline.review = None;
                    self.offline.pin = None;
                    self.offline.reselected_order = false;
                    self.offline.error.clear();
                    spec.ratings.invalidate();
                }
                let part = match spec.project_part_for(state, editing) {
                    Ok(part) => part,
                    Err(e) => {
                        self.offline.model.invalidate();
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
                if let Some(msg) = generic::array_mark_warning(&fp) { ui.colored_label(Color32::YELLOW,msg); }
                let pad = &fp.pads[0];
                let mm = authoring::length;
                ui.small(format!(
                    "{} pads · first pad {:.3} × {:.3} mm · {} · nominal geometry",
                    fp.pads.len(),
                    mm(pad.width),
                    mm(pad.height),
                    if pad.drill > 0 {
                        format!("Ø {:.3} mm", mm(pad.drill))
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
                    ui.small(if part.symbol.import.as_ref().is_some_and(|origin|!origin.spice_models.is_empty()) {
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
                ui.weak("Unchecked parts stay red and fail validation. Verify the exact device before manufacture.");
                if self.offline.entry.as_ref().is_some_and(|e|e.spec!=spec){ui.colored_label(Color32::ORANGE,"Local edit · revision link will not advance. No revision choices will be imported.");}
                let validation = spec.validate().and_then(|_| spec.check_geometry_for(state, editing));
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
        if load {
            self.offline.draft = Some(spec);
            if let Err(e) = self.offline.load_revision(state, editing, owner) {
                self.offline.error = e.to_string();
            }
            return;
        }
        if resolve {
            self.sourcing
                .resolve(spec, editing, owner, self.offline.reselected_order);
            return;
        }
        if custom {
            match spec.project_copy_for(state, self.preferences.iec_symbols, editing) {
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
                if self.execute_result(self.offline.command(
                    spec.clone(),
                    Target::Edit {
                        component_id,
                        reselected_order: self.offline.reselected_order,
                    },
                )) {
                    return;
                }
                self.offline.error = self.status.clone();
            } else {
                self.start_generic(spec);
                return;
            }
        }
        self.offline.draft = Some(spec);
    }
    pub(super) fn start_generic(&mut self, spec: Spec) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        if let Err(e) = spec.validate().and_then(|_| spec.check_geometry(state)) {
            self.status = e.to_string();
            return;
        }
        self.cancel_foreign();
        let state = self.state.as_ref().unwrap();
        self.offline.pending_owner = Some((self.revision, self.tab));
        self.placement_options = Default::default();
        self.preview_pin = None;
        let symbol = match spec.project_part(state) {
            Ok(part) => part.symbol,
            Err(err) => {
                self.status = err.to_string();
                return;
            }
        };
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
        let footprint = spec.footprint().unwrap();
        self.placement_footprint = Some(footprint.id);
        self.offline.pending_title = placement_title(&spec, footprint);
        self.preview_rotation = 0;
        self.preview_mirrored = false;
        self.symbol = Some(symbol.id);
        self.offline.pending_entry = self.offline.entry.take();
        self.offline.pending = Some((spec, symbol));
        self.selection.replace(None);
        self.placement_paused = false;
        self.tool = Tool::Component;
        self.status = "Click to place · Space rotates · Tab edits · Esc cancels".into();
    }
}
impl Browser {
    pub(super) fn placement_notice(&self, ui: &mut egui::Ui) {
        if let (Some((spec, _)), Some(e)) = (&self.pending, &self.pending_entry) {
            if e.spec != *spec {
                ui.colored_label(
                    Color32::ORANGE,
                    "Local edit · no revision or choices will be imported.",
                );
            } else {
                ui.small(format!(
                    "Pinned revision {} · {}",
                    e.identity.number, e.identity.family_id
                ));
            }
        }
    }

    fn reset_selection(&mut self) {
        self.selection.clear();
        self.anchor = None;
        self.selected = None;
        if self.entry.is_some() || self.failed_load {
            self.clear_draft();
        }
        if self.pending_entry.is_some() {
            self.pending_owner = None;
        }
    }
    fn refresh(&mut self) -> anyhow::Result<()> {
        self.reset_selection();
        self.files.clear();
        let mut paths = Vec::new();
        for row in std::fs::read_dir(&self.directory)? {
            let p = row?.path();
            if revision_path(&p) && p.is_file() {
                paths.push(p);
            }
        }
        paths.sort();
        self.files = paths;
        self.library_status = format!("{} revisions", self.files.len());
        Ok(())
    }

    pub(super) fn use_folder(&mut self, directory: &str) {
        if directory != self.directory {
            self.directory = directory.into();
            self.reset_selection();
            self.files.clear();
            self.library_status = "Refresh to list files".into();
        }
    }
    fn select_revision(
        &mut self,
        path: &std::path::Path,
        m: egui::Modifiers,
        filter: &str,
    ) -> anyhow::Result<()> {
        let mut selected = std::mem::take(&mut self.selection);
        let anchor = self.anchor.take();
        self.reset_selection();
        let mut paths = vec![path.to_owned()];
        if m.shift
            && let Some(a) = anchor.as_deref()
        {
            let (min, max) = if a < path { (a, path) } else { (path, a) };
            paths = self
                .files
                .iter()
                .filter(|p| {
                    p.as_path() >= min
                        && p.as_path() <= max
                        && p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(filter)
                })
                .cloned()
                .collect();
            if !m.command {
                selected.clear();
            }
        } else if m.command {
            if selected.remove(path).is_some() {
                paths.clear();
            }
        } else {
            selected.clear();
        }
        for p in paths {
            if let std::collections::btree_map::Entry::Vacant(v) = selected.entry(p) {
                let entry = read_entry(v.key())
                    .map_err(|e| anyhow::anyhow!("{} · {e}", v.key().display()))?;
                v.insert(entry);
            }
        }
        self.anchor = if m.shift && anchor.is_some() {
            anchor
        } else {
            Some(path.to_owned())
        };
        self.selection = selected;
        Ok(())
    }
    pub(super) fn library(&mut self, ui: &mut egui::Ui, state: &ProjectState, owner: Owner) {
        ui.collapsing("Component revisions", |ui| {
            if self.selected.as_ref().is_some_and(|s| s.owner != owner) {
                self.reset_selection();
            }
            if ui
                .add(egui::TextEdit::singleline(&mut self.directory).hint_text("Library directory"))
                .changed()
            {
                self.files.clear();
                self.reset_selection();
                self.library_status = "Refresh to list files".into();
            }
            ui.horizontal(|ui| {
                let folder = ui
                    .button("Browse…")
                    .clicked()
                    .then(|| rfd::FileDialog::new().pick_folder())
                    .flatten();
                let picked = folder.is_some();
                if let Some(p) = folder {
                    self.directory = p.display().to_string();
                }
                if (ui.button("Refresh").clicked() || picked)
                    && let Err(e) = self.refresh()
                {
                    self.library_status = format!("Check directory · {e}");
                }
            });
            ui.small(&self.library_status);
            if ui
                .add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter by file name"))
                .changed()
            {
                self.reset_selection();
            }
            let mut edit=false;
            let mut pick = None;
            let mut review = false;
            let filter = self.filter.to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("revision_list")
                .max_height(128.)
                .show(ui, |ui| {
                    let mut any = false;
                    for p in &self.files {
                        let name = p.file_name().unwrap_or_default().to_string_lossy();
                        if !name.to_lowercase().contains(&filter) {
                            continue;
                        }
                        any = true;
                        let selected = self.selection.contains_key(p);
                        let row = ui.add(
                            egui::Button::selectable(selected, name.as_ref())
                                .sense(egui::Sense::click_and_drag())
                                .wrap(),
                        );
                        let mut place = false;
                        row.context_menu(|ui| {
                            if ui.button("Edit…").clicked(){
                                if !selected{pick=Some((p.clone(),false));}
                                edit=true;
                                ui.close();
                            }
                            if ui.button("Place").clicked() {
                                place = true;
                                ui.close();
                            }
                        });
                        let enter =
                            row.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if row.clicked() || row.drag_started() || place || enter {
                            row.request_focus();
                            pick = Some((p.clone(), row.drag_started()));
                            review = place || enter || row.double_clicked();
                        }
                    }
                    if !any {
                        ui.weak("Browse to a folder of .cfrev files or save a new revision from Configure Generic. Clear the filter to show all files.");
                    }
                });
            if let Some((path, drag)) = pick {
                let m=if drag || review || edit{egui::Modifiers::NONE}else{ui.input(|i|i.modifiers)};
                if let Err(e)=self.select_revision(&path,m,&filter){
                    edit=false;
                    self.library_status=format!("{e:#}");
                }else if let Some(entry)=self.selection.get(&path){
                    self.library_status=format!("{} revisions",self.files.len());
                    match entry.compare(state,None){
                        Ok(summary)=>self.selected=Some(Selected{owner,path:path.clone(),entry:entry.clone(),summary}),
                        Err(e)=>self.library_status=format!("Placement · {e}"),
                    }
                }
                if drag && let Some(sel) = &self.selected {
                    egui::DragAndDrop::set_payload(
                        ui.ctx(),
                        RevisionDrop(owner, path, sel.entry.identity.digest.clone()),
                    );
                }
            }
            ui.horizontal_wrapped(|ui|{
                edit|=ui.add_enabled(!self.selection.is_empty(),egui::Button::new("Edit…")).on_hover_text("Edit selected local revisions in the Component Editor").clicked();
                ui.label(format!("{} selected",self.selection.len()));
                for e in self.selection.values(){ui.small(format!("{} r{} · {:.8}",e.spec.family,e.identity.number,e.identity.family_id.to_string()));}
            });
            if edit{
                match batch::Editor::new(self.selection.clone().into_iter().collect()){
                    Ok(editor)=>self.batch=Some(editor),
                    Err(e)=>self.library_status=format!("{e:#}"),
                }
            }
            if let Some(s) = &self.selected {
                ui.strong("Details");
                ui.label(&s.summary[0]);
                ui.small(format!(
                    "Pinned snapshot · {} · Refresh to reload",
                    s.path.display()
                ));
                ui.small(&s.summary[1]);
                review |= ui
                    .button("Place…")
                    .on_hover_text("Review before placement")
                    .clicked();
                if review {
                    self.open_selected();
                }
            }
        });
    }

    fn open_selected(&mut self) {
        if let Some(s) = self.selected.take() {
            self.open_snapshot(s, None);
        }
    }
    fn open_snapshot(&mut self, s: Selected, id: Option<Id>) {
        self.edit(s.entry.spec.clone(), id, s.owner);
        self.source = s.path.display().to_string();
        self.entry = Some(s.entry);
        self.summary = s.summary;
    }
    pub(super) fn review_drop(&mut self, drop: &RevisionDrop, owner: Owner) {
        if let Some(s) = &self.selected
            && (owner, &s.path, &s.entry.identity.digest) == (drop.0, &drop.1, &drop.2)
            && s.owner == owner
        {
            self.open_selected();
        } else {
            self.library_status = "Destination changed. Select the revision again.".into();
        }
    }
    pub(super) fn load_revision(
        &mut self,
        state: &ProjectState,
        id: Option<Id>,
        owner: Owner,
    ) -> anyhow::Result<()> {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Component revision", &eda_format::native::REVISION.0)
            .pick_file()
        else {
            return Ok(());
        };
        self.selected = None;
        self.saved.clear();
        if self.pending_entry.is_some() {
            self.pending_owner = None;
        }
        self.entry = None;
        self.failed_load = true;
        let snapshot = Selected::read(state, id, path, owner)?;
        self.open_snapshot(snapshot, id);
        Ok(())
    }
    fn save_revision(&mut self, state: &ProjectState, spec: &Spec) -> anyhow::Result<()> {
        let entry = eda_engine::component_library::capture(
            state,
            spec.clone(),
            self.editing,
            self.entry.as_ref(),
        )?;
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Component revision", &eda_format::native::REVISION.0)
            .set_file_name(format!("{}-r{}.cfrev", spec.family, entry.identity.number))
            .save_file()
        else {
            return Ok(());
        };
        write_entry(&path, &entry)?;
        self.saved = format!(
            "Saved revision {} · {} · {} · {}",
            entry.identity.number,
            entry.identity.family_id,
            entry.identity.digest,
            path.display()
        );
        Ok(())
    }
    pub(super) fn command(&self, spec: Spec, target: Target) -> Command {
        let entry = if matches!(target, Target::Place { .. }) {
            &self.pending_entry
        } else {
            &self.entry
        };
        if let Some(e) = entry
            && e.spec == spec
        {
            Command::UseRevision {
                entry: Box::new(e.clone()),
                target,
            }
        } else {
            Command::PutGeneric {
                spec: Box::new(spec),
                target,
            }
        }
    }
}

impl Selected {
    fn read(
        state: &ProjectState,
        id: Option<Id>,
        path: std::path::PathBuf,
        owner: Owner,
    ) -> anyhow::Result<Self> {
        let entry = read_entry(&path)?;
        let summary = entry.compare(state, id)?;
        Ok(Self {
            owner,
            path,
            entry,
            summary,
        })
    }
}
fn revision_path(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|ext| eda_format::native::REVISION.matches(ext))
}
fn write_entry(path: &std::path::Path, entry: &Entry) -> anyhow::Result<()> {
    use std::io::Write;
    anyhow::ensure!(revision_path(path), "Use a new file with the .cfrev suffix");
    let bytes = serde_json::to_vec_pretty(entry)?;
    anyhow::ensure!(bytes.len() <= 4_000_000, "Revision exceeds 4 MB");
    let mut staged =
        tempfile::NamedTempFile::new_in(path.parent().unwrap_or(std::path::Path::new(".")))?;
    staged.write_all(&bytes)?;
    staged.as_file().sync_all()?;
    staged.persist_noclobber(path).map_err(|e| {
        anyhow::anyhow!(
            "Cannot publish {} · {}. Choose a new file.",
            path.display(),
            e.error
        )
    })?;
    Ok(())
}
pub(super) fn read_entry(path: &std::path::Path) -> anyhow::Result<Entry> {
    eda_engine::component_library::batch::read(path)
}

#[cfg(test)]
impl Browser {
    pub(super) fn assert_resolution(&self, id: Option<Id>, code: &str) {
        assert_eq!(self.editing, id);
        assert_eq!(self.draft.as_ref().unwrap().ratings.order_code, code);
    }
}

#[test]
fn revision_snapshot_and_file_recovery() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("r.edarev");
    let state = eda_engine::fixture::empty_project("snapshot");
    let spec = generic::family("r").unwrap().draft();
    let entry = eda_engine::component_library::capture(&state, spec.clone(), None, None)?;
    assert!(write_entry(&path.with_extension("txt"), &entry).is_err());
    write_entry(&path, &entry)?;
    let bytes = std::fs::read(&path)?;
    assert!(write_entry(&path, &entry).is_err());
    assert_eq!(std::fs::read(&path)?, bytes);
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
    let mut padded = bytes;
    padded.resize(4_000_000, b' ');
    std::fs::write(&path, &padded)?;
    let owner = (Some(ProjectRevision::new_session()), Tab::Schematic);
    let mut b = Browser {
        directory: dir.path().display().to_string(),
        ..Default::default()
    };
    b.refresh()?;
    b.selected = Some(Selected::read(&state, None, path.clone(), owner)?);
    padded.push(b' ');
    std::fs::write(&path, padded)?;
    assert!(read_entry(&path).is_err());
    std::fs::write(&path, "not a revision")?;
    assert!(read_entry(&path).is_err());
    let drop = RevisionDrop(owner, path, entry.identity.digest.clone());
    b.review_drop(&drop, (owner.0, Tab::Child(Id::new_v4())));
    assert!(b.draft.is_none());
    b.review_drop(&drop, owner);
    assert_eq!(b.entry.as_ref(), Some(&entry));
    let target = Target::Edit {
        component_id: Id::new_v4(),
        reselected_order: false,
    };
    assert!(matches!(
        b.command(entry.spec.clone(), target.clone()),
        Command::UseRevision { .. }
    ));
    let mut changed = entry.spec;
    changed.ratings.voltage_mv += 1;
    assert!(matches!(
        b.command(changed, target),
        Command::PutGeneric { .. }
    ));
    b.directory.clear();
    assert!(b.refresh().is_err());
    assert!(b.files.is_empty() && b.entry.is_none() && b.draft.is_none());
    Ok(())
}
