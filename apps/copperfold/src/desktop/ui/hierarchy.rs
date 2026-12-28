use crate::desktop::surface;
mod compare;
mod editing;
pub(super) mod navigate;
mod placement;
use compare::Comparison;
use eda_engine::hierarchy::Edit;
use placement::Placement;
fn action(edit: Edit) -> Command {
    Command::Hierarchy {
        edit: Box::new(edit),
    }
}
use super::*;
use eda_engine::hierarchy::{ENTRY_PITCH, SYMBOL_WIDTH};
use eda_model::schematic::PortFacing;
use eda_model::schematic::{PortDirection, SheetSymbol, SheetTerminal};

#[derive(Default)]
pub(super) struct HierarchyUi {
    pub(super) references: automatic_refs::References,
    placement: Placement,
    pub(super) navigate: bool,
    suppress_double: bool,
    inline: Option<(SheetTerminal, String, bool)>,
    symbol_draft: Option<(SheetSymbol, String, [String; 4])>,
    numbers: [String; 3],
    pub last_sheet: Option<Tab>,

    terminal: Option<(bool, String)>,
    facing: PortFacing,
    new_name: Option<String>,
    placing: Option<(String, Option<Id>)>,
    choose_instance: Option<(Id, String)>,
    pub(super) compiled: Option<Id>,
    channel_strip: Option<(Id, f32)>,
    channel_cache: Option<(Id, Option<ProjectRevision>, eda_model::Schematic)>,
    comparison: Option<Comparison>,
    sync_placement: Option<SyncPlacement>,
    destination: Option<Id>,
    choose_destination: bool,
    transfer: Option<Transfer>,
    drag: Option<SheetDrag>,
    property: Option<(SheetTerminal, String, PortDirection, PortFacing)>,
}
impl HierarchyUi {
    pub(super) fn panning(&self) -> bool {
        !self.placement.paused && self.gesture()
    }

    pub(super) fn gesture(&self) -> bool {
        self.placement.symbol
            || self.transfer.is_some()
            || self.drag.is_some()
            || self.sync_placement.is_some()
            || self.placing.is_some()
            || self.terminal.is_some()
    }

    pub(super) fn cancel_placement(&mut self) {
        self.inline = None;
        self.symbol_draft = None;
        self.placement = Default::default();
        self.navigate = false;
        self.transfer = None;
        self.drag = None;
        self.sync_placement = None;
        self.choose_destination = false;
        self.property = None;
        self.placing = None;
        self.choose_instance = None;
        self.terminal = None;
    }
}
struct SyncPlacement {
    owner: Id,
    io: PortDirection,
    review: Comparison,
    remaining: Vec<SheetTerminal>,
    revision: Option<ProjectRevision>,
}
struct Transfer {
    source: Id,
    target: Id,
    origin: Tab,
    source_camera: Option<Camera>,
    objects: Vec<Id>,
    block: Result<eda_engine::schematic_selection::Block, SheetSymbol>,
    revision: Option<ProjectRevision>,
}
#[derive(Clone, Copy)]
struct SheetDrag {
    id: Id,
    origin: Point,
    pointer: Point,
    keys: [bool; 3],
    flip: [bool; 2],
    turns: u16,
    length: bool,
    facing: Option<PortFacing>,
    corner: Option<(bool, bool, Point)>,
    revision: Option<ProjectRevision>,
}
impl DesktopApp {
    pub(super) fn sheet_pane_tab(&self) -> Tab {
        self.documents
            .hierarchy
            .last_sheet
            .filter(|t| self.documents.tabs.contains(t))
            .unwrap_or(Tab::Schematic)
    }
    pub(super) fn project_active_sheet(&mut self) {
        if self.tab.is_schematic() {
            self.documents.hierarchy.last_sheet = Some(self.tab);
        }
        if let Some(full) = &self.documents.full_schematic
            && let Some(s) = &mut self.state
        {
            s.schematic = match self.tab {
                Tab::Child(id) => full.document(id).expect("open child"),
                Tab::Schematic => full.document(full.id).expect("root schematic"),
                _ => full.clone(),
            };
        }
    }
    pub(super) fn tab_for_object(&self, id: Id) -> Tab {
        let Some(s) = &self.documents.full_schematic else {
            return Tab::Schematic;
        };
        let sheet = s
            .components
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.sheet_id)
            .or_else(|| {
                s.sheets
                    .iter()
                    .flat_map(|p| &p.buses)
                    .find(|b| b.id == id)
                    .map(|b| b.sheet_id)
            })
            .or_else(|| s.wires.iter().find(|w| w.id == id).map(|w| w.sheet_id))
            .or_else(|| s.labels.iter().find(|l| l.id == id).map(|l| l.sheet_id))
            .or_else(|| s.junctions.iter().find(|j| j.id == id).map(|j| j.sheet_id))
            .or_else(|| {
                s.sheets
                    .iter()
                    .find(|p| {
                        p.id == id
                            || p.directives.iter().any(|d| d.id == id)
                            || p.masks.iter().any(|m| m.id == id)
                            || p.ports.iter().any(|t| t.id == id)
                            || p.symbols
                                .iter()
                                .any(|sym| sym.id == id || sym.entries.iter().any(|t| t.id == id))
                    })
                    .map(|p| p.id)
            });
        sheet
            .and_then(|id| s.sheets.iter().find(|p| p.id == id))
            .and_then(|p| p.file)
            .map_or(Tab::Schematic, |f| Tab::Child(f.0))
    }
    pub(super) fn add_child_button(&mut self, ui: &mut egui::Ui) {
        if self.tab.is_schematic()
            && self.document_id(Tab::Schematic).is_some()
            && ui
                .button((surface::gutter("Schematic"), "Add Child Schematic…"))
                .clicked()
        {
            self.documents.hierarchy.new_name = Some(String::new());
            ui.close();
        }
    }
    pub(super) fn refactor_menu(&mut self, ui: &mut egui::Ui) {
        let Some(full) = &self.documents.full_schematic else {
            return;
        };
        if full.sheets.len() < 2 {
            return;
        }
        ui.menu_button("Refactor", |ui| {
            if ui
                .add_enabled(
                    !self.selection.ids.is_empty(),
                    egui::Button::new("Move Selected Sub-circuit to Different Sheet…"),
                )
                .clicked()
            {
                self.documents.hierarchy.choose_destination = true;
                self.documents.hierarchy.destination = None;
                ui.close();
            }
        });
    }
    fn destination_dialog(&mut self, ctx: &egui::Context) {
        if !self.documents.hierarchy.choose_destination {
            return;
        }
        let (Some(full), Some(state)) = (&self.documents.full_schematic, &self.state) else {
            return;
        };
        let source = state.schematic.sheets[0].id;
        let mut place = None;
        let r = surface::dialog(ctx, "refactor destination").show(ctx, |ui| {
            surface::title(ui, "Choose Destination Document", surface::Size::Form);
            for p in full.sheets.iter().filter(|p| p.id != source) {
                let tab = p.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
                let row = ui.selectable_value(
                    &mut self.documents.hierarchy.destination,
                    Some(p.id),
                    state
                        .manifest
                        .documents
                        .iter()
                        .find(|d| d.id == full.file_id(p))
                        .map_or(p.name.as_str(), |d| d.path.as_str()),
                );
                if row.double_clicked() {
                    place = Some((p.id, tab));
                }
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.documents.hierarchy.destination.is_some(),
                        egui::Button::new("OK"),
                    )
                    .clicked()
                    && let Some(p) = full
                        .sheets
                        .iter()
                        .find(|p| Some(p.id) == self.documents.hierarchy.destination)
                {
                    place = Some((p.id, p.file.map_or(Tab::Schematic, |f| Tab::Child(f.0))));
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if let Some((target, tab)) = place {
            self.documents.hierarchy.choose_destination = false;
            let objects = self.selection.ids.clone();
            let captured = if let [id] = objects.as_slice()
                && let Some(sym) = state.schematic.sheets[0]
                    .symbols
                    .iter()
                    .find(|s| s.id == *id)
            {
                Ok(Err(sym.clone()))
            } else {
                eda_engine::schematic_selection::Block::capture(state, &objects).map(Ok)
            };
            match captured {
                Ok(block) => {
                    let transfer = Transfer {
                        source,
                        target,
                        origin: self.tab,
                        source_camera: self.schematic_camera,
                        objects,
                        block,
                        revision: self.revision,
                    };
                    self.select_tab(tab);
                    self.documents.hierarchy.transfer = Some(transfer);
                    self.status =
                        "Click to place the sub-circuit · Esc returns to the source sheet".into();
                }
                Err(e) => self.status = e.to_string(),
            }
        } else if r.should_close() {
            self.documents.hierarchy.choose_destination = false;
        }
    }
    fn instance_sources(&self) -> Vec<(Id, String, usize, usize)> {
        let Some(full) = &self.documents.full_schematic else {
            return vec![];
        };
        let Some(page) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) else {
            return vec![];
        };
        full.sheets
            .iter()
            .filter(|c| {
                page.symbols.iter().any(|s| s.child == c.id)
                    || (eda_engine::hierarchy::can_link(full, page.id, c.id)
                        && c.file
                            .is_some_and(|(file, _)| !self.documents.pending.contains_key(&file)))
            })
            .map(|c| {
                (
                    c.id,
                    c.file
                        .map(|(id, _)| self.document_name(Tab::Child(id)))
                        .unwrap_or_else(|| c.name.clone()),
                    c.ports.len(),
                    full.instances(c.id).count(),
                )
            })
            .collect()
    }
    pub(super) fn instance_menu(&mut self, ui: &mut egui::Ui) {
        let choices = self.instance_sources();
        if ui
            .add_enabled(
                !choices.is_empty(),
                egui::Button::new("Create Sheet Symbol From Sheet…"),
            )
            .on_disabled_hover_text("Open a parent or save a separate sheet with ports")
            .clicked()
        {
            let (id, name, _, count) = &choices[0];
            self.documents.hierarchy.choose_instance = Some((
                *id,
                format!("{}{}", eda_format::native::SHEET.stem(name), count + 1),
            ));
            ui.close();
        }
    }
    fn instance_dialog(&mut self, ctx: &egui::Context) {
        let Some((mut child, mut name)) = self.documents.hierarchy.choose_instance.take() else {
            return;
        };
        let choices = self.instance_sources();
        let mut place = false;
        let popup = surface::dialog(ctx, "sheet instance").show(ctx, |ui| {
            surface::title(ui, "Choose Document to Place", surface::Size::Form);
            for (id, title, ports, count) in &choices {
                if ui
                    .selectable_value(
                        &mut child,
                        *id,
                        format!(
                            "{title} · {ports} ports · {}",
                            if *count == 0 {
                                "First link"
                            } else {
                                "Another channel"
                            }
                        ),
                    )
                    .changed()
                {
                    name = format!("{}{}", eda_format::native::SHEET.stem(title), count + 1);
                }
            }
            let first = choices.iter().any(|c| c.0 == child && c.3 == 0);
            if first {
                ui.label("First link · keeps the source designator and contents");
            } else {
                ui.label("Designator");
                ui.text_edit_singleline(&mut name);
            }
            let error = self
                .documents
                .full_schematic
                .as_ref()
                .filter(|_| !first)
                .and_then(|s| s.channel_designator_error(&name));
            if let Some(message) = error {
                ui.label(message);
            }
            ui.horizontal(|ui| {
                place = ui
                    .add_enabled(
                        error.is_none() && choices.iter().any(|choice| choice.0 == child),
                        egui::Button::new("Place Sheet Symbol"),
                    )
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if place {
            self.reset_editor_interaction();
            self.tool = Tool::Select;
            let title = if choices.iter().any(|c| c.0 == child && c.3 == 0) {
                String::new()
            } else {
                name
            };
            self.documents.hierarchy.placing = Some((title, Some(child)));
            self.status =
                "Click to place the sheet symbol with matching sheet entries · Esc cancels".into();
        } else if !popup.should_close() {
            self.documents.hierarchy.choose_instance = Some((child, name));
        }
    }

    fn switch_channel(&mut self, selected: Option<Id>) {
        self.reset_editor_interaction();
        self.selection.replace(None);
        self.tool = Tool::Select;
        self.set_hierarchy_channel(selected);
        self.show_trace();
        self.status = if selected.is_some() {
            "Compiled channel is read only · Select Editor to change all channels"
        } else {
            "Editor · editing the shared source"
        }
        .into();
    }

    pub(super) fn channel_tabs(&mut self, ui: &mut egui::Ui) -> Option<eda_model::Schematic> {
        let page = self.state.as_ref()?.schematic.sheets.first()?;
        let full = self.documents.full_schematic.as_ref()?;
        let choices = if full.repeated(page.id) {
            eda_engine::channels::views(full, page.id)
        } else {
            Vec::new()
        };
        let old = self.documents.hierarchy.compiled;
        let mut selected = old.filter(|id| choices.iter().any(|c| c.0 == *id));
        if old != selected {
            self.switch_channel(None);
            self.status = "Compiled channel no longer available · returned to Editor".into();
        }
        if choices.is_empty() {
            self.documents.hierarchy.channel_strip = None;
            return None;
        }
        if ui.rect_contains_pointer(ui.available_rect_before_wrap())
            && !ui.ctx().egui_wants_keyboard_input()
            && !self.snapshot_busy()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            ui.input_mut(|i| {
                i.events.retain(|event| {
                    if let egui::Event::MouseWheel {
                        delta, modifiers, ..
                    } = event
                        && modifiers.ctrl
                        && modifiers.shift
                        && !modifiers.alt
                        && *delta != Vec2::ZERO
                    {
                        let n = choices.len();
                        let forward = if delta.y != 0. {
                            delta.y < 0.
                        } else {
                            delta.x < 0.
                        };
                        let index = choices.iter().position(|c| Some(c.0) == selected).map_or(
                            if forward { 0 } else { n - 1 },
                            |j| {
                                if forward {
                                    (j + 1) % n
                                } else {
                                    (j + n - 1) % n
                                }
                            },
                        );
                        selected = Some(choices[index].0);
                        return false;
                    }
                    true
                })
            });
        }
        egui::Panel::bottom("compiled channels")
            .resizable(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut selected, None, "Editor")
                        .on_hover_text("Edit the shared source for every channel");
                    let width = ui.available_width();
                    let strip = &mut self.documents.hierarchy.channel_strip;
                    let current = selected.map(|id| (id, width));
                    // Reveal on navigation or resize without fighting manual scrolling.
                    let reveal = current != *strip;
                    *strip = current;
                    egui::ScrollArea::horizontal()
                        .max_width(if selected.is_some() {
                            (width - 78.).max(40.)
                        } else {
                            width
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (id, name) in &choices {
                                    let row = ui
                                        .selectable_value(&mut selected, Some(*id), name)
                                        .on_hover_text("Compiled physical channel");
                                    if selected == Some(*id) && reveal {
                                        row.scroll_to_me_animation(
                                            None,
                                            egui::style::ScrollAnimation::none(),
                                        );
                                    }
                                }
                            });
                        });
                    if selected.is_some() {
                        ui.label("Read only")
                            .on_hover_text("Use Editor to edit the shared source");
                    }
                });
            });
        if selected != self.documents.hierarchy.compiled {
            self.switch_channel(selected);
        }
        let id = selected?;
        if let Some((old, revision, view)) = &self.documents.hierarchy.channel_cache
            && *old == id
            && *revision == self.revision
        {
            return Some(view.clone());
        }
        let mut state = self.state.clone()?;
        state.schematic = self.documents.full_schematic.clone()?;
        let view = eda_engine::channels::display_channel(&state, id)?;
        self.documents.hierarchy.channel_cache = Some((id, self.revision, view.clone()));
        Some(view)
    }

    pub(super) fn hierarchy_menu(&mut self, ui: &mut egui::Ui) {
        if self.tab.is_schematic() {
            self.instance_menu(ui);
            self.symbol_actions(ui, None);
        }
        if !self.tab.is_schematic() {
            return;
        }
        if let Some(current) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) {
            let jumps = self.sheet_jumps(current.id, None);
            if !jumps.is_empty() && ui.button("Open Parent Sheet").clicked() {
                self.choose_jump(jumps);
                ui.close();
            }
        }
        if ui.button("Synchronize Sheet Entries and Ports…").clicked() {
            self.documents.hierarchy.comparison = Some(Comparison {
                filter: true,
                ..Default::default()
            });
            ui.close();
        }
    }
    pub(super) fn terminal_menu(&mut self, ui: &mut egui::Ui) {
        let Some(page) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) else {
            return;
        };
        let has_symbols = !page.symbols.is_empty();
        let flat = self
            .state
            .as_ref()
            .is_some_and(|s| s.manifest.automatic_root().is_some())
            && self
                .documents
                .full_schematic
                .as_ref()
                .is_some_and(|s| s.sheets.iter().all(|p| p.symbols.is_empty()));
        if ui
            .add_enabled(flat, egui::Button::new("Off Sheet Connector"))
            .on_disabled_hover_text("Requires a flat Automatic project without sheet symbols")
            .clicked()
        {
            self.start_interface(0);
            self.documents.hierarchy.placement.off_sheet = true;
            self.status = "Click or Enter to place · Tab for Properties · Space rotates · X/Y mirrors · Esc cancels".into();
            ui.close();
            return;
        }
        if ui.button("Sheet Symbol").clicked() {
            self.start_interface(2);
            ui.close();
            return;
        }
        for (entry, label, available) in [(true, "Sheet Entry", has_symbols), (false, "Port", true)]
        {
            if available && ui.button(label).clicked() {
                self.start_interface(usize::from(entry));
                ui.close();
            }
        }
    }

    pub(super) fn hierarchy_dialog(&mut self, ctx: &egui::Context) {
        self.reference_jump_dialog(ctx);
        self.instance_dialog(ctx);
        self.destination_dialog(ctx);
        self.interface_dialog(ctx);
        if let Some(mut name) = self.documents.hierarchy.new_name.take() {
            let mut place = false;
            let r = surface::dialog(ctx, "new child document").show(ctx, |ui| {
                surface::title(ui, "Add Child Schematic", surface::Size::Form);
                ui.label("Document name");
                ui.text_edit_singleline(&mut name);
                ui.horizontal(|ui| {
                    place = ui
                        .add_enabled(
                            !name.trim().is_empty(),
                            egui::Button::new("Place Sheet Symbol"),
                        )
                        .clicked();
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                });
            });
            if place {
                self.reset_editor_interaction();
                self.documents.hierarchy.placing = Some((name, None));
                self.status =
                    "Click the parent schematic to place the sheet symbol · Esc cancels".into();
            } else if !r.should_close() {
                self.documents.hierarchy.new_name = Some(name);
            }
        }
        self.compare_dialog(ctx);
    }
    pub(super) fn hierarchy_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        state: &ProjectState,
    ) -> bool {
        let Some(sheet) = state.schematic.sheets.first() else {
            return false;
        };
        let painter = ui.painter_at(view.rect);
        if self.documents.hierarchy.placement.symbol
            || self.documents.hierarchy.transfer.is_some()
            || self.documents.hierarchy.terminal.is_some()
            || self.documents.hierarchy.drag.is_some()
            || self.documents.hierarchy.placing.is_some()
        {
            painter.rect_filled(view.rect, 0., Color32::from_rgb(188, 196, 201));
        }
        if let Some(t) = self.documents.hierarchy.transfer.take() {
            if t.revision != self.revision
                || response.secondary_clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.select_tab(t.origin);
                self.schematic_camera = t.source_camera;
                self.selection.ids = t.objects;
                self.status = "Sub-circuit placement canceled".into();
            } else {
                let mut preview = state.clone();
                if let Some(cursor) = response.hover_pos() {
                    let destination = view.native(cursor, self.grid);
                    if let Err(sym) = &t.block
                        && let Ok(ghost) = eda_engine::hierarchy::relocate_symbol(sym, destination)
                    {
                        preview.schematic.sheets[0].symbols.push(ghost);
                    }
                    if let Ok(mut block) = t.block.clone()
                        && let Some(anchor) = block.anchor()
                        && block
                            .transform(
                                eda_engine::schematic_selection::Transform {
                                    anchor,
                                    destination,
                                    rotation: 0,
                                },
                                state,
                            )
                            .is_ok()
                    {
                        preview.schematic.components.extend(block.components);
                        preview.schematic.labels.extend(block.labels);
                        preview.schematic.junctions.extend(block.junctions);
                        preview.schematic.wires.extend(block.wires);
                    }
                    if (response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        && self.execute_result(Command::RefactorToSheet {
                            source: t.source,
                            target: t.target,
                            objects: t.objects.clone(),
                            position: coordinate(destination),
                        })
                    {
                        self.selection.ids = t.objects;
                        self.status = "Sub-circuit placed · board connectivity preserved".into();
                        return true;
                    }
                }
                self.paint_sheet(&ui.painter_at(view.rect), &preview, view, &self.selection);
                self.documents.hierarchy.transfer = Some(t);
            }
            return true;
        }
        if self.documents.hierarchy.terminal.is_some() || self.documents.hierarchy.placement.symbol
        {
            self.interface_canvas(ui, response, view, state);
            return true;
        }
        if let Some((name, child)) = self.documents.hierarchy.placing.clone() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) || response.secondary_clicked() {
                self.documents.hierarchy.placing = None;
                self.status = "Sheet placement canceled".into();
            } else if let Some(cursor) = response.hover_pos() {
                let position = view.native(cursor, self.grid);
                if response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.documents.hierarchy.placing = None;
                    if let Some(child) = child {
                        if name.is_empty() {
                            self.execute(action(Edit::Link {
                                parent: sheet.id,
                                child,
                                at: position,
                            }));
                            return true;
                        }
                        if self.execute_result(Command::PlaceSheetInstance {
                            parent: sheet.id,
                            child,
                            name: name.clone(),
                            position: coordinate(position),
                        }) {
                            self.status = format!(
                                "Placed {name} · Open the child sheet to inspect compiled channels"
                            );
                        }
                        return true;
                    }
                    if self.child_filename_available(&name) {
                        self.create_sheet(Some((sheet.id, name, position)));
                    } else {
                        self.documents.hierarchy.new_name = Some(name);
                    }
                } else {
                    let painter = ui.painter_at(view.rect);
                    self.paint_sheet(&painter, state, view, &self.selection);
                    let count = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .and_then(|s| s.sheets.iter().find(|p| Some(p.id) == child))
                        .map_or(0, |p| p.ports.len());
                    let rect = sheet_symbol_rect(view, position, count);
                    painter.text(
                        rect.left_top(),
                        egui::Align2::LEFT_BOTTOM,
                        &name,
                        egui::FontId::proportional(13.),
                        Color32::DARK_GREEN,
                    );
                    painter.rect_stroke(
                        rect,
                        0.,
                        Stroke::new(2., Color32::DARK_GREEN),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            return true;
        }
        (self.sch_filter.interfaces || self.sch_filter.ports)
            && self.sheet_drag_canvas(ui, response, view, state)
    }
    fn end_terminal_placement(&mut self) {
        self.documents.hierarchy.terminal = None;
        self.documents.hierarchy.placement = Default::default();
        if let Some(pending) = self.documents.hierarchy.sync_placement.take() {
            self.documents.hierarchy.comparison = Some(pending.review);
        }
    }
    pub(super) fn draw_sheet_interfaces(
        &self,
        p: &egui::Painter,
        state: &ProjectState,
        view: &View,
    ) {
        let Some(sheet) = state.schematic.sheets.first() else {
            return;
        };
        let mut anchors = vec![];
        let ink = Color32::from_rgb(45, 74, 39);
        let font = egui::FontId::proportional((view.camera.scale * 1.9).clamp(8., 19.));
        for sym in &sheet.symbols {
            let rect = symbol_rect(view, sym);
            p.rect_filled(rect, 0., Color32::from_rgb(205, 224, 176));
            p.rect_stroke(rect, 0., Stroke::new(1.5, ink), egui::StrokeKind::Inside);
            let child = self
                .documents
                .full_schematic
                .as_ref()
                .and_then(|s| s.sheets.iter().find(|c| c.id == sym.child));
            let name = child.map_or("Sheet", |c| c.name.as_str());
            p.text(
                rect.left_top(),
                egui::Align2::LEFT_BOTTOM,
                sym.channel.as_deref().unwrap_or(name),
                font.clone(),
                ink,
            );
            {
                p.text(
                    rect.left_bottom(),
                    egui::Align2::LEFT_TOP,
                    child
                        .and_then(|c| c.file)
                        .map(|f| self.document_name(Tab::Child(f.0)))
                        .unwrap_or_default(),
                    font.clone(),
                    ink,
                );
            }
            if self.selection.single() == Some(sym.id) {
                for at in [
                    rect.left_top(),
                    rect.left_bottom(),
                    rect.right_top(),
                    rect.right_bottom(),
                ] {
                    p.rect_filled(
                        Rect::from_center_size(at, Vec2::splat(6.)),
                        0.,
                        Color32::DARK_BLUE,
                    );
                }
            }
            for (t, text, bounds) in entry_labels(
                p,
                view,
                sym,
                self.preferences.wiring.entry_direction,
                state.manifest.exact_names(),
                |id| self.terminal_ink(id).unwrap_or(ink),
            ) {
                let at = view.screen(t.position);
                let ink = self.terminal_ink(t.id).unwrap_or(ink);
                if eda_engine::bus::Harness::fields(&t.name).is_some() {
                    p.rect_filled(bounds.expand(1.), 2., buses::FILL);
                    p.circle_filled(at, 4.5, buses::INK);
                }
                p.circle_filled(
                    at,
                    if self.selection.contains(t.id) {
                        4.
                    } else {
                        2.5
                    },
                    ink,
                );
                text.paint(p, bounds.min, 0.);
                anchors.push((t.id, bounds));
            }
        }
        for t in &sheet.ports {
            anchors.push((t.id, port_rect(p, view, state, t)));
            paint_port(
                p,
                view,
                state,
                t,
                self.selection.contains(t.id),
                self.terminal_ink(t.id),
            );
        }
        if !eda_engine::cross_references::Settings::read(&state.manifest).automatic {
            return;
        }
        let rect = |r: Rect| [r.left(), r.top(), r.right(), r.bottom()].map(f64::from);
        let mut used: Vec<_> = anchors.iter().map(|(_, r)| rect(*r)).collect();
        for c in state
            .schematic
            .components
            .iter()
            .filter(|c| c.sheet_id == sheet.id)
        {
            used.push(rect(Rect::from_center_size(
                view.screen(c.position),
                Vec2::new(12., 14.) * view.camera.scale,
            )));
        }
        let bounds = rect(Rect::from_two_pos(
            view.screen(Point::default()),
            view.screen(Point::new(sheet.width, sheet.height)),
        ));
        let size = (view.camera.scale
            * 1.75
            * f32::from(sheet.page.appearance.font_percent.unwrap_or(100))
            / 100.)
            .clamp(8., 21.);
        let color = Color32::from_rgb(0, 51, 189);
        for (id, r) in anchors {
            let Some(text) = self.reference_text(sheet.id, id) else {
                continue;
            };
            let galley = p.layout(
                text,
                egui::FontId::proportional(size),
                color,
                (size * 26.).max(100.),
            );
            let [x, y] = eda_engine::cross_references::place(
                bounds,
                rect(r),
                &mut used,
                [galley.size().x.into(), galley.size().y.into()],
                (size * 0.45).into(),
            );
            let pos = Pos2::new(x as f32, y as f32);
            let label = Rect::from_min_size(pos, galley.size());
            if !label.y_range().contains(r.center().y) {
                let start = r.clamp(label.center());
                p.line_segment([start, label.clamp(start)], Stroke::new(0.6, color));
            }
            p.galley(pos, galley, color);
        }
    }

    fn terminal_ink(&self, id: Id) -> Option<Color32> {
        if self.preferences.hide_sheet_colors {
            return None;
        }
        let id = self
            .color_channel()
            .map_or(id, |c| eda_engine::channels::scoped(c, id));
        self.colors.wires.get(&id).copied().map(rgb)
    }
    pub(super) fn port_keys(&mut self, ui: &egui::Ui) -> bool {
        if !self.tab.is_schematic()
            || ui.ctx().egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ui.ctx())
            || self.tool != Tool::Select
        {
            return false;
        }
        if self.documents.hierarchy.gesture() || self.documents.hierarchy.navigate {
            return true;
        }
        // X opens Deselect for inspected ports. Never attempt a flip in a
        // read-only occurrence, even after Shift+C has cleared highlighting.
        if self.documents.hierarchy.compiled.is_some()
            || self.navigation_highlighted() && ui.input(|i| i.key_pressed(egui::Key::X))
        {
            return false;
        }
        let Some(state) = &self.state else {
            return false;
        };
        let Some(t) = state.schematic.sheets.first().and_then(|s| {
            s.ports
                .iter()
                .find(|p| Some(p.id) == self.selection.single())
        }) else {
            return false;
        };
        if let Some(facing) = face_key(ui, resolve(state, t)) {
            self.execute(Command::EditSheetTerminal {
                terminal: t.id,
                name: t.name.clone(),
                io: t.io,
                facing: Some(facing),
            });
            return true;
        }
        false
    }
}

fn face_key(ui: &egui::Ui, dir: PortFacing) -> Option<PortFacing> {
    use PortFacing::*;
    use egui::Key;
    ui.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return None;
        }
        if i.key_pressed(Key::Space) {
            Some(dir.rotated(if i.modifiers.shift { 90 } else { 270 }))
        } else if (i.key_pressed(Key::X) && matches!(dir, Left | Right))
            || (i.key_pressed(Key::Y) && matches!(dir, Up | Down))
        {
            Some(dir.rotated(180))
        } else {
            None
        }
    })
}

fn resolve(state: &ProjectState, t: &SheetTerminal) -> PortFacing {
    eda_engine::hierarchy::port_facing(state, state.schematic.sheets[0].id, t)
}

fn port_text(
    p: &egui::Painter,
    state: &ProjectState,
    t: &SheetTerminal,
    scale: f32,
    ink: Color32,
) -> SheetText {
    let percent = state.schematic.sheets[0]
        .page
        .appearance
        .font_percent
        .unwrap_or(100);
    SheetText::signal(
        p,
        &placement::caption(t),
        scale * 1.9 * f32::from(percent) / 100.,
        ink,
        state.manifest.exact_names(),
    )
}

struct PortLayout {
    caption: Rect,
    bounds: Rect,
    handle: Pos2,
    points: Vec<Pos2>,
}
fn layout(at: Pos2, dir: PortFacing, size: Vec2, scale: f32, length: Option<i64>) -> PortLayout {
    use PortFacing::*;
    let along = match dir {
        Left => Vec2::X,
        Up => Vec2::Y,
        Down => -Vec2::Y,
        _ => -Vec2::X,
    };
    let side = along.rot90() * (size.y * 0.5 + 0.32 * scale);
    let width = length.map_or(size.x + 2.5 * scale, |n| n as f32 * 0.00000254 * scale);
    let a = at + along * (1.25 * scale).min(width * 0.5);
    let b = at + along * width;
    let caption = Rect::from_two_pos(a - side, b + side);
    // A fixed-length port can have a caption wider than its body.
    let visible = if matches!(dir, PortFacing::Up | PortFacing::Down) {
        Vec2::new(size.y, size.x)
    } else {
        size
    };
    let bounds = caption
        .union(Rect::from_center_size(caption.center(), visible))
        .union(Rect::from_two_pos(at, b));
    PortLayout {
        caption,
        bounds,
        handle: b,
        points: vec![at, a - side, b - side, b + side, a + side],
    }
}
fn port_layout(
    p: &egui::Painter,
    view: &View,
    state: &ProjectState,
    t: &SheetTerminal,
) -> PortLayout {
    let scale = view.camera.scale;
    let size = port_text(p, state, t, scale, Color32::BLACK).size;
    layout(
        view.screen(t.position),
        resolve(state, t),
        size,
        scale,
        t.length,
    )
}
pub(super) fn port_rect(
    p: &egui::Painter,
    view: &View,
    state: &ProjectState,
    t: &SheetTerminal,
) -> Rect {
    port_layout(p, view, state, t).bounds
}
fn paint_port(
    p: &egui::Painter,
    view: &View,
    state: &ProjectState,
    t: &SheetTerminal,
    selected: bool,
    tint: Option<Color32>,
) {
    let scale = view.camera.scale;
    let ink = tint.unwrap_or(Color32::from_rgb(45, 74, 39));
    let text = port_text(p, state, t, scale, ink);
    let dir = resolve(state, t);
    let at = view.screen(t.position);
    let PortLayout {
        caption: r,
        points,
        handle,
        ..
    } = layout(at, dir, text.size, scale, t.length);
    p.add(egui::Shape::convex_polygon(
        points,
        if eda_engine::bus::Harness::fields(&t.name).is_some() {
            buses::FILL
        } else {
            Color32::from_rgb(255, 223, 148)
        },
        Stroke::new((scale * 0.14).max(0.65), ink),
    ));
    if selected {
        p.rect_stroke(
            r.expand(2.),
            0.,
            Stroke::new(1., Color32::DARK_BLUE),
            egui::StrokeKind::Outside,
        );
        p.circle_filled(at, 3., Color32::DARK_BLUE);
        p.rect_filled(
            Rect::from_center_size(handle, Vec2::splat(6.)),
            0.,
            Color32::DARK_BLUE,
        );
    }
    let angle = if matches!(dir, PortFacing::Up | PortFacing::Down) {
        -std::f32::consts::FRAC_PI_2
    } else {
        0.
    };
    let origin = r.center() - egui::emath::Rot2::from_angle(angle) * text.size * 0.5;
    text.paint(p, origin, angle);
}

pub(super) fn symbol_rect(view: &View, s: &SheetSymbol) -> Rect {
    let d = s.dimensions();
    Rect::from_two_pos(
        view.screen(s.position),
        view.screen(Point::new(
            s.position.x.saturating_add(d.x),
            s.position.y.saturating_add(d.y),
        )),
    )
}
// Lay out the whole symbol in spatial order. Paint, editing and context
// menus use the same measured captions, even after a drag changes entry order.
pub(super) fn entry_labels<'a>(
    p: &egui::Painter,
    view: &View,
    sym: &'a SheetSymbol,
    direction: bool,
    exact: bool,
    ink: impl Fn(Id) -> Color32,
) -> Vec<(&'a SheetTerminal, SheetText, Rect)> {
    let rect = symbol_rect(view, sym);
    let mut entries: Vec<_> = sym.entries.iter().collect();
    entries.sort_by_key(|t| (t.position.y, t.position.x));
    let mut labels: Vec<(&SheetTerminal, SheetText, Rect)> = Vec::with_capacity(entries.len());
    for t in entries {
        let caption = placement::entry_caption(t, direction);
        let text = SheetText::signal(p, &caption, view.camera.scale * 1.9, ink(t.id), exact);
        let mut bounds = entry_bounds(rect, view.screen(t.position), text.size);
        let clear = |r: Rect| {
            !labels
                .iter()
                .any(|(_, _, prior)| prior.expand(1.).intersects(r))
        };
        if !clear(bounds) {
            // Stagger crowded captions inward first, keeping the anchor's column.
            // If every row is occupied, extend horizontally clear of the last label.
            let step = text.size.y + 2.;
            let sign = if bounds.center().y <= rect.center().y {
                1.
            } else {
                -1.
            };
            bounds = (1..=labels.len())
                .flat_map(|i| [sign * i as f32, -sign * i as f32])
                .map(|row| bounds.translate(Vec2::new(0., step * row)))
                .find(|r| {
                    r.top() >= rect.top() + 1. && r.bottom() <= rect.bottom() - 1. && clear(*r)
                })
                .unwrap_or_else(|| {
                    let right = labels
                        .iter()
                        .filter(|(_, _, prior)| {
                            prior.bottom() + 1. >= bounds.top()
                                && prior.top() - 1. <= bounds.bottom()
                        })
                        .map(|(_, _, r)| r.right())
                        .fold(bounds.left(), f32::max);
                    bounds.translate(Vec2::new(right + 2. - bounds.left(), 0.))
                });
        }
        labels.push((t, text, bounds));
    }
    labels
}
fn entry_bounds(r: Rect, at: Pos2, size: Vec2) -> Rect {
    let (offset, align) = if (at.x - r.left()).abs() < 1. {
        (Vec2::new(3., 0.), egui::Align2::LEFT_CENTER)
    } else if (at.x - r.right()).abs() < 1. {
        (Vec2::new(-3., 0.), egui::Align2::RIGHT_CENTER)
    } else if (at.y - r.top()).abs() < 1. {
        (Vec2::new(0., 3.), egui::Align2::CENTER_TOP)
    } else {
        (Vec2::new(0., -3.), egui::Align2::CENTER_BOTTOM)
    };
    // Keep corner entries clear of the designator above and filename below.
    let mut origin = align.anchor_size(at + offset, size).min;
    let margin = 3.0_f32.min(((r.height() - size.y) * 0.5).max(0.));
    origin.y = origin.y.clamp(
        r.top() + margin,
        (r.bottom() - margin - size.y).max(r.top() + margin),
    );
    Rect::from_min_size(origin, size)
}

#[test]
fn wire_entry_corner_caption_clears_external_sheet_text() {
    let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(150., 90.));
    for at in [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ] {
        let caption = entry_bounds(r, at, Vec2::new(64., 18.));
        assert!(caption.top() > r.top() && caption.bottom() < r.bottom());
    }
}
fn sheet_symbol_rect(view: &View, at: Point, count: usize) -> Rect {
    Rect::from_two_pos(
        view.screen(at),
        view.screen(Point::new(
            at.x.saturating_add(SYMBOL_WIDTH),
            at.y.saturating_add((count as i64 + 2) * ENTRY_PITCH),
        )),
    )
}

#[test]
fn wire_entry_adjacent_top_captions_after_left_expansion() {
    let at = |x: f32| Point::new((x * NATIVE_PER_MM) as i64, (130. * NATIVE_PER_MM) as i64);
    let sym = SheetSymbol {
        id: Id::new_v4(),
        child: Id::new_v4(),
        channel: None,
        annotations: Default::default(),
        position: at(46.),
        size: Some(Point::new(8_000_000 + at(55.).x - at(46.).x, 4_000_000)),
        entries: [("LEFT2", 54.), ("LEFT1", 46.)]
            .into_iter()
            .map(|(name, x)| SheetTerminal {
                off_sheet: false,
                hidden_reference: false,
                id: Id::new_v4(),
                name: name.into(),
                io: PortDirection::Input,
                position: at(x),
                length: None,
                facing: PortFacing::Auto,
            })
            .collect(),
    };
    let ctx = egui::Context::default();
    ctx.run_ui(Default::default(), |ui| {
        for scale in [4., 16., 50.] {
            let view = View {
                pcb_origin: None,
                rect: ui.max_rect(),
                camera: Camera {
                    scale,
                    vertical: 1.,
                    center: Vec2::new(55., 130.),
                },
            };
            for show in [true, false] {
                let labels =
                    entry_labels(ui.painter(), &view, &sym, show, false, |_| Color32::BLACK);
                assert_eq!(labels.len(), 2);
                assert!(!labels[0].2.intersects(labels[1].2));
                for (t, _, rect) in labels {
                    assert!(rect.top() > symbol_rect(&view, &sym).top());
                    assert_eq!(
                        navigate::entry_hit(ui.painter(), &view, &sym, rect.center(), show, false),
                        Some(t)
                    );
                }
            }
        }
    })
    .textures_delta
    .clear();
}

#[test]
fn port_handle_is_on_back_edge_at_any_scale_even_with_overflow() {
    use PortFacing::*;
    let tip = Pos2::new(20., 40.);
    for scale in [2., 64.] {
        for (dir, axis) in [
            (Left, Vec2::X),
            (Right, -Vec2::X),
            (Up, Vec2::Y),
            (Down, -Vec2::Y),
        ] {
            for length in [500_000, 5_000_000] {
                let port = layout(tip, dir, Vec2::new(40., 2.) * scale, scale, Some(length));
                assert!(port.bounds.contains(tip));
                assert!(port.bounds.contains(port.handle));
                assert!(
                    port.handle
                        .distance(tip + axis * (length as f32 * 0.00000254 * scale))
                        < 0.001
                );
                assert!(
                    port.bounds
                        .contains(port.caption.center() + axis * (19.99 * scale))
                );
            }
        }
    }
}

#[test]
fn port_drag_keeps_both_space_directions_until_drop() {
    use egui::{Event, Key, Modifiers, PointerButton};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("port.edaproj");
    let mut s = eda_engine::fixture::empty_project("port");
    let id = Id::new_v4();
    let position = Point::new(20_000_000, 20_000_000);
    s.schematic.sheets[0].ports.push(SheetTerminal {
        off_sheet: false,
        hidden_reference: false,
        id,
        position,
        name: "IO_OUT".into(),
        length: None,
        io: PortDirection::Output,
        facing: PortFacing::Auto,
    });
    eda_format::project_io::save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Schematic);
    app.selection.replace(Some(id));
    app.schematic_camera = Some(Camera {
        vertical: 1.,
        center: Vec2::splat(position.x as f32 / NATIVE_PER_MM),
        scale: 10.,
    });
    let ctx = egui::Context::default();
    let frame = |app: &mut DesktopApp, modifiers, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                events: std::iter::once(Event::ModifiersChanged(modifiers))
                    .chain(events)
                    .collect(),
                ..Default::default()
            },
            |ui| {
                app.editor_keys(ui);
                app.editor(ui);
            },
        )
        .textures_delta
        .clear();
    };
    let press = Pos2::new(460., 400.);
    let dest = press + Vec2::new(60., 50.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, Modifiers::NONE, vec![Event::PointerMoved(press)]);
    frame(&mut app, Modifiers::NONE, vec![button(press, true)]);
    frame(&mut app, Modifiers::NONE, vec![Event::PointerMoved(dest)]);
    for (modifiers, facing) in [
        (Modifiers::NONE, PortFacing::Up),
        (Modifiers::SHIFT, PortFacing::Right),
    ] {
        for pressed in [true, false] {
            frame(
                &mut app,
                modifiers,
                vec![Event::Key {
                    key: Key::Space,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }],
            );
            assert_eq!(app.documents.hierarchy.drag.unwrap().facing, Some(facing));
        }
    }
    frame(&mut app, Modifiers::NONE, vec![button(dest, false)]);
    let t = &app.state.as_ref().unwrap().schematic.sheets[0].ports[0];
    assert_eq!(t.facing, PortFacing::Right);
    assert_ne!(t.position, position);
}

#[cfg(test)]
#[path = "../../../../../crates/eda-engine/tests/support/controller.rs"]
pub(super) mod controller;

#[test]
fn nested_review_tracks_only_unmatched_symbols_and_preserves_local_scope() {
    let mut full = controller::build().schematic;
    let leaf = full.sheets.iter_mut().find(|p| p.name == "IO").unwrap();
    let child = leaf.id;
    leaf.ports
        .iter_mut()
        .find(|t| t.named("IO_OUT"))
        .unwrap()
        .name = "TEST_OUT".into();
    let mut review = Comparison {
        filter: true,
        ..Default::default()
    };
    let targets = |review: &mut Comparison, full: &eda_model::Schematic| {
        review
            .targets(full)
            .into_iter()
            .map(|(_, s, _)| s.id)
            .collect::<Vec<_>>()
    };
    let symbols = full.instances(child).map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(targets(&mut review, &full), symbols);
    assert_eq!(review.instance, Some(symbols[0]));
    review.instance = Some(symbols[2]);
    targets(&mut review, &full);
    assert_eq!(review.instance, Some(symbols[2]));
    for id in [symbols[2], symbols[0], symbols[1], symbols[3]] {
        let symbol = full
            .sheets
            .iter_mut()
            .flat_map(|p| &mut p.symbols)
            .find(|s| s.id == id)
            .unwrap();
        symbol
            .entries
            .iter_mut()
            .find(|t| t.named("IO_OUT"))
            .unwrap()
            .name = "TEST_OUT".into();
        let remaining = targets(&mut review, &full);
        assert_eq!(review.instance, remaining.first().copied());
    }
    assert!(review.instance.is_none());
    review.filter = false;
    assert_eq!(targets(&mut review, &full).len(), 7);
    review.instance = Some(symbols[3]);
    review.focused = true;
    assert_eq!(targets(&mut review, &full), [symbols[3]]);
    full.sheets
        .iter_mut()
        .for_each(|p| p.symbols.retain(|s| s.id != symbols[3]));
    assert!(targets(&mut review, &full).is_empty());
}

#[test]
fn nested_tabs_reveal_selection_on_resize_and_jump_then_drop_missing_channel() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("controller.edaproj");
    let state = controller::build();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let leaf = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "IO")
        .unwrap();
    let port = leaf.ports.iter().find(|p| p.named("IO_OUT")).unwrap();
    app.select_tab(app.tab_for_object(port.id));
    let tabs = eda_engine::channels::views(&state.schematic, leaf.id);
    let ctx = egui::Context::default();
    surface::install(&ctx);
    for (width, index) in [(1100., 7), (390., 7), (390., 0), (390., 7)] {
        let (id, name) = &tabs[index];
        app.sch_nets.page = Some(leaf.id);
        app.switch_channel(Some(*id));
        assert_eq!(app.sch_nets.channel, Some(*id));
        let mut visible = Vec::new();
        for _ in 0..4 {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 500.));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    app.channel_tabs(ui);
                },
            );
            output.textures_delta.clear();
            visible.clear();
            for shape in output.shapes {
                if let egui::Shape::Text(t) = shape.shape
                    && shape
                        .clip_rect
                        .intersect(screen)
                        .contains_rect(Rect::from_min_size(t.pos, t.galley.size()))
                {
                    visible.push(t.galley.text().to_string());
                }
            }
        }
        for text in ["Editor", "Read only", name] {
            assert!(
                visible.iter().any(|t| t == text),
                "{text} missing at {width}: {visible:?}"
            );
        }
        app.jump_interface(port.id);
        let parent = app.documents.hierarchy.compiled.unwrap();
        let bank = state
            .schematic
            .sheets
            .iter()
            .find(|p| p.name == "Bank")
            .unwrap();
        assert_eq!(
            eda_engine::channels::views(&state.schematic, bank.id)[index / 4].0,
            parent
        );
        assert_eq!(app.sch_nets.page, Some(bank.id));
        assert_eq!(app.sch_nets.channel, Some(parent));
        app.jump_interface(app.selection.single().unwrap());
        assert_eq!(app.documents.hierarchy.compiled, Some(*id));
        assert_eq!(app.sch_nets.page, Some(leaf.id));
        assert_eq!(app.sch_nets.channel, Some(*id));
    }
    app.documents.hierarchy.compiled = Some(Id::new_v4());
    ctx.run_ui(Default::default(), |ui| {
        assert!(app.channel_tabs(ui).is_none());
    })
    .textures_delta
    .clear();
    assert!(app.documents.hierarchy.compiled.is_none());
    assert!(app.status.contains("returned to Editor"));
}
