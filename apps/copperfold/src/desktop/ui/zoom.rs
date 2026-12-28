use super::*;
mod edge;
use crate::desktop::surface;
use egui::{Key, PointerButton};

#[derive(Default)]
pub(super) struct ZoomHistory {
    views: Vec<(Camera, i32)>,
    last_motion: Option<Instant>,
    anchor: Option<Vec2>,
    fine_steps: i32,
}

impl ZoomHistory {
    pub(super) fn remember(&mut self, camera: Camera, continuous: bool) {
        if (!continuous
            || self
                .last_motion
                .is_none_or(|t| t.elapsed() > Duration::from_millis(350)))
            && self.views.last() != Some(&(camera, self.fine_steps))
        {
            if self.views.len() == 32 {
                self.views.remove(0);
            }
            self.views.push((camera, self.fine_steps));
        }
        self.last_motion = continuous.then(Instant::now);
    }
    pub(super) fn pop(&mut self) -> Option<Camera> {
        self.last_motion = None;
        let (camera, depth) = self.views.pop()?;
        self.fine_steps = depth;
        Some(camera)
    }
    pub(super) fn pointer(&mut self, rect: Rect, p: Pos2) {
        self.anchor = Some((p - rect.center()) / rect.size().max(Vec2::splat(1.)));
    }
    pub(super) fn reset_fine(&mut self) {
        self.fine_steps = 0;
    }
}

// Compute the candidate depth without advancing it until a scale change succeeds.
fn fine_step(depth: i32, up: bool) -> (f32, i32) {
    let next = (depth + if up { 1 } else { -1 }).clamp(-50, 50);
    let ratio = 1. + 0.05 * 0.96_f32.powi(depth.min(next));
    (if up { ratio } else { ratio.recip() }, next)
}

#[derive(Default)]
pub(super) struct Navigation {
    pub(super) pcb_rect: Option<Rect>,
    edge: edge::Edge,
    pub(super) primary: gestures::Primary,
    pages: Vec<PageZoom>,
    home: bool,
    absolute: Option<f32>,
    value: Option<String>,
    region: Option<Region>,
    drag: Option<Drag>,
}
enum PageZoom {
    Pointer(Pos2),
    FitObjects,
    Absolute,
    Relative { up: bool, fine: bool },
}
struct Drag {
    anchor: Pos2,
    last: Pos2,
    zoom: bool,
    chord: bool,
    moved: bool,
    released: bool,
}
struct Region {
    centered: bool,
    start: Option<Pos2>,
}
impl Region {
    fn area(&self, p: Pos2) -> Option<Rect> {
        let a = self.start?;
        Some(Rect::from_two_pos(
            if self.centered { a + (a - p) } else { a },
            p,
        ))
    }
}

impl Navigation {
    pub(super) fn hover(&self, r: &egui::Response) -> Option<Pos2> {
        self.logical_cursor().or_else(|| r.hover_pos())
    }
    pub(super) fn logical_cursor(&self) -> Option<Pos2> {
        self.edge.cursor
    }
    pub(super) fn preview(&self, painter: &egui::Painter, response: &egui::Response) {
        if let Some(r) = &self.region {
            response.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            let text = match (r.centered, r.start.is_some()) {
                (true, false) => "Choose center",
                (true, true) => "Choose extent",
                (false, false) => "Choose first corner",
                (false, true) => "Choose opposite corner",
            };
            painter.text(
                response.rect.left_bottom() + Vec2::new(10., -10.),
                egui::Align2::LEFT_BOTTOM,
                text,
                egui::FontId::proportional(16.),
                Color32::from_rgb(225, 113, 30),
            );
            if let Some(rect) = response.hover_pos().and_then(|p| r.area(p)) {
                painter.rect_stroke(
                    rect,
                    0.,
                    Stroke::new(2., Color32::from_rgb(225, 113, 30)),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }

    // Own the whole gesture including the releases in either order. In
    // particular a left press after a right press must never start a move.
    fn drag(
        &mut self,
        response: &egui::Response,
        camera: &mut Camera,
        history: &mut ZoomHistory,
    ) -> bool {
        use PointerButton::*;
        let mut blocked = false;
        let rect = response.rect;
        let eligible = response.contains_pointer() || response.is_pointer_button_down_on();
        response.ctx.input(|i| {
            if !i.focused {
                self.drag = None;
                return;
            }
            for event in &i.events {
                match *event {
                    egui::Event::PointerButton {
                        pos,
                        button: button @ (Secondary | Middle),
                        pressed: true,
                        modifiers,
                    } if eligible && rect.contains(pos) && self.drag.is_none() => {
                        self.drag = Some(Drag {
                            anchor: pos,
                            last: pos,
                            zoom: modifiers.ctrl || button == Middle,
                            chord: false,
                            moved: false,
                            released: false,
                        });
                    }
                    egui::Event::PointerButton {
                        button: Primary,
                        pressed: true,
                        ..
                    } if self.drag.is_some() => {
                        let d = self.drag.as_mut().unwrap();
                        d.zoom = true;
                        d.chord = true;
                        blocked = true;
                    }
                    egui::Event::PointerMoved(pos) if self.drag.is_some() => {
                        let d = self.drag.as_mut().unwrap();
                        if !d.released && (d.moved || pos.distance(d.anchor) > 3.) {
                            if !d.moved {
                                history.remember(*camera, false);
                                d.moved = true;
                            }
                            let delta = pos - d.last;
                            if d.zoom {
                                let scale = camera.scale;
                                camera.zoom_at(rect, d.anchor, drag_zoom_factor(delta.y));
                                if camera.scale != scale {
                                    history.reset_fine();
                                }
                            } else {
                                camera.pan(delta);
                            }
                            d.last = pos;
                        }
                    }
                    egui::Event::PointerButton { pressed: false, .. } => {
                        if let Some(d) = &mut self.drag {
                            d.released = true;
                            blocked |= d.moved || d.chord;
                        }
                        if !i.pointer.any_down() {
                            self.drag = None;
                        }
                    }
                    _ => {}
                }
            }
            if !i.pointer.any_down() {
                self.drag = None;
            }
        });
        if let Some(d) = &self.drag {
            response.ctx.set_cursor_icon(if d.zoom {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::Grabbing
            });
            return true;
        }
        blocked
    }
}

impl DesktopApp {
    pub(super) fn viewing_3d(&self) -> bool {
        self.tab == Tab::Pcb && self.mechanical.active
    }
    pub(super) fn zoom_menu(&mut self, ui: &mut egui::Ui) {
        if self.viewing_3d() {
            for (label, key, factor) in [("Zoom In", "PgUp", 1.5), ("Zoom Out", "PgDn", 1. / 1.5)] {
                if ui
                    .add(egui::Button::new(label).shortcut_text(key))
                    .clicked()
                {
                    self.mechanical.menu_zoom(factor);
                    ui.close();
                }
            }
            for (label, key) in [
                ("Fit Document", ""),
                ("Fit All Objects", "Ctrl+PgDn"),
                ("Fit Board", ""),
            ] {
                if ui
                    .add(egui::Button::new(label).shortcut_text(key))
                    .clicked()
                {
                    self.mechanical.fit();
                    ui.close();
                }
            }
            return;
        }
        for (label, centered) in [("Area", false), ("Around Point", true)] {
            if ui.button(label).clicked() {
                self.navigation.region = Some(Region {
                    centered,
                    start: None,
                });
                ui.close();
            }
        }
        for (label, key, factor) in [("Zoom In", "PgUp", 1.5), ("Zoom Out", "PgDn", 1. / 1.5)] {
            if ui
                .add(egui::Button::new(label).shortcut_text(key))
                .clicked()
            {
                self.zoom_request = Some(factor);
                ui.close();
            }
        }
        for (name, target, enabled) in [
            ("Fit Document", FitTarget::Document, true),
            ("Fit All Objects", FitTarget::Objects, true),
            (
                "Selected Objects",
                FitTarget::Selected,
                self.selection
                    .visible_bounds(self.tab, self.revision)
                    .is_some(),
            ),
        ] {
            let mut button = egui::Button::new(name);
            if matches!(target, FitTarget::Objects) {
                button = button.shortcut_text("Ctrl+PgDn");
            }
            let run = match target {
                FitTarget::Document => shortcuts::access(ui, "Fit &Document", ""),
                FitTarget::Objects => shortcuts::access(ui, "&Fit All Objects", "Ctrl+PgDn"),
                _ => ui.add_enabled(enabled, button).clicked(),
            };
            if run {
                self.fit_view = Some(target);
                ui.close();
            }
        }
        if self.tab == Tab::Pcb
            && ui
                .add_enabled(
                    self.documents
                        .filters
                        .get(&self.tab)
                        .is_some_and(|f| !f.ids.is_empty()),
                    egui::Button::new("Filtered Objects"),
                )
                .clicked()
        {
            self.fit_view = Some(FitTarget::Filtered);
            ui.close();
        }
        if self.tab == Tab::Pcb && ui.button("Fit Board").clicked() {
            self.fit_view = Some(FitTarget::Board);
            ui.close();
        }
        if ui
            .add_enabled(
                !self.zoom_history[usize::from(self.tab == Tab::Pcb)]
                    .views
                    .is_empty(),
                egui::Button::new("Zoom Last"),
            )
            .clicked()
        {
            self.restore_view = true;
            ui.close();
        }
    }
    pub(super) fn zoom_dialog(&mut self, ctx: &egui::Context) {
        if self.zoom_open {
            let modal = surface::dialog(ctx, "zoom_choices").show(ctx, |ui| {
                surface::title(ui, "Zoom", surface::Size::Form);
                self.zoom_menu(ui);
                if self.tab == Tab::Pcb && !self.mechanical.active && ui.button("Select…").clicked()
                {
                    self.navigation.value = Some(String::new());
                    ui.close();
                }
            });
            if modal.should_close() {
                self.zoom_open = false;
            }
        } else if let Some(text) = &mut self.navigation.value {
            let modal = surface::dialog(ctx, "zoom_value").show(ctx, |ui| {
                surface::title(ui, "Zoom Value (0.001x..4x)", surface::Size::Form);
                ui.text_edit_singleline(text).request_focus();
                let factor = text
                    .trim()
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (0.001..=4.).contains(v));
                if factor.is_none() {
                    ui.colored_label(Color32::LIGHT_RED, "Enter a value between 0.001 and 4.");
                }
                if (ui.button("OK").clicked() || ui.input(|i| i.key_pressed(Key::Enter)))
                    && let Some(value) = factor
                {
                    self.navigation.absolute = Some(value);
                    ui.close();
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
            if modal.should_close() {
                self.navigation.value = None;
            }
        }
    }
    pub(super) fn navigation_keys_active(&mut self, ui: &egui::Ui) -> bool {
        if self.jump.open || self.zoom_open || self.navigation.value.is_some() {
            return true;
        }
        if self.navigation.region.is_some() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.navigation.region = None;
            }
            return true;
        }
        if egui::Popup::is_any_open(ui.ctx())
            || !ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
        {
            return true;
        }
        if self.command_help || self.similar.seed.is_some() || ui.ctx().egui_wants_keyboard_input()
        {
            return false;
        }
        if free::exact_key(ui, Key::Z, |m| m.is_none()) {
            self.zoom_open = true;
        } else if free::exact_key(ui, Key::J, |m| m.is_none()) {
            self.open_jump();
        } else if self.tab.is_schematic()
            && free::exact_key(ui, Key::Home, |m| m.ctrl && !m.shift && !m.alt)
        {
            self.jump_origin();
        } else if free::exact_key(ui, Key::Home, |m| m.is_none()) {
            self.navigation.home = true;
        } else {
            return false;
        }
        true
    }

    pub(super) fn page_zoom_keys(&mut self, ui: &egui::Ui) {
        ui.input_mut(|input| {
            if !input.key_pressed(Key::PageUp) && !input.key_pressed(Key::PageDown) {
                return;
            }
            input.events.retain(|event| {
                if let egui::Event::PointerMoved(pos) | egui::Event::PointerButton { pos, .. } =
                    event
                {
                    self.navigation.pages.push(PageZoom::Pointer(*pos));
                    return true;
                }
                let egui::Event::Key {
                    key: key @ (Key::PageUp | Key::PageDown),
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if modifiers.alt || modifiers.mac_cmd {
                    return true;
                }
                let up = *key == Key::PageUp;
                let action = if modifiers.ctrl && !modifiers.shift && (!up || self.tab == Tab::Pcb)
                {
                    if up {
                        PageZoom::Absolute
                    } else {
                        PageZoom::FitObjects
                    }
                } else if !modifiers.ctrl && !modifiers.command {
                    PageZoom::Relative {
                        up,
                        fine: modifiers.shift,
                    }
                } else {
                    return true;
                };
                self.navigation.pages.push(action);
                false
            })
        });
    }
}

pub(super) fn outline_bounds(points: &[Point]) -> Option<(Point, Point)> {
    let mut lo = *points.first()?;
    let mut hi = lo;
    for p in points {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y);
    }
    Some((lo, hi))
}

impl DesktopApp {
    pub(super) fn navigate_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        state: &ProjectState,
    ) -> (View, i32, bool) {
        let rect = r.rect;
        let pcb = self.tab == Tab::Pcb;

        let slot = if pcb {
            &mut self.pcb_camera
        } else {
            &mut self.schematic_camera
        };
        let camera = slot.get_or_insert_with(|| Camera::fit(rect, bounds(state, self.tab)));
        camera.vertical = if pcb { -1. } else { 1. };
        let old = *camera;
        let history = &mut self.zoom_history[usize::from(pcb)];
        let restoring = std::mem::take(&mut self.restore_view);
        if restoring && let Some(v) = history.pop() {
            *camera = v;
        }
        let nav = &mut self.navigation;
        if pcb {
            nav.pcb_rect = Some(rect);
        }
        let continuous = self.fit_view.is_none()
            && self.focused.is_none()
            && self.zoom_request.is_none()
            && !nav.home
            && nav.absolute.is_none()
            && nav.region.is_none();
        let object_bounds = || {
            if pcb {
                let (mut lo, mut hi) = bounds(state, self.tab);
                for p in state
                    .pcb
                    .board
                    .primitives
                    .iter()
                    .filter(|p| p.copper_text() && !p.hidden_text())
                {
                    let (a, b) = primitive::captions::extents(p);
                    lo.x = lo.x.min(a.x);
                    lo.y = lo.y.min(a.y);
                    hi.x = hi.x.max(b.x);
                    hi.y = hi.y.max(b.y);
                }
                (lo, hi)
            } else {
                schematic_object_bounds(state).unwrap_or_else(|| bounds(state, self.tab))
            }
        };
        if let Some(bounds) = self.documents.cross.zoom.remove(&self.tab) {
            self.focused = None;
            self.fit_view = Some(FitTarget::Lettering(bounds));
        }
        let mut reset_fine = false;
        if let Some(target) = self.fit_view.take() {
            let extents = match target {
                FitTarget::Lettering(points) => Some(points),
                FitTarget::Filtered => self
                    .documents
                    .filters
                    .get(&self.tab)
                    .and_then(|f| self.selection.bounds_for(self.tab, self.revision, &f.ids)),
                FitTarget::Selected => self.selection.visible_bounds(self.tab, self.revision),
                FitTarget::Board => outline_bounds(&state.pcb.board.outline),
                FitTarget::Objects => Some(object_bounds()),
                _ => Some(bounds(state, self.tab)),
            };
            if extents.is_none()
                && matches!(target, FitTarget::Filtered)
                && self
                    .documents
                    .filters
                    .get(&self.tab)
                    .is_some_and(|f| !f.ids.is_empty())
                && !self.selection.geometry_current(self.tab, self.revision)
            {
                self.fit_view = Some(target);
            }
            if let Some(extents) = extents {
                reset_fine = true;
                let visible = if matches!(target, FitTarget::Lettering(_)) {
                    self.free.docks.unobscured(rect)
                } else {
                    rect
                };
                *camera = Camera::fit(visible, extents);
                camera.vertical = old.vertical;
                camera.pan(visible.center() - rect.center());
            }
        }
        if let Some((tab, p)) = self.focused
            && tab == self.tab
        {
            if (pcb || self.preferences.probe_zoom)
                && self.diagnostics.marker.is_some_and(|(drawing, pos, rev)| {
                    drawing == tab && p == pos && Some(rev) == self.revision
                })
            {
                camera.scale = camera.scale.max(if pcb { 55. } else { 12. });
            }
            if self.sch_nets.consume_focus(tab, p) {
                camera.scale = 3. + self.preferences.highlight.close as f32 * 0.32;
            }
            let jump = self.jump_marker == Some((tab, p));
            if jump && !pcb && self.selection.single().is_some() {
                camera.scale = camera.scale.max(10.);
            }
            let screen = View {
                pcb_origin: None,
                rect,
                camera: *camera,
            }
            .screen(p);
            // Auto-hide panels overlay the canvas without shrinking its rect.
            let covered_pad = self.selection.single().is_some_and(|id| {
                self.free.docks.covers(screen) && state.pcb.pads.iter().any(|pad| pad.id == id)
            });
            if !jump || !pcb || !rect.contains(screen) || covered_pad {
                camera.center_on(p);
            }
            self.focused = None;
        }
        let pointer = r.hover_pos().filter(|p| rect.contains(*p));
        let mut layers = 0;
        let active = !self.jump.open
            && !self.zoom_open
            && nav.value.is_none()
            && !self.command_help
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.is_above_modal_layer(ui.layer_id()));
        if active && let Some(pos) = pointer {
            self.jump.cursor = Some((
                self.tab,
                View {
                    rect,
                    camera: *camera,
                    pcb_origin: None,
                }
                .native_at_step(pos, 1),
            ));
        }
        let region = nav.region.is_some();
        if region && active {
            if r.secondary_clicked() {
                nav.region = None;
            } else if let Some(pos) = r.interact_pointer_pos()
                && r.clicked()
                && let Some(region) = &mut nav.region
            {
                if let Some(area) = region.area(pos) {
                    if area.width() > 2. && area.height() > 2. {
                        reset_fine = true;
                        camera.center = View {
                            pcb_origin: None,
                            rect,
                            camera: *camera,
                        }
                        .world_mm(area.center());
                        camera.scale = (camera.scale * (rect.size() / area.size()).min_elem())
                            .clamp(0.00005, 4000.);
                        nav.region = None;
                    }
                } else {
                    region.start = Some(pos);
                }
            }
        }
        let dragging = !region && active && nav.drag(r, camera, history);
        if !active {
            nav.drag = None;
        }
        let previous_anchor = history.anchor;
        if let Some(p) = pointer
            && active
            && !region
            && !dragging
        {
            history.pointer(rect, p);
            layers = ui.input(|i| self.preferences.wheel.navigate(camera, rect, p, &i.events));
        }
        let options = if pcb {
            &self.preferences.pcb_mouse
        } else {
            &self.preferences.sheet_mouse
        };
        let editing = matches!(
            self.tool,
            Tool::Component
                | Tool::Wire
                | Tool::Label
                | Tool::Route
                | Tool::Junction
                | Tool::Measure
                | Tool::ParameterSet
                | Tool::Blanket
                | Tool::CompileMask
                | Tool::MoveOutline
                | Tool::MoveBoard
                | Tool::RedefineOutline
        ) || self.selection.rectangle.is_some()
            && ui.input(|i| i.pointer.primary_down())
            || self.dragging
            || self.board_edge.is_some()
            || self.compile_mask.resizing()
            || self.drawing.panning()
            || self.directive.dragging()
            || self
                .room_pick
                .as_ref()
                .is_some_and(room_pick::Pick::carrying)
            || self.polygons.panning()
            || self.block_editor.busy()
            || self.caption_drag.is_some()
            || self.label_drag.is_some()
            || self.primitive.panning()
            || self.fixed.panning()
            || self.graphics.panning()
            || self.pcb_ui.legend.is_some()
            || self.documents.hierarchy.panning();
        let pan = options.enabled
            && options.style != gestures::Style::Off
            && editing
            && !self.directive.choosing()
            && active
            && !region
            && !dragging
            && !restoring
            && continuous
            && old == *camera
            && nav.pages.iter().all(|a| matches!(a, PageZoom::Pointer(_)))
            && !self.placement_paused
            && !self.via_list
            && self.size_picker.is_none()
            && self.jump_marker.is_none()
            && !ui.ctx().text_edit_focused()
            && !self.free.docks.has_keyboard_focus()
            && ui.input(|i| i.focused && !i.pointer.secondary_down());
        let edge_delta = if let Some(p) = pointer.filter(|p| pan && !self.free.docks.covers(*p)) {
            nav.edge.update(
                ui,
                View {
                    rect,
                    camera: *camera,
                    pcb_origin: pcb.then_some(self.pcb_ui.origin),
                },
                p,
                options,
                state,
            )
        } else {
            nav.edge = Default::default();
            Vec2::ZERO
        };
        let anchor = rect.center() + history.anchor.unwrap_or_default() * rect.size();
        if std::mem::take(&mut nav.home) {
            camera.center = View {
                pcb_origin: None,
                rect,
                camera: *camera,
            }
            .world_mm(anchor);
        }
        if let Some(value) = nav.absolute.take() {
            reset_fine = true;
            let factor = value * Camera::fit(rect, bounds(state, self.tab)).scale / camera.scale;
            camera.zoom_at(rect, anchor, factor);
        }
        if let Some(factor) = self.zoom_request.take() {
            camera.zoom_at(rect, anchor, factor);
        }
        if !restoring && !dragging && old != *camera {
            history.remember(old, continuous);
        }
        if reset_fine || (!restoring && old.scale != camera.scale) {
            history.reset_fine();
        }

        nav.edge.apply(camera, history, edge_delta);
        // A frame may contain several presses, even opposing steps at a clamp.
        // Treat each as a separate navigation command, including for Zoom Last.
        let mut document_fit = None;
        let mut objects_fit = None;
        // hover_pos is the final position of this frame. Start from the previous
        // canvas point and replay moves without consuming them from other tools.
        if nav
            .pages
            .iter()
            .any(|action| matches!(action, PageZoom::Pointer(_)))
        {
            history.anchor = previous_anchor;
        }
        for action in nav.pages.drain(..) {
            let anchor = rect.center() + history.anchor.unwrap_or_default() * rect.size();
            let before = *camera;
            let depth = history.fine_steps;
            let mut next_depth = 0;
            match action {
                PageZoom::Pointer(pos) => {
                    let local = ui
                        .ctx()
                        .layer_transform_from_global(r.layer_id)
                        .map_or(pos, |t| t * pos);
                    if active
                        && !region
                        && !dragging
                        && r.interact_rect.contains(local)
                        && !self.free.docks.covers(pos)
                        && ui.ctx().layer_id_at(pos) == Some(r.layer_id)
                    {
                        history.pointer(rect, local);
                    }
                    continue;
                }
                PageZoom::FitObjects => {
                    *camera =
                        *objects_fit.get_or_insert_with(|| Camera::fit(rect, object_bounds()));
                    camera.vertical = before.vertical;
                }
                PageZoom::Absolute => {
                    let fit = document_fit
                        .get_or_insert_with(|| Camera::fit(rect, bounds(state, self.tab)));
                    camera.zoom_at(rect, anchor, 4. * fit.scale / camera.scale);
                }
                PageZoom::Relative { up, fine } => {
                    let ratio = if fine && pcb {
                        let (ratio, next) = fine_step(depth, up);
                        next_depth = next;
                        ratio
                    } else {
                        let step: f32 = if fine { 1.05 } else { 1.5 };
                        if up { step } else { step.recip() }
                    };
                    camera.zoom_at(rect, anchor, ratio);
                    if camera.scale == before.scale {
                        continue;
                    }
                }
            }
            if before != *camera || next_depth != depth {
                history.remember(before, false);
                history.fine_steps = next_depth;
            }
        }
        (
            View {
                pcb_origin: pcb.then_some(self.pcb_ui.origin),
                rect,
                camera: *camera,
            },
            layers,
            region || dragging || self.jump.open || self.zoom_open || nav.value.is_some(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};

    fn routed() -> (tempfile::TempDir, DesktopApp) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.edaproj");
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        (
            dir,
            DesktopApp::new(Client::attach(&path).unwrap(), Some(host)),
        )
    }
    fn canvas_frame(ctx: &egui::Context, app: &mut DesktopApp, events: Vec<egui::Event>) {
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
    }
    fn key(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }
    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn idle_ctrl_rectangle_selects_pads_before_activeroute() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        canvas_frame(&ctx, &mut app, vec![]);
        let drag = |app: &mut DesktopApp, modifiers: Modifiers| {
            let a = Pos2::new(20., 20.);
            let b = Pos2::new(970., 760.);
            let press = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            };
            for events in [
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(a),
                    press(a, true),
                ],
                vec![egui::Event::PointerMoved(b)],
                vec![press(b, false)],
            ] {
                canvas_frame(&ctx, app, events);
            }
        };
        drag(&mut app, Modifiers::CTRL);
        assert!(app.guided.is_none());
        assert!(!app.selection.ids.is_empty(), "{}", app.status);
        assert!(
            app.selection
                .ids
                .iter()
                .all(|&id| selection::is_pad(app.state.as_ref().unwrap(), id))
        );
        drag(&mut app, Modifiers::ALT);
        assert!(app.guided.is_some());
        drag(&mut app, Modifiers::CTRL);
        assert!(app.guided.is_some());
    }
    #[test]
    fn held_schematic_component_releases_in_one_transaction() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Schematic);
        let ctx = egui::Context::default();
        canvas_frame(&ctx, &mut app, vec![]);
        let old = app.client.snapshot().unwrap().schematic;
        let u1 = old
            .components
            .iter()
            .find(|c| c.designator == "U1")
            .unwrap();
        let camera = app.schematic_camera.as_mut().unwrap();
        camera.center_on(u1.position);
        camera.scale = 15.;
        let at = Pos2::new(500., 400.);
        let next = at + Vec2::new(30., 0.);
        let before = app.revision;
        canvas_frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(at), button(at, true)],
        );
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(next)]);
        assert!(app.dragging && app.drag_keep_connections, "{}", app.status);
        assert_eq!(app.selection.single(), Some(u1.id));
        canvas_frame(&ctx, &mut app, vec![]);
        assert_eq!(app.revision, before);
        canvas_frame(&ctx, &mut app, vec![button(next, false)]);
        assert!(!app.dragging);
        assert_ne!(app.revision, before, "{}", app.status);
        assert_ne!(
            app.client.snapshot().unwrap().schematic.components,
            old.components
        );
        app.change_history(false);
        let restored = app.client.snapshot().unwrap().schematic;
        assert_eq!(restored.components, old.components);
        assert_eq!(restored.wires, old.wires);
    }

    #[test]
    fn selection_nudge_and_attached_arrow_use_distinct_history_boundaries() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Schematic);
        let ctx = egui::Context::default();
        let pointer = Pos2::new(470., 370.);
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(pointer)]);
        app.select_all_on_sheet();
        let position =
            |app: &DesktopApp| app.state.as_ref().unwrap().schematic.components[0].position;
        let initial = position(&app);
        let step = grid_native_step(app.grid);
        let modified = |k, m| {
            let mut press = key(k);
            if let egui::Event::Key { modifiers, .. } = &mut press {
                *modifiers = m;
            }
            vec![egui::Event::ModifiersChanged(m), press]
        };
        canvas_frame(&ctx, &mut app, modified(Key::ArrowRight, Modifiers::CTRL));
        assert_eq!(
            position(&app),
            Point::new(initial.x + step, initial.y),
            "{}",
            app.status
        );
        canvas_frame(
            &ctx,
            &mut app,
            modified(Key::ArrowUp, Modifiers::CTRL | Modifiers::SHIFT),
        );
        assert_eq!(
            position(&app),
            Point::new(initial.x + step, initial.y - step * 10),
            "{}",
            app.status
        );
        let before = app.revision;
        app.begin_selection_move(true);
        app.jump_marker = Some((Tab::Schematic, initial));
        canvas_frame(&ctx, &mut app, modified(Key::ArrowLeft, Modifiers::NONE));
        canvas_frame(&ctx, &mut app, modified(Key::ArrowDown, Modifiers::SHIFT));
        assert_eq!(
            app.jump_marker.unwrap().1,
            Point::new(initial.x - step, initial.y + step * 10)
        );
        assert_eq!(app.revision, before);
        canvas_frame(&ctx, &mut app, modified(Key::Escape, Modifiers::NONE));
        assert!(!app.block_editor.busy());
        assert_eq!(app.revision, before);
    }

    #[test]
    fn explicit_drag_picks_ports_and_wires_even_when_always_drag_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drag.edaproj");
        let mut s = eda_engine::fixture::empty_project("Drag");
        let at = Point::new(20_000_000, 20_000_000);
        let port = Id::new_v4();
        let wire = Id::new_v4();
        let page = &mut s.schematic.sheets[0];
        page.ports.push(eda_model::schematic::SheetTerminal {
            off_sheet: false,
            hidden_reference: false,
            id: port,
            position: at,
            name: "INPUT".into(),
            length: None,
            io: Default::default(),
            facing: eda_model::schematic::PortFacing::Right,
        });
        s.schematic.wires.push(eda_model::Wire {
            id: wire,
            sheet_id: page.id,
            width_um: None,
            color: None,
            vertices: vec![at, Point::new(at.x + 10_000_000, at.y)],
        });
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Schematic);
        app.preferences.always_drag = false;
        app.schematic_camera = Some(Camera {
            vertical: 1.,
            center: Vec2::splat(at.x as f32 / NATIVE_PER_MM),
            scale: 10.,
        });
        let ctx = egui::Context::default();
        let click = |app: &mut DesktopApp, pos| {
            canvas_frame(&ctx, app, vec![egui::Event::PointerMoved(pos)]);
            canvas_frame(&ctx, app, vec![button(pos, true)]);
            canvas_frame(&ctx, app, vec![button(pos, false)]);
        };
        let before = app.revision;
        for (id, pos) in [(port, Pos2::new(460., 400.)), (wire, Pos2::new(615., 400.))] {
            app.arm_pickup("Drag", true);
            click(&mut app, Pos2::new(700., 600.));
            assert_eq!(app.next_drag_mode, Some(true));
            click(&mut app, pos);
            assert_eq!(app.selection.single(), Some(id));
            assert!(app.block_editor.busy());
            let dest = pos + Vec2::new(0., 45.);
            canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(dest)]);
            assert!(
                app.status.contains("Drag · connectivity OK"),
                "{}",
                app.status
            );
            if id == port {
                canvas_frame(&ctx, &mut app, vec![key(Key::Escape)]);
                assert!(!app.block_editor.busy());
                assert_eq!(before, app.revision);
            } else {
                click(&mut app, dest);
                assert_ne!(before, app.revision);
                assert_eq!(app.next_drag_mode, Some(true));
                let sch = &app.state.as_ref().unwrap().schematic;
                assert_eq!(sch.sheets[0].ports[0].position, at);
                assert_eq!(sch.wires.len(), 2);
            }
        }
    }

    #[test]
    fn drag_selection_shortcuts_preserve_pose_on_bend_change_and_pause() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Schematic);
        let ctx = egui::Context::default();
        let at = Pos2::new(450., 385.);
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(at)]);
        let net = eda_engine::connectivity::compile(app.state.as_ref().unwrap())
            .into_iter()
            .find(|n| n.names == ["LED_A"])
            .unwrap();
        app.selection.ids = net
            .drawing_ids
            .into_iter()
            .chain(net.pins.iter().map(|p| p.component_id))
            .collect();
        app.begin_selection_move(true);
        let before = app.revision;
        let mut ctrl_space = key(Key::Space);
        if let egui::Event::Key { modifiers, .. } = &mut ctrl_space {
            *modifiers = Modifiers::CTRL;
        }
        canvas_frame(
            &ctx,
            &mut app,
            vec![egui::Event::ModifiersChanged(Modifiers::CTRL), ctrl_space],
        );
        assert!(app.status.contains("alternate bend · 0°"), "{}", app.status);
        canvas_frame(
            &ctx,
            &mut app,
            vec![egui::Event::ModifiersChanged(Modifiers::NONE), key(Key::X)],
        );
        assert!(app.status.contains("mirrored · 0°"), "{}", app.status);
        canvas_frame(&ctx, &mut app, vec![key(Key::Y)]);
        assert!(
            !app.status.contains("mirrored") && app.status.contains("180°"),
            "{}",
            app.status
        );
        canvas_frame(&ctx, &mut app, vec![key(Key::Tab)]);
        assert!(app.placement_paused, "{}", app.status);
        canvas_frame(&ctx, &mut app, vec![button(at, true)]);
        canvas_frame(&ctx, &mut app, vec![button(at, false)]);
        assert!(app.block_editor.busy());
        app.resume_interaction();
        canvas_frame(&ctx, &mut app, vec![key(Key::Escape)]);
        assert!(!app.block_editor.busy());
        assert_eq!(app.revision, before);
    }

    #[test]
    fn cut_reference_cancel_and_reusable_paste_on_power_io() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Schematic);
        app.preferences.clipboard_reference = true;
        let ctx = egui::Context::default();
        let at = Pos2::new(450., 385.);
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(at)]);
        let state = app.state.as_ref().unwrap();
        let id = state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "D2")
            .unwrap()
            .id;
        let before = state.schematic.components.clone();
        app.selection.replace(Some(id));
        canvas_frame(&ctx, &mut app, vec![egui::Event::Cut]);
        assert!(app.block_editor.busy(), "{}", app.status);
        canvas_frame(&ctx, &mut app, vec![key(Key::Escape)]);
        assert_eq!(app.state.as_ref().unwrap().schematic.components, before);
        app.selection.replace(Some(id));
        canvas_frame(&ctx, &mut app, vec![egui::Event::Cut]);
        canvas_frame(&ctx, &mut app, vec![button(at, true)]);
        canvas_frame(&ctx, &mut app, vec![button(at, false)]);
        assert_eq!(
            app.state.as_ref().unwrap().schematic.components.len() + 1,
            before.len(),
            "{}",
            app.status
        );
        app.change_history(false);
        assert_eq!(app.state.as_ref().unwrap().schematic.components, before);
    }

    #[test]
    fn selection_excluded_wire_rejects_context_edits_break_and_delete() {
        let (_dir, mut app) = routed();
        let s = app.state.clone().unwrap();
        let revision = app.revision;
        let wire = &s.schematic.wires[0];
        let wire_id = wire.id;
        let segments = eda_engine::wire_edit::segments(&s, wire);
        assert!(!segments.is_empty());
        let commands = [
            Command::BreakWire {
                wire_id,
                segment_index: 0,
                position: coordinate(wire.vertices[0]),
                half_gap_native: 1000,
            },
            Command::SetWireVertices {
                wire_id,
                vertices: wire.vertices.iter().copied().map(coordinate).collect(),
            },
            Command::MoveSchematicWireSegment {
                wire_id,
                segment_index: 0,
                target: coordinate(wire.vertices[0]),
            },
            Command::DeleteWireSegments { segments },
            Command::DeleteSchematicWire { wire_id },
            Command::DeleteSchematicSelection {
                object_ids: vec![s.schematic.components[0].id, wire_id],
            },
        ];
        let parts = eda_engine::filter::matching(&s, s.schematic.id, "IsPart").unwrap();
        app.apply_results(
            parts,
            query_panel::Options {
                display: query_panel::Display::Mask,
                ..Default::default()
            },
            Some("IsPart".into()),
            None,
        );
        app.select_all_on_sheet();
        assert_eq!(app.selection.ids.len(), 17);
        assert!(app.status.starts_with("17 objects selected"));
        for disabled in [false, true] {
            if disabled {
                app.clear_filter();
                app.sch_filter.wires = false;
            }
            app.selection.replace(Some(wire_id));
            app.refresh_selection();
            assert!(app.selection.ids.is_empty());
            for command in &commands {
                assert!(!app.execute_result(command.clone()));
                assert!(app.status.contains("excluded"), "{}", app.status);
            }
            assert_eq!(app.revision, revision);
        }
        app.sch_filter.wires = true;
        assert!(commands.iter().all(|cmd| app.edit_targets_allowed(cmd)));
    }

    #[test]
    fn selection_jump_reports_masked_peer_and_clears_focus() {
        let (_dir, mut app) = routed();
        let s = app.state.clone().unwrap();
        let id = s
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "D1")
            .unwrap()
            .id;
        app.select_tab(Tab::Pcb);
        let vias = eda_engine::filter::matching(&s, s.pcb.id, "IsVia").unwrap();
        app.apply_results(
            vias,
            query_panel::Options {
                display: query_panel::Display::Mask,
                ..Default::default()
            },
            Some("IsVia".into()),
            None,
        );
        app.select_tab(Tab::Schematic);
        app.selection.replace(Some(id));
        app.jump_to_counterparts();
        assert!(app.selection.ids.is_empty());
        assert!(app.focused.is_none());
        assert!(app.status.contains("excluded"), "{}", app.status);
        app.clear_filter();
        app.select_tab(Tab::Schematic);
        app.jump_to_counterparts();
        assert_eq!(app.selection.ids.len(), 1);
        assert!(app.focused.is_some());
    }

    #[test]
    fn selection_similar_rebuilds_geometry_after_zoom() {
        let (_dir, mut app) = routed();
        let ctx = egui::Context::default();
        let s = app.state.clone().unwrap();
        let c = s
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "C1")
            .unwrap();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.));
        let mut view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&s, Tab::Schematic)),
        };
        let frame = |app: &mut DesktopApp, v: &View| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let response = ui.allocate_rect(rect, Sense::click_and_drag());
                app.prepare_selection(ui.painter(), &s, v, &Default::default(), &response);
            })
            .textures_delta
            .clear();
        };
        frame(&mut app, &view);
        app.begin_similar();
        view.camera.scale *= 4.;
        view.camera.center_on(c.position);
        let pos = view.screen(c.position);
        assert!(app.context_candidates(&s, &view, pos).is_empty());
        frame(&mut app, &view);
        assert!(
            app.context_candidates(&s, &view, pos)
                .iter()
                .any(|r| r.0 == c.id)
        );
    }
    #[test]
    fn wire_enter_uses_jump_preview_with_or_without_physical_hover() {
        for pointer in [Pos2::new(70., 90.), Pos2::new(1200., 900.)] {
            let (_dir, mut app) = routed();
            let ctx = egui::Context::default();
            app.bar_tool(Tool::Wire);
            canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(pointer)]);
            let target = app
                .state
                .as_ref()
                .unwrap()
                .schematic
                .components
                .iter()
                .find(|c| c.designator == "C2")
                .unwrap()
                .position;
            app.jump_marker = Some((Tab::Schematic, target));
            app.focused = app.jump_marker;
            canvas_frame(&ctx, &mut app, vec![]);
            canvas_frame(&ctx, &mut app, vec![key(Key::Enter)]);
            let view = View {
                pcb_origin: None,
                rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.)),
                camera: app.schematic_camera.unwrap(),
            };
            let expected = app
                .wire_hotspot(app.state.as_ref().unwrap(), &view, view.screen(target))
                .unwrap_or_else(|| view.native(view.screen(target), app.grid));
            assert_eq!(app.path, vec![expected]);
        }
    }
    #[test]
    fn zoom_during_held_footprint_requires_a_new_click() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        canvas_frame(&ctx, &mut app, vec![]);
        let old = app.client.snapshot().unwrap().pcb;
        let part = old
            .components
            .iter()
            .find(|c| c.designator == "U1")
            .unwrap();
        let pos = Pos2::new(575., 440.);
        canvas_frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(pos), button(pos, true)],
        );
        app.dragging = true;
        app.selection.replace(Some(part.id));
        canvas_frame(&ctx, &mut app, vec![key(Key::Z)]);
        assert!(app.zoom_open);
        canvas_frame(&ctx, &mut app, vec![button(pos, false)]);
        app.zoom_open = false;
        let next = pos + Vec2::new(0., 40.);
        canvas_frame(&ctx, &mut app, vec![button(pos, true)]);
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(next)]);
        canvas_frame(&ctx, &mut app, vec![button(next, false)]);
        assert!(app.dragging && app.pcb_ui.click_to_place);
        assert_eq!(app.client.snapshot().unwrap().pcb, old);
        canvas_frame(&ctx, &mut app, vec![key(Key::Escape)]);
        assert!(!app.dragging && !app.pcb_ui.click_to_place);
    }
    #[test]
    fn region_fine_and_history_limits() {
        let mut history = ZoomHistory::default();
        let (a, depth) = fine_step(0, true);
        let (b, depth) = fine_step(depth, true);
        assert!(a > b && b > 1.);
        assert_eq!(fine_step(depth, false), (b.recip(), 1));
        assert_eq!(fine_step(1, false), (a.recip(), 0));
        assert_eq!(fine_step(0, false), ((1. + 0.05 / 0.96_f32).recip(), -1));
        assert_eq!(fine_step(50, true), (1. + 0.05 * 0.96_f32.powi(50), 50));
        assert_eq!(
            fine_step(-50, false),
            ((1. + 0.05 * 0.96_f32.powi(-50)).recip(), -50)
        );
        let r = Region {
            centered: true,
            start: Some(Pos2::new(100., 80.)),
        };
        let area = r.area(Pos2::new(90., 100.)).unwrap();
        assert_eq!(area.center(), r.start.unwrap());
        assert_eq!(area.size(), Vec2::new(20., 40.));
        for n in 1..=40 {
            history.remember(
                Camera {
                    center: Vec2::ZERO,
                    scale: n as f32,
                    vertical: 1.,
                },
                false,
            );
        }
        assert_eq!(history.views.len(), 32);
        assert_eq!(history.views[0].0.scale, 9.);
    }
    #[test]
    fn chord_owns_both_releases_and_one_history_item_per_drag() {
        use egui::{Event, PointerButton::*};
        let ctx = egui::Context::default();
        let mut camera = Camera {
            center: Vec2::ZERO,
            scale: 5.,
            vertical: -1.,
        };
        let mut nav = Navigation::default();
        let mut history = ZoomHistory::default();
        let p = Pos2::new(100., 120.);
        let q = Pos2::new(100., 90.);
        let button = |pos, button, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut frame = |events| {
            let mut blocked = false;
            ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(500.))),
                    ..Default::default()
                },
                |ui| {
                    let response =
                        ui.allocate_rect(ui.available_rect_before_wrap(), Sense::click_and_drag());
                    blocked = nav.drag(&response, &mut camera, &mut history);
                },
            )
            .textures_delta
            .clear();
            (blocked, camera.scale, history.views.len())
        };
        frame(vec![Event::PointerMoved(p)]);
        frame(vec![button(p, Secondary, true)]);
        assert!(frame(vec![button(p, Primary, true)]).0);
        assert!(frame(vec![Event::PointerMoved(q)]).1 > 5.);
        let release = frame(vec![button(q, Secondary, false)]);
        assert!(release.0);
        assert_eq!(frame(vec![Event::PointerMoved(p)]).1, release.1);
        assert!(frame(vec![button(q, Primary, false)]).0);
        assert!(!frame(vec![]).0);
        frame(vec![button(q, Middle, true)]);
        assert_eq!(frame(vec![Event::PointerMoved(p)]).2, 2);
        assert_eq!(frame(vec![Event::PointerMoved(q)]).2, 2);
    }
    #[test]
    fn page_presses_follow_interleaved_moves_and_keep_last_canvas_point_on_leave() {
        use egui::Event::{PointerGone, PointerMoved};
        let (_dir, mut app) = routed();
        let ctx = egui::Context::default();
        let a = Pos2::new(650., 420.);
        let b = Pos2::new(925., 420.);
        for tab in [Tab::Pcb, Tab::Schematic] {
            app.select_tab(tab);
            let camera = |app: &DesktopApp| {
                if tab == Tab::Pcb {
                    app.pcb_camera.unwrap()
                } else {
                    app.schematic_camera.unwrap()
                }
            };
            let mut sequence = |batched: bool| {
                app.fit_view = Some(FitTarget::Objects);
                canvas_frame(&ctx, &mut app, vec![PointerMoved(a)]);
                let initial = camera(&app);
                let events = vec![
                    key(Key::PageUp),
                    PointerMoved(b),
                    PointerMoved(Pos2::new(1200., 420.)),
                    PointerGone,
                    key(Key::PageDown),
                ];
                if batched {
                    canvas_frame(&ctx, &mut app, events);
                } else {
                    for event in events {
                        canvas_frame(&ctx, &mut app, vec![event]);
                    }
                }
                let final_view = camera(&app);
                assert!(
                    ((initial.center.x - final_view.center.x) * initial.scale - (b.x - a.x) / 3.)
                        .abs()
                        < 1e-3
                );
                canvas_frame(&ctx, &mut app, vec![key(Key::PageUp)]);
                (final_view, camera(&app))
            };
            assert!(sequence(false) == sequence(true));
        }
    }

    #[test]
    fn via_protection_tab_traverses_properties_and_expands_only_on_canvas() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        let vias = app
            .state
            .as_ref()
            .unwrap()
            .pcb
            .vias
            .iter()
            .take(2)
            .map(|v| v.id)
            .collect::<Vec<_>>();
        app.selection.ids = vias.clone();
        app.free.docks.layout.hosts[1].pinned = true;
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.panel_frame(ui);
                    app.routing_keys(ui);
                },
            )
            .textures_delta
            .clear();
        };
        frame(&mut app, vec![]);
        app.reveal(PanelTab::Properties);
        frame(&mut app, vec![]);
        assert!(app.free.docks.has_keyboard_focus());
        assert_eq!(app.selection.ids, vias);
        let focus = ctx.memory(|m| m.focused()).unwrap();
        frame(&mut app, vec![key(Key::Tab)]);
        assert_eq!(app.selection.ids, vias);
        assert_ne!(ctx.memory(|m| m.focused()).unwrap(), focus);
        frame(&mut app, vec![button(Pos2::new(500., 400.), true)]);
        assert!(!app.free.docks.has_keyboard_focus());
        let mut cycle = key(Key::Tab);
        if let egui::Event::Key { modifiers, .. } = &mut cycle {
            *modifiers = Modifiers::SHIFT;
        }
        frame(&mut app, vec![button(Pos2::new(500., 400.), false), cycle]);
        assert_eq!(
            app.selection.ids, vias,
            "Shift+Tab belongs to the overlap picker"
        );
        frame(&mut app, vec![key(Key::Tab)]);
        assert!(app.selection.ids.len() > vias.len());
    }

    #[test]
    fn projects_owns_page_until_a_design_row_opens() {
        let (_dir, mut app) = routed();
        let ctx = egui::Context::default();
        let panels = |app: &mut DesktopApp| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    ..Default::default()
                },
                |ui| app.panel_frame(ui),
            )
            .textures_delta
            .clear();
        };
        for tab in [Tab::Pcb, Tab::Schematic] {
            app.reveal(PanelTab::Projects);
            panels(&mut app);
            assert!(app.free.docks.has_keyboard_focus());
            canvas_frame(&ctx, &mut app, vec![]);
            let before = (app.schematic_camera, app.pcb_camera);
            canvas_frame(&ctx, &mut app, vec![key(Key::PageUp)]);
            assert!(before == (app.schematic_camera, app.pcb_camera));
            app.activate_row(EditorView::Document(tab));
            panels(&mut app);
            assert!(!app.free.docks.has_keyboard_focus());
            canvas_frame(&ctx, &mut app, vec![]);
            let before = (app.schematic_camera, app.pcb_camera);
            canvas_frame(&ctx, &mut app, vec![key(Key::PageUp)]);
            assert!(before != (app.schematic_camera, app.pcb_camera));
        }
    }

    #[test]
    fn page_sequence_preserves_anchor_depth_and_history_across_tabs() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Pcb);
        let revision = app.revision;
        let ctx = egui::Context::default();
        let at = Pos2::new(680., 300.);
        canvas_frame(&ctx, &mut app, vec![]);
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(at)]);
        let initial = app.pcb_camera.unwrap();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.));
        let world = |camera| {
            View {
                pcb_origin: None,
                rect,
                camera,
            }
            .world_mm(at)
        };
        let mut fine = key(Key::PageUp);
        if let egui::Event::Key { modifiers, .. } = &mut fine {
            *modifiers = Modifiers::SHIFT;
        }
        canvas_frame(
            &ctx,
            &mut app,
            vec![
                fine.clone(),
                fine.clone(),
                egui::Event::ModifiersChanged(Modifiers::NONE),
            ],
        );
        let second = app.pcb_camera.unwrap();
        assert!((second.scale / initial.scale - 1.05 * 1.048).abs() < 1e-5);
        assert!((world(second) - world(initial)).length() < 1e-4);
        app.restore_view = true;
        canvas_frame(&ctx, &mut app, vec![]);
        assert_eq!(app.zoom_history[1].fine_steps, 1);
        app.select_tab(Tab::Schematic);
        canvas_frame(&ctx, &mut app, vec![fine.clone()]);
        app.select_tab(Tab::Pcb);
        canvas_frame(&ctx, &mut app, vec![egui::Event::PointerGone, fine.clone()]);
        assert!(app.pcb_camera.unwrap() == second);
        canvas_frame(&ctx, &mut app, vec![key(Key::PageDown), fine.clone()]);
        assert!((app.pcb_camera.unwrap().scale / second.scale - 1.05 / 1.5).abs() < 1e-5);
        app.fit_view = Some(FitTarget::Objects);
        canvas_frame(&ctx, &mut app, vec![fine]);
        assert!((app.pcb_camera.unwrap().scale / initial.scale - 1.05).abs() < 1e-5);
        assert_eq!(app.revision, revision);
    }

    #[test]
    fn page_keys_zoom_both_editors_using_each_press_modifiers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zoom.edaproj");
        let state = eda_engine::fixture::empty_project("Zoom");
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, keys: &[(Key, Modifiers)]| {
            let events = keys
                .iter()
                .flat_map(|&(key, modifiers)| {
                    [true, false].map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                })
                .collect();
            ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    app.editor(ui);
                },
            )
            .textures_delta
            .clear();
            match app.tab {
                Tab::Pcb => app.pcb_camera,
                _ => app.schematic_camera,
            }
            .unwrap()
            .scale
        };
        for tab in [Tab::Schematic, Tab::Pcb] {
            app.tab = tab;
            let base = frame(&mut app, &[]);
            for (mods, factor) in [(Modifiers::NONE, 1.5), (Modifiers::SHIFT, 1.05)] {
                assert!((frame(&mut app, &[(Key::PageUp, mods)]) / base - factor).abs() < 1e-5);
                assert!((frame(&mut app, &[(Key::PageDown, mods)]) / base - 1.).abs() < 1e-5);
            }
            assert!(
                (frame(
                    &mut app,
                    &[
                        (Key::PageUp, Modifiers::SHIFT),
                        (Key::PageUp, Modifiers::NONE)
                    ]
                ) / base
                    - 1.575)
                    .abs()
                    < 1e-5
            );
            assert!(
                (frame(&mut app, &[(Key::PageDown, Modifiers::CTRL)]) / base - 1.).abs() < 1e-5
            );
            for mods in [
                Modifiers::ALT,
                Modifiers::CTRL | Modifiers::SHIFT,
                Modifiers::MAC_CMD,
            ] {
                assert!((frame(&mut app, &[(Key::PageUp, mods)]) / base - 1.).abs() < 1e-5);
            }
        }
        let fit = (Key::PageDown, Modifiers::CTRL);
        let absolute = (Key::PageUp, Modifiers::CTRL);
        let base = frame(&mut app, &[fit]);
        assert!((frame(&mut app, &[fit, absolute]) / base - 4.).abs() < 1e-5);
        assert!((frame(&mut app, &[absolute, fit]) / base - 1.).abs() < 1e-5);
        for (outward, inward, limit, reverse) in [
            (Key::PageUp, Key::PageDown, 4000., 1. / 1.5),
            (Key::PageDown, Key::PageUp, 0.00005, 1.5),
        ] {
            let repeat = [(outward, Modifiers::NONE); 300];
            assert_eq!(frame(&mut app, &repeat), limit);
            let clamped = app.pcb_camera.unwrap();
            assert!(clamped.center.is_finite());
            frame(&mut app, &[(outward, Modifiers::SHIFT); 8]);
            assert!(app.pcb_camera.unwrap() == clamped);
            assert_eq!(app.zoom_history[1].fine_steps, 0);
            let scale = frame(
                &mut app,
                &[(outward, Modifiers::NONE), (inward, Modifiers::NONE)],
            );
            assert!((scale / limit - reverse).abs() < 1e-5);
            assert!(app.pcb_camera.unwrap().center.is_finite());
        }
    }

    #[test]
    fn mechanical_zoom_menu_never_queues_2d_navigation() {
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Pcb);
        app.mode(true);
        let ctx = egui::Context::default();
        let draw = |app: &mut DesktopApp, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| app.zoom_menu(ui),
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_owned(), t.pos + Vec2::splat(5.)))
                    }
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        let labels = draw(&mut app, vec![]);
        for absent in [
            "Area",
            "Around Point",
            "Selected Objects",
            "Filtered Objects",
            "Zoom Last",
        ] {
            assert!(!labels.contains_key(absent));
        }
        for label in [
            "Zoom In",
            "Zoom Out",
            "Fit Document",
            "Fit All Objects",
            "Fit Board",
        ] {
            app.mechanical.navigation.fit = false;
            let p = labels[label];
            draw(
                &mut app,
                vec![egui::Event::PointerMoved(p), button(p, true)],
            );
            draw(&mut app, vec![button(p, false)]);
            assert_eq!(app.mechanical.navigation.fit, label.starts_with("Fit"));
            assert!(app.zoom_request.is_none() && app.fit_view.is_none());
        }
        app.mode(false);
        assert!(app.zoom_request.is_none() && app.fit_view.is_none());
    }

    fn burst(ctx: &egui::Context, app: &mut DesktopApp, events: Vec<egui::Event>) {
        let mut raw = egui::RawInput {
            events,
            ..Default::default()
        };
        for _ in 0..10 {
            gestures::ordered_input(ctx, &mut raw);
            if raw.events.is_empty() {
                return;
            }
            canvas_frame(ctx, app, std::mem::take(&mut raw.events));
        }
        panic!("queued motion did not drain");
    }

    #[test]
    fn mouse_burst_encloses_the_same_four_after_zoom_and_cancel() {
        use egui::Event::PointerMoved;
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Schematic);
        let ctx = egui::Context::default();
        canvas_frame(&ctx, &mut app, vec![]);
        let sch = app.client.snapshot().unwrap().schematic;
        let part = |name: &str| {
            sch.components
                .iter()
                .find(|c| c.designator == name)
                .unwrap()
        };
        let r1 = part("R1");
        let d2 = part("D2");
        let label = sch.labels.iter().find(|l| l.name == "LED_A").unwrap();
        let wire = sch
            .wires
            .iter()
            .find(|w| {
                w.vertices
                    .iter()
                    .all(|p| p.x == label.position.x && p.y > r1.position.y && p.y < d2.position.y)
            })
            .unwrap();
        let mut expected = vec![r1.id, d2.id, label.id, wire.id];
        expected.sort_unstable();
        let camera = app.schematic_camera.as_mut().unwrap();
        camera.center_on(label.position);
        camera.scale = 4.;
        let c = Pos2::new(500., 400.);
        let at = c - Vec2::new(0., 44.);
        let start = c - Vec2::new(84., 132.);
        let end = c + Vec2::new(107., 249.);
        burst(
            &ctx,
            &mut app,
            vec![
                PointerMoved(at),
                key(Key::PageUp),
                key(Key::PageUp),
                PointerMoved(start),
                button(start, true),
                PointerMoved(end),
                button(end, false),
            ],
        );
        assert_eq!(app.selection.ids, expected, "{}", app.status);
        let revision = app.revision;
        for cancel in [
            key(Key::Escape),
            egui::Event::PointerButton {
                pos: end,
                button: PointerButton::Secondary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ] {
            app.selection.replace(Some(r1.id));
            burst(
                &ctx,
                &mut app,
                vec![PointerMoved(start), button(start, true), PointerMoved(end)],
            );
            assert!(app.selection.origin.is_some());
            let mut release = vec![cancel, button(end, false)];
            if matches!(release[0], egui::Event::PointerButton { .. }) {
                release.push(egui::Event::PointerButton {
                    pos: end,
                    button: PointerButton::Secondary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
            }
            burst(&ctx, &mut app, release);
            assert_eq!(app.selection.single(), Some(r1.id));
            assert!(app.selection.origin.is_none());
            burst(
                &ctx,
                &mut app,
                vec![
                    PointerMoved(start),
                    button(start, true),
                    PointerMoved(end),
                    button(end, false),
                ],
            );
            assert_eq!(app.selection.ids, expected);
        }
        assert_eq!(app.revision, revision);
    }
    #[test]
    fn mouse_guard_preserves_on_blank_blocks_drag_and_keeps_shift_toggle() {
        use egui::Event::*;
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Schematic);
        let ctx = egui::Context::default();
        canvas_frame(&ctx, &mut app, vec![]);
        let sch = app.client.snapshot().unwrap().schematic;
        let u = sch
            .components
            .iter()
            .find(|c| c.designator == "U1")
            .unwrap();
        let other = sch
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap();
        let camera = app.schematic_camera.as_mut().unwrap();
        camera.center_on(u.position);
        camera.scale = 15.;
        let at = Pos2::new(500., 400.);
        let blank = Pos2::new(20., 40.);
        app.selection.replace(Some(other.id));
        app.preferences.sheet_mouse.clear = false;
        app.preferences.sheet_mouse.shift = true;
        let revision = app.revision;
        let click = |p| vec![PointerMoved(p), button(p, true), button(p, false)];
        for p in [blank, at, at] {
            burst(&ctx, &mut app, click(p));
            assert_eq!(app.selection.single(), Some(other.id));
        }
        burst(
            &ctx,
            &mut app,
            vec![
                PointerMoved(at),
                button(at, true),
                PointerMoved(blank),
                button(blank, false),
            ],
        );
        assert_eq!(app.revision, revision);
        assert_eq!(app.selection.single(), Some(other.id));
        let mut shift = click(at);
        for e in &mut shift {
            if let PointerButton { modifiers, .. } = e {
                *modifiers = Modifiers::SHIFT;
            }
        }
        burst(&ctx, &mut app, shift.clone());
        assert!(app.selection.contains(other.id) && app.selection.contains(u.id));
        burst(&ctx, &mut app, shift);
        assert_eq!(app.selection.single(), Some(other.id));
        app.selection.replace(Some(u.id));
        burst(&ctx, &mut app, click(at));
        assert!(app.selection.ids.is_empty());
    }

    #[test]
    fn mouse_text_focus_order_keeps_first_replacement_character() {
        let (_dir, mut app) = routed();
        let ctx = egui::Context::default();
        let mut name = "original".to_string();
        let p = Pos2::new(20., 10.);
        let mut a = key(Key::A);
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        if let egui::Event::Key { modifiers, .. } = &mut a {
            *modifiers = ctrl;
        }
        let change = vec![
            egui::Event::ModifiersChanged(ctrl),
            a,
            egui::Event::ModifiersChanged(Modifiers::NONE),
            key(Key::Z),
            egui::Event::Text("z".into()),
        ];
        let mut rapid = vec![
            egui::Event::PointerMoved(p),
            button(p, true),
            button(p, false),
        ];
        rapid.extend(change.clone());
        let revision = app.revision;
        for (index, events) in [vec![], rapid, vec![], change].into_iter().enumerate() {
            let mut raw = egui::RawInput {
                events,
                ..Default::default()
            };
            gestures::ordered_input(&ctx, &mut raw);
            ctx.run_ui(raw, |ui| {
                if !app.menu_keys(ui) {
                    app.editor_keys(ui);
                }
                ui.text_edit_singleline(&mut name);
            })
            .textures_delta
            .clear();
            if index >= 2 {
                assert_eq!(name, "z");
            }
        }
        assert_eq!(app.revision, revision);
    }

    #[test]
    fn mouse_guard_track_body_vertex_and_shift_filter() {
        use egui::Event::PointerMoved;
        let (_dir, mut app) = routed();
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        canvas_frame(&ctx, &mut app, vec![]);
        let s = app.client.snapshot().unwrap();
        let track = s
            .pcb
            .tracks
            .iter()
            .filter(|t| !t.locked && t.layer == Layer::TopCopper)
            .max_by_key(|t| {
                let a = t.vertices[0];
                let b = t.vertices[1];
                (a.x - b.x).abs() + (a.y - b.y).abs()
            })
            .unwrap();
        let a = track.vertices[0];
        let b = track.vertices[1];
        let body = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        let at = Pos2::new(500., 400.);
        let end = at + Vec2::new(0., 50.);
        app.preferences.pcb_mouse.shift = true;
        app.preferences.pcb_mouse.guarded = ["Track".to_string()].into();
        app.pcb_ui.filter.components = false;
        app.pcb_ui.filter.vias = false;
        app.pcb_ui.filter.pads = false;
        let revision = app.revision;
        let previous = s
            .pcb
            .tracks
            .iter()
            .find(|other| {
                other.net_id != track.net_id && other.layer == track.layer && !other.locked
            })
            .unwrap()
            .id;
        app.selection.replace(Some(previous));
        for q in [a, body] {
            let camera = app.pcb_camera.as_mut().unwrap();
            camera.center_on(q);
            camera.scale = 65.;
            burst(
                &ctx,
                &mut app,
                vec![PointerMoved(at), button(at, true), button(at, false)],
            );
            assert_eq!(app.selection.single(), Some(previous));
            burst(
                &ctx,
                &mut app,
                vec![
                    PointerMoved(at),
                    button(at, true),
                    PointerMoved(end),
                    button(end, false),
                ],
            );
            assert!(!app.dragging && app.route_drag.is_none());
            assert_eq!(app.revision, revision);
            assert_eq!(app.selection.single(), Some(previous));
        }
        app.selection.replace(None);
        let mut shift = vec![PointerMoved(at), button(at, true), button(at, false)];
        for e in &mut shift {
            if let egui::Event::PointerButton { modifiers, .. } = e {
                *modifiers = Modifiers::SHIFT;
            }
        }
        app.pcb_ui.filter.tracks = false;
        burst(&ctx, &mut app, shift.clone());
        assert!(app.selection.ids.is_empty());
        app.pcb_ui.filter.tracks = true;
        burst(&ctx, &mut app, shift);
        assert_eq!(app.selection.single(), Some(track.id));
    }
}
