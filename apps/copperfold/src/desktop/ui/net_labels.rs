use super::*;
use eda_model::{
    NetLabel,
    schematic::{PowerPort, PowerStyle},
};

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
        self.tool = Tool::Label;
        self.status = "Net Label · Tab to set name · click to place · Esc to finish".into();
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
        if draft.name.trim().is_empty() {
            draft.name.clone_from(&draft.source.name);
            self.status = "Net name cannot be empty. Original name restored.".into();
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
        self.auto_text_button(
            ui,
            label.id,
            captions::CaptionField::Power,
            label.power.and_then(|p| p.caption_offset),
        );
        if label.global && label.power.is_none() {
            ui.menu_button("Convert to Power Port", |ui| {
                for &(style, title) in STYLES {
                    if style != PowerStyle::Flag && ui.button(title).clicked() {
                        self.execute(Command::SetPowerPort {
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
        if let Some(mut port) = label.power {
            appearance(ui, &mut port);
            if Some(port) != label.power {
                self.execute(Command::SetPowerPort {
                    label_id: label.id,
                    style: Some(port.style),
                    rotation: Some(port.rotation),
                    position: None,
                    name: None,
                });
                return;
            }
        }
        if label.power.is_none() {
            let mut style = label.style;
            style_controls(ui, &mut style);
            if style != label.style {
                self.execute(Command::SetLabelStyle {
                    label_id: label.id,
                    style,
                });
                return;
            }
        }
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
        if label.is_power_flag() {
            ui.label("ERC only · no net name");
        } else {
            ui.label("Net Name");
        }
        let field = ui
            .add_enabled(
                !label.is_power_flag(),
                egui::TextEdit::singleline(&mut draft.name)
                    .id(egui::Id::unique(("net-label-name", label.id))),
            )
            .on_hover_text("Enter or Tab to apply. Esc cancels the name edit.");
        if (field.has_focus() || field.lost_focus())
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            draft.name.clone_from(&label.name);
            field.surrender_focus();
        }
        ui.label("Anchor X (mm)");
        ui.text_edit_singleline(&mut draft.x);
        ui.label("Anchor Y (mm)");
        ui.text_edit_singleline(&mut draft.y);
        ui.weak("Override either coordinate with a mil or mm suffix.");
        let position = position(draft);
        let valid = !draft.name.trim().is_empty() && position.is_some();
        if ui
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
        } else if field.lost_focus() {
            self.finish_label_name();
        }
        if ui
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
            || !(planting || self.tool == Tool::Select && self.sch_filter.labels)
        {
            self.label_drag = None;
            return false;
        }
        if !planting
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some((id, _)) = bounds
                .iter()
                .rev()
                .find(|(id, rect)| self.allows(*id) && rect.contains(origin))
            && let Some(label) = state.schematic.labels.iter().find(|label| label.id == *id)
        {
            self.selection.replace(Some(*id));
            self.label_drag = Some((label.clone(), view.screen(label.position) - origin));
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
        let (name, anchor) = if let Some((label, offset)) = &self.label_drag {
            if !state.schematic.labels.contains(label) || response.secondary_clicked() {
                self.label_drag = None;
                return true;
            }
            (label.name.as_str(), pointer + *offset)
        } else if planting && !self.placement_paused && response.hovered() {
            (self.label.as_str(), pointer)
        } else {
            return false;
        };
        let attached = if !self.preferences.wiring.electrical {
            None
        } else if eda_engine::bus::indexed(name) {
            buses::snap(state, view, anchor, self.grid)
        } else {
            schematic_hotspot_radius(
                state,
                view,
                anchor,
                self.snap_step(),
                self.label_drag.as_ref().map(|(l, _)| l.id),
                f32::from(self.preferences.wiring.radius.clamp(1, 64)),
            )
        };
        let point = attached.unwrap_or_else(|| view.native(anchor, self.snap_step()));
        let at = view.screen(point);
        let color = if attached.is_some() {
            Color32::from_rgb(15, 103, 55)
        } else {
            Color32::from_rgb(156, 56, 37)
        };
        painter.circle_stroke(at, 5., Stroke::new(1.5, color));
        if let Some(port) = self
            .label_drag
            .as_ref()
            .map_or(self.power_port, |(l, _)| l.power)
        {
            power_glyph(painter, at, view.camera.scale, port, name, color);
        } else {
            let style = self
                .label_drag
                .as_ref()
                .map_or(self.label_style, |(l, _)| l.style);
            let text = sheet_text(
                painter,
                name,
                view.camera.scale * f32::from(style.height_um.unwrap_or(2000)) / 1000.,
                color,
            );
            paint(painter, text, at, style, 0., color, |r| {
                label_ink_penalty(r, state, view, &[]) as f32
            });
        }
        if let Some((label, _)) = &self.label_drag {
            if response.drag_stopped_by(egui::PointerButton::Primary) {
                if label.position != point && response.rect.contains(pointer) {
                    self.execute(Command::SetNetLabel {
                        label_id: label.id,
                        name: None,
                        position: Some(coordinate(point)),
                    });
                    self.label_draft = None;
                }
                self.label_drag = None;
            }
            return true;
        }
        false
    }
}

const STYLES: &[(PowerStyle, &str)] = &[
    (PowerStyle::Ground, "Power Ground"),
    (PowerStyle::AnalogGround, "Signal Ground"),
    (PowerStyle::Chassis, "Chassis"),
    (PowerStyle::Earth, "Earth"),
    (PowerStyle::Positive, "Positive Rail"),
    (PowerStyle::Negative, "Negative Rail"),
    (PowerStyle::Flag, "ERC Power Flag"),
];

impl DesktopApp {
    pub(super) fn power_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Power Port", |ui| {
            for &(style, title) in STYLES {
                let names: &[&str] = match style {
                    PowerStyle::Positive => &["+3V3", "+5V", "HVAC_5V", "COIL_5V"],
                    _ => &[style.default_name()],
                };
                for &name in names {
                    if ui.button(format!("{name}   {title}")).clicked() {
                        self.start_label();
                        self.power_port = Some(PowerPort {
                            caption_offset: None,
                            style,
                            rotation: 0,
                        });
                        self.label = name.into();
                        self.status = format!("{title} · Space rotates · Tab edits · Esc finishes");
                        ui.close();
                    }
                }
            }
        });
    }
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
    ui.horizontal(|ui| {
        ui.label("Rotation");
        for r in [0, 90, 180, 270] {
            ui.selectable_value(&mut port.rotation, r, format!("{r}°"));
        }
    });
}

pub(super) fn power_glyph(
    painter: &egui::Painter,
    anchor: Pos2,
    scale: f32,
    port: PowerPort,
    name: &str,
    color: Color32,
) -> (Rect, Rect) {
    use PowerStyle::*;
    let unit = scale;
    let down = match port.rotation {
        90 => Vec2::X,
        180 => -Vec2::Y,
        270 => -Vec2::X,
        _ => Vec2::Y,
    };
    let right = Vec2::new(down.y, -down.x);
    let dir = if matches!(port.style, Positive | Negative | Flag) {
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
    let text = sheet_text(painter, name, scale * 1.8, color);
    let rect = align.anchor_size(center, text.size);
    text.paint(painter, rect.min, 0.);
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

pub(super) fn style_controls(ui: &mut egui::Ui, style: &mut LabelStyle) {
    ui.horizontal_wrapped(|ui| {
        for n in [0, 90, 180, 270] {
            ui.selectable_value(&mut style.rotation, (360 - n) % 360, format!("{n}°"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (v, name) in [(None, "Auto"), (Some(false), "Left"), (Some(true), "Right")] {
            ui.selectable_value(&mut style.right, v, name);
        }
    });
    ui.checkbox(&mut style.below, "Below anchor");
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
}

pub(super) fn paint(
    p: &egui::Painter,
    text: SheetText,
    anchor: Pos2,
    style: LabelStyle,
    gap: f32,
    color: Color32,
    penalty: impl Fn(Rect) -> f32,
) -> Rect {
    let angle = f32::from(style.rotation).to_radians();
    let rot = egui::emath::Rot2::from_angle(angle);
    let size = text.size;
    let layout = |right: bool| {
        let origin = anchor
            + rot
                * Vec2::new(
                    if right { -size.x } else { 0. },
                    if style.below { gap } else { -size.y - gap },
                );
        (origin, Rect::from_two_pos(origin, origin + rot * size))
    };
    let (origin, rect) = layout(
        style
            .right
            .unwrap_or_else(|| penalty(layout(true).1) < penalty(layout(false).1)),
    );
    if style.overline {
        p.line_segment(
            [origin, origin + rot * Vec2::X * size.x],
            Stroke::new(1., color),
        );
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
        bounds: &[(Id, Rect)],
    ) -> bool {
        if !self.preferences.wiring.in_place
            || self.tool != Tool::Select
            || !self.tab.is_schematic()
            || !self.sch_filter.labels
        {
            self.inline_label = None;
            self.last_label_click = None;
            return false;
        }
        let now = ui.input(|i| i.time);
        let mut start = false;
        if self.inline_label.is_none()
            && response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let previous = self.last_label_click.take();
            if let Some((id, _)) = bounds
                .iter()
                .rev()
                .find(|(id, r)| self.allows(*id) && r.contains(pointer))
            {
                if self.selection.single() == Some(*id)
                    && previous.is_some_and(|(last, t)| last == *id && now - t > 0.45)
                    && let Some(l) = state
                        .schematic
                        .labels
                        .iter()
                        .find(|l| l.id == *id && l.power.is_none())
                {
                    self.inline_label = Some((l.clone(), l.name.clone()));
                    start = true;
                } else {
                    self.last_label_click = Some((*id, now));
                }
            }
        }
        let Some((label, mut name)) = self.inline_label.take() else {
            return false;
        };
        let Some((_, r)) = bounds.iter().find(|(id, _)| *id == label.id) else {
            return false;
        };
        if !state.schematic.labels.contains(&label) {
            self.status = "Label changed · edit canceled".into();
            return true;
        }
        let edit = ui.put(
            Rect::from_min_size(r.min, Vec2::new(r.width().max(150.), 24.)),
            egui::TextEdit::singleline(&mut name).id(egui::Id::unique(("inline name", label.id))),
        );
        if start {
            edit.request_focus()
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
            if label.name != name {
                self.execute(Command::SetNetLabel {
                    label_id: label.id,
                    name: Some(name),
                    position: None,
                })
            }
        } else {
            self.inline_label = Some((label, name))
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_rail_directions_and_caption_offsets_respect_rotation() {
        use PowerStyle::*;
        egui::Context::default()
            .run_ui(Default::default(), |ui| {
                let anchor = Pos2::new(200., 200.);
                for style in [
                    Ground,
                    AnalogGround,
                    Chassis,
                    Earth,
                    Positive,
                    Negative,
                    Flag,
                ] {
                    let mut port = PowerPort {
                        style,
                        rotation: 0,
                        caption_offset: None,
                    };
                    let draw = |port| {
                        power_glyph(
                            ui.painter(),
                            anchor,
                            10.,
                            port,
                            style.default_name(),
                            Color32::BLACK,
                        )
                    };
                    let (glyph, text) = draw(port);
                    if matches!(style, Positive | Negative | Flag) {
                        assert!(text.bottom() < glyph.top() && glyph.center().y < anchor.y);
                    } else {
                        assert!(text.top() > glyph.bottom() && glyph.center().y > anchor.y);
                    }
                    port.rotation = 90;
                    let rotated = draw(port).0;
                    port.caption_offset = Some(Point::new(NATIVE_PER_MM as i64 * 5, 0));
                    let (unchanged, manual) = draw(port);
                    assert_eq!(unchanged, rotated);
                    assert!(manual.center().distance(anchor - Vec2::Y * 50.) < 1.);
                }
            })
            .textures_delta
            .clear();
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
