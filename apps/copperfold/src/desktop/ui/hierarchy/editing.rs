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
        if self.tool != Tool::Select || self.block_editor.busy() || self.dragging {
            return false;
        }
        if let Some((t, mut name, start)) = self.documents.hierarchy.inline.take() {
            self.paint_sheet(&painter, state, view, &self.selection);
            if !sheet
                .ports
                .iter()
                .chain(sheet.symbols.iter().flat_map(|s| &s.entries))
                .any(|peer| peer == &t)
            {
                self.status = "Interface changed · edit canceled".into();
                return true;
            }
            let edit = egui::Area::new(egui::Id::unique(("inline interface", t.id)))
                .fixed_pos(view.screen(t.position))
                .show(ui.ctx(), |ui| ui.text_edit_singleline(&mut name))
                .inner;
            if start {
                edit.request_focus();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                edit.surrender_focus();
                return true;
            }
            if !start && (edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                if name != t.name {
                    self.execute(Command::EditSheetTerminal {
                        terminal: t.id,
                        name,
                        io: t.io,
                        facing: None,
                    });
                }
            } else {
                self.documents.hierarchy.inline = Some((t, name, false));
            }
            return true;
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
            let length = sheet.ports.iter().find(|p| {
                Some(p.id) == self.selection.single() && {
                    port_layout(&painter, view, state, p)
                        .handle
                        .distance(origin)
                        < 6.
                }
            });
            if let Some(t) = length {
                hit = Some((t.id, t.position, None));
            }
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
                if let Some(t) = navigate::entry_hit(
                    &painter,
                    view,
                    sym,
                    origin,
                    self.preferences.wiring.entry_direction,
                    state.manifest.exact_names(),
                ) {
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
            if !self.allows(id)
                || self.selection.rectangle.is_some()
                || !(if sheet.ports.iter().any(|p| p.id == id) {
                    self.sch_filter.ports
                } else {
                    self.sch_filter.interfaces
                }) && !self.documents.hierarchy.navigate
            {
                return false;
            }
            if self.next_drag_mode.is_none()
                && !self.documents.hierarchy.navigate
                && !(response.clicked() && ui.input(|i| i.modifiers.ctrl))
                && !self.admit_id(state, id, response.drag_started())
            {
                return false;
            }
            if response.hovered()
                && let Some(t) = sheet
                    .ports
                    .iter()
                    .chain(sheet.symbols.iter().flat_map(|s| &s.entries))
                    .find(|t| t.id == id)
                && let Some(h) = eda_engine::bus::Harness::fields(&t.name)
            {
                response.clone().on_hover_text(format!(
                    "Harness {} · {}",
                    h.caption(),
                    h.members.join(", ")
                ));
            }
            let held = response.drag_started_by(egui::PointerButton::Primary);
            let ctrl = ui.input(|i| i.modifiers.ctrl);
            let explicit = self.next_drag_mode.is_some();
            if sheet.ports.iter().any(|p| p.id == id)
                && ((explicit && (response.clicked() || held))
                    || (held
                        && length.is_none()
                        && !(self.preferences.always_drag ^ ctrl)
                        && !(self.selection.ids.len() > 1 && self.selection.contains(id))))
            {
                let step = if ctrl { 0. } else { self.snap_step() };
                self.pick_object(id, view.native(origin, step), held, ctrl);
                self.paint_sheet(&painter, state, view, &self.selection);
                return true;
            }
            if response.clicked()
                && (ui.input(|i| i.modifiers.ctrl) || self.documents.hierarchy.navigate)
            {
                if !(response.double_clicked() && self.documents.hierarchy.suppress_double) {
                    if self.documents.hierarchy.navigate {
                        self.status = "Navigation ended".into();
                    }
                    self.jump_interface(id);
                    if ctrl {
                        self.documents.hierarchy.references.opening =
                            Some((origin, ui.input(|i| i.time)));
                    }
                }
                self.documents.hierarchy.navigate = false;
                self.documents.hierarchy.suppress_double = true;
                return true;
            }
            if response.clicked()
                && !response.double_clicked()
                && self.preferences.wiring.in_place
                && self.selection.single() == Some(id)
                && !ui.input(|i| i.modifiers.shift)
                && let Some(t) = sheet
                    .ports
                    .iter()
                    .chain(sheet.symbols.iter().flat_map(|s| &s.entries))
                    .find(|t| t.id == id)
            {
                if eda_engine::bus::Harness::fields(&t.name).is_some() {
                    self.reveal(PanelTab::Properties);
                } else {
                    self.documents.hierarchy.inline = Some((t.clone(), t.name.clone(), true));
                }
            }
            if response.clicked() || response.drag_started_by(egui::PointerButton::Primary) {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && self.selection.ids.len() > 1
                    && self.selection.contains(id)
                    && !sheet
                        .symbols
                        .iter()
                        .any(|s| s.entries.iter().any(|e| e.id == id))
                {
                    return false;
                }
                if !(response.drag_started() && self.selection.contains(id)) {
                    self.selection.pick(
                        Some(id),
                        response.clicked() && ui.input(|i| i.modifiers.shift),
                    );
                }
                if response.double_clicked() {
                    self.reveal(PanelTab::Properties);
                }
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.documents.hierarchy.drag = Some(SheetDrag {
                    id,
                    keys: [false; 3],
                    turns: 0,
                    flip: [false; 2],
                    length: length.is_some(),
                    facing: None,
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
        let mut drag = self.documents.hierarchy.drag.unwrap();
        for (i, k) in [egui::Key::S, egui::Key::V, egui::Key::T]
            .into_iter()
            .enumerate()
        {
            if ui.input(|input| input.key_pressed(k)) {
                drag.keys[i] = !drag.keys[i];
            }
        }
        if let Some(t) = sheet.ports.iter().find(|t| t.id == drag.id) {
            if let Some(f) = face_key(ui, drag.facing.unwrap_or_else(|| resolve(state, t))) {
                drag.facing = Some(f);
            }
        } else if drag.corner.is_none() {
            if ui.input(|i| i.key_pressed(egui::Key::Space)) {
                drag.turns = (drag.turns
                    + if ui.input(|i| i.modifiers.shift) {
                        90
                    } else {
                        270
                    })
                    % 360;
            }
            for (i, key) in [egui::Key::X, egui::Key::Y].into_iter().enumerate() {
                if ui.input(|input| input.key_pressed(key)) {
                    drag.flip[i] = !drag.flip[i];
                }
            }
        }
        self.documents.hierarchy.drag = Some(drag);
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
        let group = sheet
            .symbols
            .iter()
            .find(|s| s.entries.iter().any(|e| e.id == drag.id))
            .map(|src| {
                let owner = if ui.input(|i| i.modifiers.ctrl) {
                    sheet
                        .symbols
                        .iter()
                        .find(|s| symbol_rect(view, s).expand(6.).contains(cursor))
                        .map_or(Id::nil(), |s| s.id)
                } else {
                    src.id
                };
                Edit::Entries {
                    ids: self.selection.ids.clone(),
                    owner,
                    offset: Point::new(dx, dy),
                    opposite: drag.keys[0],
                    reverse: drag.keys[1],
                    toggle: drag.keys[2],
                }
            });
        let group = group
            .or_else(|| {
                sheet.ports.iter().find(|p| p.id == drag.id).map(|t| {
                    let length = if drag.length {
                        Some(
                            if matches!(
                                drag.facing.unwrap_or_else(|| resolve(state, t)),
                                PortFacing::Left | PortFacing::Right
                            ) {
                                (p.x - t.position.x).abs()
                            } else {
                                (p.y - t.position.y).abs()
                            },
                        )
                    } else {
                        t.length
                    };
                    Edit::Terminal {
                        id: t.id,
                        name: t.name.clone(),
                        io: t.io,
                        facing: drag.facing,
                        length,
                        at: if drag.length { t.position } else { at },
                    }
                })
            })
            .or_else(|| {
                (drag.turns != 0 || drag.flip != [false; 2] || drag.keys[2]).then_some(
                    Edit::Transform {
                        symbol: drag.id,
                        at,
                        turns: drag.turns,
                        flip: drag.flip,
                        toggle: drag.keys[2],
                        size,
                    },
                )
            });
        let result = if let Some(edit) = group.clone() {
            edit.apply(&mut preview, self.preferences.optimize_wires)
        } else {
            eda_engine::hierarchy::set_geometry_with_options(
                &mut preview,
                drag.id,
                at,
                size,
                self.preferences.optimize_wires,
            )
        };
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
                Ok(_) if let Some(edit) = group => self.execute(action(edit)),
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
                    .cloned()
                {
                    let d = sym.dimensions();
                    let draft = &mut self.documents.hierarchy.symbol_draft;
                    if draft.as_ref().is_none_or(|(old, _, _)| old != sym) {
                        *draft = Some((
                            sym.clone(),
                            sym.channel.as_ref().unwrap_or(&child.name).clone(),
                            [sym.position.x, sym.position.y, d.x, d.y].map(selection::width_mm),
                        ));
                    }
                    let (_, name, numbers) = draft.as_mut().unwrap();
                    ui.label("Designator");
                    ui.text_edit_singleline(name);
                    let parsed = dimensions(ui, numbers, &["X", "Y", "Width", "Height"]);
                    if ui.button("Apply").clicked()
                        && let Some(v) = parsed
                    {
                        let edit = Edit::Symbol {
                            symbol: id,
                            designator: name.clone(),
                            at: Point::new(v[0], v[1]),
                            size: Point::new(v[2], v[3]),
                        };
                        self.execute(action(edit));
                        self.documents.hierarchy.symbol_draft = None;
                    }
                    ui.strong("Sheet Entries");
                    for entry in &sym.entries {
                        if ui
                            .link(format!("{} · {:?}", entry.name, entry.io))
                            .clicked()
                        {
                            self.selection.replace(Some(entry.id));
                        }
                    }
                    if let Some((file, _)) = child.file {
                        ui.label(format!(
                            "File Name   {}",
                            self.document_name(Tab::Child(file))
                        ));
                    }
                    self.symbol_actions(ui, Some(sym.id));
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
                ui.add_enabled_ui(self.documents.hierarchy.compiled.is_none(), |ui| {
                    self.reference_properties(ui, page.id, t)
                });
                ui.strong(if t.off_sheet {
                    "Off Sheet Connector"
                } else if page.ports.iter().any(|t| t.id == id) {
                    "Port"
                } else {
                    "Sheet Entry"
                });
                if eda_engine::bus::declaration(s, page.id, t.position, &t.name)
                    && eda_engine::bus::Harness::read(&t.name).is_none()
                {
                    self.bus_members(ui, &t.name);
                }
                let draft = &mut self.documents.hierarchy.property;
                if draft.as_ref().is_none_or(|d| &d.0 != t) {
                    self.documents.hierarchy.numbers = [
                        selection::width_mm(t.position.x),
                        selection::width_mm(t.position.y),
                        t.length.map(selection::width_mm).unwrap_or_default(),
                    ];
                    *draft = Some((t.clone(), t.name.clone(), t.io, t.facing));
                }
                let (_, name, io, facing) = draft.as_mut().unwrap();
                ui.label("Name");
                let submit = buses::terminal_name(ui, self.documents.full_schematic.as_ref(), name);
                if let Some((_, h)) = eda_engine::bus::harness_at(&s.schematic, page.id, t.position)
                    && !eda_engine::bus::Harness::read(name)
                        .is_some_and(|current| current.matches(&h))
                {
                    ui.label(format!("Attached to {}", h.caption()));
                    if ui.button("Use attached harness").clicked() {
                        *name = h.declaration();
                    }
                }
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
                let nums = &mut self.documents.hierarchy.numbers;
                let at = dimensions(ui, &mut nums[..2], &["X", "Y"]);
                if port {
                    ui.label("Length (mm) · blank fits text");
                    ui.text_edit_singleline(&mut nums[2]);
                }
                if ui.button("Apply").clicked() || submit {
                    let Some(v) = at else {
                        self.status = "Invalid position".into();
                        return true;
                    };
                    let length = if !port || nums[2].trim().is_empty() {
                        None
                    } else if let Ok(n) = eda_model::units::parse_length(&nums[2], Unit::Millimeter)
                    {
                        Some(n)
                    } else {
                        self.status = "Invalid length".into();
                        return true;
                    };
                    let c = action(Edit::Terminal {
                        id,
                        name: name.clone(),
                        io: *io,
                        facing: port.then_some(*facing),
                        at: Point::new(v[0], v[1]),
                        length,
                    });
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

fn dimensions(ui: &mut egui::Ui, fields: &mut [String], labels: &[&str]) -> Option<Vec<i64>> {
    for (label, text) in labels.iter().zip(fields.iter_mut()) {
        ui.horizontal(|ui| {
            ui.label(format!("{label} (mm)"));
            ui.add(egui::TextEdit::singleline(text).desired_width(110.));
        });
    }
    fields
        .iter()
        .map(|s| eda_model::units::parse_length(s, Unit::Millimeter).ok())
        .collect()
}
