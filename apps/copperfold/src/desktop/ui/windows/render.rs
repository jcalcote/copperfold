use super::*;
use bar::Bar;

// winit reports a monitor's extent but not its desktop origin. On X11
// RandR supplies the origin as well, including monitors left of the owner.
fn monitor(ctx: &egui::Context, point: Option<Pos2>) -> Rect {
    let (size, center) = ctx.input(|i| {
        let v = i.viewport();
        (
            v.monitor_size.unwrap_or(vec2(1920., 1080.)),
            v.outer_rect.map(|r| r.center()),
        )
    });
    #[cfg(not(target_os = "linux"))]
    let _ = (point, center);
    #[cfg(target_os = "linux")]
    let at = point.or(center).unwrap_or_default();
    #[cfg(target_os = "linux")]
    if ctx.input(|i| i.viewport().inner_rect.is_some())
        && let Some(area) = x_monitor(at, ctx.pixels_per_point())
    {
        return area;
    }
    // The saved point can be on a disconnected monitor. The primary
    // origin is the only safe default without desktop topology.
    primary_area(size)
}
fn primary_area(size: Vec2) -> Rect {
    Rect::from_min_size(Pos2::ZERO, size)
}
fn fit_window(bounds: &mut [f32; 4], screen: Rect) {
    for axis in 0..2 {
        bounds[axis + 2] = bounds[axis + 2].clamp(160., screen.size()[axis].max(160.));
        bounds[axis] = bounds[axis].clamp(
            screen.min[axis],
            (screen.max[axis] - bounds[axis + 2]).max(screen.min[axis]),
        );
    }
}
#[cfg(target_os = "linux")]
fn x_monitor(at: Pos2, scale: f32) -> Option<Rect> {
    use x11rb::{connection::Connection, protocol::randr::ConnectionExt};
    let (c, root) = x11rb::connect(None).ok()?;
    let screens = c
        .randr_get_monitors(c.setup().roots[root].root, true)
        .ok()?
        .reply()
        .ok()?;
    let areas: Vec<_> = screens
        .monitors
        .into_iter()
        .map(|m| {
            Rect::from_min_size(
                egui::pos2(m.x as f32, m.y as f32) / scale,
                vec2(m.width as f32, m.height as f32) / scale,
            )
        })
        .collect();
    areas
        .iter()
        .find(|a| a.contains(at))
        .or_else(|| areas.first())
        .copied()
}
impl Tree<ViewKey> {
    pub(super) fn minimum(&self) -> Vec2 {
        match self {
            Tabs { .. } => vec2(210., 145.),
            Split {
                vertical, children, ..
            } => {
                let a = children[0].minimum();
                let b = children[1].minimum();
                let axis = usize::from(!vertical);
                let mut size = a.max(b);
                size[axis] = a[axis] + b[axis] + 6.;
                size
            }
        }
    }
    pub(super) fn areas(
        &mut self,
        mut ui: Option<&mut egui::Ui>,
        rect: Rect,
        out: &mut Vec<(Id, Rect)>,
    ) {
        match self {
            Tabs { region, .. } => out.push((*region, rect)),
            Split {
                vertical,
                fraction,
                children,
            } => {
                let axis = usize::from(!*vertical);
                let size = rect.size()[axis] - 6.;
                let lo = children[0].minimum()[axis];
                let hi = (size - children[1].minimum()[axis]).max(lo);
                let cut = rect.min[axis] + (size * *fraction).clamp(lo, hi);
                let mut divider = rect;
                divider.min[axis] = cut;
                divider.max[axis] = cut + 6.;
                if let Some(ui) = ui.as_deref_mut() {
                    let r = ui
                        .interact(divider, ui.next_auto_id(), Sense::drag())
                        .on_hover_cursor(if *vertical {
                            egui::CursorIcon::ResizeHorizontal
                        } else {
                            egui::CursorIcon::ResizeVertical
                        });
                    ui.skip_ahead_auto_ids(1);
                    ui.painter()
                        .rect_filled(divider, 0., ui.style().interact(&r).bg_fill);
                    if r.dragged()
                        && let Some(p) = r.interact_pointer_pos()
                    {
                        *fraction = (p[axis] - rect.min[axis]).clamp(lo, hi) / size;
                    }
                }
                let mut a = rect;
                let mut b = rect;
                a.max[axis] = cut;
                b.min[axis] = cut + 6.;
                children[0].areas(ui.as_deref_mut(), a, out);
                children[1].areas(ui, b, out);
            }
        }
    }
}
impl Windows {
    fn restore_empty_main(&mut self, ctx: &egui::Context) {
        if self.main_full() && !self.hosts.iter().any(|h| h.id == MAIN) {
            self.toggle_full(ctx, MAIN);
            ctx.request_repaint();
        }
    }
    pub(in crate::desktop::ui) fn main_full(&self) -> bool {
        self.fullscreen.contains(&MAIN)
    }
    pub(in crate::desktop::ui) fn toggle_full(&mut self, ctx: &egui::Context, id: Id) {
        let on = self.fullscreen.insert(id);
        // Decorrelation of client and outer geometry can accumulate a
        // title-bar offset across repeated native fullscreen transitions.
        if on {
            if let Some((client, outer)) = ctx.input(|i| {
                let v = i.raw.viewports.get(&viewport(id))?;
                let client = v.inner_rect?;
                (v.maximized != Some(true)).then_some((client, v.outer_rect?.min))
            }) {
                let position = self
                    .normal
                    .get(&id)
                    .filter(|(p, _)| *p == client.min)
                    .map_or(outer, |(_, old)| old.min);
                self.normal.insert(
                    id,
                    (client.min, Rect::from_min_size(position, client.size())),
                );
            } else {
                self.normal.remove(&id);
            }
        } else {
            self.fullscreen.remove(&id);
            if let Some((_, rect)) = self.normal.get(&id) {
                self.relocate.insert(id, (*rect, 0));
            }
        }
        ctx.send_viewport_cmd_to(viewport(id), Cmd::Fullscreen(on));
    }
    pub(super) fn arrange(&mut self, ctx: &egui::Context, vertical: bool) {
        let screen = monitor(ctx, None);
        let ids: Vec<_> = std::iter::once(MAIN)
            .chain(self.hosts.iter().map(|h| h.id).filter(|&id| id != MAIN))
            .collect();
        let axis = usize::from(!vertical);
        let mut cell = screen.size();
        cell[axis] /= ids.len() as f32;
        for (index, id) in ids.into_iter().enumerate() {
            let mut p = screen.min;
            p[axis] += index as f32 * cell[axis];
            self.arrange
                .insert(id, Rect::from_min_size(p, cell - vec2(14., 46.)));
        }
        ctx.request_repaint()
    }
    fn place(&mut self, ui: &egui::Ui, id: Id) {
        if let Some(r) = self.arrange.remove(&id) {
            for cmd in [
                Cmd::Maximized(false),
                Cmd::MinInnerSize(vec2(290., 210.).min(r.size())),
                Cmd::InnerSize(r.size()),
            ] {
                ui.ctx().send_viewport_cmd(cmd)
            }
            // KWin constrains a move using the old frame size until it has
            // acknowledged the resize. A minimized window can report it late.
            self.relocate.insert(id, (r, 0));
            ui.ctx().request_repaint();
        } else if let Some((r, tries)) = self.relocate.remove(&id) {
            let ready = ui.input(|i| {
                i.viewport()
                    .inner_rect
                    .is_some_and(|b| (b.size() - r.size()).length() < 2.)
            });
            if ready && tries >= 2 || tries >= 12 {
                ui.ctx().send_viewport_cmd(Cmd::OuterPosition(r.min))
            } else {
                self.relocate.insert(id, (r, tries + 1));
                ui.ctx().request_repaint_after(Duration::from_millis(20))
            }
        }
        if self.focus == Some(id) {
            ui.ctx().send_viewport_cmd(Cmd::Minimized(false));
            ui.ctx().send_viewport_cmd(Cmd::Focus);
            self.focus = None;
        }
    }
    pub(in crate::desktop::ui) fn keys(&mut self, ui: &egui::Ui, id: Id) {
        if !ui.is_enabled()
            || ui.ctx().text_edit_focused()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ui.ctx())
        {
            return;
        }
        if free::exact_key(ui, egui::Key::F4, |m| m.shift && !m.ctrl && !m.alt) {
            self.tile(id, None)
        }
        if free::exact_key(ui, egui::Key::F5, |m| m.alt && !m.shift && !m.ctrl)
            && (self.fullscreen.contains(&id)
                || self.hosts.iter().any(|h| {
                    h.id == id
                        && matches!(
                            h.active().local(),
                            Free(_)
                                | Document(
                                    Tab::Pcb
                                        | Tab::Schematic
                                        | Tab::Child(_)
                                        | Tab::Symbols
                                        | Tab::Footprints
                                )
                        )
                }))
        {
            self.toggle_full(ui.ctx(), id)
        }
    }
    pub(in crate::desktop::ui) fn menu(&mut self, ui: &mut egui::Ui) {
        match self.window_menu(ui, MAIN) {
            Some(Tile(id, d)) => self.tile(id, d),
            Some(Merge) => self.merge(),
            Some(Arrange(v)) => self.arrange(ui.ctx(), v),
            _ => {}
        }
    }
    pub(super) fn target(
        &mut self,
        ui: &egui::Ui,
        host: Id,
        region: Id,
        rect: Rect,
        before: Option<ViewKey>,
    ) {
        let rect = rect.intersect(ui.clip_rect());
        if rect.is_positive() {
            self.targets.push(Target {
                host,
                region,
                rect,
                before,
            })
        }
    }
    fn draw_host(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        session: &mut Session<'_>,
        bar: &mut Bar<'_>,
    ) {
        self.place(ui, id);
        if self.drag.is_some() {
            free::exact_key(ui, egui::Key::Escape, |_| true);
        }
        self.layout_host(ui, id, session, bar);
        if self.drag.is_some() {
            let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::unique("active_bar"));
            if let Some(rect) = ui.memory(|m| {
                m.area_rect(layer.id)
                    .filter(|_| m.areas().is_visible(&layer))
            }) {
                self.chrome.push((id, rect));
            }
        }
        self.track_drag(ui, id, bar);
    }
    fn layout_host(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        session: &mut Session<'_>,
        bar: &mut Bar<'_>,
    ) {
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == id) else {
            let area = ui.available_rect_before_wrap();
            self.target(ui, id, MAIN, area, None);
            ui.centered_and_justified(|ui| {
                ui.label("Double-click a document in Projects to open it.")
            });
            return;
        };
        let rect = ui.available_rect_before_wrap();
        let mut areas = vec![];
        let full = self.fullscreen.contains(&id);
        if full || h.tree.minimum().x > rect.width() || h.tree.minimum().y > rect.height() {
            if full {
                if ui.small_button("Exit Full Screen    Alt+F5").clicked() {
                    bar.action = Some(Full(id))
                }
            } else {
                ui.horizontal(|ui| {
                    ui.menu_button(("Regions", bar::dropdown()), |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(280.)
                            .show(ui, |ui| {
                                for (_, _, v) in h.tree.leaves() {
                                    if let Some(i) = bar.items.iter().find(|i| i.key == v)
                                        && ui.selectable_label(v == h.active(), &i.label).clicked()
                                    {
                                        bar.action = Some(Select(v));
                                        ui.close()
                                    }
                                }
                            });
                    });
                    if ui.button("Merge All").clicked() {
                        bar.action = Some(Merge)
                    }
                });
            }
            areas.push((h.current, ui.available_rect_before_wrap()));
        } else {
            h.tree.areas(Some(ui), rect, &mut areas)
        }
        let leaves: Vec<_> = h
            .tree
            .leaves()
            .into_iter()
            .map(|(r, vs, v)| (r, vs.to_vec(), v))
            .collect();
        areas.sort_by_key(|(r, _)| *r != h.current);
        for (r, area) in areas {
            let Some((_, views, v)) = leaves.iter().find(|l| l.0 == r) else {
                continue;
            };
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(r).max_rect(area));
            child.set_clip_rect(area.intersect(ui.clip_rect()));
            bar.show(&mut child, self, id, r, views, *v);
            for (key, r) in bar.icons.drain(..) {
                let selected = match key {
                    Free(id) => session.files().insight(id, &r, r.rect),
                    Other(owner, _) => {
                        if let Session::Project(a) = session {
                            a.owner_mut(owner)
                                .and_then(|o| o.insight(&r, r.rect, Some(key.local())))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if selected.is_some() {
                    bar.action = Some(Select(key));
                    egui::Popup::close_all(ui.ctx());
                }
            }
            self.target(&child, id, r, area, None);
            let body = child.available_rect_before_wrap();
            let active = self.active == Some(*v);
            if active {
                ui.painter().hline(
                    area.x_range(),
                    area.top(),
                    Stroke::new(2., ui.visuals().selection.stroke.color),
                );
            }
            if !active
                && child.is_enabled()
                && child.rect_contains_pointer(body)
                && child.input(|i| i.pointer.primary_pressed())
            {
                bar.action = Some(Select(*v));
            }
            if body.is_positive() {
                let mut canvas = child.new_child(egui::UiBuilder::new().id_salt(*v).max_rect(body));
                canvas.set_clip_rect(child.clip_rect().intersect(body));
                session.content(&mut canvas, *v)
            }
        }
    }
}
impl Session<'_> {
    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        let items = self.items();
        let opt = self.prefs().bar;
        let mut w = std::mem::take(&mut self.files().windows);
        let docks = &mut self.files().docks;
        if std::mem::take(&mut docks.restore) {
            for id in &w.fullscreen {
                ui.ctx()
                    .send_viewport_cmd_to(viewport(*id), Cmd::Fullscreen(false))
            }
            w.restore(&docks.layout.design, &items);
            w.legacy = docks.layout.split;
        }
        let active = self.active();
        if self.files().docks.tile_document {
            self.files().docks.tile_document = false;
            w.tile(w.focused(), None)
        }
        if self.files().docks.full_document {
            self.files().docks.full_document = false;
            w.toggle_full(ui.ctx(), w.focused())
        }
        w.sync(&items, active, opt.remember);
        w.restore_empty_main(ui.ctx());
        w.drawn = true;
        if let Some((vertical, fraction)) = w.legacy
            && let Self::Project(a) = self
            && let Some(board) = a
                .document_id(Tab::Pcb)
                .map(|_| Document(Tab::Pcb).owned(a.session()))
            && w.find(board).is_some()
            && w.find(board) == w.find(Document(a.sheet_pane_tab()).owned(a.session()))
        {
            w.split(board, vertical);
            if let Some(h) = w.hosts.iter_mut().find(|h| h.views().contains(&board))
                && let Split { fraction: f, .. } = &mut h.tree
            {
                *f = fraction
            }
            w.legacy = None;
            self.files().docks.layout.split = None;
            w.sync(&items, active, opt.remember)
        }
        if let Self::Project(a) = self {
            a.panes.live = items
                .iter()
                .filter(|i| matches!(i.key,Other(id,_)if id==a.session()) && w.visible(i.key))
                .filter_map(|i| {
                    if let Document(t) = i.key.local() {
                        Some(t)
                    } else {
                        None
                    }
                })
                .collect();
        }
        let mut bar = Bar {
            items: &items,
            opt,
            middle: self.prefs().middle_close,
            previews: self.prefs().previews[1],
            paths: self.prefs().files.paths,
            icons: vec![],
            action: None,
            surfaces: vec![],
        };
        w.targets.clear();
        w.chrome.clear();
        w.covered.clear();
        w.covered.extend(self.files().docks.local_frames());
        w.draw_host(ui, MAIN, self, &mut bar);
        let blocked = !ui.is_enabled()
            || self.files().review.is_some()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || matches!(self,Self::Project(a) if a.closing()||a.group.close.is_some()||a.group.raise.is_some()||a.preferences_dialog.draft.is_some());
        let ctx = ui.ctx();

        for host in w.hosts.clone() {
            let id = host.id;
            if id == MAIN {
                continue;
            }
            let Some(item) = items.iter().find(|i| i.key == host.active()) else {
                continue;
            };
            let mut bounds = host.bounds;
            let spawning = !w.launched.contains_key(&id);
            if spawning {
                let screen = monitor(ctx, Some(egui::pos2(bounds[0], bounds[1])));
                fit_window(&mut bounds, screen);
            }
            surface::design(
                ctx,
                viewport(id),
                &format!("Copperfold — {} · {}", item.label, item.path),
                *w.launched.entry(id).or_insert(bounds),
                |ui, close| {
                    if let Self::Project(a) = self {
                        a.customization_window(ui);
                        a.stack_decision(ui, w.destination());
                    }
                    if blocked || bar.action.is_some() {
                        ui.disable();
                        ui.input_mut(|i| i.events.clear())
                    }
                    if ui.is_enabled()
                        && (close
                            || free::exact_key(ui, egui::Key::F4, |m| m.alt && !m.ctrl && !m.shift))
                    {
                        bar.action = Some(CloseWindow(id));
                        ui.disable();
                        ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::Focus);
                    }
                    let focused = w.focused() == id;
                    if !spawning
                        && !w.fullscreen.contains(&id)
                        && !w.arrange.contains_key(&id)
                        && let Some(h) = w.hosts.iter_mut().find(|h| h.id == id)
                    {
                        ui.input(|i| {
                            let v = i.viewport();
                            if let Some(r) = v.inner_rect
                                && v.minimized != Some(true)
                                && v.maximized != Some(true)
                                && r.is_positive()
                            {
                                let p = v.outer_rect.unwrap_or(r).min;
                                h.bounds = [p.x, p.y, r.width(), r.height()]
                            }
                        })
                    }
                    let design = focused
                        && !w.fullscreen.contains(&id)
                        && matches!(self,Self::Project(a) if a.tab.is_design()&&a.free.active.is_none()&&a.flow.active.is_none());
                    let menu_input = if let Self::Project(a) = self {
                        design && a.menu_keys(ui)
                    } else {
                        false
                    };
                    if ui.is_enabled() && !menu_input {
                        w.keys(ui, id);
                        if focused && ui.input(|i| i.focused) {
                            self.child_keys(ui, viewport(id));
                        } else if ui.input(|i| {
                            i.events
                                .iter()
                                .any(|e| matches!(e, egui::Event::WindowFocused(true)))
                        }) && w.focus.is_none()
                            && w.drag.is_none()
                            && !ui.input(|i| i.pointer.any_down())
                        {
                            bar.action = Some(Select(host.active()))
                        }
                    }
                    if design && let Self::Project(a) = self {
                        // Full Screen and Window act on this host's live tree.
                        std::mem::swap(&mut a.free.windows, &mut w);
                        a.design_bars(ui);
                        std::mem::swap(&mut a.free.windows, &mut w);
                    } else if !w.fullscreen.contains(&id) {
                        egui::MenuBar::new().ui(ui, |ui| {
                            ui.menu_button("View", |ui| {
                                if ui.button("Full Screen    Alt+F5").clicked() {
                                    bar.action = Some(Full(id));
                                    ui.close()
                                }
                            });
                            ui.menu_button("Window", |ui| {
                                if let Some(a) = w.window_menu(ui, id) {
                                    bar.action = Some(a)
                                }
                                egui::ScrollArea::vertical()
                                    .max_height(290.)
                                    .show(ui, |ui| {
                                        for (index, i) in items.iter().enumerate() {
                                            if ui
                                                .selectable_label(
                                                    Some(i.key) == active,
                                                    format!("{}  {}", index + 1, i.label),
                                                )
                                                .clicked()
                                            {
                                                bar.action = Some(Select(i.key));
                                                ui.close()
                                            }
                                        }
                                    });
                            });
                        });
                    }
                    w.draw_host(ui, id, self, &mut bar);
                },
            );
        }
        if blocked || bar.action.is_some() {
            w.drag = None;
        }
        if let Some((v, target, point, split)) = w.finish_drag(&bar.surfaces)
            && let Some(i) = items.iter().find(|i| i.key == v)
            && self.select(v)
        {
            if let Some(split) = split {
                w.apply_split(v, split, i.kind);
            } else if matches!(target, Some((MAIN, MAIN, _))) {
                w.prune(|k| k != v);
                w.hosts.push(Host::new(MAIN, v));
                w.focus = Some(MAIN);
                w.remember.insert(i.kind.into(), MAIN);
            } else {
                w.move_tab(v, target, i.kind, point)
            }
        }
        if let Some(action) = bar.action
            && !blocked
            && !matches!(self,Self::Project(a) if a.stack_ui.deciding())
        {
            if matches!(
                action,
                CloseWindow(_) | Close(_) | Same(_) | All | Save(..) | SaveAll
            ) && ctx.input(|i| !i.focused)
            {
                ctx.send_viewport_cmd(Cmd::Focus)
            }
            self.command(ctx, action, &mut w, &items);
            ctx.request_repaint()
        }
        if !w.arrange.is_empty()
            || !w.relocate.is_empty()
            || w.focus.is_some()
            || w.drag.is_some()
            || active != self.active()
        {
            ctx.request_repaint()
        }
        w.sync(&items, self.active(), opt.remember);
        w.restore_empty_main(ctx);
        if let Self::Project(a) = self {
            a.panes
                .drawings
                .retain(|id, _| a.documents.tabs.contains(&Tab::Drawing(*id)))
        }
        self.files().docks.layout.design = w.save(&items);
        self.files().windows = w;
    }
    fn child_keys(&mut self, ui: &mut egui::Ui, id: ViewportId) {
        if ui.ctx().text_edit_focused() {
            return;
        }
        if egui::Popup::is_any_open(ui.ctx()) {
            // B opened a popup on this viewport. Render it on subsequent frames
            // while keeping unrelated editor and document shortcuts blocked.
            if let Self::Project(a) = self {
                a.shortcut_popup(ui);
            }
            return;
        }
        match self {
            Self::Project(a) => {
                if a.label_drag.is_some() {
                    a.editor_keys(ui);
                    return;
                }
                let editor = a.panel_editor();
                a.free.docks.document_window = Some(id);
                a.free.docks.keys(ui, editor);
                if let Some(step) = a.free.docks.message_step.take() {
                    a.step_message(step);
                    return;
                }
                if std::mem::take(&mut a.free.docks.close_document)
                    && let Some(v) = a.active_view()
                {
                    a.close_view(ui.ctx(), v);
                    return;
                }
                if a.navigation_keys(ui) {
                    return;
                }
                if let Some(step) = diagnostics::message_key(ui) {
                    a.step_message(step);
                    return;
                }
                if a.free.active.is_some() {
                    a.free.shortcuts(ui)
                } else if let Some(i) = a.flow.active {
                    a.requirement_keys(ui, i)
                } else if !a.documents.tabs.is_empty() {
                    a.document_keys(ui);
                    if matches!(a.tab, Tab::Drawing(_)) {
                        a.drawing_keys(ui)
                    } else if a.tab.library().is_none() {
                        a.editor_keys(ui)
                    } else {
                        for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
                            if free::exact_key(ui, key, |m| m.command && !m.alt && !m.shift) {
                                a.change_history(redo)
                            }
                        }
                    }
                }
            }
            Self::Loose(f, n, p, _) => {
                f.docks.keys(ui, panel_groups::Editor::Free);
                f.standalone_keys(ui, n, p)
            }
        }
    }
}

#[cfg(test)]
mod regressions {
    use super::super::tests::item;
    use super::*;
    #[test]
    fn detached_editor_shortcuts_show_toolbar_popup_on_following_frames() {
        use crate::desktop::ui::Host as ProjectHost;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("detached.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Detached"))
            .unwrap();
        let host = ProjectHost::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.tab = Tab::Pcb;
        let ctx = egui::Context::default();
        let host = Id::new_v4();
        let id = viewport(host);
        let pcb = Document(Tab::Pcb).owned(app.session());
        app.free.windows.hosts = vec![Host::new(host, pcb)];
        app.free.windows.active = Some(pcb);
        let mut button = Pos2::ZERO;
        for n in 0..6 {
            let mut input = egui::RawInput {
                viewport_id: id,
                ..Default::default()
            };
            input.viewports.insert(id, Default::default());
            if n == 0 {
                input.events.push(egui::Event::Key {
                    key: egui::Key::B,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            if n >= 4 {
                input.events.push(egui::Event::PointerMoved(button));
                input.events.push(egui::Event::PointerButton {
                    pos: button,
                    button: egui::PointerButton::Primary,
                    pressed: n == 4,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut out = ctx.run_ui(input, |ui| Session::Project(&mut app).child_keys(ui, id));
            out.textures_delta.clear();
            if n == 3 {
                button = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == "Customize…" => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .expect("detached toolbar popup");
            }
        }
        assert!(app.customization.is_some());
        let applied = app.preferences.clone();
        let draw = |app: &mut DesktopApp, viewport_id, events| {
            let mut input = egui::RawInput {
                viewport_id,
                events,
                ..Default::default()
            };
            input.viewports.insert(id, Default::default());
            let mut out = ctx.run_ui(input, |ui| {
                assert!(app.customization_window(ui));
                assert!(!ui.is_enabled());
            });
            out.textures_delta.clear();
            out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Customizing PCB Editor"))
        };
        for _ in 0..3 {
            assert!(!draw(&mut app, ViewportId::ROOT, vec![]));
            draw(&mut app, id, vec![]);
        }
        assert!(draw(&mut app, id, vec![]));
        draw(
            &mut app,
            ViewportId::ROOT,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(app.customization.is_none());
        assert_eq!(app.preferences, applied);
    }
    #[test]
    fn stale_monitor_position_falls_back_inside_primary() {
        for mut b in [[2300., 100., 960., 680.], [-2300., 100., 3100., 1800.]] {
            let screen = primary_area(vec2(1920., 1080.));
            fit_window(&mut b, screen);
            assert!(screen.contains_rect(Rect::from_min_size(
                egui::pos2(b[0], b[1]),
                vec2(b[2], b[3])
            )))
        }
    }
    #[test]
    fn last_detach_exits_native_fullscreen_and_disarms_main_editor() {
        let ctx = egui::Context::default();
        let a = Document(Tab::Schematic).owned(Id::new_v4());
        let items = [item(a, "A")];
        for pointer in [None, Some(egui::pos2(510., 120.))] {
            let mut w = Windows::default();
            w.sync(&items, Some(a), false);
            w.fullscreen.insert(MAIN);
            w.move_tab(a, None, "Schematic", pointer);
            w.sync(&items, Some(a), false);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                w.restore_empty_main(ui.ctx());
                assert!(!w.main_editor_input(ui));
                assert!(!w.main_full());
            });
            assert!(
                out.viewport_output[&ViewportId::ROOT]
                    .commands
                    .iter()
                    .any(|c| matches!(c, Cmd::Fullscreen(false)))
            );
            out.textures_delta.clear();
            assert!(w.visible(a));
        }
    }
}
