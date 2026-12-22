//! Direct placement and graphical editing of copper on the two signal layers.
use super::*;
use eda_model::pcb::{CopperKind, FixedCopper};

#[derive(Default)]
pub(super) struct Editor {
    placement: Option<Placement>,
    selected: Option<Id>,
    drag: Option<Drag>,
    properties: Option<(FixedCopper, FixedCopper)>,
}
impl Editor {
    pub(super) fn pending_edit(&self) -> bool {
        self.placement.is_some()
            || self.drag.is_some()
            || self
                .properties
                .as_ref()
                .is_some_and(|(old, edited)| old != edited)
    }
}
struct Placement {
    item: FixedCopper,
    auto: bool,
    style: CornerStyle,
    forward: bool,
    steps: Vec<usize>,
}
impl Placement {
    fn append(&self, cursor: Point) -> Vec<Point> {
        let mut points = self.item.vertices.clone();
        if let Some(&a) = points.last() {
            if self.item.kind == CopperKind::Fill {
                return FixedCopper::rectangle(a, cursor);
            }
            points.extend(corner_path(a, cursor, self.style, self.forward));
        } else {
            points.push(cursor);
        }
        points
    }
}
#[derive(Clone, Copy)]
enum Handle {
    Body,
    Vertex(usize),
    Edge(usize),
}
struct Drag {
    old: FixedCopper,
    handle: Handle,
    anchor: Point,
    copy: bool,
}
impl Drag {
    fn preview(&self, at: Point) -> FixedCopper {
        let mut result = self.old.clone();
        let v = &mut result.vertices;
        let delta = Point::new(at.x - self.anchor.x, at.y - self.anchor.y);
        let shift = |p: &mut Point| {
            p.x += delta.x;
            p.y += delta.y;
        };
        match self.handle {
            Handle::Body => v.iter_mut().for_each(shift),
            Handle::Vertex(i) => {
                v[i] = at;
                if result.kind == CopperKind::Fill {
                    if i % 2 == 0 {
                        *v = FixedCopper::rectangle(v[0], v[2]);
                    } else {
                        *v = FixedCopper::rectangle(
                            Point::new(v[3].x, v[1].y),
                            Point::new(v[1].x, v[3].y),
                        );
                    }
                }
            }
            Handle::Edge(i) if result.kind == CopperKind::Fill => {
                for j in [i, (i + 1) % 4] {
                    if i % 2 == 0 {
                        v[j].y = at.y;
                    } else {
                        v[j].x = at.x;
                    }
                }
            }
            Handle::Edge(i) => v.insert(i + 1, at),
        }
        result
    }
}
fn name(kind: CopperKind) -> &'static str {
    match kind {
        CopperKind::Fill => "Fill",
        CopperKind::Region => "Solid Region",
        CopperKind::Teardrop => "Teardrop",
    }
}
pub(super) fn label(s: &ProjectState, n: Option<Id>) -> &str {
    s.pcb
        .nets
        .iter()
        .find(|v| Some(v.id) == n)
        .map_or("No Net", |v| &v.name)
}
fn command(item: &FixedCopper, new: bool, auto: bool) -> Command {
    Command::SetFixedCopper {
        object_id: (!new).then_some(item.id),
        kind: item.kind,
        layer: item.layer,
        vertices: item.vertices.clone(),
        net_id: item.net_id,
        auto_net: auto,
        locked: item.locked,
    }
}
fn screen(item: &FixedCopper, v: &View) -> Vec<Pos2> {
    item.vertices.iter().map(|&p| v.screen(p)).collect()
}
fn handles(pts: &[Pos2]) -> impl Iterator<Item = (Pos2, Handle)> + '_ {
    pts.iter()
        .enumerate()
        .map(|(i, &p)| (p, Handle::Vertex(i)))
        .chain(
            pts.iter()
                .enumerate()
                .map(|(i, &p)| (p.lerp(pts[(i + 1) % pts.len()], 0.5), Handle::Edge(i))),
        )
}
fn outline(p: &egui::Painter, pts: Vec<Pos2>, color: Color32) {
    if pts.len() > 1 {
        p.add(egui::Shape::closed_line(pts, Stroke::new(1.6, color)));
    }
}
pub(super) fn dimension(ui: &mut egui::Ui, n: &mut i64) {
    let mut mm = *n as f64 / NATIVE_PER_MM as f64;
    if ui
        .add(
            egui::DragValue::new(&mut mm)
                .range(-100000.0..=100000.0)
                .speed(0.025)
                .max_decimals(4)
                .suffix(" mm"),
        )
        .changed()
    {
        *n = (mm * NATIVE_PER_MM as f64).round() as i64;
    }
}
fn fields(
    ui: &mut egui::Ui,
    s: &ProjectState,
    item: &mut FixedCopper,
    mut auto: Option<&mut bool>,
) {
    ui.strong(name(item.kind));
    ui.horizontal(|ui| {
        for layer in s.pcb.board.layers() {
            ui.selectable_value(&mut item.layer, layer, s.pcb.board.title(layer));
        } //"Bottom Layer");
    });
    let automatic = auto.as_deref().copied().unwrap_or(false);
    egui::ComboBox::from_id_salt("fixed-net")
        .selected_text(if automatic {
            "Auto · adopt on contact"
        } else {
            label(s, item.net_id)
        })
        .show_ui(ui, |ui| {
            if let Some(a) = auto.as_deref_mut()
                && ui
                    .selectable_label(automatic, "Auto · adopt on contact")
                    .clicked()
            {
                *a = true;
                item.net_id = None;
            }
            for n in std::iter::once(None).chain(s.pcb.nets.iter().map(|n| Some(n.id))) {
                if ui
                    .selectable_label(!automatic && item.net_id == n, label(s, n))
                    .clicked()
                {
                    if let Some(a) = auto.as_deref_mut() {
                        *a = false;
                    }
                    item.net_id = n;
                }
            }
        });
    ui.checkbox(&mut item.locked, "Locked");
}
impl DesktopApp {
    pub(super) fn placement_kind(&self) -> Option<CopperKind> {
        self.fixed.placement.as_ref().map(|p| p.item.kind)
    }
    pub(super) fn set_fixed_layer(&mut self, layer: Layer) {
        if let Some(place) = &mut self.fixed.placement {
            place.item.layer = layer;
        }
    }
    pub(super) fn fixed_menu(&mut self, ui: &mut egui::Ui) {
        self.primitive_menu(ui);
        for kind in [CopperKind::Fill, CopperKind::Region] {
            if ui.button(name(kind)).clicked() {
                self.start_fixed(kind);
                ui.close();
            }
        }
        if let Some(state) = &self.state
            && !state.pcb.board.fixed_copper.is_empty()
        {
            let mut pick = None;
            ui.menu_button("Edit Fixed Copper", |ui| {
                for (i, f) in state.pcb.board.fixed_copper.iter().enumerate() {
                    if ui
                        .button(format!(
                            "{} · {} · {} · {}",
                            i + 1,
                            name(f.kind),
                            label(state, f.net_id),
                            layer_name(f.layer)
                        ))
                        .clicked()
                    {
                        pick = Some(f.clone());
                        ui.close();
                    }
                }
            });
            if let Some(f) = pick {
                self.reset_editor_interaction();
                self.activate_layer(f.layer);
                self.select_fixed(&f);
            }
        }
    }
    pub(super) fn start_fixed(&mut self, kind: CopperKind) {
        self.reset_editor_interaction();
        self.fixed.placement = Some(Placement {
            item: FixedCopper {
                id: Id::nil(),
                kind,
                layer: self.layer,
                net_id: None,
                vertices: vec![],
                locked: false,
            },
            auto: true,
            style: CornerStyle::Track45,
            forward: true,
            steps: vec![],
        });
        self.reveal(PanelTab::Properties);
        self.status = format!(
            "{} · Click first corner · Tab for Properties · Esc to exit",
            name(kind)
        );
    }
    fn select_fixed(&mut self, item: &FixedCopper) {
        self.selection.replace(None);
        self.graphics = Default::default();
        self.fixed.selected = Some(item.id);
        self.fixed.properties = None;
        self.reveal(PanelTab::Properties);
        self.status = if item.locked {
            "Locked · Unlock in Properties"
        } else {
            "Drag body to move · Drag a handle to reshape · Ctrl+drag to copy · Delete to remove"
        }
        .into();
    }
    fn remove_fixed(&mut self, id: Id) {
        if self.execute_result(Command::RemoveFixedCopper { object_id: id }) {
            self.fixed = Default::default();
        }
    }
    pub(super) fn fixed_properties(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> bool {
        if let Some(place) = &mut self.fixed.placement {
            fields(ui, s, &mut place.item, Some(&mut place.auto));
            let layer = place.item.layer;
            if place.item.kind == CopperKind::Region {
                ui.label("Corner mode");
                for style in CornerStyle::ALL {
                    ui.selectable_value(&mut place.style, style, style.label());
                }
                ui.label("Shift+Space cycles corners. Space reverses the bend. Backspace removes the last step. Right-click or Esc closes the region.");
            } else {
                ui.label("Click opposite corners. Right-click or Esc ends placement.");
            }
            if layer != self.layer {
                self.activate_layer(layer);
            }
            if self.placement_paused && ui.button("Resume Placement").clicked() {
                self.resume_interaction();
            }
            if ui.button("Cancel Placement").clicked() {
                self.reset_editor_interaction();
            }
            return true;
        }
        let Some(old) = s
            .pcb
            .board
            .fixed_copper
            .iter()
            .find(|f| Some(f.id) == self.fixed.selected)
        else {
            return false;
        };
        if self
            .fixed
            .properties
            .as_ref()
            .is_none_or(|(source, _)| source != old)
        {
            self.fixed.properties = Some((old.clone(), old.clone()));
        }
        let Some((_, draft)) = &mut self.fixed.properties else {
            return false;
        };
        fields(ui, s, draft, None);
        let fill = draft.kind == CopperKind::Fill;
        ui.label(if fill {
            "Opposite corners (X, Y)"
        } else {
            "Vertices (X, Y)"
        });
        let mut delete = None;
        let removable = !fill && draft.vertices.len() > 3;
        egui::ScrollArea::vertical()
            .max_height(250.)
            .show(ui, |ui| {
                for (i, at) in draft.vertices.iter_mut().enumerate() {
                    if fill && i % 2 == 1 {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        dimension(ui, &mut at.x);
                        dimension(ui, &mut at.y);
                        if removable
                            && ui
                                .small_button("−")
                                .on_hover_text("Remove vertex")
                                .clicked()
                        {
                            delete = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = delete {
            draft.vertices.remove(i);
        }
        if fill {
            draft.vertices = FixedCopper::rectangle(draft.vertices[0], draft.vertices[2]);
        }
        let changed = draft != old;
        let layer = draft.layer;
        let edit = command(draft, false, false);
        if ui
            .add_enabled(changed, egui::Button::new("Apply Changes"))
            .clicked()
            && self.execute_result(edit)
        {
            self.activate_layer(layer);
        }
        if changed && ui.button("Reset").clicked() {
            self.fixed.properties = None;
        }
        if ui
            .add_enabled(!old.locked, egui::Button::new("Delete"))
            .clicked()
        {
            self.remove_fixed(old.id);
        }
        true
    }
    pub(super) fn fixed_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.tab != Tab::Pcb || self.tool != Tool::Select {
            return false;
        }
        if ui.ctx().text_edit_focused() || egui::Popup::is_any_open(ui.ctx()) {
            return self.fixed.placement.is_some();
        }
        let key = |k| ui.input(|i| i.key_pressed(k));
        if let Some(place) = &mut self.fixed.placement {
            if key(egui::Key::Tab) {
                if self.placement_paused {
                    self.resume_interaction();
                } else {
                    self.pause_properties();
                }
            } else if self.placement_paused {
                if key(egui::Key::Escape) {
                    self.resume_interaction();
                }
            } else if key(egui::Key::Backspace) {
                if let Some(n) = place.steps.pop() {
                    place.item.vertices.truncate(n);
                }
            } else if key(egui::Key::Space) {
                if ui.input(|i| i.modifiers.shift) {
                    place.style = place.style.next();
                } else {
                    place.forward = !place.forward;
                }
            } else if (key(egui::Key::L) && place.item.vertices.is_empty())
                || key(egui::Key::Plus)
                || key(egui::Key::Minus)
                || ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e,egui::Event::Text(t) if t=="*"))
                })
            {
                let layer = self.next_layer();
                self.activate_layer(layer);
            }
            return true;
        }
        if let Some(id) = self.fixed.selected {
            if key(egui::Key::Escape) {
                self.fixed = Default::default();
                self.status = "Select".into();
                return true;
            }
            if key(egui::Key::Delete) {
                self.remove_fixed(id);
                return true;
            }
            if key(egui::Key::Enter) {
                self.reveal(PanelTab::Properties);
                return true;
            }
        }
        false
    }
    pub(super) fn paint_fixed(&self, p: &egui::Painter, s: &ProjectState, v: &View, layer: Layer) {
        let options = self.pcb_options();
        for item in s.pcb.board.fixed_copper.iter().filter(|f| f.layer == layer) {
            let color = options.color(layer, options.net_color(layer, item.net_id));
            p.add(egui::Shape::mesh(board_fill(&screen(item, v), color)));
        }
    }
    pub(super) fn placing_fixed(&self) -> bool {
        self.fixed.placement.is_some()
    }
    fn draw_fixed(&mut self, ui: &egui::Ui, r: &egui::Response, p: &egui::Painter, v: &View) {
        let Some(place) = &mut self.fixed.placement else {
            return;
        };
        if self.placement_paused {
            return;
        }
        let cursor = r.hover_pos().map(|pos| v.native(pos, self.grid));
        if cursor.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let pts = &place.item.vertices;
        let fill = place.item.kind == CopperKind::Fill;
        let path = cursor.map_or_else(|| pts.clone(), |at| place.append(at));
        let points: Vec<_> = path.iter().map(|&a| v.screen(a)).collect();
        if points.len() > 2 {
            p.add(egui::Shape::mesh(board_fill(
                &points,
                pcb_copper_color(place.item.layer).gamma_multiply(0.65),
            )));
        }
        outline(p, points, Color32::YELLOW);
        for &at in pts {
            p.circle_filled(v.screen(at), 3.5, Color32::WHITE);
        }
        let key = |k| ui.input(|i| i.key_pressed(k));
        let mut finish = r.secondary_clicked() || key(egui::Key::Escape);
        if finish && (fill || pts.len() < 3) {
            self.reset_editor_interaction();
            self.status = "Select".into();
            return;
        }
        if (r.clicked() || key(egui::Key::Enter)) && cursor.is_some() {
            if !fill && pts.len() >= 3 && pts.first().copied() == cursor {
                finish = true;
            } else {
                place.steps.push(pts.len());
                place.item.vertices = path;
                finish = fill && place.item.vertices.len() == 4;
                self.status = if fill {
                    "Click opposite corner"
                } else {
                    "Continue placing · Right-click or Esc closes · Backspace undoes a step"
                }
                .into();
            }
        }
        if finish {
            let cmd = command(&place.item, true, place.auto);
            if self.execute_result(cmd) {
                if let Some(place) = &mut self.fixed.placement {
                    place.steps.clear();
                    place.item.vertices.clear();
                    if let Some(s) = &self.state
                        && let Some(item) = s.pcb.board.fixed_copper.last()
                    {
                        self.status = format!(
                            "{} · {} · Click for another or Esc to exit",
                            name(item.kind),
                            label(s, item.net_id)
                        );
                    }
                }
            } else if fill && let Some(place) = &mut self.fixed.placement {
                place.item.vertices.truncate(1);
                place.steps.truncate(1);
            }
        }
    }
    pub(super) fn fixed_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        if self.tool != Tool::Select
            || self.dragging
            || self.graphics.busy()
            || self.polygon_active()
        {
            return false;
        }
        if self.fixed.placement.is_some() {
            self.draw_fixed(ui, r, p, v);
            return true;
        }
        if s.pcb.board.fixed_copper.is_empty() {
            self.fixed = Default::default();
            return false;
        }
        let active = s.pcb.board.fixed_copper.iter().find(|f| {
            Some(f.id) == self.fixed.selected
                && self.allows(f.id)
                && self.pcb_ui.filter.fixed
                && self.pick_layer(f.layer)
        });
        if active.is_none() && self.fixed.selected.is_some() {
            self.fixed = Default::default();
        }
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        let anchor = if drag {
            ui.input(|i| i.pointer.press_origin())
        } else {
            r.hover_pos()
        };
        let mut handle = None;
        let mut nearest = 7.;
        if let Some(item) = active {
            let pts = screen(item, v);
            let color = if item.locked {
                Color32::LIGHT_GRAY
            } else {
                Color32::YELLOW
            };
            for (at, h) in handles(&pts) {
                let size = if matches!(h, Handle::Vertex(_)) {
                    8.
                } else {
                    5.
                };
                p.rect_filled(Rect::from_center_size(at, Vec2::splat(size)), 1., color);
                if let Some(distance) = anchor.map(|a| at.distance(a))
                    && distance < nearest
                {
                    nearest = distance;
                    handle = Some(h);
                }
            }
            outline(p, pts, color);
        }
        if (drag || r.clicked())
            && let Some(pos) = anchor
        {
            let inside = |f: &FixedCopper| {
                eda_engine::geometry::inside_polygon(
                    v.native(pos, 0.).into(),
                    &f.vertices
                        .iter()
                        .copied()
                        .map(Into::into)
                        .collect::<Vec<_>>(),
                )
            };
            let picked = active
                .filter(|f| handle.is_some() || inside(f))
                .or_else(|| {
                    if self.component_at(s, v, pos).is_some()
                        || route_handle_at(
                            s,
                            v,
                            pos,
                            self.pick_layer(Layer::TopCopper),
                            self.pick_layer(Layer::BottomCopper),
                            PcbPick {
                                active: self.layer,
                                filter: self.pcb_ui.filter,
                                protect_locked: self.preferences.routing.protect_locked,
                                selected: self.selection.single(),
                            },
                        )
                        .is_some()
                    {
                        return None;
                    }
                    s.pcb.board.fixed_copper.iter().rev().find(|f| {
                        self.allows(f.id)
                            && self.pcb_ui.filter.fixed
                            && f.layer == self.layer
                            && self.pick_layer(f.layer)
                            && inside(f)
                    })
                });
            if let Some(f) = picked {
                self.select_fixed(f);
                if drag && !f.locked {
                    self.fixed.drag = Some(Drag {
                        old: f.clone(),
                        anchor: v.native(pos, self.grid),
                        handle: if ui.input(|i| i.modifiers.command) {
                            Handle::Body
                        } else {
                            handle.unwrap_or(Handle::Body)
                        },
                        copy: ui.input(|i| i.modifiers.command),
                    });
                }
                if !drag || f.locked {
                    return true;
                }
            } else {
                self.fixed = Default::default();
            }
        }
        if let Some(motion) = &self.fixed.drag {
            let end = r.drag_stopped_by(egui::PointerButton::Primary);
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let preview = motion.preview(v.native(pos, self.grid));
                let pts = screen(&preview, v);
                p.add(egui::Shape::mesh(board_fill(
                    &pts,
                    Color32::from_rgba_unmultiplied(255, 200, 0, 100),
                )));
                outline(p, pts, Color32::YELLOW);
                if end && motion.old != preview && s.pcb.board.fixed_copper.contains(&motion.old) {
                    self.execute_result(command(&preview, motion.copy, false));
                }
            }
            if end {
                self.fixed.drag = None;
            }
            return true;
        }
        false
    }
}
