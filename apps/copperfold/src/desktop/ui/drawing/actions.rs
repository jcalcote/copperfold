use super::*;
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Cut,
    Copy,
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
        if self.mixed_text() {
            self.extra_clip_menu(ui, true);
            ui.weak("Select one family to Cut, Copy or Duplicate");
            return true;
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
            (Duplicate, "Duplicate", "Ctrl+R"),
            (Move, "Move Selection", ""),
            (Delete, "Delete", "Del"),
        ] {
            if action == Duplicate {
                self.extra_clip_menu(ui, true)
            }
            if ui
                .add_enabled(
                    true,
                    egui::Button::new((crate::desktop::surface::gutter(name), name))
                        .shortcut_text(key),
                )
                .clicked()
            {
                self.drawing_action(ui.ctx(), action);
                ui.close();
            }
        }
        true
    }
    pub(in super::super) fn finish_art_reference(
        &mut self,
        ctx: &egui::Context,
        cut: bool,
        point: Point,
    ) {
        self.drawing_action_at(ctx, if cut { Cut } else { Copy }, Some(point));
    }
    pub(super) fn delete_drawings(&mut self, ctx: &egui::Context) {
        self.drawing_action(ctx, Delete);
    }
    fn drawing_action(&mut self, ctx: &egui::Context, action: Action) {
        self.drawing_action_at(ctx, action, None)
    }
    fn drawing_action_at(&mut self, ctx: &egui::Context, action: Action, point: Option<Point>) {
        if !self.check_drawing() || !self.drawing_pickable() || self.drawing.busy() {
            return;
        }
        let Some(mut s) = self.page().cloned() else {
            return;
        };
        if !self.drawing.selected() {
            return;
        }
        if self.circuit_selected() {
            self.status = "Select one object family to edit".into();
            return;
        }
        let mut e = std::mem::take(&mut self.drawing);
        let items: Vec<_> = e.selected.iter().map(|k| k.read(&s)).collect();
        if matches!(action, Cut | Delete | Move) && items.iter().any(Item::locked) {
            self.status = "Unlock drawing in Properties first".into();
            self.drawing = e;
            return;
        }
        let clip = if matches!(action, Cut | Copy) {
            if self.preferences.clipboard_reference && point.is_none() {
                self.drawing = e;
                self.arm_art_reference(action == Cut, items);
                return;
            }
            let origin = point.unwrap_or_else(|| anchor(&items));
            match self.prepare_art(items.clone(), origin) {
                Ok(c) => Some(c),
                Err(error) => {
                    self.status = error;
                    self.drawing = e;
                    return;
                }
            }
        } else {
            None
        };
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
                self.publish_clip(ctx, clip.unwrap());
                self.status = "Sheet drawings copied".into();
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
        if self.mixed_text() {
            if ui.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Cut | egui::Event::Copy))
            }) {
                self.status = "Mixed selection · use Edit → Copy As Text".into()
            }
            return true;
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
            if !selected {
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
