use super::*;
use eda_model::Id;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Group {
    pub ids: HashSet<Id>,
    pub marquee: Option<egui::Pos2>,
    pub clip: Vec<Object>,
    pub snapping: bool,
}
impl Group {
    pub fn clear(&mut self) {
        self.ids.clear();
        self.marquee = None;
    }
    pub fn collect(&self, sh: &DrawingSheet, single: Option<usize>) -> HashSet<Id> {
        let mut ids = self.ids.clone();
        if let Some(i) = single {
            ids.insert(sh.items[i].id);
        }
        ids
    }
}
fn linked(sh: &DrawingSheet, mut ids: HashSet<Id>) -> HashSet<Id> {
    loop {
        let n = ids.len();
        for o in &sh.items {
            if o.view.is_some_and(|v| ids.contains(&v)) {
                ids.insert(o.id);
            }
        }
        if n == ids.len() {
            return ids;
        }
    }
}
pub(super) fn shift(sh: &mut DrawingSheet, ids: HashSet<Id>, delta: [f64; 2]) {
    // Section and detail expansions keep independent positions on paper.
    for o in &mut sh.items {
        if ids.contains(&o.id) || o.kind.targets() > 0 && o.view.is_some_and(|v| ids.contains(&v)) {
            o.at = [o.at[0] + delta[0], o.at[1] + delta[1]];
        }
    }
}
fn paste(sh: &mut DrawingSheet, clip: &[Object], step: f64) -> Result<HashSet<Id>> {
    anyhow::ensure!(
        clip.len() + sh.items.len() <= 2048,
        "Sheet object limit exceeded"
    );
    let ids: HashMap<_, _> = clip.iter().map(|o| (o.id, Id::new_v4())).collect();
    let mut copies = Vec::new();
    for mut o in clip.iter().cloned() {
        o.id = ids[&o.id];
        if let Some(owner) = o.view {
            if let Some(&new) = ids.get(&owner) {
                o.view = Some(new);
            } else {
                anyhow::ensure!(
                    sh.items.iter().any(|v| v.id == owner),
                    "Copy the parent view with its annotations to paste on another sheet"
                );
            }
        }
        o.at = o.at.map(|v| v + step);
        copies.push(o);
    }
    sh.items.extend(copies);
    Ok(ids.into_values().collect())
}
pub(super) fn snap(
    sh: &DrawingSheet,
    index: usize,
    group: &Group,
    mut at: [f64; 2],
    z: f32,
) -> [f64; 2] {
    let moving = &sh.items[index];
    if !group.snapping || moving.kind.targets() > 0 {
        return at;
    }
    for (axis, x) in at.iter_mut().enumerate() {
        let mut best = 5. / z as f64;
        let mut delta = 0.;
        for (i, o) in sh.items.iter().enumerate() {
            if i == index || group.ids.contains(&o.id) || o.kind.targets() > 0 {
                continue;
            }
            for a in [0., 0.5, 1.] {
                for b in [0., 0.5, 1.] {
                    let d = o.at[axis] + a * o.size[axis] - (*x + b * moving.size[axis]);
                    if d.abs() < best {
                        best = d.abs();
                        delta = d;
                    }
                }
            }
        }
        *x += delta;
    }
    at
}
enum Action {
    All,
    Copy,
    Cut,
    Paste,
    Duplicate,
    Delete,
    Align(usize, f64),
    Nudge([f64; 2]),
}
impl Editor {
    fn edit(&mut self, action: Action, ui: &Ui) {
        use Action::*;
        if self.drag.is_some() || self.captions.dragging || self.placing.is_some() {
            return;
        }
        if self.selected.is_none() && !matches!(action, All | Paste) {
            return;
        }
        let d = &mut self.book.documents[self.doc];
        let step = d.grid.spacing();
        let sh = &mut d.sheets[self.index];
        let ids = self.group.collect(sh, self.selected);
        if matches!(action, Copy | Cut | Duplicate) && !ids.is_empty() {
            let set = linked(sh, ids.clone());
            self.group.clip = sh
                .items
                .iter()
                .filter(|o| set.contains(&o.id))
                .cloned()
                .collect();
            if matches!(action, Copy | Cut) {
                // Some backends only deliver a Paste event for nonempty text.
                ui.ctx().copy_text(format!(
                    "Copperfold drawing selection ({} objects)",
                    self.group.clip.len()
                ));
            }
        }
        match action {
            Copy => return,
            Delete | Cut => {
                let ids = linked(sh, ids);
                sh.items.retain(|o| !ids.contains(&o.id));
                self.clear_selection();
                return;
            }
            Paste | Duplicate => {
                if self.group.clip.is_empty() {
                    return;
                }
                match paste(sh, &self.group.clip, step * 2.) {
                    Ok(set) => self.group.ids = set,
                    Err(e) => {
                        self.error = e.to_string();
                        return;
                    }
                }
            }
            All => self.group.ids = sh.items.iter().map(|o| o.id).collect(),
            Align(axis, fraction) => {
                let indices: Vec<_> = sh
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| ids.contains(&o.id) && o.kind.targets() == 0)
                    .map(|(i, _)| i)
                    .collect();
                if indices.len() < 2 {
                    return;
                }
                let anchor = |o: &Object| o.at[axis] + o.size[axis] * fraction;
                let target = anchor(&sh.items[indices[0]]);
                for i in indices {
                    let mut at = sh.items[i].at;
                    at[axis] += target - anchor(&sh.items[i]);
                    sh.move_item(i, at);
                }
                return;
            }
            Nudge(delta) => {
                shift(sh, ids, delta.map(|v| v * step));
                return;
            }
        }
        self.selected = sh.items.iter().position(|o| self.group.ids.contains(&o.id));
        self.captions = Default::default();
        self.title_selection = None;
    }
    pub(super) fn edit_keys(&mut self, ui: &mut Ui) {
        use Action::*;
        use egui::{Event, Key, Modifiers};
        if self.drag.is_some() || self.placing.is_some() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            self.edit(All, ui);
            return;
        }
        for (key, action) in [
            (Key::C, Copy),
            (Key::X, Cut),
            (Key::V, Paste),
            (Key::D, Duplicate),
        ] {
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::COMMAND, key)
                    || i.events.iter().any(|e| {
                        matches!(
                            (e, key),
                            (Event::Copy, Key::C)
                                | (Event::Cut, Key::X)
                                | (Event::Paste(_), Key::V)
                        )
                    })
            }) {
                self.edit(action, ui);
                return;
            }
        }
        if self.selected.is_none() || self.title_selection.is_some() || self.captions.view.is_some()
        {
            return;
        }
        for (k, d) in [
            (Key::ArrowLeft, [-1., 0.]),
            (Key::ArrowRight, [1., 0.]),
            (Key::ArrowUp, [0., -1.]),
            (Key::ArrowDown, [0., 1.]),
        ] {
            for (m, n) in [(Modifiers::SHIFT, 10.), (Modifiers::NONE, 1.)] {
                if ui.input_mut(|i| i.consume_key(m, k)) {
                    self.edit(Nudge(d.map(|v| v * n)), ui);
                    return;
                }
            }
        }
    }
    pub(super) fn delete_selected(&mut self, ui: &Ui) {
        self.edit(Action::Delete, ui);
    }
    pub(in crate::desktop::ui) fn edit_menu(&mut self, ui: &mut Ui) {
        use Action::*;
        for (name, k, a) in [
            ("Select All", "Ctrl+A", All),
            ("Copy", "Ctrl+C", Copy),
            ("Cut", "Ctrl+X", Cut),
            ("Paste", "Ctrl+V", Paste),
            ("Duplicate", "Ctrl+D", Duplicate),
            ("Delete", "Del", Delete),
        ] {
            let enabled = match a {
                All => true,
                Paste => !self.group.clip.is_empty(),
                _ => self.selected.is_some(),
            };
            if ui
                .add_enabled(enabled, egui::Button::new(name).shortcut_text(k))
                .clicked()
            {
                self.edit(a, ui);
                ui.close();
            }
        }
        ui.menu_button("Align", |ui| {
            for (name, a, v) in [
                ("Left", 0, 0.),
                ("Horizontal Centers", 0, 0.5),
                ("Right", 0, 1.),
                ("Top", 1, 0.),
                ("Vertical Centers", 1, 0.5),
                ("Bottom", 1, 1.),
            ] {
                if ui.button(name).clicked() {
                    self.edit(Align(a, v), ui);
                    ui.close();
                }
            }
        });
        ui.checkbox(&mut self.group.snapping, "Snap to Object Frames");
    }
}
#[test]
fn duplicate_owns_its_dimensions() {
    let mut sh = DrawingSheet::blank("Sheet");
    let view = Object::new(Kind::Profile, [5., 5.]);
    let mut dim = Object::new(Kind::Horizontal, [35., 65.]);
    dim.view = Some(view.id);
    let mut other = DrawingSheet::blank("Two");
    assert!(paste(&mut other, &[dim.clone()], 1.).is_err());
    sh.items.extend([view, dim]);
    let set = paste(&mut other, &sh.items, 2.).unwrap();
    assert_eq!(other.items[1].view, Some(other.items[0].id));
    shift(&mut other, set, [1., 2.]);
    assert_eq!(other.items[1].at, [38., 69.]);
    assert_eq!(sh.items[1].at, [35., 65.]);
}

#[test]
fn moving_parent_keeps_detail_and_its_dimensions_on_paper() {
    let mut sh = DrawingSheet::blank("A");
    let v = Object::new(Kind::Assembly, [10., 15.]);
    let mut d = Object::new(Kind::Detail, [110., 70.]);
    d.view = Some(v.id);
    let mut dim = Object::new(Kind::Horizontal, [130., 95.]);
    dim.view = Some(d.id);
    let id = v.id;
    sh.items = vec![v, d, dim];
    let original = sh.clone();
    shift(&mut sh, HashSet::from([id]), [10., 20.]);
    assert_eq!(sh.items[1..], original.items[1..]);
}
