use super::*;
use egui::{
    Button, Id, Popup, Ui,
    menu::{MenuState, SubMenu, SubMenuButton},
};

// The menu being navigated is scoped to a document *and* viewport. Use egui's
// ordinary menu layers for pointer, hover, focus traversal and click-away.
fn nav(ui: &Ui) -> Id {
    Id::unique(("editor menus", ui.ctx().viewport_id()))
}
fn popup(ui: &Ui, p: &Path) -> Id {
    nav(ui).with(p)
}
fn deepest(ctx: &egui::Context, mut id: Id) -> (Option<Id>, Id) {
    let mut parent = None;
    while let Some(next) = MenuState::from_id(ctx, id, |s| s.open_item) {
        parent = Some(id);
        id = next;
    }
    (parent, id)
}
pub(super) fn marked(ui: &Ui, caption: &str) -> egui::text::LayoutJob {
    let (s, at) = parse(caption).unwrap_or_default();
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat {
        font_id: egui::TextStyle::Button.resolve(ui.style()),
        color: ui.visuals().text_color(),
        ..Default::default()
    };
    if let Some(i) = at {
        job.append(&s[..i], 0., format.clone());
        let mut u = format.clone();
        u.underline = Stroke::new(1., format.color);
        job.append(&s[i..=i], 0., u);
        job.append(&s[i + 1..], 0., format);
    } else {
        job.append(&s, 0., format)
    }
    job
}
fn hit(ui: &Ui, caption: &str) -> bool {
    if !ui.is_enabled() {
        return false;
    }
    let id = ui.layer_id().id.with("access");
    if let Some(ch) = mnemonic(caption)
        && ui.data(|d| d.get_temp::<char>(id)) == Some(ch)
    {
        ui.data_mut(|d| d.remove::<char>(id));
        return true;
    }
    false
}
pub(in crate::desktop::ui) fn access(ui: &mut Ui, caption: &str, hint: &str) -> bool {
    let b = Button::new((surface::gutter(""), marked(ui, caption))).shortcut_text(hint);
    ui.add(b).clicked() || hit(ui, caption)
}
pub(in crate::desktop::ui) fn submenu(
    ui: &mut Ui,
    caption: &str,
    icon: Option<Action>,
    content: impl FnOnce(&mut Ui),
) -> egui::Response {
    let label = marked(ui, caption);
    let id = SubMenu::id_from_widget_id(ui.next_auto_id());
    let open = MenuState::from_ui(ui, |s, _| s.open_item == Some(id));
    let b = Button::new((
        icon.map_or_else(|| surface::gutter(""), Action::glyph),
        label,
    ))
    .selected(open)
    .right_text(SubMenuButton::arrow_atom(None));
    let mut r = ui.add(b);
    if hit(ui, caption) {
        r.request_focus();
        r.scroll_to_me(None);
        r.flags.insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
    }
    SubMenu::new().show(ui, &r, |ui| menu_scroll(ui, 85., content));
    r
}
// Reserve space for the menu frame and, on bar lists, the Customize
// command. Keep keyboard focus visible even for fixed command sections.
pub(super) fn menu_scroll(ui: &mut Ui, reserve: f32, contents: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical()
        .id_salt("bounded menu")
        .max_height((ui.ctx().content_rect().height() - reserve).max(54.))
        .min_scrolled_height(0.)
        .animated(false)
        .show(ui, |ui| {
            contents(ui);
            // Menu arrows can transfer focus at the end of an egui pass,
            // after the selected widget was drawn.
            let focus = ui.memory(|m| m.focused());
            let last = ui.scope_id().with("last menu focus");
            let changed = ui.data_mut(|d| {
                let previous = d.get_temp::<Id>(last);
                if let Some(id) = focus {
                    d.insert_temp(last, id);
                } else {
                    d.remove::<Id>(last);
                }
                previous != focus
            });
            if changed
                && let Some(id) = focus
                && let Some(r) = ui.ctx().read_response(id)
                && r.layer_id == ui.layer_id()
                && ui.min_rect().contains(r.rect.center())
            {
                r.scroll_to_me(None);
            }
        });
}
fn bare(ch: char) -> bool {
    "FEVCPDTURWH".contains(ch)
}
fn find_popup(items: &[Item], parent: &Path, key: &str) -> Option<Path> {
    for (i, item) in items.iter().enumerate() {
        if let Target::Menu(m) = &item.target {
            let path = parent.at(i);
            if m.key.as_deref() == Some(key) {
                return Some(path);
            }
            if let Some(p) = find_popup(&m.items, &path, key) {
                return Some(p);
            }
        }
    }
    None
}
impl DesktopApp {
    fn menu_table(&self) -> &Bindings {
        self.shortcut_editor().table(&self.preferences)
    }
    pub(super) fn menu_sequence(&self, goal: impl Fn(&Item) -> bool) -> Option<String> {
        fn visit(
            items: &[Item],
            t: &Bindings,
            goal: &impl Fn(&Item) -> bool,
            root: bool,
        ) -> Option<String> {
            items.iter().find_map(|item| {
                let ch = mnemonic(&item.caption(t))?;
                let key = if root && !bare(ch) {
                    format!("Alt+{ch}")
                } else {
                    ch.to_string()
                };
                if goal(item) {
                    return Some(key);
                }
                let rest = visit(item.children()?, t, goal, false)?;
                Some(format!("{key}, {rest}"))
            })
        }
        let t = self.menu_table();
        let bars = t.bars(self.shortcut_editor());
        visit(
            &bars
                .iter()
                .find(|b| b.kind == Kind::Main && b.visible)?
                .items,
            t,
            &goal,
            true,
        )
    }
    pub(in crate::desktop::ui) fn fixed_hint(&self, section: Fixed, key: char) -> String {
        if !self.tab.is_design() {
            return if section == Fixed::Project {
                "C, V".into()
            } else {
                String::new()
            };
        }
        self.menu_sequence(
            |item| matches!(&item.target,Target::Menu(menu) if menu.fixed==Some(section)),
        )
        .map_or_else(String::new, |path| format!("{path}, {key}"))
    }
    // Place has its own documented T accelerator for the same routing action.
    // The shared caption may omit T, so retain an explicit sequence in that case.
    pub(in crate::desktop::ui) fn place_route(&mut self, ui: &mut Ui) {
        let info = self.command_info(Route);
        let mut caption = info.title().replace('&', "&&");
        let mut hint = self.command_hint(Route);
        let label = if let Some(i) = caption.to_ascii_lowercase().rfind('t')
            && caption.chars().count() < 60
        {
            caption.insert(i, '&');
            marked(ui, &caption)
        } else {
            let sequence = self.fixed_hint(Fixed::Place, 'T');
            if !hint.is_empty() && !sequence.is_empty() {
                hint.push_str(" · ")
            }
            hint.push_str(&sequence);
            marked(ui, &caption)
        };
        let b = Button::new((info.image.glyph(), label)).shortcut_text(hint);
        if ui.add(b).on_hover_text(info.description).clicked() || hit(ui, "&T") {
            self.command_click(ui, Route);
            ui.close();
        }
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn editor_frame_with_menus(&mut self, ui: &mut Ui) {
        if !self.menu_keys(ui) {
            self.variant_keys(ui);
            self.editor_keys(ui)
        }
        self.design_bars(ui);
    }
    pub(in crate::desktop::ui) fn menu_keys(&mut self, ui: &Ui) -> bool {
        if !ui.is_enabled()
            || !self.tab.is_design()
            || self.documents.tabs.is_empty()
            || self.free.active.is_some()
            || self.flow.active.is_some()
            || self.customization.is_some()
            || self.simulation.data.active
            || self.closing()
            || self.component_editor.is_some()
            || !ui.input(|i| i.focused)
            || ui.memory(|m| m.top_modal_layer().is_some())
        {
            return false;
        }
        let ctx = ui.ctx();
        let state = nav(ui);
        let current = ctx
            .data(|d| d.get_temp::<(Tab, Path)>(state))
            .filter(|(_, p)| Popup::is_id_open(ctx, popup(ui, p)));
        if current.as_ref().is_some_and(|(t, _)| *t != self.tab) {
            Popup::close_all(ctx);
            return true;
        }
        if ui.ctx().text_edit_focused() {
            return false;
        }
        if current.is_none() {
            if self.free.docks.has_keyboard_focus()
                || ctx.egui_wants_keyboard_input()
                || Popup::is_any_open(ctx)
            {
                return false;
            }
            if !self.command_help && free::exact_key(ui, Key::F1, |m| m.is_none()) {
                self.command_help = true;
                return true;
            }
            if !self.shortcut_idle()
                || self.room_pick.is_some()
                || self.preparing.is_some()
                || self.board_failed && self.tab == Tab::Pcb
                || self.drc_dialog
                || self.unroute_pending.is_some()
                || self.measurement.result.is_some()
                || self.manual_swap.is_some()
                || self.label_drag.is_some()
                || self.net_name_query.is_some()
                || self.links.is_some()
                || self.eco.is_some()
            {
                return false;
            }
        }
        let e = self.shortcut_editor();
        let bars = self.menu_table().bars(e);
        let main = bars
            .iter()
            .position(|b| b.kind == Kind::Main && b.visible)
            .unwrap_or(MAIN);
        let roots = &bars[main].items;
        let mut open = None;
        let mut key = None;
        let mut action = None;
        let mut consume = |k: Key, m: Modifiers| {
            let letter = match k.name().as_bytes() {
                [ch @ b'A'..=b'Z'] => Some(*ch as char),
                _ => None,
            };
            let root_key = (m.alt && !m.ctrl && !m.shift && !m.command)
                || (m.is_none() && current.is_none() && letter.is_some_and(bare));
            if root_key
                && let Some(ch) = letter
                && let Some(i) = roots
                    .iter()
                    .position(|r| mnemonic(&r.caption(self.menu_table())) == Some(ch))
            {
                match roots[i].target {
                    Target::Menu(_) => open = Some(Path::root(main).at(i)),
                    Target::Command(a) => action = Some(a),
                    Target::Group => {}
                }
                return true;
            }
            if current.is_none() && e == Editor::Pcb && k == Key::I && m.is_none() {
                for (i, root) in roots.iter().enumerate() {
                    if let Some(j)=root.children().and_then(|items|items.iter().position(|item|matches!(&item.target,Target::Menu(m) if m.fixed==Some(Fixed::Placement)))) {
                        open=Some(Path::root(main).at(i).at(j));
                        return true;
                    }
                }
            }
            if let Some((_, p)) = &current {
                let (parent, deep) = deepest(ctx, popup(ui, p));
                match k {
                    Key::Escape if parent.is_some() => {
                        MenuState::from_id(ctx, parent.unwrap(), |s| s.open_item = None);
                        ui.memory_mut(|m| m.stop_text_input());
                        ctx.request_repaint();
                    }
                    Key::Escape => Popup::close_all(ctx),
                    Key::ArrowLeft | Key::ArrowRight
                        if parent.is_none()
                            && p.bar == main
                            && p.indices.len() == 1
                            && (k == Key::ArrowLeft || ui.memory(|m| m.focused().is_none())) =>
                    {
                        let n = roots.len();
                        if n > 0 {
                            let step = if k == Key::ArrowRight { 1 } else { n - 1 };
                            open = (1..=n)
                                .map(|j| (p.indices[0] + j * step) % n)
                                .find(|&i| matches!(roots[i].target, Target::Menu(_)))
                                .map(|i| Path::root(main).at(i));
                            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                        }
                    }
                    _ if letter.is_some() && m.is_none() => key = Some((deep, letter.unwrap())),
                    _ => return false,
                }
                return true;
            }
            if let Ok(ch) = e.chord(k, m) {
                for (i, b) in bars.iter().enumerate() {
                    if b.visible
                        && let Some(p) = find_popup(&b.items, &Path::root(i), &ch)
                    {
                        open = Some(p);
                        return true;
                    }
                }
            }
            false
        };
        // Execute outside the input borrow. Opening, moving or dismissing a
        // menu needs to update the same egui context that owns the events.
        let events = ui.input(|i| i.events.clone());
        for (i, event) in events.into_iter().enumerate() {
            if let egui::Event::Key {
                key: k,
                modifiers: m,
                pressed: true,
                repeat: false,
                ..
            } = event
                && consume(k, m)
            {
                ui.input_mut(|input| {
                    input.events.remove(i);
                });
                break;
            }
        }
        if let Some((id, ch)) = key {
            ctx.data_mut(|d| d.insert_temp(id.with("access"), ch));
        }
        if let Some(p) = open {
            Popup::open_id(ctx, popup(ui, &p));
            ctx.data_mut(|d| d.insert_temp(state, (self.tab, p)));
            ctx.request_repaint();
            return true;
        }
        if let Some(a) = action {
            Popup::close_all(ctx);
            self.invoke(a);
            return true;
        }
        current.is_some()
    }
    pub(in crate::desktop::ui) fn design_bars(&mut self, ui: &mut Ui) {
        let bars = self.menu_table().bars(self.shortcut_editor());
        let main = bars
            .iter()
            .position(|b| b.kind == Kind::Main && b.visible)
            .unwrap_or(MAIN);
        self.bar_row(ui, &bars[main], main);
        if bars.iter().any(|b| b.visible && b.kind == Kind::Toolbar) {
            // A shrink-to-fit top panel starts with zero remaining height.
            // Give the scroll viewport its full budget even then. Auto-shrink
            // releases the unused space when there are only one or two rows.
            let budget = (ui.ctx().content_rect().height() * 0.22).clamp(32., 155.);
            egui::ScrollArea::vertical()
                .id_salt("editor toolbars")
                .max_height(budget)
                .min_scrolled_height(budget)
                .animated(false)
                .show(ui, |ui| {
                    for (i, b) in bars
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.visible && b.kind == Kind::Toolbar)
                    {
                        self.bar_row(ui, b, i);
                    }
                });
        }
        // A nested popup key opens directly, even when its parent isn't open.
        let state = nav(ui);
        if let Some((tab, p)) = ui.data(|d| d.get_temp::<(Tab, Path)>(state))
            && p.indices.len() > 1
            && tab == self.tab
            && Popup::is_id_open(ui.ctx(), popup(ui, &p))
            && let Some(Item {
                target: Target::Menu(m),
                ..
            }) = p.item(&bars)
        {
            let r = ui.allocate_response(Vec2::ZERO, Sense::hover());
            self.menu_popup(ui, &r, m, &p);
        }
    }
    fn bar_row(&mut self, ui: &mut Ui, b: &Bar, i: usize) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            egui::ScrollArea::horizontal()
                .id_salt(("bar", i))
                .min_scrolled_width(0.)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if b.kind == Kind::Toolbar {
                            ui.weak(&b.name);
                        }
                        self.bar_items(ui, b, i);
                        self.bar_space(ui);
                    });
                });
        });
    }
    pub(in crate::desktop::ui) fn active_visible(&self) -> bool {
        self.menu_table()
            .resources
            .bars
            .get(ACTIVE)
            .map_or(self.free.docks.layout.toolbar, |b| b.visible)
    }
    pub(in crate::desktop::ui) fn active_items(&mut self, ui: &mut Ui) {
        let bars = self.menu_table().bars(self.shortcut_editor());
        self.bar_items(ui, &bars[ACTIVE], ACTIVE);
    }
    fn bar_items(&mut self, ui: &mut Ui, b: &Bar, index: usize) {
        let state = nav(ui);
        let top = b.kind == Kind::Main;
        for (i, item) in b.items.iter().enumerate() {
            if item.group {
                ui.separator();
            }
            let path = Path::root(index).at(i);
            match &item.target {
                Target::Group => self.placement_group(ui),
                Target::Command(a) => {
                    let info = self.command_info(*a);
                    let active = matches!(
                        (info.process, self.tool),
                        (Part, Tool::Component)
                            | (Wire, Tool::Wire)
                            | (Junction, Tool::Junction)
                            | (Route, Tool::Route)
                            | (NetLabel, Tool::Label)
                            | (Unroute, Tool::Unroute)
                            | (CrossProbe, Tool::Probe)
                    ) || info.process == CrossSelect && self.preferences.cross_select;
                    let r = if top {
                        ui.button(marked(ui, &info.caption))
                    } else {
                        active_bar::icon(
                            ui,
                            info.image.definition().icon,
                            &self.command_tip(*a),
                            active,
                            false,
                        )
                    };
                    if r.on_hover_text(info.description).clicked() {
                        self.command_click(ui, *a)
                    }
                }
                Target::Menu(m) => {
                    let id = popup(ui, &path);
                    let open = Popup::is_id_open(ui.ctx(), id);
                    let b = if let Some(a) = m.icon {
                        Button::new((a.glyph(), marked(ui, &m.caption)))
                    } else {
                        Button::new(marked(ui, &m.caption))
                    };
                    let r = ui.add(b.selected(open));
                    if open && !r.is_pointer_button_down_on() {
                        r.scroll_to_me(None)
                    }
                    let hover = r.hovered()
                        && ui.input(|i| i.pointer.delta() != Vec2::ZERO)
                        && ui
                            .data(|d| d.get_temp::<(Tab, Path)>(state))
                            .is_some_and(|(_, p)| {
                                p.bar == index && Popup::is_id_open(ui.ctx(), popup(ui, &p))
                            });
                    if r.clicked() && Self::customize_click(ui) {
                        self.edit_dropdown(ui, path);
                        return;
                    }
                    if r.clicked() && open {
                        Popup::close_all(ui.ctx())
                    } else if r.clicked() || hover {
                        Popup::open_id(ui.ctx(), id);
                        ui.data_mut(|d| d.insert_temp(state, (self.tab, path.clone())));
                    }
                    self.menu_popup(ui, &r, m, &path);
                }
            }
        }
    }
    fn menu_popup(&mut self, ui: &Ui, r: &egui::Response, m: &DropDown, p: &Path) {
        let id = popup(ui, p);
        if !Popup::is_id_open(ui.ctx(), id) {
            return;
        }
        let deep = deepest(ui.ctx(), id).1;
        Popup::menu(r)
            .id(id)
            .open_memory(None)
            .width(if m.fixed == Some(Fixed::Route) {
                270.
            } else {
                242.
            })
            .show(|ui| {
                menu_scroll(ui, 85., |ui| self.menu_contents(ui, m, p));
            });
        ui.data_mut(|d| d.remove::<char>(deep.with("access")));
    }
    fn menu_contents(&mut self, ui: &mut Ui, m: &DropDown, path: &Path) {
        ui.set_min_width(if m.fixed == Some(Fixed::Unroute) {
            114.
        } else {
            197.
        });
        ui.spacing_mut().item_spacing.y = 1.;
        if m.fixed == Some(Fixed::Unroute) {
            if access(ui, "&All", "") {
                self.reset_editor_interaction();
                self.request_unroute(None);
                ui.close();
            }
            ui.separator();
        }
        if m.fixed == Some(Fixed::Route)
            && ui
                .add(Button::new((Route.glyph(), "ActiveRoute")).shortcut_text("Shift+A"))
                .clicked()
        {
            ui.close();
            self.open_guided(true);
        }
        let mut route_fixed = m.fixed == Some(Fixed::Route);
        for (i, item) in m.items.iter().enumerate() {
            if route_fixed
                && matches!(
                    item.target,
                    Target::Menu(DropDown {
                        fixed: Some(Fixed::Unroute),
                        ..
                    })
                )
            {
                self.fixed_contents(ui, Fixed::Route);
                route_fixed = false;
                ui.separator();
            } else if item.group {
                ui.separator();
            }
            match &item.target {
                Target::Menu(child) => {
                    let p = path.at(i);
                    let r = submenu(ui, &child.caption, child.icon, |ui| {
                        self.menu_contents(ui, child, &p)
                    });
                    if r.clicked() && Self::customize_click(ui) {
                        self.edit_dropdown(ui, p);
                        ui.close();
                    }
                }
                Target::Command(a) => {
                    let info = self.command_info(*a);
                    let r = ui
                        .add(
                            Button::new((info.image.glyph(), marked(ui, &info.caption)))
                                .selected(
                                    info.process == CrossSelect && self.preferences.cross_select,
                                )
                                .shortcut_text(self.command_hint(*a)),
                        )
                        .on_hover_text(info.description);
                    if r.clicked() || hit(ui, &info.caption) {
                        self.command_click(ui, *a);
                        ui.close();
                    }
                }
                Target::Group => {}
            }
        }
        match m.fixed {
            Some(Fixed::Route) if !route_fixed => {}
            Some(f) => self.fixed_contents(ui, f),
            None if m.items.is_empty() => {
                ui.weak("(Empty)");
            }
            None => {}
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn command_status_visible(&self) -> bool {
        self.tab.is_design()
            && !self.documents.tabs.is_empty()
            && self.menu_table().resources.command_status
    }
    pub(in crate::desktop::ui) fn command_status(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("Command Status");
            ui.separator();
            let text = match self.tool {
                Tool::Select if self.room_pick.is_some() || self.unroute_pending.is_some() => {
                    self.status.clone()
                }
                Tool::Select if self.shortcut_idle() => "Idle".into(),
                Tool::Wire => self.wire_status(),
                Tool::Route => "Interactive Routing · Shift+F1 shortcuts".into(),
                Tool::Select => self.status.clone(),
                Tool::EditOutline => "Edit Board Shape · Esc to finish".into(),
                Tool::Component => "Place Part".into(),
                Tool::Probe => "Cross Probe".into(),
                Tool::Label => "Place Net Label".into(),
                Tool::Junction => "Place Manual Junction".into(),
                _ => self.status.clone(),
            };
            ui.add(egui::Label::new(text).truncate());
        });
    }
    pub(in crate::desktop::ui) fn status_options(&mut self, ui: &mut Ui) {
        let mut t = self.menu_table().clone();
        if ui
            .checkbox(&mut t.resources.command_status, "Command Status")
            .changed()
        {
            self.apply_bars(ui, t)
        }
        self.bar_toggles(ui);
    }
    pub(super) fn bar_toggles(&mut self, ui: &mut Ui) {
        let mut t = self.menu_table().clone();
        t.resources.bars = t.bars(self.shortcut_editor());
        t.resources.bars[ACTIVE].visible = self.active_visible();
        for b in &mut t.resources.bars {
            if b.kind != Kind::Main && ui.checkbox(&mut b.visible, &b.name).changed() {
                self.apply_bars(ui, t);
                break;
            }
        }
    }
    fn apply_bars(&mut self, ui: &mut Ui, t: Bindings) {
        if let Err(e) = self.save_table(self.shortcut_editor(), t) {
            self.open_feedback(e)
        }
        ui.close()
    }
    pub(super) fn save_table(&mut self, e: Editor, t: Bindings) -> Result<(), String> {
        let mut prefs = self.preferences.clone();
        *e.table_mut(&mut prefs) = e.validate(t)?;
        prefs
            .save_checked(&self.preferences)
            .map_err(|err| format!("Not saved · {err}. Retry or cancel and reload preferences."))?;
        self.preferences = prefs;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::key;
    use super::*;
    fn pump(ctx: &egui::Context, app: &mut DesktopApp, k: Option<Key>, alt: bool) -> Vec<String> {
        let modifiers = if alt { Modifiers::ALT } else { Modifiers::NONE };
        let mut events = Vec::new();
        if let Some(k) = k {
            events.push(key(k, modifiers, false));
            let mut release = key(k, modifiers, false);
            if let egui::Event::Key { pressed, .. } = &mut release {
                *pressed = false
            }
            events.push(release);
        }
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 730.))),
                events,
                ..Default::default()
            },
            |ui| app.editor_frame_with_menus(ui),
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }
    fn fixture() -> (tempfile::TempDir, DesktopApp, egui::Context) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.preferences = Default::default();
        app.preparing = None;
        app.tab = Tab::Pcb;
        let ctx = egui::Context::default();
        surface::install(&ctx);
        (dir, app, ctx)
    }
    #[test]
    fn renamed_and_removed_access_keys_cannot_run_hidden_prefixes() {
        let (_dir, mut app, ctx) = fixture();
        app.tab = Tab::Schematic;
        let t = &mut app.preferences.schematic_shortcuts;
        t.resources.bars = Editor::Sch.factory();
        let mut info = t.info(Part);
        info.caption = "&Components".into();
        t.set_info(info);
        assert_eq!(app.command_hint(Part), "P, C");
        let t = &mut app.preferences.schematic_shortcuts;
        for (i, caption) in [(4, "&Layout"), (6, "&Options"), (3, "&Jobs")] {
            let Target::Menu(m) = &mut t.resources.bars[MAIN].items[i].target else {
                panic!()
            };
            m.caption = caption.into();
        }
        t.assign(Editor::Sch, Part, [Some("Ctrl+K".into()), None]);
        assert_eq!(app.command_hint(Part), "Ctrl+K · Alt+L, C");
        for k in [Key::P, Key::W, Key::P, Key::P, Key::T, Key::P] {
            pump(&ctx, &mut app, Some(k), false);
            assert!(
                app.tool == Tool::Select
                    && app.preferences_dialog.draft.is_none()
                    && (k == Key::W || !Popup::is_any_open(&ctx))
            );
            if k == Key::W {
                // W alone opens Window after the now-unbound P.
                assert!(Popup::is_any_open(&ctx));
                pump(&ctx, &mut app, Some(Key::Escape), false);
            }
        }
        pump(&ctx, &mut app, Some(Key::L), true);
        pump(&ctx, &mut app, None, false);
        pump(&ctx, &mut app, Some(Key::W), false);
        assert!(app.tool == Tool::Wire);
        app.reset_editor_interaction();
        app.preferences.schematic_shortcuts.resources.bars[MAIN]
            .items
            .clear();
        assert_eq!(app.command_hint(Part), "Ctrl+K");
        for k in [Key::C, Key::V] {
            pump(&ctx, &mut app, Some(k), false);
        }
        assert!(!app.variants.open);
    }
    #[test]
    fn tool_prompts_expire_without_clearing_newer_errors() {
        let (_dir, mut app, ctx) = fixture();
        app.tab = Tab::Schematic;
        app.invoke(NetLabel);
        assert!(app.status.starts_with("Net Label"));
        pump(&ctx, &mut app, Some(Key::Escape), false);
        assert_eq!(app.status, "Ready");
        pump(&ctx, &mut app, Some(Key::P), false);
        pump(&ctx, &mut app, None, false);
        pump(&ctx, &mut app, Some(Key::W), false);
        assert!(app.tool == Tool::Wire);
        assert_eq!(app.status, app.wire_status());
        app.status = "Edit rejected".into();
        pump(&ctx, &mut app, Some(Key::Escape), false);
        assert_eq!(app.status, "Edit rejected");
    }
    #[test]
    fn top_panel_exposes_single_and_first_to_last_crowded_toolbar_rows() {
        let (_dir, mut app, ctx) = fixture();
        app.tab = Tab::Schematic;
        let mut bars = Editor::Sch.factory();
        bars[2].visible = true;
        bars[2].name = "Logic".into();
        bars[2].items = vec![Item::new(Target::Command(Wire))];
        app.preferences.schematic_shortcuts.resources.bars = bars.clone();
        let mut shell = eframe::Frame::_new_kittest();
        let mut render = |app: &mut DesktopApp, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut shell),
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|s| {
                    let egui::Shape::Text(t) = s.shape else {
                        return None;
                    };
                    let rect = Rect::from_min_size(t.pos, t.galley.size());
                    (s.clip_rect.contains_rect(rect) && ctx.content_rect().contains_rect(rect))
                        .then(|| (t.galley.text().to_string(), rect))
                })
                .collect::<Vec<_>>()
        };
        for _ in 0..3 {
            render(&mut app, vec![]);
        }
        let single = render(&mut app, vec![]);
        assert!(
            single
                .iter()
                .any(|(name, r)| name == "Logic" && r.height() > 9.),
            "{single:?}"
        );
        for i in 0..55 {
            bars.push(Bar {
                name: format!("Other{i}"),
                ..bars[2].clone()
            });
        }
        app.preferences.schematic_shortcuts.resources.bars = bars;
        for _ in 0..3 {
            render(&mut app, vec![]);
        }
        let first = render(&mut app, vec![]);
        let pos = first
            .iter()
            .find(|(s, _)| s == "Logic")
            .unwrap_or_else(|| panic!("{first:?}"))
            .1
            .center();
        assert!(first.iter().any(|(s, _)| s == "Other1"));
        render(&mut app, vec![egui::Event::PointerMoved(pos)]);
        for _ in 0..12 {
            render(
                &mut app,
                vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: Vec2::new(0., -12.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        let last = render(&mut app, vec![]);
        assert!(last.iter().any(|(s, _)| s == "Other54"), "{last:?}");
    }
    #[test]
    fn crowded_bars_and_nested_menus_leave_room_for_recovery() {
        let (_dir, mut app, ctx) = fixture();
        app.tab = Tab::Schematic;
        let t = &mut app.preferences.schematic_shortcuts;
        let mut wire = t.info(Wire);
        wire.caption = "Wire".into();
        t.set_info(wire);
        let mut items = vec![Item::new(Target::Command(Wire)); 59];
        items.push(Item::new(Target::Command(Part)));
        let nest = Item::new(Target::Menu(DropDown {
            caption: "&Nest".into(),
            items,
            key: Some("F7".into()),
            fixed: None,
            icon: None,
        }));
        let root = Item::new(Target::Menu(DropDown {
            caption: "&Long".into(),
            items: vec![nest],
            key: Some("F8".into()),
            fixed: None,
            icon: None,
        }));
        let mut bars = Editor::Sch.factory();
        bars[MAIN].items.insert(0, root);
        for i in 0..55 {
            bars.push(Bar {
                name: format!("Bar {i}"),
                visible: true,
                ..bars[2].clone()
            });
        }
        t.resources.bars = bars;
        assert!(Editor::Sch.validate(t.clone()).is_ok());
        for _ in 0..3 {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720., 470.))),
                    ..Default::default()
                },
                |ui| {
                    app.design_bars(ui);
                    assert!(ui.available_height() > 240.);
                },
            )
            .textures_delta
            .clear();
        }
        let frame = |app: &mut DesktopApp, k: Key| {
            pump(&ctx, app, Some(k), false);
            pump(&ctx, app, None, false);
            pump(&ctx, app, None, false)
        };
        let labels = frame(&mut app, Key::B);
        assert!(labels.iter().any(|s| s == "Customize…"), "{labels:?}");
        frame(&mut app, Key::Escape);
        frame(&mut app, Key::F8);
        frame(&mut app, Key::N);
        frame(&mut app, Key::ArrowUp);
        // Arrow navigation requests focus on the next frame. The scroll
        // target takes effect on the layout pass following that transfer.
        pump(&ctx, &mut app, None, false);
        let id = ctx.memory(|m| m.focused()).expect("keyboard selection");
        let r = ctx.read_response(id).unwrap();
        assert!(
            r.interact_rect.is_positive() && ctx.content_rect().contains_rect(r.rect),
            "{r:?}"
        );
    }
    #[test]
    fn menu_sequences_use_visible_editor_callbacks() {
        let (_dir, mut app, ctx) = fixture();
        let frame = |app: &mut DesktopApp, k: Key, alt| {
            pump(&ctx, app, Some(k), alt);
            pump(&ctx, app, None, false);
            pump(&ctx, app, None, false)
        };
        pump(&ctx, &mut app, None, false);
        for alt in [false, true] {
            let labels = frame(&mut app, Key::U, alt);
            assert!(labels.iter().any(|s| s == "Un-Route"), "{labels:?}");
            let labels = frame(&mut app, Key::U, false);
            for name in ["All", "Net", "Connection", "Component", "Room"] {
                assert!(
                    labels.iter().any(|s| s == name),
                    "missing {name} in {labels:?}"
                );
            }
            let labels = frame(&mut app, Key::Escape, false);
            assert!(
                !labels.iter().any(|s| s == "Room") && labels.iter().any(|s| s == "Un-Route"),
                "{labels:?}"
            );
            frame(&mut app, Key::U, false);
            frame(&mut app, Key::C, false);
            assert!(app.tool == Tool::UnrouteConnection);
            assert!(!Popup::is_any_open(&ctx));
            app.reset_editor_interaction();
        }
        let before = app.revision;
        frame(&mut app, Key::U, false);
        frame(&mut app, Key::U, false);
        frame(&mut app, Key::A, false);
        assert!(app.unroute_pending.is_some() && app.revision == before);
        app.reset_editor_interaction();
        frame(&mut app, Key::P, false);
        frame(&mut app, Key::T, false);
        assert!(app.tool == Tool::Route);
        app.reset_editor_interaction();
        app.tab = Tab::Schematic;
        frame(&mut app, Key::V, false);
        frame(&mut app, Key::F, false);
        assert!(matches!(app.fit_view, Some(FitTarget::Objects)));
        let labels = frame(&mut app, Key::P, false);
        assert!(labels.iter().any(|s| s == "Wire"), "{labels:?}");
        frame(&mut app, Key::W, false);
        assert!(app.tool == Tool::Wire);
        frame(&mut app, Key::U, true);
        assert!(!Popup::is_any_open(&ctx));
        app.reset_editor_interaction();
        let e = Editor::Sch;
        let mut t = Bindings::default();
        t.resources.bars = e.factory();
        let mut info = t.info(Wire);
        info.caption = "P&ath".into();
        info.id = Custom(12);
        t.set_info(info);
        let sub = Item::new(Target::Menu(DropDown {
            caption: "&Inspect".into(),
            icon: Some(Wire),
            key: Some("F7".into()),
            fixed: None,
            items: vec![Item::new(Target::Command(Custom(12)))],
        }));
        let Target::Menu(menu) = &mut t.resources.bars[MAIN].items[0].target else {
            panic!()
        };
        menu.items.push(sub);
        app.preferences.schematic_shortcuts = e.validate(t).unwrap();
        let labels = frame(&mut app, Key::F7, false);
        assert!(labels.iter().any(|s| s == "Path"), "{labels:?}");
        frame(&mut app, Key::A, false);
        assert!(app.tool == Tool::Wire);
        app.reset_editor_interaction();
        frame(&mut app, Key::F7, false);
        frame(&mut app, Key::ArrowDown, false);
        frame(&mut app, Key::Enter, false);
        assert!(app.tool == Tool::Wire);
        app.reset_editor_interaction();
        let t = &mut app.preferences.schematic_shortcuts;
        let Target::Menu(menu) = &mut Path::root(MAIN)
            .at(0)
            .at(0)
            .item_mut(&mut t.resources.bars)
            .unwrap()
            .target
        else {
            panic!()
        };
        menu.key = Some("F8".into());
        app.preferences =
            serde_json::from_slice(&serde_json::to_vec(&app.preferences).unwrap()).unwrap();
        frame(&mut app, Key::F7, false);
        assert!(!Popup::is_any_open(&ctx));
        let labels = frame(&mut app, Key::F8, false);
        assert!(labels.iter().any(|s| s == "Path"), "{labels:?}");
    }
}
