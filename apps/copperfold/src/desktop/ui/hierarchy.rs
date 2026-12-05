use super::*;
use eda_engine::hierarchy::{ENTRY_PITCH, SYMBOL_WIDTH};
use eda_model::schematic::{PortDirection, SheetSymbol, SheetTerminal};

#[derive(Default)]
pub(super) struct HierarchyUi {
    pub last_sheet: Option<Tab>,
    terminal_name: Option<(bool, String)>,
    terminal: Option<(bool, String)>,
    new_name: Option<String>,
    placing: Option<String>,
    comparison: Option<Comparison>,
}
impl HierarchyUi {
    pub(super) fn cancel_placement(&mut self) {
        self.placing = None;
        self.terminal = None;
    }
}
#[derive(Default)]
struct Comparison {
    child: Option<Id>,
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
        if self.tab.is_schematic() && ui.button("Add Child Schematic…").clicked() {
            self.documents.hierarchy.new_name = Some(String::new());
            ui.close();
        }
    }
    pub(super) fn refactor_menu(&mut self, ui: &mut egui::Ui) {
        let Some(full) = &self.documents.full_schematic else {
            return;
        };
        let Some(current) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) else {
            return;
        };
        let children: Vec<_> = current
            .symbols
            .iter()
            .filter_map(|sym| {
                full.sheets
                    .iter()
                    .find(|p| p.id == sym.child)
                    .map(|c| (c.id, c.name.clone()))
            })
            .collect();
        ui.menu_button("Refactor", |ui| {
            if !children.is_empty() {
                ui.menu_button("Move Selected Sub-circuit to Different Sheet", |ui| {
                    for (id, name) in &children {
                        if ui
                            .add_enabled(!self.selection.ids.is_empty(), egui::Button::new(name))
                            .clicked()
                        {
                            if self.execute_result(Command::TransferToSheet {
                                child: *id,
                                objects: self.selection.ids.clone(),
                            }) {
                                self.status = format!(
                                    "Moved selection to {name} · board connectivity preserved"
                                );
                            }
                            ui.close();
                        }
                    }
                });
            }
        });
    }
    pub(super) fn hierarchy_menu(&mut self, ui: &mut egui::Ui) {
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
        if let Some((entry, mut name)) = self.documents.hierarchy.terminal_name.take() {
            let mut place = false;
            let r = egui::Modal::new(egui::Id::unique("sheet terminal name")).show(ctx, |ui| {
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
            let r = egui::Modal::new(egui::Id::unique("new child document")).show(ctx, |ui| {
                ui.heading("Add Child Schematic");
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
                self.documents.hierarchy.placing = Some(name);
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
            .find(|(_, _, c)| Some(c.id) == review.child)
            .or_else(|| pairs.first().copied())
        else {
            return;
        };
        let mut command = None;
        let mut locate = None;
        let mut open = true;
        egui::Window::new("Synchronize Sheet Entries and Ports")
            .open(&mut open)
            .resizable(true)
            .show(ctx, |ui| {
                egui::ComboBox::from_id_salt("hierarchy instance")
                    .selected_text(&child.name)
                    .show_ui(ui, |ui| {
                        for &(p, s, c) in &pairs {
                            if ui.selectable_label(c.id == child.id, &c.name).clicked() {
                                (parent, sym, child) = (p, s, c);
                                review = Comparison {
                                    child: Some(c.id),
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
                if let (Some(entry), Some(port)) = (review.entry, review.port) {
                    ui.horizontal(|ui| {
                        if ui.button("Apply Entry to Port").clicked() {
                            command = Some(Command::SynchronizeSheetTerminals {
                                source: entry,
                                target: port,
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
        if let Some(c) = command {
            self.execute(c);
        }
        if let Some((tab, p)) = locate {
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
        if let Some((entry, name)) = self.documents.hierarchy.terminal.clone() {
            self.paint_sheet(&ui.painter_at(view.rect), state, view, &self.selection);
            if response.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.documents.hierarchy.terminal = None;
            } else if let Some(cursor) = response.hover_pos() {
                let point = schematic_hotspot_at(state, view, cursor, self.grid)
                    .unwrap_or_else(|| view.native(cursor, self.grid));
                let owner = if entry {
                    sheet
                        .symbols
                        .iter()
                        .find(|s| {
                            sheet_symbol_rect(view, s.position, s.entries.len()).contains(cursor)
                        })
                        .map(|s| s.id)
                } else {
                    Some(sheet.id)
                };
                ui.painter().text(
                    cursor + Vec2::new(8., -4.),
                    egui::Align2::LEFT_BOTTOM,
                    &name,
                    egui::FontId::proportional(14.),
                    Color32::DARK_GREEN,
                );
                if response.clicked()
                    && let Some(owner) = owner
                    && self.execute_result(Command::PlaceSheetTerminal {
                        owner,
                        position: coordinate(point),
                        name,
                        io: PortDirection::Unspecified,
                    })
                {
                    self.documents.hierarchy.terminal = None;
                }
            }
            return true;
        }
        if let Some(name) = self.documents.hierarchy.placing.clone() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) || response.secondary_clicked() {
                self.documents.hierarchy.placing = None;
                self.status = "Sheet placement canceled".into();
            } else if let Some(cursor) = response.hover_pos() {
                let position = view.native(cursor, self.grid);
                if response.clicked() {
                    self.documents.hierarchy.placing = None;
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
                    let rect = sheet_symbol_rect(view, position, 0);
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
        if self.tool == Tool::Select
            && response.double_clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            for symbol in &sheet.symbols {
                if sheet_symbol_rect(view, symbol.position, symbol.entries.len())
                    .expand(3.)
                    .contains(at)
                {
                    let near = symbol.entries.iter().find(|t| {
                        (view.screen(t.position).y - at.y).abs()
                            < (view.camera.scale * 2.).clamp(3., 12.)
                    });
                    if let Some(entry) = near
                        && self.follow_terminal(symbol, entry, true)
                    {
                        return true;
                    }
                    if let Some(tab) = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .and_then(|s| s.sheets.iter().find(|p| p.id == symbol.child))
                        .and_then(|s| s.file)
                        .map(|f| Tab::Child(f.0))
                    {
                        self.select_tab(tab);
                        return true;
                    }
                }
            }
            if let Some(port) = sheet.ports.iter().find(|p| {
                let rect = port_rect(ui.painter(), view, state, p);
                rect.union(Rect::from_center_size(
                    view.screen(p.position),
                    Vec2::splat(5.),
                ))
                .expand(2.)
                .contains(at)
            }) && let Some(sym) = self
                .documents
                .full_schematic
                .as_ref()
                .and_then(|s| {
                    s.sheets
                        .iter()
                        .flat_map(|s| &s.symbols)
                        .find(|sym| sym.child == sheet.id)
                })
                .cloned()
            {
                return self.follow_terminal(&sym, port, false);
            }
        }
        false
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
            self.select_tab(tab);
            self.focused = Some((tab, at));
            self.jump_marker = self.focused;
        } else {
            self.documents.hierarchy.comparison = Some(Comparison {
                child: Some(sym.child),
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
            let rect = sheet_symbol_rect(view, sym.position, sym.entries.len());
            p.rect_filled(rect, 0., Color32::from_rgb(205, 224, 176));
            p.rect_stroke(rect, 0., Stroke::new(1.5, ink), egui::StrokeKind::Inside);
            let name = self
                .documents
                .full_schematic
                .as_ref()
                .and_then(|s| s.sheets.iter().find(|c| c.id == sym.child))
                .map_or("Sheet", |c| &c.name);
            p.text(
                rect.left_top(),
                egui::Align2::LEFT_BOTTOM,
                name,
                font.clone(),
                ink,
            );
            for t in &sym.entries {
                let at = view.screen(t.position);
                p.circle_filled(at, 2.5, ink);
                p.text(
                    at + Vec2::new(3., 0.),
                    egui::Align2::LEFT_CENTER,
                    &t.name,
                    font.clone(),
                    ink,
                );
            }
        }
        for t in &sheet.ports {
            let at = view.screen(t.position);
            let galley = p.layout_no_wrap(t.name.clone(), font.clone(), ink);
            let r = port_rect(p, view, state, t);
            let corners = if r.left() > at.x {
                vec![
                    at,
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                ]
            } else {
                vec![
                    r.left_top(),
                    r.right_top(),
                    at,
                    r.right_bottom(),
                    r.left_bottom(),
                ]
            };
            p.add(egui::Shape::convex_polygon(
                corners,
                Color32::from_rgb(255, 223, 148),
                Stroke::new(1., ink),
            ));
            p.galley(r.min + Vec2::new(2., 0.), galley, ink);
        }
    }
}

fn port_rect(p: &egui::Painter, view: &View, state: &ProjectState, t: &SheetTerminal) -> Rect {
    let font = egui::FontId::proportional((view.camera.scale * 1.9).clamp(8., 19.));
    let size = p
        .layout_no_wrap(t.name.clone(), font, Color32::BLACK)
        .size()
        + Vec2::new(6., 0.);
    let at = view.screen(t.position);
    // Choose the free side when the hotspot sits directly on a horizontal pin.
    let right = state.schematic.components.iter().any(|c| {
        c.position.x < t.position.x
            && state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .is_some_and(|s| {
                    s.pins.iter().any(|pin| {
                        symbol_world(c.position, pin.position, (c.rotation, c.mirrored))
                            == t.position
                    })
                })
    });
    Rect::from_min_size(
        at + Vec2::new(if right { 3. } else { -size.x - 3. }, -size.y * 0.5),
        size,
    )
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
