use super::*;
use eda_model::Id;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Group {
    pub ids: HashSet<Id>,
    pub marquee: Option<egui::Pos2>,
    pub floating: Option<Arc<Vec<Object>>>,
    pub snapping: bool,
}
impl Group {
    pub fn clear(&mut self) {
        self.ids.clear();
        self.marquee = None;
        self.floating = None;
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
            if o.view.is_some_and(|v| ids.contains(&v))
                || o.control.datums.iter().any(|v| ids.contains(v))
            {
                ids.insert(o.id);
            }
        }
        if n == ids.len() {
            return ids;
        }
    }
}
fn moves(o: &Object, ids: &HashSet<Id>) -> bool {
    ids.contains(&o.id) || o.kind.targets() > 0 && o.view.is_some_and(|v| ids.contains(&v))
}
pub(super) fn can_shift(sh: &DrawingSheet, ids: &HashSet<Id>, delta: [f64; 2]) -> bool {
    sh.items
        .iter()
        .filter(|o| moves(o, ids))
        .all(|o| (0..2).all(|i| (o.at[i] + delta[i]).abs() <= 10000.))
}
pub(super) fn shift(sh: &mut DrawingSheet, ids: HashSet<Id>, delta: [f64; 2]) -> bool {
    if !can_shift(sh, &ids, delta) {
        return false;
    }
    // Section and detail expansions keep independent positions on paper.
    for o in &mut sh.items {
        if moves(o, &ids) {
            o.at = [o.at[0] + delta[0], o.at[1] + delta[1]];
        }
    }
    true
}
// A sheet-local selection cannot detach one range of a multi-sheet schedule.
fn complete_selection(d: &Drawing, index: usize, ids: &HashSet<Id>) -> bool {
    d.sheets[index]
        .items
        .iter()
        .filter(|o| ids.contains(&o.id))
        .filter_map(Object::table_series)
        .all(|key| {
            d.sheets
                .iter()
                .flat_map(|s| &s.items)
                .filter(|t| t.table_series() == Some(key))
                .all(|t| ids.contains(&t.id))
        })
}
fn validate_targets(
    sh: &DrawingSheet,
    clip: &[Object],
    s: &ProjectState,
    variant: Option<Id>,
) -> Result<()> {
    let mut features = None;
    for o in clip {
        let find = |id: Id| clip.iter().chain(&sh.items).find(|v| v.id == id);
        let Some(owner) = o.view else {
            anyhow::ensure!(
                o.kind.targets() == 0,
                "Repair missing view references before copying"
            );
            continue;
        };
        let view = find(owner).ok_or_else(|| {
            anyhow::anyhow!("Copy the parent view with its annotations to paste on another sheet")
        })?;
        if o.kind.targets() == 0 {
            anyhow::ensure!(
                o.accepts_parent(view.kind),
                "Repair incompatible parent view before copying"
            );
            continue;
        }
        let targets = features.get_or_insert_with(|| pubdoc::features(s));
        if o.kind == Kind::Balloon {
            o.callout(s, variant, view, targets)?;
            continue;
        }
        anyhow::ensure!(
            view.kind.planar()
                && (o.anchors.len() == o.kind.targets()
                    || o.kind == Kind::Angular && o.anchors.len() == 2)
                && o.anchors.iter().all(|key| targets
                    .iter()
                    .any(|f| f.key == *key && f.target(view, o.kind).is_some())),
            "Repair missing or incompatible feature references before copying"
        );
        if o.kind == Kind::FeatureControl {
            anyhow::ensure!(
                o.control.datums.len() == o.control.references.split_whitespace().count()
                    && o.control
                        .datums
                        .iter()
                        .zip(o.control.references.split_whitespace())
                        .all(|(&id, name)| find(id)
                            .is_some_and(|t| t.kind == Kind::Datum && t.text == name)),
                "Copy the referenced datum and its parent view too"
            );
        }
    }
    Ok(())
}
fn paste(d: &mut Drawing, index: usize, clip: &[Object], delta: [f64; 2]) -> Result<HashSet<Id>> {
    let mut used: HashSet<_> = d
        .sheets
        .iter()
        .flat_map(|s| &s.items)
        .map(|o| o.table_id)
        .collect();
    let mut series = HashMap::new();
    let sh = &mut d.sheets[index];
    anyhow::ensure!(
        clip.len() + sh.items.len() <= 2048,
        "Sheet object limit exceeded"
    );
    let ids: HashMap<_, _> = clip.iter().map(|o| (o.id, Id::new_v4())).collect();
    let mut letters: HashSet<_> = sh
        .items
        .iter()
        .filter(|o| o.kind == Kind::Datum)
        .map(|o| o.text.clone())
        .collect();
    let mut names = HashMap::new();
    for o in clip.iter().filter(|o| o.kind == Kind::Datum) {
        let mut name = o.text.clone();
        if !letters.insert(name.clone()) {
            name = ('A'..='Z')
                .map(|c| c.to_string())
                .chain(('A'..='Z').flat_map(|a| ('A'..='Z').map(move |b| format!("{a}{b}"))))
                .find(|v| letters.insert(v.clone()))
                .ok_or_else(|| anyhow::anyhow!("No free datum letter"))?;
        }
        names.insert(o.id, name);
    }
    let mut copies = Vec::new();
    for original in clip {
        let mut o = original.clone();
        if let Some(key) = original.table_series() {
            o.table_id = *series
                .entry(key)
                .or_insert_with(|| (1..).find(|id| used.insert(*id)).unwrap());
        }
        if let Some(name) = names.get(&o.id) {
            o.text.clone_from(name);
        }
        if o.kind == Kind::FeatureControl {
            anyhow::ensure!(
                o.control.datums.len() == o.control.references.split_whitespace().count(),
                "Repair datum links before copying"
            );
            o.control.references = o
                .control
                .datums
                .iter()
                .map(|id| {
                    names
                        .get(id)
                        .cloned()
                        .or_else(|| {
                            sh.items
                                .iter()
                                .find(|t| t.id == *id && t.kind == Kind::Datum)
                                .map(|t| t.text.clone())
                        })
                        .ok_or_else(|| {
                            anyhow::anyhow!("Copy the referenced datum and its parent view too")
                        })
                })
                .collect::<Result<Vec<_>>>()?
                .join(" ");
        }
        o.id = ids[&o.id];
        for datum in &mut o.control.datums {
            if let Some(new) = ids.get(datum) {
                *datum = *new;
            }
        }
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
        anyhow::ensure!(
            o.kind.targets() == 0 || o.view.is_some(),
            "Repair missing view references before copying"
        );
        o.at = [0, 1].map(|a| o.at[a] + delta[a]);
        anyhow::ensure!(
            o.at.iter().all(|v| v.abs() <= 10000.),
            "Paste exceeds sheet coordinate limits"
        );
        copies.push(o);
    }
    for mut o in copies {
        if matches!(o.kind, Kind::Section | Kind::Detail) && o.view.is_some() {
            o.projection.label = sh.next_label();
        }
        sh.items.push(o);
    }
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
    AtCursor,
    Duplicate,
    Delete,
    Align(usize, f64),
    Nudge([f64; 2]),
}
impl Editor {
    fn clip_id(&self) -> egui::Id {
        egui::Id::unique(("draftsman internal clipboard", self.source.manifest.id))
    }
    fn clipboard(&self, ui: &Ui) -> Option<Arc<Vec<Object>>> {
        ui.data(|data| data.get_temp(self.clip_id()))
    }
    fn edit(&mut self, action: Action, ui: &Ui) {
        use Action::*;
        if self.gesture() {
            return;
        }
        if self.selected.is_none() && !matches!(action, All | Paste | AtCursor) {
            return;
        }
        if self.title_selection.is_some() || self.captions.view.is_some() {
            let Some(i) = self.selected else { return };
            let o = &mut self.book.documents[self.doc].sheets[self.index].items[i];
            if matches!(action, Delete) {
                if self.captions.active(o) {
                    self.captions.hide(o)
                } else {
                    o.title.hidden = true;
                }
                self.clear_selection();
                return;
            }
            if matches!(action, Copy | Cut | Duplicate) {
                self.error = "Select the parent view to copy its title or components".into();
                return;
            }
        }
        if matches!(action, AtCursor) {
            self.clear_selection();
            self.group.floating = self.clipboard(ui);
            return;
        }
        let clip_id = self.clip_id();
        let mut clip = self.clipboard(ui);
        let d = &mut self.book.documents[self.doc];
        let step = d.grid.spacing();
        let ids = self.group.collect(&d.sheets[self.index], self.selected);
        if matches!(action, Copy | Cut | Duplicate | Delete)
            && !complete_selection(d, self.index, &ids)
        {
            self.error="Select the complete table series. Reflow onto one sheet or use an intentional subset first.".into();
            return;
        }
        let sh = &mut d.sheets[self.index];
        if matches!(action, Copy | Cut | Duplicate) && !ids.is_empty() {
            let set = linked(sh, ids.clone());
            let items: Vec<_> = sh
                .items
                .iter()
                .filter(|o| set.contains(&o.id))
                .cloned()
                .collect();
            if let Err(e) = validate_targets(sh, &items, &self.source, d.variant) {
                self.error = e.to_string();
                return;
            }
            let count = items.len();
            let shared = Arc::new(items);
            clip = Some(shared.clone());
            if matches!(action, Copy | Cut) {
                ui.data_mut(|data| data.insert_temp(clip_id, shared));
                // Some backends only deliver a Paste event for nonempty text.
                ui.ctx()
                    .copy_text(format!("Copperfold drawing selection ({} objects)", count));
            }
        }
        match action {
            Copy | AtCursor => return,
            Delete | Cut => {
                let ids = linked(sh, ids);
                sh.items.retain(|o| !ids.contains(&o.id));
                self.clear_selection();
                return;
            }
            Paste | Duplicate => {
                let Some(clip) = clip else { return };
                match validate_targets(sh, &clip, &self.source, d.variant)
                    .and_then(|()| paste(d, self.index, &clip, [step * 2.; 2]))
                {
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
                let mut aligned = sh.clone();
                let anchor = |o: &Object| o.at[axis] + o.size[axis] * fraction;
                let target = anchor(&sh.items[indices[0]]);
                for i in indices {
                    let mut at = sh.items[i].at;
                    at[axis] += target - anchor(&sh.items[i]);
                    aligned.move_item(i, at);
                }
                if aligned
                    .items
                    .iter()
                    .all(|o| o.at.iter().all(|x| x.abs() <= 10000.))
                {
                    *sh = aligned;
                } else {
                    self.error = "Alignment exceeds sheet coordinate limits".into();
                }
                return;
            }
            Nudge(delta) => {
                if !shift(sh, ids, delta.map(|v| v * step)) {
                    self.error = "Move exceeds sheet coordinate limits".into();
                }
                return;
            }
        }
        self.selected = d.sheets[self.index]
            .items
            .iter()
            .rposition(|o| self.group.ids.contains(&o.id));
        self.captions = Default::default();
        self.title_selection = None;
    }
    pub(super) fn edit_keys(&mut self, ui: &mut Ui) {
        use Action::*;
        use egui::{Event, Key, Modifiers};
        if self.drag.is_some() || self.placing.is_some() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.start_find(false);
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F3)) {
            self.start_find(true);
            return;
        }
        for (key, paste) in [(Key::C, false), (Key::V, true)] {
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, key)) {
                self.text_format(paste);
                return;
            }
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
    pub(super) fn select_all(&mut self, ui: &Ui) {
        self.edit(Action::All, ui);
    }
    pub(super) fn clip_commands(&mut self, ui: &mut Ui) {
        use Action::*;
        for (name, k, a) in [
            ("Copy", "Ctrl+C", Copy),
            ("Cut", "Ctrl+X", Cut),
            ("Paste", "Ctrl+V", Paste),
            ("Paste at Cursor", "", AtCursor),
            ("Duplicate", "Ctrl+D", Duplicate),
            ("Delete", "Del", Delete),
        ] {
            let enabled = match a {
                Delete => self.selected.is_some(),
                Paste | AtCursor => self.clipboard(ui).is_some(),
                _ => {
                    self.selected.is_some()
                        && self.title_selection.is_none()
                        && self.captions.view.is_none()
                }
            };
            if ui
                .add_enabled(
                    enabled && !self.gesture(),
                    egui::Button::new(name).shortcut_text(k),
                )
                .clicked()
            {
                self.edit(a, ui);
                ui.close();
            }
        }
    }
    pub(in crate::desktop::ui) fn edit_menu(&mut self, ui: &mut Ui) {
        use Action::*;
        if ui
            .add_enabled(
                !self.gesture(),
                egui::Button::new("Select All on Sheet").shortcut_text("Ctrl+A"),
            )
            .clicked()
        {
            self.select_all(ui);
            ui.close();
        }
        self.clip_commands(ui);
        ui.menu_button("Move", |ui| {
            if self.move_commands(ui) {
                ui.close()
            }
        });
        self.painter_command(ui);
        for (label, key, next) in [("Find Text…", "Ctrl+F", false), ("Find Next", "F3", true)] {
            if ui
                .add_enabled(!self.gesture(), egui::Button::new(label).shortcut_text(key))
                .clicked()
            {
                self.start_find(next);
                ui.close();
            }
        }
        ui.add_enabled_ui(!self.gesture(), |ui| {
            ui.menu_button("Formatting", |ui| {
                for (label, key, paste) in [
                    ("Copy Formatting", "Ctrl+Shift+C", false),
                    ("Paste Formatting", "Ctrl+Shift+V", true),
                ] {
                    if ui
                        .add(egui::Button::new(label).shortcut_text(key))
                        .clicked()
                    {
                        self.text_format(paste);
                        ui.close();
                    }
                }
            })
        });
        let sh = &self.book.documents[self.doc].sheets[self.index];
        let can_align = !self.gesture()
            && sh
                .items
                .iter()
                .filter(|o| self.group.ids.contains(&o.id) && o.kind.targets() == 0)
                .count()
                > 1;
        ui.add_enabled_ui(can_align, |ui| {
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
            })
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
    let mut drawing = Drawing::new(&eda_engine::fixture::power_io(), "Two");
    assert!(paste(&mut drawing, 0, &[dim.clone()], [1.; 2]).is_err());
    sh.items.extend([view, dim]);
    let set = paste(&mut drawing, 0, &sh.items, [2.; 2]).unwrap();
    let other = &mut drawing.sheets[0];
    assert_eq!(other.items[1].view, Some(other.items[0].id));
    shift(other, set, [1., 2.]);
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

impl Editor {
    pub(super) fn painter_command(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(!self.gesture(), egui::Button::new("Format Painter"))
            .clicked()
        {
            self.text_format(false);
            self.painting = self.error.is_empty() && self.format_brush.is_some();
            ui.close();
        }
    }
    fn text_format(&mut self, paste: bool) {
        let d = &mut self.book.documents[self.doc];
        let sh = &mut d.sheets[self.index];
        let Some(i) = self.selected.filter(|&i| {
            sh.items
                .get(i)
                .is_some_and(|o| o.kind == Kind::Note || o.kind.has_title())
        }) else {
            self.error = "Select a note or a view title".into();
            return;
        };
        if !paste {
            let o = &sh.items[i];
            self.format_brush = Some(o.title.font.unwrap_or_else(|| {
                if o.kind == Kind::Note {
                    pubdoc::TitleFont {
                        mm: 3.,
                        ..Default::default()
                    }
                } else {
                    d.title_font
                }
            }));
            self.error.clear();
        } else if let Some(font) = self.format_brush {
            let ids = self.group.collect(sh, self.selected);
            for o in sh
                .items
                .iter_mut()
                .filter(|o| ids.contains(&o.id) && (o.kind == Kind::Note || o.kind.has_title()))
            {
                o.title.font = Some(font);
            }
            self.error.clear();
        } else {
            self.error = "Copy formatting from a note or title first".into();
        }
    }
    pub(super) fn bookmarks(&mut self, ui: &mut Ui) {
        let mut jump = None;
        let d = &mut self.book.documents[self.doc];
        ui.collapsing("Bookmarks", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.bookmark_query)
                    .hint_text("Find sheet, view or text"),
            );
            let q = self.bookmark_query.trim().to_lowercase();
            ui.horizontal(|ui| {
                for (label, delta) in [("Move up", -1), ("Move down", 1)] {
                    let i = self.index.saturating_add_signed(delta);
                    if ui
                        .add_enabled(
                            i != self.index && i < d.sheets.len(),
                            egui::Button::new(label),
                        )
                        .clicked()
                    {
                        d.sheets.swap(self.index, i);
                        jump = Some((i, None));
                    }
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("drawing bookmarks")
                .max_height(210.)
                .show(ui, |ui| {
                    for (p, sh) in d.sheets.iter().enumerate() {
                        let sheet = sheet_label(sh, p, &self.source);
                        if sheet.to_lowercase().contains(&q)
                            && ui.selectable_label(p == self.index, sheet).clicked()
                        {
                            jump = Some((p, None));
                        }
                        for (i, o) in sh.items.iter().enumerate() {
                            let label = bookmark_label(o);
                            if (q.is_empty()
                                && (o.kind.has_title() || o.kind.table() || o.kind == Kind::Note)
                                || !q.is_empty() && label.to_lowercase().contains(&q))
                                && ui
                                    .selectable_label(
                                        p == self.index
                                            && (self.selected == Some(i)
                                                || self.group.ids.contains(&o.id)),
                                        format!(
                                            "  {}.{} {}",
                                            p + 1,
                                            i + 1,
                                            label.chars().take(35).collect::<String>()
                                        ),
                                    )
                                    .clicked()
                            {
                                jump = Some((p, Some(i)));
                            }
                        }
                    }
                });
        });
        if let Some((page, item)) = jump {
            self.reveal(page, item);
        }
    }
    fn reveal(&mut self, page: usize, item: Option<usize>) {
        self.clear_selection();
        self.renderer.forget_display();
        self.index = page;
        self.selected = item;
        self.zoom = 1.;
        if let Some(i) = item {
            let sh = &self.book.documents[self.doc].sheets[page];
            self.zoom = (0..2)
                .map(|a| sh.size[a] / sh.items[i].size[a] * 0.82)
                .fold(4., f64::min)
                .clamp(1., 4.) as f32;
            self.motion.focus = Some(i);
        }
    }
}

impl Editor {
    pub(super) fn paste_at(&mut self, ui: &Ui, r: &egui::Response, z: f32) {
        if r.secondary_clicked() {
            self.clear_selection();
            return;
        }
        let Some(pos) = r.hover_pos() else { return };
        let Some(clip) = self.group.floating.clone() else {
            return;
        };
        let d = &mut self.book.documents[self.doc];
        let target = (pos - r.rect.min) / z;
        let at = motion::effective(ui, d.grid).position([target.x as f64, target.y as f64]);
        let delta: [f64; 2] = std::array::from_fn(|a| {
            at[a] - clip.iter().map(|o| o.at[a]).fold(f64::INFINITY, f64::min)
        });
        let p = ui.painter_at(r.rect);
        for o in clip.iter() {
            let pos = r.rect.min
                + egui::vec2((o.at[0] + delta[0]) as f32, (o.at[1] + delta[1]) as f32) * z;
            p.rect_stroke(
                egui::Rect::from_min_size(pos, egui::vec2(o.size[0] as f32, o.size[1] as f32) * z),
                0.,
                (1., Color32::BLUE),
                egui::StrokeKind::Outside,
            );
        }
        if r.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            self.group.floating = None;
            match validate_targets(&d.sheets[self.index], &clip, &self.source, d.variant)
                .and_then(|()| paste(d, self.index, &clip, delta))
            {
                Ok(ids) => {
                    let sh = &d.sheets[self.index];
                    self.selected = sh.items.iter().position(|o| ids.contains(&o.id));
                    self.group.ids = ids;
                }
                Err(e) => self.error = e.to_string(),
            }
        }
    }
}
#[test]
fn copied_controls_resolve_new_datum_names_and_ids() {
    let mut drawing = Drawing::new(&eda_engine::fixture::power_io(), "Test");
    let v = Object::new(Kind::Profile, [2., 3.]);
    let mut datum = Object::new(Kind::Datum, [55., 0.]);
    datum.text = "A".into();
    datum.view = Some(v.id);
    let mut control = Object::new(Kind::FeatureControl, [20., 50.]);
    control.view = Some(v.id);
    control.control.references = "A".into();
    control.control.datums.push(datum.id);
    let clip = vec![v, datum, control];
    drawing.sheets[0].items = clip.clone();
    let set = linked(&drawing.sheets[0], [clip[1].id].into());
    assert!(set.contains(&clip[2].id));
    paste(&mut drawing, 0, &clip, [2., 2.]).unwrap();
    let copies = &drawing.sheets[0].items[3..];
    assert_eq!(copies[1].text, "B");
    assert_eq!(copies[2].control.references, "B");
    assert_eq!(copies[2].control.datums, [copies[1].id]);
    drawing.sheets.push(DrawingSheet::blank("Two"));
    assert!(
        paste(
            &mut drawing,
            1,
            &[clip[0].clone(), clip[2].clone()],
            [2., 2.]
        )
        .is_err()
    );
    assert!(drawing.sheets[1].items.is_empty());
}

#[test]
fn ranged_schedules_cannot_be_split_and_receive_independent_ids() {
    let mut drawing = Drawing::new(&eda_engine::fixture::power_io(), "Schedule");
    let mut a = Object::new(Kind::Bom, [3., 4.]);
    a.table_id = 1;
    a.rows = 10;
    let mut b = Object::new(Kind::Bom, [3., 60.]);
    b.table_id = 1;
    b.start = 10;
    let clip = [a, b];
    drawing.sheets[0].items = clip.to_vec();
    assert!(!complete_selection(&drawing, 0, &[clip[0].id].into()));
    assert!(complete_selection(
        &drawing,
        0,
        &[clip[0].id, clip[1].id].into()
    ));
    paste(&mut drawing, 0, &clip, [1., 1.]).unwrap();
    let items = &drawing.sheets[0].items;
    assert_eq!(items[2].table_id, items[3].table_id);
    assert_ne!(items[2].table_id, 1);
}

#[test]
fn missing_feature_prevents_cut_or_paste() {
    let s = eda_engine::fixture::power_io();
    let mut d = Drawing::standard(&s);
    let sh = &mut d.sheets[0];
    validate_targets(sh, &sh.items, &s, None).unwrap();
    let dim = sh
        .items
        .iter_mut()
        .find(|o| o.kind == Kind::Horizontal)
        .unwrap();
    dim.anchors[0] = "missing".into();
    assert!(validate_targets(sh, &sh.items, &s, None).is_err());
}
#[derive(Default)]
pub(super) struct Find {
    open: bool,
    focus: bool,
    query: String,
    result: String,
}

fn bookmark_label(o: &Object) -> String {
    format!(
        "{:?} {} {}",
        o.kind,
        o.title.template.as_deref().unwrap_or(""),
        o.text
    )
}

impl Editor {
    fn start_find(&mut self, next: bool) {
        self.find.open = true;
        if next && !self.bookmark_query.trim().is_empty() {
            self.find_match(false);
        } else {
            self.find.focus = true;
        }
    }

    fn find_match(&mut self, previous: bool) {
        let query = self.bookmark_query.trim().to_lowercase();
        if query.is_empty() {
            self.find.result.clear();
            return;
        }
        let mut hits = vec![];
        for (p, sh) in self.book.documents[self.doc].sheets.iter().enumerate() {
            let sheet = sheet_label(sh, p, &self.source);
            if sheet.to_lowercase().contains(&query) {
                hits.push((p, None, sheet.clone()));
            }
            for (i, o) in sh.items.iter().enumerate() {
                let text = bookmark_label(o);
                if text.to_lowercase().contains(&query) {
                    hits.push((p, Some(i), format!("{sheet} · {} {text}", i + 1)));
                }
            }
        }
        if hits.is_empty() {
            self.find.result = "No matches".into();
            return;
        }
        let current = hits.iter().position(|(p, i, _)| {
            *p == self.index && *i == self.selected && self.find.query == query
        });
        let n = if previous {
            (current.unwrap_or(0) + hits.len() - 1) % hits.len()
        } else {
            current.map_or(0, |i| (i + 1) % hits.len())
        };
        let (p, i, label) = &hits[n];
        self.find.query = query;
        self.find.result = format!("{}/{} · {}", n + 1, hits.len(), label);
        self.reveal(*p, *i);
    }
    pub(super) fn find_bar(&mut self, ui: &mut Ui) {
        if !self.find.open {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Find Text");
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.bookmark_query)
                    .desired_width(140.)
                    .hint_text("Sheet, kind or text"),
            );
            if std::mem::take(&mut self.find.focus) {
                r.request_focus();
            }
            if r.changed() {
                self.find.query.clear();
                self.find.result.clear();
            }
            if ui.button("Prev").clicked() {
                self.find_match(true);
            }
            if ui.button("Next").clicked()
                || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                self.find_match(false);
            }
            if ui.button("Reset").clicked() {
                self.bookmark_query.clear();
                self.find = Find {
                    open: true,
                    focus: true,
                    ..Default::default()
                };
            }
            if ui.button("Close").clicked() {
                self.find.open = false;
            }
        });
        if !self.find.result.is_empty() {
            ui.add(egui::Label::new(&self.find.result).truncate())
                .on_hover_text(&self.find.result);
        }
    }
}

#[test]
fn copying_multiple_legacy_series_preserves_their_sources() {
    let s = eda_engine::fixture::power_io();
    let mut d = Drawing::new(&s, "Schedules");
    let mut clip = Vec::new();
    for text in ["Hdr\nA\nB", "Hdr\nC\nD"] {
        for (start, rows) in [(0, 1), (1, 0)] {
            let mut t = Object::new(Kind::Custom, [12., 20. + 35. * clip.len() as f64]);
            t.size = [95., 30.];
            t.text = text.into();
            t.start = start;
            t.rows = rows;
            clip.push(t);
        }
    }
    d.sheets[0].items.clone_from(&clip);
    let first = [clip[0].id, clip[1].id].into();
    assert!(complete_selection(&d, 0, &first));
    assert!(complete_selection(
        &d,
        0,
        &clip.iter().map(|o| o.id).collect()
    ));
    paste(&mut d, 0, &clip, [110., 0.]).unwrap();
    let copied = &d.sheets[0].items[4..];
    assert_ne!(copied[0].table_id, 0);
    assert_eq!(copied[0].table_id, copied[1].table_id);
    assert_eq!(copied[2].table_id, copied[3].table_id);
    assert_ne!(copied[0].table_id, copied[2].table_id);
    pubdoc::pdf(&[d.render(&s, 0).unwrap()]).unwrap();
    for o in &mut d.sheets[0].items[..4] {
        o.table_id = 42;
    }
    assert!(!complete_selection(&d, 0, &first));
}
