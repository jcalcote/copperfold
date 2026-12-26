use super::*;
mod arrange;
use arrange::*;
use egui::{Button, Popup, ScrollArea, Ui, vec2};

pub(in crate::desktop::ui) struct Customization {
    owner: egui::ViewportId,
    target: egui::ViewportId,
    tab: Tab,
    editor: Editor,
    browser: Option<Browser>,
    edit: Option<Edit>,
    dialog: Option<Dialog>,
    failure: String,
}
#[derive(Default)]
struct Browser {
    toolbars: bool,
    category: Option<&'static str>,
    query: String,
    selected: Option<Action>,
    selected_bar: Option<usize>,
    default_bar: usize,
    selected_path: Option<Path>,
    drag: Option<Source>,
    open: Option<Path>,
    pending: Option<Dialog>,
    change: Option<Result<Bindings, String>>,
    target: Option<Path>,
    live: bool,
    active_visible: bool,
}
struct Edit {
    action: Action,
    info: CommandInfo,
    slots: Slots,
    recording: Option<usize>,
    invalid: Option<&'static str>,
}
impl Edit {
    fn new(action: Action, t: &Bindings) -> Self {
        Self {
            action,
            info: t.info(action),
            slots: t.slots(action),
            recording: None,
            invalid: None,
        }
    }
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn general_help(&self) -> Vec<(String, String)> {
        self.shortcut_editor()
            .table(&self.preferences)
            .ids(self.shortcut_editor())
            .map(|a| {
                let key = self.command_hint(a);
                (
                    if key.is_empty() { "—".into() } else { key },
                    self.command_info(a).title(),
                )
            })
            .collect()
    }
    pub(super) fn start_customization(&mut self, ui: &Ui, action: Option<Action>) {
        if !self.tab.is_design()
            || self.documents.tabs.is_empty()
            || self.preferences_dialog.draft.is_some()
        {
            return;
        }
        let editor = self.shortcut_editor();
        self.customization = Some(Customization {
            owner: ui.ctx().viewport_id(),
            // The shell can address a document in a separate design window.
            // Inside Session::show the window tree is checked out of the app.
            target: if ui.ctx().viewport_id() == egui::ViewportId::ROOT {
                self.free.windows.destination()
            } else {
                ui.ctx().viewport_id()
            },
            tab: self.tab,
            editor,
            browser: action.is_none().then(Browser::default),
            edit: action.map(|a| Edit::new(a, editor.table(&self.preferences))),
            dialog: None,
            failure: String::new(),
        });
        Popup::close_all(ui.ctx());
        ui.memory_mut(|m| m.stop_text_input());
        ui.ctx().request_repaint();
        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
    }
    pub(in crate::desktop::ui) fn toolbar_options(&mut self, ui: &mut Ui) {
        menus::menu_scroll(ui, 145., |ui| self.bar_toggles(ui));
        ui.separator();
        if ui.button("Customize…").clicked() {
            self.start_customization(ui, None);
            ui.close();
        }
    }
    pub(in crate::desktop::ui) fn bar_space(&mut self, ui: &mut Ui) {
        if !self.tab.is_design() || self.documents.tabs.is_empty() || ui.available_width() < 5. {
            return;
        }
        self.unused_bar_space(ui, ui.available_width());
    }
    pub(in crate::desktop::ui) fn unused_bar_space(&mut self, ui: &mut Ui, width: f32) {
        let (_, r) =
            ui.allocate_exact_size(vec2(width, ui.spacing().interact_size.y), Sense::click());
        if r.double_clicked() {
            self.start_customization(ui, None);
        }
        r.context_menu(|ui| self.toolbar_options(ui));
    }
    pub(super) fn edit_dropdown(&mut self, ui: &Ui, path: Path) {
        let e = self.shortcut_editor();
        let bars = e.table(&self.preferences).bars(e);
        if let Some(Item {
            target: Target::Menu(m),
            ..
        }) = path.item(&bars)
        {
            self.start_customization(ui, None);
            if let Some(state) = &mut self.customization {
                state.browser = None;
                state.dialog = Some(Dialog::dropdown(path, m.clone(), false));
            }
        }
    }
    pub(in crate::desktop::ui) fn customization_window(&mut self, ui: &mut Ui) -> bool {
        let Some(mut state) = self.customization.take() else {
            return false;
        };
        let ctx = ui.ctx();
        let current = ctx.viewport_id();
        let owner = state.owner == current;
        let close = ui.input(|i| i.viewport().close_requested())
            || free::exact_key(ui, Key::F4, |m| m.alt && !m.ctrl && !m.shift);
        let escape = ui.input(|i| i.focused)
            && !Popup::is_any_open(ctx)
            && press(ui, |k, _| k == Key::Escape);
        let e = state.editor;
        let t = e.table(&self.preferences);
        let mut cancel = escape || close;
        let mut apply = None;
        let mut selected = None;
        let mut reset_active = false;
        let child = state.edit.is_some() || state.dialog.is_some();
        let stale = self.tab != state.tab
            || e != self.shortcut_editor()
            || !self.tab.is_design()
            || self.documents.tabs.is_empty()
            || current == egui::ViewportId::ROOT && state.target != self.free.windows.destination();
        if stale {
            cancel = true;
            state.browser = None;
        } else if !owner {
            if cancel && !child {
                state.browser = None
            }
        } else if let Some(edit) = &mut state.edit {
            surface::dialog(ctx, "shortcut-command").show(ctx, |ui| {
                cancel |= title(ui, "Edit Command", 445.);
                if edit.show(ui, e, t, &state.failure, &mut cancel) {
                    let mut next = t.clone();
                    next.set_info(edit.info.clone());
                    next.assign(e, edit.action, edit.slots.clone());
                    selected = Some(edit.action);
                    apply = Some(Ok(next));
                }
            });
        } else if let Some(dialog) = &mut state.dialog {
            surface::dialog(ctx, "bar-dialog").show(ctx, |ui| {
                let mut next = t.clone();
                if next.resources.bars.is_empty() {
                    next.resources.bars = e.factory();
                    next.resources.bars[ACTIVE].visible = self.active_visible();
                }
                reset_active = matches!(dialog, Dialog::Restore(Some(ACTIVE)));
                if dialog.show(ui, e, &mut next, &state.failure, &mut cancel) {
                    apply = Some(Ok(next))
                }
            });
        } else if let Some(b) = &mut state.browser {
            if cancel && (b.drag.take().is_some() || b.open.take().is_some()) {
                cancel = false
            }
            b.active_visible = self.active_visible();
            b.live = true;
            let area = egui::Area::new(egui::Id::unique("shortcut-browser"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0., 54.))
                .sense(Sense::hover());
            surface::dialog(ctx, "shortcut-browser")
                .area(area)
                .backdrop_color(Color32::from_black_alpha(45))
                .show(ctx, |ui| {
                    cancel |= title(
                        ui,
                        match e {
                            Editor::Sch => "Customizing Sch Editor",
                            Editor::Pcb => "Customizing PCB Editor",
                        },
                        576.,
                    );
                    let (edit, restore) = b.show(ui, e, t, &mut cancel);
                    if !state.failure.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &state.failure);
                    }
                    if let Some(a) = edit {
                        state.edit = Some(Edit::new(a, t));
                    }
                    if restore {
                        b.pending = Some(Dialog::Restore(b.selected_bar));
                    }
                    if let Some(Dialog::Command(d)) =
                        b.pending.take_if(|d| matches!(d, Dialog::Command(_)))
                    {
                        state.edit = Some(d)
                    }
                    state.dialog = b.pending.take();
                    if state.edit.is_some() || state.dialog.is_some() {
                        Popup::close_all(ctx);
                        ui.memory_mut(|m| m.stop_text_input());
                        state.failure.clear();
                        ctx.request_repaint();
                    }
                    apply = b.change.take();
                });
            if cancel {
                state.browser = None;
            }
        }
        if !cancel && let Some(result) = apply {
            match result.and_then(|t| self.save_table(e, t)) {
                Ok(()) => {
                    if reset_active {
                        self.bar_choice[usize::from(e == Editor::Pcb)] = 0
                    }
                    if let Some(b) = &mut state.browser {
                        b.selected_path = None;
                        b.open = None;
                        b.drag = None;
                        b.selected = selected
                            .or(b.selected)
                            .filter(|a| e.table(&self.preferences).ids(e).any(|id| id == *a));
                        if selected.is_some_and(|a| matches!(a, Custom(_))) {
                            b.category = Some("Custom");
                            b.query.clear();
                        }
                    }
                    cancel = true;
                }
                Err(msg) => state.failure = msg,
            }
        }
        if cancel {
            Popup::close_all(ctx);
            ui.memory_mut(|m| m.stop_text_input());
            state.edit = None;
            state.dialog = None;
            state.failure.clear();
            ctx.request_repaint_of(state.owner);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        if state.browser.is_some() || state.edit.is_some() || state.dialog.is_some() {
            self.customization = Some(state)
        }
        ui.disable();
        ui.input_mut(|i| i.events.clear());
        true
    }
}
fn title(ui: &mut Ui, name: &str, width: f32) -> bool {
    ui.set_width(width.min((ui.ctx().content_rect().width() - 44.).max(220.)));
    let mut close = false;
    ui.horizontal(|ui| {
        let rect = ui.available_rect_before_wrap();
        ui.painter().text(
            egui::pos2(rect.center().x, rect.top() + 10.),
            egui::Align2::CENTER_CENTER,
            name,
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui
                .add_sized([29., 21.], Button::new("×"))
                .on_hover_text("Close (Esc)")
                .clicked();
        });
    });
    ui.separator();
    close
}
fn footer(ui: &mut Ui, cancel: &mut bool, enabled: bool) -> bool {
    ui.separator();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        *cancel |= ui.add_sized([76., 25.], Button::new("Cancel")).clicked();
        ui.add_enabled(
            enabled,
            Button::new("OK")
                .min_size(vec2(76., 25.))
                .stroke(Stroke::new(1., ui.visuals().selection.stroke.color)),
        )
        .clicked()
    })
    .inner
}
fn arrow(ui: &Ui, r: &egui::Response) {
    let c = r.rect.right_center() - vec2(10., 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![c + vec2(-4., -2.), c + vec2(4., -2.), c + vec2(0., 2.)],
        ui.visuals().text_color(),
        Stroke::NONE,
    ));
}
fn band(ui: &mut Ui, text: &str) {
    ui.add_space(6.);
    egui::Frame::new()
        .inner_margin(4)
        .fill(ui.visuals().widgets.inactive.weak_bg_fill)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(text);
        });
    ui.add_space(4.);
}
fn field(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_space(6.);
        ui.add_sized([82., 22.], egui::Label::new(name));
        egui::Frame::new()
            .inner_margin(3)
            .corner_radius(2)
            .fill(ui.visuals().extreme_bg_color)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(value);
            });
    });
    ui.add_space(4.);
}
impl Edit {
    fn show(
        &mut self,
        ui: &mut Ui,
        editor: Editor,
        table: &Bindings,
        failure: &str,
        cancel: &mut bool,
    ) -> bool {
        if !ui.input(|i| i.focused) || ui.ctx().text_edit_focused() {
            self.recording = None;
        }
        if let Some(slot) = self.recording
            && !Popup::is_any_open(ui.ctx())
        {
            // The window backend may translate these into clipboard events
            // without emitting a corresponding key press.
            if ui.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Cut
                            | egui::Event::Copy
                            | egui::Event::Paste(_)
                            | egui::Event::PasteImage(_)
                    )
                })
            }) {
                self.invalid = Some("Reserved for the clipboard.");
            }
            press(ui, |k, m| {
                // Wayland can deliver a modifier press and the chord's key in one frame.
                // Only the key that completes the chord should change the field.
                if matches!(
                    k,
                    Key::ControlLeft
                        | Key::ControlRight
                        | Key::ShiftLeft
                        | Key::ShiftRight
                        | Key::AltLeft
                        | Key::AltRight
                        | Key::SuperLeft
                        | Key::SuperRight
                ) {
                    return false;
                }
                match editor.chord(k, m) {
                    Ok(ch) => {
                        self.slots[slot] = Some(ch);
                        self.invalid = None;
                    }
                    Err(msg) => self.invalid = Some(msg),
                }
                true
            });
        }
        let mut valid = true;
        let feedback = if failure.is_empty() { 0. } else { 62. };
        let h = (ui.ctx().content_rect().height() - 118. - feedback).max(90.);
        ScrollArea::vertical().max_height(h).show(ui, |ui| {
            band(ui, "Action");
            if matches!(self.action, Custom(_)) {
                let mut a = self.info.process;
                choose_action(ui, editor, "Process", &mut a);
                if self.info.process != a {
                    self.info = CommandInfo::factory(a);
                    self.info.id = self.action;
                    self.info.caption = self.info.title().replace('&', "&&");
                }
                field(ui, "Parameters", self.info.process.definition().description);
            } else {
                field(ui, "Process", &format!("{editor:?}:{:?}", self.action));
                field(ui, "Parameters", "Built-in command");
            }
            band(ui, "Caption");
            text_field(ui, "Caption", &mut self.info.caption);
            text_field(ui, "Description", &mut self.info.description);
            band(ui, "Image");
            choose_action(ui, editor, "Icon", &mut self.info.image);
            ui.horizontal(|ui| {
                ui.add_space(6.);
                ui.add_sized([82., 24.], egui::Label::new("Preview"));
                self.info.image.preview(ui);
                ui.weak(self.info.title());
            });
            band(ui, "Shortcuts");
            let mut conflict = false;
            if ui.available_width() >= 390. {
                ui.columns(2, |cols| {
                    for (i, col) in cols.iter_mut().enumerate() {
                        conflict |= self.slot(col, editor, table, i);
                    }
                });
            } else {
                for i in 0..2 {
                    conflict |= self.slot(ui, editor, table, i);
                }
            }
            ui.add_space(5.);
            if !matches!(self.action, Custom(_))
                && ui
                    .button("Restore command")
                    .on_hover_text(
                        "Preview the factory assignments. OK reclaims any occupied keys.",
                    )
                    .clicked()
            {
                self.info = CommandInfo::factory(self.action);
                self.slots = self.action.defaults();
                self.invalid = None;
                self.recording = None;
            }
            let duplicate = self.slots[0].is_some() && self.slots[0] == self.slots[1];
            let popup = self
                .slots
                .iter()
                .flatten()
                .find_map(|s| table.popup_owner(s));
            valid = self.invalid.is_none() && !duplicate && popup.is_none();
            if let Some(msg) = self
                .invalid
                .or(duplicate.then_some("Choose two different shortcuts."))
            {
                ui.colored_label(Color32::LIGHT_RED, msg);
            } else if let Some(name) = popup {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    format!("Popup key in use by {name}. Change the menu first."),
                );
            } else if conflict {
                ui.colored_label(
                    Color32::LIGHT_YELLOW,
                    "OK takes the occupied shortcut from its current owner.",
                );
            } else {
                ui.weak("Click a field and press a combination, or use the list.");
            }
        });
        if !failure.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, failure);
        }
        footer(ui, cancel, valid)
    }
    fn slot(&mut self, ui: &mut Ui, editor: Editor, table: &Bindings, i: usize) -> bool {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            ui.label(["Primary", "Alternative"][i]);
            let mut field = Button::new(self.slots[i].as_deref().unwrap_or(""))
                .fill(ui.visuals().extreme_bg_color);
            if self.recording == Some(i) {
                field = field.stroke(Stroke::new(1., ui.visuals().selection.stroke.color));
            }
            if ui
                .add_sized([(ui.available_width() - 46.).max(76.), 23.], field)
                .on_hover_text("Press a key combination")
                .clicked()
            {
                self.recording = Some(i);
                self.invalid = None;
            }
            let list = ui.add_sized([21., 23.], Button::new(""));
            arrow(ui, &list);
            if list.clicked() {
                self.recording = None;
            }
            Popup::menu(&list).width(145.).show(|ui| {
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    for ch in editor.choices() {
                        if ui
                            .selectable_label(self.slots[i].as_ref() == Some(&ch), &ch)
                            .clicked()
                        {
                            self.slots[i] = Some(ch);
                            self.invalid = None;
                            ui.close();
                        }
                    }
                });
            });
            if ui
                .add_sized([21., 23.], Button::new("×"))
                .on_hover_text("Clear shortcut")
                .clicked()
            {
                self.slots[i] = None;
                self.invalid = None;
                self.recording = None;
            }
        });
        ui.add_space(5.);
        ui.label("Currently in use by");
        let owner = self.slots[i].as_ref().and_then(|s| editor.owner(table, s));
        let popup = self.slots[i].as_ref().and_then(|s| table.popup_owner(s));
        let conflict = owner.is_some_and(|a| a != self.action);
        egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .inner_margin(4)
            .corner_radius(2)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let name = owner.map_or_else(
                    || popup.unwrap_or_else(|| "—".to_owned()),
                    |a| table.info(a).title(),
                );
                if conflict {
                    ui.colored_label(Color32::LIGHT_YELLOW, name);
                } else {
                    ui.label(name);
                }
            });
        conflict
    }
}

impl Editor {
    fn name(self) -> &'static str {
        match self {
            Self::Sch => "Schematic Shortcuts",
            Self::Pcb => "PCB Shortcuts",
        }
    }
    fn stages(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Sch => &[
                ("Wire · Change mode", "Shift+Space"),
                ("Wire · Reverse bend", "Space"),
                ("Wire · Electrical snap", "Shift+E"),
                ("Wire · Remove point", "Backspace"),
                ("Part · Rotate", "Space"),
                ("Part · Flip", "X / Y"),
                ("Placement properties", "Tab"),
                ("Finish or leave", "Esc"),
            ],
            Self::Pcb => &[
                ("Route · Clearance boundaries", "Ctrl+W"),
                ("Route · Follow contour", "Shift+F"),
                ("Route · Conflict mode", "Shift+R"),
                ("Route · Choose width", "Shift+W"),
                ("Route · Choose via", "Shift+V"),
                ("Route · Remove point", "Backspace"),
                ("Routing properties", "Tab"),
                ("Finish or leave", "Esc"),
            ],
        }
    }
}

fn row(ui: &mut Ui, a: Action, t: &Bindings, selected: bool) -> egui::Response {
    let hint = t.label(a);
    let width = ui.available_width();
    ui.add(
        Button::new((t.info(a).image.glyph(), t.info(a).title()))
            .sense(Sense::click_and_drag())
            .shortcut_text(if hint.is_empty() {
                "—".to_owned()
            } else {
                hint
            })
            .min_size(vec2(width, 24.))
            .frame(false)
            .selected(selected),
    )
    .on_hover_text(t.info(a).description)
}

impl Browser {
    fn listings(&mut self, ui: &mut Ui, e: Editor, t: &Bindings) -> Option<Action> {
        // Belongs to the modal layer, anchored below the application's menu bar.
        let screen = ui.ctx().content_rect();
        let rect = Rect::from_min_size(
            screen.min + vec2(5., if self.live { 3. } else { 50. }),
            vec2(screen.width() - 10., 24.),
        );
        let mut top = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        top.set_clip_rect(screen);
        let mut edit = None;
        let r = top.button(format!("{}     ", e.name()));
        arrow(&top, &r);
        Popup::menu(&r)
            .width(390f32.min(screen.width() - 36.))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ScrollArea::vertical()
                    .max_height((screen.height() - 104.).max(80.))
                    .show(ui, |ui| {
                        for a in t.ids(e) {
                            let r = row(ui, a, t, self.selected == Some(a));
                            if r.clicked() {
                                self.selected = Some(a);
                            }
                            if r.double_clicked() {
                                edit = Some(a);
                            }
                        }
                        ui.separator();
                        ui.weak("General shortcuts · double-click to edit");
                        ui.weak("Fixed commands");
                        for (label, key) in [
                            ("Customize menu", "B"),
                            ("Interactive Shortcuts", "Shift+F1"),
                            ("Save", "Ctrl+S"),
                            ("Undo / Redo", "Ctrl+Z / Ctrl+Y"),
                            ("Properties", "F11"),
                        ] {
                            ui.add_enabled(false, Button::new(label).shortcut_text(key));
                        }
                    });
            });
        let stage = top.menu_button(
            if e == Editor::Sch {
                "SCH Interactive Shortcuts     "
            } else {
                "PCB Interactive Shortcuts     "
            },
            |ui| {
                ui.set_min_width(295.);
                ui.weak("Fixed · Shift+F1 during an operation");
                for &(name, key) in e.stages() {
                    ui.add_enabled(false, Button::new(name).shortcut_text(key));
                }
            },
        );
        arrow(&top, &stage.response);
        edit
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        e: Editor,
        t: &Bindings,
        cancel: &mut bool,
    ) -> (Option<Action>, bool) {
        let mut edit = self.listings(ui, e, t);
        let mut restore = false;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.toolbars, false, "Commands");
            ui.selectable_value(&mut self.toolbars, true, "Toolbars");
        });
        ui.add_space(5.);
        let h = (ui.ctx().content_rect().height() - if self.live { 265. } else { 150. })
            .clamp(85., 283.);
        ScrollArea::vertical()
            .max_height(h)
            .min_scrolled_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.toolbars {
                    restore = self.toolbars(ui, e, t, h);
                } else {
                    let mut selected_visible = false;
                    let list_h = (h - 90.).max(108.);
                    ui.horizontal_top(|ui| {
                        let cat_width = (ui.available_width() * 0.29).clamp(85., 155.);
                        ui.allocate_ui_with_layout(
                            vec2(cat_width, list_h),
                            egui::Layout::top_down_justified(egui::Align::Min),
                            |ui| {
                                ui.strong("Categories");
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.category,
                                        Some("Default Bars"),
                                        "Default Bars",
                                    );
                                    if self.category == Some("Default Bars") {
                                        for (i, b) in e.factory().iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.default_bar,
                                                i,
                                                format!("  {}", b.name),
                                            );
                                        }
                                    }
                                    ui.selectable_value(&mut self.category, None, "[All]");
                                    ui.selectable_value(
                                        &mut self.category,
                                        Some("Custom"),
                                        "Custom",
                                    );
                                    for cat in ["Edit", "Place", "Route", "Tools"] {
                                        if e.actions()
                                            .iter()
                                            .any(|a| a.definition().category == cat)
                                        {
                                            ui.selectable_value(&mut self.category, Some(cat), cat);
                                        }
                                    }
                                });
                            },
                        );
                        ui.vertical(|ui| {
                            ui.strong("Commands");
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ScrollArea::vertical()
                                    .id_salt("commands")
                                    .max_height(list_h - 17.)
                                    .min_scrolled_height(list_h - 17.)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let mut any = false;
                                        for a in t.ids(e) {
                                            let d = t.info(a);
                                            if !self.in_category(e, a)
                                                || !format!(
                                                    "{} {} {}",
                                                    d.title(),
                                                    d.description,
                                                    t.label(a)
                                                )
                                                .to_lowercase()
                                                .contains(&self.query.trim().to_lowercase())
                                            {
                                                continue;
                                            }
                                            any = true;
                                            let r = row(ui, a, t, self.selected == Some(a));
                                            if r.drag_started() {
                                                self.drag = Some(Source::Command(a));
                                            }
                                            if r.clicked() {
                                                self.selected_path = None;
                                                self.selected = Some(a);
                                            }
                                            if r.double_clicked() {
                                                edit = Some(a);
                                            }
                                            selected_visible |= self.selected == Some(a);
                                        }
                                        if !any {
                                            ui.weak("No matching commands");
                                        }
                                    });
                            });
                            ui.add(
                                egui::TextEdit::singleline(&mut self.query)
                                    .hint_text("Filter commands")
                                    .desired_width(ui.available_width()),
                            );
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("New…").clicked() {
                            self.new_command(t, self.selected.unwrap_or(e.actions()[0]), false);
                        }
                        if ui
                            .add_enabled(selected_visible, Button::new("Edit…"))
                            .clicked()
                        {
                            edit = self.selected;
                        }
                        if ui
                            .add_enabled(selected_visible, Button::new("Duplicate"))
                            .clicked()
                            && let Some(a) = self.selected
                        {
                            self.new_command(t, a, true)
                        }
                        if ui
                            .add_enabled(
                                selected_visible && matches!(self.selected, Some(Custom(_))),
                                Button::new("Delete"),
                            )
                            .clicked()
                            && let Some(a) = self.selected
                        {
                            self.pending = Some(Dialog::Delete(a))
                        }
                    });
                }
                ui.weak(
                    "Right-click + to append. File, clipboard and interactive keys stay fixed.",
                );
            });
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            *cancel |= ui.add_sized([76., 25.], Button::new("Close")).clicked();
        });
        if self.live {
            self.arrange(ui, e, t);
        }
        (edit, restore)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_handles_modifier_keys_in_the_same_frame() {
        use super::super::tests::key;
        for (modifier, m, expected) in [
            (Key::ControlLeft, Modifiers::CTRL, "Ctrl+K"),
            (Key::ControlRight, Modifiers::CTRL, "Ctrl+K"),
            (Key::ShiftLeft, Modifiers::SHIFT, "Shift+K"),
            (Key::ShiftRight, Modifiers::SHIFT, "Shift+K"),
        ] {
            let mut edit = Edit::new(Route, &Bindings::default());
            edit.recording = Some(0);
            let ctx = egui::Context::default();
            ctx.run_ui(
                egui::RawInput {
                    events: vec![key(modifier, m, false), key(Key::K, m, false)],
                    ..Default::default()
                },
                |ui| {
                    edit.show(ui, Editor::Pcb, &Bindings::default(), "", &mut false);
                },
            )
            .textures_delta
            .clear();
            assert_eq!(edit.slots[0].as_deref(), Some(expected));
            assert_eq!(edit.invalid, None);
        }
    }
    #[test]
    fn recording_rejects_clipboard_and_repeated_slots() {
        let mut edit = Edit::new(Wire, &Bindings::default());
        edit.recording = Some(1);
        for (event, valid) in [
            (egui::Event::Copy, false),
            (
                super::super::tests::key(Key::W, Modifiers::CTRL, false),
                false,
            ),
            (
                super::super::tests::key(Key::K, Modifiers::CTRL, false),
                true,
            ),
        ] {
            let ctx = egui::Context::default();
            ctx.run_ui(
                egui::RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| {
                    edit.show(ui, Editor::Sch, &Bindings::default(), "", &mut false);
                },
            )
            .textures_delta
            .clear();
            assert_eq!(
                edit.invalid.is_none() && edit.slots[0] != edit.slots[1],
                valid
            );
        }
        assert_eq!(edit.slots, [Some("Ctrl+W".into()), Some("Ctrl+K".into())]);
    }
    #[test]
    fn owner_feedback_and_footer_fit_normal_and_small_work_areas() {
        for (width, height) in [(1280., 800.), (620., 470.), (430., 440.)] {
            for (parent, toolbars) in [(true, false), (true, true), (false, false)] {
                let ctx = egui::Context::default();
                surface::install(&ctx);
                let table = Bindings::default();
                let mut edit = Edit::new(Wire, &table);
                edit.slots = [Some("Shift+F".into()), Some("Shift+C".into())];
                let mut browser = Browser {
                    toolbars,
                    ..Default::default()
                };
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
                let mut out = egui::FullOutput::default();
                for _ in 0..4 {
                    out.textures_delta.clear();
                    out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ui| {
                            surface::dialog(ui.ctx(), "shortcut-test").show(ui.ctx(), |ui| {
                                let mut cancel = false;
                                if parent {
                                    title(ui, "Customizing Sch Editor", 576.);
                                    browser.show(ui, Editor::Sch, &table, &mut cancel);
                                } else {
                                    title(ui, "Edit Command", 445.);
                                    edit.show(ui, Editor::Sch, &table, "", &mut cancel);
                                }
                            });
                        },
                    );
                }
                out.textures_delta.clear();
                let labels = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some((t.galley.text(), t.pos, t.galley.size())),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let visible = |text: &str| {
                    labels.iter().any(|(s, p, size)| {
                        s.trim() == text && screen.contains_rect(Rect::from_min_size(*p, *size))
                    })
                };
                for name in if parent {
                    &["Close", "Commands", "Schematic Shortcuts"][..]
                } else {
                    &["OK", "Cancel", "Edit Command"][..]
                } {
                    assert!(visible(name), "missing {name} at {width}, {labels:?}");
                }
                if toolbars && width >= 1000. {
                    assert_eq!(labels.iter().filter(|(s, _, _)| *s == "Yes").count(), 2);
                }
                if !parent && width >= 1000. {
                    assert!(
                        visible("Find Similar Objects") && visible("Clear Filter"),
                        "{labels:?}"
                    );
                }
            }
        }
    }
}
