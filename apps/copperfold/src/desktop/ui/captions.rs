use super::*;
pub(super) use eda_engine::commands::CaptionField;
#[derive(Default)]
pub(super) struct SheetHits {
    pub pin_names: Vec<(Id, Id, Rect)>,
    pub labels: Vec<(Id, Rect)>,
    pub captions: Vec<Hit>,
}
pub(super) fn paint(painter: &egui::Painter, text: SheetText, rect: Rect, angle: u16) -> Rect {
    if angle == 0 {
        text.paint(painter, rect.min, 0.);
        return rect;
    }
    let radians = (angle as f32).to_radians();
    let size = text.size;
    text.paint(
        painter,
        rect.center() - egui::emath::Rot2::from_angle(radians) * (size * 0.5),
        radians,
    );
    Rect::from_center_size(
        rect.center(),
        if matches!(angle, 90 | 270) {
            Vec2::new(size.y, size.x)
        } else {
            size
        },
    )
}
#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub center: Point,
    pub manual: bool,
    pub angle: u16,
    pub id: Id,
    pub field: CaptionField,
    pub rect: Rect,
}
pub(super) type Key = (Id, CaptionField);
impl Hit {
    pub(super) fn new(
        view: &View,
        key: Key,
        rect: Rect,
        origin: Point,
        orientation: (u16, bool),
        offset: Option<Point>,
        angle: Option<u16>,
    ) -> Self {
        Self {
            id: key.0,
            field: key.1,
            rect,
            manual: offset.is_some(),
            center: offset.map_or_else(
                || view.native_at_step(rect.center(), 1),
                |d| symbol_world(origin, d, orientation),
            ),
            angle: eda_engine::commands::caption_rotation(angle, orientation.0, orientation.1),
        }
    }
    fn key(&self) -> Key {
        (self.id, self.field)
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Filter {
    #[default]
    Normal,
    All,
    Only(CaptionField),
}
impl Filter {
    pub(super) fn active(self) -> bool {
        self != Self::Normal
    }
}
impl SchematicFilter {
    pub(super) fn admits(self, field: CaptionField) -> bool {
        match self.text {
            Filter::Normal => {
                if field == CaptionField::Power {
                    self.power
                } else {
                    self.components
                }
            }
            Filter::All => true,
            Filter::Only(wanted) => field == wanted,
        }
    }
}
impl Selection {
    pub(super) fn add_captions(
        &mut self,
        hits: &[Hit],
        rect: Rect,
        crossing: bool,
        filter: SchematicFilter,
    ) {
        for h in hits {
            if filter.admits(h.field)
                && (if crossing {
                    rect.intersects(h.rect)
                } else {
                    rect.contains_rect(h.rect)
                })
            {
                self.captions.insert(h.key());
            }
        }
    }
}
pub(super) struct Drag {
    click_to_place: bool,
    members: Vec<(Key, Point, u16)>,
    turn: u16,
    anchor: Point,
    grab: Vec2,
    revision: Option<ProjectRevision>,
}

impl Drag {
    pub(super) fn rotate(&mut self, ui: &egui::Ui) {
        if ui.input(|i| i.key_pressed(egui::Key::Space)) {
            self.turn = (self.turn
                + if ui.input(|i| i.modifiers.shift) {
                    90
                } else {
                    270
                })
                % 360;
        }
    }
    pub(super) fn positions(
        &self,
        ui: &egui::Ui,
        view: &View,
        pointer: Pos2,
        grid: f32,
    ) -> impl Iterator<Item = (Id, CaptionField, Point, u16)> + '_ {
        let step = ui.input(|input| caption_step(&input.events, input.modifiers, grid));
        self.translated(view.native_at_step(pointer + self.grab, step))
    }
    fn translated(
        &self,
        target: Point,
    ) -> impl Iterator<Item = (Id, CaptionField, Point, u16)> + '_ {
        let dx = target.x - self.anchor.x;
        let dy = target.y - self.anchor.y;
        self.members.iter().map(move |&((id, field), p, a)| {
            (
                id,
                field,
                Point::new(p.x + dx, p.y + dy),
                (a + self.turn) % 360,
            )
        })
    }
}

fn caption_step(events: &[egui::Event], current: egui::Modifiers, grid: f32) -> i64 {
    // The modifier keys can come up in the same frame as the mouse button.
    let keys = events
        .iter()
        .rev()
        .find_map(|event| match event {
            egui::Event::PointerButton {
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
                ..
            } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or(current);
    if keys.ctrl && keys.shift {
        1
    } else {
        grid_native_step(grid)
    }
}

impl DesktopApp {
    pub(super) fn auto_text_button(
        &mut self,
        ui: &mut egui::Ui,
        object_id: Id,
        field: CaptionField,
        offset: Option<Point>,
    ) {
        let label = match field {
            CaptionField::Designator => "Auto-position designator",
            CaptionField::Value => "Auto-position value",
            CaptionField::Comment => return,
            CaptionField::Power | CaptionField::Parameter(_) => "Auto-position caption",
        };
        if offset.is_some() && ui.button(label).clicked() {
            self.execute(Command::SetSchematicTextPosition {
                object_id,
                field,
                position: None,
            });
        }
    }
    pub(super) fn caption_filter(&mut self, ui: &mut egui::Ui) {
        use CaptionField::*;
        let old = self.sch_filter.text;
        ui.horizontal_wrapped(|ui| {
            for (mode, text) in [
                (Filter::Normal, "Objects"),
                (Filter::All, "Text only"),
                (Filter::Only(Designator), "Designators"),
                (Filter::Only(Value), "Values"),
                (Filter::Only(Comment), "Comments"),
                (Filter::Only(Power), "Power captions"),
            ] {
                ui.selectable_value(&mut self.sch_filter.text, mode, text);
            }
        });
        if old != self.sch_filter.text {
            self.selection.replace(None);
        }
        if self.sch_filter.text.active() {
            ui.label("Box-select captions or Shift-click to toggle. Comments follow their component. Drag other captions to move them. Choose Objects to resume circuit editing.");
        }
        if !self.selection.captions.is_empty() {
            ui.label(format!(
                "{} captions selected",
                self.selection.captions.len()
            ));
        }
    }
    pub(super) fn paint_caption_selection(&mut self, painter: &egui::Painter, hits: &[Hit]) {
        if self
            .caption_edit
            .draft
            .as_ref()
            .is_some_and(|d| Some(d.key) != self.selection.single_caption())
        {
            self.caption_edit.draft = None;
        }
        if self.caption_drag.is_none() {
            self.caption_edit.hits = hits.to_vec();
        }
        if self.preferences.wiring.mark_manual {
            for h in hits.iter().filter(|h| h.manual) {
                painter.circle_filled(h.rect.left_bottom(), 2., Color32::from_rgb(80, 50, 130));
            }
        }
        if std::mem::take(&mut self.selection.all_captions) {
            self.selection
                .add_captions(hits, Rect::EVERYTHING, false, self.sch_filter);
        }
        let mask = self.documents.filters.get(&self.tab);
        self.selection
            .captions
            .retain(|(id, f)| self.sch_filter.admits(*f) && mask.is_none_or(|m| m.allows(*id)));
        if self.sch_filter.text.active() && self.tool == Tool::Select {
            painter.text(
                painter.clip_rect().left_bottom() + Vec2::new(8., -8.),
                egui::Align2::LEFT_BOTTOM,
                format!(
                    "Text filter · {} selected · Esc to exit",
                    self.selection.captions.len()
                ),
                egui::FontId::proportional(13.),
                Color32::from_rgb(105, 50, 0),
            );
        }
        if self.selection.captions.is_empty() {
            return;
        }
        for h in hits {
            if self.selection.captions.contains(&h.key()) {
                painter.rect_stroke(
                    h.rect.expand(2.),
                    1.,
                    Stroke::new(1.5, Color32::from_rgb(190, 78, 0)),
                    egui::StrokeKind::Outside,
                );
            }
        }
    }
    pub(super) fn caption_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        hits: &[Hit],
    ) -> bool {
        if !self.tab.is_schematic()
            || self.tool != Tool::Select
            || self.dragging
            || self.simulation.is_placing()
            || self.label_drag.is_some()
        {
            self.caption_drag = None;
            return false;
        }
        let primary = egui::PointerButton::Primary;
        let hit = |p| self.caption_target(hits, p, response.drag_started());
        if self.caption_drag.is_none() {
            if response.drag_started_by(primary)
                && let Some(here) = ui.input(|i| i.pointer.press_origin())
                && let Some(h) = hit(here)
            {
                if !self.selection.captions.contains(&h.key()) {
                    self.selection.replace(None);
                    self.selection.captions.insert(h.key());
                }
                if self
                    .selection
                    .captions
                    .iter()
                    .any(|k| k.1 == CaptionField::Comment)
                {
                    self.status = "Comments follow their component · Edit → Copy As Text".into();
                    return true;
                }
                let members = hits
                    .iter()
                    .filter(|item| {
                        item.key() == h.key() || self.selection.captions.contains(&item.key())
                    })
                    .map(|item| (item.key(), item.center, item.angle))
                    .collect::<Vec<_>>();
                if members.len() != self.selection.captions.len() {
                    self.selection.replace(None);
                    return true;
                }
                self.caption_drag = Some(Drag {
                    click_to_place: false,
                    members,
                    anchor: h.center,
                    turn: 0,
                    grab: view.screen(h.center) - here,
                    revision: self.revision,
                });
            } else if let Some(h) = response.hover_pos().and_then(hit) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                if response.clicked_by(primary) {
                    let shift = self.navigation.primary.shift;
                    if self.selection.single_caption() == Some(h.key())
                        && !self.navigation.primary.double
                    {
                        self.selection.replace(None);
                        return true;
                    }
                    if !shift || !self.selection.ids.is_empty() || self.navigation.primary.double {
                        self.selection.replace(None);
                    }
                    if !self.selection.captions.remove(&h.key()) {
                        self.selection.captions.insert(h.key());
                    }
                    self.status = self.caption_title(h.key()).unwrap_or_default();
                    if self.navigation.primary.double {
                        self.reveal(PanelTab::Properties);
                    }
                    return true;
                }
            }
        }
        let Some(drag) = &self.caption_drag else {
            if response.clicked()
                && self.navigation.primary.blocked.get()
                && let Some(key) = self.selection.single_caption()
                && let Some(pos) = response.hover_pos()
                && hits.iter().any(|h| h.key() == key && h.rect.contains(pos))
            {
                self.selection.replace(None);
            }
            return false;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if drag.revision != self.revision
            || ui.input(|i| {
                !i.focused || i.pointer.secondary_pressed() || i.key_pressed(egui::Key::Escape)
            })
        {
            self.caption_drag = None;
        } else if response.drag_stopped_by(primary)
            || drag.click_to_place && response.clicked_by(primary)
        {
            if let Some(pos) = ui
                .input(|i| {
                    i.events.iter().rev().find_map(|event| match event {
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            ..
                        } => Some(*pos),
                        _ => None,
                    })
                })
                .filter(|p| response.rect.contains(*p))
                .map(|p| self.navigation.logical_cursor().unwrap_or(p))
            {
                let placements = drag
                    .positions(ui, view, pos, self.grid)
                    .map(|(id, field, p, a)| (id, field, coordinate(p), a))
                    .collect();
                self.place_captions(placements);
            }
            self.caption_drag = None;
        } else if !drag.click_to_place && !ui.input(|i| i.pointer.primary_down()) {
            self.caption_drag = None;
        }
        true
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub(super) hits: Vec<Hit>,
    draft: Option<Draft>,
    last_click: Option<(Key, f64)>,
    inline: Option<(Key, String)>,
}
impl Editor {
    pub(super) fn pending_edit(&self) -> bool {
        self.inline.is_some()
            || self.draft.as_ref().is_some_and(|d| {
                self.hits.iter().find(|h| h.key() == d.key).is_none_or(|h| {
                    d.x != selection::width_mm(h.center.x)
                        || d.y != selection::width_mm(h.center.y)
                        || d.degrees != (360 - h.angle) % 360
                })
            })
    }
}
struct Draft {
    key: Key,
    x: String,
    y: String,
    degrees: u16,
}

fn length(s: &str) -> Option<i64> {
    schematic_length(s, false)
}

impl Selection {
    pub(super) fn single_caption(&self) -> Option<Key> {
        (self.ids.is_empty() && self.captions.len() == 1)
            .then(|| *self.captions.iter().next().unwrap())
    }
}

impl DesktopApp {
    pub(super) fn clear_caption_edit(&mut self) {
        self.caption_edit = Editor::default();
        self.caption_drag = None;
        self.inline_label = None;
        self.last_label_click = None;
        self.selection.all_captions = false;
        self.selection.captions.clear();
    }
    fn caption_title(&self, (id, field): Key) -> Option<String> {
        let state = self.state.as_ref()?;
        let s = &state.schematic;
        if field == CaptionField::Power {
            let l = s.labels.iter().find(|l| l.id == id)?;
            Some(format!(
                "{} · {} caption · {}, {} mm",
                l.name,
                if l.is_power_flag() { "Flag" } else { "Power" },
                selection::width_mm(l.position.x),
                selection::width_mm(l.position.y)
            ))
        } else {
            let c = s.components.iter().find(|c| c.id == id)?;
            let symbol = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)?;
            let reference = state.symbols.displayed_reference(
                symbol,
                &c.designator,
                self.preferences.numeric_unit_suffix,
            );
            Some(if let CaptionField::Parameter(key) = field {
                let f = eda_engine::parameters::fields(symbol, &c.part_options)
                    .find(|v| v.id == key)?;
                format!("{reference} · {}", f.name)
            } else if field == CaptionField::Comment {
                format!(
                    "{reference} · Comment · {}",
                    c.part_options.visible_comment()?
                )
            } else if field == CaptionField::Value {
                format!("{reference} · Value · {}", c.value)
            } else {
                format!("{reference} · Designator")
            })
        }
    }
    fn place_captions(&mut self, placements: Vec<(Id, CaptionField, Coordinate, u16)>) {
        if placements
            .iter()
            .any(|(_, field, ..)| *field == CaptionField::Comment)
        {
            self.status = "Comments follow their component".into();
            return;
        }
        if placements.is_empty()
            || placements.len() != self.selection.captions.len()
            || !placements.iter().all(|(id, f, _, _)| {
                self.selection.captions.contains(&(*id, *f))
                    && self.allows(*id)
                    && self.sch_filter.admits(*f)
            })
        {
            return;
        }
        let selected = self.selection.captions.clone();
        if self.execute_result(Command::SetSchematicCaptions { placements }) {
            self.selection.captions = selected;
        }
    }
    pub(super) fn hide_selected_field(&mut self) {
        if let Some((id, field)) = self.selection.single_caption()
            && let Some(s) = self.state.clone()
            && let Some(c) = s.schematic.components.iter().find(|v| v.id == id)
            && let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id)
            && let Some(source) = eda_engine::parameters::fields(sym, &c.part_options)
                .find(|v| eda_engine::parameters::role(v) == field)
        {
            let mut f = source.clone();
            if let Some(value) = c.part_options.field_values.get(&f.id) {
                f.value.clone_from(value);
            }
            f.hidden = true;
            if self.execute_result(Command::EditParameter {
                component_id: id,
                field: Box::new(f),
                reset: false,
            }) {
                self.selection.replace(None);
                self.status =
                    "Parameter hidden · restore visibility in component Properties".into();
            }
        }
    }
    pub(super) fn nudge_captions(&mut self, dx: i64, dy: i64) {
        let placements = self
            .caption_edit
            .hits
            .iter()
            .filter(|h| self.selection.captions.contains(&h.key()))
            .map(|h| {
                (
                    h.id,
                    h.field,
                    coordinate(Point::new(h.center.x + dx, h.center.y + dy)),
                    h.angle,
                )
            })
            .collect();
        self.place_captions(placements);
    }
    pub(super) fn caption_properties(&mut self, ui: &mut egui::Ui) {
        let Some((id, field)) = self.selection.single_caption() else {
            self.type_controls(ui);
            for hit in &self.caption_edit.hits {
                if self.selection.captions.contains(&hit.key())
                    && let Some(title) = self.caption_title(hit.key())
                {
                    ui.label(title);
                }
            }
            return;
        };
        let key = (id, field);
        if let Some(title) = self.caption_title(key) {
            ui.strong(title);
        }
        if field == CaptionField::Comment {
            ui.label(
                "Edit → Copy As Text copies this comment. Use component Properties to change it.",
            );
            return;
        }
        if let Some(s) = self.state.clone()
            && let Some(c) = s.schematic.components.iter().find(|c| c.id == id)
            && let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id)
            && let Some(f) = eda_engine::parameters::fields(sym, &c.part_options)
                .find(|v| eda_engine::parameters::role(v) == field)
        {
            if let Some(h) = self.caption_edit.hits.iter().find(|h| h.key() == key)
                && ui
                    .add_enabled(!c.part_options.locked, egui::Button::new("Move"))
                    .clicked()
            {
                self.caption_drag = Some(Drag {
                    click_to_place: true,
                    members: vec![(key, h.center, h.angle)],
                    turn: 0,
                    anchor: h.center,
                    grab: Vec2::ZERO,
                    revision: self.revision,
                });
                self.status =
                    "Click to place · Space or Shift+Space to rotate · Esc to cancel".into();
            }
            self.field_panel(ui, c, sym, f);
            self.type_controls(ui);
            return;
        }
        let Some(h) = self
            .caption_edit
            .hits
            .iter()
            .find(|h| h.key() == key)
            .copied()
        else {
            return;
        };
        if self.state.as_ref().is_some_and(|s| {
            s.schematic
                .components
                .iter()
                .any(|c| c.id == id && c.part_options.locked)
        }) {
            ui.label("Unlock component before editing.");
        } else {
            let mut auto = !h.manual;
            if ui.checkbox(&mut auto, "Auto-position").changed() {
                if auto {
                    self.execute(Command::SetSchematicTextPosition {
                        object_id: id,
                        field,
                        position: None,
                    });
                } else {
                    self.place_captions(vec![(id, field, coordinate(h.center), h.angle)]);
                }
                return;
            }
            if self
                .caption_edit
                .draft
                .as_ref()
                .is_none_or(|d| d.key != key)
            {
                self.caption_edit.draft = Some(Draft {
                    key,
                    x: selection::width_mm(h.center.x),
                    y: selection::width_mm(h.center.y),
                    degrees: (360 - h.angle) % 360,
                });
            }
            let d = self.caption_edit.draft.as_mut().unwrap();
            ui.label("Center from sheet origin (mm or mil)");
            for (label, v) in [("X", &mut d.x), ("Y", &mut d.y)] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.add(
                        egui::TextEdit::singleline(v)
                            .id_salt((key, label))
                            .desired_width(100.),
                    );
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Rotation");
                for a in [0, 90, 180, 270] {
                    ui.selectable_value(&mut d.degrees, a, format!("{a}°"));
                }
            });
            if ui.button("Apply Position").clicked() {
                if let (Some(x), Some(y)) = (length(&d.x), length(&d.y)) {
                    let angle = (360 - d.degrees) % 360;
                    self.place_captions(vec![(id, field, coordinate(Point::new(x, y)), angle)]);
                } else {
                    self.status = "Enter valid X and Y lengths in mm or mil".into();
                }
                return;
            }
        }
        ui.separator();
        self.type_controls(ui);
    }

    pub(super) fn caption_inline(
        &mut self,
        ui: &mut egui::Ui,
        r: &egui::Response,
        state: &ProjectState,
        hits: &[Hit],
    ) -> bool {
        if !self.preferences.wiring.in_place
            || self.tool != Tool::Select
            || !self.tab.is_schematic()
            || self.caption_drag.is_some()
            || self.dragging
            || self.documents.hierarchy.compiled.is_some()
        {
            self.caption_edit.inline = None;
            self.caption_edit.last_click = None;
            return false;
        }
        let single = self.selection.single_caption();
        let clicked = r.clicked() && !r.double_clicked() && ui.input(|i| i.modifiers.is_none());
        let mut delayed = false;
        if r.clicked() {
            let now = ui.input(|i| i.time);
            let picked = r
                .interact_pointer_pos()
                .and_then(|p| self.caption_hit(hits, p))
                .map(Hit::key);
            delayed = clicked
                && picked == single
                && self
                    .caption_edit
                    .last_click
                    .is_some_and(|(k, t)| Some(k) == single && now - t > 0.45);
            self.caption_edit.last_click = picked.map(|k| (k, now));
        }
        let Some(key @ (id, field)) =
            single.filter(|k| !matches!(k.1, CaptionField::Power | CaptionField::Comment))
        else {
            self.caption_edit.inline = None;
            return false;
        };
        let Some(h) = hits.iter().find(|h| h.key() == key) else {
            return false;
        };
        let Some(c) = state.schematic.components.iter().find(|c| c.id == id) else {
            return false;
        };
        let designator = field == CaptionField::Designator;
        let parameter = state
            .symbols
            .symbols
            .iter()
            .find(|v| v.id == c.symbol_id)
            .and_then(|sym| {
                eda_engine::parameters::fields(sym, &c.part_options)
                    .find(|f| field == CaptionField::Parameter(f.id))
            });
        let original = if let Some(f) = parameter {
            c.part_options.field_values.get(&f.id).unwrap_or(&f.value)
        } else if designator {
            &c.designator
        } else {
            &c.value
        };
        let start = self.caption_edit.inline.is_none()
            && (delayed
                || !ui.ctx().egui_wants_keyboard_input()
                    && !egui::Popup::is_any_open(ui.ctx())
                    && ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                            || i.consume_key(egui::Modifiers::NONE, egui::Key::F2)
                    }));
        if start {
            if c.part_options.locked
                || parameter.is_some_and(|f| f.locked)
                || field == CaptionField::Value && c.part_options.lock_value
                || designator
                    && state.schematic.components.iter().any(|v| {
                        v.physical_id() == c.physical_id() && v.part_options.lock_designator
                    })
            {
                self.status = "Component or designator locked".into();
                return true;
            }
            self.caption_edit.inline = Some((key, original.clone()));
        }
        let Some((_, mut value)) = self.caption_edit.inline.take().filter(|(k, _)| *k == key)
        else {
            return false;
        };
        let edit = ui.put(
            Rect::from_min_size(h.rect.min, Vec2::new(h.rect.width().max(150.), 24.)),
            egui::TextEdit::singleline(&mut value).id(egui::Id::unique(("inline caption", key))),
        );
        if start {
            edit.request_focus();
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
            let invalid = value.trim().is_empty()
                || value.contains(char::is_control)
                || value.trim() != value;
            let failed = if invalid {
                self.status = "Enter valid caption text".into();
                true
            } else if &value == original {
                false
            } else {
                let command = if let Some(f) = parameter {
                    let mut f = f.clone();
                    f.value = value.clone();
                    Command::EditParameter {
                        component_id: id,
                        field: Box::new(f),
                        reset: false,
                    }
                } else {
                    Command::SetComponent {
                        component_id: id,
                        designator: designator.then(|| value.clone()),
                        value: (!designator).then(|| value.clone()),
                        footprint_id: None,
                    }
                };
                !self.execute_result(command)
            };
            if failed {
                edit.request_focus();
                self.caption_edit.inline = Some((key, value));
            }
        } else {
            self.caption_edit.inline = Some((key, value));
        }
        true
    }
    pub(super) fn caption_hit<'a>(&self, hits: &'a [Hit], p: Pos2) -> Option<&'a Hit> {
        self.caption_target(hits, p, false)
    }
    fn caption_target<'a>(&self, hits: &'a [Hit], p: Pos2, drag: bool) -> Option<&'a Hit> {
        hits.iter()
            .rev()
            .find(|h| {
                h.rect.contains(p)
                    && self.sch_filter.admits(h.field)
                    && self.allows(h.id)
                    && self.admit(
                        match h.field {
                            CaptionField::Parameter(_) => "Parameter",
                            CaptionField::Designator => "Designator",
                            CaptionField::Power => "Power Port",
                            CaptionField::Value => "Value",
                            CaptionField::Comment => "Comment",
                        },
                        drag && self.selection.captions.contains(&h.key()),
                    )
            })
            .filter(|_| self.sch_filter.text.active() || !self.selection.circuit_hit(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;
    #[test]
    fn caption_properties_parse_lengths_and_reject_bad_units() {
        assert_eq!(length("25.4 mm"), Some(10_000_000));
        assert_eq!(length("-1000mil"), Some(-10_000_000));
        for s in ["", "--10", "NaN", "3m", "1 mm mil"] {
            assert!(length(s).is_none());
        }
    }

    #[test]
    fn caption_only_keyboard_and_mouse_do_not_target_owner() {
        use egui::{Event, Key};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let mut engine = eda_engine::Engine::new(eda_engine::fixture::power_io());
        let parent = engine.snapshot().schematic.sheets[0].id;
        let child = engine
            .execute(
                engine.revision(),
                Command::AddChildSheet {
                    parent,
                    name: "Driver".into(),
                    position: coordinate(Point::new(55_000_000, 37_000_000)),
                },
            )
            .unwrap()
            .changed_object_ids[0];
        let fixture = engine.snapshot();
        let child = fixture.schematic.file_id(
            fixture
                .schematic
                .sheets
                .iter()
                .find(|s| s.id == child)
                .unwrap(),
        );
        eda_format::project_io::save_all(&path, fixture).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.preferences.wiring.in_place = true;
        app.sch_filter.text = Filter::Only(CaptionField::Value);
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 900.))),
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
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        frame(&mut app, vec![]);
        let c = fixture
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "U1")
            .unwrap();
        app.sch_filter.text = Filter::Normal;
        app.selection.replace(Some(c.id));
        app.select_tab(Tab::Child(child));
        assert_eq!(app.tab, Tab::Child(child));
        app.sch_filter.text = Filter::Only(CaptionField::Value);
        app.select_tab(Tab::Schematic);
        assert!(app.selection.ids.is_empty());
        let rev = app.revision;
        app.selection.ids.push(c.id);
        assert!(
            !app.edit_targets_allowed(&Command::DeleteSchematicSelection {
                object_ids: vec![c.id]
            })
        );
        key(&mut app, Key::Delete);
        assert!(app.selection.ids.is_empty());
        assert_eq!(app.revision, rev);
        app.sch_filter.components = false;
        frame(&mut app, vec![]);
        let target = (c.id, CaptionField::Value);
        let hit = app
            .caption_edit
            .hits
            .iter()
            .find(|h| h.key() == target)
            .unwrap();
        let p = hit.rect.center();
        frame(&mut app, vec![Event::PointerMoved(p), pointer(p, true)]);
        frame(&mut app, vec![pointer(p, false)]);
        assert_eq!(app.selection.single_caption(), Some(target));
        let rev = app.revision;
        key(&mut app, Key::Delete);
        key(&mut app, Key::Space);
        assert_eq!(rev, app.revision);
        key(&mut app, Key::F2);
        app.caption_edit.inline.as_mut().unwrap().1 = "Canceled".into();
        key(&mut app, Key::Escape);
        assert_eq!(rev, app.revision);
        app.sch_filter.text = Filter::Only(CaptionField::Value);
        app.selection.captions.insert(target);
        assert!(!app.edit_targets_allowed(&Command::SetComponent {
            component_id: c.id,
            designator: Some("U42".into()),
            value: None,
            footprint_id: None
        }));
        key(&mut app, Key::Enter);
        app.caption_edit.inline.as_mut().unwrap().1 = "Changed".into();
        key(&mut app, Key::Enter);
        let snapshot = app.client.snapshot().unwrap();
        let updated = snapshot
            .schematic
            .components
            .iter()
            .find(|v| v.id == c.id)
            .unwrap();
        assert_eq!(updated.value, "Changed");
        assert_eq!(updated.position, c.position);
        app.select_all_on_sheet();
        frame(&mut app, vec![]);
        assert_eq!(
            app.selection.captions.len(),
            fixture
                .schematic
                .components
                .iter()
                .filter(|c| !c.value.is_empty() && !c.part_options.hide_value)
                .count()
        );
        assert!(app.selection.ids.is_empty());
        let pick = |app: &DesktopApp| {
            *app.caption_edit
                .hits
                .iter()
                .find(|h| h.key() == target)
                .unwrap()
        };
        let p = pick(&app).rect.center();
        let q = p + Vec2::new(40., 32.);
        let rev = app.revision;
        for cancel in [true, false] {
            frame(&mut app, vec![Event::PointerMoved(p), pointer(p, true)]);
            frame(&mut app, vec![Event::PointerMoved(q)]);
            assert!(app.caption_drag.is_some());
            key(&mut app, Key::Space);
            assert_eq!(app.caption_drag.as_ref().unwrap().turn, 270);
            if cancel {
                key(&mut app, Key::Escape);
            }
            frame(&mut app, vec![pointer(q, false)]);
            if cancel {
                assert_eq!(rev, app.revision);
                assert!(app.sch_filter.text.active());
            }
        }
        frame(&mut app, vec![]);
        let h = pick(&app);
        assert_eq!(h.angle, 270);
        let before = h.center;
        app.nudge_captions(20_000, 0);
        frame(&mut app, vec![]);
        assert_eq!(pick(&app).center, Point::new(before.x + 20_000, before.y));
        assert_eq!(pick(&app).angle, 270);
    }

    #[test]
    fn caption_box_selects_fields_independently_and_preserves_spacing() {
        use CaptionField::*;
        let id = eda_engine::fixture::power_io().schematic.components[0].id;
        let hit = |field, x| Hit {
            center: Point::default(),
            manual: false,
            angle: 0,
            id,
            field,
            rect: Rect::from_min_size(Pos2::new(x, 0.), Vec2::splat(10.)),
        };
        let hits = [hit(Designator, 0.), hit(Value, 20.)];
        let mut selected = Selection::default();
        let area = Rect::from_min_max(Pos2::ZERO, Pos2::new(22., 14.));
        let mut filter = SchematicFilter {
            text: Filter::All,
            ..Default::default()
        };
        selected.add_captions(&hits, area, false, filter);
        assert_eq!(selected.captions, HashSet::from([(id, Designator)]));
        selected.add_captions(&hits, area, true, filter);
        assert_eq!(selected.captions.len(), 2);
        assert!(selected.ids.is_empty());
        selected.replace(None);
        filter.text = Filter::Only(Value);
        selected.add_captions(&hits, Rect::EVERYTHING, false, filter);
        assert_eq!(selected.captions, HashSet::from([(id, Value)]));
        let anchor = Point::new(125, 89);
        let drag = Drag {
            click_to_place: false,
            members: vec![
                ((id, Designator), anchor, 0),
                ((id, Value), Point::new(130, 75), 90),
            ],
            anchor,
            turn: 270,
            grab: Vec2::ZERO,
            revision: None,
        };
        let result = drag.translated(Point::new(200, 100)).collect::<Vec<_>>();
        assert_eq!(
            result,
            vec![
                (id, Designator, Point::new(200, 100), 270),
                (id, Value, Point::new(205, 86), 0)
            ]
        );
    }
    #[test]
    fn j4_generated_connector_eyes_alias_and_body() {
        use eda_model::schematic::{PinDisplay, PinFunction, PinGraphic};
        let state = eda_engine::fixture::power_io();
        let c = &state.schematic.components[0];
        let mut symbol = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .unwrap()
            .clone();
        let pin = &symbol.pins[0];
        let id = pin.id;
        symbol
            .display
            .pin_functions
            .entry(id)
            .or_default()
            .alternatives
            .push(PinFunction {
                name: "ALT".into(),
                electrical_type: pin.electrical_type,
                graphic: PinGraphic::InvertedClock,
            });
        let mut options = c.part_options.clone();
        let view = View {
            pcb_origin: None,
            rect: Rect::from_center_size(Pos2::new(300., 300.), Vec2::splat(600.)),
            camera: Camera {
                center: Vec2::ZERO,
                vertical: 1.,
                scale: 14.,
            },
        };
        for (active, name, number) in [
            (false, true, true),
            (true, true, false),
            (true, false, false),
        ] {
            let a = options.pin_assignments.entry("1".into()).or_default();
            a.active = active.then(|| "ALT".into());
            a.display = Some(PinDisplay::Literal("VIN/VCLK".into()));
            a.show_name = Some(name);
            a.show_number = Some(number);
            let mut out = egui::Context::default().run_ui(Default::default(), |ui| {
                let (labels, _, _, hits) = draw_symbol_with_leads(
                    ui.painter(),
                    &view,
                    &symbol,
                    Point::new(0, 0),
                    (0, false),
                    ("", "", Some(&options)),
                    (None, None),
                );
                assert_eq!(labels.len(), 1 + usize::from(name) + usize::from(number));
                assert_eq!(hits.len(), usize::from(name));
                if active && name {
                    let rendered = eda_engine::pin_functions::placed(&symbol, Some(&options));
                    let clock = rendered
                        .artwork
                        .iter()
                        .find(|g| g.vertices.len() == 3)
                        .unwrap();
                    let peak = view.screen(clock.vertices[1]);
                    let left = view.screen(symbol_body_corners(&symbol)[0]);
                    assert!(hits[0].1.left() > left.x);
                    assert!(
                        hits[0].1.right() < peak.x,
                        "{:?} overlaps clock at {peak:?}",
                        hits[0]
                    );
                }
            });
            out.textures_delta.clear();
            assert!(out.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Path(path) if path.closed&&path.points.len()==4)
            ));
        }
    }

    #[test]
    fn caption_clearance_at_resistor_and_base_wire_approaches() {
        use eda_engine::generic::{SymbolMode, family};
        egui::Context::default()
            .run_ui(Default::default(), |ui| {
                let origin = Point::new(0, 0);
                for (key, pin, rotation, name, value) in [
                    ("r", 1, (90, false), "R1", "100k"),
                    ("r", 1, (270, true), "R3", "4.7k"),
                    ("npn", 0, (0, false), "Q1", "NPN"),
                    ("npn", 0, (0, true), "Q2", "NPN"),
                ] {
                    let symbol = family(key).unwrap().draft().part().unwrap().symbol;
                    let at = symbol_world(origin, symbol.pins[pin].position, rotation);
                    let below = Point::new(at.x, at.y + 8_000_000);
                    let mut sch = eda_engine::fixture::empty_project("leads").schematic;
                    let sheet = sch.sheets[0].id;
                    sch.wires.push(eda_model::schematic::Wire {
                        id: Id::new_v4(),
                        sheet_id: sheet,
                        vertices: vec![Point::new(9_000_000, below.y), below, at],
                        width_um: None,
                        color: None,
                    });
                    let index = eda_engine::alignment::PinLeads::new(&sch);
                    for scale in [2.5, 14.] {
                        let view = View {
                            pcb_origin: None,
                            rect: Rect::from_center_size(Pos2::ZERO, Vec2::splat(800.)),
                            camera: Camera {
                                center: Vec2::ZERO,
                                vertical: 1.,
                                scale,
                            },
                        };
                        let wire = Rect::from_two_pos(view.screen(at), view.screen(below))
                            .expand(0.125 * scale);
                        for mode in [SymbolMode::Ansi, SymbolMode::Iec] {
                            let options = eda_model::schematic::PartOptions {
                                symbol_mode: mode,
                                ..Default::default()
                            };
                            let (numbers, fields, _, _) = draw_symbol_with_leads(
                                ui.painter(),
                                &view,
                                &symbol,
                                origin,
                                rotation,
                                (name, value, Some(&options)),
                                (None, Some((sheet, &index))),
                            );
                            for field in fields.map(Option::unwrap) {
                                assert!(
                                    !field.intersects(wire),
                                    "{name} {mode:?} {scale} {field:?} {wire:?}"
                                );
                                assert!(numbers.iter().all(|n| !field.intersects(*n)));
                            }
                        }
                    }
                }
            })
            .textures_delta
            .clear();
    }

    #[test]
    fn caption_comment_avoids_wire_with_hidden_or_visible_value() {
        let symbol = eda_engine::generic::family("r")
            .unwrap()
            .draft()
            .part()
            .unwrap()
            .symbol;
        let at = symbol_world(Point::default(), symbol.pins[1].position, (90, false));
        let end = Point::new(at.x, at.y + 8_000_000);
        let mut sch = eda_engine::fixture::empty_project("comments").schematic;
        let sheet = sch.sheets[0].id;
        sch.wires.push(eda_model::schematic::Wire {
            id: Id::new_v4(),
            sheet_id: sheet,
            vertices: vec![at, end],
            width_um: None,
            color: None,
        });
        let index = eda_engine::alignment::PinLeads::new(&sch);
        for hide_value in [false, true] {
            let view = View {
                pcb_origin: None,
                rect: Rect::from_center_size(Pos2::new(300., 300.), Vec2::splat(600.)),
                camera: Camera {
                    center: Vec2::ZERO,
                    vertical: 1.,
                    scale: 10.,
                },
            };
            let options = eda_model::schematic::PartOptions {
                hide_value,
                comment: Some("LongComment".into()),
                ..Default::default()
            };
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                draw_symbol_with_leads(
                    ui.painter(),
                    &view,
                    &symbol,
                    Point::default(),
                    (90, false),
                    ("R1", "1k", Some(&options)),
                    (None, Some((sheet, &index))),
                );
            });
            output.textures_delta.clear();
            let bounds = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(t) if t.galley.text() == "LongComment" => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap();
            assert!(
                !bounds
                    .intersects(Rect::from_two_pos(view.screen(at), view.screen(end)).expand(1.25))
            );
        }
    }

    #[test]
    fn caption_bounds_stay_in_sheet_units_from_overview_to_detail() {
        use eda_model::schematic::{PowerPort, PowerStyle};
        let state = eda_engine::fixture::power_io();
        let c = state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "U1")
            .unwrap();
        let symbol = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .unwrap();
        let options = eda_model::schematic::PartOptions {
            value_offset: Some(Point::new(8_000_000, 0)),
            ..Default::default()
        };
        let port = PowerPort {
            custom: None,
            mirrored: false,
            hide_name: false,
            style: PowerStyle::Ground,
            rotation: 0,
            caption_rotation: None,
            caption_offset: Some(Point::new(0, 3_000_000)),
        };
        egui::Context::default()
            .run_ui(Default::default(), |ui| {
                let measure = |scale| {
                    let view = View {
                        pcb_origin: None,
                        rect: Rect::from_center_size(Pos2::ZERO, Vec2::splat(800.)),
                        camera: Camera {
                            center: Vec2::ZERO,
                            vertical: 1.,
                            scale,
                        },
                    };
                    let (_, fields) = draw_symbol(
                        ui.painter(),
                        &view,
                        symbol,
                        Point::new(0, 0),
                        (0, false),
                        ("U1", "LM7805CT/NOPB", Some(&options)),
                        Some(Color32::BLACK),
                    );
                    let (_, caption) = net_labels::power_glyph(
                        ui.painter(),
                        Pos2::ZERO,
                        scale,
                        &port,
                        "AGND",
                        Color32::BLACK,
                        false,
                    );
                    [fields[0].unwrap(), fields[1].unwrap(), caption]
                        .map(|r| [r.min.to_vec2() / scale, r.max.to_vec2() / scale])
                };
                let reference = measure(20.);
                for scale in [0.8, 3.9, 8.5, 42., 150.] {
                    for (a, b) in measure(scale)
                        .into_iter()
                        .flatten()
                        .zip(reference.into_iter().flatten())
                    {
                        assert!((a - b).length() < 0.001, "{a:?} vs {b:?} at {scale}");
                    }
                    let text =
                        sheet_text(ui.painter(), "LM7805CT/NOPB", scale * 2., Color32::BLACK);
                    assert!((text.shape.galley.size().x - text.size.x).abs() <= 0.51);
                }
            })
            .textures_delta
            .clear();
    }

    #[test]
    fn free_caption_drag_tracks_both_modifiers_until_mouse_release() {
        let grid = 0.5;
        let step = grid_native_step(grid);
        let held = Modifiers::CTRL | Modifiers::SHIFT;
        let free = Modifiers::NONE;
        for keys in [free, Modifiers::CTRL, Modifiers::SHIFT, held, free] {
            assert_eq!(
                caption_step(&[], keys, grid),
                if keys == held { 1 } else { step }
            );
        }
        let release = |modifiers| egui::Event::PointerButton {
            pos: Pos2::ZERO,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers,
        };
        assert_eq!(caption_step(&[release(held)], free, grid), 1);
        assert_eq!(caption_step(&[release(free)], held, grid), step);
    }
}
