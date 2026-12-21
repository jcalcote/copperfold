use crate::desktop::surface;
mod editing;
use super::*;
use eda_engine::hierarchy::{ENTRY_PITCH, SYMBOL_WIDTH};
use eda_model::schematic::PortFacing;
use eda_model::schematic::{PortDirection, SheetSymbol, SheetTerminal};

#[derive(Default)]
pub(super) struct HierarchyUi {
    pub last_sheet: Option<Tab>,
    terminal_name: Option<(bool, String)>,
    terminal: Option<(bool, String)>,
    facing: PortFacing,
    new_name: Option<String>,
    placing: Option<(String, Option<Id>)>,
    choose_instance: Option<(Id, String)>,
    pub(super) compiled: Option<Id>,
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
    pub(super) fn cancel_placement(&mut self) {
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
    revision: Option<ProjectRevision>,
}
struct Transfer {
    source: Id,
    target: Id,
    origin: Tab,
    source_camera: Option<Camera>,
    objects: Vec<Id>,
    block: eda_engine::schematic_selection::Block,
    revision: Option<ProjectRevision>,
}
#[derive(Clone, Copy)]
struct SheetDrag {
    id: Id,
    origin: Point,
    pointer: Point,
    corner: Option<(bool, bool, Point)>,
    revision: Option<ProjectRevision>,
}
#[derive(Default)]
struct Comparison {
    instance: Option<Id>,
    entry: Option<Id>,
    port: Option<Id>,
    draft: Option<(Id, String, PortDirection)>,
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
                        p.ports.iter().any(|t| t.id == id)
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
            && ui.button("Add Child Schematic…").clicked()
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
            match eda_engine::schematic_selection::Block::capture(state, &objects) {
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
            .filter(|c| page.symbols.iter().any(|s| s.child == c.id))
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
            .on_disabled_hover_text("Open a parent sheet with a child")
            .clicked()
        {
            let (id, name, _, count) = &choices[0];
            self.documents.hierarchy.choose_instance = Some((
                *id,
                format!("{}{}", name.trim_end_matches(".edasch"), count + 1),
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
                    .selectable_value(&mut child, *id, format!("{title}   ·   {ports} ports"))
                    .changed()
                {
                    name = format!("{}{}", title.trim_end_matches(".edasch"), count + 1);
                }
            }
            ui.label("Designator");
            ui.text_edit_singleline(&mut name);
            let error = self
                .documents
                .full_schematic
                .as_ref()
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
            self.documents.hierarchy.placing = Some((name, Some(child)));
            self.status =
                "Click to place the channel with matching sheet entries · Esc cancels".into();
        } else if !popup.should_close() {
            self.documents.hierarchy.choose_instance = Some((child, name));
        }
    }

    pub(super) fn channel_tabs(&mut self, ui: &mut egui::Ui) -> Option<eda_model::Schematic> {
        let page = self.state.as_ref()?.schematic.sheets.first()?;
        let full = self.documents.full_schematic.as_ref()?;
        if !full.repeated(page.id) {
            self.documents.hierarchy.compiled = None;
            return None;
        }
        let choices = eda_engine::channels::views(full, page.id);
        let old = self.documents.hierarchy.compiled;
        let mut selected = old.filter(|id| choices.iter().any(|c| c.0 == *id));
        egui::Panel::bottom("compiled channels")
            .resizable(false)
            .show(ui, |ui| {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut selected, None, "Editor")
                            .on_hover_text("Edit the shared source for every channel");
                        for (id, name) in &choices {
                            ui.selectable_value(&mut selected, Some(*id), name)
                                .on_hover_text("Compiled physical channel");
                        }
                        if selected.is_some() {
                            ui.label("Read only · Edit in Editor");
                        }
                    });
                });
            });
        if selected != old {
            self.reset_editor_interaction();
            self.selection.replace(None);
            self.tool = Tool::Select;
            self.documents.hierarchy.compiled = selected;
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
        }
        let Some(full) = &self.documents.full_schematic else {
            return;
        };
        if !self.tab.is_schematic() {
            return;
        }
        let Some(current) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) else {
            return;
        };
        let parent = full
            .sheets
            .iter()
            .find(|s| s.symbols.iter().any(|sym| sym.child == current.id))
            .map(|s| s.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)));
        if let Some(tab) = parent
            && ui.button("Open Parent Sheet").clicked()
        {
            self.select_tab(tab);
            ui.close();
        }
        if ui.button("Synchronize Sheet Entries and Ports…").clicked() {
            self.documents.hierarchy.comparison = Some(Comparison::default());
            ui.close();
        }
    }
    pub(super) fn terminal_menu(&mut self, ui: &mut egui::Ui) {
        let Some(page) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) else {
            return;
        };
        for (entry, label, available) in [
            (true, "Sheet Entry…", !page.symbols.is_empty()),
            (false, "Port…", page.file.is_some()),
        ] {
            if available && ui.button(label).clicked() {
                self.documents.hierarchy.terminal_name = Some((entry, String::new()));
                ui.close();
            }
        }
    }

    pub(super) fn hierarchy_dialog(&mut self, ctx: &egui::Context) {
        self.instance_dialog(ctx);
        self.destination_dialog(ctx);
        if let Some((entry, mut name)) = self.documents.hierarchy.terminal_name.take() {
            let mut place = false;
            let r = surface::dialog(ctx, "sheet terminal name").show(ctx, |ui| {
                ui.heading(if entry {
                    "Place Sheet Entry"
                } else {
                    "Place Port"
                });
                ui.label("Net name");
                ui.text_edit_singleline(&mut name);
                place = ui
                    .add_enabled(!name.trim().is_empty(), egui::Button::new("Place"))
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
            if place {
                self.reset_editor_interaction();
                self.documents.hierarchy.facing = PortFacing::Auto;
                self.documents.hierarchy.terminal = Some((entry, name));
                self.status = if entry {
                    "Click the destination sheet symbol"
                } else {
                    "Click the port connection point"
                }
                .into();
            } else if !r.should_close() {
                self.documents.hierarchy.terminal_name = Some((entry, name));
            }
        }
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
        let Some(mut review) = self.documents.hierarchy.comparison.take() else {
            return;
        };
        let Some(full) = self.documents.full_schematic.as_ref() else {
            return;
        };
        let pairs: Vec<_> = full
            .sheets
            .iter()
            .flat_map(|p| {
                p.symbols.iter().filter_map(move |sym| {
                    full.sheets
                        .iter()
                        .find(|c| c.id == sym.child)
                        .map(|c| (p, sym, c))
                })
            })
            .collect();
        let Some((mut parent, mut sym, mut child)) = pairs
            .iter()
            .copied()
            .find(|(_, s, _)| Some(s.id) == review.instance)
            .or_else(|| pairs.first().copied())
        else {
            return;
        };
        let mut command = None;
        let mut create = None;
        let mut locate = None;
        let mut open = true;
        surface::tool("Synchronize Sheet Entries and Ports")
            .open(&mut open)
            .resizable(true)
            .show(ctx, |ui| {
                egui::ComboBox::from_id_salt("hierarchy instance")
                    .selected_text(sym.channel.as_ref().unwrap_or(&child.name))
                    .show_ui(ui, |ui| {
                        for &(p, s, c) in &pairs {
                            if ui
                                .selectable_label(
                                    s.id == sym.id,
                                    s.channel.as_ref().unwrap_or(&c.name),
                                )
                                .clicked()
                            {
                                (parent, sym, child) = (p, s, c);
                                review = Comparison {
                                    instance: Some(s.id),
                                    ..Default::default()
                                };
                            }
                        }
                    });
                ui.columns(2, |cols| {
                    terminal_list(
                        &mut cols[0],
                        "Sheet entries",
                        &parent.name,
                        &sym.entries,
                        &child.ports,
                        &mut review.entry,
                        &mut review.draft,
                    );
                    terminal_list(
                        &mut cols[1],
                        "Child ports",
                        &child.name,
                        &child.ports,
                        &sym.entries,
                        &mut review.port,
                        &mut review.draft,
                    );
                });
                for (list, opposite, selected, entry, owner, sheet, caption) in [
                    (
                        &sym.entries,
                        &child.ports,
                        review.entry,
                        false,
                        child.id,
                        child,
                        "Add Port",
                    ),
                    (
                        &child.ports,
                        &sym.entries,
                        review.port,
                        true,
                        sym.id,
                        parent,
                        "Add Sheet Entry",
                    ),
                ] {
                    if let Some(term) = list.iter().find(|t| Some(t.id) == selected)
                        && !opposite
                            .iter()
                            .any(|t| t.name.eq_ignore_ascii_case(&term.name))
                        && ui.button(caption).clicked()
                    {
                        create = Some((
                            entry,
                            owner,
                            sheet.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)),
                            term.clone(),
                        ));
                    }
                }
                if let (Some(entry), Some(port)) = (review.entry, review.port) {
                    ui.horizontal(|ui| {
                        if ui.button("Apply Entry to Port").clicked() {
                            command = Some(Command::SynchronizeSheetTerminals {
                                source: entry,
                                target: port,
                            });
                            review.draft = None;
                        }
                        if let Ok(ids) = eda_engine::hierarchy::matching_entries(full, port, entry)
                            && ids.len() > 1
                            && ui
                                .button(format!("Apply Port to All {} Entries", ids.len()))
                                .clicked()
                        {
                            command = Some(Command::SynchronizeChannelEntries {
                                source: port,
                                target: entry,
                            });
                            review.draft = None;
                        }
                        if ui.button("Apply Port to Entry").clicked() {
                            command = Some(Command::SynchronizeSheetTerminals {
                                source: port,
                                target: entry,
                            });
                            review.draft = None;
                        }
                    });
                }
                if let Some((id, name, io)) = &mut review.draft {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(name);
                        egui::ComboBox::from_id_salt("terminal direction")
                            .selected_text(format!("{io:?}"))
                            .show_ui(ui, |ui| {
                                for value in [
                                    PortDirection::Unspecified,
                                    PortDirection::Input,
                                    PortDirection::Output,
                                    PortDirection::Bidirectional,
                                ] {
                                    ui.selectable_value(io, value, format!("{value:?}"));
                                }
                            });
                    });
                    if ui.button("Apply Properties").clicked() {
                        command = Some(Command::EditSheetTerminal {
                            facing: None,
                            terminal: *id,
                            name: name.clone(),
                            io: *io,
                        });
                    }
                    if ui.button("Show on Sheet").clicked() {
                        locate = sym
                            .entries
                            .iter()
                            .chain(&child.ports)
                            .find(|t| t.id == *id)
                            .map(|t| (self.tab_for_object(t.id), t.position));
                    }
                }
            });
        let instance_id = sym.id;
        if let Some(c) = command {
            self.execute(c);
        }
        if let Some((entry, owner, tab, term)) = create {
            review.instance = Some(instance_id);
            self.select_tab(tab);
            self.documents.hierarchy.sync_placement = Some(SyncPlacement {
                owner,
                io: term.io,
                review,
                revision: self.revision,
            });
            self.documents.hierarchy.facing = PortFacing::Auto;
            self.documents.hierarchy.terminal = Some((entry, term.name));
            self.status =
                "Click or press Enter to place the matching terminal · Esc returns to comparison"
                    .into();
        } else if let Some((tab, p)) = locate {
            self.select_tab(tab);
            self.focused = Some((tab, p));
            self.jump_marker = self.focused;
        } else if open {
            self.documents.hierarchy.comparison = Some(review);
        }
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
        if self.documents.hierarchy.transfer.is_some()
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
                    let mut block = t.block.clone();
                    if let Some(anchor) = block.anchor()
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
        if let Some((entry, name)) = self.documents.hierarchy.terminal.clone() {
            self.paint_sheet(&ui.painter_at(view.rect), state, view, &self.selection);
            if response.secondary_clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
                || self
                    .documents
                    .hierarchy
                    .sync_placement
                    .as_ref()
                    .is_some_and(|p| p.revision != self.revision)
            {
                self.end_terminal_placement();
            } else if let Some(cursor) = response.hover_pos() {
                let point = schematic_hotspot_at(state, view, cursor, self.grid)
                    .unwrap_or_else(|| view.native(cursor, self.grid));
                let owner = if entry {
                    sheet
                        .symbols
                        .iter()
                        .find(|s| symbol_rect(view, s).expand(6.).contains(cursor))
                        .map(|s| s.id)
                } else {
                    Some(sheet.id)
                };
                let point = sheet
                    .symbols
                    .iter()
                    .find(|s| Some(s.id) == owner)
                    .and_then(|s| eda_engine::hierarchy::edge_point(s, point).ok())
                    .unwrap_or(point);
                ui.painter().circle_stroke(
                    view.screen(point),
                    4.,
                    Stroke::new(1.5, Color32::DARK_GREEN),
                );
                if entry {
                    ui.painter().text(
                        view.screen(point) + Vec2::new(8., -4.),
                        egui::Align2::LEFT_BOTTOM,
                        &name,
                        egui::FontId::proportional(14.),
                        Color32::DARK_GREEN,
                    );
                } else {
                    let mut term = SheetTerminal {
                        id: Id::nil(),
                        position: point,
                        io: Default::default(),
                        name: name.clone(),
                        facing: self.documents.hierarchy.facing,
                    };
                    if let Some(f) = face_key(ui, resolve(state, &term)) {
                        term.facing = f;
                        self.documents.hierarchy.facing = f;
                    }
                    paint_port(ui.painter(), view, state, &term, true);
                    self.status =
                        "Port · X/Y flip · Space rotates · Shift+Space reverses · click to place"
                            .into();
                }
                let sync = self.documents.hierarchy.sync_placement.as_ref();
                if (response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    && let Some(owner) = owner
                    && sync.is_none_or(|op| op.owner == owner)
                    && self.execute_result(Command::PlaceSheetTerminal {
                        facing: (!entry).then_some(self.documents.hierarchy.facing),
                        owner,
                        position: coordinate(point),
                        name: name.clone(),
                        io: sync.map_or(PortDirection::Unspecified, |op| op.io),
                    })
                {
                    // Select the pair just created when returning to comparison.
                    if let Some(pending) = &mut self.documents.hierarchy.sync_placement
                        && let Some(full) = &self.documents.full_schematic
                    {
                        let terminals = if entry {
                            full.sheets
                                .iter()
                                .flat_map(|p| &p.symbols)
                                .find(|sym| sym.id == owner)
                                .map(|sym| &sym.entries)
                        } else {
                            full.sheets.iter().find(|p| p.id == owner).map(|p| &p.ports)
                        };
                        if let Some(t) =
                            terminals.and_then(|list| list.iter().find(|t| t.name == name))
                        {
                            if entry {
                                pending.review.entry = Some(t.id);
                            } else {
                                pending.review.port = Some(t.id);
                            }
                            pending.review.draft = Some((t.id, t.name.clone(), t.io));
                        }
                    }
                    self.end_terminal_placement();
                }
            }
            return true;
        }
        if let Some((name, child)) = self.documents.hierarchy.placing.clone() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) || response.secondary_clicked() {
                self.documents.hierarchy.placing = None;
                self.status = "Sheet placement canceled".into();
            } else if let Some(cursor) = response.hover_pos() {
                let position = view.native(cursor, self.grid);
                if response.clicked() {
                    self.documents.hierarchy.placing = None;
                    if let Some(child) = child {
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
                    if self.execute_result(Command::AddChildSheet {
                        parent: sheet.id,
                        name: name.clone(),
                        position: coordinate(position),
                    }) {
                        let tab = self
                            .documents
                            .full_schematic
                            .as_ref()
                            .and_then(|s| {
                                s.sheets
                                    .iter()
                                    .find(|p| p.name == name.trim() && p.file.is_some())
                            })
                            .and_then(|p| p.file)
                            .map(|f| Tab::Child(f.0));
                        if let Some(tab) = tab {
                            self.select_tab(tab);
                        }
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
        self.sheet_drag_canvas(ui, response, view, state)
    }
    fn end_terminal_placement(&mut self) {
        self.documents.hierarchy.terminal = None;
        if let Some(pending) = self.documents.hierarchy.sync_placement.take() {
            self.documents.hierarchy.comparison = Some(pending.review);
        }
    }
    fn follow_terminal(&mut self, sym: &SheetSymbol, source: &SheetTerminal, down: bool) -> bool {
        let Some(full) = &self.documents.full_schematic else {
            return false;
        };
        let terms = if down {
            full.sheets
                .iter()
                .find(|p| p.id == sym.child)
                .map(|c| &c.ports)
        } else {
            Some(&sym.entries)
        };
        if let Some(t) = terms.and_then(|terms| {
            terms
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(&source.name))
        }) {
            let (tab, at) = (self.tab_for_object(t.id), t.position);
            let channel = down
                .then(|| {
                    let views = eda_engine::channels::views(full, sym.child);
                    if views.len() < 2 {
                        return None;
                    }
                    let nested = self
                        .documents
                        .hierarchy
                        .compiled
                        .map(|parent| eda_engine::channels::scoped(parent, sym.id));
                    Some(
                        nested
                            .filter(|id| views.iter().any(|(view, _)| view == id))
                            .unwrap_or(sym.id),
                    )
                })
                .flatten();
            self.select_tab(tab);
            self.documents.hierarchy.compiled = channel;
            self.focused = Some((tab, at));
            self.jump_marker = self.focused;
        } else {
            self.documents.hierarchy.comparison = Some(Comparison {
                instance: Some(sym.id),
                ..Default::default()
            });
        }
        true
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
            if self
                .documents
                .full_schematic
                .as_ref()
                .is_some_and(|s| s.repeated(sym.child))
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
            for t in &sym.entries {
                let at = view.screen(t.position);
                p.circle_filled(
                    at,
                    if self.selection.single() == Some(t.id) {
                        4.
                    } else {
                        2.5
                    },
                    ink,
                );
                let (offset, align) = entry_text(rect, at);
                let text = sheet_text(p, &t.name, view.camera.scale * 1.9, ink);
                let origin = align.anchor_size(at + offset, text.size).min;
                text.paint(p, origin, 0.);
            }
        }
        for t in &sheet.ports {
            paint_port(p, view, state, t, self.selection.contains(t.id));
        }
    }

    pub(super) fn port_keys(&mut self, ui: &egui::Ui) -> bool {
        if !self.tab.is_schematic()
            || ui.ctx().egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ui.ctx())
            || self.tool != Tool::Select
        {
            return false;
        }
        if self.documents.hierarchy.terminal.is_some() {
            return true;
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
    use PortFacing::*;
    if t.facing != Auto {
        return t.facing;
    }
    let sheet = state.schematic.sheets.first().map(|s| s.id);
    let at = t.position;
    for w in state
        .schematic
        .wires
        .iter()
        .filter(|w| Some(w.sheet_id) == sheet)
    {
        for pair in w.vertices.windows(2) {
            let p = if pair[0] == at {
                pair[1]
            } else if pair[1] == at {
                pair[0]
            } else {
                continue;
            };
            if p.x == at.x {
                return if p.y < at.y { Up } else { Down };
            }
            if p.y == at.y {
                return if p.x < at.x { Left } else { Right };
            }
        }
    }
    if state.schematic.components.iter().any(|c| {
        Some(c.sheet_id) == sheet
            && c.position.x < at.x
            && state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .is_some_and(|s| {
                    s.pins.iter().any(|pin| {
                        !pin.hidden && eda_engine::connectivity::pin_position(c, pin.position) == at
                    })
                })
    }) {
        Left
    } else {
        Right
    }
}

fn layout(at: Pos2, dir: PortFacing, size: Vec2, scale: f32) -> (Rect, Vec<Pos2>) {
    use PortFacing::*;
    let along = match dir {
        Left => Vec2::X,
        Up => Vec2::Y,
        Down => -Vec2::Y,
        _ => -Vec2::X,
    };
    let side = along.rot90() * (size.y * 0.5 + 0.32 * scale);
    let a = at + along * 1.25 * scale;
    let b = a + along * (size.x + 1.25 * scale);
    (
        Rect::from_two_pos(a - side, b + side),
        vec![at, a - side, b - side, b + side, a + side],
    )
}
pub(super) fn port_rect(
    p: &egui::Painter,
    view: &View,
    state: &ProjectState,
    t: &SheetTerminal,
) -> Rect {
    let scale = view.camera.scale;
    layout(
        view.screen(t.position),
        resolve(state, t),
        sheet_text(p, &t.name, scale * 1.9, Color32::BLACK).size,
        scale,
    )
    .0
}
fn paint_port(
    p: &egui::Painter,
    view: &View,
    state: &ProjectState,
    t: &SheetTerminal,
    selected: bool,
) {
    let scale = view.camera.scale;
    let ink = Color32::from_rgb(45, 74, 39);
    let text = sheet_text(p, &t.name, scale * 1.9, ink);
    let dir = resolve(state, t);
    let at = view.screen(t.position);
    let (r, points) = layout(at, dir, text.size, scale);
    p.add(egui::Shape::convex_polygon(
        points,
        Color32::from_rgb(255, 223, 148),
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
fn entry_text(r: Rect, at: Pos2) -> (Vec2, egui::Align2) {
    if (at.x - r.left()).abs() < 1. {
        (Vec2::new(3., 0.), egui::Align2::LEFT_CENTER)
    } else if (at.x - r.right()).abs() < 1. {
        (Vec2::new(-3., 0.), egui::Align2::RIGHT_CENTER)
    } else if (at.y - r.top()).abs() < 1. {
        (Vec2::new(0., 3.), egui::Align2::CENTER_TOP)
    } else {
        (Vec2::new(0., -3.), egui::Align2::CENTER_BOTTOM)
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
fn terminal_list(
    ui: &mut egui::Ui,
    title: &str,
    sheet: &str,
    terms: &[SheetTerminal],
    others: &[SheetTerminal],
    selected: &mut Option<Id>,
    draft: &mut Option<(Id, String, PortDirection)>,
) {
    ui.strong(title);
    ui.label(sheet);
    for t in terms {
        let matched = others
            .iter()
            .any(|o| o.name.eq_ignore_ascii_case(&t.name) && o.io == t.io);
        let text = format!(
            "{} · {:?}{}",
            t.name,
            t.io,
            if matched { "" } else { " · unmatched" }
        );
        if ui.selectable_label(*selected == Some(t.id), text).clicked() {
            *selected = Some(t.id);
            *draft = Some((t.id, t.name.clone(), t.io));
        }
    }
}
