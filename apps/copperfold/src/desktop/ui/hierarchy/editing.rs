use super::*;

impl DesktopApp {
    pub(in super::super) fn sheet_drag_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        state: &ProjectState,
    ) -> bool {
        let painter = ui.painter_at(view.rect);
        let sheet = &state.schematic.sheets[0];
        if self.tool != Tool::Select || self.block_editor.busy() {
            return false;
        }
        if self.documents.hierarchy.drag.is_none() {
            let Some(cursor) = response
                .interact_pointer_pos()
                .or_else(|| response.hover_pos())
            else {
                return false;
            };
            let origin = if response.drag_started() {
                ui.input(|i| i.pointer.press_origin()).unwrap_or(cursor)
            } else {
                cursor
            };
            let mut hit = None;
            for sym in &sheet.symbols {
                let rect = symbol_rect(view, sym);
                if self.selection.single() == Some(sym.id) {
                    for (x, y, at) in [
                        (false, false, rect.left_top()),
                        (false, true, rect.left_bottom()),
                        (true, false, rect.right_top()),
                        (true, true, rect.right_bottom()),
                    ] {
                        if at.distance(origin) <= 6. {
                            hit = Some((sym.id, sym.position, Some((x, y, sym.dimensions()))));
                            break;
                        }
                    }
                }
                if hit.is_some() {
                    break;
                }
                if let Some(t) = sym.entries.iter().find(|t| {
                    let at = view.screen(t.position);
                    let (offset, align) = entry_text(rect, at);
                    let size =
                        sheet_text(&painter, &t.name, view.camera.scale * 1.9, Color32::BLACK).size;
                    at.distance(origin) <= 5.
                        || align.anchor_size(at + offset, size).contains(origin)
                }) {
                    hit = Some((t.id, t.position, None));
                    break;
                }
                if rect.contains(origin) {
                    hit = Some((sym.id, sym.position, None));
                    break;
                }
            }
            if hit.is_none()
                && let Some(p) = sheet.ports.iter().find(|t| {
                    port_rect(&painter, view, state, t)
                        .expand(2.)
                        .contains(origin)
                        || view.screen(t.position).distance(origin) < 5.
                })
            {
                hit = Some((p.id, p.position, None));
            }
            let Some((id, position, corner)) = hit else {
                return false;
            };
            if response.clicked() && ui.input(|i| i.modifiers.ctrl) {
                if let Some((sym, entry)) = sheet
                    .symbols
                    .iter()
                    .find_map(|s| s.entries.iter().find(|t| t.id == id).map(|t| (s, t)))
                {
                    return self.follow_terminal(sym, entry, true);
                }
                if let Some(port) = sheet.ports.iter().find(|t| t.id == id)
                    && let Some(sym) = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .and_then(|s| {
                            s.sheets.iter().flat_map(|p| &p.symbols).find(|sym| {
                                sym.child == sheet.id
                                    && self
                                        .documents
                                        .hierarchy
                                        .compiled
                                        .is_none_or(|instance| instance == sym.id)
                            })
                        })
                        .cloned()
                {
                    return self.follow_terminal(&sym, port, false);
                }
                if let Some(tab) = self.documents.full_schematic.as_ref().and_then(|s| {
                    let child = sheet.symbols.iter().find(|sym| sym.id == id)?.child;
                    s.sheets.iter().find(|p| p.id == child)?.file
                }) {
                    let repeated = self.documents.full_schematic.as_ref().is_some_and(|s| {
                        sheet
                            .symbols
                            .iter()
                            .any(|sym| sym.id == id && s.repeated(sym.child))
                    });
                    self.select_tab(Tab::Child(tab.0));
                    if repeated {
                        self.documents.hierarchy.compiled = Some(id);
                    }
                    return true;
                }
            }
            if response.clicked() || response.drag_started_by(egui::PointerButton::Primary) {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && self.selection.ids.len() > 1
                    && self.selection.contains(id)
                {
                    return false;
                }
                self.selection.pick(
                    Some(id),
                    response.clicked() && ui.input(|i| i.modifiers.shift),
                );
                if response.double_clicked() {
                    self.reveal(PanelTab::Properties);
                }
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.documents.hierarchy.drag = Some(SheetDrag {
                    id,
                    origin: position,
                    pointer: view.native(origin, self.grid),
                    corner,
                    revision: self.revision,
                });
            } else if response.clicked() || response.is_pointer_button_down_on() {
                self.paint_sheet(&painter, state, view, &self.selection);
                return true;
            } else {
                return false;
            }
        }
        let drag = self.documents.hierarchy.drag.unwrap();
        if drag.revision != self.revision
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
            || response.secondary_clicked()
        {
            self.documents.hierarchy.drag = None;
            return true;
        }
        let Some(cursor) = response.interact_pointer_pos() else {
            if !ui.input(|i| i.pointer.primary_down()) {
                self.documents.hierarchy.drag = None;
            }
            self.paint_sheet(&painter, state, view, &self.selection);
            return true;
        };
        let p = view.native(cursor, self.grid);
        let dx = p.x - drag.pointer.x;
        let dy = p.y - drag.pointer.y;
        let (at, size) = if let Some((right, bottom, dims)) = drag.corner {
            (
                Point::new(
                    drag.origin.x + if right { 0 } else { dx },
                    drag.origin.y + if bottom { 0 } else { dy },
                ),
                Some(Point::new(
                    dims.x + if right { dx } else { -dx },
                    dims.y + if bottom { dy } else { -dy },
                )),
            )
        } else {
            (Point::new(drag.origin.x + dx, drag.origin.y + dy), None)
        };
        let mut preview = state.clone();
        let result = eda_engine::hierarchy::set_geometry_with_options(
            &mut preview,
            drag.id,
            at,
            size,
            self.preferences.optimize_wires,
        );
        self.paint_sheet(
            &painter,
            if result.is_ok() { &preview } else { state },
            view,
            &self.selection,
        );
        if let Err(e) = &result {
            connection_hint(&painter, view.rect, cursor, &e.to_string());
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            self.documents.hierarchy.drag = None;
            match result {
                Ok(_) if dx != 0 || dy != 0 => self.execute(Command::SetSheetGeometry {
                    object: drag.id,
                    position: coordinate(at),
                    size: size.map(coordinate),
                }),
                Err(e) => self.status = e.to_string(),
                _ => {}
            }
        }
        true
    }
    pub(in crate::desktop::ui) fn hierarchy_properties(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
    ) -> bool {
        let Some(id) = self.selection.single() else {
            return false;
        };
        for page in &s.schematic.sheets {
            if let Some(sym) = page.symbols.iter().find(|sym| sym.id == id) {
                ui.strong("Sheet Symbol");
                if let Some(child) = self
                    .documents
                    .full_schematic
                    .as_ref()
                    .and_then(|s| s.sheets.iter().find(|p| p.id == sym.child))
                {
                    ui.label(format!(
                        "Designator   {}",
                        sym.channel.as_ref().unwrap_or(&child.name)
                    ));
                    if let Some((file, _)) = child.file {
                        ui.label(format!(
                            "File Name   {}",
                            self.document_name(Tab::Child(file))
                        ));
                    }
                    if ui.button("Open Child Sheet").clicked()
                        && let Some(f) = child.file
                    {
                        self.select_tab(Tab::Child(f.0));
                    }
                }
                let d = sym.dimensions();
                ui.label(format!(
                    "Width {} mm   Height {} mm",
                    selection::width_mm(d.x),
                    selection::width_mm(d.y)
                ));
                ui.label("Drag a corner to resize");
                return true;
            }
            if let Some(t) = page
                .ports
                .iter()
                .chain(page.symbols.iter().flat_map(|s| &s.entries))
                .find(|t| t.id == id)
            {
                ui.strong(if page.ports.iter().any(|t| t.id == id) {
                    "Port"
                } else {
                    "Sheet Entry"
                });
                let draft = &mut self.documents.hierarchy.property;
                if draft.as_ref().is_none_or(|d| &d.0 != t) {
                    *draft = Some((t.clone(), t.name.clone(), t.io, t.facing));
                }
                let (_, name, io, facing) = draft.as_mut().unwrap();
                ui.label("Name");
                let field = ui.text_edit_singleline(name);
                egui::ComboBox::from_label("I/O Type")
                    .selected_text(format!("{io:?}"))
                    .show_ui(ui, |ui| {
                        for v in [
                            PortDirection::Unspecified,
                            PortDirection::Input,
                            PortDirection::Output,
                            PortDirection::Bidirectional,
                        ] {
                            ui.selectable_value(io, v, format!("{v:?}"));
                        }
                    });
                let port = page.ports.iter().any(|p| p.id == id);
                if port {
                    use PortFacing::*;
                    egui::ComboBox::from_label("Point toward")
                        .selected_text(format!("{facing:?}"))
                        .show_ui(ui, |ui| {
                            for dir in [Auto, Left, Right, Up, Down] {
                                ui.selectable_value(facing, dir, format!("{dir:?}"));
                            }
                        });
                    ui.weak("X/Y flip · Space rotates around the wire end");
                }
                if ui.button("Apply").clicked()
                    || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    let c = Command::EditSheetTerminal {
                        facing: port.then_some(*facing),
                        terminal: id,
                        name: name.clone(),
                        io: *io,
                    };
                    self.execute(c);
                    self.documents.hierarchy.property = None;
                }
                return true;
            }
        }
        self.documents.hierarchy.property = None;
        false
    }
}
