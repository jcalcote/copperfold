use super::*;
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Cut,
    Copy,
    Paste,
    Duplicate,
    Move,
    Delete,
}
use Action::*;
pub(super) fn anchor(items: &[Item]) -> Point {
    items
        .iter()
        .map(Item::anchor)
        .reduce(|a, b| Point::new(a.x.min(b.x), a.y.min(b.y)))
        .unwrap_or_default()
}
impl DesktopApp {
    pub(in super::super) fn drawing_edit_menu(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.check_drawing() || self.drawing.busy() {
            return self.drawing.busy();
        }
        if !self.drawing.selected() {
            return false;
        }
        if let ([Key::Figure(i)], Some(Item::Figure(g))) =
            (self.drawing.selected.as_slice(), &self.drawing.draft)
        {
            let i = *i;
            if let Some(j) = self.drawing.panel.context
                && ui
                    .button(format!("Edit {} Vertex {}", kind_name(g.kind), j + 1))
                    .clicked()
            {
                self.drawing.panel.search.clear();
                self.drawing.panel.focus = Some(j);
                self.reveal(PanelTab::Properties);
                ui.close();
                return true;
            }
            let mut s = self.page().unwrap().clone();
            for (name, to) in [
                ("Bring to Front", s.graphics.len() - 1),
                ("Send to Back", 0),
            ] {
                if ui
                    .add_enabled(!g.style.locked && to != i, egui::Button::new(name))
                    .clicked()
                {
                    let item = s.graphics.remove(i);
                    s.graphics.insert(to, item);
                    let mut e = std::mem::take(&mut self.drawing);
                    if self.commit_drawing(&mut e, &s) {
                        e.select(&s, vec![Key::Figure(to)]);
                    }
                    self.drawing = e;
                    ui.close();
                    return true;
                }
            }
        }
        for (action, name, key) in [
            (Cut, "Cut", "Ctrl+X"),
            (Copy, "Copy", "Ctrl+C"),
            (Paste, "Paste", "Ctrl+V"),
            (Duplicate, "Duplicate", "Ctrl+R"),
            (Move, "Move Selection", ""),
            (Delete, "Delete", "Del"),
        ] {
            if ui
                .add_enabled(
                    action != Paste || self.block_editor.art.is_some(),
                    egui::Button::new(name).shortcut_text(key),
                )
                .clicked()
            {
                self.drawing_action(ui.ctx(), action);
                ui.close();
            }
        }
        true
    }
    pub(in super::super) fn drawing_paste(&mut self, ctx: &egui::Context) {
        self.drawing_action(ctx, Paste);
    }
    pub(super) fn delete_drawings(&mut self, ctx: &egui::Context) {
        self.drawing_action(ctx, Delete);
    }
    fn drawing_action(&mut self, ctx: &egui::Context, action: Action) {
        if !self.check_drawing() || !self.drawing_pickable() || self.drawing.busy() {
            return;
        }
        let Some(mut s) = self.page().cloned() else {
            return;
        };
        if action == Paste {
            let Some((session, items)) = self.block_editor.art.clone() else {
                return;
            };
            if session != self.session() {
                self.status = "Copy drawings from this project first".into();
                return;
            }
            self.bar_tool(Tool::Select);
            self.drawing.bind(self.drawing_target(), &s);
            self.drawing.gesture = Some(Gesture {
                origin: Some(anchor(&items)),
                items,
                mode: Mode::Paste { repeat: false },
            });
            self.status = "Paste drawings · click or Enter · Esc cancel".into();
            return;
        }
        if !self.drawing.selected() {
            return;
        }
        if self.circuit_selected() {
            self.mixed();
            return;
        }
        let mut e = std::mem::take(&mut self.drawing);
        let items: Vec<_> = e.selected.iter().map(|k| k.read(&s)).collect();
        if matches!(action, Cut | Delete | Move) && items.iter().any(Item::locked) {
            self.status = "Unlock drawing in Properties first".into();
            self.drawing = e;
            return;
        }
        if matches!(action, Cut | Delete) {
            let mut i = 0;
            s.notes.retain(|_| {
                i += 1;
                !e.selected.contains(&Key::Text(i - 1))
            });
            i = 0;
            s.graphics.retain(|_| {
                i += 1;
                !e.selected.contains(&Key::Figure(i - 1))
            });
            if !self.commit_drawing(&mut e, &s) {
                self.drawing = e;
                return;
            }
            e = Editor::default();
        }
        match action {
            Copy | Cut => {
                ctx.copy_text(format!(
                    "Copperfold sheet drawings · {} objects",
                    items.len()
                ));
                self.block_editor.clipboard = None;
                self.block_editor.art = Some((self.session(), items));
                self.status = "Sheet drawings on clipboard · upper left reference".into();
            }
            Move | Duplicate => {
                e.gesture = Some(Gesture {
                    origin: Some(anchor(&items)),
                    items,
                    mode: if action == Move {
                        Mode::Move {
                            held: false,
                            handle: None,
                        }
                    } else {
                        Mode::Paste { repeat: true }
                    },
                });
                self.status = "Click or Enter · Space rotates · Esc finishes".into();
            }
            _ => {}
        }
        self.drawing = e;
    }
    pub(in super::super) fn decoration_keys(&mut self, ui: &egui::Ui) -> bool {
        use egui::Key as K;
        if !self.check_drawing() {
            return true;
        }
        if self.drawing.inline.is_none()
            && (self.drawing.selected() || self.drawing.paused)
            && ui.input(|i| i.key_pressed(K::Escape))
        {
            self.drawing = Editor::default();
            self.status = "Drawing canceled".into();
            return true;
        }
        if self.drawing.busy() {
            return true;
        }
        if self.drawing.selected() && ui.input(|i| i.key_pressed(K::Enter)) {
            return true;
        }
        if ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || !self.drawing_pickable()
        {
            return false;
        }
        let selected = self.drawing.selected();
        if selected
            && ui.input(|i| {
                i.pointer.primary_down() && (i.key_pressed(K::Delete) || i.key_pressed(K::Insert))
            })
        {
            return true;
        }
        let action = ui.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            let paste = i.events.iter().find_map(|e| match e {
                egui::Event::Paste(s) => Some(s.starts_with("Copperfold sheet drawings · ")),
                _ => None,
            });
            if self.block_editor.art.is_some()
                && paste.unwrap_or_else(|| ctrl && i.key_pressed(K::V))
            {
                Some(Paste)
            } else if !selected {
                None
            } else if ctrl && i.key_pressed(K::X) || i.events.contains(&egui::Event::Cut) {
                Some(Cut)
            } else if ctrl && i.key_pressed(K::C) || i.events.contains(&egui::Event::Copy) {
                Some(Copy)
            } else if ctrl && i.key_pressed(K::R) {
                Some(Duplicate)
            } else if i.key_pressed(K::Delete) || i.key_pressed(K::Backspace) {
                Some(Delete)
            } else {
                None
            }
        });
        if let Some(action) = action {
            self.drawing_action(ui.ctx(), action);
            return true;
        }
        if selected {
            if ui.input(|i| i.key_pressed(K::F2)) {
                if matches!(&self.drawing.draft, Some(Item::Text(t)) if t.table().is_none()&&!t.locked())
                {
                    self.drawing.inline = Some(true);
                }
                return true;
            }
            if ui.input(|i| i.key_pressed(K::Escape)) {
                self.drawing = Editor::default();
                return true;
            }
            if let Some((turn, flip)) = gesture::transform_key(ui) {
                let mut e = std::mem::take(&mut self.drawing);
                let mut s = self.page().unwrap().clone();
                let mut items: Vec<_> = e.selected.iter().map(|k| k.read(&s)).collect();
                if items.iter().any(Item::locked) {
                    self.status = "Unlock drawing in Properties first".into();
                    self.drawing = e;
                    return true;
                }
                let from = anchor(&items);
                for (k, item) in e.selected.iter().zip(&mut items) {
                    if item.transform(from, from, turn, flip).is_none() {
                        self.status = "Drawing exceeds coordinate range".into();
                        self.drawing = e;
                        return true;
                    }
                    item.put(&mut s, Some(*k));
                }
                if self.commit_drawing(&mut e, &s) {
                    e.select(&s, e.selected.clone());
                }
                self.drawing = e;
                return true;
            }
        }
        false
    }
}
