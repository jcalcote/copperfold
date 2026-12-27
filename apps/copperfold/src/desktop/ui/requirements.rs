//! Separate working copies for the project and PCB editors.
use super::*;
mod widths;
use eda_engine::requirements::{self as req, Group, WIDTH};
use eda_model::{Constraint, Unit, routing::Policy, units::parse_length};
use std::collections::BTreeMap;
use widths::WidthRow;

#[derive(Default)]
pub(super) struct Flow {
    #[cfg(test)]
    pub after_apply: Option<fn(&Client, ProjectRevision)>,
    pub active: Option<usize>,
    pub open: [bool; 2],
    source: Draft<Vec<Constraint>>,
    board: Draft<Policy>,
    cell_pending: bool,
    pub dialog: bool,
    guarded: [bool; 2],
    confirm: Option<(usize, bool)>,
    migration: Option<(usize, ProjectRevision)>,
    source_ui: Source,
    origin: [Option<Tab>; 2],
    probe: Probe,
}
#[derive(Default)]
struct Draft<T> {
    base: T,
    value: T,
    undo: Vec<T>,
    redo: Vec<T>,
    revision: u64,
    nets: BTreeMap<Id, String>,
}
impl<T: Default + Clone + PartialEq> Draft<T> {
    fn load(&mut self, value: T, revision: u64, nets: BTreeMap<Id, String>) {
        *self = Self {
            base: value.clone(),
            value,
            revision,
            nets,
            ..Default::default()
        }
    }
    fn edit(&mut self, before: T) {
        if before != self.value {
            self.undo.push(before);
            self.redo.clear();
        }
    }
    fn history(&mut self, redo: bool) {
        let (a, b) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(v) = a.pop() {
            b.push(std::mem::replace(&mut self.value, v))
        }
    }
}
#[derive(Default)]
struct Source {
    rows: RowActions,
    filter: String,
    copied: Option<i64>,
    apply_cell: bool,
    page: u8,
    mm: bool,
    defaults: bool,
    expanded: HashSet<Id>,
    selected: HashSet<Id>,
    class: Option<(Id, Group)>,
    edit: Option<Cell>,
    active: Option<(Id, String)>,
    focus_class: bool,
}
struct Cell {
    scope: Id,
    rule: String,
    initial: String,
    text: String,
    mm: bool,
    focus: bool,
    error: String,
    history: Option<bool>,
}
impl Cell {
    // Menu commands and shortcuts after blur must operate on the same
    // text history as the focused editor, even after undo restores initial.
    fn apply_history(&mut self, ctx: &egui::Context, id: egui::Id) {
        let Some(redo) = self.history.take() else {
            return;
        };
        let Some(mut state) = egui::TextEdit::load_state(ctx, id) else {
            return;
        };
        let Some(cursor) = state.cursor.char_range() else {
            return;
        };
        let mut history = state.undoer();
        let current = (cursor, self.text.clone());
        let next = if redo {
            history.redo(&current)
        } else {
            history.undo(&current)
        };
        if let Some((cursor, text)) = next {
            self.text.clone_from(text);
            self.error.clear();
            state.cursor.set_char_range(Some(*cursor));
            state.set_undoer(history);
            state.store(ctx, id);
            ctx.memory_mut(|mem| mem.request_focus(id));
        }
    }
}
pub(super) fn length(v: i64, mm: bool) -> String {
    let unit = if mm { Unit::Millimeter } else { Unit::Mil };
    let full = i128::from(v).abs() * if mm { 254 } else { 10_000 };
    let sign = if v < 0 { "-" } else { "" };
    for digits in 0..=8 {
        let factor = 10_i128.pow(8 - digits);
        let n = (full + factor / 2) / factor;
        let scale = 10_i128.pow(digits);
        let text = if digits == 0 {
            format!("{sign}{n}")
        } else {
            format!(
                "{sign}{}.{:0width$}",
                n / scale,
                n % scale,
                width = digits as usize
            )
        };
        if parse_length(&text, unit) == Ok(v) {
            return text;
        }
    }
    unreachable!("Exact native conversion")
}
impl Source {
    fn units(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mm, false, "mil");
            ui.selectable_value(&mut self.mm, true, "mm");
        });
    }
    fn commit(
        &mut self,
        rows: &mut Vec<Constraint>,
        project: Id,
        nets: &BTreeMap<Id, String>,
    ) -> bool {
        let Some(cell) = &mut self.edit else {
            return true;
        };
        if cell.initial == cell.text {
            self.edit = None;
            return true;
        }
        let unit = if cell.mm { Unit::Millimeter } else { Unit::Mil };
        let empty = cell.text.trim().is_empty();
        let value = parse_length(cell.text.trim(), unit).ok();
        if !empty && value.is_none() {
            cell.error = "Invalid number".into();
            cell.focus = true;
            return false;
        }
        let id = cell.scope;
        if id == project
            && value.is_some()
            && rows.iter().any(|c| {
                c.rule_id == cell.rule && c.scope_kind == "project" && req::number(c) == value
            })
        {
            self.edit = None;
            return true;
        }
        if id == project {
            let i = rows
                .iter()
                .position(|c| c.scope_kind == "project" && c.rule_id == cell.rule);
            let c = Constraint {
                id: i.map_or_else(Id::new_v4, |i| rows[i].id),
                scope_kind: "project".into(),
                scope_id: id,
                rule_id: cell.rule.clone(),
                unit: if cell.mm { "mm" } else { "mil" }.into(),
                value: cell.text.trim().into(),
            };
            match (i, empty) {
                (Some(i), true) => {
                    rows.remove(i);
                }
                (Some(i), false) => rows[i] = c,
                (None, false) => rows.push(c),
                _ => {}
            }
        } else {
            let slot = WIDTH.iter().position(|&r| r == cell.rule).unwrap();
            let net = nets.get(&id);
            if let Some(i) = rows
                .iter()
                .position(|c| c.scope_kind == "net" && c.scope_id == id && c.rule_id == cell.rule)
            {
                if empty {
                    rows.remove(i);
                } else {
                    rows[i].value = cell.text.trim().into();
                    rows[i].unit = if cell.mm { "mm" } else { "mil" }.into();
                }
            } else {
                let i = rows
                    .iter()
                    .position(|c| c.rule_id == req::GROUP && c.scope_id == id);
                let mut g = i
                    .and_then(|i| req::group(&rows[i]))
                    .unwrap_or_else(|| Group {
                        name: net.cloned().unwrap_or_default(),
                        nets: vec![id],
                        ..Default::default()
                    });
                g.width[slot] = value;
                if let Some(i) = i {
                    if net.is_some() && g.width == [None; 3] {
                        rows.remove(i);
                    } else {
                        rows[i].value = serde_json::to_string(&g).unwrap()
                    }
                } else if !empty {
                    rows.push(g.row(id, true))
                }
            }
        }
        self.edit = None;
        true
    }
    fn cell(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        key: &str,
        explicit: Option<i64>,
        fallback: Option<(i64, String)>,
        width: Option<(Id, bool)>,
    ) {
        let hint = fallback
            .as_ref()
            .map_or("No explicit limit".into(), |(_, s)| {
                format!("Inherited from {s}")
            });
        let text = explicit.map(|v| length(v, self.mm)).unwrap_or_else(|| {
            if self.defaults {
                fallback
                    .as_ref()
                    .map_or("—".into(), |(v, _)| format!("({})", length(*v, self.mm)))
            } else {
                "—".into()
            }
        });
        let effective = explicit.or_else(|| fallback.as_ref().map(|v| v.0));
        let scope = width.map_or(id, |v| v.0);
        let active = self
            .active
            .as_ref()
            .is_some_and(|(at, rule)| *at == scope && rule == key);
        let invalid = width.is_some_and(|v| v.1)
            || (active && self.edit.as_ref().is_some_and(|c| !c.error.is_empty()));
        let text = if invalid {
            egui::RichText::new(text).color(Color32::LIGHT_RED)
        } else if explicit.is_none() {
            egui::RichText::new(text).weak()
        } else {
            egui::RichText::new(text)
        };
        let mut button = egui::Button::new(text).selected(active);
        if invalid {
            button = button.stroke(egui::Stroke::new(1., Color32::LIGHT_RED));
        }
        let cell = ui
            .add_sized([86., 21.], button)
            .on_hover_text(if explicit.is_some() {
                "Custom · clear to inherit".into()
            } else {
                hint
            });
        let mut start = cell.clicked() || cell.double_clicked();
        let mut replacement = None;
        let unlocked = self.edit.as_ref().is_none_or(|c| c.text == c.initial);
        cell.context_menu(|ui| {
            if let Some(v) = effective
                && ui.button("Copy").clicked()
            {
                self.copied = Some(v);
                ui.ctx().copy_text(length(v, self.mm));
                ui.close();
            }
            if !unlocked {
                ui.label("Set or cancel your pending edit first.");
                return;
            }
            if let Some(v) = self.copied
                && ui.button("Paste copied cell").clicked()
            {
                replacement = Some(length(v, self.mm));
                ui.close();
            }
            if explicit.is_some() && ui.button("Remove rule for this cell").clicked() {
                replacement = Some(String::new());
                ui.close();
            }
            if ui.button("Edit…").clicked() {
                start = true;
                ui.close();
            }
        });
        if (start || replacement.is_some()) && unlocked {
            self.active = Some((scope, key.into()));
            let initial = explicit.map(|v| length(v, self.mm)).unwrap_or_default();
            self.apply_cell = replacement.is_some();
            self.edit = Some(Cell {
                scope: id,
                rule: key.into(),
                text: replacement.unwrap_or_else(|| initial.clone()),
                initial,
                mm: self.mm,
                focus: true,
                error: String::new(),
                history: None,
            });
        }
    }
    fn show(&mut self, ui: &mut egui::Ui, s: &ProjectState, d: &mut Draft<Vec<Constraint>>) {
        let project = s.manifest.id;
        let rows = &mut d.value;
        let nets = &d.nets;
        let managed = s.manifest.managed() == Some(true);
        let pending = self
            .edit
            .as_ref()
            .is_some_and(|entry| entry.initial != entry.text);
        ui.horizontal_wrapped(|ui| {
            for (i, k) in ["Clearances", "Physical", "Electrical"].iter().enumerate() {
                ui.selectable_value(&mut self.page, i as u8, *k);
            }
            ui.checkbox(&mut self.defaults, "Show Default Values");
            ui.menu_button("Properties", |ui| self.units(ui));
            ui.label(if self.mm { "mm" } else { "mil" });
        });
        ui.small("Explicit cells override (inherited values). Click to edit below, Enter to set, clear to inherit.");
        if self.page == 1 {
            ui.horizontal(|ui| {
                ui.label("Filter nets and classes");
                ui.text_edit_singleline(&mut self.filter);
                if ui.button("Clear").clicked() {
                    self.filter.clear()
                }
            });
        }
        let query = self.filter.trim().to_lowercase();
        let defaults = eda_model::RuleSettings::default();
        let project_value = |key: &str| {
            rows.iter()
                .find(|c| c.scope_kind == "project" && c.rule_id == key)
                .and_then(req::number)
        };
        egui::ScrollArea::both()
            .id_salt("source matrix")
            .max_height((ui.available_height() - 205.).max(95.))
            .show(ui, |ui| {
                egui::Grid::new(("matrix", self.page))
                    .striped(true)
                    .show(ui, |ui| match self.page {
                        0 => {
                            ui.strong("Different nets");
                            ui.strong("All Nets");
                            ui.end_row();
                            ui.label("All Nets");
                            self.cell(
                                ui,
                                project,
                                "DRC_CLEARANCE",
                                project_value("DRC_CLEARANCE"),
                                Some((defaults.copper_clearance, "default".into())),
                                None,
                            );
                            ui.end_row();
                        }
                        1 => {
                            for k in [
                                "Width",
                                "Min",
                                "Preferred",
                                "Max",
                                "Via Style · Diameter",
                                "Hole",
                            ] {
                                ui.strong(k);
                            }
                            ui.end_row();
                            ui.strong("All Nets");
                            WidthRow::new(s, rows, project, "All Nets", None).cells(ui, self);
                            for key in ["VIA_DIAMETER_PREFERRED", "VIA_DRILL_PREFERRED"] {
                                self.cell(ui, project, key, project_value(key), None, None);
                            }
                            ui.end_row();
                            for c in rows.iter().filter(|c| c.scope_kind == "class") {
                                if let Some(g) = req::group(c)
                                    && g.name.to_lowercase().contains(&query)
                                {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .small_button(format!(
                                                "{} {}",
                                                if self.expanded.contains(&c.scope_id) {
                                                    "[-]"
                                                } else {
                                                    "[+]"
                                                },
                                                g.name
                                            ))
                                            .clicked()
                                            && !self.expanded.insert(c.scope_id)
                                        {
                                            self.expanded.remove(&c.scope_id);
                                        }
                                        if ui
                                            .add_enabled(
                                                !pending,
                                                egui::Button::new("Members…").small(),
                                            )
                                            .clicked()
                                        {
                                            self.edit = None;
                                            self.class = Some((c.scope_id, g.clone()))
                                        }
                                    });
                                    WidthRow::new(s, rows, c.scope_id, &g.name, Some(&g))
                                        .cells(ui, self);
                                    ui.end_row();
                                    if self.expanded.contains(&c.scope_id) {
                                        let mut members = g.nets.iter().collect::<Vec<_>>();
                                        members.sort_by_key(|id| nets.get(id));
                                        for &id in members {
                                            if let Some(name) = nets.get(&id) {
                                                ui.label(format!("    - {name}"));
                                                WidthRow::new(s, rows, id, name, None)
                                                    .cells(ui, self);
                                            } else {
                                                ui.colored_label(Color32::ORANGE, "Missing member");
                                            }
                                            ui.end_row();
                                        }
                                    }
                                }
                            }
                            let mut sorted = nets.iter().collect::<Vec<_>>();
                            sorted.sort_by_key(|(_, v)| *v);
                            for (&id, name) in sorted {
                                if !name.to_lowercase().contains(&query) {
                                    continue;
                                }
                                let r = ui.selectable_label(self.selected.contains(&id), name);
                                if self.rows.scroll && self.selected.contains(&id) {
                                    r.scroll_to_me(Some(egui::Align::Center));
                                    self.rows.scroll = false;
                                }
                                if r.clicked() {
                                    self.rows.changed = true;
                                    if !ui.input(|i| i.modifiers.command || i.modifiers.shift) {
                                        self.selected.clear();
                                    }
                                    if !self.selected.insert(id) {
                                        self.selected.remove(&id);
                                    }
                                }
                                if managed {
                                    r.context_menu(|ui| {
                                        if ui.button("Cross Probe").clicked() {
                                            self.rows.probe = Some(id);
                                            ui.close();
                                        }
                                        ui.menu_button("Classes", |ui| {
                                            ui.menu_button("Add Selected to Class", |ui| {
                                                if ui
                                                    .add_enabled(
                                                        !pending,
                                                        egui::Button::new("New Class"),
                                                    )
                                                    .clicked()
                                                {
                                                    if !self.selected.contains(&id) {
                                                        self.selected = HashSet::from([id]);
                                                    }
                                                    self.edit = None;
                                                    self.focus_class = true;
                                                    self.class = Some((
                                                        Id::new_v4(),
                                                        Group {
                                                            nets: self
                                                                .selected
                                                                .iter()
                                                                .copied()
                                                                .collect(),
                                                            ..Default::default()
                                                        },
                                                    ));
                                                    ui.close();
                                                }
                                            });
                                        });
                                    });
                                }
                                WidthRow::new(s, rows, id, name, None).cells(ui, self);
                                ui.end_row();
                            }
                            for c in rows.iter().filter(|c| {
                                c.scope_kind == "source_net" && !nets.contains_key(&c.scope_id)
                            }) {
                                ui.colored_label(Color32::ORANGE, "Missing net · review");
                                ui.label(&c.value);
                                ui.end_row();
                            }
                        }
                        _ => {
                            for key in [
                                "DRC_DRILL_COPPER",
                                "DRC_ANNULAR_RING",
                                "DRC_MIN_HOLE_SIZE",
                                "DRC_MAX_HOLE_SIZE",
                                "MASK_EXPANSION_TOP",
                                "MASK_EXPANSION_BOTTOM",
                                "PASTE_EXPANSION_TOP",
                                "PASTE_EXPANSION_BOTTOM",
                                "DRC_SILK_MASK",
                                "DRC_SILK_CLEARANCE",
                                "DRC_SILK_TEXT_WIDTH",
                                "DRC_MASK_SLIVER",
                                "DRC_HOLE_CLEARANCE",
                                "DRC_NET_ANTENNAE",
                                "DRC_BOARD_EDGE",
                            ]
                            .into_iter()
                            .chain(eda_engine::checks::via::RULES)
                            {
                                ui.label(key);
                                self.cell(ui, project, key, project_value(key), None, None);
                                ui.end_row();
                            }
                        }
                    });
            });
        if self.page == 1
            && rows
                .iter()
                .any(|c| c.scope_kind == "source_net" && !nets.contains_key(&c.scope_id))
            && ui.button("Remove missing net overrides").clicked()
        {
            rows.retain(|c| c.scope_kind != "source_net" || nets.contains_key(&c.scope_id));
        }
        let width = self.active.as_ref().and_then(|(id, key)| {
            if !WIDTH.contains(&key.as_str()) {
                return None;
            }
            if *id == project {
                Some(WidthRow::new(s, rows, project, "All Nets", None))
            } else if let Some(name) = nets.get(id) {
                Some(WidthRow::new(s, rows, *id, name, None))
            } else {
                rows.iter()
                    .find(|c| c.scope_kind == "class" && c.scope_id == *id)
                    .and_then(req::group)
                    .map(|g| WidthRow::new(s, rows, *id, &g.name, Some(&g)))
            }
        });
        if std::mem::take(&mut self.apply_cell) {
            self.commit(rows, project, nets);
        }
        if let Some(c) = &mut self.edit {
            if c.mm != self.mm {
                let convert = |s: &str| {
                    if s.is_empty() {
                        Some(String::new())
                    } else {
                        parse_length(s, if c.mm { Unit::Millimeter } else { Unit::Mil })
                            .ok()
                            .map(|v| length(v, self.mm))
                    }
                };
                if let (Some(text), Some(initial)) = (convert(&c.text), convert(&c.initial)) {
                    c.initial = initial;
                    c.text = text;
                    c.mm = self.mm;
                    c.focus = true;
                }
            }
            let mut apply = false;
            let mut cancel = false;
            let entry_id = ui.make_persistent_id(("source entry", c.scope, &c.rule, c.mm));
            c.apply_history(ui.ctx(), entry_id);
            ui.horizontal_wrapped(|ui| {
                if let Some(row) = &width {
                    ui.strong(row.name());
                }
                ui.label(&c.rule);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut c.text)
                        .id(entry_id)
                        .desired_width(128.),
                );
                if r.changed() {
                    c.error.clear();
                }
                if c.focus {
                    r.request_focus();
                    let mut st = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                    if c.error.is_empty() {
                        st.clear_undoer();
                    }
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(c.text.len()),
                    )));
                    st.store(ui.ctx(), r.id);
                    c.focus = false;
                }
                ui.label(if c.mm { "mm" } else { "mil" });
                apply = ui.button("Set").clicked()
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                cancel =
                    ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                if !c.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &c.error);
                } else if pending {
                    ui.small("Set or cancel before changing cells");
                }
            });
            if apply {
                if !self.commit(rows, project, nets) {
                    ui.memory_mut(|m| m.request_focus(entry_id));
                }
            } else if cancel {
                self.edit = None;
            }
        }
        if self.page == 1
            && let Some(width) = width
        {
            width.detail(ui, s, self);
        }
        if let Some((id, g)) = &mut self.class {
            let mut close = false;
            surface::dialog(ui.ctx(), "class members").show(ui.ctx(), |ui| {
                ui.heading("Net Class");
                let name = ui.text_edit_singleline(&mut g.name);
                if std::mem::take(&mut self.focus_class) {
                    name.request_focus();
                }
                let duplicate = rows.iter().any(|c| {
                    c.scope_kind == "class"
                        && c.scope_id != *id
                        && req::group(c)
                            .is_some_and(|other| other.name.to_lowercase() == g.name.to_lowercase())
                });
                let missing = g.nets.iter().any(|id| !nets.contains_key(id));
                if duplicate {
                    ui.colored_label(Color32::LIGHT_RED, "Class name already in use");
                }
                if g.nets.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, "Select at least one net");
                }
                egui::ScrollArea::vertical()
                    .max_height(260.)
                    .show(ui, |ui| {
                        for (&n, name) in nets {
                            let mut selected = g.nets.contains(&n);
                            if ui.checkbox(&mut selected, name).changed() {
                                if selected {
                                    g.nets.push(n)
                                } else {
                                    g.nets.retain(|v| *v != n)
                                }
                            }
                        }
                        if g.nets.iter().any(|n| !nets.contains_key(n))
                            && ui.button("Remove missing members").clicked()
                        {
                            g.nets.retain(|n| nets.contains_key(n))
                        }
                    });
                ui.horizontal(|ui| {
                    let index = rows
                        .iter()
                        .position(|c| c.scope_id == *id && c.scope_kind == "class");
                    if ui
                        .add_enabled(
                            !duplicate
                                && !missing
                                && !g.name.is_empty()
                                && g.name.trim() == g.name
                                && !g.nets.is_empty(),
                            egui::Button::new("OK"),
                        )
                        .clicked()
                    {
                        if let Some(i) = index {
                            rows[i].value = serde_json::to_string(g).unwrap()
                        } else {
                            rows.push(g.row(*id, false))
                        }
                        close = true;
                    }
                    if let Some(i) = index
                        && ui.button("Delete Class").clicked()
                    {
                        rows.remove(i);
                        close = true
                    }
                    close |= ui.button("Cancel").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape));
                });
            });
            if close {
                self.class = None;
            }
        }
    }
}
impl Flow {
    pub(super) fn dirty(&self, i: usize) -> bool {
        self.open[i]
            && if i == 0 {
                self.source.value != self.source.base
                    || self
                        .source_ui
                        .edit
                        .as_ref()
                        .is_some_and(|c| c.text != c.initial)
                    || self.source_ui.class.is_some()
            } else {
                self.cell_pending || self.board.value != self.board.base
            }
    }
    pub fn editing(&self) -> bool {
        self.active.is_some()
    }
    pub fn pending(&self) -> Option<usize> {
        (0..2).find(|&i| self.dirty(i))
    }
}
impl DesktopApp {
    fn requirement_state(&self) -> ProjectState {
        let mut s = self.state.clone().unwrap();
        if let Some(full) = &self.documents.full_schematic {
            s.schematic = full.clone();
        }
        s
    }
    pub(super) fn sync_guard(&mut self) {
        let drafts = [self.flow.dirty(0), self.flow.dirty(1)];
        if self.flow.guarded != drafts {
            match self.client.request(Operation::GuardRequirements { drafts }) {
                Ok(r) if r.error_code.is_none() => {
                    self.flow.guarded = drafts;
                    self.refresh();
                }
                _ => self.status = "Cannot synchronize unsaved constraint status".into(),
            }
        }
    }
    fn load_requirement(&mut self, i: usize) {
        let s = self.requirement_state();
        if i == 0 {
            self.flow.source.load(
                s.manifest.constraints.clone(),
                s.manifest.revision,
                req::nets(&s),
            );
            if self.flow.open[0] {
                self.flow.source_ui.edit = None;
                self.flow.source_ui.class = None;
                self.flow
                    .source_ui
                    .selected
                    .retain(|n| self.flow.source.nets.contains_key(n));
            } else {
                let mut selected = std::mem::take(&mut self.flow.source_ui.selected);
                selected.retain(|id| self.flow.source.nets.contains_key(id));
                self.flow.source_ui = Source {
                    defaults: true,
                    page: u8::from(!selected.is_empty()),
                    rows: RowActions {
                        scroll: !selected.is_empty(),
                        ..Default::default()
                    },
                    selected,
                    ..Default::default()
                };
            }
        } else {
            self.physical_ui.cancel_cell();
            self.flow.cell_pending = false;
            self.flow.board.load(
                s.pcb.board.routing.clone(),
                s.pcb.revision,
                Default::default(),
            );
        }
        self.flow.open[i] = true;
    }
    pub(super) fn open_electrical_rules(&mut self) {
        self.open_requirement(0);
        self.flow.source_ui.page = 2;
    }
    pub(super) fn open_probe_requirements(&mut self) {
        if self
            .state
            .as_ref()
            .is_some_and(|s| s.manifest.managed().is_some() && !s.schematic.id.is_nil())
        {
            self.open_requirement(0);
            self.flow.source_ui.page = 2;
            if self.flow.dirty(0) {
                self.testpoints.rules = None;
                self.status =
                    "Save or discard source changes before editing project testpoint rules.".into();
            }
        }
    }
    pub(super) fn open_requirement(&mut self, i: usize) {
        let Some(s) = &self.state else { return };
        if s.manifest.managed().is_none() {
            self.show_constraints = true;
            return;
        }
        if (i == 0 && s.schematic.id.is_nil()) || (i == 1 && s.pcb.id.is_nil()) {
            self.status = "Add the owner document first".into();
            return;
        }
        let rules = s.manifest.managed() == Some(false);
        if !self.can_activate() {
            return;
        }
        if !self.flow.open[i] {
            self.load_requirement(i);
            self.flow.origin[i] = Some(self.tab);
            if i == 1 {
                self.flow.dialog = rules;
                self.physical_ui.mm = (!rules).then_some(false);
            }
        }
        let selection = self.selection.membership();
        self.reset_editor_interaction();
        self.selection = selection;
        self.free.active = None;
        self.free.focus = None;
        self.flow.active = Some(i);
        self.free
            .windows
            .reveal(EditorView::Constraint(i).owned(self.session()));
        self.documents.nav.constraint_focus = i == 0;
        self.documents.focus = None;
        self.sync_navigation();
    }
    pub(super) fn requirement_menu(&mut self, ui: &mut egui::Ui, active: bool) {
        let mode = self.state.as_ref().and_then(|s| s.manifest.managed());
        if active && self.tab == Tab::Pcb {
            ui.menu_button("Testpoint Rules", |ui| {
                use eda_engine::testpoints::Stage;
                for stage in [Stage::Fabrication, Stage::Assembly] {
                    if ui.button(format!("{stage:?}…")).clicked()
                        && let Some(s) = &self.state
                    {
                        self.testpoints.rules = Some(probe_rules::Draft::new(s, stage, None));
                        self.open_probe_requirements();
                        ui.close();
                    }
                }
            });
        }
        if mode.is_none() {
            if ui.button("Constraint Manager").clicked() {
                self.show_constraints = true;
                ui.close();
            }
        } else if active && self.tab.is_design() {
            let i = usize::from(self.tab == Tab::Pcb);
            if ui
                .button(if mode == Some(true) {
                    "Constraint Manager"
                } else if i == 0 {
                    "Source Rules"
                } else {
                    "Rules"
                })
                .clicked()
            {
                self.open_requirement(i);
                ui.close();
            }
            if mode == Some(false)
                && self.preferences.migration
                && ui
                    .button("Migrate Project to Constraint Manager Flow")
                    .clicked()
            {
                self.flow.migration = self.revision.map(|r| (i, r));
                ui.close();
            }
        }
    }
    fn stale_requirement(&self, i: usize, s: &ProjectState) -> bool {
        if i == 0 {
            self.flow.source.revision != s.manifest.revision
                || self.flow.source.nets != req::nets(s)
        } else {
            self.flow.board.revision != s.pcb.revision
        }
    }
    /// Keep the revision returned by our own command. A refreshed snapshot
    /// might already include an attached client's later edit.
    pub(super) fn apply_requirement(
        &mut self,
        i: usize,
        mut expected: ProjectRevision,
    ) -> anyhow::Result<ProjectRevision> {
        use anyhow::ensure;
        self.refresh();
        ensure!(
            self.revision == Some(expected),
            "Project changed during constraint review."
        );
        let s = self.requirement_state();
        ensure!(
            !self.stale_requirement(i, &s),
            "Constraints changed. Refresh and review before saving."
        );
        let command = if i == 0 {
            let d = &mut self.flow.source;
            let before = d.value.clone();
            ensure!(
                self.flow.source_ui.class.is_none()
                    && self
                        .flow
                        .source_ui
                        .commit(&mut d.value, s.manifest.id, &d.nets),
                "Finish editing the constraint before saving."
            );
            d.edit(before);
            (d.base != d.value || !s.manifest.constraints_saved()).then(|| {
                Command::ReplaceRequirements {
                    rows: d.value.clone(),
                }
            })
        } else {
            ensure!(
                !self.physical_ui.pending_cell(),
                "Finish or cancel the Physical cell edit before saving."
            );
            self.flow.dirty(1).then(|| Command::SetRoutingPolicy {
                policy: self.flow.board.value.clone(),
            })
        };
        if let Some(command) = command {
            ensure!(
                self.documents.hierarchy.compiled.is_none(),
                "Select Editor to change all channels."
            );
            let response = self.client.execute_with_options(
                expected,
                command,
                self.preferences.optimize_wires,
            )?;
            ensure!(
                response.error_code.is_none(),
                "{}",
                response.error_message.unwrap_or_default()
            );
            expected = response.project_revision;
            #[cfg(test)]
            if let Some(inject) = self.flow.after_apply.take() {
                inject(&self.client, expected);
            }
            self.refresh();
            if self.revision != Some(expected) {
                // The command completed, but another client advanced the
                // session before refresh. Acknowledge only this editor and
                // only when the live rules still match what we submitted.
                if self.revision.is_some_and(|r| {
                    r.session_id == expected.session_id && r.sequence > expected.sequence
                }) && self.state.as_ref().is_some_and(|state| {
                    if i == 0 {
                        state.manifest.constraints == self.flow.source.value
                    } else {
                        state.pcb.board.routing == self.flow.board.value
                    }
                }) {
                    self.load_requirement(i);
                }
                anyhow::bail!("Project changed after applying constraints. Review again.");
            }
        }
        self.load_requirement(i);
        let drafts = [self.flow.dirty(0), self.flow.dirty(1)];
        if self.flow.guarded != drafts {
            let response = self.client.request(Operation::GuardReviewedRequirements {
                expected_revision: expected,
                drafts,
            })?;
            ensure!(
                response.error_code.is_none(),
                "{}",
                response.error_message.unwrap_or_default()
            );
            expected = response.project_revision;
            self.flow.guarded = drafts;
            self.refresh();
            ensure!(
                self.revision == Some(expected),
                "Project changed during constraint synchronization. Review again."
            );
        }
        Ok(expected)
    }
    pub(super) fn save_requirement(&mut self, i: usize) -> bool {
        self.refresh();
        let Some(revision) = self.revision else {
            return false;
        };
        if let Err(e) = self.apply_requirement(i, revision) {
            self.status = format!("{e:#}");
            return false;
        }
        if i == 0 {
            let document_id = self.state.as_ref().unwrap().manifest.id;
            self.request(Operation::SaveDocument { document_id });
            !self.documents.dirty.contains(&document_id)
        } else {
            self.status = "Applied to PCB. Save the PCB document to persist rules.".into();
            true
        }
    }
    #[cfg(test)]
    pub(super) fn draft_board_rule(&mut self) {
        self.open_requirement(1);
        self.flow.board.value.rules.push(eda_model::routing::Rule {
            name: "Board".into(),
            clearance: Some(eda_model::Microns::whole(400)),
            ..Default::default()
        });
        self.sync_guard();
    }
    pub(super) fn save_requirements(&mut self, op: &Operation) -> bool {
        for i in [0, 1] {
            if self.flow.dirty(i)
                && (matches!(op, Operation::SaveAll)
                    || matches!(op,Operation::SaveDocument{document_id} if i==0 && self.state.as_ref().is_some_and(|s|s.manifest.id==*document_id)))
                && !self.save_requirement(i)
            {
                return false;
            }
        }
        true
    }
    pub(super) fn end_requirement(&mut self, i: usize, close: bool) {
        if close {
            if i == 1 {
                self.physical_ui.cancel_cell();
                self.flow.cell_pending = false;
            }
            self.flow.open[i] = false;
            self.closed_view(EditorView::Constraint(i));
        } else {
            self.load_requirement(i);
        }
        self.sync_guard();
    }
    pub(super) fn review_requirement(&mut self, i: usize, close: bool) {
        if self.flow.dirty(i) {
            self.flow.confirm = Some((i, close));
        } else {
            self.end_requirement(i, close);
        }
    }
    pub(super) fn requirement_prompts(&mut self, ctx: &egui::Context) {
        if let Some((i, close)) = self.flow.confirm {
            surface::dialog(ctx, "Unsaved constraints").show(ctx, |ui| {
                ui.heading(if i == 0 {
                    "Unsaved project constraints"
                } else {
                    "Unsaved PCB rules"
                });
                ui.label(if close {
                    "Save before closing this editor?"
                } else {
                    "Refresh discards the working copy. Continue?"
                });
                if close
                    && ui
                        .button(if i == 0 { "Save" } else { "Save to PCB" })
                        .clicked()
                    && self.save_requirement(i)
                {
                    self.end_requirement(i, true);
                    self.flow.confirm = None;
                }
                if ui.button("Discard").clicked() {
                    self.end_requirement(i, close);
                    self.flow.confirm = None;
                }
                if ui.button("Cancel").clicked() {
                    self.flow.confirm = None;
                }
                ui.small(&self.status);
            });
        }
        if let Some((i, expected_revision)) = self.flow.migration {
            surface::dialog(ctx,"migration").show(ctx,|ui|{
 ui.heading("Migration Required");
 ui.label("This change is irreversible. Constraint Manager will replace Rules. Existing overrides, priorities, defaults and copper remain unchanged. Save all documents first.");
 let s=self.requirement_state();
 ui.label(format!("{} source constraints · {} applied · {} local rules",s.manifest.constraints.len(),s.pcb.applied_constraints.len(),s.pcb.board.routing.rules.len()));
 let ready=self.preferences.migration && self.flow.pending().is_none()&& self.documents.dirty.is_empty()&&self.revision==Some(expected_revision);
 if !ready{ui.colored_label(Color32::ORANGE,"Project changed or unsaved. Cancel, save and retry.");}
 if ui.add_enabled(ready,egui::Button::new("Migrate Project")).clicked(){
 match self.client.request(Operation::MigrateRequirements{expected_revision}){
 Ok(r) if r.error_code.is_none()=>{self.flow=Flow::default();self.refresh();self.open_requirement(i);}
 Ok(r)=>self.status=r.error_message.unwrap_or_default(),
 Err(e)=>self.status=e.to_string(),
 }
 }
 if ui.button("Cancel").clicked(){self.flow.migration=None;}
 ui.small(&self.status);
 });
        }
    }
    fn draft_history(&mut self, i: usize, redo: bool) {
        if i == 1 && self.physical_ui.pending_cell() {
            self.physical_ui.cancel_cell();
            self.flow.cell_pending = false;
            self.sync_guard();
            return;
        }
        let d = &mut self.flow;
        if i == 0
            && let Some(cell) = &mut d.source_ui.edit
        {
            cell.history = Some(redo);
            return;
        }
        let available = if i == 0 {
            if redo {
                !d.source.redo.is_empty()
            } else {
                !d.source.undo.is_empty()
            }
        } else if redo {
            !d.board.redo.is_empty()
        } else {
            !d.board.undo.is_empty()
        };
        if available {
            if i == 0 {
                d.source.history(redo)
            } else {
                d.board.history(redo)
            }
            self.sync_guard();
        } else if !self.flow.dirty(i)
            && self.history_actions[usize::from(redo)]
                .as_ref()
                .is_some_and(|a| {
                    a.label
                        == if i == 0 {
                            "Save source constraints"
                        } else {
                            "Edit physical constraints"
                        }
                })
        {
            self.change_history(redo);
            self.load_requirement(i);
        }
    }
    pub(super) fn requirement_keys(&mut self, ui: &mut egui::Ui, i: usize) {
        if !ui.ctx().text_edit_focused() {
            if free::exact_key(ui, egui::Key::X, |m| m.ctrl && m.shift && !m.alt) {
                self.toggle_cross_select();
                return;
            }
            if free::exact_key(ui, egui::Key::C, |m| m.shift && !m.ctrl && !m.alt) {
                self.clear_filter();
                return;
            }
        }
        let key = |k| ui.input_mut(|v| v.consume_key(egui::Modifiers::COMMAND, k));
        if free::exact_key(ui, egui::Key::S, |m| m.ctrl && !m.alt && !m.shift) {
            self.save_requirement(i);
        }
        if key(egui::Key::Q) {
            if i == 1 {
                self.physical_ui.mm = Some(!self.physical_ui.mm.unwrap_or(true));
            } else {
                self.flow.source_ui.mm = !self.flow.source_ui.mm;
            }
        }
        if i == 1 && self.physical_ui.tab == 8 && ui.ctx().egui_wants_keyboard_input()
            || i == 0 && ui.ctx().text_edit_focused()
        {
            return;
        }
        if free::exact_key(ui, egui::Key::Y, |m| m.ctrl && !m.shift && !m.alt)
            || ui.input_mut(|v| {
                v.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Z,
                )
            })
        {
            self.draft_history(i, true);
        } else if key(egui::Key::Z) {
            self.draft_history(i, false);
        }
    }
    pub(super) fn requirement_toolbar(&mut self, ui: &mut egui::Ui, i: usize) {
        let rules = i == 1 && self.state.as_ref().unwrap().manifest.managed() == Some(false);
        egui::MenuBar::new().ui(ui, |ui| {
            if free::quick(ui) {
                self.pick_files();
            }
            ui.menu_button("File", |ui| {
                self.group_file_menu(ui);
                if free::menu(ui) {
                    self.pick_files();
                }
                if ui
                    .button((surface::gutter("Open Project"), "Open Project…"))
                    .clicked()
                {
                    self.picker = Some(project_picker::Picker::recent(Some(
                        &self.client.record.manifest_path,
                    )));
                    ui.close();
                }
                if ui
                    .button((
                        surface::gutter(""),
                        if i == 0 {
                            "Save    Ctrl+S"
                        } else {
                            "Save to PCB    Ctrl+S"
                        },
                    ))
                    .clicked()
                {
                    self.save_requirement(i);
                    ui.close();
                }
                if ui.button((surface::gutter(""), "Save All")).clicked() {
                    self.request(Operation::SaveAll);
                    ui.close();
                }
                if ui.button((surface::gutter(""), "Close")).clicked() {
                    self.review_requirement(i, true);
                    ui.close();
                }
                if ui.button((surface::gutter(""), "Close Project")).clicked() {
                    self.group.close = Some(group::Scope::Project(self.session()));
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                for (k, label) in ["Undo", "Redo"].into_iter().enumerate() {
                    if ui.button(label).clicked() {
                        self.draft_history(i, k == 1);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Project", |ui| {
                self.project_documents_button(ui);
                self.project_close_menu(ui);
            });
            self.window_documents(ui);
            if i == 1 && !rules {
                ui.menu_button("View", |ui| self.physical_ui.view_options(ui));
            }
            for menu in ["Tools", "Properties"] {
                ui.menu_button(menu, |ui| {
                    if self.state.as_ref().and_then(|s|s.manifest.managed())==Some(true) {
                        if menu=="Tools"{
                            if ui.add(egui::Button::new("Cross Select Mode").selected(self.preferences.cross_select).shortcut_text("Ctrl+Shift+X")).clicked(){self.toggle_cross_select();ui.close();}
                            if ui.button("Clear Filter    Shift+C").clicked(){self.clear_filter();ui.close();}
                        }else{self.flow.probe.controls(ui);}
                        ui.separator();
                    }else{ui.small("Net row probing requires an explicitly managed project. Use Tools → Cross Probe in the editor.");}
                    if i == 0 {
                        ui.menu_button("Measurement Units", |ui| self.flow.source_ui.units(ui));
                    } else {
                        ui.menu_button("Measurement Units", |ui| {
                            ui.selectable_value(&mut self.physical_ui.mm, Some(false), "mil");
                            ui.selectable_value(&mut self.physical_ui.mm, Some(true), "mm");
                        });
                    }
                    if i == 1 && !rules && menu == "Properties" {
                        self.physical_ui.view_options(ui);
                    }
                    if rules && ui.button("Switch to Dialog View").clicked() {
                        self.flow.dialog = true;
                        self.sync_navigation();
                        ui.close();
                    }
                    if ui.button("Refresh").clicked() {
                        self.review_requirement(i, false);
                        ui.close();
                    }
                });
            }
            if ui
                .button(if i == 0 { "Save" } else { "Save to PCB" })
                .clicked()
            {
                self.save_requirement(i);
            }
            if ui.button("Refresh").clicked() {
                self.review_requirement(i, false);
            }
        });
    }
    pub(super) fn requirements_view(&mut self, ui: &mut egui::Ui, i: usize) {
        let s = self.requirement_state();
        let stale = self.stale_requirement(i, &s);
        if stale && !self.flow.dirty(i) {
            self.load_requirement(i);
        }
        let warn = |ui: &mut egui::Ui| {
            ui.colored_label(
                Color32::ORANGE,
                "Owner or membership changed. Refresh before saving.",
            );
        };
        let warn_stale = stale && self.flow.dirty(i);
        let managed = s.manifest.managed() == Some(true);
        self.physical_ui.cross_mode = managed && self.preferences.cross_select;
        if managed
            && ((i == 0 && self.flow.source_ui.page == 1) || (i == 1 && self.physical_ui.tab == 8))
        {
            ui.horizontal_wrapped(|ui| {
                let count = if i == 0 {
                    self.flow.source_ui.selected.len()
                } else {
                    self.physical_ui.selected_nets.len()
                };
                ui.strong(format!("{count} nets selected"));
                if ui.button("Clear Selection").clicked() {
                    if i == 0 {
                        self.flow.source_ui.selected.clear();
                        self.flow.source_ui.rows.changed = true;
                    } else {
                        self.physical_ui.selected_nets.clear();
                        self.physical_ui.rows.changed = true;
                    }
                }
                ui.small("Ctrl+click to add or remove · Right-click a net to probe");
            });
        }
        if i == 0 {
            if warn_stale {
                warn(ui);
            }
            ui.heading(if s.manifest.managed() == Some(true) {
                "Constraint Manager · Project"
            } else {
                "Source Rules · Project"
            });
            ui.small("Save writes the project manifest and any grouped documents. Update PCB by ECO to transfer.");
            let d = &mut self.flow.source;
            let before = d.value.clone();
            self.flow.source_ui.show(ui, &s, d);

            d.edit(before);
        } else {
            let dialog = self.flow.dialog;
            let mut show = |ui: &mut egui::Ui| {
                if warn_stale {
                    warn(ui);
                }
                let d = &mut self.flow.board;
                let before = d.value.clone();
                let (apply, ok, cancel, switch) =
                    self.physical_ui
                        .document(ui, s.clone(), &mut d.value, dialog);
                d.edit(before);
                self.flow.cell_pending = self.physical_ui.pending_cell();
                if switch {
                    self.flow.dialog = false;
                    self.sync_navigation();
                }
                if cancel {
                    self.end_requirement(1, true);
                }
                if (apply || ok) && self.save_requirement(1) && ok {
                    self.end_requirement(1, true);
                }
            };
            if dialog {
                let mut open = true;
                surface::tool("PCB Rules and Constraints Editor")
                    .default_width(865.)
                    .open(&mut open)
                    .show(ui.ctx(), show);
                if !open {
                    self.review_requirement(1, true);
                }
            } else {
                show(ui)
            }
        }
        self.sync_guard();
        if managed && !warn_stale {
            self.row_actions(i);
        }
    }
}

impl Drop for DesktopApp {
    fn drop(&mut self) {
        if self.flow.guarded != [false; 2] {
            let _ = self
                .client
                .request(Operation::GuardRequirements { drafts: [false; 2] });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_dialog_renders_without_a_tab_and_shares_the_document_draft() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rules.edaproj");
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(false);
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.refresh();
        app.select_tab(Tab::Pcb);
        app.draft_board_rule();
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400., 950.))),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| app.design_space(ui));
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|item| match item.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        for dialog in [true, false, true] {
            if dialog != app.flow.dialog {
                app.flow.dialog = dialog;
                app.sync_navigation();
            }
            frame(&mut app);
            let labels = frame(&mut app);
            assert_eq!(
                labels.iter().any(|l| l == "Switch to Document View"),
                dialog,
                "{labels:?}"
            );
            assert!(labels.iter().any(|l| l == "All Rules"), "{labels:?}");
            assert_eq!(
                app.documents.nav.order.contains(&EditorView::Constraint(1)),
                !dialog
            );
            assert!(app.flow.dirty(1));
        }
        app.end_requirement(1, true);
        assert_eq!(app.active_view(), Some(EditorView::Document(Tab::Pcb)));
        assert!(
            app.state
                .as_ref()
                .unwrap()
                .pcb
                .board
                .routing
                .rules
                .is_empty()
        );
    }
    #[test]
    fn compact_display_round_trips_exactly() {
        for v in [
            i64::MAX,
            i64::MIN,
            0,
            1,
            123,
            -123,
            78740,
            98425,
            196850,
            393701,
        ] {
            for mm in [false, true] {
                assert_eq!(
                    parse_length(
                        &length(v, mm),
                        if mm { Unit::Millimeter } else { Unit::Mil }
                    ),
                    Ok(v)
                )
            }
        }
        assert_eq!(length(98425, true), "0.25");
    }
    #[test]
    fn expanded_members_have_their_own_grid_rows() {
        let ctx = egui::Context::default();
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(true);
        let nets = req::nets(&s);
        let id = Id::new_v4();
        let mut d = Draft::default();
        let g = Group {
            name: "Power".into(),
            nets: nets
                .iter()
                .filter(|(_, name)| matches!(name.as_str(), "VIN12" | "GND"))
                .map(|(&id, _)| id)
                .collect(),
            width: Default::default(),
        };
        d.load(vec![g.row(id, false)], 1, nets);
        let mut source = Source {
            page: 1,
            ..Default::default()
        };
        source.expanded.insert(id);
        let mut positions = vec![];
        for _ in 0..3 {
            let mut out = ctx.run_ui(Default::default(), |ui| source.show(ui, &s, &mut d));
            out.textures_delta.clear();
            positions = out
                .shapes
                .iter()
                .filter_map(|shape| {
                    let egui::epaint::Shape::Text(t) = &shape.shape else {
                        return None;
                    };
                    let label = t.galley.text();
                    (label.starts_with("    - ") || label == "+5V").then_some(t.pos.y)
                })
                .collect::<Vec<_>>();
        }
        assert_eq!(positions.len(), 3);
        assert!(positions.windows(2).all(|w| w[1] - w[0] > 12.));
    }

    #[test]
    fn late_edit_after_source_apply_preserves_following_board_draft() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("drafts.edaproj");
        let mut state = eda_engine::fixture::power_io();
        state.manifest.set_workflow(true);
        eda_format::project_io::save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        );
        app.open_requirement(0);
        app.flow.source.value.push(Constraint {
            id: Id::new_v4(),
            rule_id: "DRC_CLEARANCE".into(),
            scope_kind: "project".into(),
            scope_id: state.manifest.id,
            value: "0.25".into(),
            unit: "mm".into(),
        });
        app.draft_board_rule();
        let board = app.flow.board.value.clone();
        app.flow.after_apply = Some(|client, revision| {
            let agent = Client::attach(&client.record.manifest_path).unwrap();
            let r = agent
                .execute(
                    revision,
                    Command::SetNetLabel {
                        label_id: agent.snapshot().unwrap().schematic.labels[0].id,
                        name: Some("LATE".into()),
                        position: None,
                    },
                )
                .unwrap();
            assert_eq!(r.error_message, None);
        });
        let revision = app.revision.unwrap();
        assert!(app.apply_requirement(0, revision).is_err());
        assert!(!app.flow.dirty(0));
        assert!(app.flow.dirty(1));
        assert_eq!(app.flow.board.value, board);
        assert_ne!(app.client.snapshot()?.pcb.board.routing, board);
        app.sync_guard();
        app.apply_requirement(1, app.revision.unwrap())?;
        assert_eq!(app.client.snapshot()?.pcb.board.routing, board);
        assert_eq!(app.client.snapshot()?.schematic.labels[0].name, "LATE");
        Ok(())
    }

    #[test]
    fn pending_source_text_history_survives_blur_reset_and_invalid_enter() {
        use egui::{Event, Key, Modifiers};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("demo.edaproj");
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(true);
        eda_format::project_io::save_all(&path, &s).unwrap();
        let _host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop).unwrap(),
            None,
        );
        app.refresh();
        app.open_requirement(0);
        let net = *app
            .flow
            .source
            .nets
            .iter()
            .find(|(_, n)| *n == "IO_IN")
            .unwrap()
            .0;
        let source = &mut app.flow.source_ui;
        source.page = 1;
        source.mm = true;
        source.active = Some((net, WIDTH[1].into()));
        source.edit = Some(Cell {
            scope: net,
            rule: WIDTH[1].into(),
            initial: String::new(),
            text: String::new(),
            mm: true,
            focus: true,
            error: String::new(),
            history: None,
        });
        let ctx = egui::Context::default();
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.requirement_keys(ui, 0);
                    app.requirements_view(ui, 0);
                },
            );
            out.textures_delta.clear();
            app.flow.source_ui.edit.as_ref().map(|e| e.text.clone())
        };
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if key == Key::Enter {
                Modifiers::NONE
            } else {
                Modifiers::COMMAND
            },
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        frame(vec![Event::Text(".22".into())]);
        for blurred in [false, true] {
            if blurred {
                ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap()));
            }
            assert_eq!(frame(vec![key(Key::Z)]).as_deref(), Some(""));
            assert_eq!(frame(vec![key(Key::Y)]).as_deref(), Some(".22"));
        }
        frame(vec![
            key(Key::A),
            Event::Text("abc".into()),
            key(Key::Enter),
        ]);
        frame(vec![]);
        assert!(ctx.egui_wants_keyboard_input());
        assert_eq!(frame(vec![key(Key::Y)]).as_deref(), Some("abc"));
        frame(vec![key(Key::A), Event::Text(".48".into())]);
        assert_eq!(frame(vec![key(Key::Enter)]), None);
        assert_eq!(
            req::scoped(&app.flow.source.value, net).unwrap()[1]
                .as_ref()
                .unwrap()
                .0,
            parse_length(".48", Unit::Millimeter).unwrap()
        );
    }

    #[test]
    fn drafts_are_independent_and_keep_edits_on_stale_save() {
        use eda_engine::undo::Origin;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("demo.edaproj");
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(true);
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach_as(&path, Origin::Desktop).unwrap(), None);
        let client = Client::attach_as(&path, Origin::Cli).unwrap();
        app.refresh();
        app.open_requirement(0);
        let row = Constraint {
            id: Id::new_v4(),
            rule_id: "DRC_CLEARANCE".into(),
            scope_kind: "project".into(),
            scope_id: s.manifest.id,
            value: "0.25".into(),
            unit: "mm".into(),
        };
        app.flow.source.value.push(row.clone());
        app.open_requirement(1);
        let rule = eda_model::routing::Rule {
            name: "Board".into(),
            clearance: Some(eda_model::Microns::whole(400)),
            ..Default::default()
        };
        app.flow.board.value.rules.push(rule.clone());
        app.flow.board.edit(Default::default());
        app.sync_guard();
        assert!(client.propose_eco().is_err());
        app.draft_history(1, false);
        assert!(!app.flow.dirty(1));
        assert!(app.flow.dirty(0));
        app.draft_history(1, true);
        assert!(app.flow.dirty(1));
        app.physical_ui.tab = 8;
        for tab in [0, 2] {
            app.edit_report_owner(tab, 0);
            assert_eq!(app.physical_ui.tab, 8);
            assert!(app.status.contains("pending PCB rule edits"));
        }
        assert!(app.save_requirement(0), "{}", app.status);
        assert_eq!(
            eda_format::project_io::load_project(&path)
                .unwrap()
                .manifest
                .constraints,
            vec![row]
        );
        assert!(client.propose_eco().is_err());
        let mut policy = Policy::default();
        policy.rules.push(eda_model::routing::Rule {
            name: "Other".into(),
            clearance: Some(eda_model::Microns::whole(350)),
            ..Default::default()
        });
        let response = client
            .execute(app.revision.unwrap(), Command::SetRoutingPolicy { policy })
            .unwrap();
        assert!(response.error_code.is_none());
        assert!(!app.save_requirement(1));
        assert_eq!(app.flow.board.value.rules, vec![rule]);
        assert!(client.propose_eco().is_err());
        app.review_requirement(1, false);
        assert_eq!(app.flow.confirm, Some((1, false)));
        app.flow.confirm = None;
        assert!(app.flow.dirty(1));
        drop(app);
        assert!(client.propose_eco().is_ok());
        drop(host);
    }
}
impl DesktopApp {
    pub(super) fn set_constraint_rows(&mut self, rows: HashSet<Id>, nets: HashSet<Id>) {
        if !rows.is_empty() {
            self.flow.source_ui.rows.scroll = true;
            if self.flow.source_ui.edit.is_none() {
                self.flow.source_ui.page = 1;
            }
        }
        if !nets.is_empty() {
            self.physical_ui.rows.scroll = true;
            if !self.physical_ui.pending_cell() {
                self.physical_ui.tab = 8;
            }
        }
        self.flow.source_ui.selected = rows;
        self.physical_ui.selected_nets = nets.into_iter().collect();
    }
}

#[derive(Default)]
pub(super) struct RowActions {
    pub probe: Option<Id>,
    pub scroll: bool,
    pub changed: bool,
}
struct Probe {
    select: bool,
    zoom: bool,
    shade: u8,
}
impl Default for Probe {
    fn default() -> Self {
        Self {
            select: false,
            zoom: true,
            shade: 1,
        }
    }
}
impl Probe {
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Cross Probe View Settings");
        ui.checkbox(&mut self.select, "Select");
        ui.checkbox(&mut self.zoom, "Zoom");
        ui.horizontal(|ui| {
            for (i, name) in ["Normal", "Dim", "Mask"].into_iter().enumerate() {
                ui.selectable_value(&mut self.shade, i as u8, name);
            }
        });
        ui.small("Physical net rows only. Classes and individual rules cannot be probed.");
    }
}
impl DesktopApp {
    pub(super) fn cross_net_pick(&mut self, board: bool, ids: HashSet<Id>, append: bool) {
        let mut next = if !append {
            HashSet::new()
        } else if board {
            self.physical_ui.selected_nets.iter().copied().collect()
        } else {
            self.flow.source_ui.selected.clone()
        };
        for id in ids {
            if !next.insert(id) {
                next.remove(&id);
            }
        }
        self.select_networks(board, next, None);
    }
    fn row_actions(&mut self, i: usize) {
        let board = i == 1;
        let (actions, ids) = if board {
            (
                &mut self.physical_ui.rows,
                self.physical_ui.selected_nets.iter().copied().collect(),
            )
        } else {
            (
                &mut self.flow.source_ui.rows,
                self.flow.source_ui.selected.clone(),
            )
        };
        if let Some(id) = actions.probe.take() {
            let p = &self.flow.probe;
            let origin = self.flow.origin[i].unwrap_or(self.tab);
            self.select_networks(
                board,
                HashSet::from([id]),
                Some((origin, p.select, p.zoom, p.shade)),
            );
        } else if std::mem::take(&mut actions.changed) {
            self.select_networks(board, ids, None);
        }
    }
}
