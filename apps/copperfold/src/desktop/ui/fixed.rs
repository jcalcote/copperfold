//! Direct placement and graphical editing of copper on signal layers.
use super::*;
use eda_model::pcb::{CopperKind, FixedCopper};

pub(super) mod transform;
use transform::{Dimensions, center, translate};

#[derive(Default)]
pub(super) struct Editor {
    placement: Option<Placement>,
    pub(super) selected: Option<Id>,
    revision: Option<ProjectRevision>,
    assigning: bool,
    ctrl_pressed: bool,
    held_vertex: Option<usize>,
    dimensions: Option<Dimensions>,
    drag: Option<Drag>,
    properties: Option<(FixedCopper, FixedCopper)>,
}
impl Editor {
    pub(super) fn cancel_drag(&mut self) {
        self.drag = None;
        self.held_vertex = None;
    }
    pub(super) fn panning(&self) -> bool {
        self.placement.is_some() || self.drag.is_some()
    }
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
    single: bool,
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
    Rotate,
    Insert(usize),
}
struct Drag {
    old: FixedCopper,
    handle: Handle,
    anchor: Point,
    copy: bool,
    degrees: f64,
    flip_x: bool,
    flip_y: bool,
}
pub(super) fn guarded_kind(kind: CopperKind) -> &'static str {
    if kind == CopperKind::Region {
        "Region"
    } else {
        name(kind)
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
    let mut mm = *n as f64 * 0.00000254;
    if ui
        .add(
            egui::DragValue::new(&mut mm)
                // Native rounding on every keystroke resets egui's pending
                // decimal string. Convert once on Enter or focus loss.
                .update_while_editing(false)
                .range(-100000.0..=100000.0)
                .speed(0.025)
                .max_decimals(4)
                .suffix(" mm"),
        )
        .changed()
    {
        *n = (mm / 0.00000254).round() as i64;
    }
}
fn fields(
    ui: &mut egui::Ui,
    s: &ProjectState,
    item: &mut FixedCopper,
    mut auto: Option<&mut bool>,
) {
    ui.strong(name(item.kind));
    ui.horizontal_wrapped(|ui| {
        for layer in s
            .pcb
            .board
            .layers()
            .into_iter()
            .filter(|&l| s.pcb.board.signal(l))
        {
            ui.selectable_value(&mut item.layer, layer, s.pcb.board.title(layer));
        }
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
            if shortcuts::access(
                ui,
                if kind == CopperKind::Fill {
                    "&Fill"
                } else {
                    "Solid &Region"
                },
                "",
            ) {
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
                            state.pcb.board.title(f.layer)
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
        if kind == CopperKind::Fill && self.process_fill() {
            return;
        }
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
            single: false,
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
        self.fixed.held_vertex = None;
        self.fixed.revision = self.revision;
        self.fixed.dimensions = None;
        self.fixed.assigning = false;
        self.primitive = Default::default();
        self.fixed.properties = None;
        self.reveal(PanelTab::Properties);
        self.status = if item.locked {
            "Locked · Unlock in Properties"
        } else {
            "Ctrl+drag body copies · Ctrl+edge splits regions · Space rotates · X/Y mirrors"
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
            ui.toggle_value(&mut self.fixed.assigning, "Assign Net · pick object");
            let layer = place.item.layer;
            if place.item.kind == CopperKind::Region {
                ui.label(format!(
                    "{} vertices · Corner mode",
                    place.item.vertices.len()
                ));
                ui.checkbox(&mut place.single, "One edge + look-ahead (1)");
                for style in CornerStyle::ALL {
                    ui.selectable_value(&mut place.style, style, style.label());
                }
                ui.label("Shift+Space cycles corners. Space reverses the bend. Backspace removes the last vertex. Right-click or Esc closes the region.");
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
        if self.fixed.revision != self.revision {
            ui.memory_mut(|m| m.stop_text_input());
            self.fixed.properties = None;
            self.fixed.dimensions = None;
            self.fixed.assigning = false;
            self.fixed.drag = None;
            self.fixed.revision = self.revision;
            self.status = "Board changed · Fixed copper reloaded".into();
        }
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
        if let Some(issue) = s.pcb.board.drops.unresolved.get(&old.id) {
            ui.colored_label(Color32::LIGHT_RED, issue);
        } else if let Some(o) = s.pcb.board.drops.owners.get(&old.id) {
            ui.strong(if o.imported.is_some() {
                "Imported teardrop"
            } else {
                "Generated teardrop"
            });
            ui.label("Host edits retire this region. Editing the contour makes it independent.");
            ui.collapsing("Hosts", |ui| {
                ui.label(format!("Track {}\nTerminal {}", o.track, o.land));
                if let Some(id) = o.imported.as_ref().and_then(|v| v.continuation) {
                    ui.label(format!("Second track {id}"));
                }
            });
        }
        fields(ui, s, draft, None);
        ui.toggle_value(&mut self.fixed.assigning, "Assign Net · pick object");
        let fill = draft.kind == CopperKind::Fill;
        if fill {
            let d = self
                .fixed
                .dimensions
                .get_or_insert_with(|| Dimensions::read(&draft.vertices));
            let before = *d;
            for (text, value) in [
                ("Center X", &mut d.center.x),
                ("Center Y", &mut d.center.y),
                ("Width", &mut d.width),
                ("Height", &mut d.height),
            ] {
                ui.horizontal(|ui| {
                    ui.label(text);
                    dimension(ui, value);
                });
            }
            ui.horizontal(|ui| {
                ui.label("Rotation");
                ui.add(
                    egui::DragValue::new(&mut d.degrees)
                        .speed(0.1)
                        .fixed_decimals(3)
                        .range(-360.0..=360.0)
                        .suffix("°"),
                );
            });
            if d.width <= 0 || d.height <= 0 {
                ui.colored_label(Color32::LIGHT_RED, "Width and height must be positive");
            } else if before.width != d.width
                || before.height != d.height
                || before.degrees != d.degrees
            {
                draft.vertices = d.corners();
            } else if before.center != d.center {
                let source = center(&draft.vertices);
                translate(&mut draft.vertices, source, d.center);
            }
        } else {
            let old_center = center(&draft.vertices);
            let mut c = old_center;
            ui.horizontal_wrapped(|ui| {
                ui.label("Center");
                dimension(ui, &mut c.x);
                dimension(ui, &mut c.y);
            });
            translate(&mut draft.vertices, old_center, c);
            let n = draft.vertices.len();
            ui.label(format!("{n} vertices (X, Y)"));
            let mut delete = None;
            let mut insert = None;
            egui::ScrollArea::vertical()
                .max_height(240.)
                .show(ui, |ui| {
                    for (i, at) in draft.vertices.iter_mut().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            dimension(ui, &mut at.x);
                            dimension(ui, &mut at.y);
                            if n > 3
                                && ui
                                    .small_button("−")
                                    .on_hover_text("Remove vertex")
                                    .clicked()
                            {
                                delete = Some(i);
                            }
                            if n < 4096
                                && ui
                                    .small_button("+")
                                    .on_hover_text("Insert midpoint after vertex")
                                    .clicked()
                            {
                                insert = Some(i);
                            }
                        });
                    }
                });
            if let Some(i) = delete {
                draft.vertices.remove(i);
            } else if let Some(i) = insert {
                let (a, b) = (draft.vertices[i], draft.vertices[(i + 1) % n]);
                draft
                    .vertices
                    .insert(i + 1, Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
            }
        }
        let valid = self
            .fixed
            .dimensions
            .is_none_or(|d| d.width > 0 && d.height > 0);
        let changed = draft != old || !valid;
        let layer = draft.layer;
        let edit = command(draft, false, false);
        if ui
            .add_enabled(changed && valid, egui::Button::new("Apply Changes"))
            .clicked()
            && self.execute_result(edit)
        {
            self.activate_layer(layer);
            self.fixed.revision = self.revision;
            self.fixed.dimensions = None;
        }
        if changed && ui.button("Reset").clicked() {
            self.fixed.dimensions = None;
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
        let cancel = || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if self.fixed.assigning {
            if cancel() {
                self.fixed.assigning = false;
            }
            return true;
        }
        if let Some(place) = &mut self.fixed.placement {
            if key(egui::Key::Tab) {
                if self.placement_paused {
                    self.resume_interaction();
                } else {
                    self.pause_properties();
                }
            } else if self.placement_paused {
                if cancel() {
                    self.resume_interaction();
                }
            } else if key(egui::Key::Backspace) {
                place.item.vertices.pop();
            } else if key(egui::Key::Num1) {
                place.single = !place.single;
            } else if key(egui::Key::Space) {
                if ui.input(|i| i.modifiers.shift) {
                    place.style = place.style.next();
                } else {
                    place.forward = !place.forward;
                }
            } else if (key(egui::Key::L)
                && place.item.kind == CopperKind::Fill
                && place.item.vertices.is_empty())
                || key(egui::Key::Plus)
                || key(egui::Key::Minus)
                || ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e,egui::Event::Text(t) if t=="*"))
                })
            {
                self.step_layers(
                    if key(egui::Key::Minus)
                        || (!key(egui::Key::Plus) && ui.input(|i| i.modifiers.shift))
                    {
                        -1
                    } else {
                        1
                    },
                );
            }
            return true;
        }
        if self.fixed.selected.is_some()
            && key(egui::Key::Delete)
            && ui.input(|i| i.pointer.primary_down())
        {
            let vertex = match self.fixed.drag.as_ref().map(|drag| drag.handle) {
                Some(Handle::Vertex(i)) => Some(i),
                None => self.fixed.held_vertex,
                _ => None,
            };
            if let Some(i) = vertex
                && let Some(mut item) = self
                    .state
                    .as_ref()
                    .and_then(|s| {
                        s.pcb
                            .board
                            .fixed_copper
                            .iter()
                            .find(|f| Some(f.id) == self.fixed.selected)
                    })
                    .cloned()
            {
                self.fixed.drag = None;
                self.fixed.held_vertex = None;
                if item.kind != CopperKind::Fill
                    && item.vertices.len() > 3
                    && self.fixed.revision == self.revision
                    && !item.locked
                {
                    item.vertices.remove(i);
                    if self.execute_result(command(&item, false, false)) {
                        self.fixed.revision = self.revision;
                    }
                } else {
                    self.status = "Cannot remove corner".into();
                }
            }
            return true;
        }
        if let Some(motion) = &mut self.fixed.drag {
            if key(egui::Key::Escape) {
                self.fixed.drag = None;
                self.fixed.held_vertex = None;
                self.status = "Edit cancelled".into();
            } else if matches!(motion.handle, Handle::Body | Handle::Rotate) {
                if key(egui::Key::Space) {
                    motion.degrees += if ui.input(|i| i.modifiers.shift) {
                        -90.
                    } else {
                        90.
                    };
                }
                motion.flip_x ^= key(egui::Key::X);
                motion.flip_y ^= key(egui::Key::Y);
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
                if !ui.input(|i| i.pointer.primary_down())
                    && self.fixed.revision == self.revision
                    && ui.input(|i| {
                        i.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Key {
                                    key: egui::Key::Delete,
                                    pressed: true,
                                    repeat: false,
                                    ..
                                }
                            )
                        })
                    })
                {
                    self.remove_fixed(id);
                }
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
        if self.placement_paused
            || egui::Popup::is_any_open(ui.ctx())
            || ui.ctx().text_edit_focused()
        {
            return;
        }
        let cursor = self.navigation.hover(r).map(|pos| v.native(pos, self.grid));
        if cursor.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let pts = &place.item.vertices;
        let anchor = pts.first().copied();
        let fill = place.item.kind == CopperKind::Fill;
        let mut path = cursor.map_or_else(|| pts.clone(), |at| place.append(at));
        if !fill && let Some(at) = cursor {
            if place.single && path.len() == pts.len() + 2 {
                path.pop();
                p.extend(egui::Shape::dashed_line(
                    &[v.screen(*path.last().unwrap()), v.screen(at)],
                    Stroke::new(1.6, Color32::YELLOW),
                    5.,
                    4.,
                ));
            }
            p.text(
                v.screen(at) + Vec2::new(12., 10.),
                egui::Align2::LEFT_TOP,
                format!(
                    "{} · {} · {} vertices",
                    place.style.label(),
                    if place.single {
                        "One edge"
                    } else {
                        "Two edges"
                    },
                    pts.len()
                ),
                egui::FontId::proportional(12.),
                Color32::WHITE,
            );
        }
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
                place.item.vertices = path;
                finish = fill && place.item.vertices.len() == 4;
                self.status = if fill {
                    "Click opposite corner"
                } else {
                    "Continue placing · Right-click or Esc closes · Backspace undoes a vertex"
                }
                .into();
            }
        }
        if finish {
            let cmd = command(&place.item, true, place.auto);
            if self.execute_result(cmd) {
                if let Some(place) = &mut self.fixed.placement {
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
                place.item.vertices = anchor.into_iter().collect();
            }
        }
    }
    pub(super) fn hits_fixed(&self, item: &FixedCopper, v: &View, pos: Pos2) -> bool {
        self.allows(item.id)
            && self.pcb_ui.filter.fixed
            && item.layer == self.layer
            && self.pick_layer(item.layer)
            && (eda_engine::geometry::inside_polygon(
                v.native(pos, 0.).into(),
                &item
                    .vertices
                    .iter()
                    .copied()
                    .map(Into::into)
                    .collect::<Vec<_>>(),
            ) || polygons::edge(&item.vertices, v, pos).is_some())
    }
    pub(super) fn fixed_context(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        let Some(pos) = self.selection.wire_context else {
            return;
        };
        for (i, item) in s.pcb.board.fixed_copper.iter().enumerate() {
            if self.hits_fixed(item, v, pos)
                && ui
                    .button(format!(
                        "{} {} · {} · Properties…",
                        name(item.kind),
                        i + 1,
                        label(s, item.net_id)
                    ))
                    .clicked()
            {
                self.select_fixed(item);
                ui.close();
            }
        }
    }
    pub(super) fn picked_fixed(&mut self, id: Id) -> bool {
        if let Some(item) = self
            .state
            .as_ref()
            .and_then(|s| s.pcb.board.fixed_copper.iter().find(|f| f.id == id))
            .cloned()
        {
            self.select_fixed(&item);
            return true;
        }
        false
    }
    pub(super) fn fixed_busy(&self) -> bool {
        self.placing_fixed() || self.fixed.assigning || self.fixed.drag.is_some()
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
        if self.fixed.assigning {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if !r.clicked() {
                self.status = "Pick assigned copper on active layer · right-click cancels".into();
            }
            if r.secondary_clicked() {
                self.fixed.assigning = false;
            }
            if r.clicked()
                && let Some(pos) = r.hover_pos()
            {
                let at = v.native(pos, 0.).into();
                let nets = pick_nets(s, self.layer, at);
                if nets.len() == 1 {
                    let net = nets.into_iter().next();
                    if let Some(place) = &mut self.fixed.placement {
                        place.auto = false;
                        place.item.net_id = net;
                    } else if let Some((_, draft)) = &mut self.fixed.properties {
                        draft.net_id = net;
                    }
                    self.fixed.assigning = false;
                    self.status = format!("Picked {}", label(s, net));
                } else {
                    self.status = "Pick a single net".into();
                }
            }
            return true;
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
                && self.layer == f.layer
        });
        if active.is_none() && self.fixed.selected.is_some() {
            self.fixed = Default::default();
        }
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fixed.ctrl_pressed = ui.input(|i| i.modifiers.command);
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
            let pivot = v.screen(center(&item.vertices));
            let side = pts[0].lerp(pts[1], 0.5);
            let knob = side + (side - pivot).normalized() * 24.;
            p.line_segment([side, knob], Stroke::new(1., color));
            p.circle_stroke(knob, 4., Stroke::new(2., color));
            if let Some(pos) = anchor {
                if pos.distance(knob) < 8. {
                    handle = Some(Handle::Rotate);
                }
                if handle.is_none() {
                    handle = polygons::edge(&item.vertices, v, pos).map(Handle::Edge);
                }
            }
            if ui.input(|i| i.pointer.primary_pressed()) {
                self.fixed.held_vertex = if let Some(Handle::Vertex(i)) = handle {
                    Some(i)
                } else {
                    None
                };
            }
            outline(p, pts, color);
        }
        if (drag || r.clicked())
            && let Some(pos) = anchor
        {
            let hits: Vec<_> = s
                .pcb
                .board
                .fixed_copper
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, f)| {
                    self.hits_fixed(f, v, pos)
                        && self.admit(
                            guarded_kind(f.kind),
                            drag && self.fixed.selected == Some(f.id),
                        )
                })
                .collect();
            let picked = active
                .filter(|f| {
                    handle.is_some()
                        || self.hits_fixed(f, v, pos) && self.admit(guarded_kind(f.kind), drag)
                })
                .or_else(|| hits.first().map(|&(_, f)| f));
            if !drag && !hits.is_empty() && handle.is_none() && self.preferences.popup_enabled {
                let mut candidates = self.primary_candidates(s, v, pos);
                candidates.extend(hits.iter().map(|(i, f)| {
                    (
                        f.id,
                        format!("{} {} · {}", name(f.kind), i + 1, label(s, f.net_id)),
                    )
                }));
                if candidates.len() > 1 {
                    self.fixed = Default::default();
                    self.pcb_ui.picker_toggle = false;
                    self.pcb_ui.picker = Some((pos, candidates));
                    return true;
                }
            }
            if let Some(f) = picked {
                self.select_fixed(f);
                if drag && !f.locked {
                    self.fixed.drag = Some(Drag {
                        old: f.clone(),
                        anchor: v.native(
                            pos,
                            if matches!(handle, Some(Handle::Rotate)) {
                                0.
                            } else {
                                self.grid
                            },
                        ),
                        handle: match handle {
                            Some(Handle::Edge(i))
                                if self.fixed.ctrl_pressed && f.kind != CopperKind::Fill =>
                            {
                                Handle::Insert(i)
                            }
                            Some(h) => h,
                            None => Handle::Body,
                        },
                        copy: self.fixed.ctrl_pressed && handle.is_none(),
                        degrees: 0.,
                        flip_x: false,
                        flip_y: false,
                    });
                }
                if !drag || f.locked {
                    return true;
                }
            } else if !self.keep_blank() {
                self.fixed = Default::default();
            }
        }
        if let Some(motion) = &self.fixed.drag {
            let end = r.drag_stopped_by(egui::PointerButton::Primary);
            if let Some(pos) = self
                .navigation
                .logical_cursor()
                .or_else(|| ui.input(|i| i.pointer.latest_pos()))
            {
                let preview = motion.preview(v.native(
                    pos,
                    if matches!(motion.handle, Handle::Rotate) {
                        0.
                    } else {
                        self.grid
                    },
                ));
                self.status = if preview.kind == CopperKind::Fill {
                    let d = Dimensions::read(&preview.vertices);
                    format!(
                        "{} × {} mm · {:.3}°",
                        selection::width_mm(d.width),
                        selection::width_mm(d.height),
                        d.degrees
                    )
                } else {
                    format!("{} vertices · Esc cancels", preview.vertices.len())
                };
                let pts = screen(&preview, v);
                p.add(egui::Shape::mesh(board_fill(
                    &pts,
                    Color32::from_rgba_unmultiplied(255, 200, 0, 100),
                )));
                outline(p, pts, Color32::YELLOW);
                if end
                    && motion.old != preview
                    && s.pcb.board.fixed_copper.contains(&motion.old)
                    && self.fixed.revision == self.revision
                    && self.execute_result(command(&preview, motion.copy, false))
                {
                    self.fixed.revision = self.revision;
                    self.fixed.dimensions = None;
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

pub(super) fn pick_nets(
    s: &ProjectState,
    layer: Layer,
    at: eda_engine::geometry::P,
) -> HashSet<Id> {
    let mut nets = HashSet::new();
    for c in eda_engine::geometry::copper(s) {
        if c.layers & layer.bit() != 0
            && let Some(net) = c.net_id
            && eda_engine::geometry::separation(
                c.shape,
                eda_engine::geometry::Shape::Circle(at, 0.),
            ) == 0.
        {
            nets.insert(net);
        }
    }
    for f in &s.pcb.board.fixed_copper {
        if f.layer == layer
            && let Some(net) = f.net_id
            && eda_engine::geometry::inside_polygon(
                at,
                &f.vertices
                    .iter()
                    .copied()
                    .map(Into::into)
                    .collect::<Vec<_>>(),
            )
        {
            nets.insert(net);
        }
    }
    for island in eda_engine::pours::fill(s)
        .iter()
        .filter(|i| i.bit == layer.bit())
    {
        if island
            .contours
            .iter()
            .filter(|ring| {
                eda_engine::geometry::inside_polygon(
                    at,
                    &ring
                        .iter()
                        .map(|&[x, y]| eda_engine::geometry::P { x, y })
                        .collect::<Vec<_>>(),
                )
            })
            .count()
            % 2
            == 1
        {
            nets.insert(island.net);
        }
    }
    nets
}

#[test]
fn dimension_typing_decimal_across_frames_commits_once() {
    use egui::{Event, Modifiers, PointerButton};
    let ctx = egui::Context::default();
    let mut length = eda_model::stack::native_um(1270);
    let mut pos = egui::Pos2::ZERO;
    for frame in 0..8 {
        let events = match frame {
            1 | 2 => vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: frame == 1,
                    modifiers: Modifiers::NONE,
                },
            ],
            4..=6 => vec![Event::Text(["2", ".", "5"][frame - 4].into())],
            7 => vec![Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            _ => vec![],
        };
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                pos = ui
                    .scope(|ui| dimension(ui, &mut length))
                    .response
                    .rect
                    .center();
            },
        )
        .textures_delta
        .clear();
        assert_eq!(
            length,
            eda_model::stack::native_um(if frame < 7 { 1270 } else { 2500 })
        );
    }
}
