use super::*;
use egui::{ViewportCommand as Cmd, pos2, vec2};
type Body<'a> = dyn FnMut(&mut egui::Ui, PanelTab, bool) + 'a;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    Edge,
    Frame,
    Rail,
    Popup,
    // Prevent a drop through a standalone panel onto the frame behind it.
    Occluded,
}

pub(super) struct Target {
    host: usize,
    viewport: egui::ViewportId,
    offset: Vec2,
    rect: Rect,
    content: Option<Rect>,
    tabs: Vec<(PanelTab, Rect)>,
    zone: Zone,
}
impl Target {
    fn perimeter(&self, d: &Drag) -> bool {
        if self.zone != Zone::Edge {
            return false;
        }
        let p = d.position - self.offset;
        let axis = self.host / 2;
        let border = if self.host.is_multiple_of(2) {
            self.rect.min[axis]
        } else {
            self.rect.max[axis]
        };
        (p[axis] - border).abs() <= 8. || (p[1 - axis] - self.rect.center()[1 - axis]).abs() <= 37.
    }
    fn goal(&self, d: &Drag) -> Option<(Goal, Option<Pos2>)> {
        let p = d.position - self.offset;
        if !self.rect.contains(p) {
            return None;
        }
        if self.zone == Zone::Occluded {
            return None;
        }
        if self.zone == Zone::Edge {
            return Some((Goal::Edge(self.host), None));
        }
        let mut eligible = self.tabs.iter().filter(|(t, _)| !d.moving.contains(*t));
        if self.content.is_some_and(|r| r.contains(p)) {
            let distances = [
                p.x - self.rect.left(),
                self.rect.right() - p.x,
                p.y - self.rect.top(),
                self.rect.bottom() - p.y,
            ];
            if let Some(side) = (0..4).find(|&s| distances[s] < self.rect.size()[s / 2] * 0.25) {
                return Some((Goal::Split(eligible.next()?.0, side), None));
            }
        }
        let vertical = matches!(self.zone, Zone::Rail | Zone::Popup) && self.host < 2;
        let axis = usize::from(vertical);
        let ((tab, r), after) = if let Some(hit) = self.tabs.iter().find(|(_, r)| r.contains(p)) {
            if d.moving.contains(hit.0) {
                return None;
            }
            (hit, p[axis] >= hit.1.center()[axis])
        } else if self.zone == Zone::Rail {
            (eligible.next()?, false)
        } else {
            (eligible.next_back()?, true)
        };
        let mut mark = r.center();
        mark[axis] = if after { r.max[axis] } else { r.min[axis] };
        Some((
            Goal::Join(*tab, after),
            Some(if self.zone == Zone::Popup {
                mark
            } else {
                self.rect.clamp(mark)
            }),
        ))
    }
}

fn tile(mut area: Rect, mut tree: &Tree, tab: PanelTab) -> Rect {
    while let Tree::Split {
        children,
        across,
        ratio,
    } = tree
    {
        area.min.y += 16.;
        let side = usize::from(children[1].contains(tab));
        area = halves(area, *across, *ratio)[side];
        tree = &children[side];
    }
    area
}

fn triangle(p: &egui::Painter, c: Pos2, w: f32, color: Color32) {
    p.add(egui::Shape::convex_polygon(
        vec![
            c + vec2(-w, -w / 2.),
            c + vec2(w, -w / 2.),
            c + vec2(0., w / 2.),
        ],
        color,
        Stroke::NONE,
    ));
}
// With no shared desktop origin (notably Wayland), keep ordinary floats
// and docking targets on a single surface. Native windows remain available
// for a different monitor and use compositor motion, never guessed origins.
fn local_only(ui: &egui::Ui) -> bool {
    cfg!(target_os = "linux") && ui.input(|i| i.viewport().inner_rect.is_none())
}
fn local_frame(mut r: Rect, bounds: Rect) -> Rect {
    let size = r.size().min(bounds.size());
    r.min = r.min.max(bounds.min).min(bounds.max - size);
    Rect::from_min_size(r.min, size)
}
fn desktop_size(ui: &egui::Ui) -> Vec2 {
    let size = ui
        .input(|i| i.viewport().monitor_size)
        .unwrap_or(vec2(1920., 1080.));
    // X11's global coordinates span the root screen even when the native
    // toolkit reports only the owner's monitor. Cache the pixel dimensions.
    #[cfg(target_os = "linux")]
    if ui.input(|i| i.viewport().inner_rect.is_some()) {
        use x11rb::connection::Connection;
        let key = egui::Id::unique("panel desktop size");
        if let Some(extent) = ui.ctx().data(|d| d.get_temp::<Vec2>(key)) {
            return size.max(extent / ui.ctx().pixels_per_point());
        }
        if let Ok((connection, screen)) = x11rb::connect(None) {
            let root = &connection.setup().roots[screen];
            let extent = vec2(
                f32::from(root.width_in_pixels),
                f32::from(root.height_in_pixels),
            );
            ui.ctx().data_mut(|d| d.insert_temp(key, extent));
            return size.max(extent / ui.ctx().pixels_per_point());
        }
    }
    size
}
fn origin(ui: &egui::Ui) -> Vec2 {
    ui.input(|i| {
        i.viewport()
            .inner_rect
            .map_or(Vec2::ZERO, |r| r.min.to_vec2())
    })
}
fn rect([x, y, w, h]: [f32; 4]) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn fit(b: &mut [f32; 4], screen: Vec2) {
    let size = rect(*b).size().min(screen);
    let p = rect(*b).min.to_vec2().max(Vec2::ZERO).min(screen - size);
    *b = [p.x, p.y, size.x, size.y]
}
fn snap(mut p: Pos2, size: Vec2, edges: impl Iterator<Item = Rect>) -> Pos2 {
    for edge in edges {
        for axis in 0..2 {
            for v in [edge.min[axis], edge.max[axis]] {
                for target in [v, v - size[axis]] {
                    if (p[axis] - target).abs() <= 10. {
                        p[axis] = target
                    }
                }
            }
        }
    }
    p
}
fn region(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect) -> egui::Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}
fn popup_bounds(rail: Rect, i: usize, size: f32) -> Rect {
    let a = i / 2;
    let mut area = rail;
    if i.is_multiple_of(2) {
        area.min[a] = rail.max[a];
        area.max[a] = area.min[a] + size
    } else {
        area.max[a] = rail.min[a];
        area.min[a] = area.max[a] - size
    }
    area
}
fn halves(r: Rect, across: bool, f: f32) -> [Rect; 2] {
    let a = usize::from(!across);
    let mut pair = [r; 2];
    let middle = r.min[a] + f * r.size()[a];
    pair[0].max[a] = middle - 2.;
    pair[1].min[a] = middle + 2.;
    pair
}
impl DockState {
    pub(in crate::desktop::ui) fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &PanelSettings,
        editor: Editor,
        interactive: bool,
        mut body: impl FnMut(&mut egui::Ui, PanelTab, bool),
    ) {
        self.settings = settings.clone();
        self.editor = editor;
        // Immediate viewports paint sequentially. A floating source must also
        // see targets belonging to windows drawn later in the pass.
        let previous = std::mem::take(&mut self.targets);
        let ctx = ui.ctx().clone();
        let screen = desktop_size(ui);
        if self.restore_window {
            self.restore_window = false;
            if let Some((mut b, max)) = self.layout.window {
                fit(&mut b, screen);
                ctx.send_viewport_cmd(Cmd::Maximized(false));
                ctx.send_viewport_cmd(Cmd::InnerSize(rect(b).size()));
                ctx.send_viewport_cmd(Cmd::OuterPosition(rect(b).min));
                if max {
                    ctx.send_viewport_cmd(Cmd::Maximized(true))
                }
            }
        } else if !self.full {
            ui.input(|i| {
                let v = i.viewport();
                if let Some(r) = v.inner_rect {
                    let max = v.maximized.unwrap_or(false);
                    if max && let Some(saved) = &mut self.layout.window {
                        saved.1 = true
                    } else if r.width() >= 100. && r.height() >= 80. {
                        let p = v.outer_rect.unwrap_or(r).min;
                        self.layout.window = Some(([p.x, p.y, r.width(), r.height()], max))
                    }
                }
            })
        }
        if ui.input(|i| i.pointer.any_pressed()) && self.focus.is_none() {
            self.focused = false
        }
        if !interactive || ui.input(|v| v.pointer.any_pressed()) {
            self.allow_edit = false;
        }
        if interactive && self.focus.is_some() {
            self.allow_edit = true;
        }
        self.track(ui);
        let bounds = ui.available_rect_before_wrap();
        for i in [2_usize, 3, 0, 1] {
            if self.full {
                break;
            }
            let mut edge = bounds;
            let a = i / 2;
            if i.is_multiple_of(2) {
                edge.max[a] = edge.min[a] + 24.
            } else {
                edge.min[a] = edge.max[a] - 24.
            }
            self.target(ui, i, edge, None, vec![], Zone::Edge);
            self.dock(ui, i, bounds, &mut body);
        }
        for i in 0..4 {
            if self.full {
                break;
            }
            if self.popups[i].open
                && ui.input(|v| {
                    v.pointer.any_pressed()
                        && v.pointer.hover_pos().is_some_and(|p| !bounds.contains(p))
                })
                && !egui::Popup::is_any_open(&ctx)
                && ui.memory(|m| m.top_modal_layer().is_none())
            {
                self.popups[i] = Popup::default()
            }
        }
        let focused =
            ui.input(|i| i.focused || i.raw.viewports.values().any(|v| v.focused == Some(true)));
        self.hidden = self.source_interaction.is_some() || settings.hide && !focused;
        let dialog = ui.memory(|m| m.top_modal_layer());
        let owner = dialog.and_then(|layer| {
            ctx.data(|d| d.get_temp::<egui::Id>(layer.id.with("panel dialog owner")))
        });
        let modal = !ui.is_enabled() || dialog.is_some() || self.library.editing;
        if self.hidden || modal {
            for h in self.layout.hosts.iter_mut().skip(4) {
                h.launch = None
            }
            self.drag = None;
        }
        if !self.hidden && (!modal || owner.is_some()) {
            let mut floats: Vec<_> = (4..self.layout.hosts.len())
                .filter(|&i| {
                    let host = &self.layout.hosts[i];
                    !modal
                        || (local_only(ui)
                            && !host.separate
                            && owner == Some(egui::Id::unique(("floating panel", host.id))))
                })
                .collect();
            if local_only(ui) && floats.len() > 1 {
                ui.memory(|m| {
                    floats.sort_by_key(|&i| {
                        let id = egui::Id::unique(("floating panel", self.layout.hosts[i].id));
                        m.layer_ids().position(|layer| layer.id == id)
                    })
                });
            }
            for i in floats {
                let Some(tree) = self.visible(i) else {
                    self.layout.hosts[i].launch = None;
                    self.layout.hosts[i].local = None;
                    continue;
                };
                if self.layout.hosts[i].hidden {
                    self.layout.hosts[i].launch = None;
                    self.layout.hosts[i].local = None;
                    continue;
                }
                let focus = self.focus.is_some_and(|t| tree.contains(t));
                let editing =
                    self.focused && self.last.is_some_and(|t| tree.contains(t)) && self.allow_edit;
                let h = &mut self.layout.hosts[i];
                if h.id == 0 {
                    self.counter += 1;
                    h.id = self.counter;
                    fit(&mut h.bounds, screen)
                }
                let spawning = h.launch.is_none();
                let launch = *h.launch.get_or_insert(h.bounds);
                let floating = rect(h.bounds);
                let local = local_only(ui) && !h.separate;
                let frame = if h.maximized {
                    bounds
                } else {
                    local_frame(floating, bounds)
                };
                h.local = local.then_some(frame);
                let floating = h.local.unwrap_or(floating);
                let opacity = if !modal
                    && interactive
                    && settings.fade
                    && !focus
                    && !editing
                    && floating.intersects(bounds.translate(origin(ui)))
                {
                    let distance = ui
                        .input(|v| v.pointer.latest_pos())
                        .map_or(f32::INFINITY, |p| floating.distance_to_pos(p + origin(ui)));
                    let f = if settings.proximity {
                        (distance / settings.distance.max(1) as f32).min(1.)
                    } else {
                        1.
                    };
                    1. - egui::lerp(settings.near as f32..=settings.far as f32, f).clamp(1., 100.)
                        / 100.
                } else {
                    1.
                };
                h.passthrough = opacity < 1.;
                let id = h.id;
                let maximized = h.maximized;
                let title = tree
                    .tabs()
                    .into_iter()
                    .map(PanelTab::label)
                    .collect::<Vec<_>>()
                    .join(" · ");
                let mut draw = |root: &mut egui::Ui| {
                    if !local && focus {
                        root.ctx().send_viewport_cmd(Cmd::Focus)
                    }
                    if !local && root.input(|v| v.viewport().close_requested()) {
                        self.close(root.ctx(), i);
                        return;
                    }
                    if !local {
                        self.track(root);
                        self.keys(root, editor);
                    }
                    let h = &mut self.layout.hosts[i];
                    if !h.maximized {
                        if !local
                            && !spawning
                            && !root.input(|v| v.viewport().maximized.unwrap_or(false))
                            && let Some(r) = root.input(|v| v.viewport().inner_rect)
                            && r.width() >= 100.
                            && r.height() >= 80.
                        {
                            h.bounds = [r.left(), r.top(), r.width(), r.height()]
                        }
                        let r = root.available_rect_before_wrap();
                        let handle =
                            Rect::from_min_max(r.max - vec2(12., 12.), r.max + Vec2::splat(5.));
                        let grip = root
                            .interact(handle, root.scope_id().with("resize"), Sense::drag())
                            .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
                        if grip.dragged() {
                            let size = (rect(h.bounds).size() + grip.drag_delta())
                                .max(vec2(180., 105.))
                                .min(screen);
                            h.bounds[2] = size.x;
                            h.bounds[3] = size.y;
                            if !local {
                                root.ctx().send_viewport_cmd(Cmd::InnerSize(size))
                            }
                        }
                    }
                    let mut r = root.available_rect_before_wrap();
                    r.max.y -= 10.;
                    self.node(root, r, i, &tree, &mut body);
                    if !local {
                        self.preview(root, bounds, screen, &previous);
                    }
                    let corner = root.max_rect().max;
                    for distance in [4., 8., 12.] {
                        root.painter().line_segment(
                            [corner - vec2(distance, 0.), corner - vec2(0., distance)],
                            Stroke::new(1., root.visuals().text_color()),
                        );
                    }
                };
                if local {
                    egui::Area::new(egui::Id::unique(("floating panel", id)))
                        .order(egui::Order::Foreground)
                        .fixed_pos(frame.min)
                        .movable(false)
                        .constrain(false)
                        .default_size(frame.size())
                        .interactable(opacity >= 1.)
                        .show(&ctx, |ui| {
                            if focus && !modal {
                                ctx.move_to_top(ui.layer_id())
                            }
                            ui.set_opacity(opacity);
                            if modal || opacity < 1. {
                                ui.disable()
                            }
                            ui.set_min_size(frame.size());
                            ui.painter()
                                .add(egui::Frame::window(ui.style()).paint(frame));
                            let mut inner = region(ui, "panel", frame.shrink(6.));
                            draw(&mut inner);
                        });
                } else {
                    surface::panel(&ctx, id, &title, launch, maximized, opacity, draw);
                }
            }
        }
        if let Some(t) = self.focus.take()
            && self.layout.index(t) < 4
            && !ctx.input(|i| i.focused)
        {
            ctx.send_viewport_cmd(Cmd::Focus)
        }
        if self.drag.as_ref().is_some_and(|d| {
            d.source != egui::ViewportId::ROOT
                && !ui.input(|v| v.raw.viewports.contains_key(&d.source))
        }) {
            self.drag = None;
        }
        self.preview(ui, bounds, screen, &self.targets);
        if self.drag.as_ref().is_some_and(|d| d.released) {
            let d = self.drag.take().unwrap();
            let goal = self.landing(&d, screen, &self.targets).0;
            self.pending = Some((d.moving, goal))
        }
        if self.drag.is_none() {
            self.targets.clear();
        }
        if let Some((moving, goal)) = self.pending.take() {
            let eligible: Vec<_> = self
                .layout
                .open
                .iter()
                .copied()
                .filter(|&t| self.editor.available(t))
                .collect();
            let Some(shown) = moving.visible(&eligible) else {
                return;
            };
            let t = shown.active();
            let source = self.layout.index(t);
            if self.layout.relocate(moving, goal) {
                if source < 4 {
                    self.popups[source] = Default::default()
                }
                let idx = self.layout.index(t);
                if idx >= 4 {
                    self.layout.hosts[idx].id = 0;
                    self.layout.hosts[idx].launch = None
                }
                self.reveal(t)
            }
            ctx.request_repaint()
        }
    }
    fn track(&mut self, ui: &egui::Ui) {
        let Some(d) = &mut self.drag else { return };
        if d.source != ui.ctx().viewport_id() {
            return;
        }
        if ui.input(|i| {
            !i.focused
                || i.key_pressed(egui::Key::Escape)
                || !i.pointer.primary_down() && !i.pointer.primary_released()
        }) {
            self.drag = None;
            return;
        }
        if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
            d.position = p + origin(ui)
        }
        d.ctrl = ui.input(|i| i.modifiers.ctrl);
        d.released = ui.input(|i| i.pointer.primary_released());
        ui.ctx().request_repaint();
    }
    fn target(
        &mut self,
        ui: &egui::Ui,
        host: usize,
        rect: Rect,
        content: Option<Rect>,
        tabs: Vec<(PanelTab, Rect)>,
        zone: Zone,
    ) {
        if self.drag.is_some()
            && ui.is_enabled()
            && !(local_only(ui) && ui.ctx().viewport_id() != egui::ViewportId::ROOT)
        {
            self.targets.push(Target {
                host,
                viewport: ui.ctx().viewport_id(),
                offset: origin(ui),
                rect,
                content,
                tabs,
                zone,
            });
        }
    }

    // Rehearse removal as well as insertion. Removing the last panel can
    // collapse a sibling split or free an entire edge of the workspace.
    fn projection(&self, d: &Drag, goal: Goal, mut bounds: Rect) -> Option<Rect> {
        let mut layout = self.layout.clone();
        let allowed: Vec<_> = layout
            .open
            .iter()
            .copied()
            .filter(|&t| self.editor.available(t))
            .collect();
        let tab = d.moving.visible(&allowed)?.active();
        if !layout.relocate(d.moving.clone(), goal) {
            return None;
        }
        let dest = layout.index(tab);
        let visible = |i: usize| layout.hosts[i].tree.as_ref()?.visible(&allowed);
        if dest >= 4 {
            if let Some(frame) = layout.hosts[dest].local {
                bounds = frame.shrink(6.);
                bounds.max.y -= 10.;
            }
            return Some(tile(bounds, &visible(dest)?, tab));
        }
        let extent = bounds.size();
        for i in [2usize, 3, 0, 1] {
            let Some(tree) = visible(i) else { continue };
            let h = &layout.hosts[i];
            let a = i / 2;
            let panel_size = h.size.min((extent[a] * 0.37).max(45.));
            let size = if h.pinned {
                panel_size
            } else {
                STRIP_EXTENT + 4.
            };
            let mut region = bounds;
            if i.is_multiple_of(2) {
                region.max[a] = region.min[a] + size;
                bounds.min[a] = region.max[a];
            } else {
                region.min[a] = region.max[a] - size;
                bounds.max[a] = region.min[a];
            }
            if dest == i {
                if !h.pinned {
                    return Some(tile(
                        popup_bounds(region, i, panel_size).shrink(8.),
                        &tree,
                        tab,
                    ));
                }
                let mut inset = Vec2::splat(2.);
                inset[a] += 4.;
                return Some(tile(region.shrink2(inset), &tree, tab));
            }
        }
        None
    }
    fn landing(
        &self,
        d: &Drag,
        screen: Vec2,
        targets: &[Target],
    ) -> (Goal, Rect, egui::ViewportId, Option<Pos2>) {
        let tabs = d.moving.tabs();
        let from = self.layout.index(tabs[0]);
        if !d.ctrl {
            // A narrow perimeter belongs to the workspace even when a
            // panel already occupies that edge. Inner bands tile the panel.
            // Test floating surfaces before workspace edges, including
            // occupied corners. Ignore the source when moving it as a unit.
            for t in targets.iter().rev().filter(|t| t.host >= 4).chain(
                targets
                    .iter()
                    .rev()
                    .filter(|t| t.perimeter(d))
                    .chain(
                        targets
                            .iter()
                            .rev()
                            .filter(|t| t.host < 4 && t.zone != Zone::Edge),
                    )
                    .chain(targets.iter().rev().filter(|t| t.zone == Zone::Edge)),
            ) {
                if t.zone == Zone::Occluded
                    && t.rect.contains(d.position - t.offset)
                    && t.host != from
                {
                    break;
                }
                if self.layout.allows(t.host, &tabs)
                    && let Some((goal, mark)) = t.goal(d)
                {
                    return (goal, t.rect, t.viewport, mark);
                }
            }
        }

        let host = &self.layout.hosts[from];
        let size = if from >= 4 && host.tabs() == d.moving.tabs() {
            rect(host.bounds).size()
        } else {
            vec2(360., 500.)
        };
        let mut p = d.position - d.offset;
        if !d.ctrl {
            p = snap(
                p,
                size,
                std::iter::once(Rect::from_min_size(Pos2::ZERO, screen)).chain(
                    self.layout
                        .hosts
                        .iter()
                        .enumerate()
                        .skip(4)
                        .filter(|(i, h)| *i != from && !h.hidden && self.visible(*i).is_some())
                        .filter_map(|(_, h)| {
                            h.local.or_else(|| (!h.separate).then(|| rect(h.bounds)))
                        }),
                ),
            )
        }

        let mut b = [p.x, p.y, size.x, size.y];
        fit(&mut b, screen);
        (Goal::Float([p.x, p.y]), rect(b), d.source, None)
    }

    fn preview(&self, ui: &egui::Ui, mut bounds: Rect, screen: Vec2, targets: &[Target]) {
        let Some(d) = self.drag.as_ref().filter(|d| !d.released) else {
            return;
        };
        if targets.is_empty() {
            ui.ctx().request_repaint();
            return;
        }
        let (goal, mut area, host, mark) = self.landing(d, screen, targets);
        let here = ui.ctx().viewport_id();
        let pointer = d.position - origin(ui);
        let viewport = ui.input(|v| v.content_rect());
        let root = here == egui::ViewportId::ROOT;
        let floating = matches!(goal, Goal::Float(_));
        if !root && here != host && here != d.source {
            return;
        }
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.scope_id().with("panel landing"),
        ));
        if here == egui::ViewportId::ROOT && !d.ctrl {
            let tabs = d.moving.tabs();
            for edge in targets
                .iter()
                .filter(|t| t.zone == Zone::Edge && self.layout.allows(t.host, &tabs))
            {
                let size = if edge.host < 2 {
                    vec2(10., 74.)
                } else {
                    vec2(74., 10.)
                };
                let handle = Rect::from_center_size(edge.rect.center(), size);
                painter.rect_filled(handle, 4., Color32::from_rgb(22, 58, 98));
                painter.rect_filled(handle.shrink(2.), 3., Color32::from_rgb(103, 203, 255));
            }
        }
        // Place each split hint inside the same quarter that activates it.
        // A short tile may lack room for one or both vertical hits.
        if here == host
            && matches!(goal, Goal::Join(..) | Goal::Split(..))
            && let Some(content) = targets
                .iter()
                .rev()
                .find(|t| t.viewport == here && t.rect == area)
                .and_then(|t| t.content)
        {
            for (side, dir) in [vec2(-1., 0.), vec2(1., 0.), vec2(0., -1.), vec2(0., 1.)]
                .into_iter()
                .enumerate()
            {
                let center = area.center() + dir * area.size() * 0.34;
                let arrow = Rect::from_center_size(center, Vec2::splat(18.));
                if content.contains_rect(arrow) {
                    painter.rect_filled(arrow, 3., Color32::from_rgb(22, 58, 98));
                    let active = matches!(goal,Goal::Split(_,s) if s==side);
                    painter.arrow(
                        center - dir * 5.,
                        dir * 10.,
                        (
                            2.,
                            if active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(103, 203, 255)
                            },
                        ),
                    );
                }
            }
        }
        let action = match goal {
            Goal::Edge(side) => {
                ["Dock left", "Dock right", "Dock top", "Dock bottom"][side].to_owned()
            }
            Goal::Split(_, side) => format!(
                "Split frame · {}",
                ["left", "right", "above", "below"][side]
            ),
            Goal::Join(t, after) => format!(
                "Tab {} {}",
                if after { "after" } else { "before" },
                t.label()
            ),
            Goal::Float(_) => {
                area = area.translate(-origin(ui));
                if local_only(ui) {
                    area = local_frame(area, bounds);
                }
                "Float panel".to_owned()
            }
        };
        if here == host || (root && floating) {
            if !floating {
                if here != egui::ViewportId::ROOT {
                    bounds = ui.available_rect_before_wrap();
                    bounds.max.y -= 10.;
                }
                area = self.projection(d, goal, bounds).unwrap_or(area);
            }
            super::super::drop_feedback::highlight(&painter, area);
            if let Some(mark) = mark {
                triangle(&painter, mark, 9., Color32::from_rgb(13, 59, 108));
                triangle(&painter, mark, 6., Color32::WHITE);
            }
        }
        if here == d.source {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if (here == host && !floating)
            || (floating
                && (root || here == d.source)
                && (viewport.contains(pointer) || here == d.source && root))
        {
            let title = d.moving.active().label();
            let text = painter.layout_no_wrap(
                format!("{title}  ·  {action}"),
                egui::FontId::proportional(13.),
                Color32::WHITE,
            );
            let size = text.size() + vec2(18., 12.);
            let mut at = pointer + vec2(16., 20.);
            if at.x + size.x > viewport.right() {
                at.x = pointer.x - size.x - 14.;
            }
            if at.y + size.y > viewport.bottom() {
                at.y = pointer.y - size.y - 14.;
            }
            let badge = Rect::from_min_size(at.min(viewport.max - size).max(viewport.min), size);
            painter.rect_filled(badge, 4., Color32::from_rgb(22, 58, 98));
            painter.rect_stroke(
                badge,
                4.,
                (1., Color32::from_rgb(112, 196, 255)),
                egui::StrokeKind::Inside,
            );
            painter.galley(badge.min + vec2(9., 6.), text, Color32::WHITE);
        }
    }
    fn control(&mut self, ui: &egui::Ui, r: &egui::Response, i: usize, t: PanelTab, moving: Tree) {
        if r.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = r.interact_pointer_pos()
        {
            let h = &self.layout.hosts[i];
            if i >= 4 && h.separate && local_only(ui) {
                ui.ctx().send_viewport_cmd(Cmd::StartDrag);
                return;
            }
            let grab = ui.input(|v| v.pointer.press_origin().unwrap_or(pos));
            let offset = if i >= 4 && moving.tabs() == h.tabs() {
                grab - h.local.map_or(Pos2::ZERO, |r| r.min)
            } else {
                vec2((grab.x - r.rect.left()).clamp(8., 320.), 14.)
            };
            self.drag = Some(Drag {
                source: ui.ctx().viewport_id(),
                moving,
                position: pos + origin(ui),
                ctrl: ui.input(|v| v.modifiers.ctrl),
                released: false,
                offset,
            });
        }
        if r.double_clicked() && i >= 4 {
            self.layout.hosts[i].maximized ^= true
        }
        r.context_menu(|ui| self.actions(ui, i, t));
    }

    fn actions(&mut self, ui: &mut egui::Ui, i: usize, t: PanelTab) {
        ui.menu_button("Allow Dock", |ui| {
            for (a, label) in ["Vertical", "Horizontal"].into_iter().enumerate() {
                let blocked = &mut self.layout.blocked[a];
                let mut ok = !blocked.contains(&t);
                if ui
                    .add_enabled(i / 2 != a, egui::Checkbox::new(&mut ok, label))
                    .changed()
                {
                    if ok {
                        blocked.retain(|p| *p != t)
                    } else {
                        blocked.push(t)
                    }
                }
            }
        });
        if i >= 4
            && ui
                .button(if self.layout.hosts[i].maximized {
                    "Restore"
                } else {
                    "Maximize"
                })
                .clicked()
        {
            self.layout.hosts[i].maximized ^= true;
            ui.close()
        }
        if i < 4
            && ui
                .button(if self.layout.hosts[i].pinned {
                    "Unpin"
                } else {
                    "Pin"
                })
                .clicked()
        {
            self.layout.hosts[i].pinned ^= true;
            self.popups[i] = Default::default();
            ui.close()
        }
        if i >= 4 && local_only(ui) {
            let h = &mut self.layout.hosts[i];
            if ui
                .button(if h.separate {
                    "Float in Main Window"
                } else {
                    "Move to Separate Window"
                })
                .clicked()
            {
                h.separate = !h.separate;
                h.launch = None;
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                ui.close();
            }
        }
        self.detach(ui, i, t);
        if ui.button("Close").clicked() {
            self.close(ui.ctx(), i);
            ui.close()
        }
    }
    fn detach(&mut self, ui: &mut egui::Ui, i: usize, t: PanelTab) {
        let goal = if i < 4 {
            let p = ui.min_rect().min + origin(ui);
            Some(Goal::Float([p.x, p.y]))
        } else {
            [0, 1, 3, 2]
                .into_iter()
                .find(|&s| self.layout.allows(s, &[t]))
                .map(Goal::Edge)
        };
        if ui
            .add_enabled(
                goal.is_some(),
                egui::Button::new(if i < 4 { "Float" } else { "Dock" }).small(),
            )
            .clicked()
        {
            self.pending = Some((Tree::stack(vec![t]), goal.unwrap()));
            ui.close_kind(egui::UiKind::Menu)
        }
    }
    fn caption(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        t: PanelTab,
        original: Tree,
        tabs: &[PanelTab],
    ) {
        let row = ui.max_rect();
        let focused = self.focused && self.last == Some(t);
        let fill = if focused {
            ui.visuals().selection.bg_fill
        } else if ui.visuals().dark_mode {
            Color32::from_gray(77)
        } else {
            Color32::from_gray(218)
        };
        ui.painter().rect_filled(row, 0., fill);
        let narrow = row.width() < 155.;
        let width = (row.width() / 2.).min(17.);
        let slot = |index: usize| {
            Rect::from_center_size(
                row.right_center() - vec2(width * (index as f32 + 0.5), 0.),
                vec2(width, row.height()),
            )
        };
        let arrow = slot(if narrow { 1 } else { 2 });
        let mut space = row;
        space.max.x = arrow.left();
        // Leave a distinct group drag handle even for a truncated name.
        if space.width() > 20. {
            let mut title = space;
            title.min.x += 4.;
            title.max.x -= 18.;
            if title.is_positive() {
                let mut name = region(ui, "name", title);
                let response = name
                    .horizontal_centered(|ui| {
                        ui.add(
                            egui::Label::new(t.label())
                                .truncate()
                                .sense(Sense::click_and_drag()),
                        )
                    })
                    .inner;
                space.min.x = response.rect.right().min(title.right());
                self.control(ui, &response, i, t, Tree::stack(vec![t]));
            }
        }
        if space.is_positive() {
            let handle = ui.interact(space, ui.scope_id().with("group"), Sense::click_and_drag());
            self.control(ui, &handle, i, t, original);
        }
        let dropdown =
            panel_tools::icon_button(ui, arrow, "Select tab and panel actions", |p, c, s| {
                triangle(p, c, 3.5, s.color)
            });
        egui::Popup::menu(&dropdown).show(|ui| {
            for &tab in tabs {
                if ui.selectable_label(tab == t, tab.label()).clicked() {
                    self.reveal(tab);
                    ui.close();
                }
            }
            ui.separator();
            self.actions(ui, i, t);
        });
        if !narrow {
            let h = &mut self.layout.hosts[i];
            if i < 4 {
                if panel_tools::icon_button(
                    ui,
                    slot(1),
                    if h.pinned { "Unpin" } else { "Pin" },
                    |p, c, s| {
                        let at = |x, y| c + if h.pinned { vec2(x, y) } else { vec2(y, -x) };
                        p.line_segment([at(-3., -4.), at(3., -4.)], s);
                        for x in [-2., 2.] {
                            p.line_segment([at(x, -4.), at(x, 1.)], s);
                        }
                        p.line_segment([at(-4., 1.), at(4., 1.)], s);
                        p.line_segment([at(0., 1.), at(0., 5.)], s);
                    },
                )
                .clicked()
                {
                    h.pinned ^= true;
                    self.popups[i] = Default::default();
                }
            } else if panel_tools::icon_button(
                ui,
                slot(1),
                if h.maximized { "Restore" } else { "Maximize" },
                |p, c, s| {
                    let box_at = |c| Rect::from_center_size(c, Vec2::splat(8.));
                    if h.maximized {
                        p.rect_stroke(box_at(c + vec2(1., -1.)), 0., s, egui::StrokeKind::Inside);
                        p.rect_filled(box_at(c + vec2(-1., 1.)), 0., fill);
                    }
                    p.rect_stroke(
                        box_at(if h.maximized { c + vec2(-1., 1.) } else { c }),
                        0.,
                        s,
                        egui::StrokeKind::Inside,
                    );
                },
            )
            .clicked()
            {
                h.maximized ^= true;
            }
        }
        if panel_tools::icon_button(ui, slot(0), "Close group", panel_tools::cross).clicked() {
            self.close(ui.ctx(), i);
        }
    }
    fn node(&mut self, parent: &mut egui::Ui, r: Rect, i: usize, n: &Tree, body: &mut Body) {
        if r.width() < 10. || r.height() < 10. {
            return;
        }
        let tabs = n.tabs();
        let mut child = region(parent, ("tile", i, tabs[0]), r);
        let ui = &mut child;
        if let Tree::Split {
            children,
            across,
            ratio,
        } = n
        {
            let caption = Rect::from_min_size(r.min, vec2(r.width(), 15.));
            let response = ui.interact(
                caption,
                ui.scope_id().with("outer"),
                Sense::click_and_drag(),
            );
            ui.painter()
                .rect_filled(caption, 2., ui.visuals().faint_bg_color);
            ui.painter().text(
                caption.center(),
                egui::Align2::CENTER_CENTER,
                "···  Group  ···",
                egui::FontId::proportional(11.),
                ui.visuals().weak_text_color(),
            );
            let whole = self.layout.hosts[i]
                .tree
                .as_ref()
                .unwrap()
                .subtree(tabs[0], *tabs.last().unwrap())
                .clone();
            self.control(ui, &response, i, tabs[0], whole);
            let mut area = r;
            area.min.y += 16.;
            let a = usize::from(!across);
            let parts = halves(area, *across, *ratio);
            for (part, tree) in parts.into_iter().zip(children.iter()) {
                self.node(ui, part, i, tree, body)
            }
            let mut bar = area;
            bar.min[a] = parts[0].max[a];
            bar.max[a] = parts[1].min[a];
            let handle = ui
                .interact(bar, ui.scope_id().with("divider"), Sense::drag())
                .on_hover_cursor(if *across {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
            ui.painter()
                .rect_filled(bar, 1., ui.visuals().widgets.inactive.bg_fill);
            if handle.dragged() {
                let f = (*ratio + handle.drag_delta()[a] / area.size()[a].max(1.)).clamp(0.1, 0.9);
                self.layout.hosts[i].tree.as_mut().unwrap().resize(
                    tabs[0],
                    children[1].tabs()[0],
                    f,
                )
            }
            return;
        }
        let Tree::Tabs { active: t, .. } = *n else {
            return;
        };
        let original = self.layout.hosts[i]
            .tree
            .as_mut()
            .unwrap()
            .stack_mut(t)
            .clone();
        if ui.is_enabled() && ui.rect_contains_pointer(r) && ui.input(|v| v.pointer.any_pressed()) {
            self.last = Some(t);
            self.focused = true
        }
        let focus = self.focus == Some(t);
        let header = Rect::from_min_size(r.min, vec2(r.width(), 22.));
        let mut head = region(ui, "header", header);
        self.caption(&mut head, i, t, original, &tabs);
        let mut content = r;
        content.min.y += 25.;
        let zone = if self.layout.standalone(i) {
            Zone::Occluded
        } else if i < 4 && !self.layout.hosts[i].pinned {
            Zone::Popup
        } else {
            Zone::Frame
        };
        if zone == Zone::Frame {
            content.max.y -= STRIP_EXTENT + 2.;
        }
        if content.is_positive() {
            let mut info = egui::UiStackInfo::default();
            if focus {
                info = info.with_tag("panel-activated");
            }
            let mut region = ui.new_child(
                egui::UiBuilder::new()
                    .ui_stack_info(info)
                    .scope_id(egui::Id::unique(("panel contents", self.owner, t)))
                    .max_rect(content)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            region.set_clip_rect(content.intersect(ui.clip_rect()));
            egui::ScrollArea::both()
                .id_salt(("panel", t))
                .auto_shrink([false, false])
                .show(&mut region, |ui| {
                    ui.set_max_width(content.width());
                    ui.set_max_height(content.height());
                    let refresh = matches!(t, Storage | Reuse)
                        && self.last == Some(t)
                        && self.owns_refresh(ui.ctx().viewport_id())
                        && ui.is_enabled()
                        && (t == Reuse || !ui.ctx().text_edit_focused())
                        && !egui::Popup::is_any_open(ui.ctx())
                        && free::exact_key(ui, egui::Key::F5, |m| m.is_none());
                    body(ui, t, refresh);
                });
        }
        if zone == Zone::Occluded {
            let bounds = self.layout.hosts[i]
                .local
                .unwrap_or_else(|| ui.input(|v| v.content_rect()));
            self.target(ui, i, bounds, None, vec![], zone);
            return;
        }
        let split = (!self.settings.disable_fractal).then_some(content);
        if zone == Zone::Popup {
            // The edge rail already rendered the frame's only tab strip.
            // Anchor the grouping marker to its actual visible buttons.
            if let Some(rail) = self
                .targets
                .iter()
                .find(|target| target.host == i && target.zone == Zone::Rail)
            {
                let buttons = rail
                    .tabs
                    .iter()
                    .copied()
                    .filter(|(tab, _)| tabs.contains(tab))
                    .map(|(tab, button)| {
                        (
                            tab,
                            Rect::from_min_max(
                                rail.rect.clamp(button.min),
                                rail.rect.clamp(button.max),
                            ),
                        )
                    })
                    .collect();
                self.target(ui, i, r, split, buttons, zone);
            }
            return;
        }
        let mut foot = r;
        foot.min.y = foot.max.y - STRIP_EXTENT;
        let mut footer = region(ui, "tabs", foot);
        let mut buttons = Vec::new();
        tab_strip(&mut footer, false, |ui| {
            for tab in tabs {
                let response = tab_button(ui, tab, t == tab);
                if focus && tab == t {
                    response.scroll_to_me(Some(egui::Align::Center))
                }
                if response.clicked() {
                    self.reveal(tab)
                }
                self.control(ui, &response, i, tab, Tree::stack(vec![tab]));
                if self.drag.is_some() {
                    buttons.push((tab, response.rect));
                }
            }
        });
        if !buttons.is_empty() {
            self.target(ui, i, r, split, buttons, zone)
        }
    }
    fn dock(&mut self, ui: &mut egui::Ui, i: usize, bounds: Rect, body: &mut Body) {
        let Some(tree) = self.visible(i) else {
            self.popups[i] = Popup::default();
            return;
        };
        let a = i / 2;
        let pinned = self.layout.hosts[i].pinned;
        let max = (bounds.size()[a] * 0.37).max(45.);
        let size = self.layout.hosts[i].size.min(max);
        let id = ("panel dock", i);
        let panel = match i {
            0 => egui::Panel::left(id),
            1 => egui::Panel::right(id),
            2 => egui::Panel::top(id),
            _ => egui::Panel::bottom(id),
        };
        let now = ui.input(|v| v.time);
        let rail = panel
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(2))
            .resizable(false)
            .exact_size(if pinned { size } else { STRIP_EXTENT + 4. })
            .show(ui, |ui| {
                let r = ui.available_rect_before_wrap();
                if pinned {
                    self.node(
                        ui,
                        r.shrink2(if a == 0 { vec2(4., 0.) } else { vec2(0., 4.) }),
                        i,
                        &tree,
                        body,
                    );
                    self.resize(ui, r, i, max);
                    return;
                }
                let mut hover = None;
                let mut buttons = Vec::new();
                tab_strip(ui, a == 0, |ui| {
                    for t in tree.tabs() {
                        let active = self.popups[i].open && self.showing(t);
                        let response = if a == 0 {
                            edge_tab(ui, t, active)
                        } else {
                            tab_button(ui, t, active)
                        };
                        self.control(ui, &response, i, t, Tree::stack(vec![t]));
                        if response.clicked() {
                            self.reveal(t)
                        }
                        if response.hovered() {
                            hover = Some(t)
                        }
                        if self.drag.is_some() {
                            buttons.push((t, response.rect));
                        }
                    }
                });
                if !buttons.is_empty() {
                    self.target(ui, i, r, None, buttons, Zone::Rail);
                }
                let popup = &mut self.popups[i];
                if let Some(t) = hover
                    && self.drag.is_none()
                    && !popup.latched
                {
                    let start = popup.hover.filter(|v| v.0 == t).map_or(now, |v| v.1);
                    popup.hover = Some((t, start));
                    if now - start >= f64::from(self.settings.delay) / 1000. {
                        popup.open = true;
                        self.layout.hosts[i].tree.as_mut().unwrap().activate(t)
                    } else {
                        ui.ctx().request_repaint()
                    }
                } else {
                    popup.hover = None
                }
            })
            .response
            .rect;
        if pinned {
            return;
        }
        let progress = if self.settings.animate {
            ui.ctx().animate_bool_with_time(
                ui.scope_id().with(("fly", i)),
                self.popups[i].open,
                self.settings.speed as f32 / 1000.,
            )
        } else {
            f32::from(self.popups[i].open)
        };
        if progress <= 0. {
            return;
        }
        let area = popup_bounds(rail, i, size);
        let tree = self.visible(i).unwrap_or(tree);
        self.popups[i].area = Some(area);
        egui::Area::new(egui::Id::unique(("panel_popup", i)))
            .fixed_pos(area.min)
            .default_size(area.size())
            .movable(false)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                ui.set_min_size(area.size());
                ui.set_opacity(progress);
                if !self.popups[i].open {
                    ui.disable()
                }
                let frame = egui::Frame::window(ui.style()).inner_margin(0);
                ui.painter().add(frame.paint(area));
                let r = area.shrink(4.);
                self.node(ui, r.shrink(4.), i, &tree, body);
                self.resize(ui, r, i, max)
            });
        let inside = ui.input(|v| {
            v.pointer
                .hover_pos()
                .is_some_and(|p| area.contains(p) || rail.contains(p))
        });
        let popup = &mut self.popups[i];
        // Modal dialogs are rendered by the panel body. Keep that body alive
        // while the pointer interacts with the dialog outside the flyout.
        if inside
            || egui::Popup::is_any_open(ui.ctx())
            || ui.memory(|m| m.top_modal_layer().is_some())
            || self.drag.is_some()
        {
            popup.hold = now + f64::from(self.settings.hide_delay) / 1000.
        } else if ui.input(|v| v.pointer.any_pressed()) || !popup.latched && now >= popup.hold {
            *popup = Popup::default();
            ui.ctx().request_repaint()
        } else if !popup.latched {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64((popup.hold - now).max(0.)))
        }
    }
    fn resize(&mut self, ui: &mut egui::Ui, mut bar: Rect, i: usize, max: f32) {
        let a = i / 2;
        let sign = if i.is_multiple_of(2) {
            bar.min[a] = bar.max[a] - 3.;
            1.
        } else {
            bar.max[a] = bar.min[a] + 3.;
            -1.
        };
        let r = ui
            .interact(
                bar.expand(1.),
                ui.scope_id().with(("resize", i)),
                Sense::drag(),
            )
            .on_hover_cursor(if a == 0 {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::ResizeVertical
            });
        ui.painter()
            .rect_filled(bar, 0., ui.visuals().widgets.inactive.bg_fill);
        if r.dragged() {
            let size = &mut self.layout.hosts[i].size;
            *size = (size.min(max) + sign * r.drag_delta()[a]).clamp(
                if a == 0 {
                    165.0_f32.min(max)
                } else {
                    100.0_f32.min(max)
                },
                max,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn local_dashboard_keeps_its_modal_alive_without_activating_siblings() {
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let mut docks = DockState::default();
        for (t, x) in [(Messages, 500.), (Simulation, 10.)] {
            docks.reveal(t);
            assert!(
                docks
                    .layout
                    .relocate(Tree::stack(vec![t]), Goal::Float([x, 50.]))
            );
        }
        for frame in 0..7 {
            let mut modal_enabled = false;
            let mut other = false;
            let mut output =
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(rect([0., 0., 1200., 800.])),
                        ..Default::default()
                    },
                    |ui| {
                        docks.show(
                            ui,
                            &PanelSettings::default(),
                            Editor::Project(Some(Tab::Schematic)),
                            false,
                            |ui, t, _| {
                                if t == Simulation {
                                    let modal = surface::dialog(ui.ctx(), "test floating modal")
                                        .show(ui.ctx(), |dialog| {
                                            modal_enabled = dialog.is_enabled();
                                            dialog.label("Advanced Analysis Settings");
                                        });
                                    own_dialog(ui, &modal.response);
                                } else if t == Messages && ui.is_enabled() {
                                    other = true;
                                }
                            },
                        );
                    },
                );
            output.textures_delta.clear();
            if frame > 1 {
                assert!(modal_enabled, "modal absent on frame {frame}");
                assert!(!other, "sibling remained active on frame {frame}");
            }
        }
    }
    #[test]
    fn auto_hidden_components_owns_column_dialog_until_dismissal() {
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let mut docks = DockState::default();
        let host = docks.layout.index(Components);
        docks.layout.hosts[host].pinned = false;
        docks.reveal(Components);
        let mut filter = crate::desktop::ui::simulation_filter::Filter::default();
        let settings = PanelSettings {
            animate: false,
            ..Default::default()
        };
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect([0., 0., 1200., 800.])),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.style_mut().animation_time = 0.;
                    docks.show(
                        ui,
                        &settings,
                        Editor::Project(Some(Tab::Schematic)),
                        false,
                        |ui, tab, _| {
                            if tab == Components {
                                filter.header(ui);
                            }
                        },
                    );
                },
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|s| {
                    let egui::Shape::Text(t) = s.shape else {
                        return None;
                    };
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        frame(vec![]);
        let header = frame(vec![])["Project Components"];
        let mut click = |pos, button| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(vec![press(false)]);
            frame(vec![]);
            frame(vec![])
        };
        let menu = click(header, egui::PointerButton::Secondary);
        let dialog = click(menu["Select Columns…"], egui::PointerButton::Primary);
        let dialog = click(dialog["Simulation"], egui::PointerButton::Primary);
        let applied = click(dialog["OK"], egui::PointerButton::Primary);
        assert!(
            applied
                .keys()
                .any(|t| t.starts_with("Project Components") && t.contains("Simulation"))
        );
        click(pos2(600., 400.), egui::PointerButton::Primary);
        assert!(!docks.layout.hosts[host].pinned);
        assert!(!docks.popups[host].open);
    }
    #[test]
    fn frame_owns_the_tab_strip_and_standalone_float_blocks_drops() {
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let mut d = DockState {
            editor: Editor::Project(Some(Tab::Pcb)),
            ..Default::default()
        };
        d.reveal(Messages);
        let area = rect([0., 0., 400., 300.]);
        d.drag = Some(Drag {
            moving: Tree::stack(vec![Projects]),
            source: egui::ViewportId::ROOT,
            position: area.center(),
            ctrl: false,
            released: false,
            offset: Vec2::ZERO,
        });
        let render = |d: &mut DockState| {
            let i = d.layout.index(Messages);
            let tree = d.visible(i).unwrap();
            let mut height = 0.;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                d.node(ui, area, i, &tree, &mut |ui, _, _| {
                    height = ui.max_rect().height()
                });
            });
            output.textures_delta.clear();
            height
        };
        let pinned = render(&mut d);
        let frame = d.targets.last().unwrap();
        assert_eq!(frame.zone, Zone::Frame);
        assert_eq!(frame.tabs.len(), 1);
        assert!(frame.tabs[0].1.is_positive());
        d.targets.clear();
        d.layout.hosts[3].pinned = false;
        let button = rect([2., 302., 80., 24.]);
        d.targets.push(Target {
            host: 3,
            viewport: egui::ViewportId::ROOT,
            offset: Vec2::ZERO,
            rect: button,
            content: None,
            tabs: vec![(Messages, button)],
            zone: Zone::Rail,
        });
        let popup = render(&mut d);
        assert_eq!(popup - pinned, STRIP_EXTENT + 2.);
        let target = d.targets.last().unwrap();
        assert_eq!(target.zone, Zone::Popup);
        assert!(
            matches!(target.goal(d.drag.as_ref().unwrap()),Some((Goal::Join(Messages,true),Some(p))) if button.contains(p))
        );
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Messages]), Goal::Float([0., 0.]))
        );
        assert_eq!(render(&mut d), popup);
        assert_eq!(d.targets.last().unwrap().zone, Zone::Occluded);
        assert!(matches!(
            d.landing(d.drag.as_ref().unwrap(), area.size(), &d.targets)
                .0,
            Goal::Float(_)
        ));
        for goal in [Goal::Join(Messages, true), Goal::Split(Messages, 2)] {
            assert!(!d.layout.relocate(Tree::stack(vec![Projects]), goal));
        }
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Messages]), Goal::Edge(3))
        );
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Projects]), Goal::Join(Messages, true))
        );
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Messages, Projects]), Goal::Float([0., 0.]))
        );
        d.targets.clear();
        assert_eq!(render(&mut d), pinned);
        assert_eq!(d.targets.last().unwrap().tabs.len(), 2);
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Navigator]), Goal::Split(Messages, 2))
        );
        d.layout.validate().unwrap();
    }
    #[test]
    fn workspace_handles_win_over_occupied_edges_but_leave_tabs_reachable() {
        let docks = DockState::default();
        let root = egui::ViewportId::ROOT;
        let mut drag = Drag {
            moving: Tree::stack(vec![Messages]),
            position: pos2(11., 300.),
            ctrl: false,
            offset: Vec2::ZERO,
            source: root,
            released: false,
        };
        let targets = [
            Target {
                host: 0,
                viewport: root,
                offset: Vec2::ZERO,
                rect: rect([0., 0., 24., 600.]),
                tabs: vec![],
                content: None,
                zone: Zone::Edge,
            },
            Target {
                host: 0,
                viewport: root,
                offset: Vec2::ZERO,
                rect: rect([6., 2., 218., 596.]),
                tabs: vec![(Projects, rect([7., 575., 80., 20.]))],
                content: Some(rect([6., 27., 218., 545.])),
                zone: Zone::Frame,
            },
        ];
        let resolve = |d: &Drag| docks.landing(d, vec2(900., 600.), &targets).0;
        assert!(matches!(resolve(&drag), Goal::Edge(0)));
        drag.position = pos2(17., 583.);
        assert!(matches!(resolve(&drag), Goal::Join(Projects, false)));
        drag.position = pos2(17., 150.);
        assert!(matches!(resolve(&drag), Goal::Split(Projects, 0)));
        drag.position = pos2(7., 150.);
        assert!(matches!(resolve(&drag), Goal::Edge(0)));
    }
    #[test]
    fn preview_accounts_for_vacated_docks_and_opening_a_rail() {
        let mut docks = DockState {
            editor: Editor::Project(Some(Tab::Pcb)),
            ..Default::default()
        };
        docks.reveal(Projects);
        docks.reveal(Properties);
        docks.reveal(Messages);
        let bounds = rect([0., 0., 1000., 800.]);
        let mut drag = Drag {
            moving: Tree::stack(vec![Messages]),
            position: pos2(50., 100.),
            ctrl: false,
            offset: Vec2::ZERO,
            source: egui::ViewportId::ROOT,
            released: false,
        };
        let below = docks
            .projection(&drag, Goal::Split(Projects, 3), bounds)
            .unwrap();
        assert_eq!(below, rect([6., 410., 218., 388.]));
        let left = docks
            .projection(&drag, Goal::Split(Properties, 0), bounds)
            .unwrap();
        let rail = 1000. - STRIP_EXTENT - 4.;
        assert_eq!(left, rect([rail - 272., 24., 130., 768.]));
        assert_eq!(docks.layout.index(Messages), 3);
        let targets = [Target {
            host: 0,
            viewport: drag.source,
            offset: Vec2::ZERO,
            rect: bounds,
            content: None,
            tabs: vec![(Projects, rect([20., 90., 80., 20.]))],
            zone: Zone::Frame,
        }];
        let (goal, _, _, mark) = docks.landing(&drag, bounds.size(), &targets);
        assert!(matches!(goal, Goal::Join(Projects, false)));
        assert_eq!(mark, Some(pos2(20., 100.)));
        drag.position.x = 80.;
        assert_eq!(
            docks.landing(&drag, bounds.size(), &targets).3,
            Some(pos2(100., 100.))
        );
        drag.ctrl = true;
        assert!(matches!(
            docks.landing(&drag, bounds.size(), &targets).0,
            Goal::Float(_)
        ));
    }
    #[test]
    fn narrow_caption_preserves_drag_regions_overflow_and_whole_host_close() {
        use egui::Event;
        for width in [155., 112.] {
            let ctx = egui::Context::default();
            surface::install(&ctx);
            let mut docks = DockState::default();
            docks.reveal(Violations);
            docks.reveal(Projects);
            let tabs = [Projects, Navigator, Pcb, Violations];
            let frame = |docks: &mut DockState, events| {
                let mut result = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        docks.track(ui);
                        let mut head = region(ui, "caption", rect([0., 0., width, 22.]));
                        docks.caption(
                            &mut head,
                            0,
                            docks.last.unwrap_or(Projects),
                            Tree::stack(tabs.to_vec()),
                            &tabs,
                        );
                    },
                );
                result.textures_delta.clear();
                result
            };
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let click = |docks: &mut DockState, pos| {
                frame(docks, vec![Event::PointerMoved(pos), button(pos, true)]);
                frame(docks, vec![button(pos, false)]);
            };
            frame(&mut docks, vec![]);
            let arrow = width - if width >= 155. { 42.5 } else { 25.5 };
            click(&mut docks, pos2(arrow, 11.));
            frame(&mut docks, vec![]);
            let menu = frame(&mut docks, vec![]);
            let item = |label: &str| {
                menu.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label}"))
            };
            item("Float");
            item("Unpin");
            click(&mut docks, item(Violations.label()));
            assert_eq!(docks.last, Some(Violations));
            frame(&mut docks, vec![]);
            for (x, members) in [(12., 1), (arrow - 16., tabs.len())] {
                let p = pos2(x, 11.);
                frame(&mut docks, vec![Event::PointerMoved(p), button(p, true)]);
                frame(&mut docks, vec![Event::PointerMoved(p + vec2(0., 30.))]);
                assert_eq!(docks.drag.as_ref().unwrap().moving.tabs().len(), members);
                frame(
                    &mut docks,
                    vec![Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                );
                assert!(docks.drag.is_none());
                frame(&mut docks, vec![button(p, false)]);
            }
            click(&mut docks, pos2(width - 8., 11.));
            assert!(!docks.opened(Projects) && !docks.opened(Violations));
        }
    }

    #[test]
    fn clamp_after_monitor_change_and_snap_either_side() {
        let mut b = [-1700., 840., 1300., 400.];
        fit(&mut b, vec2(1000., 740.));
        assert_eq!(b, [0., 340., 1000., 400.]);
        let other = rect([310., 145., 200., 140.]);
        for (x, expected) in [(205., 210.), (506., 510.), (540., 540.)] {
            let p = snap(pos2(x, 30.), vec2(100., 260.), [other].into_iter());
            assert_eq!(p.x, expected)
        }
    }
}
