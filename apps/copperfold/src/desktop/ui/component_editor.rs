use super::footprint_layers as layers;
use super::*;
use crate::desktop::surface;
use anyhow::{Result, ensure};
use eda_engine::{
    library::{LibraryPart, authoring as lib},
    simulation::spice,
};
use eda_model::{
    ElectricalType, PadShape,
    schematic::{LegendLine, SymbolStroke},
};
use egui::{Color32, Pos2, Stroke, vec2};
use lib::{length, mm};

#[derive(Clone, PartialEq)]
struct Draft {
    pad_edits: pad_stack::Edits,
    part: LibraryPart,
    source: String,
    mapping: String,
}
#[derive(Clone, Copy, PartialEq)]
enum ToolMode {
    Select,
    Terminal,
    Line,
    Box,
    Assembly,
    Courtyard,
}
pub(super) struct Editor {
    pub(super) request: Option<footprint_library::Request>,
    pub(super) general: Option<symbol_library::General>,
    wizard: bool,
    all_pins: bool,
    pending_pin: bool,
    pin: Option<eda_model::Pin>,
    pad: Option<eda_model::FootprintPad>,
    paused: bool,
    exact: bool,
    shape_edit: Option<pad_stack::custom::ShapeEdit>,
    mask_selection: Option<Id>,
    pending_slot: Option<eda_model::schematic::PlatedSlot>,
    cursor: Option<Point>,
    axis: Option<(Point, Option<bool>)>,
    graphic: Option<Id>,
    new_symbol: bool,
    locked: bool,
    layers: layers::Panel,
    draft: Draft,
    initial: Draft,
    pub(super) opened: Option<ProjectRevision>,
    previous: Option<String>,
    tab: usize,
    tool: ToolMode,
    start: Option<Point>,
    selected: usize,
    zoom: f32,
    grid: f64,
    step: Option<mechanical::BodyEditor>,
    yaw: f32,
    message: String,
    discard: bool,
    had_focus: bool,
    drag_recorded: bool,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
}
impl Editor {
    pub(super) fn take_wizard(&mut self) -> bool {
        std::mem::take(&mut self.wizard)
    }
    pub(super) fn wizard_model(&self) -> Option<spice::SpiceAsset> {
        let a = spice::discover("draft.mdl", &self.draft.source)
            .ok()?
            .into_iter()
            .next()?;
        eda_engine::simulation::extraction::Recipe::reopen(&a).ok()?;
        Some(a)
    }
    pub(super) fn stage_model(&mut self, a: spice::SpiceAsset) {
        self.undo.push(self.draft.clone());
        self.redo.clear();
        self.tab = 3;
        let pins = &self.draft.part.symbol.pins;
        let d = spice::definition(&a).expect("validated model");
        let old = self.draft.mapping.clone();
        self.draft.mapping = if spice::discover("old.mdl", &self.draft.source)
            .ok()
            .and_then(|v| spice::definition(v.first()?).ok())
            .is_some_and(|o| o.terminals == d.terminals)
        {
            old
        } else {
            d.terminals
                .iter()
                .enumerate()
                .map(|(j, t)| {
                    pins.iter()
                        .find(|p| p.name.eq_ignore_ascii_case(t))
                        .or_else(|| pins.get(j))
                        .map_or("", |p| p.number.as_str())
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        self.draft.source = a.contents;
        self.message = format!(
            "Exported {} · verify mapping, then Save to Project to apply or Cancel to discard",
            a.source
        );
    }

    pub(super) fn gesture(&self) -> bool {
        self.tool != ToolMode::Select
            || self.pending_pin
            || self.start.is_some()
            || self.pin.is_some()
            || self.pad.is_some()
            || self.drag_recorded
            || self.graphic.is_some()
            || self.exact
    }

    pub(super) fn project(&mut self, pcb: bool, revision: Option<ProjectRevision>) {
        self.opened = revision;
        if self.previous.is_none() {
            self.message =
                "Start from a two-pin example. Both definitions are submitted together.".into();
        }
        self.tab = usize::from(pcb);
        if pcb {
            self.grid = 0.1;
        }
    }
    pub(super) fn edit_pad(&mut self, index: usize, revision: Option<ProjectRevision>) {
        self.project(true, revision);
        self.selected = index;
        self.exact = true;
        self.message="Independent library copy · Save to Project adds a new component. Existing placements stay unchanged.".into();
    }
    pub(super) fn request_discard(&mut self) {
        self.discard = true;
    }
    pub(super) fn new() -> Self {
        Self::from_part(lib::blank(), None)
    }
    pub(super) fn edit(part: LibraryPart) -> Self {
        let rev = part.symbol.import.as_ref().unwrap().revision.clone();
        Self::from_part(part, Some(rev))
    }
    pub(super) fn load(path: &std::path::Path) -> Result<Self> {
        ensure!(
            path.metadata()?.len() <= 32 * 1024 * 1024,
            "Component file too large"
        );
        let mut part: LibraryPart = serde_json::from_slice(&std::fs::read(path)?)?;
        lib::validate(&part)?;
        lib::duplicate(&mut part);
        Ok(Self::from_part(part, None))
    }
    pub(super) fn from_part(part: LibraryPart, previous: Option<String>) -> Self {
        let mut source = String::new();
        let mut mapping = String::new();
        if let Some(m) = part.simulation_models().first() {
            source = m.contents.clone();
            if let Ok(d) = spice::definition(m) {
                mapping = d
                    .terminals
                    .iter()
                    .map(|n| m.pin_hints.get(n).cloned().unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
        let draft = Draft {
            pad_edits: Default::default(),
            part,
            source,
            mapping,
        };
        Self {
            request: None,
            general: None,
            wizard: false,
            all_pins: false,
            pending_pin: false,
            pin: None,
            pad: None,
            paused: false,
            exact: false,
            shape_edit: None,
            mask_selection: None,
            pending_slot: None,
            cursor: None,
            axis: None,
            graphic: None,
            new_symbol: false,
            locked: false,
            layers: Default::default(),
            initial: draft.clone(),
            draft,
            opened: None,
            previous,
            tab: 0,
            tool: ToolMode::Select,
            start: None,
            selected: 0,
            zoom: 1.,
            grid: 1.27,
            step: None,
            yaw: 35.,
            message: String::new(),
            discard: false,
            had_focus: false,
            drag_recorded: false,
            undo: vec![],
            redo: vec![],
        }
    }
    fn build(&self) -> Result<LibraryPart> {
        ensure!(
            self.shape_edit.is_none(),
            "Apply Shape or Cancel before saving"
        );
        if let Some(id) = self.draft.pad_edits.problem() {
            ensure!(
                !self
                    .draft
                    .part
                    .footprint
                    .mask_artwork
                    .iter()
                    .any(|m| m.id == id),
                "Correct the independent Solder Mask corners before saving"
            );
        }
        if let Some(id) = self.draft.pad_edits.problem()
            && let Some(p) = self.draft.part.footprint.pads.iter().find(|p| p.id == id)
        {
            anyhow::bail!(
                "Pad {} · Correct or discard invalid entries in Pad Properties before saving",
                p.number
            );
        }
        ensure!(
            self.draft.pad_edits.problem().is_none(),
            "Correct or cancel the independent process window edit before saving"
        );
        let mut part = self.draft.part.clone();
        if self.draft.source == self.initial.source && self.draft.mapping == self.initial.mapping {
            lib::validate(&part)?;
            return Ok(part);
        }
        let o = part.symbol.import.as_mut().unwrap();
        o.spice_models.clear();
        if !self.draft.source.trim().is_empty() {
            let pins = self
                .draft
                .mapping
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let mut model = lib::model(&self.draft.source, &pins)
                .map_err(|err| anyhow::anyhow!("Simulation Model · {err:#}"))?;
            if self.draft.source == self.initial.source
                && let Some(old) = self.initial.part.simulation_models().first()
            {
                model.source.clone_from(&old.source);
                model.encoding = old.encoding;
                model.sha256.clone_from(&old.sha256);
            }
            o.spice_models.push(model);
        }
        lib::validate(&part)?;
        Ok(part)
    }
    pub(super) fn make_copy(&mut self, revision: Option<ProjectRevision>) {
        if self.draft.pad_edits.problem().is_some() {
            self.message =
                "Correct or discard invalid entries in Pad Properties before copying".into();
            return;
        }
        lib::duplicate(&mut self.draft.part);
        self.opened = revision;
        self.previous = None;
        self.all_pins = false;
        self.selected = usize::MAX;
        self.reset_tool();
        self.draft.part.symbol.name.push_str(" Copy");
        self.draft.part.footprint.name.push_str(" Copy");
        self.undo.clear();
        self.redo.clear();
        self.message = "Independent draft · Save to Project when ready".into();
    }
    fn reset_tool(&mut self) {
        self.pin = None;
        self.pad = None;
        self.pending_slot = None;
        self.paused = false;
        self.exact = false;
        self.shape_edit = None;
        self.mask_selection = None;
        self.cursor = None;
        self.axis = None;
        self.graphic = None;
        self.pending_pin = false;
        self.start = None;
        self.tool = ToolMode::Select;
    }
    fn contents(&mut self, ui: &mut egui::Ui, library: &eda_model::FootprintLibrary) {
        if self.shape_edit.is_some() {
            self.canvas(ui, false);
            return;
        }
        if self.general.is_some() {
            self.canvas(ui, false);
            return;
        }
        let (undo, redo) = if ui.ctx().egui_wants_keyboard_input() {
            (false, false)
        } else {
            ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y),
                )
            })
        };
        ui.horizontal_wrapped(|ui| {
            ui.heading("Component Editor");

            if self.opened.is_some() && self.previous.is_none() {
                ui.small("Paired symbol and footprint · Choose a unique component name");
            }

            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut self.draft.part.symbol.name).desired_width(170.),
            );
            ui.label("Prefix");
            ui.add(
                egui::TextEdit::singleline(
                    &mut self.draft.part.symbol.import.as_mut().unwrap().prefix,
                )
                .desired_width(42.),
            );
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
                || (undo && !self.undo.is_empty())
            {
                self.redo
                    .push(std::mem::replace(&mut self.draft, self.undo.pop().unwrap()));
                self.layers.cancel_edit();
                self.reset_tool();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                .clicked()
                || (redo && !self.redo.is_empty())
            {
                self.undo
                    .push(std::mem::replace(&mut self.draft, self.redo.pop().unwrap()));
                self.layers.cancel_edit();
                self.reset_tool();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Comment");
            let params = &mut self.draft.part.symbol.import.as_mut().unwrap().parameters;
            let mut value = params.get("Comment").cloned().unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut value).desired_width(112.))
                .changed()
            {
                if value.is_empty() {
                    params.remove("Comment");
                } else {
                    params.insert("Comment".into(), value);
                }
            }
            for (i, name) in [
                "Symbol",
                "PCB Footprint",
                "3D Body",
                "Simulation Model",
                "Pin Mapping",
            ]
            .iter()
            .enumerate()
            {
                if ui.selectable_value(&mut self.tab, i, *name).changed() {
                    self.reset_tool();
                    self.selected = 0;
                    self.zoom = 1.;
                    self.grid = if i == 0 { 1.27 } else { 0.1 };
                }
            }
        });
        ui.separator();
        match self.tab {
            0 | 1 => self.geometry(ui, library, false),
            2 => self.bodies(ui),
            3 => self.simulation(ui),
            _ => self.mapping(ui),
        }
    }
    pub(super) fn standalone(
        &mut self,
        ui: &mut egui::Ui,
        f: &mut eda_model::Footprint,
        library: &eda_model::FootprintLibrary,
    ) {
        if self.tab != 1 || self.draft.part.footprint.id != f.id {
            self.tab = 1;
            self.grid = 0.1;
            self.zoom = 0.65;
            self.reset_tool();
            self.layers = Default::default();
        }
        self.draft.part.footprint = f.clone();
        self.geometry(ui, library, true);
        *f = self.draft.part.footprint.clone();
    }
    fn geometry(
        &mut self,
        ui: &mut egui::Ui,
        library: &eda_model::FootprintLibrary,
        standalone: bool,
    ) {
        if self.tab == 1 {
            ui.horizontal(|ui| {
                self.layers.toggle(ui);
                if let Some(v) = &self.draft.part.footprint.details.view {
                    ui.small(format!("{} mechanical definitions", v.mechanical.len()));
                }
            });
            if self.layers.open {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(260.);
                        egui::ScrollArea::vertical()
                            .id_salt("layers")
                            .max_height(450.)
                            .show(ui, |ui| {
                                self.layers
                                    .show(ui, &mut self.draft.part.footprint, library)
                            });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        self.canvas(ui, standalone)
                    });
                });
                return;
            }
        }
        self.canvas(ui, standalone)
    }

    pub(super) fn symbol(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut eda_model::Symbol,
        view: &mut Option<eda_model::symbol_view::Options>,
        locked: bool,
    ) -> bool {
        if self.draft.part.symbol.id != s.id {
            self.reset_tool();
            self.all_pins = false;
            self.selected = usize::MAX;
        }
        self.locked = locked;
        self.draft.part.symbol = if locked {
            graphical::library_view(s).into_owned()
        } else {
            s.clone()
        };
        self.draft.part.symbol.view = *view;
        self.canvas(ui, true);
        *view = self.draft.part.symbol.view;
        if !locked {
            self.draft.part.symbol.view = s.view;
            *s = self.draft.part.symbol.clone();
        }
        std::mem::take(&mut self.new_symbol)
    }
    fn symbol_controls(&mut self, ui: &mut egui::Ui, standalone: bool) {
        let mut o = self.draft.part.symbol.view.unwrap_or_default();
        let old = o;
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Tools", |ui| {
                if ui.button("XSpice Model Wizard…").clicked() {
                    self.wizard = true;
                    ui.close()
                }
                if standalone && ui.button("New Component…").clicked() {
                    self.new_symbol = true;
                    ui.close();
                }
                if ui.button("Document Options…").clicked() {
                    self.general = Some(symbol_library::General::new(o));
                    self.reset_tool();
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut o.hidden, "Show Hidden Pins");
            });
            if !self.locked {
                ui.menu_button("Place", |ui| self.pin_menu(ui));
            }
            ui.checkbox(&mut self.all_pins, "Show All Pins")
                .on_hover_text("Also enable View → Show Hidden Pins to inspect hidden pins");
            if self.locked {
                ui.label("Linked geometry · inspection only");
            }
        });
        if !ui.ctx().egui_wants_keyboard_input() {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::SHIFT, egui::Key::G) {
                    o.cycle(true);
                    self.pending_pin = false;
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::G) {
                    o.cycle(false);
                    self.pending_pin = false;
                }
                for _ in 0..i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::P) {
                    if self.locked {
                        break;
                    }
                    if self.pending_pin {
                        self.reset_tool();
                        self.tool = ToolMode::Terminal;
                    } else {
                        self.pending_pin = true;
                    }
                }
            });
        } else {
            self.pending_pin = false;
        }
        if self.pending_pin {
            ui.label("P · press P again to place a pin");
        }
        if old != o {
            self.draft.part.symbol.view = Some(o)
        }
        if !(self.all_pins && o.hidden)
            && self
                .draft
                .part
                .symbol
                .pins
                .get(self.selected)
                .is_some_and(|p| p.hidden)
        {
            self.selected = usize::MAX;
        }
    }
    fn pin_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Pin     P, P").clicked() {
            self.reset_tool();
            self.tool = ToolMode::Terminal;
            ui.close();
        }
    }
    fn pad_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Pad").clicked() {
            self.reset_tool();
            self.tool = ToolMode::Terminal;
            ui.close();
        }
    }
    fn canvas(&mut self, ui: &mut egui::Ui, standalone: bool) {
        if let Some(edit) = &mut self.shape_edit {
            if edit.show(
                ui,
                &mut self.draft.part.footprint,
                self.selected,
                &mut self.grid,
            ) {
                self.shape_edit = None;
            }
            return;
        }
        let sch = self.tab == 0;
        if sch {
            if let Some(general) = &mut self.general {
                if general.show(ui, &mut self.draft.part.symbol.view) {
                    self.general = None;
                }
                return;
            }
            self.symbol_controls(ui, standalone);
        }
        let options = self.draft.part.symbol.view.unwrap_or_default();
        if !sch {
            ui.horizontal_wrapped(|ui| {
                ui.menu_button("Place", |ui| self.pad_menu(ui));
                if ui
                    .add_enabled(
                        self.selected < self.draft.part.footprint.pads.len(),
                        egui::Button::new("Pad Properties…"),
                    )
                    .clicked()
                {
                    self.reset_tool();
                    self.exact = true;
                }
                ui.label("Footprint name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.draft.part.footprint.name)
                        .desired_width(165.),
                );
            });
        }
        ui.horizontal_wrapped(|ui| {
            if self.locked {
                return;
            }
            for (mode, label) in [
                (ToolMode::Select, "Select"),
                (
                    ToolMode::Terminal,
                    if sch { "Place Pin" } else { "Place Pad" },
                ),
                (ToolMode::Line, "Line"),
                (ToolMode::Box, "Rectangle"),
            ] {
                if ui.selectable_label(self.tool == mode, label).clicked() {
                    self.reset_tool();
                    self.tool = mode;
                }
            }
            if standalone && !sch {
                for (mode, label, empty) in [
                    (
                        ToolMode::Assembly,
                        "Assembly rectangle",
                        self.draft.part.footprint.details.assembly.is_empty(),
                    ),
                    (
                        ToolMode::Courtyard,
                        "Courtyard rectangle",
                        self.draft.part.footprint.details.courtyard.is_empty(),
                    ),
                ] {
                    if empty && ui.selectable_value(&mut self.tool, mode, label).clicked() {
                        self.start = None
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().slider_width = 80.;
            if sch {
                ui.label(format!(
                    "Snap {} · Visible {}",
                    symbol_library::spacing(options, options.snap_step, options.snap),
                    symbol_library::spacing(options, options.visible_step, options.visible)
                ));
            } else {
                ui.label("Grid");
                ui.add(
                    egui::DragValue::new(&mut self.grid)
                        .range(0.01..=10.)
                        .speed(0.01)
                        .suffix(" mm"),
                );
            }
            ui.add(
                egui::Slider::new(&mut self.zoom, 0.025..=8.)
                    .logarithmic(true)
                    .text("Zoom"),
            );
            if ui.button("Reset").clicked() {
                self.zoom = 1.;
            }
        });
        let keyboard = !ui.ctx().egui_wants_keyboard_input();
        if self.tool == ToolMode::Terminal {
            self.prepare_terminal();
            if !self.paused
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
            {
                // egui processes Tab before laying out this canvas. Clear its
                // provisional keyboard target so Enter cannot trigger a toolbar action.
                ui.memory_mut(|m| {
                    m.move_focus(egui::FocusDirection::None);
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
                self.paused = true;
            }
            if self.paused {
                ui.push_id("pending", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Resume placement").clicked() {
                            self.paused = false;
                        }
                        if let Some(p) = &mut self.pin {
                            pin_properties(ui, p, options.metric, false);
                        }
                        if let Some(p) = &mut self.pad {
                            if p.custom.is_some() {
                                ui.label("Custom Shape · Place, then edit Pad Properties");
                                return;
                            }
                            let old = p.drill;
                            pad_properties(ui, p, false);
                            if old != p.drill {
                                if p.drill == 0 {
                                    p.frame.offset = Point::default();
                                    p.frame.hole_rotation = 0;
                                    self.pending_slot = None;
                                } else if let Some(slot) = self.pending_slot.as_mut() {
                                    if slot.width < slot.height {
                                        slot.width = p.drill
                                    } else {
                                        slot.height = p.drill
                                    }
                                }
                            }
                        }
                    });
                });
            } else {
                ui.weak(if sch{"Tab · Properties    Space / Shift+Space · Rotate    X / Y · Mirror    Alt · Constrain"}else{"Tab · Properties    Drill 0 · Top SMT    Positive drill · Plated Multi-Layer"});
            }
        }
        if self.exact && !sch && self.selected < self.draft.part.footprint.pads.len() {
            let fp = &mut self.draft.part.footprint;
            let p = &fp.pads[self.selected];
            let linked = fp.details.copper.iter().any(|r| r.pad == Some(p.id));
            let legacy = linked && p.custom.is_none();
            if p.layer_mask == 1 && p.drill == 0 && !legacy {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Pad Stack");
                    ui.selectable_label(true, "Top Layer")
                        .on_hover_text("Local copper face");
                    ui.label("Shape");
                    let mut custom = p.custom.is_some();
                    egui::ComboBox::from_id_salt(("shape", p.id))
                        .selected_text(if custom {
                            "Custom Shape".to_string()
                        } else {
                            format!("{:?}", p.shape)
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut custom, true, "Custom Shape");
                        });
                    if ui
                        .add_enabled(custom && !self.locked, egui::Button::new("Edit Shape…"))
                        .clicked()
                        || custom && p.custom.is_none() && !self.locked
                    {
                        self.shape_edit = Some(pad_stack::custom::ShapeEdit::new(fp, p));
                    }
                });
                if p.custom.is_some() {
                    pad_stack::custom::preview(ui, fp, p, 0, false);
                }
            }
            if legacy {
                ui.label("Legacy fixed copper · Geometry locked");
            }
            ui.add_enabled_ui(!legacy && !self.locked, |ui| {
                pad_stack::properties(ui, fp, self.selected, &mut self.draft.pad_edits)
            });
            if ui
                .add_enabled(
                    self.draft.pad_edits.problem().is_none(),
                    egui::Button::new("Done"),
                )
                .clicked()
            {
                self.exact = false;
            }
        }
        if !sch && !self.locked {
            self.draft
                .pad_edits
                .windows(ui, &mut self.draft.part.footprint);
            pad_stack::custom::masks(
                ui,
                &mut self.draft.part.footprint,
                &mut self.mask_selection,
                &mut self.draft.pad_edits,
            );
        }
        let (r, painter) =
            ui.allocate_painter(vec2(ui.available_width(), 244.), Sense::click_and_drag());
        if sch && self.tool == ToolMode::Select {
            r.context_menu(|ui| {
                if standalone {
                    ui.menu_button("Tools", |ui| {
                        if ui.button("New Component…").clicked() {
                            self.new_symbol = true;
                            ui.close();
                        }
                    });
                }
                if !self.locked {
                    ui.menu_button("Place", |ui| self.pin_menu(ui));
                }
            });
        } else if !sch && self.tool == ToolMode::Select {
            r.context_menu(|ui| {
                ui.menu_button("Place", |ui| self.pad_menu(ui));
                if standalone {
                    ui.menu_button("Tools", |ui| {
                        footprint_library::tools(ui, &mut self.request)
                    });
                }
            });
        }
        let rect = r.rect;
        let center = rect.center();
        let scale = self.zoom * if sch { 24. } else { 32. };
        let pos = |p: Point| center + vec2(length(p.x) as f32, -length(p.y) as f32) * scale;
        painter.rect_filled(
            rect,
            3.,
            if sch {
                rgb(options.paper)
            } else {
                Color32::from_gray(16)
            },
        );
        if sch {
            if options.border {
                painter.rect_stroke(
                    rect,
                    2.,
                    Stroke::new(2., rgb(options.border_color)),
                    egui::StrokeKind::Inside,
                );
            }
            let sym = &self.draft.part.symbol;
            for (show, y, text) in [
                (
                    options.designator,
                    8.,
                    format!("{}?", sym.import.as_ref().map_or("U", |o| &o.prefix)),
                ),
                (
                    options.comment,
                    26.,
                    eda_engine::library::datasheets::placement_value(sym).to_owned(),
                ),
            ] {
                if show && sym.display.fields.is_empty() {
                    painter.text(
                        rect.min + vec2(8., y),
                        egui::Align2::LEFT_TOP,
                        text,
                        egui::FontId::proportional(14.),
                        rgb(Palette::get(&painter).pin),
                    );
                }
            }
        }
        let mut spacing = if sch {
            length(options.visible_step.max(1)) as f32
        } else {
            self.grid as f32
        } * scale;
        if !sch || options.visible {
            while spacing < 10. {
                spacing *= 2.;
            }
            for i in 0..=(rect.width() / spacing) as i32 {
                for j in 0..=(rect.height() / spacing) as i32 {
                    let p = center
                        + vec2(
                            (i - (rect.width() / spacing) as i32 / 2) as f32,
                            (j - (rect.height() / spacing) as i32 / 2) as f32,
                        ) * spacing;
                    painter.circle_filled(p, 1., Color32::GRAY);
                }
            }
        }
        for dir in [vec2(7., 0.), vec2(0., 7.)] {
            painter.line_segment(
                [center - dir, center + dir],
                Stroke::new(1., Color32::LIGHT_BLUE),
            );
        }
        let color = if sch {
            rgb(Palette::get(&painter).pin)
        } else {
            Color32::WHITE
        };
        let part = &self.draft.part;
        let mut targets = vec![];
        if sch {
            super::super::symbol_art::artwork(
                &painter,
                &part.symbol,
                pos,
                scale / NATIVE_PER_MM,
                &palette::Ink {
                    palette: Palette::get(&painter),
                    local: None,
                    highlight: None,
                },
            );
            let mut labels = std::collections::BTreeMap::<_, String>::new();
            let mut selected = None;
            for (i, p) in part.symbol.pins.iter().enumerate() {
                if p.hidden && !(options.hidden && self.all_pins) {
                    targets.push(Pos2::new(f32::INFINITY, f32::INFINITY));
                    continue;
                }
                let here = pos(p.position);
                targets.push(here);
                let edge = p.shoulder().map(pos).unwrap_or_else(|| {
                    part.symbol
                        .artwork
                        .iter()
                        .flat_map(|a| a.vertices.windows(2))
                        .map(|v| {
                            let a = pos(v[0]);
                            let b = pos(v[1]);
                            let dir = b - a;
                            a + dir
                                * ((here - a).dot(dir) / dir.length_sq().max(0.0001)).clamp(0., 1.)
                        })
                        .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)))
                        .unwrap_or(here)
                });
                painter.line_segment([here, edge], Stroke::new(1.5, color));
                painter.circle_filled(here, 4., Color32::DARK_GREEN);
                if i == self.selected {
                    selected = Some(here);
                }
                if !part.symbol.display.pin_text.contains_key(&p.id) {
                    append_pin_label(labels.entry((p.position.x, p.position.y)).or_default(), p);
                }
            }
            symbol_fields::library_text(&painter, &part.symbol, scale, pos, options);
            if let Some(here) = selected {
                painter.circle_filled(here, 4., Color32::ORANGE);
            }
            for ((x, y), text) in labels {
                let here = pos(Point::new(x, y));
                let galley = painter.layout_no_wrap(text, egui::FontId::monospace(12.), color);
                let size = galley.size();
                let mut corner = here - vec2(size.x / 2., size.y + 5.);
                if corner.y < rect.top() {
                    corner.y = here.y + 5.;
                }
                painter.galley(corner, galley, color);
            }
        } else {
            let view = part.footprint.details.view.clone().unwrap_or_default();
            let stroke_path = |v: &[Point], w: f32, color: Option<Color32>| {
                if let Some(color) = color
                    && v.len() >= 2
                {
                    painter.add(egui::Shape::line(
                        v.iter().copied().map(pos).collect(),
                        Stroke::new(w.max(1.), color),
                    ));
                }
            };
            for p in &part.footprint.details.dimensions {
                for mark in eda_engine::legend::marks(p) {
                    let ends = [mark.from, mark.to]
                        .map(|q| Point::new(q.x.round() as i64, q.y.round() as i64));
                    stroke_path(
                        &ends,
                        length(mark.width.round() as i64) as f32 * scale,
                        Some(Color32::LIGHT_RED),
                    );
                }
            }
            for caption in &part.footprint.details.captions {
                let bottom = caption.face == eda_model::primitive::Face::BottomOverlay;
                for mark in eda_engine::legend::marks(caption) {
                    let ends = [mark.from, mark.to]
                        .map(|q| Point::new(q.x.round() as i64, q.y.round() as i64));
                    stroke_path(
                        &ends,
                        length(caption.width) as f32 * scale,
                        layers::paint(view.standard[2 + usize::from(bottom)]),
                    );
                }
            }
            for stroke in &part.footprint.legend {
                stroke_path(
                    &stroke.vertices,
                    length(stroke.width) as f32 * scale,
                    layers::paint(view.standard[2 + usize::from(stroke.bottom)]),
                );
            }
            for d in &part.footprint.details.drawings {
                if d.ink.hidden {
                    continue;
                }
                let color = match eda_engine::drawings::pair(&d.layer) {
                    Some((role, _, bottom)) => {
                        view.mechanical.iter().find(|m| m.role == role).map_or_else(
                            || layers::outline(&view, role),
                            |m| {
                                layers::paint(
                                    if d.layer == bottom {
                                        m.bottom.as_ref().unwrap_or(&m.first)
                                    } else {
                                        &m.first
                                    }
                                    .style,
                                )
                            },
                        )
                    }
                    None => Some(Color32::LIGHT_RED),
                };
                let Some(color) = color else { continue };
                if d.filled {
                    painter.add(egui::Shape::mesh(super::board_fill(
                        &d.path().iter().copied().map(pos).collect::<Vec<_>>(),
                        color,
                    )));
                }
                let primitive = eda_engine::drawings::primitive(d, Id::nil(), Id::nil());
                for mark in eda_engine::drawings::marks(&primitive) {
                    let points = [mark.from, mark.to]
                        .map(|p| Point::new(p.x.round() as i64, p.y.round() as i64));
                    stroke_path(&points, length(d.width) as f32 * scale, Some(color));
                }
            }
            for (role, points) in [
                ("Assembly", &part.footprint.details.assembly),
                ("Courtyard", &part.footprint.details.courtyard),
            ] {
                stroke_path(points, 2., layers::outline(&view, role));
            }
            for (i, p) in part.footprint.pads.iter().enumerate() {
                let Some(fill) = layers::pad(&view, p) else {
                    targets.push(Pos2::new(f32::INFINITY, f32::INFINITY));
                    continue;
                };
                let loc = pos(p.position);
                targets.push(loc);
                let screen = |q: eda_engine::geometry::P| {
                    pos(Point::new(q.x.round() as i64, q.y.round() as i64))
                };
                let shape = eda_engine::geometry::placed_land(p, p.position.into(), 0, false);
                let outline = if self.selected == i {
                    Stroke::new(1., Color32::ORANGE)
                } else {
                    Stroke::NONE
                };
                if p.custom.is_some() {
                    for path in eda_engine::custom_land::contours(&part.footprint, p, 0) {
                        let v: Vec<_> = path.into_iter().map(pos).collect();
                        painter.add(egui::Shape::mesh(super::board_fill(&v, fill)));
                        painter.add(egui::Shape::closed_line(v, outline));
                    }
                } else {
                    pad_stack::paint(&painter, shape, screen, fill, outline);
                }
                if p.drill > 0 {
                    let slot = part.footprint.details.slots.iter().find(|s| s.pad == p.id);
                    pad_stack::paint(
                        &painter,
                        eda_engine::geometry::placed_bore(p, slot, p.position.into(), 0, false),
                        screen,
                        Color32::BLACK,
                        Stroke::NONE,
                    );
                }
                painter.text(
                    loc,
                    egui::Align2::CENTER_CENTER,
                    &p.number,
                    egui::FontId::monospace(12.),
                    color,
                );
            }
            // Process artwork commonly lies entirely inside an opaque copper
            // land. Draw its independent contours last, including stencil edits.
            for m in &part.footprint.mask_artwork {
                let color = pad_stack::custom::mask_color(self.mask_selection == Some(m.id));
                let v: Vec<_> = m.vertices.iter().copied().map(pos).collect();
                if m.filled {
                    painter.add(egui::Shape::mesh(super::board_fill(
                        &v,
                        color.gamma_multiply(0.23),
                    )));
                }
                painter.add(egui::Shape::closed_line(v, (1.5, color)));
            }
            for w in &part.footprint.process_windows {
                let color = if w.paste {
                    Color32::LIGHT_BLUE
                } else {
                    Color32::LIGHT_GREEN
                };
                let size = vec2(length(w.width) as f32, length(w.height) as f32) * scale;
                let rect = egui::Rect::from_center_size(pos(w.position), size);
                let point = |p: egui::Pos2| eda_engine::geometry::P {
                    x: p.x.into(),
                    y: p.y.into(),
                };
                let shape = eda_engine::geometry::Shape::Oriented(
                    point(rect.min),
                    point(rect.max),
                    length(w.radius) * f64::from(scale),
                    -w.rotation.degrees(),
                );
                painter.add(egui::Shape::convex_polygon(
                    shape
                        .outline(8)
                        .iter()
                        .map(|p| egui::pos2(p.x as f32, p.y as f32))
                        .collect(),
                    color.gamma_multiply(0.25),
                    (1.5, color),
                ));
            }
        }
        if r.secondary_clicked()
            || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.reset_tool();
        }
        let snap = |n: f32| {
            let distance = n as f64 / scale as f64;
            if !sch {
                return mm((distance / self.grid).round() * self.grid);
            }
            let step = if options.snap {
                options.snap_step.max(1)
            } else {
                1
            };
            (distance / length(step)).round() as i64 * step
        };
        if let Some(mouse) = r.interact_pointer_pos().or_else(|| r.hover_pos()) {
            let mut at = Point::new(snap(mouse.x - center.x), snap(center.y - mouse.y));
            if sch && ui.input(|i| i.modifiers.alt) {
                let (origin, horizontal) =
                    self.axis.get_or_insert((self.cursor.unwrap_or(at), None));
                if at != *origin {
                    if *horizontal.get_or_insert((at.x - origin.x).abs() >= (at.y - origin.y).abs())
                    {
                        at.y = origin.y;
                    } else {
                        at.x = origin.x;
                    }
                }
            } else {
                self.axis = None;
            }
            if !self.paused {
                self.cursor = Some(at);
            }
            let mut place = false;
            if (self.tool == ToolMode::Terminal || self.pin.is_some() || self.pad.is_some())
                && !self.paused
            {
                let here = pos(at);
                let style = Stroke::new(2., Color32::ORANGE);
                let label = if let Some(pin) = &mut self.pin {
                    if keyboard {
                        orient(ui, pin);
                    }
                    pin.position = at;
                    painter.line_segment([here, pos(pin.shoulder().unwrap_or(at))], style);
                    let mut text = String::new();
                    append_pin_label(&mut text, pin);
                    text
                } else if let Some(pad) = &self.pad {
                    let screen = |q: eda_engine::geometry::P| {
                        pos(Point::new(q.x.round() as i64, q.y.round() as i64))
                    };
                    if pad.custom.is_some() {
                        let fp = &self.draft.part.footprint;
                        if let Some(source) = fp
                            .pads
                            .iter()
                            .find(|p| p.id == pad.id)
                            .or_else(|| fp.pads.last())
                        {
                            for ring in eda_engine::custom_land::contours(fp, source, 0) {
                                painter.add(egui::Shape::closed_line(
                                    ring.into_iter()
                                        .map(|v| {
                                            pos(Point::new(
                                                at.x + v.x - source.position.x,
                                                at.y + v.y - source.position.y,
                                            ))
                                        })
                                        .collect(),
                                    style,
                                ));
                            }
                        }
                    } else {
                        pad_stack::paint(
                            &painter,
                            eda_engine::geometry::placed_land(pad, at.into(), 0, false),
                            screen,
                            Color32::TRANSPARENT,
                            style,
                        );
                    }
                    if pad.drill > 0 {
                        let slot = self
                            .draft
                            .part
                            .footprint
                            .details
                            .slots
                            .iter()
                            .find(|s| s.pad == pad.id)
                            .or(self.pending_slot.as_ref().filter(|s| s.pad == pad.id));
                        pad_stack::paint(
                            &painter,
                            eda_engine::geometry::placed_bore(pad, slot, at.into(), 0, false),
                            screen,
                            Color32::TRANSPARENT,
                            style,
                        );
                    }
                    pad.number.clone()
                } else {
                    String::new()
                };
                painter.text(
                    here + vec2(5., -7.),
                    egui::Align2::LEFT_BOTTOM,
                    format!("{label}  {:.3}, {:.3} mm", length(at.x), length(at.y)),
                    egui::FontId::monospace(12.),
                    color,
                );
                place = keyboard
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            }
            if let Some(a) = self.start {
                let style = Stroke::new(2., Color32::ORANGE);
                if self.tool != ToolMode::Line {
                    painter.rect_stroke(
                        egui::Rect::from_two_pos(pos(a), pos(at)),
                        0.,
                        style,
                        egui::StrokeKind::Middle,
                    );
                } else {
                    painter.line_segment([pos(a), pos(at)], style);
                }
            }
            if self.tool != ToolMode::Select {
                painter.circle_stroke(pos(at), 5., Stroke::new(1.5, Color32::ORANGE));
            }
            if self.tool == ToolMode::Select {
                if r.clicked() || r.drag_started_by(egui::PointerButton::Primary) {
                    let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(mouse);
                    self.selected = if sch {
                        nearest_terminal(&targets, from, |i| self.draft.part.symbol.pins[i].hidden)
                    } else {
                        let cursor = eda_engine::geometry::P {
                            x: ((from.x - center.x) / scale) as f64 / 0.00000254,
                            y: ((center.y - from.y) / scale) as f64 / 0.00000254,
                        };
                        let fp = &self.draft.part.footprint;
                        self.mask_selection = fp
                            .mask_artwork
                            .iter()
                            .rev()
                            .find(|m| {
                                pad_stack::custom::rectangle(m)
                                    && eda_engine::custom_land::contains(
                                        &m.vertices,
                                        cursor,
                                        2. / scale as f64 / 0.00000254,
                                    )
                            })
                            .map(|m| m.id);
                        fp.pads
                            .iter()
                            .enumerate()
                            .rev()
                            .find(|(i, p)| {
                                targets[*i].is_finite()
                                    && (p.custom.is_some()
                                        && eda_engine::custom_land::contours(fp, p, 0).iter().any(
                                            |v| {
                                                eda_engine::custom_land::contains(
                                                    v,
                                                    cursor,
                                                    2. / scale as f64 / 0.00000254,
                                                )
                                            },
                                        )
                                        || eda_engine::geometry::separation(
                                            eda_engine::geometry::placed_land(
                                                p,
                                                p.position.into(),
                                                0,
                                                false,
                                            ),
                                            eda_engine::geometry::Shape::Circle(cursor, 0.),
                                        ) <= 2. / scale as f64 / 0.00000254)
                            })
                            .map(|(i, _)| i)
                    }
                    .unwrap_or(usize::MAX);
                    if self.selected != usize::MAX {
                        self.mask_selection = None;
                    }
                    self.exact = !sch && r.double_clicked() && self.selected < targets.len();
                    self.graphic = None;
                    if !self.locked && self.selected == usize::MAX {
                        let part = &self.draft.part;
                        let near = |pts: &[Point]| {
                            pts.windows(2).any(|w| {
                                let a = pos(w[0]);
                                let d = pos(w[1]) - a;
                                (a + d
                                    * ((from - a).dot(d) / d.length_sq().max(0.0001)).clamp(0., 1.))
                                .distance(from)
                                    < 6.
                            })
                        };
                        self.graphic = if sch {
                            part.symbol
                                .artwork
                                .iter()
                                .rev()
                                .find(|s| near(&s.vertices))
                                .map(|s| s.id)
                        } else {
                            part.footprint
                                .legend
                                .iter()
                                .rev()
                                .find(|s| near(&s.vertices))
                                .map(|s| s.id)
                        };
                    }
                }
                // Move a preview only. Escape and secondary click discard it without
                // recording an edit or invalidating the draft's redo stack.
                if !self.locked
                    && r.drag_started_by(egui::PointerButton::Primary)
                    && self.selected < targets.len()
                {
                    if sch {
                        let pin = &self.draft.part.symbol.pins[self.selected];
                        if !pin.hidden {
                            self.pin = Some(pin.clone());
                        }
                    } else {
                        self.pad = Some(self.draft.part.footprint.pads[self.selected].clone());
                    }
                }
                if r.drag_stopped_by(egui::PointerButton::Primary) {
                    if let Some(mut pin) = self.pin.take()
                        && let Some(target) = self
                            .draft
                            .part
                            .symbol
                            .pins
                            .iter_mut()
                            .find(|p| p.id == pin.id)
                    {
                        pin.position = at;
                        *target = pin;
                    }
                    if let Some(mut pad) = self.pad.take()
                        && let Some(target) = self
                            .draft
                            .part
                            .footprint
                            .pads
                            .iter_mut()
                            .find(|p| p.id == pad.id)
                    {
                        let old = target.clone();
                        pad.position = at;
                        *target = pad;
                        eda_engine::custom_land::reposition(&mut self.draft.part.footprint, &old);
                    }
                }
            } else if !self.paused && (r.clicked() || place) {
                let part = &mut self.draft.part;
                if self.tool == ToolMode::Terminal {
                    if let Some(mut p) = self.pin.take() {
                        p.position = at;
                        self.selected = part.symbol.pins.len();
                        let mut next = p.clone();
                        next.id = Id::new_v4();
                        next.number = increment(&p.number);
                        while part.symbol.pins.iter().any(|x| x.number == next.number) {
                            next.number = increment(&next.number);
                        }
                        next.name = if p.name == p.number {
                            next.number.clone()
                        } else {
                            increment(&p.name)
                        };
                        part.symbol.pins.push(p);
                        self.pin = Some(next);
                    } else if let Some(mut p) = self.pad.take() {
                        self.selected = part.footprint.pads.len();
                        p.position = at;
                        part.footprint
                            .details
                            .slots
                            .extend(self.pending_slot.take());
                        if p.custom.is_some()
                            && let Some(template) = part.footprint.pads.last()
                        {
                            let mut regions = part
                                .footprint
                                .details
                                .copper
                                .iter()
                                .filter(|r| r.pad == Some(template.id))
                                .cloned()
                                .collect::<Vec<_>>();
                            for region in &mut regions {
                                region.pad = Some(p.id);
                                region.outline.id = Id::new_v4();
                                for v in &mut region.outline.vertices {
                                    v.x += at.x - template.position.x;
                                    v.y += at.y - template.position.y;
                                }
                            }
                            part.footprint.details.copper.extend(regions);
                        }
                        part.footprint.pads.push(p);
                    }
                } else if let Some(a) = self.start.take() {
                    let vertices = if self.tool != ToolMode::Line {
                        vec![a, Point::new(at.x, a.y), at, Point::new(a.x, at.y), a]
                    } else {
                        vec![a, at]
                    };
                    let id = Id::new_v4();
                    let width = mm(0.2);
                    if sch {
                        part.symbol.artwork.push(SymbolStroke {
                            ink: Default::default(),
                            id,
                            vertices,
                            width,
                            filled: false,
                        });
                    } else if matches!(self.tool, ToolMode::Assembly | ToolMode::Courtyard) {
                        if at.x != a.x && at.y != a.y {
                            if self.tool == ToolMode::Assembly {
                                part.footprint.details.assembly = vertices
                            } else {
                                part.footprint.details.courtyard = vertices
                            }
                            self.tool = ToolMode::Select;
                        }
                    } else {
                        part.footprint.legend.push(LegendLine {
                            id,
                            vertices,
                            width,
                            bottom: false,
                        });
                    }
                } else {
                    self.start = Some(at);
                }
            }
        }
        if self.tool == ToolMode::Select && !ui.input(|i| i.pointer.primary_down()) {
            self.pin = None;
            self.pad = None;
        }
        if let Some(id) = self.graphic {
            let delete = keyboard
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
            let part = &mut self.draft.part;
            let mut edit = |points: &mut Vec<Point>, width: &mut i64| {
                painter.add(egui::Shape::line(
                    points.iter().copied().map(pos).collect(),
                    Stroke::new(2., Color32::ORANGE),
                ));
                ui.push_id("selected_graphic", |ui| stroke(ui, id, points, width))
                    .inner
                    && !delete
            };
            if sch {
                part.symbol
                    .artwork
                    .retain_mut(|s| s.id != id || edit(&mut s.vertices, &mut s.width));
            } else {
                part.footprint
                    .legend
                    .retain_mut(|s| s.id != id || edit(&mut s.vertices, &mut s.width));
            }
        }
        if sch {
            ui.weak("Click to place at the hotspot. Drag with Select. Right-click or Esc ends placement. Artwork in mm.");
        } else {
            ui.weak("Click to place. Drag a pin or pad with Select. Right-click ends placement. All dimensions in mm.");
        }
        if self.exact {
            return;
        }
        if standalone && !sch {
            ui.collapsing("Pad and overlay properties", |ui| self.rows(ui));
        } else {
            self.rows(ui);
        }
    }
    fn prepare_terminal(&mut self) {
        let part = &self.draft.part;
        if self.tab == 0 && self.pin.is_none() {
            let n = (1..)
                .find(|n| !part.symbol.pins.iter().any(|p| p.number == n.to_string()))
                .unwrap();
            let mut pin = lib::pin(&n.to_string(), Point::new(0, 0));
            pin.lead = Some(Point::new(mm(2.54), 0));
            self.pin = Some(pin);
        } else if self.tab == 1 && self.pad.is_none() {
            let pads = &part.footprint.pads;
            let number = part
                .symbol
                .pins
                .iter()
                .flat_map(|p| p.pad_numbers())
                .find(|n| !pads.iter().any(|p| &p.number == *n))
                .cloned()
                .unwrap_or_else(|| {
                    (1..)
                        .map(|i| i.to_string())
                        .find(|n| !pads.iter().any(|p| p.number == *n))
                        .unwrap()
                });
            let template = pads
                .last()
                .cloned()
                .unwrap_or_else(|| lib::blank().footprint.pads[0].clone());
            let pad = lib::pad(&template, &number, Point::default());
            self.pending_slot = part
                .footprint
                .details
                .slots
                .iter()
                .find(|s| s.pad == template.id)
                .cloned()
                .map(|mut slot| {
                    slot.pad = pad.id;
                    slot
                });
            self.pad = Some(pad);
        }
    }
    fn rows(&mut self, ui: &mut egui::Ui) {
        let sch = self.tab == 0;
        let options = self.draft.part.symbol.view.unwrap_or_default();
        let part = &mut self.draft.part;
        let mut remove = None;
        egui::ScrollArea::both()
            .id_salt(("rows", self.tab))
            .max_height(157.)
            .show(ui, |ui| {
                egui::Grid::new(("terminals", self.tab))
                    .striped(true)
                    .show(ui, |ui| {
                        if sch {

                            for t in ["", "Pin", "Name", "Type", "X", "Y", "Required", "Lead to", "Length", ""] {
                                ui.label(t);
                            }
                            ui.end_row();
                            for (i, p) in part.symbol.pins.iter_mut().enumerate() {
                                if p.hidden&&!(self.all_pins&&options.hidden){continue;}
                                ui.selectable_value(&mut self.selected, i, (i + 1).to_string());
 if p.hidden||self.locked{
 ui.label(&p.number);ui.label(&p.name);ui.label(format!("{:?}",p.electrical_type));
 ui.label(symbol_library::display(p.position.x,options.metric).to_string());ui.label(symbol_library::display(p.position.y,options.metric).to_string());ui.label(p.required.to_string());
 ui.label(if p.hidden{format!("Hidden · {}",p.hidden_net.as_deref().unwrap_or(""))}else{"Linked".into()});ui.end_row();continue;
 }
                                pin_properties(ui,p,options.metric,true);
                                if ui.button("Remove").clicked() {
                                    remove = Some(i);
                                }
                                ui.end_row();
                            }
                        } else {
                            for t in [
                                "", "", "Pad", "Shape", "X", "Y", "Width", "Height", "Drill", "Layer", "Slot Y (mm)",
                                "",
                            ] {
                                ui.label(t);
                            }
                            ui.end_row();
                            for (i, p) in part.footprint.pads.iter_mut().enumerate() {
                                ui.selectable_value(&mut self.selected, i, (i + 1).to_string());
                                if ui.small_button("Properties…").clicked(){self.selected=i;self.exact=true;}
                                if p.custom.is_some(){
 ui.label(&p.number);ui.label("Custom Shape");for n in [p.position.x,p.position.y,p.width,p.height]{ui.label(format!("{:.4}",length(n)));}
 ui.label("—");ui.label("Top Layer");ui.label("—");
 if ui.add_enabled(!self.locked,egui::Button::new("Remove")).clicked(){remove=Some(i);}
 ui.end_row();continue;
 }
 let old=p.drill;
                                pad_properties(ui,p,true);
                                if old!=p.drill{
                                    if p.drill==0 {p.frame.offset=Point::default();p.frame.hole_rotation=0;part.footprint.details.slots.retain(|s|s.pad!=p.id);}
                                    else if let Some(slot)=part.footprint.details.slots.iter_mut().find(|s|s.pad==p.id){
                                        if slot.width<slot.height{slot.width=p.drill}else{slot.height=p.drill}
                                    }
                                }
                                let details = &mut part.footprint.details;
                                slot_control(ui,p,&mut details.slots);
                                let linked = details.slots.iter().any(|s| s.pad == p.id)
                                    || details.copper.iter().any(|r| r.pad == Some(p.id));
                                let tip = "A slot or copper region uses this pad. Restore a round hole before removing a slotted pad.";
                                if ui.add_enabled(!linked, egui::Button::new("Remove"))
                                    .on_disabled_hover_text(tip).clicked() {
                                    remove = Some(i);
                                }
                                ui.end_row();
                            }
                        }
                    });
                if let Some(i) = remove {self.selected=usize::MAX;self.exact=false;
                    if sch {
                        part.symbol.display.pin_functions.remove(&part.symbol.pins[i].id);
                        part.symbol.display.pin_text.remove(&part.symbol.pins.remove(i).id);
                    } else {
                        let id=part.footprint.pads.remove(i).id;
 part.footprint.details.copper.retain(|r|r.pad!=Some(id));
 self.draft.pad_edits.discard(id);
                    }
                }
                if self.locked{return}
                if sch{symbol_fields::library(ui,&mut part.symbol,Some(self.selected));}
                if sch && ui.button("Add Pin").on_hover_text("Add a pin on the next free grid row and edit its properties").clicked(){
                    let pins=&mut part.symbol.pins;
                    let n=(1..).find(|n|!pins.iter().any(|p|p.number==n.to_string())).unwrap();
                    let position=(0..).map(|i| Point::new(-mm(5.08),i*options.snap_step.max(1))).find(|at|!pins.iter().any(|p|p.position==*at)).unwrap();
                    let mut pin=lib::pin(&n.to_string(),position);
                    pin.lead=Some(Point::new(mm(2.54),0));
                    self.selected=pins.len();pins.push(pin);
                    self.pin=None;self.tool=ToolMode::Select;self.start=None;self.paused=false;
                }
                if !sch&&!part.footprint.details.dimensions.is_empty(){
                 ui.collapsing("Footprint dimensions",|ui|{
                  for(i,p)in part.footprint.details.dimensions.iter_mut().enumerate(){ui.push_id(i,|ui|{
                   if let Some(m)=&p.mark{ui.label(format!("{} · {}",m.source_layer,p.value().unwrap_or_default()));}
                   ui.checkbox(&mut p.locked,"Locked");
                   ui.add_enabled_ui(!p.locked,|ui|{
                   ui.label("Stroke");dim(ui,&mut p.width,0.001);
                   for q in &mut p.points{ui.horizontal(|ui|xy(ui,q));}
                   });
                  });}
                 });
                }
                if !sch&&!part.footprint.details.drawings.is_empty(){
                    ui.collapsing("Mechanical drawings",|ui|{
                        for(i,d)in part.footprint.details.drawings.iter_mut().enumerate(){
                            ui.push_id(i,|ui|{
                                ui.horizontal(|ui|{
                                    ui.strong(format!("{} · {}",d.layer,i+1));
                                    ui.checkbox(&mut d.ink.locked,"Locked");
                                });
                                ui.add_enabled_ui(!d.ink.locked,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.label("Width");dim(ui,&mut d.width,0.);
                                        if let Some(text)=&mut d.text{
                                            ui.checkbox(&mut d.ink.hidden,"Hidden");
                                            ui.text_edit_singleline(text);
                                            ui.label("Height");dim(ui,&mut d.height,0.001);
                                            ui.add(egui::DragValue::new(&mut d.rotation).range(0..=359).suffix("°"));
                                        }else if d.points.len()>2{ui.checkbox(&mut d.filled,"Filled");}
                                    });
                                    for p in &mut d.points{ui.horizontal(|ui|xy(ui,p));}
                                });
                            });
                        }
                    });
                }
                ui.collapsing(if sch { "Symbol artwork" } else { "Top overlay" }, |ui| {
                    if sch {
                        colors::joined_controls(ui,&mut part.symbol);
                        part.symbol.artwork.retain_mut(|s| {
                            let style = (s.ink, s.filled);
                            colors::graphic(ui, s);
                            if style != (s.ink, s.filled) {
                                s.ink.local = true;
                            }
                            s.ink.frame_fill || stroke(ui, s.id, &mut s.vertices, &mut s.width)
                        });
                    } else {
                        part.footprint
                            .legend
                            .retain_mut(|s| stroke(ui, s.id, &mut s.vertices, &mut s.width));
                    }
                });
            });
    }
    fn bodies(&mut self, ui: &mut egui::Ui) {
        let part = &mut self.draft.part;
        let fp = &mut part.footprint;
        if self
            .step
            .as_ref()
            .is_none_or(|e| e.model != fp.details.step)
        {
            self.step = Some(mechanical::BodyEditor::new(
                fp.id,
                fp.details.step.clone(),
                ProjectRevision::new_session(),
            ));
        }
        let editor = self.step.as_mut().unwrap();
        editor.edit(ui, fp, false);
        if fp.details.step != editor.model {
            fp.details.step_before_override = None;
            fp.details.step.clone_from(&editor.model)
        }
        if fp.details.step.is_some() {
            ui.small("STEP takes precedence over primitive bodies in the assembly.");
            return;
        }
        let bodies = &mut part.symbol.import.as_mut().unwrap().bodies;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Place Extruded 3D Body").clicked()
                || ui
                    .menu_button("Place", |ui| {
                        let add = ui.button("Extruded 3D Body").clicked();
                        if add {
                            ui.close();
                        }
                        add
                    })
                    .inner
                    .unwrap_or(false)
            {
                bodies.push(lib::body());
            }
            ui.add(egui::Slider::new(&mut self.yaw, -180.0..=180.).text("Rotation"));
            if ui.button("Export STL…").clicked() {
                self.message = match lib::stl(bodies) {
                    Ok(data) => save_file("stl", data.as_bytes()),
                    Err(e) => e.to_string(),
                };
            }
        });
        ui.weak("Z is standoff from the mounting face. Height is thickness above that base (mm).");
        let (r, painter) = ui.allocate_painter(vec2(ui.available_width(), 248.), Sense::drag());
        if r.dragged() {
            self.yaw = (self.yaw + r.drag_delta().x + 180.).rem_euclid(360.) - 180.;
        }
        painter.rect_filled(r.rect, 3., Color32::from_rgb(19, 32, 48));
        let (s, c) = self.yaw.to_radians().sin_cos();
        let rot = |[x, y, z]: lib::Vertex| {
            let (x, y, z) = (x as f32, y as f32, z as f32);
            let v = x * s + y * c;
            (
                vec2(x * c - y * s, -v * 0.55 - z * 0.835),
                -v * 0.835 + z * 0.55,
            )
        };
        let mut faces = vec![];
        for b in bodies.iter() {
            for tri in lib::mesh(b) {
                let p = tri.map(rot);
                let [a, b, d] = p;
                let u = b.0 - a.0;
                let v = d.0 - a.0;
                let normal_z = u.y * v.x - u.x * v.y;
                if normal_z <= 0. {
                    continue;
                }
                let normal_x = u.y * (d.1 - a.1) - v.y * (b.1 - a.1);
                let normal_y = v.x * (b.1 - a.1) - u.x * (d.1 - a.1);
                let light = ((0.35 * normal_x + 0.7 * normal_y + 0.62 * normal_z)
                    / normal_x.hypot(normal_y).hypot(normal_z))
                .clamp(0., 1.);
                let color = Color32::from_rgb(
                    (50. + 90. * light) as u8,
                    (90. + 100. * light) as u8,
                    (118. + 105. * light) as u8,
                );
                faces.push((p.iter().map(|v| v.1).sum::<f32>(), p.map(|v| v.0), color));
            }
        }
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut bounds = egui::Rect::from_center_size(Pos2::ZERO, vec2(1., 1.));
        for (_, p, _) in &faces {
            for v in p {
                bounds.extend_with(v.to_pos2());
            }
        }
        let pads = part
            .footprint
            .pads
            .iter()
            .map(|p| rot([length(p.position.x), length(p.position.y), 0.]).0)
            .collect::<Vec<_>>();
        for p in &pads {
            bounds.extend_with(p.to_pos2());
        }
        let k = ((r.rect.width() - 64.) / bounds.width()).min(206. / bounds.height());
        let project = |v: egui::Vec2| r.rect.center() + (v - bounds.center().to_vec2()) * k;
        for (p, pad) in pads.into_iter().zip(&part.footprint.pads) {
            let at = project(p);
            painter.circle_filled(at, 5., Color32::ORANGE);
            painter.text(
                at,
                egui::Align2::CENTER_TOP,
                &pad.number,
                egui::FontId::monospace(12.),
                Color32::WHITE,
            );
        }
        for (_, p, color) in faces {
            let [a, b, c] = p.map(project);
            painter.add(egui::Shape::convex_polygon(
                vec![a, b, c],
                color,
                Stroke::new(0.65, color),
            ));
        }
        ui.weak("Drag to rotate. Orange dots mark pad centers. X and Y use the footprint origin. Z starts at the mounting face.");
        egui::ScrollArea::vertical()
            .max_height(170.)
            .show(ui, |ui| {
                egui::Grid::new("solids").show(ui, |ui| {
                    for h in ["Body", "X", "Y", "Z", "Width", "Depth", "Height", ""] {
                        ui.label(h);
                    }
                    ui.end_row();
                    bodies.retain_mut(|b| {
                        ui.checkbox(&mut b.cylindrical, "Cylinder");
                        xy(ui, &mut b.center);
                        dim(ui, &mut b.standoff, -1000.);
                        dim(ui, &mut b.width, 0.001);
                        if b.cylindrical {
                            b.depth = b.width;
                            ui.label("= W");
                        } else {
                            dim(ui, &mut b.depth, 0.001);
                        }
                        dim(ui, &mut b.height, 0.001);
                        let keep = !ui.button("Remove").clicked();
                        ui.end_row();
                        keep
                    });
                });
            });
    }
    fn simulation(&mut self, ui: &mut egui::Ui) {
        if ui.button("XSpice Model Wizard…").clicked() {
            self.wizard = true;
        }
        ui.label("Optional SPICE definition · numeric subset · blank removes the model");
        if self.draft.source.is_empty() && ui.button("Start with two-terminal resistor").clicked() {
            self.draft.source = ".subckt CUSTOM P N\nR1 P N 1k\n.ends CUSTOM".into();
            self.draft.mapping = "1 2".into();
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.draft.source)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(11)
                .char_limit(spice::LIMIT),
        );
        if self.draft.source.trim().is_empty() {
            return;
        }
        match spice::discover("Custom.lib", &self.draft.source).and_then(|a| {
            ensure!(a.len() == 1, "Use one top-level definition");
            spice::definition(&a[0])
        }) {
            Ok(d) => {
                ui.monospace(format!("{}   {}", d.name, d.terminals.join("   ")));
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
        ui.horizontal(|ui| {
            ui.label("Pin numbers in terminal order");
            ui.text_edit_singleline(&mut self.draft.mapping);
        });
        ui.weak("Separate numbers with spaces. Verify the physical pinout before reviewing a simulation assignment.");
    }
    fn mapping(&self, ui: &mut egui::Ui) {
        let result = self.build();
        match &result {
            Ok(_) => {
                ui.colored_label(Color32::LIGHT_GREEN, "Pin, pad and model references match.");
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
        if let Ok(part) = &result
            && let Some(model) = part.simulation_models().first()
            && let Ok(def) = spice::definition(model)
        {
            ui.monospace(format!(
                "{} · {} · {}",
                model.source,
                def.name,
                def.terminals
                    .iter()
                    .map(|term| format!("{term} → {}", model.pin_hints[term]))
                    .collect::<Vec<_>>()
                    .join("   ")
            ));
        }
        ui.label("Check each assignment against the package drawing and data sheet.");
        egui::ScrollArea::vertical()
            .max_height(360.)
            .show(ui, |ui| {
                egui::Grid::new("map_review").striped(true).show(ui, |ui| {
                    for h in [
                        "Pin",
                        "Name",
                        "Electrical type",
                        "Pad",
                        "Pad center (mm)",
                        "Model terminal",
                    ] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for p in &self.draft.part.symbol.pins {
                        ui.label(&p.number);
                        ui.label(&p.name);
                        ui.label(format!("{:?}", p.electrical_type));
                        if let Some(pad) = self
                            .draft
                            .part
                            .footprint
                            .pads
                            .iter()
                            .find(|pad| pad.number == p.number)
                        {
                            ui.label(&pad.number);
                            ui.monospace(format!(
                                "{:.3}, {:.3}",
                                length(pad.position.x),
                                length(pad.position.y)
                            ));
                        } else {
                            ui.colored_label(Color32::LIGHT_RED, "Missing");
                            ui.label("");
                        }
                        let terms = result
                            .as_ref()
                            .ok()
                            .into_iter()
                            .flat_map(|part| part.simulation_models())
                            .flat_map(|m| &m.pin_hints)
                            .filter_map(|(k, n)| (n == &p.number).then_some(k.as_str()))
                            .collect::<Vec<_>>();
                        ui.label(terms.join(", "));
                        ui.end_row();
                    }
                });
            });
    }
}
// Click, double-click and drag all choose the nearest visible hotspot.
// Coincident hidden pins remain accessible through the table.
fn nearest_terminal(targets: &[Pos2], from: Pos2, hidden: impl Fn(usize) -> bool) -> Option<usize> {
    targets
        .iter()
        .enumerate()
        .filter(|(_, p)| p.distance(from) < 14.)
        .min_by(|(i, a), (j, b)| {
            a.distance(from)
                .total_cmp(&b.distance(from))
                .then_with(|| hidden(*i).cmp(&hidden(*j)))
        })
        .map(|(i, _)| i)
}
fn increment(text: &str) -> String {
    let prefix = text.trim_end_matches(|c: char| c.is_ascii_digit());
    if let Ok(n) = text[prefix.len()..].parse::<u64>()
        && let Some(next) = n.checked_add(1)
    {
        return format!("{prefix}{next:0width$}", width = text.len() - prefix.len());
    }
    if let Some(last) = text.chars().last()
        && last.is_ascii_alphabetic()
        && !matches!(last, 'Z' | 'z')
    {
        return format!("{}{}", &text[..text.len() - 1], (last as u8 + 1) as char);
    }
    format!("{text}1")
}
fn orient(ui: &mut egui::Ui, p: &mut eda_model::Pin) {
    use egui::{Key, Modifiers};
    let mut v = p
        .lead
        .filter(|_| p.valid_lead())
        .unwrap_or(Point::new(mm(2.54), 0));
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::SHIFT, Key::Space) {
            v = Point::new(v.y, -v.x);
        } else if i.consume_key(Modifiers::NONE, Key::Space) {
            v = Point::new(-v.y, v.x);
        } else if i.consume_key(Modifiers::NONE, Key::X) {
            v.y = -v.y;
        } else if i.consume_key(Modifiers::NONE, Key::Y) {
            v.x = -v.x;
        } else {
            return;
        }
        p.lead = Some(v);
    });
}
fn pin_properties(ui: &mut egui::Ui, p: &mut eda_model::Pin, metric: bool, position: bool) {
    use ElectricalType::*;
    if !position {
        ui.label("Pin · Number, name, type, required, direction, length");
    }
    field(ui, &mut p.number, 44.);
    field(ui, &mut p.name, 92.);
    egui::ComboBox::from_id_salt(("type", p.id))
        .selected_text(format!("{:?}", p.electrical_type))
        .show_ui(ui, |ui| {
            for t in [
                Input,
                Output,
                Bidirectional,
                Passive,
                PowerInput,
                PowerOutput,
                OpenCollector,
                OpenEmitter,
                TriState,
                NoConnect,
                Free,
                Unspecified,
            ] {
                ui.selectable_value(&mut p.electrical_type, t, format!("{t:?}"));
            }
        });
    if position {
        for n in [&mut p.position.x, &mut p.position.y] {
            let mut x = symbol_library::display(*n, metric);
            if ui
                .add(
                    egui::DragValue::new(&mut x)
                        .speed(if metric { 0.01 } else { 1. })
                        .max_decimals(8)
                        .suffix(symbol_library::units(metric)),
                )
                .changed()
                && x.is_finite()
                && x.abs() <= symbol_library::display(mm(1000.), metric)
            {
                *n = symbol_library::native(x, metric);
            }
        }
    }
    ui.checkbox(&mut p.required, "");

    let v = p
        .lead
        .filter(|_| p.valid_lead())
        .unwrap_or(Point::new(mm(2.54), 0));
    let mut direction = if v.x > 0 {
        0
    } else if v.y > 0 {
        1
    } else if v.x < 0 {
        2
    } else {
        3
    };
    let dirs = ["Right", "Up", "Left", "Down"];
    let mut changed = false;
    egui::ComboBox::from_id_salt(("lead", p.id))
        .width(64.)
        .selected_text(if p.lead.is_none() {
            "Auto"
        } else {
            dirs[direction]
        })
        .show_ui(ui, |ui| {
            for (i, label) in dirs.into_iter().enumerate() {
                changed |= ui.selectable_value(&mut direction, i, label).clicked();
            }
        });
    let mut size = symbol_library::display(v.x.abs().max(v.y.abs()), metric);
    if ui
        .add(
            egui::DragValue::new(&mut size)
                .speed(if metric { 0.01 } else { 1. })
                .max_decimals(8)
                .suffix(symbol_library::units(metric)),
        )
        .changed()
        || changed
    {
        let n = symbol_library::native(size, metric).clamp(1, mm(1000.));
        p.lead = Some(
            [
                Point::new(n, 0),
                Point::new(0, n),
                Point::new(-n, 0),
                Point::new(0, -n),
            ][direction],
        );
    }
}
// Slot orientation is encoded by the longer dimension. Never write a partial
// or invalid Y edit that would turn a vertical slot into a horizontal import.
fn slot_y(ui: &mut egui::Ui, slot: &mut eda_model::schematic::PlatedSlot, pad_height: i64) {
    let message = ui.make_persistent_id(("slot_limit", slot.pad));
    let mut proposed = slot.height;
    dim(ui, &mut proposed, 0.001);
    if proposed != slot.height {
        let valid = proposed > slot.width && proposed < pad_height;
        ui.data_mut(|data| data.insert_temp(message, !valid));
        if valid {
            slot.height = proposed;
        }
    }
    if ui.data(|data| data.get_temp::<bool>(message).unwrap_or_default()) {
        ui.colored_label(Color32::ORANGE,"Invalid length").on_hover_text("Keep Slot Y longer than the drill and shorter than the pad. Previous value retained.");
    }
}

fn slot_control(
    ui: &mut egui::Ui,
    p: &mut eda_model::FootprintPad,
    slots: &mut Vec<eda_model::schematic::PlatedSlot>,
) {
    let existing = slots.iter().position(|slot| slot.pad == p.id);
    if let Some(i) = existing {
        let slot = &mut slots[i];
        if slot.width > slot.height {
            ui.label("X slot");
            return;
        }
        if ui
            .horizontal(|ui| {
                slot_y(ui, slot, p.height);
                ui.small_button("Round").clicked()
            })
            .inner
        {
            slots.remove(i);
            p.frame.hole_rotation = 0;
        }
    } else if p.layer_mask == 3 && p.drill > 0 && p.height > p.drill + 1 {
        if ui.small_button("Add slot").clicked() {
            slots.push(eda_model::schematic::PlatedSlot {
                pad: p.id,
                width: p.drill,
                height: p.drill + (p.height - p.drill) / 2,
            });
        }
    } else {
        ui.label("—");
    }
}
fn pad_properties(ui: &mut egui::Ui, p: &mut eda_model::FootprintPad, position: bool) {
    if !position {
        ui.label("Pad · Number, shape, width, height, drill (mm)");
    }
    let (shape, width, drill) = (p.shape, p.width, p.drill);
    field(ui, &mut p.number, 40.);
    egui::ComboBox::from_id_salt(("shape", p.id))
        .selected_text(format!("{:?}", p.shape))
        .show_ui(ui, |ui| {
            for t in [
                PadShape::Circle,
                PadShape::Rectangle,
                PadShape::RoundedRectangle,
                PadShape::Obround,
            ] {
                ui.selectable_value(&mut p.shape, t, format!("{t:?}"));
            }
        });
    if position {
        xy(ui, &mut p.position);
    }
    dim(ui, &mut p.width, 0.001);
    if p.shape == PadShape::Circle {
        if (shape, width) != (p.shape, p.width) {
            p.height = p.width;
        }
        ui.label("= W");
    } else {
        dim(ui, &mut p.height, 0.001);
    }
    dim(ui, &mut p.drill, 0.);
    if drill != p.drill {
        p.layer_mask = if p.drill > 0 { 3 } else { 1 };
    }
    ui.label(match p.layer_mask {
        1 => "Top",
        2 => "Bottom",
        _ => "Multi",
    });
}
fn append_pin_label(text: &mut String, p: &eda_model::Pin) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&p.number);
    if p.name != p.number {
        text.push_str("  ");
        text.push_str(&p.name);
    }
    if p.hidden {
        text.push_str(" · hidden");
    }
}
fn field(ui: &mut egui::Ui, text: &mut String, w: f32) {
    ui.add(egui::TextEdit::singleline(text).desired_width(w));
}
fn dim(ui: &mut egui::Ui, n: &mut i64, min: f64) {
    let mut v = length(*n);
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .speed(0.01)
                // Converting partial input back through native units changes its floating
                // point value and can reset egui's in-progress text between keystrokes.
                .update_while_editing(false)
                .range(min..=1000.)
                .custom_formatter(|v, _| super::requirements::length(mm(v), true))
                .max_decimals(6),
        )
        .changed()
    {
        *n = mm(v);
    }
}
fn xy(ui: &mut egui::Ui, p: &mut Point) {
    dim(ui, &mut p.x, -1000.);
    dim(ui, &mut p.y, -1000.);
}
fn stroke(ui: &mut egui::Ui, id: Id, v: &mut [Point], w: &mut i64) -> bool {
    let mut keep = true;
    ui.push_id(id, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Width");
            dim(ui, w, 0.001);
            for p in v {
                ui.label("·");
                xy(ui, p);
            }
            keep = !ui.button("Remove").clicked();
        });
    });
    keep
}
fn save_file(ext: &str, bytes: &[u8]) -> String {
    use std::io::Write;
    let Some(mut path) = rfd::FileDialog::new()
        .set_file_name(format!("component.{ext}"))
        .add_filter(
            ext,
            if ext == "cfpart" {
                &eda_format::native::PART.0
            } else {
                std::slice::from_ref(&ext)
            },
        )
        .save_file()
    else {
        return "Export canceled".into();
    };
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    match std::fs::File::create_new(&path).and_then(|mut f| f.write_all(bytes)) {
        Ok(()) => format!("Saved {}", path.display()),
        Err(e) => format!("Choose a new filename · {e}"),
    }
}
impl DesktopApp {
    pub(super) fn component_editor_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.component_editor.take() else {
            return;
        };
        let mut close = false;
        let empty = eda_model::FootprintLibrary::default();
        let stale = e.previous.is_some()
            && (self.state.as_ref().and_then(|s| {
                s.symbols
                    .symbols
                    .iter()
                    .find(|x| x.id == e.initial.part.symbol.id)
            }) != Some(&e.initial.part.symbol)
                || self
                    .state
                    .as_ref()
                    .map_or(&empty, |s| &s.footprints)
                    .footprints
                    .iter()
                    .find(|f| f.id == e.initial.part.footprint.id)
                    != Some(&e.initial.part.footprint));
        let modal = surface::dialog(ctx, "custom_component");
        modal.show(ctx,|ui|{
            ui.set_width((ctx.content_rect().width()-50.).clamp(300.,900.));
            let escape=!e.had_focus && !e.gesture() && e.general.is_none() && !ctx.egui_wants_keyboard_input() && ui.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape));
            let before=e.draft.clone();
            let stacks=(e.undo.len(),e.redo.len());
            let height=(ctx.content_rect().height()-165.).clamp(180.,540.);
            ui.set_max_height(height+100.);
            egui::ScrollArea::vertical().id_salt("part_editor").max_height(height).auto_shrink([false,false]).show(ui,|ui|e.contents(ui,self.state.as_ref().map_or(&empty,|s|&s.footprints)));
            if e.general.is_some()||e.shape_edit.is_some(){return}
            let down=ui.input(|i|i.pointer.primary_down());
            if !down{e.drag_recorded=false;}
            if before!=e.draft {e.message.clear();}
            if before!=e.draft && stacks==(e.undo.len(),e.redo.len()){
                if !e.drag_recorded{
                    if e.undo.len()>=64{e.undo.remove(0);}
                    e.undo.push(before);
                    e.drag_recorded=down;
                }
                e.redo.clear();
            }
            ui.separator();
            if !e.message.is_empty(){ui.label(&e.message);}
            if let Some(s)=&self.state{pin_functions::preview(ui,s,&e.draft.part.symbol);}
            if e.previous.is_some() && e.initial.part.symbol.pins.iter().zip(&e.draft.part.symbol.pins).any(|(a,b)|a.electrical_type!=b.electrical_type || a.required!=b.required){
                ui.colored_label(Color32::ORANGE,"Saving updates electrical rules for every placed instance. Review ERC after saving.");
            }
            if e.discard{
                ui.horizontal(|ui|{
                    ui.label("Discard unsaved component edits?");
                    if ui.button("Discard").clicked(){close=true;}
                    if ui.button("Keep Editing").clicked() || escape{e.discard=false;}
                });
            }else{
                ui.horizontal_wrapped(|ui|{
                    let save=ui.button("Save to Project").clicked() || ui.input_mut(|i|i.consume_key(egui::Modifiers::COMMAND,egui::Key::S));
                    if save && (stale || e.opened.is_some() && e.opened!=self.revision){e.message="Component changed. Reopen the component or save a copy.".into();}
                    else if save && e.previous.is_some() && e.draft==e.initial{close=true;}
                    else if save {
                        match e.build(){
                            Err(err)=>e.message=err.to_string(),
                            Ok(mut part)=>{
                                part.symbol.import.as_mut().unwrap().revision=Id::new_v4().to_string();
                                let name=part.symbol.name.clone();
                                let cmd=Command::SaveCustomPart{part:Box::new(part),previous:e.previous.clone()};
                                if self.execute_result(cmd){
                                    self.component_search=name.clone();
                                    self.status=format!("{name} in Components · Save All to write the project libraries");
                                    close=true;
                                }else{e.message=self.status.clone();}
                            }
                        }
                    }
                    let tip="Start an independent draft with new identifiers";
                    if ui.button("Save as Copy").on_hover_text(tip).clicked(){
                        e.make_copy(self.revision);
                    }
                    if ui.button("Export Part…").clicked(){
                        e.message=match e.build().and_then(|mut p|{p.footprint.details.step_before_override=None; Ok(serde_json::to_vec_pretty(&p)?)}){
                            Ok(bytes)=>save_file("cfpart",&bytes),
                            Err(err)=>err.to_string()
                        };
                    }
                    if ui.button("Check Component").clicked(){
                        e.message=match e.build().and_then(|part|{
                            ensure!(!stale && (e.opened.is_none() || e.opened==self.revision),"Component changed. Reopen the component or save a copy.");
                            if let Some(state)=self.state.as_ref(){lib::check_save(state,&part,e.previous.as_deref())?;}
                            Ok(())
                        }){
                            Err(err)=>format!("{err:#}"),
                            Ok(())=>"Component rules passed · Review Pin Mapping before saving".into()
                        };
                    }
                    if ui.button("Cancel").clicked() || escape{
                        if e.draft==e.initial{close=true;}else{e.discard=true;}
                    }
                });
            }
        });
        e.had_focus = ctx.egui_wants_keyboard_input();
        if !close {
            self.component_editor = Some(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collapsed_mask_stays_editable_until_correction_or_discard() {
        use pad_stack::custom::{rectangle, update_mask};
        let mut e = Editor::new();
        e.edit_pad(0, None);
        let id = Id::new_v4();
        let a = Point::new(mm(-0.5), mm(-0.5));
        let b = Point::new(mm(0.5), mm(0.5));
        let mut path = SymbolStroke {
            id,
            ink: Default::default(),
            width: 0,
            filled: true,
            vertices: vec![],
        };
        eda_engine::custom_land::set_rectangle(&mut path, a, b);
        e.draft.part.footprint.mask_artwork.push(path.clone());
        assert!(e.build().is_ok());
        let enter = |e: &mut Editor, p| {
            update_mask(
                &mut e.draft.pad_edits,
                &mut e.draft.part.footprint.mask_artwork[0],
                [p, b],
            )
        };
        for bad in [Point::new(b.x, a.y), Point::new(a.x, b.y)] {
            enter(&mut e, bad);
            assert!(e.build().is_err());
            assert_eq!(e.draft.pad_edits.mask_corners[&id], [bad, b]);
            assert!(rectangle(&e.draft.part.footprint.mask_artwork[0]));
            assert_eq!(e.draft.part.footprint.mask_artwork[0], path);
            e.draft.pad_edits.discard(id);
            assert!(e.build().is_ok());
        }
        enter(&mut e, b);
        let repaired = Point::new(mm(-0.75), a.y);
        enter(&mut e, repaired);
        assert_eq!(
            e.build().unwrap().footprint.mask_artwork[0].vertices[0],
            repaired
        );
    }
    #[test]
    fn independent_window_keeps_invalid_input_off_the_saved_geometry() {
        let mut e = Editor::new();
        let w = eda_model::schematic::ProcessWindow {
            rotation: Default::default(),
            mask: false,
            paste: true,
            position: Point::default(),
            width: mm(0.85),
            height: mm(0.65),
            radius: 0,
        };
        e.draft.part.footprint.process_windows.push(w.clone());
        let saved = e.build().unwrap();
        let mut bad = w.clone();
        bad.width = 0;
        let id = Id::new_v4();
        e.draft
            .pad_edits
            .update_window(id, &mut e.draft.part.footprint.process_windows[0], bad);
        assert!(e.build().is_err());
        e.draft.pad_edits.discard(id);
        assert!(e.build().unwrap() == saved);
        let mut changed = w.clone();
        changed.position.x = mm(1.);
        e.draft.pad_edits.update_window(
            id,
            &mut e.draft.part.footprint.process_windows[0],
            changed.clone(),
        );
        assert_eq!(e.build().unwrap().footprint.process_windows[0], changed);
        assert_eq!(saved.footprint.process_windows[0], w);
    }
    #[test]
    fn invalid_hole_draft_blocks_save_until_repaired_or_cancelled() {
        let mut e = Editor::new();
        e.edit_pad(0, None);
        let original = e.build().unwrap();
        let id = original.footprint.pads[0].id;
        assert!(
            !e.draft
                .pad_edits
                .hole(&mut e.draft.part.footprint.pads[0], None, [0, 0])
        );
        let invalid = e.draft.clone();
        for _ in 0..2 {
            assert!(e.build().is_err());
            assert!(e.draft.part == original);
        }
        e.draft.pad_edits.discard(id);
        assert!(e.build().unwrap() == original);
        e.draft = invalid;
        let fp = &mut e.draft.part.footprint;
        fp.details.slots.push(eda_model::schematic::PlatedSlot {
            pad: id,
            width: mm(0.8),
            height: mm(1.2),
        });
        let slot = fp.details.slots.first_mut().unwrap();
        assert!(
            !e.draft
                .pad_edits
                .hole(&mut fp.pads[0], Some(slot), [mm(1.2), mm(1.2)])
        );
        assert_eq!(slot.width, mm(0.8));
        assert!(e.build().is_err());
        let fp = &mut e.draft.part.footprint;
        assert!(e.draft.pad_edits.hole(
            &mut fp.pads[0],
            fp.details.slots.first_mut(),
            [mm(0.7), mm(1.2)]
        ));
        let saved = e.build().unwrap();
        assert_eq!(saved.footprint.details.slots[0].width, mm(0.7));
        assert_eq!(saved.footprint.details.slots[0].height, mm(1.2));
    }
    #[test]
    fn slot_dimension_commits_decimal_text_on_enter() {
        use egui::{Event, Key, Modifiers};
        let ctx = egui::Context::default();
        let mut slot = eda_model::schematic::PlatedSlot {
            pad: Id::new_v4(),
            width: mm(0.8),
            height: mm(1.2),
        };
        let mut frame = |events: Vec<Event>, focus: bool| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    if focus {
                        ui.memory_mut(|m| m.request_focus(ui.next_auto_id()));
                    }
                    slot_y(ui, &mut slot, mm(1.6));
                },
            )
            .textures_delta
            .clear();
            slot.height
        };
        let key = |key, modifiers| Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        for (text, expected) in [("0.6", 1.2), ("0.8", 1.2), ("1.7", 1.2), ("1.3", 1.3)] {
            frame(vec![], true);
            frame(vec![], false);
            frame(vec![key(Key::A, Modifiers::COMMAND)], false);
            for c in text.chars() {
                frame(vec![Event::Text(c.to_string())], false);
                frame(vec![], false);
            }
            frame(vec![key(Key::Enter, Modifiers::NONE)], false);
            assert_eq!(frame(vec![], false), mm(expected));
        }
    }
    #[test]
    fn low_zoom_pad_pick_prefers_exact_center_over_earlier_nearby_pad() {
        let pads = [Pos2::new(12., 24.), Pos2::new(20., 24.)];
        assert_eq!(nearest_terminal(&pads, pads[1], |_| false), Some(1));
        assert_eq!(
            nearest_terminal(&pads, Pos2::new(17., 24.), |_| false),
            Some(1)
        );
        assert_eq!(
            nearest_terminal(&pads, Pos2::new(12., 40.), |_| false),
            None
        );
        assert_eq!(
            nearest_terminal(&[pads[0]; 2], pads[0], |i| i == 0),
            Some(1)
        );
    }
    #[test]
    fn keyboard_places_a_rotated_pin_and_cancels_repeat() {
        use egui::{Event, Key, Modifiers};
        let mut e = Editor::new();
        let ctx = egui::Context::default();
        let run = |e: &mut Editor, keys: Vec<Key>| {
            let mut events = vec![Event::PointerMoved(Pos2::new(400., 180.))];
            events.extend(keys.into_iter().map(|key| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }));
            ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(920., 700.))),
                    ..Default::default()
                },
                |ui| e.canvas(ui, false),
            )
            .textures_delta
            .clear();
        };
        run(&mut e, vec![]);
        run(&mut e, vec![Key::P, Key::P]);
        run(&mut e, vec![Key::Space]);
        assert_eq!(e.pin.as_ref().unwrap().lead, Some(Point::new(0, mm(2.54))));
        run(&mut e, vec![Key::Tab]);
        assert!(e.paused);
        run(&mut e, vec![Key::Enter]);
        assert_eq!(e.draft.part.symbol.pins.len(), 2);
        e.paused = false;
        run(&mut e, vec![Key::X, Key::Enter]);
        assert_eq!(
            e.draft.part.symbol.pins[2].lead,
            Some(Point::new(0, -mm(2.54)))
        );
        assert_eq!(e.pin.as_ref().unwrap().number, "4");
        run(&mut e, vec![Key::Escape]);
        assert!(e.pin.is_none());
    }
    #[test]
    fn terminal_templates_and_copy_keep_models_independent() {
        let mut e = Editor::new();
        e.prepare_terminal();
        let mut pin = e.pin.take().unwrap();
        assert_eq!(pin.number, "3");
        assert_eq!(increment("A09"), "A10");
        pin.number = "A3".into();
        pin.position = Point::new(0, mm(3.));
        pin.lead = Some(Point::new(0, mm(-2.)));
        e.draft.part.symbol.pins.push(pin);
        e.tab = 1;
        e.prepare_terminal();
        let mut pad = e.pad.take().unwrap();
        assert_eq!(pad.number, "A3");
        assert_eq!(pad.width, e.draft.part.footprint.pads[1].width);
        pad.position = Point::new(0, mm(2.2));
        e.draft.part.footprint.pads.insert(0, pad);
        e.draft.source =
            ".subckt DIV HIGH MID LOW\nR1 HIGH MID 3k\nR2 MID LOW 1k\n.ends DIV".into();
        e.draft.mapping = "1 A3 2".into();
        let original = e.build().unwrap();
        let mut copy = Editor::edit(original.clone());
        copy.make_copy(None);
        let part = copy.build().unwrap();
        assert_ne!(part.symbol.id, original.symbol.id);
        assert_eq!(part.simulation_models(), original.simulation_models());
        assert_eq!(copy.draft.mapping, "1 A3 2");
        copy.draft.mapping = "1 1 2".into();
        assert!(copy.build().is_err());
        copy.draft.source.clear();
        assert!(copy.build().unwrap().simulation_models().is_empty());
    }
    #[test]
    fn symbol_library_hotkeys_and_hidden_selection() {
        use egui::{Event, Key, Modifiers};
        let mut editor = Editor::new();
        let mut symbol = lib::blank().symbol;
        symbol.pins[1].hidden = true;
        symbol.pins[1].position = symbol.pins[0].position;
        symbol.pins[1].hidden_net = Some("VCC".into());
        let mut labels = String::new();
        for pin in &symbol.pins {
            append_pin_label(&mut labels, pin);
        }
        assert_eq!(labels, "1\n2 · hidden");
        let original = symbol.clone();
        let mut view = Some(eda_model::symbol_view::Options {
            hidden: true,
            ..Default::default()
        });
        let ctx = egui::Context::default();
        let mut run = |editor: &mut Editor,
                       keys: Vec<Key>,
                       view: &mut Option<eda_model::symbol_view::Options>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1100., 800.))),
                    events: keys
                        .into_iter()
                        .map(|key| Event::Key {
                            key,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        })
                        .collect(),
                    ..Default::default()
                },
                |ui| {
                    editor.symbol(ui, &mut symbol, view, false);
                },
            )
            .textures_delta
            .clear();
        };
        run(&mut editor, vec![], &mut view);
        editor.selected = 1;
        run(&mut editor, vec![Key::G], &mut view);
        assert_eq!(editor.selected, usize::MAX);
        assert_eq!(view.unwrap().snap_step, 100000);
        editor.all_pins = true;
        editor.selected = 1;
        run(&mut editor, vec![Key::P, Key::P], &mut view);
        assert!(editor.tool == ToolMode::Terminal);
        assert_eq!(editor.selected, 1);
        view.as_mut().unwrap().hidden = false;
        run(&mut editor, vec![Key::Escape], &mut view);
        assert!(editor.tool == ToolMode::Select);
        assert_eq!(editor.selected, usize::MAX);
        assert_eq!(symbol, original);
    }
    #[test]
    fn footprint_panel_fits_library_canvas_with_many_layers() {
        use eda_model::footprint_view::{Layer, Mechanical, Profile, Style};
        let mut editor = Editor::new();
        let mut f = lib::blank().footprint;
        let mut v = Profile::default();
        for i in 1..20 {
            v.mechanical.push(Mechanical {
                role: "Unassigned".into(),
                first: Layer {
                    number: i,
                    name: format!("Mechanical {i}"),
                    style: Style::new([0, 0, 255]),
                },
                bottom: None,
            });
        }
        f.details.view = Some(v);
        let ctx = egui::Context::default();
        for i in 0..4 {
            editor.layers.open = true;
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(1000.);
                    editor.standalone(ui, &mut f, &Default::default());
                    if i > 1 {
                        assert!(ui.min_rect().width() <= 1001., "{:?}", ui.min_rect())
                    }
                },
            )
            .textures_delta
            .clear();
        }
    }

    #[test]
    fn portable_part_reopens_as_an_independent_editable_draft() {
        let mut editor = Editor::new();
        editor
            .draft
            .part
            .symbol
            .import
            .as_mut()
            .unwrap()
            .bodies
            .push(lib::body());
        editor.draft.source = ".subckt RES A B\nR1 A B 1k\n.ends".into();
        editor.draft.mapping = "2 1".into();
        let part = editor.build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("part.edapart");
        std::fs::write(&file, serde_json::to_vec_pretty(&part).unwrap()).unwrap();
        let other = Editor::load(&file).unwrap();
        assert_eq!(other.draft.mapping, "2 1");
        let copy = other.build().unwrap();
        assert_ne!(copy.symbol.id, part.symbol.id);
        assert_eq!(copy.simulation_models(), part.simulation_models());
        assert_eq!(copy.symbol.import.unwrap().bodies, vec![lib::body()]);
    }
}

#[test]
fn s5_wizard_stages_component_model_before_save() -> Result<()> {
    let mut original = lib::blank();
    original.symbol.pins[0].name = "K".into();
    original.symbol.pins[1].name = "A".into();
    let mut editor = Editor::edit(original.clone());
    editor.stage_model(spice::discover("a.mdl", ".model TEST D(IS=1p)")?.remove(0));
    assert!(editor.initial.part.simulation_models().is_empty());
    assert_eq!(editor.draft.mapping, "2 1");
    assert_eq!(editor.tab, 3);
    let saved = editor.build()?;
    assert_eq!(saved.simulation_models()[0].pin_hints["A"], "2");
    assert_eq!(saved.footprint, original.footprint);
    editor.draft = editor.undo.pop().unwrap();
    assert_eq!(editor.build()?, original);
    Ok(())
}
