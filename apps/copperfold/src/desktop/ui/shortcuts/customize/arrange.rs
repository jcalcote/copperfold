//! All manipulation is staged in a private clone of the editor table.
//! A path is valid for one applied revision only. Never store it on disk.
use super::super::menus::marked;
use super::*;
use egui::{ComboBox, Response, TextEdit};

#[derive(Clone)]
pub(super) enum Source {
    Command(Action),
    Occurrence(Path),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Move,
    Link,
    Duplicate,
}

pub(super) enum Dialog {
    Command(Edit),
    Drop {
        at: Path,
        menu: DropDown,
        insert: bool,
    },
    Name {
        index: Option<usize>,
        name: String,
        main: bool,
    },
    Delete(Action),
    DeleteBar(usize),
    Restore(Option<usize>),
}
pub(super) fn text_field(ui: &mut Ui, title: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.add_space(6.);
        ui.add_sized([82., 22.], egui::Label::new(title));
        ui.add(TextEdit::singleline(value).desired_width(ui.available_width()));
    });
}
pub(super) fn choose_action(ui: &mut Ui, e: Editor, label: &str, action: &mut Action) {
    ui.horizontal(|ui| {
        ui.add_space(6.);
        ui.add_sized([82., 22.], egui::Label::new(label));
        ComboBox::from_id_salt(label)
            .width(ui.available_width())
            .selected_text(action.definition().title)
            .show_ui(ui, |ui| {
                for &a in e.actions() {
                    ui.selectable_value(action, a, a.definition().title)
                        .on_hover_text(a.definition().description);
                }
            });
    });
}
impl Dialog {
    pub(super) fn dropdown(at: Path, menu: DropDown, insert: bool) -> Self {
        Self::Drop { at, menu, insert }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        e: Editor,
        next: &mut Bindings,
        failure: &str,
        cancel: &mut bool,
    ) -> bool {
        let bars = &mut next.resources.bars;
        match self {
            Self::Command(_) => unreachable!(),
            Self::Drop { at, menu, insert } => {
                *cancel |= title(ui, "Edit Drop Down Menu", 368.);
                text_field(ui, "Caption", &mut menu.caption);
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    ui.add_sized([82., 22.], egui::Label::new("Popup Key"));
                    let mut text = menu.key.clone().unwrap_or_default();
                    if ui
                        .add(
                            TextEdit::singleline(&mut text)
                                .hint_text("None")
                                .desired_width(ui.available_width() - 45.),
                        )
                        .changed()
                    {
                        menu.key = (!text.is_empty()).then_some(text);
                    }
                    ComboBox::from_id_salt("popup")
                        .width(32.)
                        .selected_text("")
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut menu.key, None, "None");
                            for key in e.choices() {
                                ui.selectable_value(&mut menu.key, Some(key.clone()), key);
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    ui.add_sized([82., 22.], egui::Label::new("Icon"));
                    ComboBox::from_id_salt("icon")
                        .width(ui.available_width() - 30.)
                        .selected_text(menu.icon.map_or("None", |a| a.definition().title))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut menu.icon, None, "None");
                            for &a in e.actions() {
                                ui.selectable_value(&mut menu.icon, Some(a), a.definition().title);
                            }
                        });
                    if let Some(a) = menu.icon {
                        a.preview(ui)
                    }
                });
                ui.weak("Use & before one access letter or && for a literal &.");
                let item = Target::Menu(menu.clone());
                if *insert {
                    let (p, i) = at.parent();
                    p.list_mut(bars).unwrap().insert(i, Item::new(item));
                } else {
                    at.item_mut(bars).unwrap().target = item;
                }
            }
            Self::Name { index, name, main } => {
                *cancel |= title(
                    ui,
                    if index.is_some() {
                        "Rename Bar"
                    } else {
                        "New Toolbar"
                    },
                    330.,
                );
                text_field(ui, "Name", name);
                if let Some(i) = index {
                    bars[*i].name = name.trim().to_owned()
                } else {
                    ui.checkbox(main, "Main menu");
                    bars.push(Bar {
                        name: name.trim().to_owned(),
                        kind: if *main { Kind::Main } else { Kind::Toolbar },
                        visible: !*main,
                        items: vec![],
                    });
                }
            }
            Self::Delete(a) => {
                *cancel |= title(ui, "Delete Command", 360.);
                ui.label(format!(
                    "Remove {} from every menu and toolbar in this editor?",
                    next.info(*a).title()
                ));
                next.delete_definition(*a);
            }
            Self::DeleteBar(i) => {
                *cancel |= title(ui, "Delete Bar", 360.);
                ui.label(format!("Delete {} and its layout?", bars[*i].name));
                let gone = bars.remove(*i);
                if gone.kind == Kind::Main && gone.visible {
                    bars[MAIN].visible = true
                }
            }
            Self::Restore(Some(i)) => {
                *cancel |= title(ui, "Restore Bar", 360.);
                ui.label(format!(
                    "Restore {} and its visibility? Shared commands and shortcuts will be kept.",
                    bars[*i].name
                ));
                bars[*i] = e.factory().remove(*i);
                if *i == MAIN {
                    select_main(bars, MAIN)
                }
            }
            Self::Restore(None) => {
                *cancel |= title(ui, "Restore Shortcuts", 410.);
                ui.label(format!("Restore {} to factory defaults? All custom assignments in this table will be removed.",e.name()));
                next.rows.clear();
            }
        }
        if !failure.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, failure);
        }
        footer(ui, cancel, true)
    }
}
fn select_main(bars: &mut [Bar], idx: usize) {
    for (i, b) in bars.iter_mut().enumerate() {
        if b.kind == Kind::Main {
            b.visible = i == idx
        }
    }
}
fn copy_name(base: &str, escape: bool, taken: impl Fn(&str) -> bool) -> String {
    for n in 1.. {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let mut remaining = 60 - suffix.len();
        let mut text = String::new();
        for ch in base.chars() {
            let doubled = escape && ch == '&';
            let width = 1 + usize::from(doubled);
            if width > remaining {
                break;
            }
            text.push(ch);
            if doubled {
                text.push(ch)
            }
            remaining -= width;
        }
        let name = format!("{}{suffix}", text.trim_end());
        if !taken(&name) {
            return name;
        }
    }
    unreachable!()
}
fn unique(bars: &[Bar], base: &str) -> String {
    copy_name(base, false, |name| {
        bars.iter()
            .any(|b| b.name.trim().to_lowercase() == name.to_lowercase())
    })
}
fn duplicate(t: &Bindings, a: Action) -> CommandInfo {
    let mut info = t.info(a);
    info.id = t.next_id();
    info.caption = copy_name(&format!("Copy of {}", info.title()), true, |caption| {
        t.resources.commands.iter().any(|i| i.caption == caption)
    });
    info
}
fn clear_keys(items: &mut [Item]) {
    for item in items {
        if let Target::Menu(m) = &mut item.target {
            m.key = None;
            clear_keys(&mut m.items);
        }
    }
}
fn insert(t: &mut Bindings, source: Source, mut dest: Path, mode: Mode) -> Result<(), String> {
    let bars = &mut t.resources.bars;
    let mut item = match source {
        Source::Command(a) => Item::new(Target::Command(a)),
        Source::Occurrence(path) => {
            if path.bar == dest.bar && dest.indices.starts_with(&path.indices) {
                return Err("Cannot insert an item into itself or its descendants.".into());
            }
            let mut item = path.item(bars).ok_or("Source has changed.")?.clone();
            if mode == Mode::Move {
                let (p, index) = path.parent();
                let list = p.list_mut(bars).ok_or("Missing source bar.")?;
                list.remove(index);
                tidy(list);
                if dest.bar == p.bar
                    && dest.indices.starts_with(&p.indices)
                    && let Some(at) = dest.indices.get_mut(p.indices.len())
                    && *at > index
                {
                    *at -= 1;
                }
            } else if !matches!(item.target, Target::Command(_)) {
                if mode == Mode::Link {
                    return Err("Only commands can be linked.".into());
                }
                clear_keys(std::slice::from_mut(&mut item));
            }
            item
        }
    };
    if mode == Mode::Duplicate
        && let Target::Command(a) = item.target
    {
        let copy = duplicate(t, a);
        item.target = Target::Command(copy.id);
        t.set_info(copy);
    }
    let (p, i) = dest.parent();
    let list = p
        .list_mut(&mut t.resources.bars)
        .ok_or("Missing destination.")?;
    if i > list.len() {
        return Err("Destination has changed.".into());
    }
    list.insert(i, item);
    tidy(list);
    Ok(())
}
fn remove(t: &mut Bindings, path: &Path) {
    let (p, i) = path.parent();
    if let Some(list) = p.list_mut(&mut t.resources.bars)
        && i < list.len()
    {
        list.remove(i);
        tidy(list)
    }
}
impl Browser {
    pub(super) fn in_category(&self, e: Editor, a: Action) -> bool {
        match self.category {
            None => true,
            Some("Default Bars") => match self.default_bar {
                MAIN => e.actions().contains(&a),
                ACTIVE => matches!(
                    a,
                    Part | Wire | Junction | NetLabel | Route | Unroute | CrossProbe
                ),
                _ => matches!(a, Wire | Junction | NetLabel | Route | Unroute),
            },
            Some(cat) => cat == a.definition().category,
        }
    }
    pub(super) fn new_command(&mut self, t: &Bindings, a: Action, copy: bool) {
        let mut edit = Edit::new(a, t);
        edit.info = duplicate(t, a);
        if !copy {
            edit.info.caption = t.info(a).title().replace('&', "&&");
        }
        edit.action = edit.info.id;
        edit.slots = [None, None];
        self.pending = Some(Dialog::Command(edit));
    }
    fn working(&self, t: &Bindings, e: Editor) -> Bindings {
        let mut next = t.clone();
        next.resources.bars = t.bars(e);
        if t.resources.bars.is_empty() {
            next.resources.bars[ACTIVE].visible = self.active_visible;
        }
        next
    }
    pub(super) fn toolbars(&mut self, ui: &mut Ui, e: Editor, t: &Bindings, h: f32) -> bool {
        let mut next = self.working(t, e);
        let bars = &mut next.resources.bars;
        let mut main = bars
            .iter()
            .position(|b| b.kind == Kind::Main && b.visible)
            .unwrap_or(MAIN);
        let prior = main;
        ui.label("Bar to use as Main Menu");
        ComboBox::from_id_salt("main menu")
            .width(ui.available_width())
            .selected_text(&bars[main].name)
            .show_ui(ui, |ui| {
                for (i, b) in bars
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.kind == Kind::Main)
                {
                    ui.selectable_value(&mut main, i, &b.name);
                }
            });
        if self.selected_bar.is_some_and(|i| i >= bars.len()) {
            self.selected_bar = None
        }
        let mut changed = false;
        ScrollArea::vertical()
            .id_salt("bar table")
            .max_height((h - 105.).max(102.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("bar table grid")
                    .striped(true)
                    .spacing([12., 4.])
                    .show(ui, |ui| {
                        ui.strong("Name");
                        ui.strong("Bar Type");
                        ui.strong("Is Active");
                        ui.end_row();
                        ui.selectable_value(&mut self.selected_bar, None, e.name());
                        ui.label("Shortcut Table");
                        ui.label("Yes");
                        ui.end_row();
                        ui.label("Interactive Shortcuts");
                        ui.label("Fixed");
                        ui.label("Yes");
                        ui.end_row();
                        for (i, b) in bars.iter_mut().enumerate() {
                            ui.selectable_value(&mut self.selected_bar, Some(i), &b.name);
                            ui.label(match b.kind {
                                Kind::Main => "Menu",
                                Kind::Active => "Active Bar",
                                Kind::Toolbar => "Toolbar",
                            });
                            if b.kind == Kind::Main {
                                ui.radio_value(&mut main, i, "");
                            } else if ui.checkbox(&mut b.visible, "").changed() {
                                changed = true;
                                self.selected_bar = Some(i);
                            }
                            ui.end_row();
                        }
                    });
            });
        if main != prior {
            select_main(bars, main);
            changed = true;
            self.selected_bar = Some(main)
        }
        let mut restore = false;
        ui.horizontal_wrapped(|ui| {
            let idx = self.selected_bar;
            let custom = idx.is_some_and(|i| i >= FACTORY);
            if ui.button("New…").clicked() {
                self.pending = Some(Dialog::Name {
                    index: None,
                    name: unique(bars, "New Toolbar"),
                    main: false,
                });
            }
            if ui
                .add_enabled(idx.is_some(), Button::new("Duplicate"))
                .clicked()
                && let Some(i) = idx
            {
                let mut b = bars[i].clone();
                b.name = unique(bars, &format!("Copy of {}", b.name));
                if b.kind == Kind::Active {
                    b.kind = Kind::Toolbar
                }
                b.visible = false;
                clear_keys(&mut b.items);
                self.selected_bar = Some(bars.len());
                bars.push(b);
                changed = true;
            }
            if ui.add_enabled(custom, Button::new("Rename…")).clicked()
                && let Some(i) = idx
            {
                self.pending = Some(Dialog::Name {
                    index: idx,
                    name: bars[i].name.clone(),
                    main: false,
                });
            }
            if ui.add_enabled(custom, Button::new("Delete")).clicked()
                && let Some(i) = idx
            {
                self.pending = Some(Dialog::DeleteBar(i));
            }
            let enabled = idx.is_none_or(|i| i < FACTORY && bars[i] != e.factory()[i]);
            restore = ui.add_enabled(enabled, Button::new("Restore")).clicked();
        });
        if changed {
            self.change = Some(Ok(next))
        }
        restore
    }
    fn drop_at(&mut self, mut next: Bindings, source: Source, path: Path, mode: Mode) {
        self.change = Some(insert(&mut next, source, path, mode).map(|()| next));
    }
    fn context(&mut self, ui: &mut Ui, next: &Bindings, path: &Path) {
        let item = path.item(&next.resources.bars);
        let source = self
            .selected_path
            .clone()
            .map(Source::Occurrence)
            .or(self.selected.map(Source::Command));
        if ui.button("Insert Drop Down…").clicked() {
            self.pending = Some(Dialog::dropdown(
                path.clone(),
                DropDown {
                    caption: "New Drop Down".into(),
                    key: None,
                    icon: None,
                    fixed: None,
                    items: vec![],
                },
                true,
            ));
            ui.close();
        }
        for (name, mode) in [
            ("Insert Link", Mode::Link),
            ("Insert Duplicate", Mode::Duplicate),
        ] {
            if ui
                .add_enabled(source.is_some(), Button::new(name))
                .clicked()
                && let Some(s) = source.clone()
            {
                self.drop_at(next.clone(), s, path.clone(), mode);
                ui.close();
            }
        }
        ui.separator();
        if ui
            .add_enabled(
                item.is_some_and(|i| i.target != Target::Group),
                Button::new("Edit…"),
            )
            .clicked()
            && let Some(item) = item
        {
            self.edit_item(next, path, item);
            ui.close();
        }
        if ui
            .add_enabled(
                item.is_some() && path.parent().1 > 0,
                Button::new("Begin Group").selected(item.is_some_and(|i| i.group)),
            )
            .clicked()
        {
            let mut next = next.clone();
            path.item_mut(&mut next.resources.bars).unwrap().group ^= true;
            self.change = Some(Ok(next));
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(item.is_some(), Button::new("Delete"))
            .clicked()
        {
            let mut next = next.clone();
            remove(&mut next, path);
            self.change = Some(Ok(next));
            ui.close();
        }
    }
    fn edit_item(&mut self, t: &Bindings, path: &Path, item: &Item) {
        self.pending = match &item.target {
            Target::Command(a) => Some(Dialog::Command(Edit::new(*a, t))),
            Target::Menu(m) => Some(Dialog::dropdown(path.clone(), m.clone(), false)),
            Target::Group => None,
        }
    }
    fn item(&mut self, ui: &mut Ui, t: &Bindings, path: &Path, vertical: bool) -> Response {
        let bars = &t.resources.bars;
        let item = path.item(bars);
        let caption = item.map_or_else(|| "+".into(), |i| i.caption(t));
        let selected = self.selected_path.as_ref() == Some(path);
        let folder = item.is_some_and(|i| i.children().is_some());
        let mut b = match item.map(|i| &i.target) {
            Some(Target::Command(a)) if vertical => {
                Button::new((t.info(*a).image.glyph(), marked(ui, &caption)))
                    .shortcut_text(t.label(*a))
            }
            Some(Target::Command(a)) if bars[path.bar].kind != Kind::Main => {
                Button::new(t.info(*a).image.glyph())
            }
            Some(Target::Group) => {
                Button::new(("Placement", egui::menu::SubMenuButton::arrow_atom(None)))
            }
            _ => Button::new(marked(ui, &caption)),
        };
        if item.is_none() {
            b = b.min_size(vec2(27., 21.));
        }
        if folder && vertical {
            b = b.right_text(egui::menu::SubMenuButton::arrow_atom(None))
        }
        let open = self
            .open
            .as_ref()
            .is_some_and(|p| p.bar == path.bar && p.indices.starts_with(&path.indices));
        let r = ui
            .add(
                b.sense(Sense::click_and_drag())
                    .selected(open)
                    .frame(item.is_none()),
            )
            .on_hover_text(if item.is_none() {
                "Right-click to append a command or drop down".into()
            } else {
                parse(&caption).unwrap().0
            });
        if selected {
            ui.painter().rect_stroke(
                r.rect,
                1.,
                Stroke::new(1., Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        }
        if item.is_some() && r.drag_started() {
            self.drag = Some(Source::Occurrence(path.clone()));
            self.selected_path = Some(path.clone());
        }
        if r.clicked()
            && let Some(item) = item
        {
            if !folder || self.selected.is_none() {
                self.selected_path = Some(path.clone());
                if let Target::Command(a) = item.target {
                    self.selected = Some(a);
                }
            }
            if r.double_clicked() {
                self.edit_item(t, path, item)
            }
            if folder {
                self.open = if open {
                    if vertical {
                        Some(path.parent().0)
                    } else {
                        None
                    }
                } else {
                    Some(path.clone())
                }
            }
        }
        if self.drag.is_some() && r.contains_pointer() {
            self.target = Some(path.clone());
            let rect = r.rect;
            ui.painter().line_segment(
                [
                    rect.left_top(),
                    if vertical {
                        rect.right_top()
                    } else {
                        rect.left_bottom()
                    },
                ],
                Stroke::new(3., Color32::LIGHT_BLUE),
            );
            if folder && !open && ui.input(|i| i.pointer.delta() == Vec2::ZERO) {
                self.open = Some(path.clone());
            }
        }
        r.context_menu(|ui| self.context(ui, t, path));
        r
    }
    fn strip(&mut self, ui: &mut Ui, t: &Bindings, parent: Path, vertical: bool) {
        let Some(items) = parent.list(&t.resources.bars) else {
            return;
        };
        for i in 0..=items.len() {
            if items.get(i).is_some_and(|item| item.group) {
                ui.separator();
            }
            let p = parent.at(i);
            let r = self.item(ui, t, &p, vertical);
            if self
                .open
                .as_ref()
                .is_some_and(|o| o.bar == p.bar && o.indices.starts_with(&p.indices))
                && p.list(&t.resources.bars).is_some()
            {
                let pos = if vertical {
                    r.rect.right_top()
                } else {
                    r.rect.left_bottom()
                };
                egui::Area::new(egui::Id::unique(("arrange menu", &p)))
                    .fixed_pos(pos)
                    .movable(false)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_width(205.);
                            ui.vertical_centered_justified(|ui| {
                                ScrollArea::vertical()
                                    .max_height((ui.ctx().content_rect().height() - 130.).max(100.))
                                    .show(ui, |ui| {
                                        self.strip(ui, t, p, true);
                                    });
                            });
                        });
                    });
            }
        }
    }
    pub(super) fn arrange(&mut self, ui: &mut Ui, e: Editor, t: &Bindings) {
        let mut next = self.working(t, e);
        let screen = ui.ctx().content_rect();
        let rect = Rect::from_min_size(screen.min + vec2(3., 29.), vec2(screen.width() - 6., 97.));
        let mut top = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("live bars")
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        top.set_clip_rect(screen);
        self.target = None;
        let bars = &next.resources.bars;
        egui::Frame::new()
            .inner_margin(2)
            .fill(Color32::from_gray(58))
            .show(&mut top, |ui| {
                ui.spacing_mut().item_spacing = vec2(3., 2.);
                ScrollArea::both()
                    .max_height(86.)
                    .max_width(rect.width() - 6.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for kind in [Kind::Main, Kind::Toolbar, Kind::Active] {
                            for (i, b) in bars
                                .iter()
                                .enumerate()
                                .filter(|(_, b)| b.kind == kind && b.visible)
                            {
                                ui.horizontal(|ui| {
                                    if kind != Kind::Main {
                                        ui.weak(&b.name);
                                        ui.separator();
                                    }
                                    self.strip(ui, &next, Path::root(i), false);
                                });
                            }
                        }
                    });
            });
        if let Some(source) = self.drag.clone() {
            let m = ui.input(|i| {
                i.events
                    .iter()
                    .rev()
                    .find_map(|e| {
                        if let egui::Event::PointerButton {
                            pressed: false,
                            modifiers,
                            ..
                        } = e
                        {
                            Some(*modifiers)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(i.modifiers)
            });
            let mode = if m.ctrl && m.shift {
                Mode::Link
            } else if m.ctrl {
                Mode::Duplicate
            } else if matches!(source, Source::Command(_)) {
                Mode::Link
            } else {
                Mode::Move
            };
            let over = self.target.is_some();
            let delete = !over
                && mode == Mode::Move
                && ui.input(|i| {
                    i.pointer.interact_pos().is_some_and(|p| {
                        screen.contains(p) && !ui.min_rect().contains(p) && !rect.contains(p)
                    })
                });
            ui.ctx().set_cursor_icon(if over {
                match mode {
                    Mode::Move => egui::CursorIcon::Move,
                    Mode::Duplicate => egui::CursorIcon::Copy,
                    Mode::Link => egui::CursorIcon::Alias,
                }
            } else {
                egui::CursorIcon::NotAllowed
            });
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                egui::Id::unique("arrange drag"),
                egui::PopupAnchor::Pointer,
            )
            .width(180.)
            .show(|ui| {
                let message = if delete {
                    "Delete occurrence".into()
                } else if over {
                    format!("{mode:?} before target")
                } else {
                    "Cancel".into()
                };
                ui.add(egui::Label::new(message).extend());
            });
            if ui.input(|i| !i.focused || i.pointer.secondary_pressed()) {
                self.drag = None
            } else if ui.input(|i| i.pointer.primary_released()) {
                self.drag = None;
                if let Some(path) = self.target.take() {
                    self.drop_at(next, source, path, mode)
                } else if delete && let Source::Occurrence(p) = source {
                    remove(&mut next, &p);
                    self.change = Some(Ok(next));
                }
            }
        } else if !Popup::is_any_open(ui.ctx())
            && !ui.ctx().text_edit_focused()
            && let Some(p) = self.selected_path.as_ref()
            && press(ui, |k, m| k == Key::Delete && m.is_none())
        {
            remove(&mut next, p);
            self.change = Some(Ok(next));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use Editor::*;
    fn setup(e: Editor) -> Bindings {
        let mut t = Bindings::default();
        t.resources.bars = e.factory();
        e.validate(t).unwrap()
    }
    #[test]
    fn long_copies_keep_unicode_and_escaped_ampersands() {
        let mut t = setup(Sch);
        let mut info = t.info(Wire);
        info.caption = format!("{}&&{}", "é".repeat(51), "λ".repeat(7));
        t.set_info(info);
        let first = duplicate(&t, Wire);
        assert_eq!(first.title(), format!("Copy of {}", "é".repeat(51)));
        t.set_info(first);
        let second = duplicate(&t, Wire);
        assert!(second.caption.ends_with(" 2"));
        t.set_info(second);
        let mut bars = Sch.factory();
        for _ in 0..12 {
            let mut bar = bars[2].clone();
            bar.name = unique(&bars, &format!("Copy of {}", "λ".repeat(60)));
            bars.push(bar);
        }
        assert!(bars.last().unwrap().name.ends_with(" 12"));
        t.resources.bars = bars;
        assert!(Sch.validate(t).is_ok());
    }
    #[test]
    fn shared_links_independent_commands_and_restart() {
        let mut t = setup(Sch);
        let target = Path::root(ACTIVE).at(0);
        insert(&mut t, Source::Command(Wire), target.clone(), Mode::Link).unwrap();
        insert(
            &mut t,
            Source::Occurrence(target.clone()),
            Path::root(2).at(1),
            Mode::Duplicate,
        )
        .unwrap();
        let Target::Command(copy) = t.resources.bars[2].items[1].target else {
            panic!()
        };
        assert!(matches!(copy, Custom(_)));
        assert_eq!(t.slots(copy), [None, None]);
        let mut info = t.info(Wire);
        info.caption = "&Wire && Connect".into();
        info.image = Part;
        t.set_info(info);
        t.assign(Sch, copy, [Some("Ctrl+W".into()), Some("F7".into())]);
        let prefs = Preferences {
            schematic_shortcuts: Sch.validate(t).unwrap(),
            ..Default::default()
        };
        let mut p: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let t = &mut p.schematic_shortcuts;
        assert_eq!(t, &prefs.schematic_shortcuts);
        assert_eq!(Sch.owner(t, "Ctrl+W"), Some(copy));
        assert_eq!(t.info(Wire).title(), "Wire & Connect");
        assert_eq!(t.info(copy).image, Wire);
        assert_eq!(
            t.resources.bars[ACTIVE].items[0].caption(t),
            "&Wire && Connect"
        );
        remove(t, &target);
        assert_eq!(t.resources.bars[2].items[0].caption(t), "&Wire && Connect");
        t.delete_definition(copy);
        assert_eq!(Sch.owner(t, "F7"), None);
        assert_eq!(t.resources.bars[2].items.len(), 3);
        assert!(Sch.validate(t.clone()).is_ok());
    }
    #[test]
    fn validate_inactive_bars_popup_chords_and_invalid_resources() {
        let mut t = setup(Pcb);
        let mut duplicate = t.resources.bars[MAIN].clone();
        duplicate.visible = false;
        duplicate.name = "Copy".into();
        t.resources.bars.push(duplicate);
        let route = Path::root(3).at(7);
        let at = route.at(1);
        for key in [
            "S",
            "U",
            "B",
            "Ctrl+W",
            "Ctrl+Shift+X",
            "Ctrl+S",
            "F1",
            "F7",
        ] {
            let Target::Menu(menu) = &mut at.item_mut(&mut t.resources.bars).unwrap().target else {
                panic!()
            };
            menu.key = Some(key.into());
            assert_eq!(Pcb.validate(t.clone()).is_ok(), key == "F7");
        }
        let mut other = t.clone();
        other.assign(Pcb, Route, [None, Some("F7".into())]);
        assert!(Pcb.validate(other).is_err());
        for path in [route.clone(), at.clone(), at.at(0)] {
            assert!(insert(&mut t, Source::Occurrence(route.clone()), path, Mode::Move).is_err());
        }
        for bad in ["", "&", "&1", "&A&B", "X\nY", "&Unroute"] {
            let mut t = t.clone();
            let mut info = t.info(Route);
            info.caption = bad.into();
            t.set_info(info);
            assert!(Pcb.validate(t).is_err(), "{bad}");
        }
        for id in [Custom(99), Wire] {
            let mut t = t.clone();
            t.resources.bars[ACTIVE]
                .items
                .push(Item::new(Target::Command(id)));
            assert!(Pcb.validate(t).is_err());
        }
        assert!(Sch.validate(t).is_err());
    }
    #[test]
    fn moving_before_nested_targets_rebases_paths() {
        let mut t = setup(Sch);
        let main = Path::root(MAIN);
        insert(
            &mut t,
            Source::Occurrence(main.at(0)),
            main.at(1).at(0),
            Mode::Move,
        )
        .unwrap();
        assert!(matches!(
            main.at(0).at(0).item(&t.resources.bars).unwrap().target,
            Target::Menu(DropDown {
                fixed: Some(Fixed::File),
                ..
            })
        ));
        t.resources.bars[2].items[1].group = true;
        remove(&mut t, &Path::root(2).at(0));
        assert!(!t.resources.bars[2].items[0].group);
    }
}
