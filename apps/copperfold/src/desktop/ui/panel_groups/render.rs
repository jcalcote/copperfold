use super::*;
use egui::{ViewportCommand as Cmd, pos2, vec2};
type Body<'a> = dyn FnMut(&mut egui::Ui, PanelTab, bool) + 'a;
pub(super) struct Target {
    rect: Rect,
    goal: Goal,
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
        self.targets.clear();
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
            self.target(ui, i, edge, Goal::Edge(i));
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
            {
                self.popups[i] = Popup::default()
            }
        }
        let focused =
            ui.input(|i| i.focused || i.raw.viewports.values().any(|v| v.focused == Some(true)));
        self.hidden = settings.hide && !focused;
        let modal = !ui.is_enabled()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || self.library.editing;
        if self.hidden || modal {
            for h in self.layout.hosts.iter_mut().skip(4) {
                h.launch = None
            }
            self.drag = None;
        } else {
            for i in 4..self.layout.hosts.len() {
                let Some(tree) = self.visible(i) else {
                    self.layout.hosts[i].launch = None;
                    continue;
                };
                if self.layout.hosts[i].hidden {
                    self.layout.hosts[i].launch = None;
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
                let opacity = if interactive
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
                let title = tree
                    .tabs()
                    .into_iter()
                    .map(PanelTab::label)
                    .collect::<Vec<_>>()
                    .join(" · ");
                surface::panel(&ctx, h.id, &title, launch, h.maximized, opacity, |root| {
                    if focus {
                        root.ctx().send_viewport_cmd(Cmd::Focus)
                    }
                    if root.input(|v| v.viewport().close_requested()) {
                        self.close(root.ctx(), i);
                        return;
                    }
                    self.track(root);
                    self.keys(root, editor);
                    let h = &mut self.layout.hosts[i];
                    if !h.maximized {
                        if !spawning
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
                            root.ctx().send_viewport_cmd(Cmd::InnerSize(size))
                        }
                    }
                    let mut r = root.available_rect_before_wrap();
                    r.max.y -= 10.;
                    self.node(root, r, i, &tree, &mut body);
                    let corner = root.max_rect().max;
                    for distance in [4., 8., 12.] {
                        root.painter().line_segment(
                            [corner - vec2(distance, 0.), corner - vec2(0., distance)],
                            Stroke::new(1., root.visuals().text_color()),
                        );
                    }
                });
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
        if self.drag.as_ref().is_some_and(|d| d.released) {
            let d = self.drag.take().unwrap();
            let from = self.layout.index(d.moving.tabs()[0]);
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
                            .map(|(_, h)| rect(h.bounds)),
                    ),
                )
            }
            let goal = self
                .targets
                .iter()
                .rev()
                .find(|t| !d.ctrl && t.rect.contains(d.position))
                .map_or(Goal::Float([p.x, p.y]), |t| t.goal);
            self.pending = Some((d.moving, goal))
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
    fn target(&mut self, ui: &egui::Ui, i: usize, r: Rect, goal: Goal) {
        let Some(d) = &self.drag else { return };
        if d.ctrl
            || !self.layout.allows(i, &d.moving.tabs())
            || matches!(goal,Goal::Split(t,_)|Goal::Join(t,_) if d.moving.contains(t))
        {
            return;
        }
        let global = r.translate(origin(ui));
        self.targets.push(Target { rect: global, goal });
        if !global.contains(d.position) {
            return;
        }
        let p = d.position - origin(ui);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.scope_id().with("drop"),
        ));
        painter.rect_filled(r, 1., Color32::from_rgba_unmultiplied(48, 145, 255, 90));
        if matches!(goal, Goal::Join(..)) {
            triangle(&painter, p - vec2(0., 6.), 7., Color32::WHITE);
        }
    }
    fn control(&mut self, ui: &egui::Ui, r: &egui::Response, i: usize, t: PanelTab, moving: Tree) {
        if r.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = r.interact_pointer_pos()
        {
            let offset = if i >= 4 && moving.tabs() == self.layout.hosts[i].tabs() {
                ui.input(|v| v.pointer.press_origin().unwrap_or(pos))
                    .to_vec2()
            } else {
                vec2(60., 14.)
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
        if ui.input(|v| {
            v.pointer.any_pressed() && v.pointer.hover_pos().is_some_and(|p| r.contains(p))
        }) {
            self.last = Some(t);
            self.focused = true
        }
        let focus = self.focus == Some(t);
        let header = Rect::from_min_size(r.min, vec2(r.width(), 22.));
        let mut head = region(ui, "header", header);
        self.caption(&mut head, i, t, original, &tabs);
        let mut content = r;
        content.min.y += 25.;
        content.max.y -= STRIP_EXTENT + 2.;
        if content.is_positive() {
            let mut region = ui.new_child(
                egui::UiBuilder::new()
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
        let mut foot = r;
        foot.min.y = foot.max.y - STRIP_EXTENT;
        let mut footer = region(ui, "tabs", foot);
        let mut drop = Goal::Join(*tabs.last().unwrap(), true);
        let mut zone = r;
        if let Some(d) = &self.drag {
            let pos = d.position - origin(ui);
            let distances = [
                pos.x - r.left(),
                r.right() - pos.x,
                pos.y - r.top(),
                r.bottom() - pos.y,
            ];
            if !self.settings.disable_fractal
                && content.contains(pos)
                && let Some(side) = (0..4).find(|&s| distances[s] < r.size()[s / 2] * 0.25)
            {
                zone = halves(r, side < 2, 0.5)[side % 2];
                drop = Goal::Split(
                    tabs.iter()
                        .copied()
                        .find(|&p| !d.moving.contains(p))
                        .unwrap_or(t),
                    side,
                )
            }
        }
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
                if let Some(d) = &self.drag {
                    let p = d.position - origin(ui);
                    if response.rect.contains(p) {
                        drop = Goal::Join(tab, p.x >= response.rect.center().x)
                    }
                }
            }
        });
        self.target(ui, i, zone, drop)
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
                let mut goal = Goal::Join(tree.tabs()[0], false);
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
                        if let Some(d) = &self.drag {
                            let p = d.position - origin(ui);
                            if response.rect.contains(p) {
                                goal = Goal::Join(t, p[1 - a] >= response.rect.center()[1 - a])
                            }
                        }
                    }
                });
                self.target(ui, i, r, goal);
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
        let mut area = rail;
        if i.is_multiple_of(2) {
            area.min[a] = rail.max[a];
            area.max[a] = area.min[a] + size
        } else {
            area.max[a] = rail.min[a];
            area.min[a] = area.max[a] - size
        }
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
        if inside || egui::Popup::is_any_open(ui.ctx()) || self.drag.is_some() {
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
