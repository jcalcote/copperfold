use super::*;
use eda_model::{
    NetLabel,
    schematic::{PowerPort, PowerStyle},
};

pub(super) struct Drag {
    source: NetLabel,
    offset: Vec2,
    pub(super) style: LabelStyle,
}

// The anchor follows sheet X/Y. Keep glyphs readable for either reflection.
pub(super) fn orientation_keys(ui: &egui::Ui, style: &mut LabelStyle) {
    ui.input(|i| {
        if i.modifiers.command || i.modifiers.ctrl {
            return;
        }
        if i.key_pressed(egui::Key::Space) {
            style.rotation = (style.rotation + if i.modifiers.shift { 90 } else { 270 }) % 360;
        }
        if i.key_pressed(egui::Key::X) {
            style.reflect(true);
        }
        if i.key_pressed(egui::Key::Y) {
            style.reflect(false);
        }
    });
}

pub(super) fn hotspot(p: &egui::Painter, at: Pos2, connected: bool) {
    for axis in [Vec2::X, Vec2::Y] {
        p.line_segment(
            [at - axis * 12., at + axis * 12.],
            Stroke::new(1., Color32::from_gray(100)),
        );
    }
    let color = if connected {
        Color32::from_rgb(235, 20, 20)
    } else {
        Color32::from_gray(185)
    };
    for delta in [Vec2::new(4., 4.), Vec2::new(4., -4.)] {
        p.line_segment([at - delta, at + delta], Stroke::new(2., color));
    }
}

// The canvas runs after Properties and also binds Return to inline rename.
// Consume the terminating key after the editor has applied or canceled it.
pub(super) fn finish_numeric(ui: &egui::Ui) -> Option<egui::Key> {
    ui.input_mut(|i| {
        [egui::Key::Escape, egui::Key::Enter]
            .into_iter()
            .find(|&k| i.consume_key(egui::Modifiers::NONE, k))
    })
}

pub(super) struct LabelDraft {
    source: NetLabel,
    name: String,
    x: String,
    y: String,
}

impl From<&NetLabel> for LabelDraft {
    fn from(label: &NetLabel) -> Self {
        Self {
            source: label.clone(),
            name: label.name.clone(),
            x: selection::width_mm(label.position.x),
            y: selection::width_mm(label.position.y),
        }
    }
}

impl LabelDraft {
    pub(super) fn pending_edit(&self) -> bool {
        self.name != self.source.name
            || self.x != selection::width_mm(self.source.position.x)
            || self.y != selection::width_mm(self.source.position.y)
    }
}

impl DesktopApp {
    pub(super) fn start_label(&mut self) {
        if self.power_port.take().is_some() {
            self.label = "NET".into();
        }
        self.reset_editor_interaction();
        self.power_axis = None;
        self.tool = Tool::Label;
        self.set_tool_prompt("Net Label · Tab to set name · click to place · Esc to finish");
    }

    /// A completed field edit is one undo item, independent of the two anchor fields.
    pub(super) fn finish_label_name(&mut self) -> bool {
        let Some(draft) = self.label_draft.as_mut() else {
            return true;
        };
        if draft.source.name == draft.name {
            return true;
        }
        let id = draft.source.id;
        let current = self
            .state
            .as_ref()
            .and_then(|s| s.schematic.labels.iter().find(|l| l.id == id));
        if current.is_none() {
            self.label_draft = None;
            return true;
        }
        if current != Some(&draft.source) {
            self.status =
                "Net label changed in the session. Reload its properties before renaming.".into();
            return false;
        }
        if !eda_model::schematic::valid_signal(
            &draft.name,
            self.state
                .as_ref()
                .is_some_and(|s| s.manifest.exact_names()),
        ) || (draft.source.power.is_some()
            && !valid_name(
                &draft.name,
                self.state
                    .as_ref()
                    .is_some_and(|s| s.manifest.exact_names()),
            ))
        {
            draft.name.clone_from(&draft.source.name);
            self.status = "Invalid net name. Original name restored.".into();
            return true;
        }
        let name = draft.name.clone();
        if self.execute_result(Command::SetNetLabel {
            label_id: id,
            name: Some(name.clone()),
            position: None,
        }) {
            if let Some(draft) = &mut self.label_draft {
                draft.source.name = name;
            }
            return true;
        }
        false
    }

    // Auto-hidden Properties can disappear before its TextEdit receives a blur event.
    pub(super) fn finish_label_name_on_click(&mut self, ctx: &egui::Context) {
        if let Some(draft) = &self.label_draft
            && draft.name != draft.source.name
            && ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .read_response(egui::Id::unique(("net-label-name", draft.source.id)))
                .is_none_or(|field| !field.container_contains_pointer())
        {
            self.finish_label_name();
        }
    }

    fn imported_power(&mut self, ui: &mut egui::Ui, label: &NetLabel, source: &PowerPort) {
        let draft = self.label_draft.as_mut().unwrap();
        if draft.source != *label {
            if draft.pending_edit() {
                ui.label("Power port changed. Reload to edit.");
                if ui.button("Reload").clicked() {
                    *draft = label.into();
                }
                return;
            }
            *draft = label.into();
        }
        let mut port = source.clone();
        let mut color = label.color.unwrap_or(self.preferences.palette.power);
        let original = color;
        let key = ui.scope_id().with(("power-search", label.id));
        let mut query = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
        if panel_tools::search_field(ui, &mut query).lost_focus() {
            finish_numeric(ui);
        }
        ui.data_mut(|d| d.insert_temp(key, query.clone()));
        let query = query.trim().to_lowercase();
        let matches = |s: &str| s.to_lowercase().contains(&query);
        let mut apply = false;
        let mut commit = false;
        let mut auto = false;
        let mut edits = vec![];
        let flag = label.is_power_flag();
        let art = port.custom.as_deref().unwrap();
        let mut locked = art.locked;
        if matches("Location Anchor X Y Rotation Mirrored Locked") {
            egui::CollapsingHeader::new("Location")
                .default_open(false)
                .open((!query.is_empty()).then_some(true))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (title, v) in [("X", &mut draft.x), ("Y", &mut draft.y)] {
                            ui.label(title);
                            let field = ui.add(
                                egui::TextEdit::singleline(v)
                                    .desired_width(66.)
                                    .id_salt((label.id, title)),
                            );
                            if field.lost_focus() {
                                match finish_numeric(ui) {
                                    Some(egui::Key::Enter) => apply = true,
                                    Some(egui::Key::Escape) => {
                                        *v = selection::width_mm(if title == "X" {
                                            label.position.x
                                        } else {
                                            label.position.y
                                        })
                                    }
                                    _ => {}
                                }
                            }
                        }
                    });
                    ui.weak("Contact in mm · mm and mil suffixes accepted");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Rotation");
                        for r in [0, 90, 180, 270] {
                            ui.selectable_value(&mut port.rotation, r, format!("{r}°"));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut port.mirrored, "Mirrored");
                        ui.checkbox(&mut locked, "Locked");
                    });
                    apply |= ui
                        .add_enabled(
                            position(draft).is_some(),
                            egui::Button::new("Apply Location"),
                        )
                        .clicked();
                    if position(draft).is_none() {
                        apply = false;
                        ui.colored_label(Color32::DARK_RED, "Check anchor coordinates.");
                    }
                });
        }
        if art.locked {
            ui.strong("Locked · unlock in Location to edit");
        }
        let scope = if flag {
            "ERC only · no net name"
        } else if art.local {
            "Sheet-local · Case-sensitive"
        } else {
            "Global · Case-sensitive"
        };
        if matches(&format!(
            "Properties Name Value Visible Hidden {scope} {}",
            label.name
        )) {
            ui.strong("Properties");
            ui.horizontal(|ui| {
                ui.label("Name");
                let mut visible = !port.hide_name;
                let mut display = art.value.clone();
                let field = ui.add_enabled(
                    !flag,
                    egui::TextEdit::singleline(if flag { &mut display } else { &mut draft.name })
                        .desired_width((ui.available_width() - 40.).max(35.))
                        .id(egui::Id::unique(("net-label-name", label.id))),
                );
                footprint_layers::visibility_eye(ui, &mut visible, "Name");
                port.hide_name = !visible;
                if (field.has_focus() || field.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    draft.name.clone_from(&label.name);
                    field.surrender_focus();
                } else {
                    commit = field.lost_focus();
                }
                if field.lost_focus() {
                    finish_numeric(ui);
                }
            });
            ui.weak(format!(
                "{scope}{}",
                if port.hide_name { " · Hidden" } else { "" }
            ));
            if !valid_name(&draft.name, true) {
                ui.colored_label(Color32::DARK_RED, "Check the electrical name.");
            }
        }
        if matches("Properties Style Color Custom Preview Bar Ground Rail Flag") {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 88.), egui::Sense::hover());
            ui.painter().rect_stroke(
                rect,
                2.,
                ui.visuals().widgets.noninteractive.bg_stroke,
                egui::StrokeKind::Inside,
            );
            let draw = |p: &egui::Painter, at, scale| {
                power_glyph(p, at, scale, &port, &draft.name, rgb(color), true)
            };
            let (a, b) = draw(&ui.painter().with_clip_rect(Rect::NOTHING), Pos2::ZERO, 12.);
            let bounds = a.union(b);
            let ratio = ((rect.width() - 12.) / bounds.width())
                .min((rect.height() - 12.) / bounds.height())
                .clamp(0.001, 2.);
            draw(
                &ui.painter().with_clip_rect(rect.shrink(2.)),
                rect.center() - bounds.center().to_vec2() * ratio,
                12. * ratio,
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("Style");
                egui::ComboBox::from_id_salt("power-style")
                    .width((ui.available_width() - 40.).clamp(55., 170.))
                    .selected_text(
                        STYLES
                            .iter()
                            .find(|s| s.0 == port.style)
                            .map_or("Custom", |s| s.1),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut port.style, PowerStyle::Custom, "Custom");
                        for &(style, name) in STYLES {
                            if (style == PowerStyle::Flag) == flag {
                                ui.selectable_value(&mut port.style, style, name);
                            }
                        }
                    });
                ui.color_edit_button_srgb(&mut color)
                    .on_hover_text("Inherited glyph color");
            });
            if art
                .figures
                .iter()
                .any(|g| g.line_override || g.fill_override)
                || art
                    .symbol
                    .display
                    .fields
                    .iter()
                    .any(|f| f.font.color.is_some())
            {
                ui.weak("Explicit artwork and field colors override the swatch.");
            }
        }
        for f in &art.symbol.display.fields {
            let value = f.key == "Value";
            if !matches(&format!(
                "{} field font color height width bold italic justification alignment location",
                f.key
            )) {
                continue;
            }
            let mut edit = f.clone();
            ui.push_id(f.id, |ui| {
                let mut controls = |ui: &mut egui::Ui| {
                    if !value {
                        let mut visible = !edit.hidden;
                        ui.horizontal(|ui| {
                            footprint_layers::visibility_eye(ui, &mut visible, &edit.key);
                            ui.label(&edit.value);
                        });
                        edit.hidden = !visible;
                    }
                    ui.weak("Ubuntu Light");
                    symbol_fields::field_appearance(ui, &mut edit, true);
                    ui.collapsing("Field Location", |ui| {
                        let mut loc = edit.clone();
                        if value {
                            loc.offset = port.caption_offset.unwrap_or(f.offset);
                            loc.rotation = port.caption_rotation.unwrap_or(f.rotation);
                        }
                        let before = loc.clone();
                        symbol_fields::field_location(
                            ui,
                            &mut loc,
                            label.position,
                            ((360 - port.rotation) % 360, port.mirrored),
                            false,
                        );
                        if loc != before {
                            edit.offset = loc.offset;
                            edit.rotation = loc.rotation;
                        }
                        if value && port.caption_offset.is_some() {
                            auto = ui.button("Restore source location").clicked();
                        }
                    });
                };
                if value {
                    controls(ui);
                } else {
                    ui.collapsing(&f.name, controls);
                }
            });
            if edit != *f {
                edits.push(edit);
            }
        }
        if query.is_empty()
            && ui
                .button(if flag {
                    "Delete Power Flag"
                } else {
                    "Delete Power Port"
                })
                .clicked()
        {
            if self.execute_result(Command::DeleteNetLabel { label_id: label.id }) {
                self.selection.replace(None);
                self.label_draft = None;
            }
        } else if auto {
            self.execute(Command::SetSchematicTextPosition {
                object_id: label.id,
                field: captions::CaptionField::Power,
                position: None,
            });
        } else if apply
            || locked != art.locked
            || port != *source
            || original != color
            || !edits.is_empty()
        {
            let command = Command::SetPowerPort {
                locked: (locked != art.locked).then_some(locked),
                label_id: label.id,
                name: None,
                rotation: Some(port.rotation),
                mirrored: Some(port.mirrored),
                hide_name: Some(port.hide_name),
                style: Some(port.style),
                position: if apply { position(draft) } else { None },
                color: (original != color).then_some(color),
                fields: (!edits.is_empty()).then_some(edits),
            };
            if self.execute_result(command)
                && let Some(draft) = &mut self.label_draft
                && let Some(l) = self
                    .state
                    .as_ref()
                    .and_then(|s| s.schematic.labels.iter().find(|l| l.id == label.id))
            {
                draft.source = l.clone();
                if apply {
                    draft.x = selection::width_mm(l.position.x);
                    draft.y = selection::width_mm(l.position.y);
                }
            }
        } else if commit {
            self.finish_label_name();
        }
    }
    // Match automatic connectivity on the whole project even when the
    // working schematic is a projection of one child document.
    pub(super) fn global_label_scope(&self, s: &ProjectState) -> bool {
        let sheet = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        s.manifest.automatic_root().is_some()
            && !sheet
                .sheets
                .iter()
                .any(|p| !p.ports.is_empty() || p.symbols.iter().any(|sym| !sym.entries.is_empty()))
    }
    pub(super) fn label_properties(&mut self, ui: &mut egui::Ui, label: &NetLabel) {
        ui.strong(if label.is_power_flag() {
            "Power Flag"
        } else if label.power.is_some() {
            "Power Port"
        } else if label.global {
            "Global Net Label"
        } else {
            "Net Label"
        });
        if self
            .label_draft
            .as_ref()
            .is_none_or(|d| d.source.id != label.id)
        {
            self.label_draft = Some(label.into());
        }
        if let Some(port) = &label.power
            && port.custom.is_some()
        {
            ui.push_id(label.id, |ui| self.imported_power(ui, label, port));
            return;
        }
        if label.power.is_none() {
            self.property_search(ui);
            if self.property_context.matches("Custom color") {
                self.primitive_color(ui, label.id, label.color, self.preferences.palette.label);
            }
        }
        let show = |s: &str| label.power.is_some() || self.property_context.matches(s);
        let location = show("Location X Y Anchor mm mil");
        let rotation = show("Location rotation");
        let names = show(&format!(
            "Properties Net Name scope global sheet-local case-sensitive {}",
            label.name
        ));
        let appearance_controls =
            show("Properties Font height text justification negation overline Auto");
        let convert = show("Convert to Power Port");
        let delete = show("Delete");
        if !location
            && !rotation
            && !names
            && !appearance_controls
            && !delete
            && !show("Custom color")
            && !(label.global && convert)
        {
            ui.weak("No matching properties");
        }
        self.auto_text_button(
            ui,
            label.id,
            captions::CaptionField::Power,
            label.power.as_ref().and_then(|p| p.caption_offset),
        );
        if convert && label.global && label.power.is_none() {
            ui.menu_button("Convert to Power Port", |ui| {
                for &(style, title) in STYLES {
                    if style != PowerStyle::Flag && ui.button(title).clicked() {
                        self.execute(Command::SetPowerPort {
                            locked: None,
                            color: None,
                            fields: None,
                            mirrored: None,
                            hide_name: None,
                            label_id: label.id,
                            style: Some(style),
                            rotation: None,
                            position: None,
                            name: None,
                        });
                        ui.close();
                    }
                }
            });
        }
        if let Some(mut port) = label.power.clone() {
            appearance(ui, &mut port);
            if Some(&port) != label.power.as_ref() {
                self.execute(Command::SetPowerPort {
                    locked: None,
                    color: None,
                    fields: None,
                    mirrored: Some(port.mirrored),
                    hide_name: Some(port.hide_name),
                    label_id: label.id,
                    style: Some(port.style),
                    rotation: Some(port.rotation),
                    position: None,
                    name: None,
                });
                return;
            }
        }
        let exact = self
            .state
            .as_ref()
            .is_some_and(|s| s.manifest.exact_names());
        if self
            .state
            .as_ref()
            .is_some_and(|s| eda_engine::bus::label(s, label))
        {
            self.bus_members(ui, &label.name);
        }
        let global = label.global
            || self
                .state
                .as_ref()
                .is_some_and(|s| self.global_label_scope(s));
        let draft = self.label_draft.as_mut().expect("selected label");
        if draft.source != *label {
            let clean = draft.name == draft.source.name
                && draft.x == selection::width_mm(draft.source.position.x)
                && draft.y == selection::width_mm(draft.source.position.y);
            if clean {
                *draft = label.into();
            } else {
                ui.label("The label changed. Reload its current properties to edit.");
                if ui.button("Reload").clicked() {
                    *draft = label.into();
                }
                return;
            }
        }
        let mut style = label.style;
        if location || rotation {
            egui::CollapsingHeader::new("Location")
                .default_open(true)
                .show_unindented(ui, |ui| {
                    if location {
                        ui.horizontal_wrapped(|ui| {
                            let width = ((ui.available_width() - 64.) * 0.5).max(58.);
                            for (title, text) in [("X", &mut draft.x), ("Y", &mut draft.y)] {
                                ui.label(title);
                                ui.add(
                                    egui::TextEdit::singleline(text)
                                        .desired_width(width)
                                        .id_salt((label.id, title)),
                                )
                                .on_hover_text("Anchor in mm · mm or mil suffixes accepted");
                            }
                        });
                        ui.weak("Anchor in mm · mm or mil suffix");
                    }
                    if rotation && label.power.is_none() {
                        rotation_controls(ui, &mut style);
                    }
                });
        }
        if names || appearance_controls {
            ui.strong("Properties");
        }
        let mut commit = false;
        if names {
            if label.is_power_flag() {
                ui.label("ERC only · no net name");
            } else {
                name_heading(ui, exact, label.global);
                if !exact {
                    ui.small(if global {
                        "Global · Case-insensitive"
                    } else {
                        "Sheet-local · Case-insensitive"
                    });
                }
            }
            if exact && (draft.name.contains('\t') || draft.name.trim() != draft.name) {
                ui.weak(format!("Whitespace · {:?}", draft.name));
            }
            let (field, browse) = ui
                .horizontal(|ui| {
                    let reserve = if label.power.is_none() { 32. } else { 0. };
                    let field = ui
                        .add_enabled(
                            !label.is_power_flag(),
                            egui::TextEdit::singleline(&mut draft.name)
                                .desired_width((ui.available_width() - reserve).max(36.))
                                .id(egui::Id::unique(("net-label-name", label.id))),
                        )
                        .on_hover_text("Enter or Tab to apply. Esc cancels the name edit.");
                    let browse = label.power.is_none()
                        && ui.button("…").on_hover_text("Smart Edit").clicked();
                    (field, browse)
                })
                .inner;
            if browse {
                if draft.pending_edit() {
                    self.status = "Apply or cancel the label draft before Smart Edit".into();
                } else {
                    self.single_smart(ui, Some("Name"));
                }
                return;
            }
            if (field.has_focus() || field.lost_focus())
                && ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                draft.name.clone_from(&label.name);
                field.surrender_focus();
            }
            commit = field.lost_focus();
            if commit {
                finish_numeric(ui);
            }
        }
        if label.power.is_none() {
            if appearance_controls {
                style_controls(ui, &mut style);
            }
            if style != label.style {
                // Advance only our own acknowledged edit. Pending coordinates
                // survive, and any other source change still trips the guard.
                if self.execute_result(Command::SetLabelStyle {
                    label_id: label.id,
                    style,
                }) && let Some(draft) = &mut self.label_draft
                    && draft.source == *label
                {
                    draft.source.style = style;
                }
                return;
            }
        }
        let position = position(draft);
        let valid = eda_model::schematic::valid_signal(&draft.name, exact)
            && position.is_some()
            && (label.power.is_none() || valid_name(&draft.name, exact));
        if !valid {
            ui.colored_label(Color32::DARK_RED, "Check net name and anchor coordinates.");
        }
        if (names || location)
            && ui
                .add_enabled(valid, egui::Button::new("Apply Properties"))
                .clicked()
        {
            let command = Command::SetNetLabel {
                label_id: label.id,
                name: Some(draft.name.clone()),
                position,
            };
            if self.execute_result(command) {
                self.label_draft = None;
            }
        } else if commit {
            self.finish_label_name();
        }
        if delete
            && ui
                .button(if label.is_power_flag() {
                    "Delete Power Flag"
                } else if label.power.is_some() {
                    "Delete Power Port"
                } else {
                    "Delete Net Label"
                })
                .clicked()
            && self.execute_result(Command::DeleteNetLabel { label_id: label.id })
        {
            self.selection.replace(None);
            self.label_draft = None;
        }
    }

    fn drag_hotspot(
        &self,
        state: &ProjectState,
        view: &View,
        anchor: Pos2,
        source: &NetLabel,
    ) -> Option<Point> {
        if !self.preferences.wiring.electrical {
            None
        } else if eda_engine::bus::label(state, source) {
            buses::snap(state, view, anchor, self.grid)
        } else {
            schematic_hotspot_radius(
                state,
                view,
                anchor,
                self.snap_step(),
                Some(source.id),
                f32::from(self.preferences.wiring.radius.clamp(1, 64)),
            )
        }
    }

    // The editor owns a disposable frame snapshot. Project only the label list
    // for this paint, preserving order so all automatic captions see the same
    // reservations as after the drop. Restore before selection, snap or edits.
    pub(super) fn paint_label_trial(
        &self,
        painter: &egui::Painter,
        state: &mut ProjectState,
        view: &View,
        pointer: Option<Pos2>,
    ) -> captions::SheetHits {
        let draw = |s: &ProjectState| self.paint_sheet(painter, s, view, &self.selection);
        let Some(pointer) = pointer.filter(|p| view.rect.contains(*p)) else {
            return draw(state);
        };
        let Some(sheet) = state.schematic.sheets.first().map(|s| s.id) else {
            return draw(state);
        };
        let (index, mut label, anchor, attached) = if let Some(d) = &self.label_drag {
            let Some(i) = state.schematic.labels.iter().position(|l| l == &d.source) else {
                return draw(state);
            };
            let anchor = pointer + d.offset;
            let mut trial = d.source.clone();
            trial.style = d.style;
            (
                Some(i),
                trial,
                anchor,
                self.drag_hotspot(state, view, anchor, &d.source),
            )
        } else if self.tool == Tool::Label
            && self.power_port.is_none()
            && !self.placement_paused
            && !self.command_help
        {
            (
                None,
                NetLabel {
                    id: Id::nil(),
                    sheet_id: sheet,
                    position: Point::default(),
                    style: self.label_style,
                    name: self.label.clone(),
                    power: None,
                    global: false,
                    color: None,
                },
                pointer,
                self.wire_hotspot(state, view, pointer),
            )
        } else {
            return draw(state);
        };
        let point = attached.unwrap_or_else(|| view.native(anchor, self.snap_step()));
        label.position = point;
        let connected = attached.is_some()
            && !eda_engine::connectivity::ambiguous_crossing(state, sheet, point);
        let hits = if let Some(i) = index {
            let original = std::mem::replace(&mut state.schematic.labels[i], label);
            let hits = draw(state);
            state.schematic.labels[i] = original;
            hits
        } else {
            state.schematic.labels.push(label);
            let mut hits = draw(state);
            state.schematic.labels.pop();
            hits.labels.retain(|(id, _)| !id.is_nil());
            hits
        };
        hotspot(painter, view.screen(point), connected);
        hits
    }

    pub(super) fn label_allowed(&self, state: &ProjectState, id: Id) -> bool {
        self.allows(id)
            && state.schematic.labels.iter().any(|l| {
                l.id == id
                    && if l.power.is_some() {
                        self.sch_filter.power
                    } else {
                        self.sch_filter.labels
                    }
            })
    }
    pub(super) fn label_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        bounds: &[(Id, Rect)],
    ) -> bool {
        let planting = self.tool == Tool::Label;
        if !self.tab.is_schematic()
            || !(planting
                || self.tool == Tool::Select && (self.sch_filter.labels || self.sch_filter.power))
        {
            self.label_drag = None;
            return false;
        }
        if !planting
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some((id, _)) = bounds.iter().rev().find(|(id, rect)| {
                self.label_allowed(state, *id)
                    && rect.contains(origin)
                    && self.admit_id(state, *id, true)
            })
            && let Some(label) = state.schematic.labels.iter().find(|label| label.id == *id)
        {
            self.selection.replace(Some(*id));
            if label.power.is_some() {
                self.start_power_drag(
                    label,
                    view.screen(label.position) - origin,
                    true,
                    ui.input(|i| i.modifiers.ctrl),
                );
                return true;
            }
            ui.ctx().request_repaint();
            self.label_drag = Some(Drag {
                source: label.clone(),
                offset: view.screen(label.position) - origin,
                style: label.style,
            });
        }
        if !planting
            && self.next_drag_mode.is_some()
            && response.clicked()
            && let Some(at) = response.interact_pointer_pos()
            && let Some((id, _)) = bounds
                .iter()
                .rev()
                .find(|(id, r)| self.label_allowed(state, *id) && r.contains(at))
            && let Some(label) = state
                .schematic
                .labels
                .iter()
                .find(|l| l.id == *id && l.power.is_some())
        {
            self.start_power_drag(
                label,
                view.screen(label.position) - at,
                false,
                ui.input(|i| i.modifiers.ctrl),
            );
            return true;
        }
        let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos())
        else {
            if !ui.input(|i| i.pointer.primary_down()) {
                self.label_drag = None;
            }
            return false;
        };
        if let Some(d) = &self.label_drag {
            // A release lost to a popup or focus change must never turn a held
            // gesture into click-to-place on a later pointer move.
            if ui.input(|i| {
                !i.focused
                    || i.key_pressed(egui::Key::Escape)
                    || i.pointer.secondary_pressed()
                    || !i.pointer.primary_down() && !i.pointer.primary_released()
            }) || !state.schematic.labels.contains(&d.source)
                || response.secondary_clicked()
            {
                self.label_drag = None;
                return true;
            }
            if ui.input(|i| i.pointer.primary_released()) {
                let anchor = pointer + d.offset;
                let point = self
                    .drag_hotspot(state, view, anchor, &d.source)
                    .unwrap_or_else(|| view.native(anchor, self.snap_step()));
                let label = &d.source;
                if response.drag_stopped_by(egui::PointerButton::Primary)
                    && (label.position != point || label.style != d.style)
                    && response.rect.contains(pointer)
                {
                    self.execute(Command::MoveStyledLabel {
                        label_id: label.id,
                        position: coordinate(point),
                        style: d.style,
                    });
                    self.label_draft = None;
                }
                self.label_drag = None;
            }
            return true;
        }
        if planting
            && !self.placement_paused
            && response.hovered()
            && let Some(port) = &self.power_port
        {
            let attached = self.wire_hotspot(state, view, pointer);
            let mut point = attached.unwrap_or_else(|| view.native(pointer, self.snap_step()));
            if ui.input(|i| i.modifiers.alt) {
                let (origin, axis) = self.power_axis.get_or_insert((point, None));
                lock_axis(&mut point, *origin, axis);
            } else {
                self.power_axis = None;
            }
            let at = view.screen(point);
            let color = if attached == Some(point) {
                Color32::from_rgb(15, 103, 55)
            } else {
                Color32::from_rgb(156, 56, 37)
            };
            painter.circle_stroke(at, 5., Stroke::new(1.5, color));
            power_glyph(
                painter,
                at,
                view.camera.scale,
                port,
                &self.label,
                color,
                state.manifest.exact_names(),
            );
        }
        false
    }
}

const STYLES: &[(PowerStyle, &str)] = &[
    (PowerStyle::Ground, "Power Ground"),
    (PowerStyle::AnalogGround, "Signal Ground"),
    (PowerStyle::Chassis, "Chassis"),
    (PowerStyle::Earth, "Earth"),
    (PowerStyle::Bar, "Bar"),
    (PowerStyle::Positive, "Arrow · Positive Rail"),
    (PowerStyle::Negative, "Negative Rail"),
    (PowerStyle::Flag, "ERC Power Flag"),
];

impl DesktopApp {
    fn start_power(&mut self, name: &str, style: PowerStyle) {
        self.start_label();
        self.power_port = Some(PowerPort {
            custom: None,
            style,
            rotation: 0,
            caption_rotation: None,
            caption_offset: None,
            mirrored: false,
            hide_name: false,
        });
        self.label = name.into();
        self.status = "Power Port · Space rotates · X/Y mirror · Tab edits · Esc finishes".into();
    }
    pub(super) fn power_bar(&mut self, ui: &mut egui::Ui) {
        for (name, style) in [("VCC", PowerStyle::Bar), ("GND", PowerStyle::Ground)] {
            let button = active_bar::power_icon(ui, name);
            if button.clicked() {
                self.start_power(name, style);
            }
            button.context_menu(|ui| self.power_presets(ui));
        }
        let dropdown = ui
            .menu_button("  ", |ui| self.power_presets(ui))
            .response
            .on_hover_text("Power Port presets");
        let center = dropdown.rect.center();
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                center + Vec2::new(-4., -2.),
                center + Vec2::new(4., -2.),
                center + Vec2::new(0., 3.),
            ],
            ui.style().interact(&dropdown).fg_stroke.color,
            Stroke::NONE,
        ));
    }
    pub(super) fn power_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Power Port", |ui| self.power_presets(ui));
    }
    fn power_presets(&mut self, ui: &mut egui::Ui) {
        if ui.button("Place Power Port").clicked() {
            self.start_power("VCC", PowerStyle::Bar);
            if let Some((name, port)) = self.preferences.wiring.power_default.clone()
                && port.custom.is_none()
                && port.style != PowerStyle::Custom
            {
                self.label = name;
                self.power_port = Some(port);
            }
            ui.close();
        }
        ui.separator();
        for &(style, title) in STYLES {
            let names: &[&str] = match style {
                PowerStyle::Positive => &["+3V3", "+5V", "AVDD", "DVDD"],
                _ => &[style.default_name()],
            };
            for &name in names {
                if ui.button(format!("{name}   {title}")).clicked() {
                    self.start_power(name, style);
                    ui.close();
                }
            }
        }
    }
}
pub(super) fn lock_axis(point: &mut Point, origin: Point, axis: &mut Option<bool>) {
    if *point != origin {
        if *axis.get_or_insert_with(|| point.x.abs_diff(origin.x) >= point.y.abs_diff(origin.y)) {
            point.y = origin.y;
        } else {
            point.x = origin.x;
        }
    }
}

pub(super) fn name_heading(ui: &mut egui::Ui, exact: bool, global: bool) {
    ui.label("Net Name");
    if exact {
        let scope = if global { "Global" } else { "Sheet-local" };
        ui.label(egui::RichText::new(format!("{scope} · Case-sensitive")).small().strong())
            .on_hover_text("KiCad exact names. Spaces and ~{…} are part of the electrical name. The overline checkbox changes appearance only.");
    }
}
pub(super) fn valid_name(name: &str, exact: bool) -> bool {
    eda_model::schematic::valid_signal(name, exact)
        && (exact || name.trim() == name)
        && (exact || !eda_engine::bus::indexed(name))
}

pub(super) fn appearance(ui: &mut egui::Ui, port: &mut PowerPort) {
    if port.style != PowerStyle::Flag {
        egui::ComboBox::from_label("Style")
            .selected_text(STYLES.iter().find(|(s, _)| *s == port.style).unwrap().1)
            .show_ui(ui, |ui| {
                for &(style, name) in STYLES {
                    if style != PowerStyle::Flag {
                        ui.selectable_value(&mut port.style, style, name);
                    }
                }
            });
    }
    let mut show = !port.hide_name;
    if ui.checkbox(&mut show, "Show name").changed() {
        port.hide_name = !show;
    }
    ui.checkbox(&mut port.mirrored, "Mirrored");
    ui.horizontal_wrapped(|ui| {
        ui.label("Rotation");
        for r in [0, 90, 180, 270] {
            ui.selectable_value(&mut port.rotation, r, format!("{r}°"));
        }
    });
    let (preview, _) = ui.allocate_exact_size(Vec2::new(66., 56.), egui::Sense::hover());
    power_glyph(
        ui.painter(),
        preview.center(),
        6.,
        &PowerPort {
            hide_name: true,
            ..port.clone()
        },
        "",
        ui.visuals().text_color(),
        false,
    );
}

pub(super) fn power_glyph(
    painter: &egui::Painter,
    anchor: Pos2,
    scale: f32,
    port: &PowerPort,
    name: &str,
    color: Color32,
    exact: bool,
) -> (Rect, Rect) {
    use PowerStyle::*;
    if let Some(layout) = eda_engine::power::Layout::new(port, name) {
        let mut bounds = Rect::from_center_size(anchor, Vec2::splat(5.));
        let screen =
            |p: Point| anchor + Vec2::new(p.x as f32, p.y as f32) * (scale / NATIVE_PER_MM);
        let at = |p| screen(layout.offset(p));
        let sym = &layout.art.symbol;
        if port.style == Custom {
            let view = View {
                pcb_origin: None,
                rect: Rect::from_center_size(anchor, Vec2::splat(100000.)),
                camera: Camera {
                    scale,
                    center: Vec2::ZERO,
                    vertical: 1.,
                },
            };
            for g in layout.figures([color.r(), color.g(), color.b()]) {
                if (!g.style.border || g.style.alpha == 0)
                    && g.style.fill.is_none_or(|v| v.alpha == 0)
                {
                    continue;
                }
                bounds = bounds.union(
                    Rect::from_points(&eda_engine::sheet_art::bounds(&g).map(screen))
                        .expand(g.width_mm() as f32 * scale * 0.5),
                );
                drawing::power_figure(painter, &view, &g);
            }
            for g in &sym.artwork {
                let points = g.vertices.iter().copied().map(at).collect::<Vec<_>>();
                let w = (g.width as f32 * scale / NATIVE_PER_MM).max(0.8);
                bounds = bounds.union(Rect::from_points(&points).expand(w / 2.));
                super::super::symbol_art::draw_stroke(painter, g, points, Stroke::new(w, color));
            }
            if let Some(b) = &sym.pins[0].inversion {
                let r = b.radius as f32 * scale / NATIVE_PER_MM;
                painter.circle_stroke(at(b.center), r, Stroke::new((scale * 0.15).max(0.8), color));
                bounds = bounds.union(Rect::from_center_size(at(b.center), Vec2::splat(r * 2.)));
            }
            for (index, (n, c)) in sym
                .annotations
                .iter()
                .zip(&layout.art.annotation_colors)
                .enumerate()
            {
                let alpha = layout
                    .art
                    .annotation_alpha
                    .get(index)
                    .copied()
                    .unwrap_or(255);
                if alpha == 0 {
                    continue;
                }
                bounds = bounds.union(super::super::symbol_art::paint_text(
                    painter,
                    n,
                    at(n.position),
                    n.height as f32 * scale / NATIVE_PER_MM,
                    Some(layout.orientation),
                    c.map(rgb)
                        .unwrap_or(color)
                        .linear_multiply(f32::from(alpha) / 255.),
                ));
            }
        } else {
            bounds = power_glyph(
                painter,
                anchor,
                scale,
                &PowerPort {
                    custom: None,
                    hide_name: true,
                    style: port.style,
                    rotation: port.rotation,
                    mirrored: port.mirrored,
                    caption_offset: None,
                    caption_rotation: None,
                },
                "",
                color,
                exact,
            )
            .0;
        }
        let paint = |(l, alpha): &(eda_engine::parameters::Label, u8)| {
            if *alpha == 0 {
                return Rect::NOTHING;
            }
            symbol_fields::paint(
                painter,
                screen(l.offset),
                scale,
                l,
                l.font
                    .color
                    .map(rgb)
                    .unwrap_or(color)
                    .linear_multiply(f32::from(*alpha) / 255.),
            )
        };
        for l in &layout.labels {
            bounds = bounds.union(paint(l));
        }
        if layout.art.local {
            painter.circle_stroke(
                anchor,
                4.,
                Stroke::new(1.25, Color32::from_rgb(30, 144, 134)),
            );
        }
        return (
            bounds.expand(2.),
            layout.caption.as_ref().map_or(Rect::NOTHING, paint),
        );
    }
    let unit = scale;
    let down = match port.rotation {
        90 => Vec2::X,
        180 => -Vec2::Y,
        270 => -Vec2::X,
        _ => Vec2::Y,
    };
    let right = Vec2::new(down.y, -down.x) * if port.mirrored { -1. } else { 1. };
    let dir = if matches!(port.style, Bar | Positive | Negative | Flag) {
        -down
    } else {
        down
    };
    let at = |x: f32, y: f32| anchor + (right * x + dir * y) * unit;
    let stroke = Stroke::new((unit * 0.22).clamp(1., 3.), color);
    let mut bounds = Rect::from_center_size(anchor, Vec2::splat(5.));
    let mut line = |a, b, c, d| {
        let points = [at(a, b), at(c, d)];
        bounds = bounds.union(Rect::from_two_pos(points[0], points[1]));
        painter.line_segment(points, stroke);
    };
    line(0., 0., 0., 1.6);
    match port.style {
        Custom => return (bounds, Rect::NOTHING),
        Ground | Earth => {
            for (i, w) in [1.35, 0.85, 0.35].into_iter().enumerate() {
                let y = 1.6 + i as f32 * 0.55;
                line(-w, y, w, y);
            }
            if port.style == Earth {
                painter.circle_stroke(at(0., 2.), 1.55 * unit, stroke);
            }
        }
        AnalogGround => {
            line(-1.25, 1.6, 1.25, 1.6);
            line(-1.25, 1.6, 0., 3.);
            line(1.25, 1.6, 0., 3.);
        }
        Chassis => {
            line(-1.1, 1.6, 1.1, 1.6);
            for x in [-1.1, 0., 1.1] {
                line(x, 1.6, x - 0.65, 2.6);
            }
        }
        Bar => line(-1.4, 1.6, 1.4, 1.6),
        Positive | Negative => {
            line(-1., 1.6, 0., 2.6);
            line(0., 2.6, 1., 1.6);
            line(0., 1.6, 0., 2.6);
        }
        Flag => {
            line(0., 1.6, -1.3, 2.25);
            line(-1.3, 2.25, 0., 2.9);
            line(0., 2.9, 1.3, 2.25);
            line(1.3, 2.25, 0., 1.6);
        }
    }
    if port.style == Earth {
        bounds = bounds.union(Rect::from_center_size(at(0., 2.), Vec2::splat(unit * 3.1)));
    }
    if port.hide_name {
        return (bounds.expand(2.), Rect::NOTHING);
    }
    let align = if dir.y > 0. {
        egui::Align2::CENTER_TOP
    } else if dir.y < 0. {
        egui::Align2::CENTER_BOTTOM
    } else if dir.x > 0. {
        egui::Align2::LEFT_CENTER
    } else {
        egui::Align2::RIGHT_CENTER
    };
    let (center, align) = if let Some(offset) = port.caption_offset {
        (
            anchor + (right * offset.x as f32 + down * offset.y as f32) * (scale / NATIVE_PER_MM),
            egui::Align2::CENTER_CENTER,
        )
    } else {
        (at(0., if port.style == Earth { 3.9 } else { 3.5 }), align)
    };
    let text = SheetText::signal(painter, name, scale * 1.8, color, exact);
    let rect = align.anchor_size(center, text.size);
    let rotation = (360 - port.rotation % 360) % 360;
    let rect = captions::paint(
        painter,
        text,
        rect,
        eda_engine::commands::caption_rotation(port.caption_rotation, rotation, port.mirrored),
    );
    (bounds.expand(2.), rect)
}

use eda_model::schematic::LabelStyle;

pub(super) fn increment(name: &mut String, step: u16) {
    if step == 0 {
        return;
    }
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[prefix.len()..];
    if let Some(n) = digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_add(u64::from(step)))
    {
        *name = format!("{prefix}{n:0width$}", width = digits.len());
    }
}

pub(super) fn rotation_controls(ui: &mut egui::Ui, style: &mut LabelStyle) {
    ui.label("Rotation");
    ui.horizontal_wrapped(|ui| {
        for n in [0, 90, 180, 270] {
            ui.selectable_value(&mut style.rotation, (360 - n) % 360, format!("{n}°"));
        }
    });
}
pub(super) fn justification_pad(ui: &mut egui::Ui, fixed: Option<[u8; 2]>) -> Option<[u8; 2]> {
    let mut picked = None;
    ui.vertical(|ui| {
        ui.set_max_width(82.);
        ui.spacing_mut().item_spacing = Vec2::splat(2.);

        for row in 0..3 {
            ui.horizontal(|ui| {
                for col in 0..3 {
                    let a = [col, row];
                    let name = [
                        "Top left",
                        "Top center",
                        "Top right",
                        "Middle left",
                        "Center",
                        "Middle right",
                        "Bottom left",
                        "Bottom center",
                        "Bottom right",
                    ][usize::from(row * 3 + col)];
                    let active = fixed == Some(a);
                    let response = ui
                        .add_sized([25., 23.], egui::Button::new("").selected(active))
                        .on_hover_text(format!(
                            "{name} · attach this point of the text to the anchor"
                        ));
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, active, name)
                    });
                    let center = response.rect.center();
                    let color = ui
                        .style()
                        .interact_selectable(&response, active)
                        .text_color();
                    if a == [1, 1] {
                        ui.painter().circle_filled(center, 2.7, color);
                    } else {
                        let dir = Vec2::new(f32::from(col) - 1., f32::from(row) - 1.).normalized();
                        ui.painter()
                            .arrow(center - dir * 6., dir * 12., Stroke::new(1.6, color));
                    }
                    if response.clicked() {
                        picked = Some(a);
                    }
                }
            });
        }
    });
    picked
}
pub(super) fn style_controls(ui: &mut egui::Ui, style: &mut LabelStyle) {
    ui.checkbox(&mut style.overline, "Negation (overline)");
    let mut height = style.height_um.unwrap_or(2000);
    if ui
        .add(
            egui::DragValue::new(&mut height)
                .range(500..=10000)
                .prefix("Font height ")
                .suffix(" µm"),
        )
        .changed()
    {
        style.height_um = Some(height)
    }
    ui.label("Justification");
    ui.horizontal_wrapped(|ui| {
        if let Some(a) = justification_pad(ui, style.fixed()) {
            style.justify(Some(a));
        }
        if ui
            .selectable_label(style.fixed().is_none(), "Auto")
            .on_hover_text("Use source preferences and avoid nearby text and symbols")
            .clicked()
        {
            style.justify(None);
        }
    });
}

pub(super) fn paint(
    p: &egui::Painter,
    (mut text, bars): (SheetText, &[[f64; 2]]),
    anchor: Pos2,
    style: LabelStyle,
    placement: eda_engine::publishing::LabelPlacement,
    color: Color32,
    scale: f32,
) -> Rect {
    let angle = f32::from(style.rotation).to_radians();
    let rot = egui::emath::Rot2::from_angle(angle);
    let size = Vec2::new(placement.width as f32, placement.height as f32) * scale;
    let [u, v] = placement.origin;
    let origin = anchor + rot * Vec2::new(u as f32, v as f32) * scale;
    let rect = Rect::from_two_pos(origin, origin + rot * size);
    let width = text.shape.galley.size().x;
    if width > size.x && size.x > 0. {
        text.shape
            .transform(egui::emath::TSTransform::from_scaling(size.x / width));
    }
    text.size = size;
    if style.overline {
        p.line_segment(
            [origin, origin + rot * Vec2::X * size.x],
            Stroke::new((size.y * 0.065).max(1.), color),
        );
    } else {
        for &[a, b] in bars {
            p.line_segment(
                [a, b].map(|x| origin + rot * Vec2::X * (x as f32 * size.y)),
                Stroke::new((size.y * 0.065).max(1.), color),
            );
        }
    }
    text.paint(p, origin, angle);
    rect
}

fn position(draft: &LabelDraft) -> Option<Coordinate> {
    let axis = |s: &str| {
        let s = s.trim().to_lowercase();
        let (value, unit) = if let Some(n) = s.strip_suffix("mil") {
            (n, Unit::Mil)
        } else {
            (s.strip_suffix("mm").unwrap_or(&s), Unit::Millimeter)
        };
        eda_model::units::parse_length(value.trim(), unit).ok()
    };
    Some(coordinate(Point::new(axis(&draft.x)?, axis(&draft.y)?)))
}

impl DesktopApp {
    pub(super) fn inline_editor(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        state: &ProjectState,
        hits: &captions::SheetHits,
    ) -> bool {
        if !self.preferences.wiring.in_place
            || self.tool != Tool::Select
            || !self.tab.is_schematic()
            || self.label_drag.is_some()
            || self.dragging
            || !self.selection.pins.is_empty()
            || self.caption_drag.is_some()
            || self.documents.hierarchy.compiled.is_some()
        {
            self.inline_label = None;
            self.last_label_click = None;
            return false;
        }
        let bounds = || {
            hits.captions
                .iter()
                .filter(|h| h.field == captions::CaptionField::Power)
                .map(|h| (h.id, h.rect))
                .chain(hits.labels.iter().copied())
        };
        let selected = self
            .selection
            .single_caption()
            .filter(|k| k.1 == captions::CaptionField::Power && self.sch_filter.admits(k.1))
            .map(|k| k.0)
            .or_else(|| {
                (!self.sch_filter.text.active() && self.selection.captions.is_empty())
                    .then(|| self.selection.single())
                    .flatten()
                    .filter(|&id| self.label_allowed(state, id))
            });
        let now = ui.input(|i| i.time);
        let mut start = false;
        if self.inline_label.is_none()
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
            && let Some(id) = selected
            && let Some(l) =
                state.schematic.labels.iter().find(|l| {
                    l.id == id && !l.is_power_flag() && !l.power_locked() && self.allows(id)
                })
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::F2)
                    || l.power.is_some() && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            })
        {
            if let Some(h) = eda_engine::bus::Harness::fields(&l.name)
                && eda_engine::bus::label(state, l)
            {
                self.edit_harness(id, h);
                return true;
            }
            self.inline_label = Some((l.clone(), l.name.clone()));
            start = true;
        }
        if self.inline_label.is_none()
            && response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let previous = self.last_label_click.take();
            if let Some(id) = self
                .caption_hit(&hits.captions, pointer)
                .filter(|h| h.field == captions::CaptionField::Power)
                .map(|h| h.id)
                .or_else(|| {
                    hits.labels
                        .iter()
                        .rev()
                        .find(|(id, r)| {
                            !self.sch_filter.text.active()
                                && self.allows(*id)
                                && r.contains(pointer)
                                && self.admit_id(state, *id, false)
                        })
                        .map(|x| x.0)
                })
            {
                if selected == Some(id)
                    && !response.double_clicked()
                    && ui.input(|i| i.modifiers.is_none())
                    && previous.is_some_and(|(last, t)| last == id && now - t > 0.45)
                    && let Some(l) = state
                        .schematic
                        .labels
                        .iter()
                        .find(|l| l.id == id && !l.is_power_flag() && !l.power_locked())
                {
                    if let Some(h) = eda_engine::bus::Harness::fields(&l.name)
                        && eda_engine::bus::label(state, l)
                    {
                        self.edit_harness(id, h);
                        return true;
                    }
                    self.inline_label = Some((l.clone(), l.name.clone()));
                    start = true;
                } else {
                    self.last_label_click = Some((id, now));
                }
            }
        }
        let Some((label, mut name)) = self.inline_label.take() else {
            return false;
        };
        let Some((_, r)) = bounds().find(|(id, _)| *id == label.id) else {
            return false;
        };
        if selected != Some(label.id) || !state.schematic.labels.contains(&label) {
            self.status = "Label changed · edit canceled".into();
            return true;
        }
        // The first click outside the field belongs to the edit. Intercept
        // it even over panels, where another command might otherwise run.
        let screen = ui.input(|i| i.content_rect());
        let canvas = self.free.docks.unobscured(response.rect).intersect(screen);
        let size = Vec2::new(r.width().max(150.).min(canvas.width()), 24.);
        let pos = r.min.clamp(canvas.min, (canvas.max - size).max(canvas.min));
        let id = egui::Id::unique(("inline name", label.id));
        let edit = egui::Area::new(id.with("shield"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.set_min_size(screen.size());
                ui.interact(screen, id.with("outside"), Sense::click_and_drag());
                ui.put(
                    Rect::from_min_size(pos, size),
                    egui::TextEdit::singleline(&mut name).id(id),
                )
            })
            .inner;
        if start {
            self.last_label_click = None;
            edit.request_focus();
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(name.chars().count()),
                    )));
                state.store(ui.ctx(), id);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            edit.surrender_focus();
            return true;
        }
        if !start
            && (edit.lost_focus()
                || edit.clicked_elsewhere()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            let exact = state.manifest.exact_names();
            if label.name == name {
                edit.surrender_focus();
                return true;
            }
            if !eda_model::schematic::valid_signal(&name, exact)
                || label.power.is_some() && !valid_name(&name, exact)
            {
                self.status = "Invalid net name · correct it or press Esc".into();
            } else if self.execute_result(Command::SetNetLabel {
                label_id: label.id,
                name: Some(name.clone()),
                position: None,
            }) {
                edit.surrender_focus();
                return true;
            }
            edit.request_focus();
        }
        self.inline_label = Some((label, name));
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamp_hover_reflows_both_aliases_without_editing_or_duplicating() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Lamp.kicad_sch");
        let channel = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/kicad_rules/Channel.kicad_sch"
        ));
        std::fs::write(
            &source,
            format!("{}))", channel.split_once("(instances").unwrap().0),
        )
        .unwrap();
        let (mut s, _) = eda_engine::kicad_project::convert_project(&source).unwrap();
        let path = dir.path().join("Lamp.cfproj");
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.preferences.wiring.electrical = true;
        let revision = app.revision;
        let initial = s.schematic.clone();
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 700.));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera {
                vertical: 1.,
                center: Vec2::new(53., 50.),
                scale: 32.,
            },
        };
        let point = s.schematic.labels[0].position;
        let pin = view.screen(point);
        let render = |app: &DesktopApp, s: &mut ProjectState, pointer| {
            let mut hits = vec![];
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| {
                    hits = app
                        .paint_label_trial(ui.painter(), s, &view, pointer)
                        .labels;
                },
            );
            output.textures_delta.clear();
            let captions = output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(t)
                        if matches!(t.galley.text(), "VCC" | "LOCAL_ALIAS" | "NET") =>
                    {
                        Some((t.galley.text().to_owned(), t.pos, t.angle))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            (hits, captions)
        };
        let original = render(&app, &mut s, None);
        assert_eq!(original.1.len(), 2);
        app.start_label();
        app.label = "NET".into();
        app.label_style.justify(Some([0, 0]));
        let preview = render(&app, &mut s, Some(pin));
        assert_eq!(preview.0.len(), 2);
        assert_ne!(preview.0, original.0);
        assert_eq!(preview.1.len(), 3);
        assert_eq!(s.schematic, initial);
        let mut placed = s.clone();
        placed.schematic.labels.push(NetLabel {
            id: Id::new_v4(),
            name: app.label.clone(),
            global: false,
            style: app.label_style,
            ..s.schematic.labels[0].clone()
        });
        let after = render(&app, &mut placed, None);
        assert_eq!(preview.0, after.0[..2]);
        assert_eq!(preview.1, after.1);
        app.bar_tool(Tool::Select);
        assert_eq!(render(&app, &mut s, Some(pin)), original);
        let source = s.schematic.labels[1].clone();
        let dest = pin + Vec2::new(180., 140.);
        let mut moved = s.clone();
        let label = &mut moved.schematic.labels[1];
        label.style.justify(Some([1, 1]));
        label.style.rotation = 270;
        app.label_drag = Some(Drag {
            source: source.clone(),
            style: label.style,
            offset: Vec2::ZERO,
        });
        label.position = view.native(dest, app.snap_step());
        let projected = render(&app, &mut s, Some(dest));
        assert_eq!(projected.1.len(), 2);
        app.label_drag = None;
        assert_eq!(projected, render(&app, &mut moved, None));
        assert_eq!(render(&app, &mut s, None), original);
        assert_eq!(s.schematic, initial);
        assert_eq!(app.revision, revision);
    }

    #[test]
    fn hotspot_cross_is_gray_when_free_and_red_when_connected() {
        for connected in [true, false] {
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                hotspot(ui.painter(), Pos2::new(40., 40.), connected);
            });
            output.textures_delta.clear();
            let lines: Vec<_> = output
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::LineSegment { points, stroke } => {
                        Some((points[1] - points[0], stroke))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(lines.len(), 4);
            assert!(lines[0].0.y == 0. && lines[1].0.x == 0.);
            for (d, stroke) in &lines[2..] {
                assert_eq!(d.x.abs(), d.y.abs());
                assert!(stroke.width > lines[0].1.width);
                assert_eq!(
                    stroke.color,
                    if connected {
                        Color32::from_rgb(235, 20, 20)
                    } else {
                        Color32::from_gray(185)
                    }
                );
            }
        }
    }

    #[test]
    fn held_label_consumes_reflection_and_escape_and_drops_in_one_edit() {
        use egui::{Event, Key, Modifiers, PointerButton};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Move.cfproj");
        let mut s = eda_engine::fixture::power_io();
        let l = s
            .schematic
            .labels
            .iter_mut()
            .find(|l| l.name == "IO_IN")
            .unwrap();
        l.style.justify(Some([0, 2]));
        let source = l.clone();
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let start = Pos2::new(200., 180.);
        let end = start + Vec2::new(50., 50.);
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600., 400.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    let view = View {
                        pcb_origin: None,
                        rect,
                        camera: Camera {
                            vertical: 1.,
                            center: Vec2::splat(40.),
                            scale: 8.,
                        },
                    };
                    let state = app.state.clone().unwrap();
                    app.label_canvas(
                        ui,
                        &response,
                        ui.painter(),
                        &state,
                        &view,
                        &[(source.id, Rect::from_center_size(start, Vec2::splat(30.)))],
                    );
                },
            )
            .textures_delta
            .clear();
        };
        let key = |k| {
            [true, false]
                .map(|pressed| Event::Key {
                    key: k,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .to_vec()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        for cancel in [true, false] {
            frame(&mut app, vec![Event::PointerMoved(start)]);
            frame(&mut app, vec![button(start, true)]);
            frame(&mut app, vec![Event::PointerMoved(end)]);
            assert!(app.label_drag.is_some());
            if cancel {
                frame(&mut app, key(Key::Space));
                frame(&mut app, key(Key::X));
                assert!(!egui::Popup::is_any_open(&ctx));
                let style = app.label_drag.as_ref().unwrap().style;
                assert_eq!((style.rotation, style.fixed()), (270, Some([0, 0])));
                frame(&mut app, key(Key::Escape));
                assert!(app.label_drag.is_none());
            } else {
                frame(&mut app, key(Key::Y));
                let style = app.label_drag.as_ref().unwrap().style;
                assert_eq!((style.rotation, style.fixed()), (0, Some([0, 0])));
            }
            frame(&mut app, vec![button(end, false)]);
            frame(&mut app, vec![Event::PointerMoved(start)]);
            assert!(app.label_drag.is_none());
            let get = |app: &DesktopApp| {
                app.client
                    .snapshot()
                    .unwrap()
                    .schematic
                    .labels
                    .into_iter()
                    .find(|l| l.id == source.id)
                    .unwrap()
            };
            if !cancel {
                let moved = get(&app);
                assert_ne!(moved.position, source.position);
                assert_eq!(
                    (moved.style.rotation, moved.style.fixed()),
                    (0, Some([0, 0]))
                );
                app.change_history(false);
            }
            assert_eq!(get(&app), source);
        }
    }

    #[test]
    fn justification_keeps_pending_coordinate_and_detects_external_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Style.cfproj");
        let s = eda_engine::fixture::power_io();
        let source = s
            .schematic
            .labels
            .iter()
            .find(|l| l.name == "IO_IN")
            .unwrap();
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            let state = app.state.clone().unwrap();
            let label = state
                .schematic
                .labels
                .iter()
                .find(|l| l.id == source.id)
                .unwrap();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(208., 600.))),
                    events,
                    ..Default::default()
                },
                |ui| app.label_properties(ui, label),
            );
            output.textures_delta.clear();
            output
        };
        let center = |frame: egui::FullOutput| {
            frame.shapes.into_iter().find_map(|s| match s.shape {
                egui::Shape::Circle(c) if (c.radius - 2.7).abs() < 0.1 => Some(c.center),
                _ => None,
            })
        };
        let pos = center(frame(&mut app, vec![])).unwrap();
        app.label_draft.as_mut().unwrap().y = "51".into();
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(center(frame(&mut app, vec![])).is_some());
        let draft = app.label_draft.as_ref().unwrap();
        assert_eq!(draft.y, "51");
        assert_eq!(draft.source.style.fixed(), Some([1, 1]));
        assert_eq!(draft.source.position, source.position);
        app.execute(Command::SetNetLabel {
            label_id: source.id,
            name: Some("OTHER".into()),
            position: None,
        });
        assert!(center(frame(&mut app, vec![])).is_none());
        assert_eq!(app.label_draft.as_ref().unwrap().y, "51");
    }

    #[test]
    fn rotated_alias_hit_rect_and_center_are_independent_of_dpi() {
        let state = eda_engine::fixture::power_io();
        let mut l = state.schematic.labels[0].clone();
        l.power = None;
        l.name = "SENSE1234".into();
        l.style.rotation = 270;
        l.style.overline = true;
        l.style.justify(Some([1, 1]));
        let placement = eda_engine::publishing::LabelLayout::preview(&state, &l);
        let anchor = Pos2::new(300., 300.);
        for dpi in [1., 1.5, 2.] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(dpi);
            ctx.run_ui(Default::default(), |ui| {
                let p = ui.painter();
                for scale in [3., 28.] {
                    let text = sheet_text(
                        p,
                        l.caption(),
                        scale * placement.height as f32,
                        Color32::BLACK,
                    );
                    let r = paint(
                        p,
                        (text, &[]),
                        anchor,
                        l.style,
                        placement,
                        Color32::BLACK,
                        scale,
                    );
                    assert!(r.center().distance(anchor) < 0.001);
                    assert!((r.width() - scale * placement.height as f32).abs() < 0.001);
                    assert!((r.height() - scale * placement.width as f32).abs() < 0.001);
                }
            })
            .textures_delta
            .clear();
        }
    }

    #[test]
    fn stock_rail_directions_and_caption_offsets_respect_rotation() {
        use PowerStyle::*;
        egui::Context::default()
            .run_ui(Default::default(), |ui| {
                let anchor = Pos2::new(200., 200.);
                for style in [
                    Bar,
                    Ground,
                    AnalogGround,
                    Chassis,
                    Earth,
                    Positive,
                    Negative,
                    Flag,
                ] {
                    let mut port = PowerPort {
                        custom: None,
                        mirrored: false,
                        hide_name: false,
                        style,
                        rotation: 0,
                        caption_rotation: None,
                        caption_offset: None,
                    };
                    let draw = |port: &PowerPort| {
                        power_glyph(
                            ui.painter(),
                            anchor,
                            10.,
                            port,
                            style.default_name(),
                            Color32::BLACK,
                            false,
                        )
                    };
                    let (glyph, text) = draw(&port);
                    if matches!(style, Bar | Positive | Negative | Flag) {
                        assert!(text.bottom() < glyph.top() && glyph.center().y < anchor.y);
                    } else {
                        assert!(text.top() > glyph.bottom() && glyph.center().y > anchor.y);
                    }
                    port.rotation = 90;
                    let rotated = draw(&port).0;
                    port.caption_offset = Some(Point::new(NATIVE_PER_MM as i64 * 5, 0));
                    let (unchanged, manual) = draw(&port);
                    assert_eq!(unchanged, rotated);
                    assert!(manual.center().distance(anchor - Vec2::Y * 50.) < 1.);
                }
            })
            .textures_delta
            .clear();
    }

    #[test]
    fn power_placement_keyboard_and_inline_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Power"))
            .unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.preferences.wiring.permanent = true;
        app.preferences.wiring.in_place = true;
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    events,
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
        let key = |app: &mut DesktopApp, key| {
            for pressed in [true, false] {
                frame(
                    app,
                    vec![egui::Event::Key {
                        key,
                        pressed,
                        physical_key: None,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
        };
        app.start_power("VCC", PowerStyle::Bar);
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(Pos2::new(600., 400.))],
        );
        key(&mut app, egui::Key::Tab);
        assert!(app.placement_paused);
        app.label = "+3V3".into();
        key(&mut app, egui::Key::Escape);
        assert!(!app.placement_paused);
        assert!(app.client.snapshot().unwrap().schematic.labels.is_empty());
        key(&mut app, egui::Key::Space);
        key(&mut app, egui::Key::X);
        key(&mut app, egui::Key::Enter);
        key(&mut app, egui::Key::Escape);
        let l = &app.client.snapshot().unwrap().schematic.labels[0];
        assert_eq!(l.name, "+3V3");
        let port = l.power.as_ref().unwrap();
        assert_eq!((port.rotation, port.mirrored), (270, true));
        app.selection.replace(Some(l.id));
        key(&mut app, egui::Key::Enter);
        app.inline_label.as_mut().unwrap().1 = "GND".into();
        key(&mut app, egui::Key::Escape);
        assert!(app.inline_label.is_none());
        assert_eq!(&app.client.snapshot().unwrap().schematic.labels[0], l);
        app.selection.replace(None);
        app.sch_filter.text = captions::Filter::Only(captions::CaptionField::Power);
        app.sch_filter.labels = false;
        app.selection
            .captions
            .insert((l.id, captions::CaptionField::Power));
        key(&mut app, egui::Key::Enter);
        assert_eq!(app.inline_label.as_ref().unwrap().0.id, l.id);
        assert!(app.selection.ids.is_empty());
        app.inline_label.as_mut().unwrap().1 = "VDD".into();
        key(&mut app, egui::Key::Enter);
        assert_eq!(
            app.client.snapshot().unwrap().schematic.labels[0].name,
            "VDD"
        );
        key(&mut app, egui::Key::Escape);
        app.sch_filter.labels = true;
        app.selection.replace(Some(l.id));
        app.preferences.wiring.in_place = false;
        key(&mut app, egui::Key::Enter);
        assert!(app.inline_label.is_none());
    }

    #[test]
    fn repeated_names_keep_padding_and_only_increment_the_suffix() {
        for (start, step, expected) in [
            ("D01", 1, "D02"),
            ("D01", 0, "D01"),
            ("A09", 3, "A12"),
            ("12V", 1, "12V"),
            ("GND", 1, "GND"),
        ] {
            let mut name = start.to_owned();
            increment(&mut name, step);
            assert_eq!(name, expected);
        }
    }
    #[test]
    fn enter_commits_the_selected_label_and_close_reviews_an_unfinished_rename() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("power_io.edaproj");
        let state = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let original = state
            .schematic
            .labels
            .iter()
            .find(|l| l.name == "IO_IN")
            .unwrap()
            .clone();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let render = |app: &mut DesktopApp, input| {
            let label = app
                .state
                .as_ref()
                .unwrap()
                .schematic
                .labels
                .iter()
                .find(|l| l.id == original.id)
                .unwrap()
                .clone();
            ctx.run_ui(input, |ui| app.label_properties(ui, &label))
                .textures_delta
                .clear();
        };
        render(&mut app, egui::RawInput::default());
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("net-label-name", original.id))));
        render(&mut app, egui::RawInput::default());
        app.label_draft.as_mut().unwrap().name = "SENSE".into();
        render(
            &mut app,
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
        );
        let sheet = &app.client.snapshot().unwrap().schematic;
        assert_eq!(
            sheet
                .labels
                .iter()
                .find(|l| l.id == original.id)
                .unwrap()
                .name,
            "SENSE"
        );
        assert_eq!(app.revision.unwrap().sequence, 1);
        app.change_history(false);
        assert!(app.documents.dirty.is_empty());
        render(&mut app, egui::RawInput::default());
        app.label_draft.as_mut().unwrap().name = "PENDING".into();
        app.begin_group_review(&ctx, group::Scope::Exit);
        assert!(app.group.review.is_some());
        assert!(app.documents.dirty.contains(&state.schematic.id));
        assert_eq!(
            app.client
                .snapshot()
                .unwrap()
                .schematic
                .labels
                .iter()
                .find(|l| l.id == original.id)
                .unwrap()
                .name,
            "PENDING"
        );
    }
}

#[test]
fn inline_label_selects_once_and_recovers_without_changing_the_source() {
    use egui::{Event, Key, Modifiers};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("rename.edaproj");
    let mut state = eda_engine::fixture::power_io();
    let l = state
        .schematic
        .labels
        .iter_mut()
        .find(|l| l.power.is_none())
        .unwrap();
    let id = l.id;
    let pos = l.position;
    l.name = "SENSE".into();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.preferences.wiring.in_place = true;
    app.sch_filter.power = false;
    app.selection.replace(Some(id));
    let ctx = egui::Context::default();
    let hits = captions::SheetHits {
        labels: vec![(
            id,
            Rect::from_min_size(Pos2::new(40., 50.), Vec2::new(85., 20.)),
        )],
        ..Default::default()
    };
    let frame = |app: &mut DesktopApp, events| {
        let source = app.state.clone().unwrap();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600., 400.))),
                events,
                ..Default::default()
            },
            |ui| {
                app.editor_keys(ui);
                let r = ui.allocate_response(ui.available_size(), Sense::click());
                app.inline_editor(ui, &r, &source, &hits);
            },
        )
        .textures_delta
        .clear();
    };
    let key = |app: &mut DesktopApp, key| {
        for pressed in [true, false] {
            frame(
                app,
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };
    key(&mut app, Key::F2);
    frame(&mut app, vec![Event::Text("AB".into())]);
    key(&mut app, Key::ArrowLeft);
    frame(&mut app, vec![Event::Text("C".into())]);
    assert_eq!(app.inline_label.as_ref().unwrap().1, "ACB");
    key(&mut app, Key::Escape);
    assert!(app.inline_label.is_none());
    key(&mut app, Key::F2);
    key(&mut app, Key::Backspace);
    key(&mut app, Key::Enter);
    assert!(app.inline_label.as_ref().unwrap().1.is_empty());
    assert!(app.status.contains("Invalid"));
    assert_eq!(app.revision.unwrap().sequence, 0);
    frame(&mut app, vec![Event::Text("SENSE2".into())]);
    for pressed in [true, false] {
        let p = Pos2::new(490., 300.);
        frame(
            &mut app,
            vec![
                Event::PointerMoved(p),
                Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert!(app.inline_label.is_none());
    assert_eq!(app.revision.unwrap().sequence, 1);
    let sheet = &app.client.snapshot().unwrap().schematic;
    let edited = sheet.labels.iter().find(|l| l.id == id).unwrap();
    assert_eq!(edited.name, "SENSE2");
    assert_eq!(edited.position, pos);
    app.selection.replace(Some(id));
    app.sch_filter.labels = false;
    key(&mut app, Key::F2);
    assert!(app.inline_label.is_none());
    app.sch_filter.labels = true;
    app.selection.pick(Some(Id::new_v4()), true);
    key(&mut app, Key::F2);
    assert!(app.inline_label.is_none());
}
